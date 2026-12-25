// where the themes given put pictures, blurs and canvases
#![allow(non_snake_case)]
use std::path::PathBuf;

use fastspicetify::style::{Image, Style};
use fastspicetify::{Engine, Player, Theme};

fn main() {
    for folder in std::env::args().skip(1) {
        let Ok(theme) = Theme::load(&PathBuf::from(&folder)) else {
            continue;
        };
        let cover = "https://i.scdn.co/image/cover";
        let player = Player { uri: "spotify:track:a".into(), albumUri: "spotify:album:a".into(), cover: cover.into(), ..Player::default() };
        let Ok(engine) = Engine::new(&theme, None, true, player) else {
            continue;
        };
        for _ in 0..40 {
            engine.tick(true);
            for request in engine.takeRequests() {
                match request {
                    fastspicetify::Request::Color { id, .. } => engine.settleColor(id, [200, 80, 20]),
                    fastspicetify::Request::Picture { id, url } => {
                        let picture = fastspicetify::Picture { width: 2, height: 2, rgba: vec![90; 16] };
                        engine.settlePicture(id, &url, Some(picture));
                    }
                    _ => {}
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let styles = engine.styles();
        let mut found = Vec::new();
        let mut note = |name: String, style: &Style| {
            if let Some(Image::Url(url)) = &style.image {
                let kind = if url.contains("scdn") { "COVER".into() } else { url.chars().take(40).collect::<String>() };
                let filter = style.filter.map(|filter| format!("blur {} bright {} sat {}", filter.blur, filter.brightness, filter.saturate)).unwrap_or_default();
                found.push(format!("{name}={kind} [{filter}] op {:?}", style.opacity));
            }
        };
        for name in styles.names() {
            let part = styles.part(name).unwrap();
            note(name.to_string(), &part.normal);
            part.before.iter().for_each(|style| note(format!("{name}::before"), style));
            part.after.iter().for_each(|style| note(format!("{name}::after"), style));
        }
        let main = styles.part("main").and_then(|part| part.normal.background);
        let warp = engine.warp().map(|warp| {
            let style = styles.part(&warp.part).map(|part| &part.normal);
            return format!("WARP moving {} opacity {:?} filter {:?}", warp.moving, style.and_then(|style| style.opacity), style.and_then(|style| style.filter));
        });
        let gradient = ["body", "root", "window", "main"].iter().filter(|name| styles.part(name).is_some_and(|part| {
            return [Some(&part.normal), part.before.as_ref(), part.after.as_ref()].into_iter().flatten().any(|style| matches!(style.image, Some(Image::Gradient { .. })));
        })).count();
        let added: Vec<&str> = styles.names().filter(|name| name.starts_with(['#', '.'])).take(9).collect();
        println!("{}: gradients {gradient} added {added:?} main {main:?} {} | {}", theme.name, warp.unwrap_or_default(), found.join("; "));
    }
}
