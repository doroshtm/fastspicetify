// what an extension draws itself: its nodes, laid out as a page would, as boxes, words and pictures to paint
use std::collections::HashMap;

use taffy::prelude::*;
use taffy::style::{BoxSizing, Float, Overflow, Position};
use taffy::{Point, TaffyTree, compute_leaf_layout};

use crate::css::Screen;
use crate::dom::{Dom, NodeId};
use crate::flow::{Align, Fit, Flow, Inside, LineHeight, Spill};
use crate::style::{Filter, Image, Look, Style, Styler};
use crate::value::{Color, Length};

pub type Rect = [f32; 4];
type BoxId = taffy::NodeId;

// more than this is a page, not a panel
const MAX_NODES: usize = 6000;
const MAX_DEPTH: u32 = 80;

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub node: NodeId,
    pub text: String,
    pub color: Color,
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    pub mono: bool,
    pub underline: bool,
}

// words that are laid out together
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    pub runs: Vec<Run>,
    pub align: Align,
    pub wrap: bool,
    // the most lines shown; what is left out ends in dots
    pub rows: Option<usize>,
    pub lineHeight: Option<f32>,
}

// the app's fonts: words are measured and painted by the same code, so they always fit
pub trait Fonts {
    // the size of words that may be no wider than this
    fn measure(&self, text: &Text, width: f32) -> [f32; 2];
    // which run is at a place in the words
    fn runAt(&self, text: &Text, width: f32, at: [f32; 2]) -> Option<usize>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Line,
    Area,
    Password,
    Number,
    Range,
    Check,
    Select,
    Color,
}

// something to type in or choose from
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub kind: Kind,
    pub value: String,
    pub hint: String,
    pub options: Vec<String>,
    // what each option stands for
    pub values: Vec<String>,
    pub chosen: usize,
    pub on: bool,
    pub range: [f32; 3],
    pub disabled: bool,
    pub color: Color,
    pub size: f32,
    pub align: Align,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Box(Box<Style>),
    Text(Text),
    Picture { url: String, fit: Fit, place: [Length; 2], tiles: bool, filter: Option<Filter> },
    Svg { source: String, color: Color },
    Field(Field),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub node: NodeId,
    pub rect: Rect,
    pub clip: Rect,
    pub opacity: f32,
    pub turn: f32,
    pub radius: [f32; 4],
    pub paint: Paint,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub node: NodeId,
    pub rect: Rect,
    pub clip: Rect,
    pub hand: bool,
    // the item whose words are here
    pub words: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scroll {
    pub node: NodeId,
    pub rect: Rect,
    pub clip: Rect,
    pub at: [f32; 2],
    pub most: [f32; 2],
}

// one panel or mark that stands by itself, with where its parts are in the lists of the scene
#[derive(Clone, Debug, PartialEq)]
pub struct Island {
    pub items: std::ops::Range<usize>,
    // all of what can be clicked in it; empty if nothing can
    pub rect: Rect,
    // stands in a part of the app, not over all of it
    pub inApp: bool,
}

// everything there is to paint, from back to front
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub items: Vec<Item>,
    pub hits: Vec<Hit>,
    pub scrolls: Vec<Scroll>,
    pub islands: Vec<Island>,
    pub rects: HashMap<NodeId, Rect>,
}

impl Scene {
    pub fn isEmpty(&self) -> bool {
        return self.items.is_empty() && self.hits.is_empty();
    }

    // the topmost node at a place
    pub fn at(&self, x: f32, y: f32, fonts: &dyn Fonts) -> Option<Hit> {
        let hit = *self.hits.iter().rev().find(|hit| inside(hit.rect, x, y) && inside(hit.clip, x, y))?;
        let Some(item) = hit.words.and_then(|i| self.items.get(i)) else {
            return Some(hit);
        };
        let Paint::Text(text) = &item.paint else {
            return Some(hit);
        };
        let run = fonts.runAt(text, item.rect[2], [x - item.rect[0], y - item.rect[1]]).and_then(|i| text.runs.get(i));
        return Some(Hit { node: run.map_or(hit.node, |run| run.node), ..hit });
    }

    pub fn scrollAt(&self, x: f32, y: f32) -> Option<Scroll> {
        return self.scrolls.iter().rev().find(|scroll| inside(scroll.rect, x, y) && inside(scroll.clip, x, y)).copied();
    }
}

pub fn inside([left, top, width, height]: Rect, x: f32, y: f32) -> bool {
    return x >= left && y >= top && x < left + width && y < top + height;
}

fn cut(one: Rect, other: Rect) -> Rect {
    let (left, top) = (one[0].max(other[0]), one[1].max(other[1]));
    let (right, bottom) = ((one[0] + one[2]).min(other[0] + other[2]), (one[1] + one[3]).min(other[1] + other[3]));
    return [left, top, (right - left).max(0.0), (bottom - top).max(0.0)];
}

// the smallest box around two
fn around(one: Rect, other: Rect) -> Rect {
    let (left, top) = (one[0].min(other[0]), one[1].min(other[1]));
    return [left, top, (one[0] + one[2]).max(other[0] + other[2]) - left, (one[1] + one[3]).max(other[1] + other[3]) - top];
}

// what the layout needs besides the page and its styles
pub struct Stage<'a> {
    pub dom: &'a Dom,
    pub screen: Screen,
    pub fonts: &'a dyn Fonts,
    // where parts of the app are on screen, for what is put inside them
    pub places: &'a HashMap<NodeId, Rect>,
    // how far each node is scrolled
    pub scrolled: &'a HashMap<NodeId, [f32; 2]>,
    // how large the pictures read so far are
    pub pictures: &'a HashMap<String, [f32; 2]>,
    // which picture stands for a canvas, and how it was changed when it was drawn
    pub canvases: &'a dyn Fn(NodeId) -> Option<(String, Option<Filter>)>,
    // what was typed or chosen since the page was written
    pub values: &'a HashMap<NodeId, String>,
    // when it has to be done
    pub limit: std::time::Instant,
}

enum Leaf {
    Text(Text),
    // its own size, and whether it is kept in proportion
    Sized([f32; 2], bool),
}

struct Made {
    node: NodeId,
    look: Style,
    leaf: Option<Paint>,
}

#[derive(Clone)]
enum Kid {
    Node(NodeId),
    Pseudo(NodeId, Box<Style>),
}

struct Builder<'a> {
    stage: &'a Stage<'a>,
    looks: HashMap<NodeId, Look>,
    tree: TaffyTree<Leaf>,
    made: HashMap<BoxId, Made>,
    // lengths like calc(100% - 20px), settled once the box around them is known
    mixed: Vec<(BoxId, Side, f32, f32)>,
    inApp: Vec<BoxId>,
}

#[derive(Clone, Copy)]
enum Side {
    Width,
    Height,
    MaxWidth,
    MaxHeight,
    MinWidth,
    MinHeight,
    Left,
    Top,
    Right,
    Bottom,
}

// none if it could not be done in time
pub fn scene(stage: &Stage, styler: &mut Styler, root: &dyn Fn(&str) -> Option<String>) -> Option<Scene> {
    let dom = stage.dom;
    let body = dom.elementChildren(dom.root()).find(|id| dom.node(*id).is_some_and(|node| node.tag == "body")).unwrap_or(dom.root());
    // what is put in the page, or in one of the boxes that are nothing but the whole page
    let mut floating: Vec<NodeId> = Vec::new();
    let mut wholes = vec![body];
    while let Some(id) = wholes.pop() {
        floating.extend(dom.elementChildren(id).filter(|child| dom.isAdded(*child)));
        wholes.extend(dom.elementChildren(id).filter(|child| {
            return !dom.isAdded(*child) && dom.node(*child).is_some_and(|node| node.attribute("id") == Some("main") || node.classes.iter().any(|class| class == "Root" || class == "Root__top-container"));
        }));
    }
    let mut within: Vec<(NodeId, Vec<NodeId>)> = stage.places.keys().map(|place| (*place, dom.elementChildren(*place).filter(|id| dom.isAdded(*id)).collect())).collect();
    within.retain(|(_, added): &(NodeId, Vec<NodeId>)| !added.is_empty());
    within.sort();
    if floating.is_empty() && within.is_empty() {
        return Some(Scene::default());
    }

    let mut nodes = Vec::new();
    let mut pending: Vec<NodeId> = floating.iter().copied().chain(within.iter().flat_map(|(_, added)| added.iter().copied())).collect();
    while let Some(id) = pending.pop() {
        if nodes.len() >= MAX_NODES {
            break;
        }
        // what is inside a drawing is the drawing's own business
        if dom.node(id).is_some_and(|node| !matches!(node.tag.as_str(), "svg" | "style" | "script")) {
            pending.extend(dom.elementChildren(id));
        }
        nodes.push(id);
    }
    let looks = styler.looks(dom, stage.screen, root, &nodes, stage.limit)?;
    let mut builder = Builder { stage, looks, tree: TaffyTree::new(), made: HashMap::new(), mixed: Vec::new(), inApp: Vec::new() };
    return Some(builder.scene(&floating, &within).unwrap_or_default());
}

fn space(length: Length) -> LengthPercentage {
    return match length {
        Length::Px(px) => LengthPercentage::length(px.max(0.0)),
        Length::Part(part) | Length::Both(part, _) => LengthPercentage::percent(part.max(0.0)),
    };
}

fn free(length: Option<Length>) -> LengthPercentageAuto {
    return match length {
        Some(Length::Px(px)) => LengthPercentageAuto::length(px),
        Some(Length::Part(part)) | Some(Length::Both(part, _)) => LengthPercentageAuto::percent(part),
        None => LengthPercentageAuto::auto(),
    };
}

fn extent(length: Option<Length>) -> Dimension {
    return match length {
        Some(Length::Px(px)) => Dimension::length(px.max(0.0)),
        Some(Length::Part(part)) | Some(Length::Both(part, _)) => Dimension::percent(part.max(0.0)),
        None => Dimension::auto(),
    };
}

// `2`, `span 2`, `1 / -1`, `1 / span 2`
fn line(value: &str) -> Line<GridPlacement> {
    let side = |text: &str| -> GridPlacement {
        let text = text.trim();
        if let Some(count) = text.strip_prefix("span").and_then(|count| count.trim().parse::<u16>().ok()) {
            return taffy::style_helpers::span(count);
        }
        return text.parse::<i16>().ok().filter(|index| *index != 0).map(taffy::style_helpers::line).unwrap_or(GridPlacement::Auto);
    };
    let (start, end) = value.split_once('/').unwrap_or((value, ""));
    return Line { start: side(start), end: side(end) };
}

fn drawsBox(style: &Style) -> bool {
    return style.background.is_some_and(|color| color[3] > 0)
        || style.image.as_ref().is_some_and(|image| matches!(image, Image::Gradient { .. }))
        || style.border().is_some()
        || style.shadows.as_ref().is_some_and(|shadows| !shadows.is_empty());
}

impl Builder<'_> {
    fn scene(&mut self, floating: &[NodeId], within: &[(NodeId, Vec<NodeId>)]) -> Option<Scene> {
        let Screen { width, height, .. } = self.stage.screen;
        let whole = Size { width: Dimension::length(width), height: Dimension::length(height) };
        let mut children = Vec::new();
        for (place, added) in within {
            let [left, top, width, height] = self.stage.places[place];
            let kids: Vec<Kid> = added.iter().map(|id| Kid::Node(*id)).collect();
            let look = Style { flow: Some(Box::default()), ..Style::default() };
            let inner = self.contents(&kids, &look, 0);
            let style = taffy::Style {
                display: Display::Block,
                position: Position::Absolute,
                inset: Rect4 { left, top }.into(),
                size: Size { width: Dimension::length(width), height: Dimension::length(height) },
                ..Default::default()
            };
            let place = self.tree.new_with_children(style, &inner).ok()?;
            self.inApp.push(place);
            children.push(place);
        }
        let look = Style { flow: Some(Box::default()), ..Style::default() };
        let (over, after): (Vec<Kid>, Vec<Kid>) = floating.iter().map(|id| Kid::Node(*id)).partition(|kid| self.flowOf(kid).is_some_and(|(_, flow)| flow.position.is_out_of_flow()));
        children.extend(self.contents(&over, &look, 0));
        // the page itself fills the window, so what simply follows it is below the window
        children.push(self.tree.new_leaf(taffy::Style { size: whole, ..Default::default() }).ok()?);
        children.extend(self.contents(&after, &look, 0));
        let style = taffy::Style { display: Display::Block, position: Position::Relative, size: whole, ..Default::default() };
        let root = self.tree.new_with_children(style, &children).ok()?;
        self.layOut(root)?;
        if !self.mixed.is_empty() {
            self.settle(root)?;
            self.layOut(root)?;
        }

        let mut scene = Scene::default();
        let window = [0.0, 0.0, width, height];
        self.paint(root, [0.0, 0.0], window, 1.0, [0.0; 2], &mut scene, 0);
        return Some(scene);
    }

    fn layOut(&mut self, root: BoxId) -> Option<()> {
        let Screen { width, height, .. } = self.stage.screen;
        let room = Size { width: AvailableSpace::Definite(width), height: AvailableSpace::Definite(height) };
        let fonts = self.stage.fonts;
        return self.tree.compute_layout_with_measure(root, room, |inputs, _, leaf, style| {
            compute_leaf_layout(inputs, style, |_, _| 0.0, |known, room| {
                let [wide, high] = match leaf {
                    Some(Leaf::Text(text)) => {
                        let most = known.width.unwrap_or(match room.width {
                            AvailableSpace::Definite(width) => width,
                            AvailableSpace::MaxContent => f32::INFINITY,
                            AvailableSpace::MinContent => leastWidth(text, fonts),
                        });
                        fonts.measure(text, most)
                    }
                    Some(Leaf::Sized([width, height], true)) => match (known.width, known.height) {
                        (Some(wide), None) if *width > 0.0 => [wide, wide * *height / *width],
                        (None, Some(high)) if *height > 0.0 => [high * *width / *height, high],
                        _ => [*width, *height],
                    },
                    Some(Leaf::Sized(size, false)) => *size,
                    None => [0.0; 2],
                };
                Size { width: known.width.unwrap_or(wide), height: known.height.unwrap_or(high) }
            })
        }).ok();
    }

    // the second pass: every box around a mixed length has its size now
    fn settle(&mut self, root: BoxId) -> Option<()> {
        let mut around: HashMap<BoxId, Size<f32>> = HashMap::new();
        let mut pending = vec![root];
        while let Some(id) = pending.pop() {
            let layout = *self.tree.layout(id).ok()?;
            let content = Size { width: layout.content_box_width(), height: layout.content_box_height() };
            for child in self.tree.children(id).ok()? {
                let outside = self.tree.style(child).is_ok_and(|style| style.position.is_out_of_flow());
                if !outside {
                    around.insert(child, content);
                }
                pending.push(child);
            }
            for child in self.tree.hoisted_children(id).ok()? {
                around.insert(*child, layout.size);
            }
        }
        for (id, side, part, px) in std::mem::take(&mut self.mixed) {
            let Some(size) = around.get(&id) else {
                continue;
            };
            let mut style = self.tree.style(id).ok()?.clone();
            let of = |whole: f32| part * whole + px;
            match side {
                Side::Width => style.size.width = Dimension::length(of(size.width).max(0.0)),
                Side::Height => style.size.height = Dimension::length(of(size.height).max(0.0)),
                Side::MaxWidth => style.max_size.width = LengthPercentageAuto::length(of(size.width).max(0.0)),
                Side::MaxHeight => style.max_size.height = LengthPercentageAuto::length(of(size.height).max(0.0)),
                Side::MinWidth => style.min_size.width = LengthPercentageAuto::length(of(size.width).max(0.0)),
                Side::MinHeight => style.min_size.height = LengthPercentageAuto::length(of(size.height).max(0.0)),
                Side::Left => style.inset.left = LengthPercentageAuto::length(of(size.width)),
                Side::Right => style.inset.right = LengthPercentageAuto::length(of(size.width)),
                Side::Top => style.inset.top = LengthPercentageAuto::length(of(size.height)),
                Side::Bottom => style.inset.bottom = LengthPercentageAuto::length(of(size.height)),
            }
            self.tree.set_style(id, style).ok()?;
        }
        return Some(());
    }

    fn look(&self, id: NodeId) -> Option<&Style> {
        return self.looks.get(&id).map(|look| &look.normal);
    }

    fn flowOf<'b>(&'b self, kid: &'b Kid) -> Option<(&'b Style, &'b Flow)> {
        let style = match kid {
            Kid::Node(id) => self.look(*id)?,
            Kid::Pseudo(_, style) => style,
        };
        return Some((style, style.flow.as_deref()?));
    }

    // a node's children with its ::before and ::after
    fn kids(&self, id: NodeId, depth: u32) -> Vec<Kid> {
        let mut kids = Vec::new();
        if depth > MAX_DEPTH {
            return kids;
        }
        let look = self.looks.get(&id);
        kids.extend(look.and_then(|look| look.before.clone()).map(|style| Kid::Pseudo(id, Box::new(style))));
        for child in self.stage.dom.node(id).map(|node| node.children.as_slice()).unwrap_or_default() {
            let kid = Kid::Node(*child);
            match self.flowOf(&kid) {
                Some((_, flow)) if flow.inside == Inside::None => {}
                Some((_, flow)) if flow.inside == Inside::Contents => kids.extend(self.kids(*child, depth + 1)),
                _ => kids.push(kid),
            }
        }
        kids.extend(look.and_then(|look| look.after.clone()).map(|style| Kid::Pseudo(id, Box::new(style))));
        return kids;
    }

    fn isText(&self, kid: &Kid) -> bool {
        return matches!(kid, Kid::Node(id) if self.stage.dom.node(*id).is_some_and(|node| !node.isElement()));
    }

    // whether a node is nothing but words in a line, which can be set as one
    fn isWords(&self, kid: &Kid, depth: u32) -> bool {
        if self.isText(kid) {
            return true;
        }
        let Some((style, flow)) = self.flowOf(kid) else {
            return false;
        };
        let plain = flow.inline && !flow.snug && flow.inside == Inside::Block && flow.position == Position::Static && flow.float == Float::None;
        let bare = style.width.is_none() && style.height.is_none() && !drawsBox(style) && !matches!(style.image, Some(Image::Url(_)));
        let tight = style.padding.iter().chain(&style.margin).flatten().all(|side| side.of(100.0) == 0.0) && style.opacity.is_none_or(|opacity| opacity == 1.0);
        if !(plain && bare && tight) || depth > MAX_DEPTH {
            return false;
        }
        return match kid {
            Kid::Pseudo(..) => true,
            Kid::Node(id) => {
                let tag = self.stage.dom.node(*id).map(|node| node.tag.as_str()).unwrap_or_default();
                let replaced = matches!(tag, "img" | "svg" | "input" | "select" | "textarea" | "canvas" | "video" | "button");
                !replaced && self.kids(*id, depth).iter().all(|kid| self.isWords(kid, depth + 1))
            }
        };
    }

    fn run(&self, node: NodeId, style: &Style, text: String) -> Run {
        let flow = style.flow.as_deref().cloned().unwrap_or_default();
        let mut color = style.color.unwrap_or([255; 4]);
        if flow.unseen {
            color[3] = 0;
        }
        return Run {
            node,
            text: if style.uppercase == Some(true) { text.to_uppercase() } else { text },
            color,
            size: style.fontSize.unwrap_or(16.0),
            weight: style.fontWeight.unwrap_or(400),
            italic: flow.italic,
            mono: flow.mono,
            underline: style.underline.unwrap_or(false),
        };
    }

    fn collect(&self, kid: &Kid, around: (NodeId, &Style), runs: &mut Vec<Run>, depth: u32) {
        match kid {
            Kid::Pseudo(id, style) => {
                let text = style.content.as_deref().map(crate::style::unescape).unwrap_or_default();
                runs.push(self.run(*id, style, text));
            }
            Kid::Node(id) => {
                let Some(node) = self.stage.dom.node(*id) else {
                    return;
                };
                if !node.isElement() {
                    // a line that ends in the page's own text is only a space: <br> alone breaks one
                    let pre = around.1.flow.as_deref().is_some_and(|flow| flow.pre);
                    runs.push(self.run(around.0, around.1, if pre { node.text.clone() } else { node.text.replace(['\n', '\r'], " ") }));
                    return;
                }
                let Some(style) = self.look(*id) else {
                    return;
                };
                if node.tag == "br" {
                    runs.push(self.run(*id, style, "\n".to_string()));
                    return;
                }
                for kid in self.kids(*id, depth) {
                    self.collect(&kid, (*id, style), runs, depth + 1);
                }
            }
        }
    }

    // several nodes of words as one block of them; none if there is nothing but space
    fn words(&mut self, kids: &[Kid], around: (NodeId, &Style)) -> Option<BoxId> {
        let mut runs = Vec::new();
        for kid in kids {
            self.collect(kid, around, &mut runs, 0);
        }
        let flow = around.1.flow.as_deref().cloned().unwrap_or_default();
        tidy(&mut runs, flow.pre);
        if runs.is_empty() {
            return None;
        }
        let size = around.1.fontSize.unwrap_or(16.0);
        let text = Text {
            runs,
            align: flow.align,
            wrap: !flow.nowrap,
            rows: flow.clamp.or((flow.nowrap && flow.ellipsis).then_some(1)),
            lineHeight: flow.lineHeight.map(|height| match height {
                LineHeight::Times(times) => times * size,
                LineHeight::Px(px) => px,
            }),
        };
        let id = self.tree.new_leaf_with_context(taffy::Style { display: Display::Block, ..Default::default() }, Leaf::Text(text.clone())).ok()?;
        self.made.insert(id, Made { node: around.0, look: Style { flow: Some(Box::new(Flow::under(&flow))), ..Style::default() }, leaf: Some(Paint::Text(text)) });
        return Some(id);
    }

    // the children of a box, with what stands in a line put in lines
    fn contents(&mut self, kids: &[Kid], look: &Style, depth: u32) -> Vec<BoxId> {
        return self.contentsOf(kids, (0, look), depth);
    }

    fn contentsOf(&mut self, kids: &[Kid], around: (NodeId, &Style), depth: u32) -> Vec<BoxId> {
        let mut boxes = Vec::new();
        let inside = around.1.flow.as_deref().map(|flow| flow.inside).unwrap_or_default();
        let place = |kid: &Kid| self.flowOf(kid).map_or(0, |(_, flow)| flow.order);
        let mut ordered = kids.to_vec();
        if matches!(inside, Inside::Flex | Inside::Grid) && kids.iter().any(|kid| place(kid) != 0) {
            ordered.sort_by_key(place);
        }
        let kids = &ordered;
        let lines = inside == Inside::Block;
        let mut line: Vec<Kid> = Vec::new();
        for kid in kids {
            let inline = self.isText(kid) || (lines && self.flowOf(kid).is_some_and(|(_, flow)| flow.inline && !flow.position.is_out_of_flow() && flow.float == Float::None) && !self.holdsBlocks(kid, 0));
            if inline {
                line.push(kid.clone());
                continue;
            }
            boxes.extend(self.line(&std::mem::take(&mut line), around, depth));
            let snug = lines && self.flowOf(kid).is_some_and(|(_, flow)| flow.snug && !flow.position.is_out_of_flow());
            let Some(made) = self.element(kid, depth) else {
                continue;
            };
            // as wide as what is in it: alone in a row, it does not stretch
            boxes.push(if snug { self.row(&[made], around.1, 0.0).unwrap_or(made) } else { made });
        }
        boxes.extend(self.line(&line, around, depth));
        return boxes;
    }

    // a node of a line with whole blocks in it takes the room of a block itself
    fn holdsBlocks(&self, kid: &Kid, depth: u32) -> bool {
        let Kid::Node(id) = kid else {
            return false;
        };
        let plain = self.flowOf(kid).is_some_and(|(_, flow)| flow.inline && !flow.snug && flow.inside == Inside::Block);
        let tag = self.stage.dom.node(*id).map(|node| node.tag.as_str()).unwrap_or_default();
        return plain && depth < MAX_DEPTH && !matches!(tag, "button" | "select" | "svg") && self.kids(*id, 0).iter().any(|kid| {
            return self.flowOf(kid).is_some_and(|(_, flow)| !flow.inline && !flow.position.is_out_of_flow()) || self.holdsBlocks(kid, depth + 1);
        });
    }

    fn row(&mut self, boxes: &[BoxId], look: &Style, gap: f32) -> Option<BoxId> {
        let align = look.flow.as_deref().map(|flow| (flow.align, flow.nowrap)).unwrap_or_default();
        let style = taffy::Style {
            display: Display::Flex,
            flex_wrap: if align.1 { FlexWrap::NoWrap } else { FlexWrap::Wrap },
            align_items: AlignItems::CENTER,
            justify_content: match align.0 {
                Align::Start => JustifyContent::FLEX_START,
                Align::Center => JustifyContent::CENTER,
                Align::End => JustifyContent::FLEX_END,
            },
            gap: Size { width: LengthPercentage::length(gap), height: LengthPercentage::length(0.0) },
            ..Default::default()
        };
        return self.tree.new_with_children(style, boxes).ok();
    }

    fn line(&mut self, kids: &[Kid], around: (NodeId, &Style), depth: u32) -> Option<BoxId> {
        if kids.is_empty() {
            return None;
        }
        if kids.iter().all(|kid| self.isWords(kid, 0)) {
            return self.words(kids, around);
        }
        let blank = |kid: &Kid| matches!(kid, Kid::Node(id) if self.stage.dom.node(*id).is_some_and(|node| !node.isElement() && node.text.trim().is_empty()));
        let spaced = kids.iter().any(blank);
        let mut boxes = Vec::new();
        let mut words: Vec<Kid> = Vec::new();
        for kid in kids {
            if self.isWords(kid, 0) {
                words.push(kid.clone());
                continue;
            }
            boxes.extend(self.words(&std::mem::take(&mut words), around));
            boxes.extend(self.element(kid, depth));
        }
        boxes.extend(self.words(&words, around));
        let gap = if spaced { around.1.fontSize.unwrap_or(16.0) * 0.25 } else { 0.0 };
        return self.row(&boxes, around.1, gap);
    }

    fn element(&mut self, kid: &Kid, depth: u32) -> Option<BoxId> {
        if depth > MAX_DEPTH || self.made.len() > MAX_NODES {
            return None;
        }
        if self.isText(kid) {
            return None;
        }
        let (node, look, kids, tag) = match kid {
            Kid::Pseudo(id, style) => (*id, (**style).clone(), Vec::new(), String::new()),
            Kid::Node(id) => {
                let tag = self.stage.dom.node(*id)?.tag.clone();
                if matches!(tag.as_str(), "style" | "script" | "template" | "head" | "link" | "meta" | "option" | "datalist") {
                    return None;
                }
                (*id, self.look(*id)?.clone(), self.kids(*id, 0), tag)
            }
        };
        let flow = look.flow.as_deref()?.clone();
        if flow.inside == Inside::None {
            return None;
        }
        let mut style = self.convert(&look, &flow);
        let made = if let Some((leaf, size)) = self.replaced(node, &tag, &look, &flow) {
            style.item_is_replaced = true;
            let whole = matches!(leaf, Paint::Picture { .. } | Paint::Svg { .. });
            let id = self.tree.new_leaf_with_context(style, Leaf::Sized(size, whole)).ok()?;
            self.made.insert(id, Made { node, look: look.clone(), leaf: Some(leaf) });
            id
        } else {
            let mut children = Vec::new();
            if let Kid::Pseudo(id, pseudo) = kid {
                // its words stand inside its box
                if pseudo.content.as_deref().is_some_and(|content| !content.is_empty()) {
                    children.extend(self.words(&[Kid::Pseudo(*id, pseudo.clone())], (*id, &look)));
                }
            } else if flow.inside == Inside::Table {
                let (cells, columns) = self.cells(&kids);
                style.grid_template_columns = format!("repeat({}, auto)", columns.max(1)).parse::<taffy::style::GridTemplateTracks<String, _>>().map(|tracks| tracks.tracks.into()).unwrap_or_default();
                for cell in cells {
                    children.extend(self.element(&cell, depth + 1));
                }
            } else {
                children = self.contentsOf(&kids, (node, &look), depth + 1);
            }
            // a button holds what is in it in its middle
            if tag == "button" && flow.inside == Inside::Block {
                (style.display, style.flex_direction, style.justify_content) = (Display::Flex, FlexDirection::Column, JustifyContent::CENTER);
            }
            let id = self.tree.new_with_children(style, &children).ok()?;
            self.made.insert(id, Made { node, look: look.clone(), leaf: None });
            id
        };
        for (side, length) in [
            (Side::Width, look.width),
            (Side::Height, look.height),
            (Side::MaxWidth, look.maxWidth),
            (Side::MaxHeight, look.maxHeight),
            (Side::MinWidth, look.minWidth),
            (Side::MinHeight, look.minHeight),
            (Side::Top, flow.inset[0]),
            (Side::Right, flow.inset[1]),
            (Side::Bottom, flow.inset[2]),
            (Side::Left, flow.inset[3]),
        ] {
            if let Some(Length::Both(part, px)) = length {
                self.mixed.push((made, side, part, px));
            }
        }
        return Some(made);
    }

    // a table is a grid here: its cells one after another, and how many stand in the longest row
    fn cells(&self, kids: &[Kid]) -> (Vec<Kid>, usize) {
        let mut rows: Vec<Vec<Kid>> = Vec::new();
        for kid in kids {
            let (Kid::Node(id), Some((_, flow))) = (kid, self.flowOf(kid)) else {
                continue;
            };
            if flow.inside == Inside::Row {
                rows.push(self.kids(*id, 0).into_iter().filter(|cell| !self.isText(cell)).collect());
            } else {
                rows.push(vec![kid.clone()]);
            }
        }
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        return (rows.into_iter().flatten().collect(), columns);
    }

    // pictures, drawings and fields, which have a size of their own
    fn replaced(&self, id: NodeId, tag: &str, look: &Style, flow: &Flow) -> Option<(Paint, [f32; 2])> {
        let node = self.stage.dom.node(id).filter(|_| !tag.is_empty())?;
        let given = |name: &str| node.attribute(name).and_then(|value| value.trim_end_matches("px").parse::<f32>().ok());
        let color = look.fill.or(look.color).unwrap_or([255; 4]);
        match tag {
            "img" => {
                let url = node.attribute("src").unwrap_or_default().to_string();
                // until it is read, the size css gives it stands for its own
                let fixed = |length: Option<Length>| if let Some(Length::Px(px)) = length { px } else { 0.0 };
                let own = self.stage.pictures.get(&url).copied().unwrap_or([fixed(look.width), fixed(look.height)]);
                let ratio = if own[0] > 0.0 { own[1] / own[0] } else { 1.0 };
                let size = match (given("width"), given("height")) {
                    (Some(width), Some(height)) => [width, height],
                    (Some(width), None) => [width, width * ratio],
                    (None, Some(height)) => [height / ratio, height],
                    (None, None) => own,
                };
                return Some((Paint::Picture { url, fit: flow.fit, place: [Length::Part(0.5); 2], tiles: false, filter: look.filter }, size));
            }
            "canvas" => {
                let size = [given("width").unwrap_or(300.0), given("height").unwrap_or(150.0)];
                let (url, drawn) = (self.stage.canvases)(id)?;
                return Some((Paint::Picture { url, fit: Fit::Cover, place: [Length::Part(0.5); 2], tiles: false, filter: drawn.or(look.filter) }, size));
            }
            "svg" => {
                let shape: Vec<f32> = node.attribute("viewBox").unwrap_or_default().split([' ', ',']).filter_map(|part| part.parse().ok()).collect();
                let own = if let [_, _, width, height] = shape[..] { [width, height] } else { [24.0, 24.0] };
                let size = [given("width").unwrap_or(own[0]), given("height").unwrap_or(own[1])];
                // sizes and colours its own nodes get from css are written into it
                return Some((Paint::Svg { source: self.stage.dom.outerHtml(id), color }, size));
            }
            "input" | "textarea" | "select" => {}
            _ => return None,
        }

        let text = |name: &str| node.attribute(name).unwrap_or_default().to_string();
        let value = self.stage.values.get(&id).cloned();
        let size = look.fontSize.unwrap_or(14.0);
        let mut field = Field {
            kind: Kind::Line,
            value: value.clone().unwrap_or_else(|| text("value")),
            hint: text("placeholder"),
            options: Vec::new(),
            values: Vec::new(),
            chosen: 0,
            on: node.attribute("checked").is_some(),
            range: [given("min").unwrap_or(0.0), given("max").unwrap_or(100.0), given("step").unwrap_or(1.0)],
            disabled: node.attribute("disabled").is_some(),
            color: look.color.unwrap_or([255; 4]),
            size,
            align: flow.align,
        };
        let wide = |count: f32| count * size * 0.5;
        let own = match (tag, node.attribute("type").unwrap_or("text")) {
            ("textarea", _) => {
                field.kind = Kind::Area;
                field.value = value.unwrap_or_else(|| self.stage.dom.textOf(id));
                [wide(given("cols").unwrap_or(40.0)), given("rows").unwrap_or(2.0) * size * 1.3]
            }
            ("select", _) => {
                field.kind = Kind::Select;
                let options = optionsOf(self.stage.dom, id);
                field.options = options.iter().map(|option| self.stage.dom.textOf(*option).trim().to_string()).collect();
                field.values = options.iter().map(|option| optionValue(self.stage.dom, *option)).collect();
                field.chosen = chosenOption(self.stage.dom, id, value.as_deref());
                let longest = field.options.iter().map(|option| option.chars().count()).max().unwrap_or(0);
                [wide(longest as f32) + 36.0, size * 1.3]
            }
            (_, "checkbox" | "radio") => {
                field.kind = Kind::Check;
                [16.0, 16.0]
            }
            (_, "range") => {
                field.kind = Kind::Range;
                [130.0, 16.0]
            }
            (_, "color") => {
                field.kind = Kind::Color;
                [44.0, 24.0]
            }
            (_, "hidden" | "file") => return Some((Paint::Text(Text::default()), [0.0; 2])),
            (_, kind) => {
                field.kind = match kind {
                    "password" => Kind::Password,
                    "number" => Kind::Number,
                    "button" | "submit" | "reset" => {
                        let run = self.run(id, look, field.value.clone());
                        let words = Text { runs: vec![run], align: Align::Center, wrap: false, rows: Some(1), lineHeight: None };
                        let size = self.stage.fonts.measure(&words, f32::INFINITY);
                        return Some((Paint::Text(words), size));
                    }
                    _ => Kind::Line,
                };
                [wide(given("size").unwrap_or(20.0)), size * 1.3]
            }
        };
        return Some((Paint::Field(field), own));
    }

    fn convert(&self, look: &Style, flow: &Flow) -> taffy::Style {
        let side = |lengths: [Option<Length>; 4], i: usize| lengths[i].unwrap_or(Length::Px(0.0));
        let margin = |i: usize| if flow.autoMargin[i] { LengthPercentageAuto::auto() } else { free(Some(side(look.margin, i))) };
        let border = |i: usize| LengthPercentage::length(look.borderWidth[i].unwrap_or(0.0));
        let spill = |spill: Spill| match spill {
            Spill::Show => Overflow::Visible,
            Spill::Hide => Overflow::Hidden,
            Spill::Scroll => Overflow::Scroll,
        };
        let mut style = taffy::Style {
            display: match flow.inside {
                Inside::Flex => Display::Flex,
                Inside::Grid | Inside::Table => Display::Grid,
                _ if flow.snug || flow.spill != [Spill::Show; 2] || flow.inline => Display::FlowRoot,
                _ => Display::Block,
            },
            box_sizing: if flow.borderBox { BoxSizing::BorderBox } else { BoxSizing::ContentBox },
            overflow: Point { x: spill(flow.spill[0]), y: spill(flow.spill[1]) },
            scrollbar_width: 0.0,
            position: flow.position,
            float: flow.float,
            clear: flow.clear,
            inset: taffy::Rect { top: free(flow.inset[0]), right: free(flow.inset[1]), bottom: free(flow.inset[2]), left: free(flow.inset[3]) },
            size: Size { width: extent(look.width), height: extent(look.height) },
            min_size: Size { width: free(look.minWidth), height: free(look.minHeight) },
            max_size: Size { width: free(look.maxWidth), height: free(look.maxHeight) },
            aspect_ratio: flow.ratio,
            margin: taffy::Rect { top: margin(0), right: margin(1), bottom: margin(2), left: margin(3) },
            padding: taffy::Rect { top: space(side(look.padding, 0)), right: space(side(look.padding, 1)), bottom: space(side(look.padding, 2)), left: space(side(look.padding, 3)) },
            border: taffy::Rect { top: border(0), right: border(1), bottom: border(2), left: border(3) },
            flex_direction: flow.direction,
            flex_wrap: flow.wrap,
            flex_grow: flow.grow,
            flex_shrink: flow.shrink,
            flex_basis: extent(flow.basis),
            gap: Size { width: LengthPercentage::length(flow.gaps[1].max(0.0)), height: LengthPercentage::length(flow.gaps[0].max(0.0)) },
            align_self: flow.alignSelf,
            justify_self: flow.justifySelf,
            ..Default::default()
        };
        if let Some(align) = flow.alignItems {
            style.align_items = align;
        }
        if let Some(align) = flow.alignContent {
            style.align_content = align;
        }
        if let Some(justify) = flow.justifyItems {
            style.justify_items = justify;
        }
        if let Some(justify) = flow.justifyContent {
            style.justify_content = justify;
        }
        if flow.inside == Inside::Grid {
            let read = |tracks: &str| tracks.parse::<taffy::style::GridTemplateTracks<String, _>>().map(|tracks| tracks.tracks.into()).unwrap_or_default();
            (style.grid_template_columns, style.grid_template_rows) = (read(&flow.columns), read(&flow.rows));
            style.grid_auto_flow = flow.autoFlow;
        }
        (style.grid_column, style.grid_row) = (line(&flow.column), line(&flow.row));
        return style;
    }

    // `origin` is where the box this one is placed in starts on screen, `scale` a turn and how opaque it is
    #[allow(clippy::too_many_arguments)]
    fn paint(&self, id: BoxId, origin: [f32; 2], clip: Rect, opacity: f32, shift: [f32; 2], scene: &mut Scene, depth: u32) {
        let Ok(layout) = self.tree.layout(id) else {
            return;
        };
        if depth > MAX_DEPTH * 2 {
            return;
        }
        let mut rect = [origin[0] + layout.location.x + shift[0], origin[1] + layout.location.y + shift[1], layout.size.width, layout.size.height];
        let made = self.made.get(&id);
        let (mut clip, mut opacity) = (clip, opacity);
        let mut scroll = [0.0; 2];
        if let Some(Made { node, look, leaf }) = made {
            let flow = look.flow.as_deref().cloned().unwrap_or_default();
            if leaf.is_none() || !matches!(leaf, Some(Paint::Text(_))) || self.stage.dom.node(*node).is_some_and(|node| node.tag == "input") {
                rect[0] += flow.shift[0].of(rect[2]);
                rect[1] += flow.shift[1].of(rect[3]);
                // a panel put beside a button stands where Spotify has room for it: here it is moved to fit
                let over = rect[0] + rect[2] - self.stage.screen.width;
                let put = flow.position.is_out_of_flow() && matches!(flow.inset[3], Some(Length::Px(left)) if left > 0.0);
                if put && over > 0.0 && rect[2] < self.stage.screen.width && rect[0] < self.stage.screen.width {
                    rect[0] -= over + 8.0;
                }
                opacity *= look.opacity.unwrap_or(1.0);
                scene.rects.entry(*node).or_insert(rect);
            }
            if look.scale == Some(0.0) || opacity <= 0.004 {
                return;
            }
            if !flow.unseen {
                self.draw(layout, *node, look, &flow, leaf.as_ref(), rect, clip, opacity, scene);
            }
            if leaf.is_none() && flow.spill != [Spill::Show; 2] {
                clip = cut(clip, rect);
                if flow.spill.contains(&Spill::Scroll) {
                    let most = [(layout.scroll_width()).max(0.0), (layout.scroll_height()).max(0.0)];
                    let asked = self.stage.scrolled.get(node).copied().unwrap_or([0.0; 2]);
                    scroll = [asked[0].clamp(0.0, most[0]), asked[1].clamp(0.0, most[1])];
                    scene.scrolls.push(Scroll { node: *node, rect, clip, at: scroll, most });
                }
            }
        }

        // what is taken out of the flow is placed by the box it stands in, not by its parent
        let inFlow = self.tree.children(id).unwrap_or_default();
        let inFlow = inFlow.into_iter().filter(|child| !self.tree.style(*child).is_ok_and(|style| style.position.is_out_of_flow()));
        let mut layers: Vec<(i32, bool, BoxId)> = inFlow.map(|child| {
            let flow = self.made.get(&child).and_then(|made| made.look.flow.as_deref());
            let placed = flow.is_some_and(|flow| flow.position != Position::Static);
            let level = self.made.get(&child).and_then(|made| made.look.zIndex).unwrap_or(0);
            return (if placed { level } else { 0 }, placed, child);
        }).collect();
        layers.extend(self.tree.hoisted_children(id).unwrap_or_default().iter().map(|child| {
            return (self.made.get(child).and_then(|made| made.look.zIndex).unwrap_or(0), true, *child);
        }));
        layers.sort_by_key(|(level, placed, _)| (*level, *placed));
        for (_, _, child) in layers {
            let fixed = self.tree.style(child).is_ok_and(|style| style.position == Position::Fixed);
            let start = if fixed { [rect[0], rect[1]] } else { [rect[0] - scroll[0], rect[1] - scroll[1]] };
            let (items, hits) = (scene.items.len(), scene.hits.len());
            self.paint(child, start, clip, opacity, [0.0; 2], scene, depth + 1);
            if depth == 0 && (scene.items.len(), scene.hits.len()) != (items, hits) {
                let rect = scene.hits[hits..].iter().map(|hit| cut(hit.rect, hit.clip)).filter(|rect| rect[2] > 0.0 && rect[3] > 0.0).reduce(around);
                scene.islands.push(Island { items: items..scene.items.len(), rect: rect.unwrap_or([0.0; 4]), inApp: self.inApp.contains(&child) });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(&self, layout: &Layout, node: NodeId, look: &Style, flow: &Flow, leaf: Option<&Paint>, rect: Rect, clip: Rect, opacity: f32, scene: &mut Scene) {
        let least = rect[2].min(rect[3]) / 2.0;
        let radius = look.radius.map(|corners| corners.map(|corner| corner.of(rect[2]).clamp(0.0, least.max(0.0)))).unwrap_or([0.0; 4]);
        let mut add = |rect: Rect, paint: Paint| scene.items.push(Item { node, rect, clip, opacity, turn: flow.turn, radius, paint });
        let shown = clip[2] > 0.0 && clip[3] > 0.0;
        if shown && drawsBox(look) {
            add(rect, Paint::Box(Box::new(Style { flow: None, ..look.clone() })));
        }
        if let Some(Image::Url(url)) = look.image.as_ref().filter(|_| shown && !matches!(leaf, Some(Paint::Picture { .. }))) {
            add(rect, Paint::Picture { url: url.clone(), fit: flow.fit, place: flow.place, tiles: flow.tiles, filter: look.filter });
        }
        let words = matches!(leaf, Some(Paint::Text(_)));
        if let Some(leaf) = leaf.filter(|_| shown) {
            let content = [
                rect[0] + layout.border.left + layout.padding.left,
                rect[1] + layout.border.top + layout.padding.top,
                layout.content_box_width().max(0.0),
                layout.content_box_height().max(0.0),
            ];
            add(content, leaf.clone());
        }
        if !flow.through {
            let words = words.then(|| scene.items.len().saturating_sub(1));
            scene.hits.push(Hit { node, rect, clip, hand: flow.hand, words });
        }
    }
}

struct Rect4 {
    left: f32,
    top: f32,
}

impl From<Rect4> for taffy::Rect<LengthPercentageAuto> {
    fn from(place: Rect4) -> Self {
        return Self {
            left: LengthPercentageAuto::length(place.left),
            top: LengthPercentageAuto::length(place.top),
            right: LengthPercentageAuto::auto(),
            bottom: LengthPercentageAuto::auto(),
        };
    }
}

pub fn optionsOf(dom: &Dom, select: NodeId) -> Vec<NodeId> {
    let mut options = Vec::new();
    for child in dom.elementChildren(select) {
        match dom.node(child).map(|node| node.tag.as_str()) {
            Some("option") => options.push(child),
            Some("optgroup") => options.extend(optionsOf(dom, child)),
            _ => {}
        }
    }
    return options;
}

pub fn optionValue(dom: &Dom, option: NodeId) -> String {
    return dom.node(option).and_then(|node| node.attribute("value")).map(str::to_string).unwrap_or_else(|| dom.textOf(option).trim().to_string());
}

// the option a select shows: the one with its value, else the one marked, else the first
pub fn chosenOption(dom: &Dom, select: NodeId, value: Option<&str>) -> usize {
    let options = optionsOf(dom, select);
    let named = value.and_then(|value| options.iter().position(|option| optionValue(dom, *option) == value));
    return named.or_else(|| options.iter().position(|option| dom.node(*option).is_some_and(|node| node.attribute("selected").is_some()))).unwrap_or(0);
}

// no narrower than the longest word, unless what is left out ends in dots
fn leastWidth(text: &Text, fonts: &dyn Fonts) -> f32 {
    if !text.wrap {
        return if text.rows.is_some() { 0.0 } else { f32::INFINITY };
    }
    let longest = text.runs.iter().flat_map(|run| run.text.split_whitespace().map(move |word| (word.chars().count() as f32 * run.size, run, word))).max_by(|a, b| a.0.total_cmp(&b.0));
    let Some((_, run, word)) = longest else {
        return 0.0;
    };
    let word = Text { runs: vec![Run { text: word.to_string(), ..run.clone() }], ..Text::default() };
    return fonts.measure(&word, f32::INFINITY)[0].ceil();
}

// runs of space count as one, and none at the ends, as in a page
fn tidy(runs: &mut Vec<Run>, pre: bool) {
    if !pre {
        let mut spaced = true;
        for run in runs.iter_mut() {
            if run.text == "\n" {
                spaced = true;
                continue;
            }
            let mut text = String::with_capacity(run.text.len());
            for c in run.text.chars() {
                // a space that does not break is a character like any other
                if c.is_whitespace() && c != '\u{a0}' {
                    if !spaced {
                        text.push(' ');
                    }
                    spaced = true;
                } else {
                    text.push(if c == '\u{a0}' { ' ' } else { c });
                    spaced = false;
                }
            }
            run.text = text;
        }
        if let Some(last) = runs.iter_mut().rev().find(|run| !run.text.is_empty()) {
            last.text.truncate(last.text.trim_end_matches(' ').len());
        }
    }
    runs.retain(|run| !run.text.is_empty());
}

#[cfg(test)]
mod tests {
    use super::*;

    // every letter as wide as half its height
    struct Plain;

    impl Fonts for Plain {
        fn measure(&self, text: &Text, width: f32) -> [f32; 2] {
            let size = text.runs.iter().map(|run| run.size).fold(0.0, f32::max);
            let wide: f32 = text.runs.iter().map(|run| run.text.chars().count() as f32 * run.size / 2.0).sum();
            let lines = if text.wrap && width > 0.0 && width.is_finite() { (wide / width).ceil().max(1.0) } else { 1.0 };
            let lines = text.rows.map_or(lines, |rows| lines.min(rows as f32));
            return [wide.min(width), lines * text.lineHeight.unwrap_or(size)];
        }

        fn runAt(&self, text: &Text, _width: f32, at: [f32; 2]) -> Option<usize> {
            let mut left = 0.0;
            return text.runs.iter().position(|run| {
                left += run.text.chars().count() as f32 * run.size / 2.0;
                return at[0] < left;
            });
        }
    }

    const SCREEN: Screen = Screen { width: 1000.0, height: 600.0, dark: true };

    struct Page {
        dom: Dom,
        scene: Scene,
    }

    impl Page {
        fn new(html: &str, css: &str) -> Self {
            return Self::with(html, css, HashMap::new());
        }

        fn with(html: &str, css: &str, scrolled: HashMap<NodeId, [f32; 2]>) -> Self {
            let mut dom = Dom::parse("<body><div id=\"bar\"></div></body>");
            dom.readsStyles = true;
            let holder = dom.create("div");
            dom.setHtml(holder, html);
            let body = 2;
            let bar = 3;
            for child in dom.node(holder).unwrap().children.clone() {
                let inBar = dom.node(child).unwrap().attribute("data-in-bar").is_some();
                dom.insert(if inBar { bar } else { body }, child, 0);
            }
            let places = HashMap::from([(bar, [100.0, 500.0, 400.0, 10.0])]);
            let stage = Stage {
                dom: &dom, screen: SCREEN, fonts: &Plain, places: &places, scrolled: &scrolled, pictures: &HashMap::new(),
                canvases: &|_| None, values: &HashMap::new(), limit: std::time::Instant::now() + std::time::Duration::from_secs(20),
            };
            let base = include_str!("../../runtime/page.css");
            let scene = scene(&stage, &mut Styler::new(&format!("{base}{css}")), &|_| None).unwrap();
            return Self { dom, scene };
        }

        fn id(&self, selector: &str) -> NodeId {
            let found = crate::selector::Selector::parse(selector).unwrap().query(&self.dom, 1, false);
            return *found.first().unwrap_or_else(|| panic!("{selector}"));
        }

        fn rect(&self, selector: &str) -> Rect {
            return self.scene.rects[&self.id(selector)];
        }

        fn words(&self) -> Vec<String> {
            return self.scene.items.iter().filter_map(|item| match &item.paint {
                Paint::Text(text) => Some(text.runs.iter().map(|run| run.text.as_str()).collect()),
                _ => None,
            }).collect();
        }
    }

    #[test]
    fn aPopupStandsInTheMiddle() {
        let page = Page::new(
            "<div class='over'><div class='box'><h1>Title</h1><p>some   words\n here</p></div></div>",
            ".over{position:fixed;inset:0;display:flex;align-items:center;justify-content:center} .box{width:400px;height:200px;background:#222;padding:10px} h1{font-size:20px;margin:0}",
        );
        assert_eq!(page.rect(".box"), [300.0, 200.0, 400.0, 200.0]);
        assert_eq!(page.rect("h1"), [310.0, 210.0, 380.0, 26.0]);
        assert_eq!(page.words(), ["Title", "some words here"]);
        assert_eq!(page.scene.at(305.0, 205.0, &Plain).unwrap().node, page.id(".box"));
        assert_eq!(page.scene.at(5.0, 5.0, &Plain).unwrap().node, page.id(".over"));
    }

    #[test]
    fn whatFollowsThePageIsBelowTheWindow() {
        let page = Page::new("<div class='x'>words</div>", "");
        assert_eq!(page.rect(".x")[1], 600.0);
        assert!(page.scene.at(5.0, 5.0, &Plain).is_none());
    }

    #[test]
    fn marksStandOnThePartTheyArePutIn() {
        let page = Page::new("<div data-in-bar class='m'>[</div>", ".m{position:absolute;left:25%;top:-7px;font-size:10px}");
        assert_eq!(page.rect(".m"), [200.0, 493.0, 5.0, 13.0]);
    }

    #[test]
    fn mixedLengthsAreExact() {
        let page = Page::new("<div class='o'><div class='i'></div></div>", ".o{position:fixed;left:0;top:0;width:300px;height:100px;padding:10px} .i{width:calc(100% - 20px);height:calc(50% + 5px)}");
        assert_eq!(page.rect(".i"), [10.0, 10.0, 260.0, 45.0]);
    }

    #[test]
    fn floatsAndTablesAndGrids() {
        let page = Page::new(
            "<div class='o'><div class='l'></div><div class='r'></div></div><div class='t'><div class='tr'><div class='a'>k</div><div class='b'>v</div></div><div class='tr'><div class='c'>k</div><div class='d'>v</div></div></div><div class='g'><i></i><b></b></div>",
            ".o,.t,.g{position:fixed;left:0;top:0;width:200px} .l{float:left;width:50px;height:10px} .r{float:right;width:40px;height:10px}
             .t{display:table} .tr{display:table-row} .a,.b,.c,.d{display:table-cell} .g{display:grid;grid-template-columns:1fr 3fr} .g>*{height:5px}",
        );
        assert_eq!((page.rect(".l")[0], page.rect(".r")[0]), (0.0, 160.0));
        assert_eq!((page.rect(".b")[0], page.rect(".d")[0]), (100.0, 100.0));
        assert_eq!(page.rect(".c")[1], page.rect(".a")[3]);
        assert_eq!(page.rect(".g b"), [50.0, 0.0, 150.0, 5.0]);
    }

    #[test]
    fn listsScroll() {
        let css = ".o{position:fixed;left:0;top:0;width:100px;height:50px;overflow:auto} .o div{height:40px}";
        let html = "<div class='o'><div class='a'></div><div class='b'></div><div class='c'></div></div>";
        let still = Page::new(html, css);
        let list = still.scene.scrolls[0];
        assert_eq!((list.most[1], still.rect(".b")[1]), (70.0, 40.0));
        let moved = Page::with(html, css, HashMap::from([(list.node, [0.0, 1000.0])]));
        assert_eq!((moved.scene.scrolls[0].at[1], moved.rect(".b")[1]), (70.0, -30.0));
        assert!(moved.scene.at(5.0, 60.0, &Plain).is_none(), "nothing outside the list can be clicked");
    }

    #[test]
    fn linesHoldWordsAndButtons() {
        let page = Page::new(
            "<p class='o'>By <a href='x'>name</a> <button>go</button></p>",
            ".o{position:fixed;left:0;top:0;width:300px;margin:0;font-size:10px} button{padding:0;border:0;font-size:10px}",
        );
        assert_eq!(page.words(), ["By name", "go"]);
        assert_eq!(page.scene.at(17.0, 5.0, &Plain).unwrap().node, page.id("a"), "a link inside words is found");
        assert!(page.rect("button")[0] > 35.0);
    }

    #[test]
    fn nothingIsDrawnOfWhatIsHidden() {
        let page = Page::new("<div class='o' hidden>x</div><div class='p'>y</div><div class='q'>z</div>", ".p{position:fixed;visibility:hidden} .q{position:fixed;pointer-events:none;left:0;top:0}");
        assert_eq!(page.words(), ["z"]);
        assert!(page.scene.hits.is_empty());
    }

    #[test]
    fn theHighestIsOnTop() {
        let page = Page::new("<div class='a s'></div><div class='b s'></div>", ".s{position:fixed;left:0;top:0;width:9px;height:9px} .a{z-index:5} .b{z-index:2}");
        assert_eq!(page.scene.at(3.0, 3.0, &Plain).unwrap().node, page.id(".a"));
    }

    #[test]
    fn orderAndOwnStylesCount() {
        let page = Page::new("<div style='position:fixed;left:0;top:0;display:flex'><i class='a' style='order:2;width:50px'></i><i class='b' style='order:1;width:60px;height:5px'></i></div>", "");
        assert_eq!((page.rect(".a")[0], page.rect(".b")[0]), (60.0, 0.0));
    }

    #[test]
    fn theDeepestPageFitsTheStack() {
        // half of what the window's own thread has, in the build people run; the other needs several times as much
        let room = if cfg!(debug_assertions) { 8 << 20 } else { 1 << 20 };
        std::thread::Builder::new().stack_size(room).spawn(|| {
            for tag in ["div style='display:flex;flex-direction:column;padding:1%'", "div style='display:grid'", "p", "b"] {
                let page = Page::new(&format!("<div style='position:fixed;left:0;top:0'>{}x</div>", format!("<{tag}>").repeat(150)), "");
                assert!(!page.scene.hits.is_empty(), "{tag}");
                page.dom.html(1);
                page.dom.textOf(1);
            }
        }).unwrap().join().unwrap();
    }

    #[test]
    fn selectsShowWhatIsChosen() {
        let page = Page::new("<select class='o'><option value='a'>One</option><option value='b' selected>Two</option></select>", ".o{position:fixed}");
        let field = page.scene.items.iter().find_map(|item| match &item.paint {
            Paint::Field(field) => Some(field.clone()),
            _ => None,
        }).unwrap();
        assert_eq!((field.kind, field.options.len(), field.chosen), (Kind::Select, 2, 1));
    }
}
