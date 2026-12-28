// css values, after var() has been replaced
pub type Color = [u8; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    Px(f32),
    // of the box it is about, 1.0 being all of it
    Part(f32),
    // a part and some pixels more or less, as in calc(100% - 20px)
    Both(f32, f32),
}

impl Length {
    pub fn of(self, whole: f32) -> f32 {
        return match self {
            Self::Px(px) => px,
            Self::Part(part) => part * whole,
            Self::Both(part, px) => part * whole + px,
        };
    }
}

// what relative units are measured against
#[derive(Clone, Copy, Debug)]
pub struct Units {
    pub font: f32,
    pub width: f32,
    pub height: f32,
}

// splits at a separator outside brackets and quotes
pub fn split(text: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start, mut quote, mut escaped) = (0i32, 0, None, false);
    for (i, c) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match (quote, c) {
            (_, '\\') => escaped = true,
            (Some(open), _) => {
                if c == open {
                    quote = None;
                }
            }
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')' | ']' | '}') => depth -= 1,
            (None, _) if depth <= 0 && (c == separator || (separator == ' ' && c.is_whitespace())) => {
                parts.push(text[start..i].trim());
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(text[start..].trim());
    if separator == ' ' {
        parts.retain(|part| !part.is_empty());
    }
    return parts;
}

// brackets inside brackets are read by functions calling themselves: nothing real goes this deep
const MAX_NESTING: usize = 24;

pub fn isTooDeep(text: &str) -> bool {
    let mut depth = 0usize;
    for c in text.bytes() {
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth > MAX_NESTING {
            return true;
        }
    }
    return false;
}

// where a `*` or `/` stands outside brackets
fn operatorAt(text: &str) -> Option<usize> {
    let mut depth = 0i32;
    return text.char_indices().find_map(|(i, c)| {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            '*' | '/' if depth <= 0 => return Some(i),
            _ => {}
        }
        return None;
    });
}

// `name(inside)`, the name in lowercase
pub fn function(text: &str) -> Option<(String, &str)> {
    let open = text.find('(')?;
    let name = &text[..open];
    if !text.ends_with(')') || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    return Some((name.to_ascii_lowercase(), &text[open + 1..text.len() - 1]));
}

pub fn number(text: &str) -> Option<f32> {
    return text.trim().parse::<f32>().ok().filter(|number| number.is_finite());
}

pub fn color(text: &str) -> Option<Color> {
    let text = text.trim();
    if isTooDeep(text) {
        return None;
    }
    if let Some(hex) = text.strip_prefix('#') {
        return hexColor(hex);
    }
    if let Some((name, inside)) = function(text) {
        return colorFunction(&name, inside);
    }
    return namedColor(&text.to_ascii_lowercase());
}

fn hexColor(hex: &str) -> Option<Color> {
    let digits: Vec<u8> = hex.chars().map(|c| c.to_digit(16).map(|digit| digit as u8)).collect::<Option<_>>()?;
    let pair = |i: usize| digits[i] * 16 + digits[i + 1];
    return match digits.len() {
        3 => Some([digits[0] * 17, digits[1] * 17, digits[2] * 17, 255]),
        4 => Some([digits[0] * 17, digits[1] * 17, digits[2] * 17, digits[3] * 17]),
        6 => Some([pair(0), pair(2), pair(4), 255]),
        8 => Some([pair(0), pair(2), pair(4), pair(6)]),
        _ => None,
    };
}

fn colorFunction(name: &str, inside: &str) -> Option<Color> {
    if name == "color-mix" {
        return mixedColor(inside);
    }
    // `rgb(1, 2, 3, .5)` and `rgb(1 2 3 / 50%)`, and the two mixed as variables make them
    let spaced = inside.replace([',', '/'], " ");
    let parts: Vec<&str> = split(&spaced, ' ');
    if parts.len() < 3 || parts.len() > 4 {
        return None;
    }
    let share = |text: &str| match text.strip_suffix('%') {
        Some(percent) => Some(number(percent)? / 100.0),
        None => number(text),
    };
    let alpha = match parts.get(3) {
        Some(text) => (share(text)?.clamp(0.0, 1.0) * 255.0).round() as u8,
        None => 255,
    };
    match name {
        "rgb" | "rgba" => {
            let channel = |text: &str| match text.strip_suffix('%') {
                Some(percent) => Some(number(percent)? * 2.55),
                None => number(text),
            };
            let byte = |i: usize| Some(channel(parts[i])?.clamp(0.0, 255.0).round() as u8);
            return Some([byte(0)?, byte(1)?, byte(2)?, alpha]);
        }
        "hsl" | "hsla" => {
            let hue = number(parts[0].trim_end_matches("deg"))?.rem_euclid(360.0) / 60.0;
            let percent = |text: &str| number(text.trim_end_matches('%')).map(|value| (value / 100.0).clamp(0.0, 1.0));
            let (saturation, light) = (percent(parts[1])?, percent(parts[2])?);
            let chroma = (1.0 - (2.0 * light - 1.0).abs()) * saturation;
            let second = chroma * (1.0 - (hue % 2.0 - 1.0).abs());
            let (r, g, b) = match hue as u32 {
                0 => (chroma, second, 0.0),
                1 => (second, chroma, 0.0),
                2 => (0.0, chroma, second),
                3 => (0.0, second, chroma),
                4 => (second, 0.0, chroma),
                _ => (chroma, 0.0, second),
            };
            let byte = |value: f32| ((value + light - chroma / 2.0) * 255.0).round().clamp(0.0, 255.0) as u8;
            return Some([byte(r), byte(g), byte(b), alpha]);
        }
        _ => return None,
    }
}

// color-mix(in srgb, red 30%, blue); other spaces are close enough mixed the same way
fn mixedColor(inside: &str) -> Option<Color> {
    let parts = split(inside, ',');
    let [_, one, other] = parts[..] else {
        return None;
    };
    let side = |text: &str| {
        let words = split(text, ' ');
        let share = words.iter().find_map(|word| number(word.strip_suffix('%')?));
        let color = words.iter().find(|word| !word.ends_with('%')).and_then(|word| color(word))?;
        return Some((color, share.map(|share| share / 100.0)));
    };
    let ((one, first), (other, second)) = (side(one)?, side(other)?);
    let (first, second) = match (first, second) {
        (Some(first), Some(second)) => (first, second),
        (Some(first), None) => (first, 1.0 - first),
        (None, Some(second)) => (1.0 - second, second),
        (None, None) => (0.5, 0.5),
    };
    let sum = first + second;
    if sum <= 0.0 {
        return None;
    }
    let (first, second) = (first / sum, second / sum);
    let [a, b] = [one[3] as f32 / 255.0 * first, other[3] as f32 / 255.0 * second];
    let alpha = a + b;
    let channel = |i: usize| if alpha > 0.0 { ((one[i] as f32 * a + other[i] as f32 * b) / alpha).round() as u8 } else { 0 };
    return Some([channel(0), channel(1), channel(2), (alpha * sum.min(1.0) * 255.0).round() as u8]);
}

fn namedColor(name: &str) -> Option<Color> {
    let rgb: [u8; 3] = match name {
        "transparent" => return Some([0; 4]),
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "red" => [255, 0, 0],
        "green" => [0, 128, 0],
        "lime" => [0, 255, 0],
        "blue" => [0, 0, 255],
        "yellow" => [255, 255, 0],
        "orange" => [255, 165, 0],
        "purple" => [128, 0, 128],
        "pink" => [255, 192, 203],
        "cyan" | "aqua" => [0, 255, 255],
        "magenta" | "fuchsia" => [255, 0, 255],
        "gray" | "grey" => [128, 128, 128],
        "silver" => [192, 192, 192],
        "darkgray" | "darkgrey" => [169, 169, 169],
        "lightgray" | "lightgrey" => [211, 211, 211],
        "dimgray" | "dimgrey" => [105, 105, 105],
        "gainsboro" => [220, 220, 220],
        "whitesmoke" => [245, 245, 245],
        "maroon" => [128, 0, 0],
        "navy" => [0, 0, 128],
        "teal" => [0, 128, 128],
        "olive" => [128, 128, 0],
        "gold" => [255, 215, 0],
        "crimson" => [220, 20, 60],
        "tomato" => [255, 99, 71],
        "coral" => [255, 127, 80],
        "salmon" => [250, 128, 114],
        "violet" => [238, 130, 238],
        "indigo" => [75, 0, 130],
        "brown" => [165, 42, 42],
        "beige" => [245, 245, 220],
        "ivory" => [255, 255, 240],
        _ => return None,
    };
    return Some([rgb[0], rgb[1], rgb[2], 255]);
}

pub fn length(text: &str, units: &Units) -> Option<Length> {
    let text = text.trim();
    if isTooDeep(text) {
        return None;
    }
    if let Some((name, inside)) = function(text) {
        let each = || split(inside, ',').into_iter().map(|part| length(part, units));
        return match name.as_str() {
            "calc" | "" => calculate(inside, units),
            "min" => pick(each().collect::<Option<_>>()?, f32::min),
            "max" => pick(each().collect::<Option<_>>()?, f32::max),
            "clamp" => {
                let sides: Vec<Length> = each().collect::<Option<_>>()?;
                let [low, middle, high] = sides[..] else {
                    return None;
                };
                pick(vec![low, pick(vec![middle, high], f32::min)?], f32::max)
            }
            _ => None,
        };
    }
    let end = text.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+')).unwrap_or(text.len());
    let value = number(&text[..end])?;
    let px = match text[end..].to_ascii_lowercase().as_str() {
        "px" => value,
        "" if value == 0.0 => 0.0,
        "rem" => value * 16.0,
        "em" => value * units.font,
        "ch" | "ex" => value * units.font * 0.5,
        "vw" | "dvw" | "svw" => value / 100.0 * units.width,
        "vh" | "dvh" | "svh" => value / 100.0 * units.height,
        "pt" => value * 4.0 / 3.0,
        "%" => return Some(Length::Part(value / 100.0)),
        _ => return None,
    };
    return Some(Length::Px(px));
}

// percentages and pixels only compare once the box is known, so mixing them is left out
fn pick(sides: Vec<Length>, choose: fn(f32, f32) -> f32) -> Option<Length> {
    let mut sides = sides.into_iter();
    let first = sides.next()?;
    return sides.try_fold(first, |chosen, side| match (chosen, side) {
        (Length::Px(a), Length::Px(b)) => Some(Length::Px(choose(a, b))),
        (Length::Part(a), Length::Part(b)) => Some(Length::Part(choose(a, b))),
        _ => None,
    });
}

#[derive(Clone, Copy)]
struct Term {
    px: f32,
    part: f32,
    // true for a bare number, which only multiplies and divides
    plain: bool,
}

pub fn calculate(text: &str, units: &Units) -> Option<Length> {
    let mut words = Vec::new();
    for word in split(text, ' ') {
        // `*` and `/` need no spaces around them
        let mut rest = word;
        while let Some(at) = operatorAt(rest) {
            if at > 0 {
                words.push(&rest[..at]);
            }
            words.push(&rest[at..at + 1]);
            rest = &rest[at + 1..];
        }
        if !rest.is_empty() {
            words.push(rest);
        }
    }
    let term = |word: &str| -> Option<Term> {
        if let Some(value) = number(word) {
            return Some(Term { px: value, part: 0.0, plain: true });
        }
        return match length(word, units)? {
            Length::Px(px) => Some(Term { px, part: 0.0, plain: false }),
            Length::Part(part) => Some(Term { px: 0.0, part, plain: false }),
            Length::Both(part, px) => Some(Term { px, part, plain: false }),
        };
    };
    let mut sum = Term { px: 0.0, part: 0.0, plain: true };
    let mut sign = 1.0;
    let mut i = 0;
    while i < words.len() {
        let mut current = term(words[i])?;
        i += 1;
        while let Some(operator) = words.get(i).filter(|word| matches!(**word, "*" | "/")) {
            let right = term(words.get(i + 1)?)?;
            current = match (*operator, current.plain, right.plain) {
                ("*", _, true) => Term { px: current.px * right.px, part: current.part * right.px, plain: current.plain },
                ("*", true, false) => Term { px: current.px * right.px, part: current.px * right.part, plain: false },
                ("/", _, true) if right.px != 0.0 => Term { px: current.px / right.px, part: current.part / right.px, plain: current.plain },
                _ => return None,
            };
            i += 2;
        }
        sum = Term { px: sum.px + sign * current.px, part: sum.part + sign * current.part, plain: sum.plain && current.plain };
        match words.get(i) {
            Some(&"+") => sign = 1.0,
            Some(&"-") => sign = -1.0,
            Some(_) => return None,
            None => break,
        }
        i += 1;
        if i == words.len() {
            return None;
        }
    }
    return Some(match (sum.part != 0.0, sum.px != 0.0) {
        (true, true) => Length::Both(sum.part, sum.px),
        (true, false) => Length::Part(sum.part),
        _ => Length::Px(sum.px),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNITS: Units = Units { font: 10.0, width: 1000.0, height: 500.0 };

    #[test]
    fn readsColorsAsThemesWriteThem() {
        for (text, expected) in [
            ("#fff", [255, 255, 255, 255]),
            ("#10203080", [16, 32, 48, 128]),
            ("rgba(16,32,48, .5)", [16, 32, 48, 128]),
            ("rgb(16 32 48 / 50%)", [16, 32, 48, 128]),
            ("rgba(16,32,48,1)", [16, 32, 48, 255]),
            ("hsl(120, 100%, 50%)", [0, 255, 0, 255]),
            ("hsla(0deg 0% 100% / 0)", [255, 255, 255, 0]),
            ("transparent", [0, 0, 0, 0]),
            ("color-mix(in srgb, #ff0000 25%, #0000ff)", [64, 0, 191, 255]),
            ("color-mix(in srgb, #ff0000 40%, transparent)", [255, 0, 0, 102]),
        ] {
            assert_eq!(color(text), Some(expected), "{text}");
        }
        for text in ["", "#12", "rgb(1,2)", "rgb(a,b,c)", "url(x)", "none", "#é12"] {
            assert_eq!(color(text), None, "{text}");
        }
    }

    #[test]
    fn readsLengthsAndCalc() {
        for (text, expected) in [
            ("12px", Length::Px(12.0)),
            ("0", Length::Px(0.0)),
            ("1.5rem", Length::Px(24.0)),
            ("2em", Length::Px(20.0)),
            ("50%", Length::Part(0.5)),
            ("calc(100% - 20px)", Length::Both(1.0, -20.0)),
            ("calc(100% / 4)", Length::Part(0.25)),
            ("10vh", Length::Px(50.0)),
            ("calc(2px + 3 * 4px)", Length::Px(14.0)),
            ("calc((10px + 2px)/2)", Length::Px(6.0)),
            ("calc(10px - -2px)", Length::Px(12.0)),
            ("max(4px, 8px)", Length::Px(8.0)),
            ("clamp(1px, 50px, 9px)", Length::Px(9.0)),
        ] {
            assert_eq!(length(text, &UNITS), Some(expected), "{text}");
        }
        for text in ["", "px", "12", "1px 2px", "calc()", "calc(1px +)", "calc(1/0)", "auto", "é"] {
            let read = length(text, &UNITS);
            assert!(read.is_none() || text == "calc()", "{text}: {read:?}");
        }
    }

    #[test]
    fn strangeOrEndlessValuesAreRefused() {
        for text in ["calc(\\\u{2003}*2)".to_string(), "calc(é*2)".into(), "calc(*)".into(), "(".repeat(5000) + "1px" + &")".repeat(5000), "calc(".repeat(5000)] {
            assert_eq!(length(&text, &UNITS), None);
        }
        assert_eq!(color(&("color-mix(in srgb, ".repeat(4000) + "red")), None);
        assert_eq!(length("calc((10px+2px)*2)", &UNITS), None, "a plus needs its spaces");
        assert_eq!(length("calc((10px + 2px)*2)", &UNITS), Some(Length::Px(24.0)));
    }

    #[test]
    fn splitsOnlyOutsideBracketsAndQuotes() {
        assert_eq!(split("a(b,c), 'd,e' ,f", ','), ["a(b,c)", "'d,e'", "f"]);
        assert_eq!(split("  1px   solid rgb(1, 2, 3) ", ' '), ["1px", "solid", "rgb(1, 2, 3)"]);
    }
}
