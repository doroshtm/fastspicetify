use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub type Rgb = [u8; 3];

// Spicetify's own defaults, for colours a scheme leaves out
const BASE_COLORS: [(&str, Rgb); 18] = [
    ("text", [0xff, 0xff, 0xff]),
    ("subtext", [0xb3, 0xb3, 0xb3]),
    ("main", [0x12, 0x12, 0x12]),
    ("main-elevated", [0x24, 0x24, 0x24]),
    ("highlight", [0x1a, 0x1a, 0x1a]),
    ("highlight-elevated", [0x2a, 0x2a, 0x2a]),
    ("sidebar", [0x00, 0x00, 0x00]),
    ("player", [0x18, 0x18, 0x18]),
    ("card", [0x28, 0x28, 0x28]),
    ("shadow", [0x00, 0x00, 0x00]),
    ("selected-row", [0xff, 0xff, 0xff]),
    ("button", [0x1d, 0xb9, 0x54]),
    ("button-active", [0x1e, 0xd7, 0x60]),
    ("button-disabled", [0x53, 0x53, 0x53]),
    ("tab-active", [0x33, 0x33, 0x33]),
    ("notification", [0x46, 0x87, 0xd6]),
    ("notification-error", [0xe2, 0x21, 0x34]),
    ("misc", [0x7f, 0x7f, 0x7f]),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scheme {
    pub name: String,
    pub colors: BTreeMap<String, Rgb>,
    // the colours that are Spicetify's defaults, not the scheme's own
    pub missing: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Script {
    pub name: String,
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub name: String,
    pub folder: PathBuf,
    pub schemes: Vec<Scheme>,
    pub scripts: Vec<Script>,
    // the contents of user.css
    pub css: String,
    // what its script kept from the last run
    pub storage: BTreeMap<String, String>,
}

impl Theme {
    pub fn load(folder: &Path) -> Result<Self, String> {
        let name = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let colors = folder.join("color.ini");
        let schemes = match std::fs::read_to_string(&colors) {
            Ok(text) => parseSchemes(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(format!("{}: {error}", colors.display())),
        };
        let scripts = scriptFiles(folder)?;
        let css = match std::fs::read(folder.join("user.css")) {
            // one odd byte in a comment is no reason to refuse the whole theme
            Ok(bytes) => String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(format!("user.css: {error}")),
        };
        if schemes.is_empty() && scripts.is_empty() && !folder.join("user.css").exists() {
            return Err(format!("{} has no color.ini, user.css or theme script", folder.display()));
        }
        return Ok(Self { name, folder: folder.to_path_buf(), schemes, scripts, css, storage: BTreeMap::new() });
    }

    // the named scheme, else the first one, with every base colour filled in
    pub fn scheme(&self, name: Option<&str>) -> Scheme {
        let chosen = name
            .and_then(|name| self.schemes.iter().find(|scheme| scheme.name.eq_ignore_ascii_case(name)))
            .or(self.schemes.first());
        let mut colors: BTreeMap<String, Rgb> =
            BASE_COLORS.iter().map(|(name, rgb)| (name.to_string(), *rgb)).collect();
        let own = |name: &str| chosen.is_some_and(|scheme| scheme.colors.contains_key(name));
        let missing = colors.keys().filter(|name| !own(name)).cloned().collect();
        if let Some(chosen) = chosen {
            colors.extend(chosen.colors.clone());
        }
        return Scheme { name: chosen.map(|scheme| scheme.name.clone()).unwrap_or_default(), colors, missing };
    }
}

pub fn parseSchemes(text: &str) -> Vec<Scheme> {
    let mut schemes: Vec<Scheme> = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|rest| rest.split(']').next()) {
            schemes.push(Scheme { name: name.trim().to_string(), ..Scheme::default() });
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if schemes.is_empty() {
            schemes.push(Scheme::default());
        }
        if let (Some(rgb), Some(scheme)) = (parseColor(value), schemes.last_mut()) {
            scheme.colors.insert(key.trim().to_string(), rgb);
        }
    }
    return schemes;
}

// `1db954`, `#1db954`, `#fff`, `29,185,84` or `rgb(29, 185, 84)`; what follows `;` is a comment
pub fn parseColor(value: &str) -> Option<Rgb> {
    let value = value.split(';').next()?.trim();
    if value.contains(',') {
        let inner = value.trim_start_matches("rgba").trim_start_matches("rgb");
        let mut parts = inner.trim_matches(|c| c == '(' || c == ')').split(',').map(|part| part.trim().parse::<f32>());
        let mut next = || parts.next()?.ok().map(|channel| channel.clamp(0.0, 255.0).round() as u8);
        return Some([next()?, next()?, next()?]);
    }
    let hex = value.trim_start_matches('#').split_whitespace().next()?;
    if !hex.is_ascii() || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let digit = |i: usize| u8::from_str_radix(&hex[i..i + 1], 16).ok().map(|value| value * 17);
    let pair = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    return match hex.len() {
        3 => Some([digit(0)?, digit(1)?, digit(2)?]),
        6 | 8 => Some([pair(0)?, pair(2)?, pair(4)?]),
        _ => None,
    };
}

// the files a Marketplace manifest includes, in its order, then `theme.js`
fn scriptFiles(folder: &Path) -> Result<Vec<Script>, String> {
    let mut names: Vec<String> = Vec::new();
    if let Ok(text) = std::fs::read_to_string(folder.join("manifest.json")) {
        let manifest: serde_json::Value =
            serde_json::from_str(&text).map_err(|error| format!("manifest.json: {error}"))?;
        // a repository with several themes lists them in an array: its own folder settles which
        let entry = manifest.as_array().and_then(|themes| themes.first()).unwrap_or(&manifest);
        for include in entry["include"].as_array().into_iter().flatten().filter_map(|url| url.as_str()) {
            let path = include.split(['?', '#']).next().unwrap_or_default();
            if let Some(name) = path.rsplit('/').next() {
                names.push(name.to_string());
            }
        }
    }
    // a manifest that already lists it must not run it twice
    if !names.iter().any(|name| name == "theme.js") {
        names.push("theme.js".to_string());
    }

    let mut scripts = Vec::new();
    for name in names {
        // the name comes from the theme: it must stay a file of its own folder
        if name.contains(['\\', ':']) || name.starts_with('.') {
            continue;
        }
        let path = folder.join(&name);
        if path.is_file() {
            let source = std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
            scripts.push(Script { name, source });
        }
    }
    return Ok(scripts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readsEveryColorNotation() {
        for value in ["1db954", " #1DB954 ", "29,185,84", "rgb(29, 185, 84)", "1db954 ; green"] {
            assert_eq!(parseColor(value), Some([29, 185, 84]), "{value}");
        }
        assert_eq!(parseColor("#fff"), Some([255; 3]));
        assert_eq!(parseColor("${xrdb:color1}"), None);
        assert_eq!(parseColor("ééé"), None);
    }

    #[test]
    fn fillsMissingColorsWithSpicetifysDefaults() {
        let theme = Theme {
            name: "t".into(),
            folder: PathBuf::new(),
            schemes: parseSchemes("; comment\n[Dark]\ntext = ff0000\n[Light]\nmain=ffffff"),
            scripts: Vec::new(),
            css: String::new(),
            storage: BTreeMap::new(),
        };
        assert_eq!(theme.scheme(None).name, "Dark");
        let light = theme.scheme(Some("light"));
        assert_eq!(light.colors["main"], [255; 3]);
        assert_eq!(light.colors["button"], [0x1d, 0xb9, 0x54]);
    }
}
