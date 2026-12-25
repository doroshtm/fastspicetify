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
}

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
        self.nodes.push(node);
        return self.nodes.len() as NodeId;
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
        let Some(node) = self.nodeMut(id) else {
            return;
        };
        let name = name.to_ascii_lowercase();
        if name == "class" {
            node.classes = value.split_ascii_whitespace().map(str::to_string).collect();
        }
        match node.attributes.iter_mut().find(|(key, _)| *key == name) {
            Some((_, old)) => *old = value.to_string(),
            None => node.attributes.push((name, value.to_string())),
        }
    }

    pub fn removeAttribute(&mut self, id: NodeId, name: &str) {
        if let Some(node) = self.nodeMut(id) {
            node.attributes.retain(|(key, _)| !key.eq_ignore_ascii_case(name));
            if name.eq_ignore_ascii_case("class") {
                node.classes.clear();
            }
        }
    }

    pub fn style(&self, id: NodeId, name: &str) -> Option<&str> {
        return self.node(id)?.style.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str());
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
                if !closed {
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

#[cfg(test)]
mod tests {
    use super::*;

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
