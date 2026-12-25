#![allow(non_snake_case, clippy::needless_return)]
// run with THEMES=<folder of theme clones> cargo test -- --include-ignored

use std::path::PathBuf;
use std::time::{Duration, Instant};

use fastspicetify::{Engine, Player, Request, Rgb, Theme};

const BLUE: Rgb = [0x20, 0x60, 0xd0];
const ORANGE: Rgb = [0xe0, 0x80, 0x20];

fn song(name: &str) -> Player {
    return Player {
        uri: format!("spotify:track:{name}"),
        title: name.into(),
        album: format!("{name} album"),
        albumUri: format!("spotify:album:{name}"),
        cover: format!("https://i.scdn.co/image/{name}"),
        released: "1994-05-10".into(),
        playing: true,
        duration: 200_000,
        ..Player::default()
    };
}

fn load(folder: &str, scheme: Option<&str>) -> Engine {
    let root = PathBuf::from(std::env::var_os("THEMES").expect("THEMES names the folder of theme clones"));
    let theme = Theme::load(&root.join(folder)).unwrap();
    assert!(theme.scripts.iter().any(|script| script.name.contains("dynamic")), "{:?}", theme.schemes);
    return Engine::new(&theme, scheme, true, song("blue")).unwrap();
}

// answers the script until it has nothing left to do, as the app would
fn settle(engine: &Engine, longest: Duration) -> u32 {
    let start = Instant::now();
    let mut wakes = 0;
    while start.elapsed() < longest {
        for request in engine.takeRequests() {
            if let Request::Color { id, uri } = request {
                engine.settleColor(id, if uri.ends_with("blue") { BLUE } else { ORANGE });
            }
        }
        let Some(wait) = engine.tick(true) else {
            break;
        };
        wakes += 1;
        std::thread::sleep(wait.min(Duration::from_millis(16)));
    }
    return wakes;
}

fn recolors(folder: &str) {
    let engine = load(folder, None);
    settle(&engine, Duration::from_millis(400));
    let first = engine.colors();
    assert!(first["text"][2] > first["text"][0], "a blue cover gives a blue theme: {:?}", first["text"]);
    assert_eq!(first["main"], [0x0a; 3]);

    let before = Instant::now();
    engine.setPlayer(song("orange"));
    for request in engine.takeRequests() {
        if let Request::Color { id, .. } = request {
            engine.settleColor(id, ORANGE);
        }
    }
    engine.tick(true);
    let spent = before.elapsed();
    let second = engine.colors();
    assert!(second["text"][0] > second["text"][2], "an orange cover gives an orange theme: {:?}", second["text"]);
    assert!(engine.rootStyle("--image_url").unwrap().contains("orange"));

    assert!(engine.click("#main-topBar-moon-button"));
    settle(&engine, Duration::from_millis(100));
    assert!(engine.colors()["main"].iter().all(|channel| *channel > 240), "the button switches to light");
    println!("{folder}: song change {spent:?}, script memory {} KB, log {:?}", engine.memory() / 1024, engine.takeLog());
}

#[test]
#[ignore = "needs THEMES"]
fn defaultDynamicFollowsTheSong() {
    recolors("JulienMaille_spicetify-dynamic-theme");
}

#[test]
#[ignore = "needs THEMES"]
fn dribbblishDynamicFollowsTheSong() {
    recolors("JulienMaille_dribbblish-dynamic-theme");
}

#[test]
#[ignore = "needs THEMES"]
fn defaultDynamicSleepsBetweenSongs() {
    let engine = load("JulienMaille_spicetify-dynamic-theme", Some("Dark-NoAnimation"));
    settle(&engine, Duration::from_secs(2));
    let revision = engine.revision();
    assert_eq!(engine.tick(true), None);
    assert_eq!(engine.revision(), revision);
    let lines = engine.extras("player-info");
    assert_eq!(lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), ["blue album • 1994"]);
    let buttons = engine.extras("top-buttons");
    assert_eq!((buttons.len(), buttons[0].name.as_str()), (1, "Light/Dark"));
    assert!(buttons[0].icon.as_ref().unwrap().starts_with("<svg"));
    engine.clickNode(buttons[0].id);
    settle(&engine, Duration::from_millis(100));
    assert!(engine.colors()["main"].iter().all(|channel| *channel > 240));
}
