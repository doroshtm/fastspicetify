// how what a script adds is laid out: the css a theme's own parts have no use for, since spotifast places those
use taffy::style::{AlignContent, AlignItems, Clear, FlexDirection, FlexWrap, Float, GridAutoFlow, Position};

use crate::css::Screen;
use crate::value::{Length, Units, function, length, number, split};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Inside {
    #[default]
    Block,
    Flex,
    Grid,
    Table,
    Row,
    // its children stand in its place
    Contents,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Spill {
    #[default]
    Show,
    Hide,
    Scroll,
}

// how a picture fills its box
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fit {
    #[default]
    Fill,
    Cover,
    Contain,
    // its own size
    None,
    Size([Option<Length>; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineHeight {
    Times(f32),
    Px(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    // stands in a line with what is beside it
    pub inline: bool,
    pub inside: Inside,
    pub position: Position,
    pub inset: [Option<Length>; 4],
    // margins that take what room is left, in the order the sides have
    pub autoMargin: [bool; 4],
    pub direction: FlexDirection,
    pub wrap: FlexWrap,
    pub grow: f32,
    pub shrink: f32,
    pub basis: Option<Length>,
    pub alignItems: Option<AlignItems>,
    pub alignSelf: Option<AlignItems>,
    pub alignContent: Option<AlignContent>,
    pub justifyItems: Option<AlignItems>,
    pub justifySelf: Option<AlignItems>,
    pub justifyContent: Option<AlignContent>,
    pub order: i32,
    pub gaps: [f32; 2],
    // the grid's columns and rows, and where in one this stands, with every length in pixels
    pub columns: String,
    pub rows: String,
    pub column: String,
    pub row: String,
    pub autoFlow: GridAutoFlow,
    pub float: Float,
    pub clear: Clear,
    pub spill: [Spill; 2],
    pub ratio: Option<f32>,
    pub borderBox: bool,
    // as wide as what is in it, not as its parent
    pub snug: bool,
    pub shift: [Length; 2],
    // a quarter of a turn is 90
    pub turn: f32,
    pub fit: Fit,
    // where in its box the picture stands
    pub place: [Length; 2],
    pub tiles: bool,
    pub ellipsis: bool,
    pub clamp: Option<usize>,
    // the keyframes that stay once they have played
    pub ends: Option<String>,
    // what follows comes down from the parent
    pub unseen: bool,
    pub align: Align,
    pub lineHeight: Option<LineHeight>,
    pub nowrap: bool,
    pub pre: bool,
    pub italic: bool,
    pub mono: bool,
    // the pointer goes through it
    pub through: bool,
    pub hand: bool,
}

impl Default for Flow {
    fn default() -> Self {
        return Self {
            inline: true,
            inside: Inside::Block,
            position: Position::Static,
            inset: [None; 4],
            autoMargin: [false; 4],
            direction: FlexDirection::Row,
            wrap: FlexWrap::NoWrap,
            grow: 0.0,
            shrink: 1.0,
            basis: None,
            alignItems: None,
            alignSelf: None,
            alignContent: None,
            justifyItems: None,
            justifySelf: None,
            justifyContent: None,
            order: 0,
            gaps: [0.0; 2],
            columns: String::new(),
            rows: String::new(),
            column: String::new(),
            row: String::new(),
            autoFlow: GridAutoFlow::Row,
            float: Float::None,
            clear: Clear::None,
            spill: [Spill::Show; 2],
            ratio: None,
            // Spotify's page asks this of every box
            borderBox: true,
            snug: false,
            shift: [Length::Px(0.0); 2],
            turn: 0.0,
            fit: Fit::Fill,
            place: [Length::Px(0.0); 2],
            tiles: true,
            ellipsis: false,
            clamp: None,
            ends: None,
            unseen: false,
            align: Align::Start,
            lineHeight: None,
            nowrap: false,
            pre: false,
            italic: false,
            mono: false,
            through: false,
            hand: false,
        };
    }
}

impl Flow {
    // what a node starts with: only what css hands down
    pub fn under(above: &Flow) -> Self {
        return Self {
            unseen: above.unseen,
            align: above.align,
            lineHeight: above.lineHeight,
            nowrap: above.nowrap,
            pre: above.pre,
            italic: above.italic,
            mono: above.mono,
            through: above.through,
            hand: above.hand,
            ..Self::default()
        };
    }

    pub fn set(&mut self, name: &str, value: &str, units: &Units, screen: &Screen) {
        let value = value.trim();
        let clears = matches!(value, "unset" | "initial" | "revert" | "revert-layer");
        let size = |value: &str| length(value, units);
        let name = name.strip_prefix("-webkit-").unwrap_or(name);
        let words = || split(value, ' ');
        match name {
            "display" => self.display(value),
            "visibility" => self.unseen = matches!(value, "hidden" | "collapse"),
            "position" => {
                self.position = match value {
                    "relative" => Position::Relative,
                    "absolute" => Position::Absolute,
                    "fixed" => Position::Fixed,
                    "sticky" => Position::Sticky,
                    _ => Position::Static,
                }
            }
            "top" | "inset-block-start" => self.inset[0] = size(value),
            "right" | "inset-inline-end" => self.inset[1] = size(value),
            "bottom" | "inset-block-end" => self.inset[2] = size(value),
            "left" | "inset-inline-start" => self.inset[3] = size(value),
            "inset" => {
                let sides: Vec<Option<Length>> = words().into_iter().map(size).collect();
                self.inset = around(&sides, None);
            }
            "margin" => {
                let sides: Vec<bool> = words().into_iter().map(|word| word == "auto").collect();
                self.autoMargin = around(&sides, false);
            }
            "margin-inline" => (self.autoMargin[1], self.autoMargin[3]) = (value.contains("auto"), value.contains("auto")),
            "margin-top" | "margin-block-start" => self.autoMargin[0] = value == "auto",
            "margin-right" | "margin-inline-end" => self.autoMargin[1] = value == "auto",
            "margin-bottom" | "margin-block-end" => self.autoMargin[2] = value == "auto",
            "margin-left" | "margin-inline-start" => self.autoMargin[3] = value == "auto",
            "flex-direction" => self.turnTo(value),
            "flex-wrap" => self.wrapTo(value),
            "flex-flow" => {
                for word in words() {
                    self.turnTo(word);
                    self.wrapTo(word);
                }
            }
            "flex-grow" => self.grow = number(value).unwrap_or(0.0).max(0.0),
            "flex-shrink" => self.shrink = number(value).unwrap_or(1.0).max(0.0),
            "flex-basis" => self.basis = size(value),
            "flex" => self.flex(value, units),
            "align-items" => self.alignItems = items(value),
            "align-self" => self.alignSelf = items(value),
            "align-content" => self.alignContent = content(value),
            "justify-items" => self.justifyItems = items(value),
            "justify-self" => self.justifySelf = items(value),
            "justify-content" => self.justifyContent = content(value),
            "place-items" => (self.alignItems, self.justifyItems) = both(&words(), items),
            "place-self" => (self.alignSelf, self.justifySelf) = both(&words(), items),
            "place-content" => (self.alignContent, self.justifyContent) = both(&words(), content),
            "order" => self.order = number(value).unwrap_or(0.0) as i32,
            "gap" | "grid-gap" => {
                let gaps: Vec<f32> = words().into_iter().filter_map(size).map(|gap| gap.of(0.0)).collect();
                if let Some(first) = gaps.first() {
                    self.gaps = [*first, *gaps.get(1).unwrap_or(first)];
                }
            }
            "row-gap" | "grid-row-gap" => self.gaps[0] = size(value).map_or(0.0, |gap| gap.of(0.0)),
            "column-gap" | "grid-column-gap" => self.gaps[1] = size(value).map_or(0.0, |gap| gap.of(0.0)),
            "grid-template-columns" => self.columns = tracks(value, units),
            "grid-template-rows" => self.rows = tracks(value, units),
            "grid-template" => {
                if let Some((rows, columns)) = value.split_once('/') {
                    (self.rows, self.columns) = (tracks(rows, units), tracks(columns, units));
                }
            }
            "grid-column" => self.column = value.to_string(),
            "grid-row" => self.row = value.to_string(),
            "grid-auto-flow" => {
                self.autoFlow = match (value.contains("column"), value.contains("dense")) {
                    (true, true) => GridAutoFlow::ColumnDense,
                    (true, false) => GridAutoFlow::Column,
                    (false, true) => GridAutoFlow::RowDense,
                    (false, false) => GridAutoFlow::Row,
                }
            }
            "float" => {
                self.float = match value {
                    "left" | "inline-start" => Float::Left,
                    "right" | "inline-end" => Float::Right,
                    _ => Float::None,
                }
            }
            "clear" => {
                self.clear = match value {
                    "left" => Clear::Left,
                    "right" => Clear::Right,
                    "both" => Clear::Both,
                    _ => Clear::None,
                }
            }
            "overflow" => {
                let sides = words();
                let first = spill(sides.first().unwrap_or(&""));
                self.spill = [first, sides.get(1).map_or(first, |side| spill(side))];
            }
            "overflow-x" => self.spill[0] = spill(value),
            "overflow-y" => self.spill[1] = spill(value),
            "aspect-ratio" => {
                let parts: Vec<f32> = value.split('/').filter_map(number).collect();
                self.ratio = match parts[..] {
                    [ratio] => Some(ratio),
                    [width, height] if height > 0.0 => Some(width / height),
                    _ => None,
                }
                .filter(|ratio| *ratio > 0.0);
            }
            "box-sizing" => self.borderBox = value != "content-box",
            "width" | "inline-size" => self.snug = matches!(value, "max-content" | "min-content" | "fit-content"),
            "transform" => self.transform(value, units),
            "translate" => {
                let sides: Vec<Length> = words().into_iter().filter_map(size).collect();
                self.shift = [sides.first().copied(), sides.get(1).copied()].map(|side| side.unwrap_or(Length::Px(0.0)));
            }
            "object-fit" => self.fit = fit(value, units).unwrap_or(Fit::Fill),
            "background-size" => self.fit = fit(split(value, ',').first().unwrap_or(&""), units).unwrap_or(Fit::None),
            "object-position" | "background-position" => self.place = place(split(value, ',').first().unwrap_or(&""), units),
            "background-repeat" => self.tiles = !value.contains("no-repeat"),
            "background" => {
                // a picture stands at its own size until something says otherwise
                self.fit = Fit::None;
                let layer = split(value, ',').into_iter().find(|layer| layer.contains("url(")).unwrap_or(value);
                self.tiles = !layer.contains("no-repeat");
                let (before, after) = layer.split_once(" / ").or_else(|| layer.rsplit_once('/').filter(|(before, _)| !before.contains("url(") || before.contains(')'))).unwrap_or((layer, ""));
                let after = split(after, ' ');
                let pair = after.iter().take(2).copied().collect::<Vec<_>>().join(" ");
                let named = after.first().filter(|word| length(word, units).is_none()).and_then(|word| fit(word, units));
                self.fit = named.or_else(|| fit(&pair, units)).unwrap_or(Fit::None);
                self.place = place(before, units);
            }
            "background-image" if self.fit == Fit::Fill => self.fit = Fit::None,
            "text-overflow" => self.ellipsis = value.contains("ellipsis"),
            "line-clamp" => self.clamp = number(value).map(|lines| lines.max(1.0) as usize),
            "animation" => {
                let stays = words().iter().any(|word| matches!(*word, "forwards" | "both"));
                let known = ["forwards", "both", "ease", "ease-in", "ease-out", "ease-in-out", "linear", "infinite", "normal", "alternate", "running", "none"];
                let named = words().into_iter().find(|word| !known.contains(word) && word.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '-') && !word.contains('('));
                self.ends = named.filter(|_| stays).map(str::to_string);
            }
            "text-align" => {
                self.align = match value {
                    "center" | "-webkit-center" => Align::Center,
                    "right" | "end" => Align::End,
                    "inherit" => self.align,
                    _ => Align::Start,
                }
            }
            "line-height" => {
                self.lineHeight = match (number(value), size(value)) {
                    _ if clears || value == "normal" => None,
                    (Some(times), _) if times > 0.0 => Some(LineHeight::Times(times)),
                    (_, Some(size)) => Some(LineHeight::Px(size.of(units.font))),
                    _ => self.lineHeight,
                }
            }
            "white-space" => (self.nowrap, self.pre) = (matches!(value, "nowrap" | "pre"), matches!(value, "pre" | "pre-wrap" | "pre-line" | "break-spaces")),
            "font-style" => self.italic = matches!(value, "italic" | "oblique"),
            "font-family" => self.mono = value.contains("monospace"),
            "pointer-events" => self.through = value == "none",
            "cursor" => self.hand = matches!(value, "pointer" | "context-menu" | "grab"),
            _ => {}
        }
        let _ = screen;
    }

    fn display(&mut self, value: &str) {
        (self.inline, self.inside) = match value {
            "none" => (self.inline, Inside::None),
            "inline" | "initial" => (true, Inside::Block),
            "inline-block" => (true, Inside::Block),
            "flex" | "box" | "-webkit-box" | "-webkit-flex" => (false, Inside::Flex),
            "inline-flex" => (true, Inside::Flex),
            "grid" => (false, Inside::Grid),
            "inline-grid" => (true, Inside::Grid),
            "table" => (false, Inside::Table),
            "table-row" => (false, Inside::Row),
            "table-row-group" | "table-header-group" | "table-footer-group" | "contents" => (false, Inside::Contents),
            _ => (false, Inside::Block),
        };
        self.snug = value == "inline-block";
    }

    fn turnTo(&mut self, value: &str) {
        self.direction = match value {
            "row" => FlexDirection::Row,
            "column" => FlexDirection::Column,
            "row-reverse" => FlexDirection::RowReverse,
            "column-reverse" => FlexDirection::ColumnReverse,
            _ => self.direction,
        }
    }

    fn wrapTo(&mut self, value: &str) {
        self.wrap = match value {
            "wrap" => FlexWrap::Wrap,
            "wrap-reverse" => FlexWrap::WrapReverse,
            "nowrap" => FlexWrap::NoWrap,
            _ => self.wrap,
        }
    }

    fn flex(&mut self, value: &str, units: &Units) {
        (self.grow, self.shrink, self.basis) = match value {
            "none" => (0.0, 0.0, None),
            "auto" => (1.0, 1.0, None),
            "initial" => (0.0, 1.0, None),
            _ => {
                let words = split(value, ' ');
                let numbers: Vec<f32> = words.iter().filter_map(|word| number(word)).collect();
                let basis = words.iter().filter(|word| number(word).is_none()).find_map(|word| length(word, units));
                let auto = words.contains(&"auto");
                // `flex: 1` starts from nothing, `flex: 1 1 auto` from its own size
                let start = basis.or((!auto).then_some(Length::Part(0.0)));
                (numbers.first().copied().unwrap_or(1.0), numbers.get(1).copied().unwrap_or(1.0), start)
            }
        };
    }

    fn transform(&mut self, value: &str, units: &Units) {
        (self.shift, self.turn) = ([Length::Px(0.0); 2], 0.0);
        for (name, inside) in split(value, ' ').into_iter().filter_map(function) {
            let sides: Vec<Length> = split(inside, ',').into_iter().filter_map(|side| length(side, units)).collect();
            let first = sides.first().copied().unwrap_or(Length::Px(0.0));
            match name.as_str() {
                "translate" | "translate3d" => self.shift = [first, sides.get(1).copied().unwrap_or(Length::Px(0.0))],
                "translatex" => self.shift[0] = first,
                "translatey" => self.shift[1] = first,
                "rotate" | "rotatez" => {
                    let turn = inside.strip_suffix("deg").and_then(number).or_else(|| inside.strip_suffix("turn").and_then(number).map(|turn| turn * 360.0));
                    self.turn = turn.unwrap_or(0.0);
                }
                _ => {}
            }
        }
    }
}

fn around<T: Copy>(sides: &[T], none: T) -> [T; 4] {
    return match sides {
        [all] => [*all; 4],
        [y, x] => [*y, *x, *y, *x],
        [top, x, bottom] => [*top, *x, *bottom, *x],
        [top, right, bottom, left, ..] => [*top, *right, *bottom, *left],
        [] => [none; 4],
    };
}

fn both<T: Copy>(words: &[&str], read: fn(&str) -> Option<T>) -> (Option<T>, Option<T>) {
    let first = words.first().and_then(|word| read(word));
    return (first, words.get(1).map_or(first, |word| read(word)));
}

fn spill(value: &str) -> Spill {
    return match value {
        "auto" | "scroll" | "overlay" => Spill::Scroll,
        "hidden" | "clip" => Spill::Hide,
        _ => Spill::Show,
    };
}

fn items(value: &str) -> Option<AlignItems> {
    // `safe center`, `last baseline`: the last word is what counts
    return match value.split_whitespace().last()? {
        "start" | "self-start" | "left" => Some(AlignItems::START),
        "end" | "self-end" | "right" => Some(AlignItems::END),
        "flex-start" => Some(AlignItems::FLEX_START),
        "flex-end" => Some(AlignItems::FLEX_END),
        "center" => Some(AlignItems::CENTER),
        "baseline" => Some(AlignItems::BASELINE),
        "stretch" => Some(AlignItems::STRETCH),
        _ => None,
    };
}

fn content(value: &str) -> Option<AlignContent> {
    return match value.split_whitespace().last()? {
        "start" | "left" => Some(AlignContent::START),
        "end" | "right" => Some(AlignContent::END),
        "flex-start" => Some(AlignContent::FLEX_START),
        "flex-end" => Some(AlignContent::FLEX_END),
        "center" => Some(AlignContent::CENTER),
        "stretch" => Some(AlignContent::STRETCH),
        "space-between" => Some(AlignContent::SPACE_BETWEEN),
        "space-around" => Some(AlignContent::SPACE_AROUND),
        "space-evenly" => Some(AlignContent::SPACE_EVENLY),
        _ => None,
    };
}

fn fit(value: &str, units: &Units) -> Option<Fit> {
    return match value.trim() {
        "" => None,
        "cover" => Some(Fit::Cover),
        "contain" | "scale-down" => Some(Fit::Contain),
        "fill" => Some(Fit::Fill),
        "none" => Some(Fit::None),
        "auto" => Some(Fit::None),
        other => {
            let sides: Vec<Option<Length>> = split(other, ' ').into_iter().map(|side| length(side, units)).collect();
            sides.iter().any(Option::is_some).then(|| Fit::Size([sides[0], sides.get(1).copied().flatten()]))
        }
    };
}

// `center`, `top right`, `-32px -96px`
fn place(value: &str, units: &Units) -> [Length; 2] {
    let mut place = [None, None];
    for word in split(value, ' ') {
        match word {
            "left" => place[0] = Some(Length::Part(0.0)),
            "right" => place[0] = Some(Length::Part(1.0)),
            "top" => place[1] = Some(Length::Part(0.0)),
            "bottom" => place[1] = Some(Length::Part(1.0)),
            "center" => {
                let free = if place[0].is_none() { 0 } else { 1 };
                place[free] = place[free].or(Some(Length::Part(0.5)));
            }
            _ => {
                if let Some(size) = length(word, units) {
                    let free = if place[0].is_none() { 0 } else { 1 };
                    place[free] = Some(size);
                }
            }
        }
    }
    let start = if place == [None, None] { Length::Px(0.0) } else { Length::Part(0.5) };
    return place.map(|side| side.unwrap_or(start));
}

// a grid's tracks with their lengths in pixels, which is all the layout reads
fn tracks(value: &str, units: &Units) -> String {
    if matches!(value, "none" | "initial" | "unset" | "subgrid") {
        return String::new();
    }
    let whole: Vec<String> = split(value, ' ').into_iter().filter(|word| !word.starts_with('[')).map(|word| track(word, units)).collect();
    return whole.join(" ");
}

fn track(word: &str, units: &Units) -> String {
    match function(word) {
        Some((name, inside)) if matches!(name.as_str(), "repeat" | "minmax" | "fit-content") => {
            let parts: Vec<String> = split(inside, ',').into_iter().enumerate().map(|(i, part)| {
                // the count of a repeat is no length
                if name == "repeat" && i == 0 { part.to_string() } else { tracks(part, units) }
            }).collect();
            return format!("{name}({})", parts.join(", "));
        }
        _ => {}
    }
    return match length(word, units) {
        Some(Length::Px(px)) => format!("{px}px"),
        Some(Length::Part(part)) | Some(Length::Both(part, _)) => format!("{}%", part * 100.0),
        None => word.to_string(),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNITS: Units = Units { font: 10.0, width: 1000.0, height: 500.0 };
    const SCREEN: Screen = Screen { width: 1000.0, height: 500.0, dark: true };

    fn flow(css: &[(&str, &str)]) -> Flow {
        let mut flow = Flow::default();
        for (name, value) in css {
            flow.set(name, value, &UNITS, &SCREEN);
        }
        return flow;
    }

    #[test]
    fn readsTheShorthands() {
        let one = flow(&[("flex", "1")]);
        assert_eq!((one.grow, one.shrink, one.basis), (1.0, 1.0, Some(Length::Part(0.0))));
        assert_eq!(flow(&[("flex", "0 0 40px")]).basis, Some(Length::Px(40.0)));
        assert_eq!(flow(&[("margin", "0 auto")]).autoMargin, [false, true, false, true]);
        assert_eq!(flow(&[("inset", "0")]).inset, [Some(Length::Px(0.0)); 4]);
        assert_eq!(flow(&[("overflow", "hidden auto")]).spill, [Spill::Hide, Spill::Scroll]);
        assert_eq!(flow(&[("grid-template-columns", "repeat(2, minmax(2em, 1fr)) [end] 10vw")]).columns, "repeat(2, minmax(20px, 1fr)) 100px");
        assert_eq!(flow(&[("transform", "translate(-50%, 2em) rotate(45deg)")]).shift, [Length::Part(-0.5), Length::Px(20.0)]);
    }

    #[test]
    fn readsWhereAPictureStands() {
        let sprite = flow(&[("background-image", "url(a.gif)"), ("background-position", "-32px -96px")]);
        assert_eq!((sprite.fit, sprite.place), (Fit::None, [Length::Px(-32.0), Length::Px(-96.0)]));
        let whole = flow(&[("background", "url('https://x/y.png') center / cover no-repeat")]);
        assert_eq!((whole.fit, whole.place, whole.tiles), (Fit::Cover, [Length::Part(0.5); 2], false));
        assert_eq!(flow(&[("background-size", "70px auto")]).fit, Fit::Size([Some(Length::Px(70.0)), None]));
    }

    #[test]
    fn onlyAnAnimationThatStaysCounts() {
        assert_eq!(flow(&[("animation", "fade-in .3s ease forwards")]).ends.as_deref(), Some("fade-in"));
        assert_eq!(flow(&[("animation", "spin 1s linear infinite")]).ends, None);
    }
}
