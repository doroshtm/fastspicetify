// what each theme given hides, resizes and draws anew
#![allow(non_snake_case)]
use std::collections::BTreeMap;
use std::path::PathBuf;

use fastspicetify::{Engine, Player, Theme};

fn main() {
    let mut gone: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut icons: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut sizes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut slowest = (std::time::Duration::ZERO, String::new());
    for folder in std::env::args().skip(1) {
        let Ok(theme) = Theme::load(&PathBuf::from(&folder)) else {
            continue;
        };
        let player = Player { uri: "spotify:track:a".into(), playing: true, ..Player::default() };
        let Ok(engine) = Engine::new(&theme, None, true, player) else {
            continue;
        };
        engine.tick(true);
        let start = std::time::Instant::now();
        let styles = engine.styles();
        if start.elapsed() > slowest.0 {
            slowest = (start.elapsed(), theme.name.clone());
        }
        for name in styles.names() {
            let part = styles.part(name).unwrap();
            if part.gone {
                gone.entry(name.into()).or_default().push(theme.name.clone());
            }
            if let Some(icon) = &part.icon {
                let kind = format!("{:?}", icon.glyph).chars().take(28).collect::<String>();
                icons.entry(name.into()).or_default().push(format!("{} {kind}", theme.name));
            }
            let style = &part.normal;
            if style.width.is_some() || style.height.is_some() || style.minHeight.is_some() {
                sizes.entry(name.into()).or_default().push(format!("{} {:?}x{:?} min {:?}", theme.name, style.width, style.height, style.minHeight));
            }
        }
    }
    for (title, found) in [("GONE", gone), ("ICON", icons), ("SIZE", sizes)] {
        println!("== {title}");
        for (name, themes) in found {
            println!("{name} ({}): {}", themes.len(), themes.join(" | ").replace("Some(", "").replace("Px(", "").replace(')', "").chars().take(if title == "SIZE" { 520 } else { 330 }).collect::<String>());
        }
    }
    println!("slowest first styling: {slowest:?}");
}
