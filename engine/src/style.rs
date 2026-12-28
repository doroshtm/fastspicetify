// what a theme's css comes to for each part of the interface
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use crate::css::{Declaration, Screen, Sheet};
use crate::dom::{Dom, NodeId};
use crate::flow::Flow;
use crate::selector::{Selector, State};
use crate::value::{Color, Length, Units, color, function, length, number, split};

const BASE: &str = include_str!("../../runtime/base.css");
// a variable that names itself, or grows without end, comes to nothing
const MAX_DEPTH: u32 = 24;
const MAX_VALUE: usize = 128 << 10;
// nodes a script added that may be drawn
const MAX_ADDED: u32 = 48;

#[derive(Clone, Debug, PartialEq)]
pub enum Image {
    None,
    // the angle css counts clockwise from up, and colours at 0.0 to 1.0
    Gradient { angle: f32, stops: Vec<(Color, f32)> },
    Url(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
    pub inset: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filter {
    pub blur: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub saturate: f32,
    pub grayscale: f32,
    pub opacity: f32,
}

impl Default for Filter {
    fn default() -> Self {
        return Self { blur: 0.0, brightness: 1.0, contrast: 1.0, saturate: 1.0, grayscale: 0.0, opacity: 1.0 };
    }
}

// only what the theme sets is set: the rest stays as spotifast draws it
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub color: Option<Color>,
    pub fill: Option<Color>,
    pub background: Option<Color>,
    pub image: Option<Image>,
    pub opacity: Option<f32>,
    pub hidden: bool,
    // hidden by a rule of its own, not by one for something around it
    pub hiddenHere: bool,
    pub zIndex: Option<i32>,
    // the picture whose shape cuts this out
    pub mask: Option<String>,
    // top left, top right, bottom right, bottom left
    pub radius: Option<[Length; 4]>,
    // top, right, bottom, left, here and in what follows
    pub borderWidth: [Option<f32>; 4],
    pub borderColor: [Option<Color>; 4],
    pub shadows: Option<Vec<Shadow>>,
    pub padding: [Option<Length>; 4],
    pub margin: [Option<Length>; 4],
    pub gap: Option<f32>,
    pub width: Option<Length>,
    pub height: Option<Length>,
    pub minWidth: Option<Length>,
    pub maxWidth: Option<Length>,
    pub minHeight: Option<Length>,
    pub maxHeight: Option<Length>,
    pub fontSize: Option<f32>,
    pub fontWeight: Option<u16>,
    // the whole list, in the order the theme prefers
    pub fontFamily: Option<String>,
    pub letterSpacing: Option<f32>,
    pub uppercase: Option<bool>,
    pub underline: Option<bool>,
    pub scale: Option<f32>,
    pub filter: Option<Filter>,
    pub backdrop: Option<Filter>,
    pub content: Option<String>,
    // seconds a colour change takes
    pub transition: Option<f32>,
    // a slider's colours: Spotify's bar is drawn from variables of these names
    pub barTrack: Option<Color>,
    pub barFill: Option<Color>,
    pub barLive: Option<Color>,
    // how it is laid out, read only for what a script draws itself
    pub flow: Option<Box<Flow>>,
}

impl Style {
    // the one colour a flat fill needs: a gradient's middle where there is one
    pub fn flat(&self) -> Option<Color> {
        if let Some(Image::Gradient { stops, .. }) = &self.image {
            let middle = stops.get(stops.len() / 2).map(|(color, _)| *color)?;
            return Some(self.background.map(|behind| over(middle, behind)).unwrap_or(middle));
        }
        return self.background;
    }

    pub fn border(&self) -> Option<(f32, Color)> {
        let width = self.borderWidth.iter().flatten().copied().fold(0.0, f32::max);
        let color = self.borderColor.iter().flatten().next().copied().or(self.color)?;
        return (width > 0.0 && color[3] > 0).then_some((width, color));
    }
}

// what a theme draws in place of one of Spotify's icons
#[derive(Clone, Debug, PartialEq)]
pub enum Glyph {
    // a picture's shape, filled with the colour
    Shape(String),
    Picture(String),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    pub glyph: Glyph,
    pub color: Option<Color>,
    // the button itself is cut to the shape: there is nothing behind it
    pub bare: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    // the theme takes this control away: not said of one that only goes with a whole panel, since those are
    // built differently here
    pub gone: bool,
    pub icon: Option<Icon>,
    pub normal: Style,
    pub hover: Style,
    pub active: Style,
    pub before: Option<Style>,
    pub after: Option<Style>,
}

// every named part's style, worked out once and then only read
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Styles {
    parts: BTreeMap<String, Part>,
}

impl Styles {
    pub fn part(&self, name: &str) -> Option<&Part> {
        return self.parts.get(name);
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        return self.parts.keys().map(String::as_str);
    }
}

// a colour laid on another
fn over(top: Color, below: Color) -> Color {
    let (a, b) = (top[3] as f32 / 255.0, below[3] as f32 / 255.0);
    let alpha = a + b * (1.0 - a);
    let channel = |i: usize| if alpha > 0.0 { ((top[i] as f32 * a + below[i] as f32 * b * (1.0 - a)) / alpha).round() as u8 } else { 0 };
    return [channel(0), channel(1), channel(2), (alpha * 255.0).round() as u8];
}

fn blend(from: Color, to: Color, t: f32) -> Color {
    // through premultiplied colours, so fading from nothing does not pass through black
    let (a, b) = (from[3] as f32 * (1.0 - t), to[3] as f32 * t);
    let alpha = a + b;
    let channel = |i: usize| if alpha > 0.0 { ((from[i] as f32 * a + to[i] as f32 * b) / alpha).round() as u8 } else { to[i] };
    return [channel(0), channel(1), channel(2), alpha.round() as u8];
}

impl Style {
    // another box over the whole of this one
    fn lay(&mut self, above: &Style) {
        if let Some(color) = above.background.filter(|color| color[3] > 0) {
            self.background = Some(over(color, self.background.unwrap_or([0; 4])));
            // what lies under a solid box is not seen
            if color[3] > 200 {
                self.image = None;
            }
        }
        if above.image.as_ref().is_some_and(|image| *image != Image::None) {
            self.image = above.image.clone();
        }
        self.radius = above.radius.or(self.radius);
        self.shadows = above.shadows.clone().filter(|shadows| !shadows.is_empty()).or(self.shadows.take());
        for i in 0..4 {
            if above.borderWidth[i].is_some_and(|width| width > 0.0) {
                (self.borderWidth[i], self.borderColor[i]) = (above.borderWidth[i], above.borderColor[i].or(self.borderColor[i]));
            }
            self.margin[i] = above.margin[i].filter(|margin| margin.of(100.0) > 0.0).or(self.margin[i]);
        }
        self.opacity = match (self.opacity, above.opacity) {
            (Some(below), Some(above)) => Some(below * above),
            (below, above) => above.or(below),
        };
        self.hidden |= above.hidden;
        self.color = above.color.or(self.color);
        self.width = above.width.or(self.width);
        self.height = above.height.or(self.height);
        self.minHeight = above.minHeight.or(self.minHeight);
    }

    // this style with its colours part of the way from another's
    fn fadeFrom(&mut self, from: &Style, t: f32) {
        let pairs = [(&mut self.color, from.color), (&mut self.fill, from.fill), (&mut self.background, from.background)];
        for (to, from) in pairs {
            if let (Some(to), Some(from)) = (to, from) {
                *to = blend(from, *to, t);
            }
        }
        for (to, from) in self.borderColor.iter_mut().zip(from.borderColor) {
            if let (Some(to), Some(from)) = (to, from) {
                *to = blend(from, *to, t);
            }
        }
        if let (Some(Image::Gradient { stops, .. }), Some(Image::Gradient { stops: old, .. })) = (&mut self.image, &from.image) {
            for (to, from) in stops.iter_mut().zip(old) {
                to.0 = blend(from.0, to.0, t);
            }
        }
    }
}

impl Styles {
    // some of Spotify's panels are two boxes, one filling the other: here each is one
    pub(crate) fn joinPanels(&mut self) {
        for (name, outer, inner) in [("main", "main", "main-container"), ("right-panel", "right-panel", "right-panel-content"), ("player", "player-area", "player")] {
            let (Some(outer), Some(inner)) = (self.parts.get(outer), self.parts.get(inner)) else {
                continue;
            };
            let mut joined = outer.clone();
            for (below, above) in [(&mut joined.normal, &inner.normal), (&mut joined.hover, &inner.hover), (&mut joined.active, &inner.active)] {
                below.lay(above);
            }
            self.parts.insert(name.to_string(), joined);
        }
    }

    // a theme that clears Spotify's page to show something behind it clears the panels too: here they have
    // colours of their own, which stay only if the theme gives them
    pub(crate) fn clearPanels(&mut self, panels: &[(&str, Option<Color>)]) {
        let clear = |part: Option<&Part>| part.and_then(|part| part.normal.background).is_some_and(|color| color[3] == 0);
        if !clear(self.parts.get("main")) {
            return;
        }
        for (name, own) in panels {
            let Some(part) = self.parts.get_mut(*name) else {
                continue;
            };
            for style in [&mut part.normal, &mut part.hover, &mut part.active] {
                if style.background == *own && style.image.is_none() {
                    style.background = Some([0; 4]);
                }
            }
        }
    }

    // the styles on the way from one song's to the next
    pub fn mixed(from: &Styles, to: &Styles, t: f32) -> Styles {
        let mut mixed = to.clone();
        for (name, part) in &mut mixed.parts {
            if let Some(old) = from.parts.get(name) {
                part.normal.fadeFrom(&old.normal, t);
                part.hover.fadeFrom(&old.hover, t);
                part.active.fadeFrom(&old.active, t);
            }
        }
        return mixed;
    }
}

// a node a script added, with everything it takes to draw it
#[derive(Clone, Debug, Default)]
pub struct Look {
    pub normal: Style,
    pub before: Option<Style>,
    pub after: Option<Style>,
}

type Slot = (NodeId, State, Option<&'static str>);

// keeps what matched, so a colour change only works the values out again
#[derive(Debug)]
pub struct Styler {
    sheet: Sheet,
    matched: HashMap<Slot, Rc<Vec<Declaration>>>,
    screen: Option<Screen>,
}

struct Values<'a> {
    dom: &'a Dom,
    styler: &'a Styler,
    state: State,
    screen: Screen,
    // values the scheme and the script give the page as a whole
    root: &'a dyn Fn(&str) -> Option<String>,
    // the script brought player buttons of its own, which are not drawn here: the app's own stay
    rebuilt: bool,
    // parts share most of the nodes above them, and most of their variables
    done: RefCell<HashMap<NodeId, Style>>,
    known: RefCell<HashMap<(NodeId, String), Option<String>>>,
    // layout is worked out too
    full: bool,
}

impl Styler {
    pub fn new(css: &str) -> Self {
        return Self { sheet: Sheet::parse(&[BASE, css]), matched: HashMap::new(), screen: None };
    }

    // the page's nodes or attributes changed: other rules may match now
    pub fn forget(&mut self) {
        self.matched.clear();
    }

    pub fn styles(&mut self, dom: &Dom, screen: Screen, root: &dyn Fn(&str) -> Option<String>) -> Styles {
        let same = self.screen.is_some_and(|old| old.dark == screen.dark && (old == screen || !self.sheet.dependsOnSize()));
        if !same {
            self.forget();
            self.screen = Some(screen);
        }
        let mut found: Vec<(String, NodeId)> = Vec::new();
        let mut added = 0;
        let mut pending = vec![dom.root()];
        while let Some(id) = pending.pop() {
            let node = dom.node(id);
            if let Some(name) = node.and_then(|node| node.attribute("data-part")) {
                found.push((name.to_string(), id));
            } else if let Some(node) = node.filter(|_| dom.isAdded(id) && added < MAX_ADDED) {
                // what a script puts in the page goes by the id or class it gives it
                let class = || node.classes.first().map(|class| format!(".{class}"));
                // the last of several alike lies over the others, and the last is met first
                let name = node.attribute("id").map(|id| format!("#{id}")).or_else(class);
                if let Some(name) = name.filter(|name| !found.iter().any(|(known, _)| known == name)) {
                    found.push((name, id));
                    added += 1;
                }
            }
            pending.extend(dom.elementChildren(id));
        }
        for (_, id) in &found {
            self.matchAround(dom, *id, screen);
            for inner in insideIcon(dom, *id) {
                for pseudo in [None, Some("before"), Some("after")] {
                    self.matchSlot(dom, (inner, State::Normal, pseudo), screen);
                }
            }
        }

        let buttons = Selector::parse(".main-nowPlayingBar-container button").map(|selector| selector.query(dom, dom.root(), true));
        let rebuilt = buttons.unwrap_or_default().into_iter().any(|id| dom.isAdded(id));
        let mut parts = BTreeMap::new();
        for state in [State::Normal, State::Hover, State::Active] {
            let values = Values { dom, styler: self, state, screen, root, rebuilt, done: RefCell::default(), known: RefCell::default(), full: false };
            for (name, id) in &found {
                let part: &mut Part = parts.entry(name.clone()).or_default();
                match state {
                    State::Normal => {
                        part.normal = values.style(*id, None);
                        if name == "progress" {
                            let bar = |name: &str| values.variable(*id, None, name, 0).and_then(|value| color(&value));
                            part.normal.barTrack = bar("--bg-color");
                            part.normal.barFill = bar("--fg-color");
                            part.normal.barLive = bar("--is-active-fg-color");
                        }
                        part.before = values.pseudo(*id, "before");
                        part.after = values.pseudo(*id, "after");
                        part.gone = values.gone(*id);
                        if name != "progress-handle" && values.rebuilt && dom.node(*id).is_some_and(|node| node.tag == "button") {
                            part.gone = false;
                        }
                        part.icon = values.icon(*id);
                    }
                    State::Hover => part.hover = values.style(*id, None),
                    State::Active => part.active = values.style(*id, None),
                }
            }
        }
        return Styles { parts };
    }

    // whether anything looks different under the pointer
    pub fn followsPointer(&self) -> bool {
        return self.sheet.followsPointer();
    }

    // everything about the nodes a script added, which the app draws box by box
    // none if there is not enough time for all of them
    pub fn looks(&mut self, dom: &Dom, screen: Screen, root: &dyn Fn(&str) -> Option<String>, nodes: &[NodeId], limit: std::time::Instant) -> Option<HashMap<NodeId, Look>> {
        if self.screen != Some(screen) {
            self.forget();
            self.screen = Some(screen);
        }
        for id in nodes {
            if std::time::Instant::now() > limit {
                return None;
            }
            let mut current = Some(*id);
            while let Some(id) = current {
                self.matchSlot(dom, (id, State::Normal, None), screen);
                current = dom.node(id).and_then(|node| node.parent);
            }
            self.matchSlot(dom, (*id, State::Normal, Some("before")), screen);
            self.matchSlot(dom, (*id, State::Normal, Some("after")), screen);
        }
        let values = Values { dom, styler: self, state: State::Normal, screen, root, rebuilt: false, done: RefCell::default(), known: RefCell::default(), full: true };
        return nodes.iter().map(|id| {
            if std::time::Instant::now() > limit {
                return None;
            }
            let look = Look { normal: values.style(*id, None), before: values.pseudo(*id, "before"), after: values.pseudo(*id, "after") };
            return Some((*id, look));
        }).collect();
    }

    fn matchAround(&mut self, dom: &Dom, part: NodeId, screen: Screen) {
        let mut current = Some(part);
        while let Some(id) = current {
            // hovering a part says nothing new about rules without a state, but its ancestors are hovered too
            for state in [State::Normal, State::Hover, State::Active] {
                self.matchSlot(dom, (id, state, None), screen);
            }
            current = dom.node(id).and_then(|node| node.parent);
        }
        self.matchSlot(dom, (part, State::Normal, Some("before")), screen);
        self.matchSlot(dom, (part, State::Normal, Some("after")), screen);
    }

    fn matchSlot(&mut self, dom: &Dom, slot: Slot, screen: Screen) {
        if !self.matched.contains_key(&slot) {
            let (id, state, pseudo) = slot;
            let found = self.sheet.matching(dom, id, state, pseudo, &screen).into_iter().cloned().collect();
            self.matched.insert(slot, Rc::new(found));
        }
    }
}

// the nodes of a button that may carry its icon
fn insideIcon(dom: &Dom, id: NodeId) -> Vec<NodeId> {
    let mut inside = Vec::new();
    if dom.node(id).is_some_and(|node| node.attribute("data-icon").is_some()) {
        let mut pending: Vec<NodeId> = dom.elementChildren(id).collect();
        while let Some(id) = pending.pop() {
            pending.extend(dom.elementChildren(id));
            inside.push(id);
        }
    }
    return inside;
}

impl Values<'_> {
    fn gone(&self, id: NodeId) -> bool {
        let mut current = Some(id);
        while let Some(id) = current {
            let Some(node) = self.dom.node(id).filter(|node| node.attribute("data-frame").is_none()) else {
                return false;
            };
            if self.style(id, None).hiddenHere {
                return true;
            }
            current = node.parent;
        }
        return false;
    }

    fn icon(&self, id: NodeId) -> Option<Icon> {
        let button = self.dom.node(id).filter(|node| node.attribute("data-icon").is_some())?;
        let inside = insideIcon(self.dom, id);
        let shape = |style: &Style| {
            let color = style.flat().filter(|color| color[3] > 0)?;
            return Some(Icon { glyph: Glyph::Shape(style.mask.clone()?), color: Some(color), bare: false });
        };
        // a mask on the button or on its icon cuts out what it is filled with
        for node in std::iter::once(id).chain(inside.iter().copied()) {
            if let Some(icon) = shape(&self.style(node, None)) {
                return Some(Icon { bare: node == id, ..icon });
            }
        }
        if button.tag == "img" {
            let content = self.style(id, None).content?;
            let Image::Url(url) = image(&content)? else {
                return None;
            };
            return Some(Icon { glyph: Glyph::Picture(url), color: None, bare: false });
        }
        // what is added before or after stands in for the icon only where the icon itself is put away
        let away = inside.iter().filter(|id| self.dom.node(**id).is_some_and(|node| node.tag == "svg")).any(|id| {
            let style = self.style(*id, None);
            let none = |length: Option<Length>| length.is_some_and(|length| length.of(16.0) < 1.0);
            let clear = |color: Option<Color>| color.is_some_and(|color| color[3] == 0);
            return style.hidden || style.opacity == Some(0.0) || none(style.width) || none(style.height) || clear(style.fill) || clear(style.color);
        });
        if !away {
            return None;
        }
        for id in std::iter::once(id).chain(inside) {
            for style in ["before", "after"].into_iter().filter_map(|name| self.pseudo(id, name)) {
                if style.opacity == Some(0.0) {
                    continue;
                }
                if let Some(icon) = shape(&style) {
                    return Some(icon);
                }
                // only a drawing: other pictures are often sheets of many icons
                if let Some(Image::Url(url)) = style.image.as_ref().filter(|image| matches!(image, Image::Url(url) if url.contains("svg"))) {
                    return Some(Icon { glyph: Glyph::Picture(url.clone()), color: None, bare: false });
                }
                let text = unescape(style.content.as_deref().unwrap_or_default());
                let sign = text.chars().next().is_some_and(|c| !c.is_ascii());
                if sign && text.chars().count() <= 3 {
                    return Some(Icon { glyph: Glyph::Text(text), color: style.color, bare: false });
                }
            }
        }
        return None;
    }

    // whether the @container style() rules around a declaration hold here
    fn holds(&self, id: NodeId, declaration: &Declaration, depth: u32) -> bool {
        return declaration.when.iter().all(|(name, wanted)| {
            let value = (depth < MAX_DEPTH).then(|| self.lookUp(id, None, name, depth + 1)).flatten();
            return value.is_some_and(|value| value.trim().eq_ignore_ascii_case(wanted));
        });
    }

    fn declared(&self, id: NodeId, pseudo: Option<&'static str>) -> &[Declaration] {
        return self.styler.matched.get(&(id, self.state, pseudo)).map(|found| found.as_slice()).unwrap_or_default();
    }

    // a custom property's value where it is used: the nearest node that sets it
    fn variable(&self, id: NodeId, pseudo: Option<&'static str>, name: &str, depth: u32) -> Option<String> {
        // inside a circle the answer depends on where it was entered, so only fresh questions are kept
        if pseudo.is_none() && depth == 0 {
            let key = (id, name.to_string());
            if let Some(known) = self.known.borrow().get(&key) {
                return known.clone();
            }
            let value = self.lookUp(id, None, name, 0);
            self.known.borrow_mut().insert(key, value.clone());
            return value;
        }
        return self.lookUp(id, pseudo, name, depth);
    }

    fn lookUp(&self, id: NodeId, pseudo: Option<&'static str>, name: &str, depth: u32) -> Option<String> {
        if let Some(pseudo) = pseudo {
            if let Some(found) = self.declared(id, Some(pseudo)).iter().rev().find(|found| found.name == name && self.holds(id, found, depth)) {
                return self.replace(id, Some(pseudo), &found.value, depth + 1);
            }
        }
        let mut current = Some(id);
        while let Some(id) = current {
            let found = self.declared(id, None).iter().rev().find(|found| found.name == name && self.holds(id, found, depth));
            // a script's own value stands between ordinary and important rules
            let inline = self.dom.style(id, name);
            let value = match (found, inline) {
                (Some(found), _) if found.important => Some(found.value.as_str()),
                (_, Some(inline)) => Some(inline),
                (Some(found), None) => Some(found.value.as_str()),
                (None, None) => None,
            };
            if let Some(value) = value {
                return self.replace(id, None, value, depth + 1);
            }
            current = self.dom.node(id)?.parent;
        }
        return (self.root)(name);
    }

    // the value with every var() replaced, none if one has nothing to give
    fn replace(&self, id: NodeId, pseudo: Option<&'static str>, value: &str, depth: u32) -> Option<String> {
        if depth > MAX_DEPTH {
            return None;
        }
        let Some(start) = value.find("var(") else {
            return Some(value.to_string());
        };
        let inside = &value[start + 4..];
        let mut level = 1;
        let end = inside.char_indices().find_map(|(i, c)| {
            level += match c {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            (level == 0).then_some(i)
        })?;
        let (name, fallback) = match inside[..end].split_once(',') {
            Some((name, fallback)) => (name.trim(), Some(fallback)),
            None => (inside[..end].trim(), None),
        };
        let given = self.variable(id, pseudo, name, depth).or_else(|| self.replace(id, pseudo, fallback?.trim(), depth + 1))?;
        let rest = self.replace(id, pseudo, &inside[end + 1..], depth + 1)?;
        let whole = format!("{}{given}{rest}", &value[..start]);
        return (whole.len() <= MAX_VALUE).then_some(whole);
    }

    fn style(&self, id: NodeId, pseudo: Option<&'static str>) -> Style {
        let done = self.done.borrow().get(&id).cloned();
        let mut style = done.unwrap_or_else(|| {
            let above = self.dom.node(id).and_then(|node| node.parent).map(|parent| self.style(parent, None)).unwrap_or_default();
            // text properties and visibility come down from the parent, the rest does not
            let mut style = Style {
                color: above.color,
                fill: above.fill,
                fontSize: above.fontSize,
                fontWeight: above.fontWeight,
                fontFamily: above.fontFamily,
                letterSpacing: above.letterSpacing,
                uppercase: above.uppercase,
                // a part inside something hidden is hidden too
                hidden: above.hidden,
                flow: above.flow.as_ref().map(|flow| Box::new(Flow::under(flow))).or(self.full.then(Box::default)),
                ..Style::default()
            };
            let hidden = std::mem::take(&mut style.hidden);
            self.apply(&mut style, id, None);
            style.hidden |= hidden;
            if style.image.is_none() {
                let node = self.dom.node(id).filter(|node| node.tag == "img");
                style.image = node.and_then(|node| node.attribute("src")).filter(|src| !src.is_empty()).map(|src| Image::Url(src.to_string()));
            }
            self.done.borrow_mut().insert(id, style.clone());
            return style;
        });
        if pseudo.is_some() {
            let above = std::mem::take(&mut style);
            style = Style {
                color: above.color,
                fontSize: above.fontSize,
                fontWeight: above.fontWeight,
                hidden: above.hidden,
                flow: above.flow.as_ref().map(|flow| Box::new(Flow::under(flow))),
                ..Style::default()
            };
            self.apply(&mut style, id, pseudo);
        }
        return style;
    }

    // ::before and ::after only exist with some content
    fn pseudo(&self, id: NodeId, name: &'static str) -> Option<Style> {
        let style = self.style(id, Some(name));
        return style.content.is_some().then_some(style).filter(|style| !style.hidden);
    }

    fn apply(&self, style: &mut Style, id: NodeId, pseudo: Option<&'static str>) {
        let declared: Vec<&Declaration> = self.declared(id, pseudo).iter().filter(|found| self.holds(id, found, 0)).collect();
        let mut set = |name: &str, value: &str| {
            if name.starts_with("--") {
                return;
            }
            let Some(value) = self.replace(id, pseudo, value, 0) else {
                return;
            };
            let units = Units { font: style.fontSize.unwrap_or(16.0), width: self.screen.width, height: self.screen.height };
            setProperty(style, name, value.trim(), &units);
            if let Some(flow) = &mut style.flow {
                flow.set(name, value.trim(), &units, &self.screen);
            }
        };
        for found in declared.iter().filter(|found| !found.important) {
            set(&found.name, &found.value);
        }
        if pseudo.is_none() {
            for (name, value) in self.dom.node(id).map(|node| node.style.as_slice()).unwrap_or_default() {
                set(name, value);
            }
        }
        for found in declared.iter().filter(|found| found.important) {
            set(&found.name, &found.value);
        }
        // nothing moves here: what an animation ends with is there from the start
        let ends = style.flow.as_ref().and_then(|flow| flow.ends.clone());
        for found in ends.iter().flat_map(|name| self.styler.sheet.lastFrame(name)) {
            let value = self.replace(id, pseudo, &found.value, 0).unwrap_or_default();
            let units = Units { font: style.fontSize.unwrap_or(16.0), width: self.screen.width, height: self.screen.height };
            setProperty(style, &found.name, value.trim(), &units);
            if let Some(flow) = &mut style.flow {
                flow.set(&found.name, value.trim(), &units, &self.screen);
            }
        }
    }
}

fn sides<T: Copy>(value: &str, read: impl Fn(&str) -> Option<T>) -> Option<[T; 4]> {
    let parts: Vec<T> = split(value, ' ').into_iter().map(read).collect::<Option<_>>()?;
    return match parts[..] {
        [all] => Some([all; 4]),
        [y, x] => Some([y, x, y, x]),
        [top, x, bottom] => Some([top, x, bottom, x]),
        [top, right, bottom, left] => Some([top, right, bottom, left]),
        _ => None,
    };
}

fn setProperty(style: &mut Style, name: &str, value: &str, units: &Units) {
    let clears = matches!(value, "unset" | "initial" | "revert" | "revert-layer");
    let size = |value: &str| length(value, units);
    let px = |value: &str| match length(value, units)? {
        Length::Px(px) => Some(px),
        _ => None,
    };
    // currentcolor is worth its own line: many borders and icons use it
    let ink = |style: &Style, value: &str| if value.eq_ignore_ascii_case("currentcolor") { style.color } else { color(value) };
    let side = |name: &str| ["top", "right", "bottom", "left"].iter().position(|side| name.contains(side));
    let name = name.strip_prefix("-webkit-").unwrap_or(name);
    match name {
        "color" => {
            if let Some(color) = color(value) {
                style.color = Some(color);
            }
        }
        "fill" => {
            if let Some(color) = ink(style, value) {
                style.fill = Some(color);
            }
        }
        "background" | "background-color" | "background-image" => setBackground(style, name, value, clears),
        "opacity" => {
            let share = value.strip_suffix('%').and_then(number).map(|percent| percent / 100.0);
            let plain = share.or_else(|| number(value)).or_else(|| calculated(value, units));
            if clears {
                style.opacity = None;
            } else if let Some(opacity) = plain {
                style.opacity = Some(opacity.clamp(0.0, 1.0));
            }
        }
        "display" | "visibility" => {
            style.hidden = matches!(value, "none" | "hidden" | "collapse");
            style.hiddenHere = style.hidden;
        }
        "z-index" => style.zIndex = number(value).map(|level| level as i32),
        "mask" | "mask-image" => {
            style.mask = split(value, ',').iter().flat_map(|layer| split(layer, ' ')).find_map(|word| match image(word)? {
                Image::Url(url) => Some(url),
                _ => None,
            });
        }
        "border-radius" => {
            let round = value.split('/').next().unwrap_or_default();
            // corners go round from the top left, which is the order the sides have too
            if clears {
                style.radius = Some([Length::Px(0.0); 4]);
            } else if let Some(corners) = sides(round, size) {
                style.radius = Some(corners);
            }
        }
        "border-top-left-radius" | "border-top-right-radius" | "border-bottom-right-radius" | "border-bottom-left-radius" => {
            let corner = match name {
                "border-top-left-radius" => 0,
                "border-top-right-radius" => 1,
                "border-bottom-right-radius" => 2,
                _ => 3,
            };
            if let Some(round) = size(value) {
                style.radius.get_or_insert([Length::Px(0.0); 4])[corner] = round;
            }
        }
        "border-width" => {
            if let Some(widths) = sides(value, borderWidth(units)) {
                style.borderWidth = widths.map(Some);
            }
        }
        "border-color" => {
            if let Some(colors) = sides(value, |value| ink(style, value)) {
                style.borderColor = colors.map(Some);
            }
        }
        "border-style" if matches!(value, "none" | "hidden") => style.borderWidth = [Some(0.0); 4],
        "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => {
            let (width, color) = border(style, value, clears, units);
            for i in side(name).map(|i| i..i + 1).unwrap_or(0..4) {
                style.borderWidth[i] = Some(width);
                style.borderColor[i] = color.or(style.borderColor[i]);
            }
        }
        "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" => {
            if let (Some(i), Some(color)) = (side(name), ink(style, value)) {
                style.borderColor[i] = Some(color);
            }
        }
        "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width" => {
            if let (Some(i), Some(width)) = (side(name), borderWidth(units)(value)) {
                style.borderWidth[i] = Some(width);
            }
        }
        "box-shadow" => {
            if clears || value == "none" {
                style.shadows = Some(Vec::new());
            } else if let Some(shadows) = split(value, ',').into_iter().map(|part| shadow(part, units)).collect() {
                style.shadows = Some(shadows);
            }
        }
        "padding" | "margin" => {
            let all = if clears { Some([Length::Px(0.0); 4]) } else { sides(&value.replace("auto", "0"), size) };
            if let Some(all) = all {
                *(if name == "padding" { &mut style.padding } else { &mut style.margin }) = all.map(Some);
            }
        }
        _ if name.starts_with("padding-") || name.starts_with("margin-") => {
            let target = if name.starts_with("padding") { &mut style.padding } else { &mut style.margin };
            let which: &[usize] = match name.split_once('-').map(|(_, side)| side).unwrap_or_default() {
                "top" | "block-start" => &[0],
                "right" | "inline-end" => &[1],
                "bottom" | "block-end" => &[2],
                "left" | "inline-start" => &[3],
                "inline" => &[1, 3],
                "block" => &[0, 2],
                _ => &[],
            };
            let first = split(value, ' ').first().copied().unwrap_or_default();
            if let Some(size) = if clears { Some(Length::Px(0.0)) } else { size(first) } {
                which.iter().for_each(|i| target[*i] = Some(size));
            }
        }
        "gap" | "grid-gap" | "row-gap" | "column-gap" => style.gap = split(value, ' ').first().and_then(|first| px(first)).or(style.gap),
        "width" | "inline-size" => style.width = size(value),
        "height" | "block-size" => style.height = size(value),
        "min-width" => style.minWidth = size(value),
        "max-width" => style.maxWidth = size(value),
        "min-height" => style.minHeight = size(value),
        "max-height" => style.maxHeight = size(value),
        "font-size" => {
            style.fontSize = match size(value) {
                Some(Length::Px(px)) => Some(px.clamp(1.0, 200.0)),
                Some(size) => Some(size.of(units.font).clamp(1.0, 200.0)),
                None => style.fontSize,
            }
        }
        "font-weight" => {
            style.fontWeight = match value {
                "normal" => Some(400),
                "bold" | "bolder" => Some(700),
                "lighter" => Some(300),
                _ => number(value).map(|weight| weight.clamp(1.0, 1000.0) as u16).or(style.fontWeight),
            }
        }
        "font-family" => {
            let given = !value.is_empty() && !clears && value != "inherit";
            style.fontFamily = given.then(|| value.to_string()).or(style.fontFamily.take());
        }
        "letter-spacing" => style.letterSpacing = if value == "normal" { Some(0.0) } else { px(value).or(style.letterSpacing) },
        "text-transform" => style.uppercase = Some(value == "uppercase"),
        "text-decoration" | "text-decoration-line" => style.underline = Some(value.contains("underline")),
        "scale" => style.scale = split(value, ' ').first().and_then(|first| number(first)),
        "transform" => {
            let scale = split(value, ' ').into_iter().filter_map(function).find(|(name, _)| name == "scale" || name == "scale3d");
            let factor = scale.and_then(|(_, inside)| number(split(inside, ',').first()?));
            style.scale = if value == "none" || clears { Some(1.0) } else { factor.or(style.scale) };
        }
        "filter" => style.filter = filter(value, clears, units).or(style.filter),
        "backdrop-filter" => style.backdrop = filter(value, clears, units).or(style.backdrop),
        "content" => {
            let text = value.trim_matches(|c| c == '"' || c == '\'');
            style.content = (!matches!(value, "none" | "normal") && !clears).then(|| text.to_string());
        }
        "transition" | "transition-duration" => {
            style.transition = split(&value.replace(',', " "), ' ').into_iter().find_map(|word| {
                let seconds = word.strip_suffix("ms").and_then(number).map(|ms| ms / 1000.0);
                return seconds.or_else(|| word.strip_suffix('s').and_then(number));
            }).or(style.transition);
        }
        _ => {}
    }
}

// the characters css writes as `\21C4`, without the marks that ask for plain or coloured ones
pub(crate) fn unescape(text: &str) -> String {
    let mut plain = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        if c != '\\' {
            plain.push(c);
            continue;
        }
        let digits = rest.chars().take(6).take_while(char::is_ascii_hexdigit).count();
        plain.extend(u32::from_str_radix(&rest[..digits], 16).ok().and_then(char::from_u32));
        rest = &rest[digits..];
        rest = rest.strip_prefix(' ').unwrap_or(rest);
    }
    plain.retain(|c| !matches!(c, '\u{fe0e}' | '\u{fe0f}' | '\0'));
    return plain.trim().to_string();
}

fn calculated(value: &str, units: &Units) -> Option<f32> {
    let (name, _) = function(value)?;
    return match length(value, units)? {
        Length::Px(value) if matches!(name.as_str(), "calc" | "min" | "max" | "clamp") => Some(value),
        _ => None,
    };
}

fn borderWidth(units: &Units) -> impl Fn(&str) -> Option<f32> + '_ {
    return move |value| match value {
        "thin" => Some(1.0),
        "medium" => Some(3.0),
        "thick" => Some(5.0),
        _ => match length(value, units)? {
            Length::Px(px) => Some(px.max(0.0)),
            _ => None,
        },
    };
}

fn border(style: &Style, value: &str, clears: bool, units: &Units) -> (f32, Option<Color>) {
    let words = split(value, ' ');
    if clears || words.iter().any(|word| matches!(*word, "none" | "hidden")) {
        return (0.0, None);
    }
    let lines = ["solid", "dashed", "dotted", "double", "groove", "ridge", "inset", "outset"];
    let width = words.iter().find_map(|word| borderWidth(units)(word));
    // a width without a line style draws nothing, as in a browser
    let drawn = words.iter().any(|word| lines.contains(word));
    let color = words.iter().find_map(|word| if word.eq_ignore_ascii_case("currentcolor") { style.color } else { color(word) });
    return (if drawn { width.unwrap_or(3.0) } else { 0.0 }, color);
}

fn setBackground(style: &mut Style, name: &str, value: &str, clears: bool) {
    let none = clears || value == "none";
    if name == "background-image" {
        if none {
            style.image = Some(Image::None);
        } else if let Some(image) = split(value, ',').into_iter().find_map(image) {
            style.image = Some(image);
        }
        return;
    }
    if name == "background-color" {
        if clears {
            style.background = Some([0; 4]);
        } else if let Some(color) = if value.eq_ignore_ascii_case("currentcolor") { style.color } else { color(value) } {
            style.background = Some(color);
        }
        return;
    }
    if none {
        (style.background, style.image) = (Some([0; 4]), Some(Image::None));
        return;
    }
    // the shorthand sets both: the first picture on top, the last layer's colour below
    let layers = split(value, ',');
    let picture = layers.iter().find_map(|layer| split(layer, ' ').into_iter().find_map(image));
    let color = layers.last().and_then(|layer| split(layer, ' ').into_iter().find_map(color));
    if picture.is_some() || color.is_some() {
        style.background = Some(color.unwrap_or([0; 4]));
        style.image = Some(picture.unwrap_or(Image::None));
    }
}

fn image(value: &str) -> Option<Image> {
    let (name, inside) = function(value)?;
    if name == "url" {
        let address = inside.trim().trim_matches(|c| c == '"' || c == '\'');
        return (!address.is_empty()).then(|| Image::Url(address.to_string()));
    }
    if !name.ends_with("gradient") {
        return None;
    }
    let mut parts = split(inside, ',');
    let mut angle = 180.0;
    if name.contains("linear") {
        let first = parts.first()?.to_ascii_lowercase();
        let turned = first.strip_suffix("deg").and_then(number).or_else(|| first.strip_suffix("turn").and_then(number).map(|turn| turn * 360.0));
        let named = first.strip_prefix("to ").map(|side| match (side.contains("top"), side.contains("bottom"), side.contains("left"), side.contains("right")) {
            (true, _, true, _) => 315.0,
            (true, _, _, true) => 45.0,
            (_, true, true, _) => 225.0,
            (_, true, _, true) => 135.0,
            (true, ..) => 0.0,
            (_, _, true, _) => 270.0,
            (_, _, _, true) => 90.0,
            _ => 180.0,
        });
        if let Some(given) = turned.or(named) {
            angle = given;
            parts.remove(0);
        }
    }
    // circles are drawn from top to bottom, which keeps their colours if not their shape
    let mut stops: Vec<(Color, Option<f32>)> = Vec::new();
    for part in parts {
        let words = split(part, ' ');
        let Some(color) = words.iter().find_map(|word| color(word)) else {
            continue;
        };
        stops.push((color, words.iter().find_map(|word| number(word.strip_suffix('%')?)).map(|percent| percent / 100.0)));
    }
    if stops.is_empty() {
        return None;
    }
    let last = stops.len() - 1;
    let even = |i: usize| if last == 0 { 0.0 } else { i as f32 / last as f32 };
    let mut reached = 0.0f32;
    let stops = stops.into_iter().enumerate().map(|(i, (color, at))| {
        reached = at.unwrap_or(even(i)).max(reached).clamp(0.0, 1.0);
        return (color, reached);
    }).collect();
    return Some(Image::Gradient { angle, stops });
}

fn shadow(value: &str, units: &Units) -> Option<Shadow> {
    let words = split(value, ' ');
    let sizes: Vec<f32> = words.iter().filter_map(|word| match length(word, units)? {
        Length::Px(px) => Some(px),
        _ => None,
    }).collect();
    let [x, y, ..] = sizes[..] else {
        return None;
    };
    return Some(Shadow {
        x,
        y,
        blur: sizes.get(2).copied().unwrap_or(0.0).max(0.0),
        spread: sizes.get(3).copied().unwrap_or(0.0),
        color: words.iter().find_map(|word| color(word)).unwrap_or([0, 0, 0, 255]),
        inset: words.contains(&"inset"),
    });
}

// a filter written by itself, as a canvas has it
pub(crate) fn filterOf(value: &str) -> Option<Filter> {
    return filter(value, false, &Units { font: 16.0, width: 1280.0, height: 800.0 }).filter(|filter| *filter != Filter::default());
}

fn filter(value: &str, clears: bool, units: &Units) -> Option<Filter> {
    let mut filter = Filter::default();
    if clears || value == "none" {
        return Some(filter);
    }
    for (name, inside) in split(value, ' ').into_iter().filter_map(function) {
        let share = || match inside.trim().strip_suffix('%') {
            Some(percent) => number(percent).map(|percent| percent / 100.0),
            None => number(inside).or_else(|| calculated(inside.trim(), units)),
        };
        match name.as_str() {
            "blur" => filter.blur = length(inside, units).map(|size| size.of(0.0)).unwrap_or(0.0).max(0.0),
            "brightness" => filter.brightness = share().unwrap_or(1.0).max(0.0),
            "contrast" => filter.contrast = share().unwrap_or(1.0).max(0.0),
            "saturate" => filter.saturate = share().unwrap_or(1.0).max(0.0),
            "grayscale" => filter.grayscale = share().unwrap_or(1.0).clamp(0.0, 1.0),
            "opacity" => filter.opacity = share().unwrap_or(1.0).clamp(0.0, 1.0),
            _ => {}
        }
    }
    return Some(filter);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Screen = Screen { width: 1000.0, height: 600.0, dark: true };
    const PAGE: &str = "<body><div class='a' data-part='a'><p class='b' data-part='b'>t</p></div></body>";

    fn styles(css: &str) -> Styles {
        let root = |name: &str| match name {
            "--spice-main" => Some("#102030".to_string()),
            "--spice-rgb-main" => Some("16,32,48".to_string()),
            _ => None,
        };
        return Styler::new(css).styles(&Dom::parse(PAGE), SCREEN, &root);
    }

    fn b(css: &str) -> Style {
        return styles(css).part("b").unwrap().normal.clone();
    }

    #[test]
    fn variablesFollowThePageAndTheirFallbacks() {
        assert_eq!(b(".b{background:var(--spice-main)}").background, Some([16, 32, 48, 255]));
        assert_eq!(b(".b{background-color:rgba(var(--spice-rgb-main),.5)}").background, Some([16, 32, 48, 128]));
        assert_eq!(b(".b{color:var(--no, var(--also-no, #fff))}").color, Some([255; 4]));
        assert_eq!(b(":root{--x:#111;--y:var(--x)} .a{--x:#222} .b{color:var(--y);fill:var(--x)}").color, Some([17, 17, 17, 255]));
        assert_eq!(b(":root{--x:#111} .a{--x:#222} .b{fill:var(--x)}").fill, Some([34, 34, 34, 255]));
        assert_eq!(b(".b{color:#fff;color:var(--missing)}").color, Some([255; 4]), "a value with nothing to give is skipped");
        assert_eq!(b(":root{--x:var(--y);--y:var(--x)} .b{color:var(--x,#fff)}").color, Some([255; 4]), "a circle uses the fallback");
    }

    #[test]
    fn onlyTextComesDownFromTheParent() {
        let style = b(".a{color:#fff;font-size:20px;background:red;padding:4px;letter-spacing:.1em}");
        assert_eq!((style.color, style.fontSize, style.letterSpacing), (Some([255; 4]), Some(20.0), Some(2.0)));
        assert_eq!((style.background, style.padding[0]), (None, None));
        assert!(b(".a{display:none}").hidden);
        assert!(!b(".b{display:none} .b{display:flex}").hidden);
    }

    #[test]
    fn shorthandsAndLaterRulesOverrideEachOther() {
        let style = b(".b{background-color:red;background:none;border:2px solid #fff;border-bottom:none;border-radius:4px 50%}");
        assert_eq!(style.background, Some([0; 4]));
        assert_eq!(style.borderWidth, [Some(2.0), Some(2.0), Some(0.0), Some(2.0)]);
        assert_eq!(style.radius, Some([Length::Px(4.0), Length::Part(0.5), Length::Px(4.0), Length::Part(0.5)]));
        let style = b(".b{margin:1px 2px;margin-left:9px;padding-inline:3px;box-shadow:0 2px 8px rgba(0,0,0,.5), inset 0 0 0 1px #fff}");
        assert_eq!(style.margin[3], Some(Length::Px(9.0)));
        assert_eq!((style.padding[1], style.padding[0]), (Some(Length::Px(3.0)), None));
        assert_eq!(style.shadows.as_ref().map(Vec::len), Some(2));
        assert_eq!(b(".b{border:1px red}").border(), None, "no line style, no border");
    }

    #[test]
    fn readsPicturesAndFilters() {
        let style = b(".b{background:linear-gradient(to right, #000, #fff 30%, red) no-repeat, #123;backdrop-filter:blur(8px) brightness(80%)}");
        let Some(Image::Gradient { angle, stops }) = &style.image else {
            panic!("{:?}", style.image);
        };
        assert_eq!((*angle, stops.len(), stops[1].1, stops[2].1), (90.0, 3, 0.3, 1.0));
        assert_eq!(style.background, Some([0x11, 0x22, 0x33, 255]));
        let backdrop = style.backdrop.unwrap();
        assert_eq!((backdrop.blur, backdrop.brightness), (8.0, 0.8));
        assert_eq!(b(".b{background-image:url(\"x,y.png\")}").image, Some(Image::Url("x,y.png".into())));
    }

    #[test]
    fn hoverAndPseudoElementsHaveTheirOwnStyles() {
        let styles = styles(".b:hover{color:red} .b::before{content:'x';opacity:.5} .b::after{opacity:.5}");
        let part = styles.part("b").unwrap();
        assert_eq!((part.normal.color, part.hover.color), (None, Some([255, 0, 0, 255])));
        assert_eq!(part.before.as_ref().and_then(|before| before.opacity), Some(0.5));
        assert!(part.after.is_none(), "no content, no element");
    }

    #[test]
    fn aPageInItsPanelCoversIt() {
        let page = "<body><div class='m' data-part='main'><div class='c' data-part='main-container'></div></div></body>";
        let main = |css: &str| {
            let mut styles = Styler::new(css).styles(&Dom::parse(page), SCREEN, &|_| None);
            styles.joinPanels();
            return styles.part("main").unwrap().normal.background;
        };
        assert_eq!(main(".m{background:#ff0} .c{background:#111}"), Some([17, 17, 17, 255]));
        assert_eq!(main(".m{background:#fff} .c{background:rgba(0,0,0,.2)}"), Some([204, 204, 204, 255]));
        assert_eq!(main(".m{background:#ff0} .c{background:transparent}"), Some([255, 255, 0, 255]));
    }

    fn button(css: &str) -> Part {
        let page = "<body><div data-frame class='f'><div class='w'><button class='k' data-icon data-part='k'><span><svg></svg></span></button></div></div></body>";
        return Styler::new(css).styles(&Dom::parse(page), SCREEN, &|_| None).part("k").unwrap().clone();
    }

    #[test]
    fn aControlGoesOnlyByRulesOfItsOwn() {
        assert!(button(".k{display:none}").gone && button(".w{display:none}").gone);
        assert!(!button(".f{display:none}").gone, "a hidden panel says nothing about what is in it");
        assert!(!button(".k{opacity:0}").gone);
    }

    #[test]
    fn readsTheIconsAThemePutsInPlaceOfAnother() {
        let icon = |css: &str| button(css).icon;
        let shape = |url: &str, color, bare| Some(Icon { glyph: Glyph::Shape(url.into()), color: Some(color), bare });
        assert_eq!(icon(".k{-webkit-mask:url('data:x') center/contain no-repeat;background:#f00}"), shape("data:x", [255, 0, 0, 255], true));
        assert_eq!(icon("svg{display:none} .k::before{content:'';mask-image:url(a.svg);background:#0f0}"), shape("a.svg", [0, 255, 0, 255], false));
        assert_eq!(icon("svg{display:none} .k span::after{content:'\\25B6\\FE0E';color:#fff}"), Some(Icon { glyph: Glyph::Text("▶".into()), color: Some([255; 4]), bare: false }));
        assert_eq!(icon(".k::before{content:'\\25B6'}"), None, "the icon is still there");
        assert_eq!(icon("svg{display:none} .k::before{content:'new'}"), None, "words are no icon");
        assert_eq!(icon(".k{mask-image:linear-gradient(#000,transparent);background:#f00}"), None);
    }

    #[test]
    fn containerRulesAskForAVariable() {
        let css = "@container style(--spice-main: #102030) { .b{color:#fff} } @container style(--spice-main: #000) { .b{color:#000;--x:1px} } .b{padding:var(--x, 2px)}";
        assert_eq!((b(css).color, b(css).padding[0]), (Some([255; 4]), Some(Length::Px(2.0))));
        assert_eq!(b("@container style(--on: yes) { :root{--on:yes} .b{color:#fff} }").color, None, "a circle holds nothing");
    }

    #[test]
    fn strangeValuesNeverPanic() {
        for name in ["background", "border", "border-radius", "box-shadow", "padding", "margin", "font", "font-family", "filter", "transform", "transition", "content", "gap", "opacity", "color", "mask", "z-index"] {
            for value in ["", " ", "(", ")", "é", ",", "/", "var(", "var()", "var(--x", "url(", "url()", "linear-gradient()", "linear-gradient(,)", "1px 2px 3px 4px 5px", "calc(", "\"", "-", "9e99px", "rgb()", "0/0"] {
                b(&format!(".b{{{name}:{value}}}"));
            }
        }
    }
}
