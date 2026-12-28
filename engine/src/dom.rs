pub type NodeId = u32;

#[derive(Clone, Debug, Default)]
pub struct Node {
    // empty for a text node
    pub tag: String,
    pub text: String,
    pub attributes: Vec<(String, String)>,
    pub classes: Vec<String>,
    pub style: Vec<(String, String)>,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
}

impl Node {
    pub fn isElement(&self) -> bool {
        return !self.tag.is_empty();
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        return self.attributes.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str());
    }
}

// the interface as themes see it; ids start at 1 so scripts can use 0 for "no node"
#[derive(Debug, Default)]
pub struct Dom {
    nodes: Vec<Node>,
    // how many nodes the page had before any script
    own: usize,
    // places of nodes nobody can reach any more, for new ones
    unused: Vec<NodeId>,
    // whether `style="…"` counts as the node's own styles: what extensions write needs it, themes are read as before
    pub readsStyles: bool,
    // where the pointer and the keyboard are, for :hover, :active and :focus
    pub hovered: Option<NodeId>,
    pub pressed: Option<NodeId>,
    pub focused: Option<NodeId>,
}

// no page nests this deep, and what walks down one calls itself for each step
const MAX_DEPTH: usize = 160;

const VOID_TAGS: [&str; 10] = ["area", "br", "col", "hr", "img", "input", "link", "meta", "source", "wbr"];

impl Dom {
    pub fn parse(html: &str) -> Self {
        let mut dom = Self::default();
        let holder = dom.create("html");
        dom.setHtml(holder, html);
        dom.own = dom.nodes.len();
        return dom;
    }

    pub fn root(&self) -> NodeId {
        return 1;
    }

    pub fn isAdded(&self, id: NodeId) -> bool {
        return id as usize > self.own;
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        return self.nodes.get((id as usize).checked_sub(1)?);
    }

    fn nodeMut(&mut self, id: NodeId) -> Option<&mut Node> {
        return self.nodes.get_mut((id as usize).checked_sub(1)?);
    }

    fn push(&mut self, node: Node) -> NodeId {
        if let Some(id) = self.unused.pop() {
            self.nodes[id as usize - 1] = node;
            return id;
        }
        self.nodes.push(node);
        return self.nodes.len() as NodeId;
    }

    // how many nodes there are, reachable or not
    pub fn count(&self) -> usize {
        return self.nodes.len() - self.unused.len();
    }

    // what the nodes scripts made hold, in bytes
    pub fn weight(&self) -> usize {
        let pairs = |pairs: &[(String, String)]| pairs.iter().map(|(name, value)| name.len() + value.len() + 48).sum::<usize>();
        return self.nodes.iter().skip(self.own).map(|node| 200 + node.text.len() + pairs(&node.attributes) + pairs(&node.style) + node.children.len() * 4).sum();
    }

    // forgets every node that is neither in the page nor in the same tree as one of `held`; answers which
    pub fn sweep(&mut self, held: &[NodeId]) -> Vec<NodeId> {
        let mut reached = vec![false; self.nodes.len()];
        let mut pending = vec![self.root()];
        pending.extend(held.iter().map(|id| {
            let mut top = *id;
            while let Some(parent) = self.node(top).and_then(|node| node.parent) {
                top = parent;
            }
            return top;
        }));
        while let Some(id) = pending.pop() {
            if let Some(seen) = (id as usize).checked_sub(1).and_then(|index| reached.get_mut(index)).filter(|seen| !**seen) {
                *seen = true;
                pending.extend(&self.nodes[id as usize - 1].children);
            }
        }
        for id in &self.unused {
            reached[*id as usize - 1] = true;
        }
        let gone: Vec<NodeId> = (self.own..self.nodes.len()).filter(|index| !reached[*index]).map(|index| index as NodeId + 1).collect();
        for id in &gone {
            self.nodes[*id as usize - 1] = Node::default();
        }
        self.unused.extend(&gone);
        return gone;
    }

    // how many levels a node is below the top of its tree
    fn depth(&self, id: NodeId) -> usize {
        let mut depth = 0;
        let mut current = self.node(id).and_then(|node| node.parent);
        while let Some(id) = current {
            depth += 1;
            current = self.node(id).and_then(|node| node.parent);
        }
        return depth;
    }

    // how many levels there are below a node
    fn height(&self, id: NodeId) -> usize {
        let mut height = 0;
        let mut pending = vec![(id, 0)];
        while let Some((id, level)) = pending.pop() {
            height = height.max(level);
            pending.extend(self.node(id).map(|node| node.children.as_slice()).unwrap_or_default().iter().map(|child| (*child, level + 1)));
        }
        return height;
    }

    pub fn create(&mut self, tag: &str) -> NodeId {
        return self.push(Node { tag: tag.to_ascii_lowercase(), ..Node::default() });
    }

    pub fn createText(&mut self, text: &str) -> NodeId {
        return self.push(Node { text: text.to_string(), ..Node::default() });
    }

    pub fn contains(&self, ancestor: NodeId, id: NodeId) -> bool {
        let mut current = Some(id);
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            current = self.node(id).and_then(|node| node.parent);
        }
        return false;
    }

    pub fn insert(&mut self, parent: NodeId, child: NodeId, before: NodeId) {
        // a node placed inside itself would make every walk endless
        if self.node(child).is_none() || self.node(parent).is_none() || self.contains(child, parent) {
            return;
        }
        if self.depth(parent) + self.height(child) >= MAX_DEPTH {
            return;
        }
        // before itself is where it already is
        let mut before = before;
        if before == child {
            let siblings = self.node(parent).map(|node| node.children.as_slice()).unwrap_or_default();
            before = siblings.iter().skip_while(|id| **id != child).nth(1).copied().unwrap_or(0);
        }
        self.remove(child);
        if let Some(node) = self.nodeMut(parent) {
            let index = node.children.iter().position(|id| *id == before).unwrap_or(node.children.len());
            node.children.insert(index, child);
        }
        if let Some(node) = self.nodeMut(child) {
            node.parent = Some(parent);
        }
    }

    pub fn remove(&mut self, id: NodeId) {
        let Some(parent) = self.nodeMut(id).and_then(|node| node.parent.take()) else {
            return;
        };
        if let Some(node) = self.nodeMut(parent) {
            node.children.retain(|child| *child != id);
        }
    }

    pub fn elementChildren(&self, id: NodeId) -> impl DoubleEndedIterator<Item = NodeId> + '_ {
        let children = self.node(id).map(|node| node.children.as_slice()).unwrap_or_default();
        return children.iter().copied().filter(|child| self.node(*child).is_some_and(Node::isElement));
    }

    pub fn setAttribute(&mut self, id: NodeId, name: &str, value: &str) {
        let readsStyles = self.readsStyles;
        let Some(node) = self.nodeMut(id) else {
            return;
        };
        let name = name.to_ascii_lowercase();
        if name == "style" && readsStyles {
            node.style = styles(value);
            return;
        }
        if name == "class" {
            node.classes = value.split_ascii_whitespace().map(str::to_string).collect();
        }
        match node.attributes.iter_mut().find(|(key, _)| *key == name) {
            Some((_, old)) => *old = value.to_string(),
            None => node.attributes.push((name, value.to_string())),
        }
    }

    pub fn removeAttribute(&mut self, id: NodeId, name: &str) {
        let readsStyles = self.readsStyles;
        if let Some(node) = self.nodeMut(id) {
            if readsStyles && name.eq_ignore_ascii_case("style") {
                node.style.clear();
            }
            node.attributes.retain(|(key, _)| !key.eq_ignore_ascii_case(name));
            if name.eq_ignore_ascii_case("class") {
                node.classes.clear();
            }
        }
    }

    pub fn style(&self, id: NodeId, name: &str) -> Option<&str> {
        return self.node(id)?.style.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str());
    }

    // a node's own styles, as a page writes them
    pub fn styleText(&self, id: NodeId) -> String {
        let style = self.node(id).map(|node| node.style.as_slice()).unwrap_or_default();
        return style.iter().map(|(name, value)| format!("{name}: {value};")).collect::<Vec<_>>().join(" ");
    }

    // answers whether the style really changed, so writing the same value again costs nothing
    pub fn setStyle(&mut self, id: NodeId, name: &str, value: Option<&str>) -> bool {
        let Some(node) = self.nodeMut(id) else {
            return false;
        };
        let index = node.style.iter().position(|(key, _)| key == name);
        match (index, value) {
            (Some(i), Some(value)) if node.style[i].1 == value => return false,
            (Some(i), Some(value)) => node.style[i].1 = value.to_string(),
            (Some(i), None) => {
                node.style.remove(i);
            }
            (None, Some(value)) => node.style.push((name.to_string(), value.to_string())),
            (None, None) => return false,
        }
        return true;
    }

    pub fn textOf(&self, id: NodeId) -> String {
        let mut text = String::new();
        self.collectText(id, &mut text);
        return text;
    }

    fn collectText(&self, id: NodeId, text: &mut String) {
        if let Some(node) = self.node(id) {
            text.push_str(&node.text);
            for child in &node.children {
                self.collectText(*child, text);
            }
        }
    }

    fn clear(&mut self, id: NodeId) {
        for child in self.nodeMut(id).map(|node| std::mem::take(&mut node.children)).unwrap_or_default() {
            if let Some(node) = self.nodeMut(child) {
                node.parent = None;
            }
        }
    }

    pub fn setText(&mut self, id: NodeId, text: &str) {
        if self.node(id).is_some_and(|node| !node.isElement()) {
            if let Some(node) = self.nodeMut(id) {
                node.text = text.to_string();
            }
            return;
        }
        self.clear(id);
        if !text.is_empty() {
            let child = self.createText(text);
            self.insert(id, child, 0);
        }
    }

    pub fn html(&self, id: NodeId) -> String {
        let mut html = String::new();
        for child in self.node(id).map(|node| node.children.as_slice()).unwrap_or_default() {
            self.writeHtml(*child, &mut html);
        }
        return html;
    }

    fn writeHtml(&self, id: NodeId, html: &mut String) {
        let Some(node) = self.node(id) else {
            return;
        };
        if !node.isElement() {
            html.push_str(&escape(&node.text));
            return;
        }
        html.push_str(&format!("<{}", node.tag));
        for (name, value) in &node.attributes {
            html.push_str(&format!(" {name}=\"{}\"", escape(value)));
        }
        if self.readsStyles && !node.style.is_empty() {
            html.push_str(&format!(" style=\"{}\"", escape(&self.styleText(id))));
        }
        html.push('>');
        if !VOID_TAGS.contains(&node.tag.as_str()) {
            html.push_str(&self.html(id));
            html.push_str(&format!("</{}>", node.tag));
        }
    }

    // enough html for what themes write: tags, attributes, text and comments, never scripts
    pub fn outerHtml(&self, id: NodeId) -> String {
        let mut html = String::new();
        self.writeHtml(id, &mut html);
        return html;
    }

    // the css scripts put in the page themselves
    pub fn styleSheets(&self) -> String {
        let mut css = String::new();
        let mut pending = vec![self.root()];
        while let Some(id) = pending.pop() {
            if self.node(id).is_some_and(|node| node.tag == "style") {
                css.push_str(&self.textOf(id));
                css.push('\n');
            }
            pending.extend(self.elementChildren(id).rev());
        }
        return css;
    }

    pub fn setHtml(&mut self, id: NodeId, html: &str) {
        self.clear(id);
        let base = self.depth(id);
        let mut open = vec![id];
        let mut rest = html;
        while !rest.is_empty() {
            let parent = open[open.len() - 1];
            if let Some(after) = rest.strip_prefix("<!--") {
                rest = after.split_once("-->").map(|(_, after)| after).unwrap_or("");
            } else if let Some(after) = rest.strip_prefix("</") {
                let (name, after) = after.split_once('>').unwrap_or((after, ""));
                let name = name.trim().to_ascii_lowercase();
                if let Some(index) = open.iter().skip(1).rposition(|id| self.node(*id).is_some_and(|n| n.tag == name)) {
                    open.truncate(index + 1);
                }
                rest = after;
            } else if rest.starts_with('<') && rest[1..].starts_with(|c: char| c.is_ascii_alphabetic()) {
                let (child, closed, after) = self.readTag(&rest[1..]);
                self.insert(parent, child, 0);
                // what would go too deep stands beside instead of inside
                if !closed && base + open.len() < MAX_DEPTH {
                    open.push(child);
                }
                rest = after;
            } else {
                let first = rest.chars().next().map_or(1, char::len_utf8);
                let end = rest[first..].find('<').map(|index| index + first).unwrap_or(rest.len());
                let child = self.createText(&unescape(&rest[..end]));
                self.insert(parent, child, 0);
                rest = &rest[end..];
            }
        }
    }

    fn readTag<'a>(&mut self, source: &'a str) -> (NodeId, bool, &'a str) {
        let end = source.find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/').unwrap_or(source.len());
        let id = self.create(&source[..end]);
        let mut closed = VOID_TAGS.contains(&source[..end].to_ascii_lowercase().as_str());
        let mut rest = source[end..].trim_start();
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix('>') {
                return (id, closed, after);
            }
            if let Some(after) = rest.strip_prefix('/') {
                closed = closed || after.starts_with('>');
                rest = after.trim_start();
                continue;
            }
            let end = rest.find(|c: char| c.is_ascii_whitespace() || c == '=' || c == '>' || c == '/').unwrap_or(rest.len());
            // a stray "=" has no name: step over it, or this would never end
            if end == 0 {
                rest = rest[1..].trim_start();
                continue;
            }
            let name = &rest[..end];
            rest = rest[end..].trim_start();
            let mut value = "";
            if let Some(after) = rest.strip_prefix('=') {
                let after = after.trim_start();
                let quote = after.chars().next().filter(|c| *c == '"' || *c == '\'');
                (value, rest) = match quote {
                    Some(quote) => after[1..].split_once(quote).unwrap_or((&after[1..], "")),
                    None => {
                        let end = after.find(|c: char| c.is_ascii_whitespace() || c == '>').unwrap_or(after.len());
                        after.split_at(end)
                    }
                };
                rest = rest.trim_start();
            }
            self.setAttribute(id, name, &unescape(value));
        }
        return (id, true, "");
    }
}

fn escape(text: &str) -> String {
    return text.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
}

fn unescape(text: &str) -> String {
    let text = text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&nbsp;", "\u{a0}");
    return text.replace("&#39;", "'").replace("&bull;", "•").replace("&amp;", "&");
}

// names a drawing spells with capitals, which a page forgets
const SVG_NAMES: [&str; 38] = [
    "attributeName", "baseFrequency", "clipPath", "clipPathUnits", "diffuseConstant", "edgeMode", "feBlend", "feColorMatrix", "feComposite", "feFlood", "feGaussianBlur", "feMerge", "feMergeNode",
    "feOffset", "feTurbulence", "filterUnits", "gradientTransform", "gradientUnits", "kernelMatrix", "lengthAdjust", "linearGradient", "markerHeight", "markerUnits", "markerWidth", "maskContentUnits",
    "maskUnits", "numOctaves", "pathLength", "patternContentUnits", "patternTransform", "patternUnits", "preserveAspectRatio", "primitiveUnits", "radialGradient", "refX", "refY", "stdDeviation", "viewBox",
];
const MAX_SVG: usize = 256 << 10;

// a script's drawing with nothing in it that could make a renderer open a file or an address: written anew from
// what was understood of it. empty if it is no drawing
pub fn plainSvg(source: &str) -> String {
    let mut dom = Dom::default();
    let holder = dom.create("div");
    if source.len() > MAX_SVG {
        return String::new();
    }
    dom.setHtml(holder, source);
    let first = dom.elementChildren(holder).find(|id| dom.node(*id).is_some_and(|node| node.tag == "svg"));
    let mut svg = String::new();
    if let Some(first) = first {
        dom.writeSvg(first, &mut svg);
    }
    return svg;
}

impl Dom {
    fn writeSvg(&self, id: NodeId, svg: &mut String) {
        let Some(node) = self.node(id) else {
            return;
        };
        if !node.isElement() {
            svg.push_str(&escape(&node.text));
            return;
        }
        let known = |name: &str| name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':'));
        if matches!(node.tag.as_str(), "image" | "img" | "feimage" | "foreignobject" | "script" | "iframe" | "object" | "embed" | "a" | "style") || !known(&node.tag) {
            return;
        }
        let spelled = |name: &str| SVG_NAMES.iter().find(|known| known.eq_ignore_ascii_case(name)).map_or(name.to_string(), |known| known.to_string());
        let tag = spelled(&node.tag);
        svg.push_str(&format!("<{tag}"));
        if tag == "svg" {
            svg.push_str(" xmlns=\"http://www.w3.org/2000/svg\"");
        }
        for (name, value) in &node.attributes {
            let link = name.ends_with("href");
            let outside = (link && !value.trim_start().starts_with('#')) || (value.contains("url(") && !value.replace(['"', '\'', ' '], "").split("url(").skip(1).all(|target| target.starts_with('#')));
            if outside || !known(name) || name.starts_with("xmlns") || name.starts_with("on") {
                continue;
            }
            // the only name of another kind a drawing needs
            let name = if link { "href".to_string() } else { spelled(name) };
            svg.push_str(&format!(" {name}=\"{}\"", escape(value)));
        }
        if !node.style.is_empty() && !self.styleText(id).contains("url(") {
            svg.push_str(&format!(" style=\"{}\"", escape(&self.styleText(id))));
        }
        svg.push('>');
        for child in &node.children {
            self.writeSvg(*child, svg);
        }
        svg.push_str(&format!("</{tag}>"));
    }
}

// `color: red; width: 5px`: a semicolon inside brackets or quotes, as in a data address, ends nothing
fn styles(text: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for part in crate::value::split(text, ';') {
        let Some((name, value)) = part.split_once(':') else {
            continue;
        };
        let name = name.trim();
        let name = if name.starts_with("--") { name.to_string() } else { name.to_ascii_lowercase() };
        let value = value.trim().trim_end_matches("!important").trim();
        if !name.is_empty() && !value.is_empty() {
            found.retain(|(known, _)| *known != name);
            found.push((name, value.to_string()));
        }
    }
    return found;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawingsCannotOpenAnything() {
        let svg = plainSvg(r##"<svg viewBox="0 0 24 24" onload="x()"><defs><linearGradient id="g" gradientUnits="userSpaceOnUse"><stop offset="0"/></linearGradient></defs>
            <image href="\\\\server\\share\\x.png"/><image xlink:href="C:/x.svg"/><use href="file.svg#a"/><use xlink:href="#g"/><path fill="url(#g)" d="M0 0"/><path fill="url('file:///x')"/><style>@import url(x)</style></svg>"##);
        for gone in ["server", "C:/", "file", "import", "onload", "<image"] {
            assert!(!svg.contains(gone), "{gone}: {svg}");
        }
        for kept in ["viewBox=", "<linearGradient", "gradientUnits=", "href=\"#g\"", "fill=\"url(#g)\"", "xmlns="] {
            assert!(svg.contains(kept), "{kept}: {svg}");
        }
        assert_eq!(plainSvg("<!DOCTYPE svg [<!ENTITY a SYSTEM 'file:///x'>]><p>x</p>"), "");
        assert!(!plainSvg("<svg><image href=\"&#92;&#92;server\"/><text>&a;</text></svg>").contains("server"));
    }

    #[test]
    fn readsHtmlTheWayThemesWriteIt() {
        let dom = Dom::parse(
            "<body><div class='a b' data-x=1><img src=\"x\"><a href='/p'>Tom &amp; <b>Jerry</b></a></div><!-- no --> <p>end",
        );
        assert_eq!(dom.textOf(dom.root()), "Tom & Jerry end");
        assert!(dom.html(dom.root()).starts_with("<body><div class=\"a b\" data-x=\"1\"><img src=\"x\"><a href=\"/p\">Tom &amp; <b>"));
    }

    #[test]
    fn brokenHtmlEndsAndKeepsWhatItCan() {
        for html in ["<", "<a", "<a =", "<a b='", "</", "</x>", "<!--", "a<b", "<a / b", "<é>", "x<", "<a ==>é"] {
            Dom::parse(html);
        }
    }

    #[test]
    fn aNodeCannotMoveInsideItself() {
        let mut dom = Dom::parse("<body><div></div></body>");
        let body = dom.elementChildren(1).next().unwrap();
        let div = dom.elementChildren(body).next().unwrap();
        dom.insert(div, body, 0);
        assert_eq!(dom.node(body).unwrap().parent, Some(1));
    }
}
