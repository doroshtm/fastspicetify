use std::fmt;

use cssparser::{Parser as CssParser, ToCss, serialize_identifier, serialize_string};
use precomputed_hash::PrecomputedHash;
use selectors::attr::{AttrSelectorOperation, CaseSensitivity, NamespaceConstraint};
use selectors::bloom::BloomFilter;
use selectors::context::{
    MatchingContext, MatchingForInvalidation, MatchingMode, NeedsSelectorFlags, QuirksMode, SelectorCaches,
};
use selectors::matching::{ElementSelectorFlags, matches_selector, matches_selector_list};
use selectors::parser::{self, Combinator, Component, ParseRelative, SelectorImpl, SelectorList, SelectorParseErrorKind};
use selectors::{Element, OpaqueElement};

use crate::dom::{Dom, Node, NodeId};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Atom(String);

impl From<&str> for Atom {
    fn from(text: &str) -> Self {
        return Self(text.to_string());
    }
}

impl AsRef<str> for Atom {
    fn as_ref(&self) -> &str {
        return &self.0;
    }
}

impl PrecomputedHash for Atom {
    fn precomputed_hash(&self) -> u32 {
        // fnv-1a
        return self.0.bytes().fold(0x811c9dc5, |hash, byte| (hash ^ byte as u32).wrapping_mul(0x01000193));
    }
}

impl ToCss for Atom {
    fn to_css<W: fmt::Write>(&self, dest: &mut W) -> fmt::Result {
        return serialize_identifier(&self.0, dest);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttributeValue(String);

impl From<&str> for AttributeValue {
    fn from(text: &str) -> Self {
        return Self(text.to_string());
    }
}

impl AsRef<str> for AttributeValue {
    fn as_ref(&self) -> &str {
        return &self.0;
    }
}

impl ToCss for AttributeValue {
    fn to_css<W: fmt::Write>(&self, dest: &mut W) -> fmt::Result {
        return serialize_string(&self.0, dest);
    }
}

// what the pointer does to the node a style is asked for, and so to everything around it
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum State {
    #[default]
    Normal,
    Hover,
    Active,
}

// states like :hover
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateName(String);

impl ToCss for StateName {
    fn to_css<W: fmt::Write>(&self, dest: &mut W) -> fmt::Result {
        return write!(dest, ":{}", self.0);
    }
}

impl parser::NonTSPseudoClass for StateName {
    fn is_active_or_hover(&self) -> bool {
        return self.0 == "hover" || self.0 == "active";
    }

    fn is_user_action_state(&self) -> bool {
        return self.is_active_or_hover() || self.0.starts_with("focus");
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pseudo(String);

impl ToCss for Pseudo {
    fn to_css<W: fmt::Write>(&self, dest: &mut W) -> fmt::Result {
        return write!(dest, "::{}", self.0);
    }
}

impl parser::PseudoElement for Pseudo {}

#[derive(Clone, Debug)]
pub struct Names;

impl SelectorImpl for Names {
    type ExtraMatchingData<'a> = ();
    type AttrValue = AttributeValue;
    type Identifier = Atom;
    type LocalName = Atom;
    type NamespaceUrl = Atom;
    type NamespacePrefix = Atom;
    type BorrowedNamespaceUrl = Atom;
    type BorrowedLocalName = Atom;
    type NonTSPseudoClass = StateName;
    type PseudoElement = Pseudo;
}

struct Reader;

impl<'i> parser::Parser<'i> for Reader {
    type Impl = Names;
    type Error = SelectorParseErrorKind;

    fn parse_is_and_where(&self) -> bool {
        return true;
    }

    fn parse_has(&self) -> bool {
        return true;
    }

    fn parse_nth_child_of(&self) -> bool {
        return true;
    }

    fn parse_non_ts_pseudo_class(&self, name: &str) -> Result<StateName, cssparser::ParseError<Self::Error>> {
        return Ok(StateName(name.to_ascii_lowercase()));
    }

    fn parse_pseudo_element(&self, name: &str) -> Result<Pseudo, cssparser::ParseError<Self::Error>> {
        return Ok(Pseudo(name.to_ascii_lowercase()));
    }
}

#[derive(Clone, Copy, Debug)]
struct Position<'a> {
    dom: &'a Dom,
    id: NodeId,
    // the node the pointer is on, and what it does there
    pointed: Option<(NodeId, State)>,
}

impl<'a> Position<'a> {
    fn node(&self) -> &'a Node {
        return self.dom.node(self.id).expect("a position is only made for a node that exists");
    }

    fn sibling(&self, step: isize) -> Option<Self> {
        let siblings = &self.dom.node(self.node().parent?)?.children;
        let mut index = siblings.iter().position(|id| *id == self.id)?;
        // over the words between, to the next element
        loop {
            index = index.checked_add_signed(step)?;
            let id = *siblings.get(index)?;
            if self.dom.node(id).is_some_and(Node::isElement) {
                return Some(Self { id, ..*self });
            }
        }
    }
}

impl Element for Position<'_> {
    type Impl = Names;

    fn opaque(&self) -> OpaqueElement {
        return OpaqueElement::new(self.node());
    }

    fn parent_element(&self) -> Option<Self> {
        return self.node().parent.map(|id| Self { id, ..*self });
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        return self.sibling(-1);
    }

    fn next_sibling_element(&self) -> Option<Self> {
        return self.sibling(1);
    }

    fn first_element_child(&self) -> Option<Self> {
        return self.dom.elementChildren(self.id).next().map(|id| Self { id, ..*self });
    }

    fn has_local_name(&self, name: &Atom) -> bool {
        return self.node().tag == name.0;
    }

    fn is_same_type(&self, other: &Self) -> bool {
        return self.node().tag == other.node().tag;
    }

    fn attr_matches(
        &self,
        _space: &NamespaceConstraint<&Atom>,
        name: &Atom,
        operation: &AttrSelectorOperation<&AttributeValue>,
    ) -> bool {
        return self.node().attribute(&name.0).is_some_and(|value| operation.eval_str(value));
    }

    fn has_id(&self, id: &Atom, case: CaseSensitivity) -> bool {
        return self.node().attribute("id").is_some_and(|value| case.eq(value.as_bytes(), id.0.as_bytes()));
    }

    fn has_class(&self, name: &Atom, case: CaseSensitivity) -> bool {
        return self.node().classes.iter().any(|class| case.eq(class.as_bytes(), name.0.as_bytes()));
    }

    fn match_non_ts_pseudo_class(&self, name: &StateName, _context: &mut MatchingContext<Names>) -> bool {
        let around = |node: Option<NodeId>| node.is_some_and(|node| self.dom.contains(self.id, node));
        let has = |attribute: &str| self.node().attribute(attribute).is_some();
        match name.0.as_str() {
            "hover" if around(self.dom.hovered) => return true,
            "active" if around(self.dom.pressed) => return true,
            "focus" | "focus-visible" => return self.dom.focused == Some(self.id),
            "focus-within" => return around(self.dom.focused),
            "disabled" => return has("disabled"),
            "enabled" => return !has("disabled"),
            "checked" => return has("checked") || has("selected"),
            "link" | "any-link" => return self.is_link(),
            _ => {}
        }
        let Some((node, state)) = self.pointed else {
            return false;
        };
        let wanted = match name.0.as_str() {
            "hover" => state >= State::Hover,
            "active" => state == State::Active,
            _ => false,
        };
        return wanted && self.dom.contains(self.id, node);
    }

    fn match_pseudo_element(&self, _pseudo: &Pseudo, _context: &mut MatchingContext<Names>) -> bool {
        // the rule was already chosen by its pseudo-element
        return true;
    }

    fn is_empty(&self) -> bool {
        return self.node().children.iter().all(|id| {
            self.dom.node(*id).is_none_or(|child| !child.isElement() && child.text.is_empty())
        });
    }

    fn is_root(&self) -> bool {
        return self.id == self.dom.root();
    }

    fn is_link(&self) -> bool {
        return self.node().tag == "a" && self.node().attribute("href").is_some();
    }

    fn is_html_element_in_html_document(&self) -> bool {
        return true;
    }

    fn has_namespace(&self, space: &Atom) -> bool {
        return space.0.is_empty();
    }

    fn apply_selector_flags(&self, _flags: ElementSelectorFlags) {}

    fn add_element_unique_hashes(&self, _filter: &mut BloomFilter) -> bool {
        return false;
    }

    // what follows only exists in pages with shadow trees, which themes never see
    fn parent_node_is_shadow_root(&self) -> bool {
        return false;
    }

    fn containing_shadow_host(&self) -> Option<Self> {
        return None;
    }

    fn is_pseudo_element(&self) -> bool {
        return false;
    }

    fn is_html_slot_element(&self) -> bool {
        return false;
    }

    fn has_custom_state(&self, _name: &Atom) -> bool {
        return false;
    }

    fn imported_part(&self, _name: &Atom) -> Option<Atom> {
        return None;
    }

    fn is_part(&self, _name: &Atom) -> bool {
        return false;
    }
}

#[derive(Clone, Debug)]
pub struct Selector(SelectorList<Names>);

impl Selector {
    pub fn parse(text: &str) -> Option<Self> {
        if crate::value::isTooDeep(text) {
            return None;
        }
        let mut input = CssParser::new(text);
        let list = SelectorList::parse(&Reader, &mut input, ParseRelative::No).ok()?;
        return input.is_exhausted().then_some(Self(list));
    }

    pub fn matches(&self, dom: &Dom, id: NodeId, scope: Option<NodeId>) -> bool {
        if !dom.node(id).is_some_and(Node::isElement) {
            return false;
        }
        let mut caches = SelectorCaches::default();
        return self.matchesWith(dom, id, scope, &mut caches);
    }

    fn matchesWith(&self, dom: &Dom, id: NodeId, scope: Option<NodeId>, caches: &mut SelectorCaches) -> bool {
        let mut context = MatchingContext::new(
            MatchingMode::Normal,
            None,
            caches,
            QuirksMode::NoQuirks,
            NeedsSelectorFlags::No,
            MatchingForInvalidation::No,
        );
        context.scope_element = scope.and_then(|id| dom.node(id)).map(OpaqueElement::new);
        return matches_selector_list(&self.0, Position { dom, id, pointed: None }, &mut context);
    }

    // everything below `root` that matches, in page order
    pub fn query(&self, dom: &Dom, root: NodeId, all: bool) -> Vec<NodeId> {
        return self.queryUntil(dom, root, all, None);
    }

    // the same, ending early once its time is over
    pub fn queryUntil(&self, dom: &Dom, root: NodeId, all: bool, limit: Option<std::time::Instant>) -> Vec<NodeId> {
        let mut found = Vec::new();
        let mut caches = SelectorCaches::default();
        let mut pending: Vec<NodeId> = dom.elementChildren(root).rev().collect();
        while let Some(id) = pending.pop() {
            if limit.is_some_and(|limit| std::time::Instant::now() > limit) {
                break;
            }
            if self.matchesWith(dom, id, Some(root), &mut caches) {
                found.push(id);
                if !all {
                    break;
                }
            }
            pending.extend(dom.elementChildren(id).rev());
        }
        return found;
    }
}

// one selector of a stylesheet's rule
#[derive(Clone, Debug)]
pub struct Rule(parser::Selector<Names>);

impl Rule {
    pub fn parseList(text: &str) -> Option<Vec<Self>> {
        let Selector(list) = Selector::parse(text)?;
        return Some(list.slice().iter().cloned().map(Self).collect());
    }

    pub fn specificity(&self) -> u32 {
        return self.0.specificity();
    }

    pub fn pseudo(&self) -> Option<&str> {
        return self.0.pseudo_element().map(|pseudo| pseudo.0.as_str());
    }

    // the class, id or tag a node must have for this rule: `.a`, `#a` or `a`
    pub fn key(&self) -> Option<String> {
        let mut parts = self.0.iter();
        loop {
            let mut tag = None;
            for part in &mut parts {
                match part {
                    Component::ID(name) => return Some(format!("#{}", name.0)),
                    Component::Class(name) => return Some(format!(".{}", name.0)),
                    Component::LocalName(name) => tag = Some(name.lower_name.0.clone()),
                    _ => {}
                }
            }
            // a pseudo-element stands before the node it belongs to
            if tag.is_some() || parts.next_sequence() != Some(Combinator::PseudoElement) {
                return tag;
            }
        }
    }

    pub fn matches(&self, dom: &Dom, id: NodeId, state: State) -> bool {
        let mode = if self.0.has_pseudo_element() { MatchingMode::ForStatelessPseudoElement } else { MatchingMode::Normal };
        let mut caches = SelectorCaches::default();
        let mut context = MatchingContext::new(
            mode,
            None,
            &mut caches,
            QuirksMode::NoQuirks,
            NeedsSelectorFlags::No,
            MatchingForInvalidation::No,
        );
        return matches_selector(&self.0, 0, None, Position { dom, id, pointed: Some((id, state)) }, &mut context);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<body><nav id="top" class="Root__globalNav x"><header data-testid="topbar"><button aria-label="A"></button>
<button data-testid="user-widget-link"></button></header></nav><div class="main-view" style="--x: 1"><p>one</p><p>two</p><p></p></div></body>"#;

    fn count(selector: &str) -> usize {
        let dom = Dom::parse(PAGE);
        return Selector::parse(selector).expect(selector).query(&dom, dom.root(), true).len();
    }

    #[test]
    fn matchesWhatThemesAskFor() {
        for (selector, expected) in [
            ("button", 2),
            ("#top > header button:first-child", 1),
            ("[data-testid=\"topbar\"] > button, .nothing", 2),
            (".main-view > p:nth-child(2n)", 1),
            ("p:not(:empty)", 2),
            ("nav:has([data-testid=\"user-widget-link\"]) + .main-view", 1),
            ("div[class*=\"view\"]:is(.main-view, .other)", 1),
            ("p ~ p", 2),
            ("button:hover", 0),
            (".MAIN-VIEW", 0),
        ] {
            assert_eq!(count(selector), expected, "{selector}");
        }
    }

    #[test]
    fn refusesBrokenSelectors() {
        for selector in ["", ">", ".", "a,", "a )"] {
            assert!(Selector::parse(selector).is_none(), "{selector}");
        }
        assert!(Selector::parse(&(":is(".repeat(5000) + "a" + &")".repeat(5000))).is_none());
    }
}
