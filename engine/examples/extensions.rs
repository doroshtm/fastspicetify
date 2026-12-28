// tries extensions without the app: `extensions <file.js…>` runs each, opens its menus and clicks its buttons,
// and tells what it drew, asked for and could not do. the web is never reached: answers are made up here
#![allow(non_snake_case, clippy::needless_return)]
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use fastspicetify::layout::{Fonts, Paint, Text};
use fastspicetify::theme::Script;
use fastspicetify::{Engine, Extension, Library, Player, Request, Song};
use serde_json::{Value, json};

struct Plain;

impl Fonts for Plain {
    fn measure(&self, text: &Text, width: f32) -> [f32; 2] {
        let wide: f32 = text.runs.iter().map(|run| run.text.chars().count() as f32 * run.size * 0.5).sum();
        let size = text.runs.iter().map(|run| run.size).fold(0.0, f32::max);
        let lines = if text.wrap && width > 0.0 { (wide / width).ceil().max(1.0) } else { 1.0 };
        return [wide.min(width), text.rows.map_or(lines, |rows| lines.min(rows as f32)) * text.lineHeight.unwrap_or(size * 1.3)];
    }

    fn runAt(&self, _: &Text, _: f32, _: [f32; 2]) -> Option<usize> {
        return Some(0);
    }
}

fn track(i: u32) -> Value {
    return json!({
        "id": format!("trk{i}"), "uri": format!("spotify:track:trk{i}"), "name": format!("Song {i}"), "duration_ms": 200_000, "explicit": i % 3 == 0, "popularity": 50, "type": "track", "track_number": i,
        "artists": [{ "id": "art1", "uri": "spotify:artist:art1", "name": "Someone" }],
        "album": { "id": "alb1", "uri": "spotify:album:alb1", "name": "Album", "images": [{ "url": "https://i.scdn.co/image/a", "width": 640, "height": 640 }], "release_date": "2001-02-03", "artists": [] },
    });
}

fn answer(path: &str) -> Value {
    let plain = path.split('?').next().unwrap_or_default();
    let offset: u32 = path.split("offset=").nth(1).and_then(|text| text.split('&').next()?.parse().ok()).unwrap_or(0);
    let page = |items: Vec<Value>| json!({ "items": if offset == 0 { items } else { Vec::new() }, "total": 5 });
    return match plain.trim_start_matches('/').split('/').collect::<Vec<_>>()[..] {
        ["playlists", _, "items"] => page((0..5).map(|i| json!({ "track": track(i), "added_at": "2020-01-01T00:00:00Z" })).collect()),
        ["me", "tracks"] => page((0..5).map(|i| json!({ "track": track(i), "added_at": "2020-01-01T00:00:00Z" })).collect()),
        ["albums", _, "tracks"] => page((0..5).map(track).collect()),
        ["artists", _, "albums"] => page(vec![json!({ "id": "alb1", "uri": "spotify:album:alb1", "name": "Album", "album_type": "album", "total_tracks": 5, "images": [] })]),
        ["artists", _, "top-tracks"] => json!({ "tracks": (0..5).map(track).collect::<Vec<_>>() }),
        ["artists", id] => json!({ "id": id, "uri": format!("spotify:artist:{id}"), "name": "Someone", "genres": ["pop"], "images": [], "followers": { "total": 5 } }),
        ["albums", id] => json!({ "id": id, "uri": format!("spotify:album:{id}"), "name": "Album", "album_type": "album", "label": "A label", "genres": [], "release_date": "2001-02-03", "release_date_precision": "day", "images": track(1)["album"]["images"], "artists": track(1)["artists"] }),
        ["tracks", _] => track(1),
        ["playlists", id] => json!({ "uri": format!("spotify:playlist:{id}"), "name": "A playlist", "images": [], "items": { "total": 5 } }),
        ["audio-features", _] => json!({ "danceability": 0.5, "energy": 0.6, "key": 4, "loudness": -7.0, "speechiness": 0.1, "acousticness": 0.2, "instrumentalness": 0.0, "liveness": 0.1, "valence": 0.4, "tempo": 120.0 }),
        _ => json!({}),
    };
}

fn settle(engine: &Engine, name: &str) {
    let mut quiet = 0;
    while quiet < 12 {
        let requests = engine.takeRequests();
        quiet = if requests.is_empty() { quiet + 1 } else { 0 };
        for request in &requests {
            match request {
                Request::Spotify { id, path } => {
                    println!("    asks {path}");
                    engine.settle(*id, Ok(answer(path)));
                }
                Request::Saved { id, uris } => engine.settle(*id, Ok(json!(vec![false; uris.len()]))),
                Request::Web { id, url, isScript, .. } => {
                    println!("    web{} {url}", if *isScript { " code" } else { "" });
                    let beside = std::env::var("CODE").ok().filter(|_| *isScript).and_then(|file| std::fs::read_to_string(file).ok());
                    engine.settle(*id, beside.map(|body| json!({ "body": body })).ok_or("no web here".to_string()));
                }
                Request::Color { id, .. } => engine.settleColor(*id, [200, 80, 20]),
                Request::Picture { id, url } => engine.settlePicture(*id, url, Some(fastspicetify::Picture { width: 8, height: 8, rgba: vec![90; 256] })),
                other => println!("    {}", format!("{other:?}").chars().take(230).collect::<String>()),
            }
        }
        std::thread::sleep(Duration::from_millis(if requests.is_empty() { 25 } else { 1 }));
        engine.tick(true);
    }
    for line in engine.takeLog() {
        println!("    LOG {name}: {}", line.chars().take(300).collect::<String>().replace('\n', " "));
    }
}

fn draw(engine: &Engine) {
    let start = Instant::now();
    let scene = engine.scene();
    let words: Vec<String> = scene.items.iter().filter_map(|item| match &item.paint {
        Paint::Text(text) => Some(text.runs.iter().map(|run| run.text.as_str()).collect()),
        Paint::Field(field) => Some(format!("[{:?} {}]", field.kind, field.options.get(field.chosen).unwrap_or(&field.value))),
        _ => None,
    }).collect();
    let words = words.join(" | ").chars().take(420).collect::<String>();
    println!("    draws {} things, {} to click, in {:.1?}: {words}", scene.items.len(), scene.hits.len(), start.elapsed());
    if std::env::var("HITS").is_ok() {
        for hit in &scene.hits {
            println!("      {:?} within {:?} {}", hit.rect.map(f32::round), hit.clip.map(f32::round), engine.describe(hit.node));
        }
    }
    if std::env::var("BOXES").is_ok() {
        for item in &scene.items {
            println!("      {:?} {}", item.rect.map(f32::round), format!("{:?}", item.paint).chars().take(110).collect::<String>());
        }
    }
}

fn main() {
    let playlists = json!([{ "type": "playlist", "uri": "spotify:playlist:pl1", "name": "A playlist", "isOwnedBySelf": true, "canAdd": true, "images": [], "totalLength": 5 },
        { "type": "folder", "uri": "spotify:user:me:folder:f1", "name": "A folder", "items": [{ "type": "playlist", "uri": "spotify:playlist:pl2", "name": "Inside", "images": [], "totalLength": 5 }] }]);
    let library = Library { playlists, local: Vec::new(), user: json!({ "uri": "spotify:user:me", "username": "me", "displayName": "Me", "country": "BR" }), locale: "en".into() };
    let song = |i: u32| Song { uri: format!("spotify:track:trk{i}"), title: format!("Song {i}"), artist: "Someone".into(), album: "Album".into(), cover: "https://i.scdn.co/image/a".into(), duration: 200_000 };
    let playing = |i: u32| Player {
        uri: format!("spotify:track:trk{i}"), title: format!("Song {i}"), artist: "Someone".into(), album: "Album".into(), albumUri: "spotify:album:alb1".into(), cover: "https://i.scdn.co/image/a".into(), playing: true,
        progress: 50_000, duration: 200_000, volume: 0.5, explicit: i % 3 == 0, artists: vec![("Someone".into(), "spotify:artist:art1".into())], contextUri: "spotify:playlist:pl1".into(), contextName: "A playlist".into(),
        queued: vec![song(8)].into(), next: vec![song(3), song(4)].into(), ..Player::default()
    };
    for file in std::env::args().skip(1) {
        let path = PathBuf::from(&file);
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let source = std::fs::read_to_string(&path).unwrap();
        let isModule = file.ends_with(".mjs") || std::env::var("MODULE").is_ok();
        let extension = Extension { script: Script { name: name.clone(), source }, isModule, storage: BTreeMap::new() };
        println!("== {name}");
        let start = Instant::now();
        let scheme = fastspicetify::theme::parseSchemes("[a]\ntext=ffffff\nmain=121212\nmain-elevated=242424\nbutton=1db954\nshadow=000000\nselected-row=ffffff\nsubtext=b3b3b3\nbutton-disabled=535353");
        let engine = match Engine::extension(&extension, scheme[0].colors.clone(), true, playing(1), library.clone(), Rc::new(Plain)) {
            Ok(engine) => engine,
            Err(error) => {
                println!("    did not start: {}", error.chars().take(400).collect::<String>());
                continue;
            }
        };
        println!("    started in {:.1?}, {} KB", start.elapsed(), engine.memory() / 1024);
        engine.setSize(1280.0, 800.0, 1.0);
        engine.place("[data-testid=\"progress-bar\"]", [440.0, 770.0, 400.0, 16.0]);
        engine.place("[data-testid=\"control-button-skip-back\"]", [560.0, 730.0, 30.0, 30.0]);
        engine.tick(true);
        settle(&engine, &name);
        settle(&engine, &name);
        for button in engine.buttons() {
            println!("    button {} {:?} icon {}", button.place, button.label, button.icon.len());
            engine.placeButton(button.node, [900.0, 40.0, 30.0, 30.0]);
            engine.clickNode(button.node);
            settle(&engine, &name);
            draw(&engine);
        }
        for entry in engine.profileMenu() {
            println!("    profile menu {:?} checked {:?} with {}", entry.name, entry.checked, entry.children.as_ref().map_or(0, Vec::len));
            engine.clickMenu(entry.id, &[], None);
            settle(&engine, &name);
            draw(&engine);
            engine.key(true, "Escape", [false; 4], false);
        }
        for uri in ["spotify:track:trk1", "spotify:playlist:pl1", "spotify:artist:art1", "spotify:album:alb1"] {
            for entry in engine.contextMenu(&[uri.to_string()], Some("spotify:playlist:pl1")) {
                println!("    menu of {uri}: {:?} icon {}", entry.name, entry.icon.len());
                engine.clickMenu(entry.id, &[uri.to_string()], Some("spotify:playlist:pl1"));
                settle(&engine, &name);
                draw(&engine);
                engine.key(true, "Escape", [false; 4], false);
            }
        }
        engine.setPlayer(playing(3));
        settle(&engine, &name);
        let took: Vec<&str> = ["j", "m", "f", "/", "F11", "t"].into_iter().filter(|key| engine.key(true, key, [false; 4], false)).collect();
        println!("    keys taken: {took:?}, stopped: {}, {} KB", engine.isStopped(), engine.memory() / 1024);
        settle(&engine, &name);
    }
}
