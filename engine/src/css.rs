// stylesheets: which declarations reach which node, in what order
use std::collections::HashMap;
use std::rc::Rc;

use crate::dom::{Dom, NodeId};
use crate::selector::{Rule, State};
use crate::value::split;

#[derive(Clone, Debug, PartialEq)]
pub struct Declaration {
    pub name: String,
    pub value: String,
    pub important: bool,
    // variables that must have these values: the @container style() rules around it
    pub when: Rc<[(String, String)]>,
}

#[derive(Clone, Debug, Default)]
struct Around {
    // conditions of the @media rules, all of which must hold
    media: Vec<String>,
    when: Vec<(String, String)>,
}

#[derive(Debug)]
struct Block {
    declarations: Vec<Declaration>,
    media: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Sheet {
    blocks: Vec<Block>,
    // each selector of a list on its own, with the block it leads to
    rules: Vec<(Rule, usize)>,
    // rules by the class, id or tag their last part names, so few are tried on each node
    byName: HashMap<String, Vec<usize>>,
    others: Vec<usize>,
    // what each animation ends with
    lastFrames: HashMap<String, Vec<Declaration>>,
    pointed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub width: f32,
    pub height: f32,
    pub dark: bool,
}

impl Sheet {
    // later sources win over earlier ones where specificity is equal
    pub fn parse(sources: &[&str]) -> Self {
        let mut sheet = Self::default();
        for source in sources {
            let plain = withoutComments(source);
            sheet.readRules(&plain, None, &Around::default(), 0);
        }
        return sheet;
    }

    pub fn isEmpty(&self) -> bool {
        return self.rules.is_empty();
    }

    // whether the window's size decides any rule, so it only matters where it does
    pub fn dependsOnSize(&self) -> bool {
        return self.blocks.iter().flat_map(|block| &block.media).any(|media| media.contains("width") || media.contains("height"));
    }

    pub fn lastFrame(&self, animation: &str) -> &[Declaration] {
        return self.lastFrames.get(animation).map(Vec::as_slice).unwrap_or_default();
    }

    pub fn followsPointer(&self) -> bool {
        return self.pointed;
    }

    fn readRules(&mut self, source: &str, parent: Option<&str>, around: &Around, depth: u32) {
        // nothing real nests this deep
        if depth > 16 {
            return;
        }
        let mut own = String::new();
        for (head, body) in items(source) {
            let Some(body) = body else {
                own.push_str(head);
                own.push(';');
                continue;
            };
            if let Some(at) = head.strip_prefix('@') {
                let (name, condition) = at.split_once(|c: char| c.is_whitespace() || c == '(').unwrap_or((at, ""));
                match name.to_ascii_lowercase().as_str() {
                    "media" => {
                        let condition = head["@media".len().min(head.len())..].trim().to_ascii_lowercase();
                        let mut around = around.clone();
                        around.media.push(condition);
                        self.readRules(body, parent, &around, depth + 1);
                    }
                    "container" if !condition.contains("not") => {
                        let mut around = around.clone();
                        around.when.extend(styleQueries(head));
                        self.readRules(body, parent, &around, depth + 1);
                    }
                    "layer" | "supports" | "scope" if !condition.contains("not") => {
                        self.readRules(body, parent, around, depth + 1);
                    }
                    "keyframes" | "-webkit-keyframes" => {
                        let last = items(body).into_iter().find(|(at, _)| split(at, ',').iter().any(|at| matches!(*at, "to" | "100%")));
                        if let Some((_, Some(last))) = last {
                            self.lastFrames.insert(condition.trim().to_string(), declarations(last, &[]));
                        }
                    }
                    // fonts and the like draw nothing by themselves
                    _ => {}
                }
                continue;
            }
            // nested rules stand for their parent's selector, as `&` or as an ancestor
            let selector = match parent {
                Some(parent) if head.contains('&') => head.replace('&', &format!(":is({parent})")),
                Some(parent) => split(head, ',').iter().map(|part| format!(":is({parent}) {part}")).collect::<Vec<_>>().join(", "),
                None => head.to_string(),
            };
            self.readRules(body, Some(&selector), around, depth + 1);
        }
        if let Some(selector) = parent {
            self.addBlock(selector, &own, around);
        }
    }

    fn addBlock(&mut self, selector: &str, source: &str, around: &Around) {
        let declarations = declarations(source, &around.when);
        if declarations.is_empty() {
            return;
        }
        self.pointed |= [":hover", ":active", ":focus"].iter().any(|state| selector.contains(state));
        let Some(rules) = Rule::parseList(selector) else {
            return;
        };
        let block = self.blocks.len();
        self.blocks.push(Block { declarations, media: around.media.clone() });
        for rule in rules {
            let index = self.rules.len();
            match rule.key() {
                Some(key) => self.byName.entry(key).or_default().push(index),
                None => self.others.push(index),
            }
            self.rules.push((rule, block));
        }
    }

    // the declarations for a node, weakest first
    pub fn matching(&self, dom: &Dom, id: NodeId, state: State, pseudo: Option<&str>, screen: &Screen) -> Vec<&Declaration> {
        let Some(node) = dom.node(id) else {
            return Vec::new();
        };
        let mut names: Vec<String> = node.classes.iter().map(|class| format!(".{class}")).collect();
        names.push(node.tag.clone());
        names.extend(node.attribute("id").map(|id| format!("#{id}")));
        let candidates = names.iter().filter_map(|name| self.byName.get(name)).flatten().chain(&self.others);

        let mut found: Vec<(bool, u32, usize, &Declaration)> = Vec::new();
        for index in candidates {
            let (rule, block) = &self.rules[*index];
            let block = &self.blocks[*block];
            if rule.pseudo() != pseudo || !block.media.iter().all(|media| holds(media, screen)) || !rule.matches(dom, id, state) {
                continue;
            }
            for (i, declaration) in block.declarations.iter().enumerate() {
                found.push((declaration.important, rule.specificity(), index * 4096 + i.min(4095), declaration));
            }
        }
        found.sort_by_key(|(important, specificity, order, _)| (*important, *specificity, *order));
        return found.into_iter().map(|(_, _, _, declaration)| declaration).collect();
    }
}

// the `style(--name: value)` conditions of a @container rule
fn styleQueries(head: &str) -> Vec<(String, String)> {
    return head.split("style(").skip(1).filter_map(|query| {
        let (name, value) = query.split(')').next()?.split_once(':')?;
        let name = name.trim();
        return name.starts_with("--").then(|| (name.to_string(), value.trim().to_string()));
    }).collect();
}

fn withoutComments(source: &str) -> String {
    let mut plain = String::with_capacity(source.len());
    let mut rest = source;
    // a `/*` inside a string is rare, and one in a data address is kept whole by its quotes
    let mut quote: Option<char> = None;
    while let Some(c) = rest.chars().next() {
        if quote.is_none() && rest.starts_with("/*") {
            rest = rest[2..].split_once("*/").map(|(_, after)| after).unwrap_or("");
            plain.push(' ');
            continue;
        }
        match quote {
            Some(open) if c == open => quote = None,
            // an unclosed string ends with its line
            Some(_) if c == '\n' => quote = None,
            None if c == '"' || c == '\'' => quote = Some(c),
            _ => {}
        }
        plain.push(c);
        rest = &rest[c.len_utf8()..];
        if c == '\\' {
            if let Some(next) = rest.chars().next() {
                plain.push(next);
                rest = &rest[next.len_utf8()..];
            }
        }
    }
    return plain;
}

// `head { body }` blocks and `head;` statements at the top level of a source
fn items(source: &str) -> Vec<(&str, Option<&str>)> {
    let mut found = Vec::new();
    let (mut start, mut open, mut depth, mut round) = (0, 0, 0u32, 0i32);
    let (mut quote, mut escaped) = (None, false);
    for (i, c) in source.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match (quote, c) {
            (_, '\\') => escaped = true,
            (Some(end), _) => {
                if c == end || c == '\n' {
                    quote = None;
                }
            }
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') if depth == 0 => round += 1,
            (None, ')') if depth == 0 => round = (round - 1).max(0),
            (None, '{') => {
                if depth == 0 {
                    open = i;
                }
                depth += 1;
            }
            (None, '}') => {
                if depth == 1 {
                    found.push((source[start..open].trim(), Some(&source[open + 1..i])));
                }
                // a stray closing brace is skipped, not an end of everything
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    start = i + 1;
                    round = 0;
                }
            }
            (None, ';') if depth == 0 && round == 0 => {
                found.push((source[start..i].trim(), None));
                start = i + 1;
            }
            _ => {}
        }
    }
    if depth > 0 {
        found.push((source[start..open].trim(), Some(&source[open + 1..])));
    } else if !source[start..].trim().is_empty() {
        found.push((source[start..].trim(), None));
    }
    return found;
}

fn declarations(source: &str, when: &[(String, String)]) -> Vec<Declaration> {
    let when: Rc<[(String, String)]> = when.into();
    return items(source).into_iter().filter_map(|(text, _)| {
        let (name, value) = text.split_once(':')?;
        let name = name.trim();
        // custom properties keep their case, the others have none
        let name = if name.starts_with("--") { name.to_string() } else { name.to_ascii_lowercase() };
        let value = value.trim();
        let strong = value.rfind('!').filter(|at| value[at + 1..].trim().eq_ignore_ascii_case("important"));
        let kept = strong.map(|at| value[..at].trim_end()).unwrap_or(value);
        let isName = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_');
        return isName.then(|| Declaration { name, value: kept.to_string(), important: strong.is_some(), when: when.clone() });
    }).collect();
}

// a media condition; what is not understood is taken as true, like a screen that can do it
fn holds(media: &str, screen: &Screen) -> bool {
    return split(media, ',').iter().any(|query| {
        let negated = query.starts_with("not ");
        let all = query.trim_start_matches("not ").split(" and ").all(|part| {
            let part = part.trim().trim_matches(|c| c == '(' || c == ')');
            let Some((name, value)) = part.split_once(':') else {
                return part != "print";
            };
            let value = value.trim();
            let px = || value.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse::<f32>().ok().map(|size| {
                if value.ends_with("em") { size * 16.0 } else { size }
            });
            return match name.trim() {
                "min-width" => px().is_none_or(|size| screen.width >= size),
                "max-width" => px().is_none_or(|size| screen.width <= size),
                "min-height" => px().is_none_or(|size| screen.height >= size),
                "max-height" => px().is_none_or(|size| screen.height <= size),
                "prefers-color-scheme" => (value == "dark") == screen.dark,
                "prefers-reduced-motion" => value == "no-preference",
                "pointer" | "any-pointer" => value == "fine",
                "hover" | "any-hover" => value == "hover",
                _ => true,
            };
        });
        return all != negated;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Screen = Screen { width: 1000.0, height: 600.0, dark: true };

    fn values(css: &str, selector: &str, state: State, pseudo: Option<&str>) -> Vec<String> {
        let dom = Dom::parse("<body><div class='a b' id='x'><p class='c' data-on='1'>t</p></div></body>");
        let id = crate::selector::Selector::parse(selector).unwrap().query(&dom, 1, false)[0];
        let sheet = Sheet::parse(&[css]);
        return sheet.matching(&dom, id, state, pseudo, &SCREEN).iter().map(|found| found.value.clone()).collect();
    }

    #[test]
    fn strongerRulesComeLast() {
        let css = "#x{v:id} .a{v:class} div{v:tag} .a.b{v:two} .b{v:strong!important} .a{v:later}";
        assert_eq!(values(css, ".a", State::Normal, None), ["tag", "class", "later", "two", "id", "strong"]);
    }

    #[test]
    fn statesAndPseudoElementsAreKeptApart() {
        let css = ".c{v:plain} .c:hover{v:over} .a:hover .c{v:parent} .c:active{v:down} .c::before{v:before} .c:hover::before{v:both}";
        assert_eq!(values(css, ".c", State::Normal, None), ["plain"]);
        assert_eq!(values(css, ".c", State::Hover, None), ["plain", "over", "parent"]);
        assert_eq!(values(css, ".c", State::Active, None), ["plain", "over", "down", "parent"]);
        assert_eq!(values(css, ".c", State::Normal, Some("before")), ["before"]);
        assert_eq!(values(css, ".c", State::Hover, Some("before")), ["before", "both"]);
    }

    #[test]
    fn readsNestingMediaAndMess() {
        let css = "@import url('x;y.css'); /* a { v: comment } */ .a { v: 1; .c { v: nested } &.b { v: and } }
            @media (min-width: 900px) { .c { v: wide } } @media (max-width: 900px) { .c { v: narrow } }
            @media (prefers-color-scheme: light) { .c { v: light } } @keyframes z { from { v: 0 } }
            .c { v: url(data:image/svg+xml;utf8,<a b='{'>) ; color red; :bad; w: \"a;b}\" } } .c { v: after }";
        assert_eq!(values(css, ".c", State::Normal, None), ["wide", "url(data:image/svg+xml;utf8,<a b='{'>)", "\"a;b}\"", "after", "nested"]);
        assert_eq!(values(css, ".a", State::Normal, None), ["1", "and"]);
    }

    #[test]
    fn brokenSheetsNeverPanic() {
        for css in ["", "{", "}", "a{", "a{b", "a{b:", "@", "@media", "@media{", "a{b:c", "'", "a{\"}", "é{é:é}", "a{b:url(}", "\\", "/*", "a:is(", "&{x:y}"] {
            values(css, ".a", State::Normal, None);
        }
    }
}
