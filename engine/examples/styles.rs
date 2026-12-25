// what each theme folder given comes to: how long it takes, and what it sets
#![allow(non_snake_case)]
use std::path::PathBuf;
use std::time::Instant;

use fastspicetify::{Engine, Player, Theme};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (show, folders): (Vec<_>, Vec<_>) = args.iter().partition(|arg| arg.starts_with("--"));
    for folder in folders {
        let theme = match Theme::load(&PathBuf::from(folder)) {
            Ok(theme) => theme,
            Err(error) => {
                println!("{folder}: {error}");
                continue;
            }
        };
        let player = |name: &str| Player { uri: format!("spotify:track:{name}"), cover: "https://x/y".into(), ..Player::default() };
        let start = Instant::now();
        let engine = match Engine::new(&theme, None, true, player("a")) {
            Ok(engine) => engine,
            Err(error) => {
                println!("{folder}: {error}");
                continue;
            }
        };
        let script = start.elapsed();
        engine.tick(true);
        let start = Instant::now();
        let styles = engine.styles();
        let first = start.elapsed();
        engine.setPlayer(player("b"));
        for request in engine.takeRequests() {
            if let fastspicetify::Request::Color { id, .. } = request {
                engine.settleColor(id, [200, 80, 20]);
            }
        }
        engine.tick(true);
        engine.eval("document.documentElement.style.setProperty('--spice-text', '#123456')");
        let start = Instant::now();
        engine.styles();
        let again = start.elapsed();
        let set = styles.names().filter(|name| styles.part(name).is_some_and(|part| {
            let style = &part.normal;
            style.background.is_some() || style.image.is_some() || style.radius.is_some() || style.hidden || style.color.is_some()
        })).count();
        let log = engine.takeLog();
        println!("{:28} css {:4} KB, start {script:9.1?}, first {first:9.1?}, recolour {again:9.1?}, {set} parts, {} KB, log {}", theme.name, theme.css.len() / 1024, engine.memory() / 1024, log.len());
        if show.iter().any(|name| *name == "--log") {
            for line in log {
                println!("  LOG {}", line.chars().take(220).collect::<String>().replace('\n', " "));
            }
            continue;
        }
        for name in &show {
            println!("  {name}: {:?}", styles.part(name.trim_start_matches("--")));
        }
    }
}
