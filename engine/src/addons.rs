// finds, installs and removes extensions the way Spicetify's Marketplace does
use std::path::Path;

use serde_json::{Value, json};

use crate::market::{self, Fetch, MAX_FILE, Repository, collect, folderName, isPlainName, parse, raw};
use crate::script::Extension;
use crate::theme::Script;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Addon {
    pub name: String,
    pub description: String,
    pub author: String,
    // owner/name on GitHub
    pub repository: String,
    pub stars: u64,
    pub preview: Option<String>,
    pub script: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    // the folder's name, which the choice is saved under
    pub name: String,
    pub description: String,
    pub repository: Option<String>,
    pub on: bool,
}

// why one that is in the catalogue is of no use here
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unfit {
    // its author's server is gone, for Spotify's own app too
    Gone,
    // its author only allows it in Spotify's own app
    NotAllowed,
    // it is built on parts of Spotify's app that are not here
    NoPlace,
}

pub fn unfit(repository: &str, name: &str) -> Option<Unfit> {
    let known = [
        ("sobrycen/beautiful-lyrics", "", Unfit::Gone),
        ("Spikerko/spicy-lyrics", "", Unfit::NotAllowed),
        ("rxri/spicetify-extensions", "adblock", Unfit::NoPlace),
        ("NMWplays/Liquid-Lyrics", "", Unfit::NoPlace),
        ("BlafKing/spicetify-cat-jam-synced", "", Unfit::NoPlace),
        ("FoxRefire/SpiceDL", "", Unfit::NoPlace),
        ("jeroentvb/spicetify-power-bar", "", Unfit::NoPlace),
        ("L3-N0X/spicetify-dj-info", "", Unfit::NoPlace),
    ];
    let plain = name.to_lowercase();
    return known.iter().find(|(own, part, _)| own.eq_ignore_ascii_case(repository) && plain.contains(part)).map(|(_, _, why)| *why);
}

// the most starred first, and Spicetify's own before all
pub fn catalogue(fetch: Fetch) -> Result<Vec<Addon>, String> {
    let mut found = collect("spicetify-extensions", fetch, &addons)?;
    found.sort_by(|a, b| b.stars.cmp(&a.stars).then_with(|| a.name.cmp(&b.name)));
    // some list the same code twice, for older versions of Spotify
    let mut seen = std::collections::HashSet::new();
    found.retain(|addon| seen.insert(addon.script.clone()));
    return Ok(found);
}

fn addons(repository: &Repository, manifest: &Value) -> Vec<Addon> {
    let entries = manifest.as_array().map(Vec::as_slice).unwrap_or(std::slice::from_ref(manifest));
    return entries.iter().filter_map(|entry| addon(repository, entry)).collect();
}

fn addon(repository: &Repository, entry: &Value) -> Option<Addon> {
    let text = |key: &str| entry[key].as_str().map(str::trim).filter(|text| !text.is_empty());
    let branch = text("branch").unwrap_or(&repository.branch);
    let address = |path: &str| {
        if path.starts_with("https://") {
            return Some(path.to_string());
        }
        return (!path.contains("://")).then(|| raw(&repository.name, branch, path));
    };
    let authors: Vec<&str> = entry["authors"].as_array().into_iter().flatten().filter_map(|author| author["name"].as_str()).collect();
    return Some(Addon {
        name: text("name")?.to_string(),
        // a theme's manifest names its script otherwise
        script: address(text("main")?)?,
        description: text("description").unwrap_or_default().to_string(),
        author: if authors.is_empty() { repository.name.split('/').next()?.to_string() } else { authors.join(", ") },
        repository: repository.name.clone(),
        stars: repository.stars,
        preview: text("preview").and_then(address),
    });
}

// answers the installed extension's folder name
pub fn install(addon: &Addon, folder: &Path, fetch: Fetch) -> Result<String, String> {
    let mut name = folderName(&addon.name);
    let isOther = |name: &str| folder.join(name).exists() && manifest(&folder.join(name))["repository"].as_str() != Some(&addon.repository);
    if isOther(&name) {
        name = folderName(&format!("{name} by {}", addon.repository.split('/').next().unwrap_or_default()));
        if isOther(&name) {
            return Err(format!("another extension named {name} is already installed"));
        }
    }
    // read before anything is replaced, so a failed download leaves the old one working
    let source = fetch(&addon.script, MAX_FILE)?;
    if std::str::from_utf8(&source).is_err() {
        return Err(format!("{} is not a script", addon.name));
    }
    let path = addon.script.split(['?', '#']).next().unwrap_or_default();
    let kept = json!({
        "name": addon.name, "description": addon.description, "repository": addon.repository, "preview": addon.preview, "address": addon.script, "module": path.ends_with(".mjs"),
    });
    let failed = |error: std::io::Error| error.to_string();
    let target = folder.join(&name);
    std::fs::create_dir_all(&target).map_err(failed)?;
    for (file, bytes) in [("extension.js", source.as_slice()), ("manifest.json", kept.to_string().as_bytes())] {
        let temp = target.join(format!("{file}.new"));
        std::fs::write(&temp, bytes).map_err(failed)?;
        std::fs::rename(&temp, target.join(file)).map_err(failed)?;
    }
    return Ok(name);
}

fn manifest(folder: &Path) -> Value {
    return std::fs::read(folder.join("manifest.json")).ok().and_then(|bytes| parse(&bytes).ok()).unwrap_or_default();
}

pub fn installed(home: &Path) -> Vec<Installed> {
    let on = chosen(home);
    let mut found: Vec<Installed> = std::fs::read_dir(home.join("Extensions")).into_iter().flatten().flatten().filter_map(|entry| {
        let name = entry.file_name().into_string().ok().filter(|name| isPlainName(name))?;
        // a script put in the folder by hand counts as one too
        scriptOf(home, &name)?;
        let manifest = manifest(&entry.path());
        let text = |key: &str| manifest[key].as_str().map(str::to_string);
        return Some(Installed { on: on.contains(&name), description: text("description").unwrap_or_default(), repository: text("repository"), name });
    }).collect();
    found.sort_by_key(|extension| extension.name.to_lowercase());
    return found;
}

fn scriptOf(home: &Path, name: &str) -> Option<std::path::PathBuf> {
    let place = home.join("Extensions").join(name);
    let inside = place.join("extension.js");
    let loose = place.extension().is_some_and(|kind| kind == "js" || kind == "mjs");
    return if inside.is_file() { Some(inside) } else { Some(place).filter(|place| loose && place.is_file()) };
}

// the ones that are switched on
pub fn chosen(home: &Path) -> Vec<String> {
    let kept = std::fs::read(home.join("extensions.json")).ok().and_then(|bytes| parse(&bytes).ok()).unwrap_or_default();
    return market::strings(&kept["on"]).filter(|name| isPlainName(name)).collect();
}

pub fn choose(home: &Path, name: &str, on: bool) -> Result<(), String> {
    let mut names = chosen(home);
    names.retain(|known| known != name);
    if on {
        names.push(name.to_string());
    }
    let failed = |error: std::io::Error| error.to_string();
    std::fs::create_dir_all(home).map_err(failed)?;
    let temp = home.join("extensions.json.new");
    std::fs::write(&temp, json!({ "on": names }).to_string()).map_err(failed)?;
    return std::fs::rename(&temp, home.join("extensions.json")).map_err(failed);
}

// what an extension keeps is a file of its own beside the themes'
pub fn storageName(name: &str) -> String {
    return format!("extension {name}");
}

pub fn load(home: &Path, name: &str) -> Result<Extension, String> {
    let file = scriptOf(home, name).filter(|_| isPlainName(name)).ok_or(format!("{name} is not an installed extension"))?;
    let bytes = std::fs::read(&file).map_err(|error| format!("{name}: {error}"))?;
    let isModule = manifest(&home.join("Extensions").join(name))["module"].as_bool().unwrap_or(name.ends_with(".mjs"));
    let source = String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string();
    return Ok(Extension { script: Script { name: name.to_string(), source }, isModule, storage: market::readStorage(home, &storageName(name)) });
}

pub fn remove(home: &Path, name: &str) -> Result<(), String> {
    if !isPlainName(name) {
        return Err(format!("{name} is not an installed extension"));
    }
    choose(home, name, false)?;
    let place = home.join("Extensions").join(name);
    let gone = if place.is_dir() { std::fs::remove_dir_all(place) } else { std::fs::remove_file(place) };
    return gone.map_err(|error| error.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readsManifestsAndLeavesThemesOut() {
        let repository = Repository { name: "a/b".into(), branch: "main".into(), stars: 3 };
        let manifest = json!([
            { "name": "One", "main": "dist/one.js", "branch": "dev", "authors": [{ "name": "Ann" }] },
            { "name": "A theme", "usercss": "user.css" },
            { "name": "Unsafe", "main": "http://x/y.js" },
        ]);
        let found = addons(&repository, &manifest);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].script.as_str(), found[0].author.as_str()), ("https://raw.githubusercontent.com/a/b/dev/dist/one.js", "Ann"));
        assert_eq!(unfit("Sobrycen/Beautiful-Lyrics", "Beautiful Lyrics"), Some(Unfit::Gone));
        assert_eq!((unfit("rxri/spicetify-extensions", "adblockify"), unfit("rxri/spicetify-extensions", "Song Stats")), (Some(Unfit::NoPlace), None));
    }

    #[test]
    fn installsSwitchesAndRemoves() {
        let home = std::env::temp_dir().join(format!("fastspicetify-addons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let folder = home.join("Extensions");
        let files = |url: &str, _: usize| if url == "https://x/one.mjs" { Ok(b"let a = 1;".to_vec()) } else { Err("404".to_string()) };
        let addon = Addon { name: "One/..".into(), repository: "a/b".into(), script: "https://x/one.mjs".into(), description: "does".into(), ..Addon::default() };
        let name = install(&addon, &folder, &files).unwrap();
        assert_eq!(name, "One");
        assert_eq!(install(&Addon { repository: "c/d".into(), ..addon.clone() }, &folder, &files).unwrap(), "One by c");
        assert!(install(&Addon { script: "https://x/gone.js".into(), ..addon.clone() }, &folder, &files).is_err());
        choose(&home, "One", true).unwrap();
        choose(&home, "One", true).unwrap();
        assert_eq!(chosen(&home), ["One"]);
        let all = installed(&home);
        assert_eq!((all.len(), all[0].on, all[1].on, all[0].description.as_str()), (2, true, false, "does"));
        let loaded = load(&home, "One").unwrap();
        assert!(loaded.isModule && loaded.script.source == "let a = 1;");
        for outside in ["..", "../x", "", "a/b"] {
            assert!(remove(&home, outside).is_err() && load(&home, outside).is_err(), "{outside}");
        }
        remove(&home, "One").unwrap();
        assert_eq!((chosen(&home).len(), installed(&home).len()), (0, 1));
        std::fs::remove_dir_all(home).unwrap();
    }
}
