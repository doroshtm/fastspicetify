// finds, installs and removes themes the way Spicetify's Marketplace does
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};

use crate::theme::{Theme, parseSchemes};

const SEARCH: &str = "https://api.github.com/search/repositories?sort=stars&order=desc&per_page=100&q=topic:";
const BLACKLIST: &str = "https://raw.githubusercontent.com/spicetify/marketplace/main/resources/blacklist.json";
const PAGES: usize = 5;
const WORKERS: usize = 8;
const MAX_LIST: usize = 8 << 20;
const MAX_MANIFEST: usize = 256 << 10;
pub(crate) const MAX_FILE: usize = 8 << 20;
// a background picture, and how many one theme may bring
const MAX_PICTURE: usize = 16 << 20;
const MAX_PICTURES: usize = 12;
const MAX_FONTS: usize = 6;

// reads an address, refusing more than so many bytes
pub type Fetch<'a> = &'a (dyn Fn(&str, usize) -> Result<Vec<u8>, String> + Sync);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    pub name: String,
    pub description: String,
    pub author: String,
    // owner/name on GitHub
    pub repository: String,
    pub stars: u64,
    pub preview: Option<String>,
    pub css: String,
    pub schemes: Option<String>,
    pub scripts: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    // the folder's name, which the choice is saved under
    pub name: String,
    pub schemes: Vec<String>,
    pub repository: Option<String>,
    pub preview: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub theme: Option<String>,
    pub scheme: Option<String>,
    // a cover behind the page as faint as the theme draws it, instead of strong enough to see
    pub faint: bool,
}

#[derive(Debug)]
pub(crate) struct Repository {
    pub name: String,
    pub branch: String,
    pub stars: u64,
}

pub fn catalogue(fetch: Fetch) -> Result<Vec<Listing>, String> {
    let mut found = collect("spicetify-themes", fetch, &listings)?;
    found.sort_by(|a, b| b.stars.cmp(&a.stars).then_with(|| a.name.cmp(&b.name)));
    return Ok(found);
}

// reads the manifest of every repository with a topic, the way the Marketplace lists them
pub(crate) fn collect<T: Send>(topic: &str, fetch: Fetch, read: &(dyn Fn(&Repository, &Value) -> Vec<T> + Sync)) -> Result<Vec<T>, String> {
    // repositories Spicetify keeps out of its own Marketplace stay out of this one
    let blocked = parse(&fetch(BLACKLIST, MAX_LIST)?)?;
    let blocked: Vec<String> = strings(&blocked["repos"]).collect();
    let mut repositories = Vec::new();
    for page in 1..=PAGES {
        let found = parse(&fetch(&format!("{SEARCH}{topic}&page={page}"), MAX_LIST)?)?;
        let items = found["items"].as_array().ok_or("GitHub sent no list")?;
        repositories.extend(items.iter().filter_map(|item| repository(item, &blocked)));
        if items.is_empty() || (page * 100) as u64 >= found["total_count"].as_u64().unwrap_or(0) {
            break;
        }
    }

    // most of the time goes into waiting, so several manifests are read at once
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                while let Some(repository) = repositories.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let address = raw(&repository.name, &repository.branch, "manifest.json");
                    // many repositories carry the topic without being a theme
                    if let Ok(manifest) = fetch(&address, MAX_MANIFEST).and_then(|bytes| parse(&bytes)) {
                        found.lock().unwrap().extend(read(repository, &manifest));
                    }
                }
            });
        }
    });
    return Ok(found.into_inner().unwrap());
}

pub(crate) fn parse(bytes: &[u8]) -> Result<Value, String> {
    return serde_json::from_slice(bytes).map_err(|error| error.to_string());
}

pub(crate) fn strings(value: &Value) -> impl Iterator<Item = String> + '_ {
    return value.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string);
}

fn repository(item: &Value, blocked: &[String]) -> Option<Repository> {
    let name = item["full_name"].as_str()?;
    if item["archived"].as_bool() == Some(true) || isBlocked(name, blocked) {
        return None;
    }
    return Some(Repository {
        name: name.to_string(),
        branch: item["default_branch"].as_str()?.to_string(),
        stars: item["stargazers_count"].as_u64().unwrap_or(0),
    });
}

// `https://github.com/owner/name`, where either part may be `*`
fn isBlocked(name: &str, blocked: &[String]) -> bool {
    let Some((owner, repository)) = name.split_once('/') else {
        return true;
    };
    let same = |pattern: &str, text: &str| pattern == "*" || pattern.eq_ignore_ascii_case(text);
    return blocked.iter().filter_map(|line| line.strip_prefix("https://github.com/")?.split_once('/')).any(
        |(blockedOwner, blockedName)| same(blockedOwner, owner) && same(blockedName.trim_end_matches('/'), repository),
    );
}

pub(crate) fn raw(repository: &str, branch: &str, path: &str) -> String {
    let path = path.trim_start_matches("./").trim_start_matches('/').replace(' ', "%20");
    return format!("https://raw.githubusercontent.com/{repository}/{branch}/{path}");
}

fn listings(repository: &Repository, manifest: &Value) -> Vec<Listing> {
    let entries = manifest.as_array().map(Vec::as_slice).unwrap_or(std::slice::from_ref(manifest));
    return entries.iter().filter_map(|entry| listing(repository, entry)).collect();
}

fn listing(repository: &Repository, entry: &Value) -> Option<Listing> {
    let text = |key: &str| entry[key].as_str().map(str::trim).filter(|text| !text.is_empty());
    let branch = text("branch").unwrap_or(&repository.branch);
    let address = |path: &str| {
        if path.starts_with("https://") {
            return Some(path.to_string());
        }
        // plain http could be changed on the way here
        return (!path.contains("://")).then(|| raw(&repository.name, branch, path));
    };
    let authors: Vec<&str> = entry["authors"].as_array().into_iter().flatten().filter_map(|author| author["name"].as_str()).collect();
    return Some(Listing {
        name: text("name")?.to_string(),
        css: address(text("usercss")?)?,
        description: text("description").unwrap_or_default().to_string(),
        author: if authors.is_empty() { repository.name.split('/').next()?.to_string() } else { authors.join(", ") },
        repository: repository.name.clone(),
        stars: repository.stars,
        preview: text("preview").and_then(address),
        schemes: text("schemes").and_then(address),
        scripts: strings(&entry["include"]).filter_map(|path| address(&path)).collect(),
    });
}

// a manifest names its theme freely, a folder cannot: no separators, no reserved names
pub(crate) fn folderName(name: &str) -> String {
    let kept: String = name.chars().filter(|c| c.is_alphanumeric() || " -_()&+.".contains(*c)).take(60).collect();
    let kept = kept.trim_matches(|c: char| c == '.' || c.is_whitespace()).to_string();
    let base = kept.split('.').next().unwrap_or_default().trim().to_ascii_uppercase();
    let numbered = base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) && base.ends_with(|c: char| c.is_ascii_digit());
    if kept.is_empty() || numbered || ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str()) {
        return format!("theme {kept}").trim().to_string();
    }
    return kept;
}

// each theme's kept values, beside the themes so an update does not lose them
fn storageFile(home: &Path, theme: &str) -> std::path::PathBuf {
    return home.join("storage").join(format!("{theme}.json"));
}

pub fn readStorage(home: &Path, theme: &str) -> std::collections::BTreeMap<String, String> {
    let bytes = std::fs::read(storageFile(home, theme)).unwrap_or_default();
    return serde_json::from_slice(&bytes).unwrap_or_default();
}

pub fn writeStorage(home: &Path, theme: &str, storage: &std::collections::BTreeMap<String, String>) -> Result<(), String> {
    if !isPlainName(theme) {
        return Err(format!("{theme} is not an installed theme"));
    }
    let failed = |error: std::io::Error| error.to_string();
    let file = storageFile(home, theme);
    std::fs::create_dir_all(home.join("storage")).map_err(failed)?;
    let temp = file.with_extension("new");
    std::fs::write(&temp, json!(storage).to_string()).map_err(failed)?;
    return std::fs::rename(&temp, &file).map_err(failed);
}

pub fn isPlainName(name: &str) -> bool {
    return !name.is_empty() && !name.contains(['/', '\\', ':']) && !name.starts_with('.');
}

// answers the installed theme's folder name
pub fn install(listing: &Listing, themes: &Path, fetch: Fetch) -> Result<String, String> {
    let mut name = folderName(&listing.name);
    let isOther = |name: &str| themes.join(name).exists() && origin(&themes.join(name)).0.as_deref() != Some(&listing.repository);
    if isOther(&name) {
        name = folderName(&format!("{name} by {}", listing.repository.split('/').next().unwrap_or_default()));
        if isOther(&name) {
            return Err(format!("another theme named {name} is already installed"));
        }
    }

    // everything is read before anything is replaced, so a failed download leaves the old theme working
    // a manifest often names a file its author has since removed: the theme goes without it
    let read = |address: &str| match fetch(address, MAX_FILE) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.contains("404") => Ok(None),
        Err(error) => Err(error),
    };
    let mut files = Vec::new();
    if let Some(bytes) = read(&listing.css)? {
        let css = withImports(&String::from_utf8_lossy(&bytes), &listing.css, fetch, 0);
        let css = withPictures(&css, &listing.css, fetch);
        files.push(("user.css".to_string(), css.into_bytes()));
    }
    if let Some(bytes) = listing.schemes.as_ref().map(|schemes| read(schemes)).transpose()?.flatten() {
        files.push(("color.ini".to_string(), bytes));
    }
    if files.is_empty() {
        return Err(format!("{} has no files to download any more", listing.name));
    }
    for (i, bytes) in fonts(&files, fetch).into_iter().enumerate() {
        files.push((format!("font{}.ttf", i + 1), bytes));
    }
    let mut include = Vec::new();
    for (i, address) in listing.scripts.iter().enumerate() {
        let file = format!("script{}.js", i + 1);
        if let Some(bytes) = read(address)? {
            files.push((file.clone(), bytes));
            include.push(file);
        }
    }
    let manifest = json!({
        "name": listing.name, "repository": listing.repository, "preview": listing.preview, "include": include,
    });
    files.push(("manifest.json".to_string(), manifest.to_string().into_bytes()));

    let failed = |error: std::io::Error| error.to_string();
    let (new, old, target) = (themes.join(".installing"), themes.join(".replaced"), themes.join(&name));
    for leftover in [&new, &old] {
        if leftover.exists() {
            std::fs::remove_dir_all(leftover).map_err(failed)?;
        }
    }
    std::fs::create_dir_all(&new).map_err(failed)?;
    for (file, contents) in files {
        std::fs::write(new.join(file), contents).map_err(failed)?;
    }
    Theme::load(&new)?;
    if target.exists() {
        std::fs::rename(&target, &old).map_err(failed)?;
    }
    std::fs::rename(&new, &target).map_err(failed)?;
    if old.exists() {
        std::fs::remove_dir_all(&old).map_err(failed)?;
    }
    return Ok(name);
}

// some themes are one line that loads the real sheet: it is put in its place, so nothing is loaded later
fn withImports(css: &str, address: &str, fetch: Fetch, depth: u32) -> String {
    let mut whole = String::new();
    for line in css.split_inclusive('\n') {
        let target = line.trim().strip_prefix("@import").filter(|_| depth < 3).and_then(|rest| {
            let quoted = rest.trim().trim_start_matches("url(").trim_start_matches(['"', '\'', ' ']);
            let target = quoted.split(['"', '\'', ')', ';', ' ']).next().filter(|target| !target.is_empty())?;
            if target.contains("fonts.") {
                return None;
            }
            return if target.contains("://") {
                target.starts_with("https://").then(|| target.to_string())
            } else {
                Some(format!("{}/{}", address.rsplit_once('/')?.0, target.trim_start_matches("./")))
            };
        });
        match target.and_then(|target| Some((fetch(&target, MAX_FILE).ok()?, target))) {
            Some((bytes, target)) => {
                let imported = withImports(&String::from_utf8_lossy(&bytes), &target, fetch, depth + 1);
                whole.push_str(&withFullAddresses(&imported, &target));
            }
            None => whole.push_str(line),
        }
    }
    return whole;
}

// the pictures a theme brings beside its sheet, by their full address. Spicetify's Marketplace looks for them
// in an assets folder there, while a theme made for a folder of its own names them from where the sheet is
fn withPictures(css: &str, address: &str, fetch: Fetch) -> String {
    let folder = address.rsplit_once('/').map(|(folder, _)| folder).unwrap_or(address);
    let mut whole = css.to_string();
    let mut seen: Vec<String> = Vec::new();
    for part in css.split("url(").skip(1) {
        let name = part.trim_start_matches(['"', '\'']).split([')', '"', '\'']).next().unwrap_or_default();
        let picture = [".jpg", ".jpeg", ".png", ".webp", ".gif", ".svg"].iter().any(|end| name.to_ascii_lowercase().ends_with(end));
        if !picture || name.contains(':') || name.starts_with('/') || seen.len() >= MAX_PICTURES || seen.iter().any(|old| old == name) {
            continue;
        }
        seen.push(name.to_string());
        let plain = name.trim_start_matches("./");
        let places = [format!("{folder}/assets/{plain}"), format!("{folder}/{plain}")];
        if let Some(found) = places.into_iter().find(|place| fetch(place, MAX_PICTURE).is_ok()) {
            for quote in ["", "\"", "'"] {
                whole = whole.replace(&format!("url({quote}{name}"), &format!("url({quote}{found}"));
            }
        }
    }
    return whole;
}

// a sheet's own pictures are named from where it was, which is lost once it is put in another
fn withFullAddresses(css: &str, address: &str) -> String {
    let folder = address.rsplit_once('/').map(|(folder, _)| folder).unwrap_or(address);
    let mut parts = css.split("url(");
    let mut whole = parts.next().unwrap_or_default().to_string();
    for part in parts {
        whole.push_str("url(");
        let quote = part.chars().next().filter(|c| matches!(c, '"' | '\'')).map(String::from).unwrap_or_default();
        let target = &part[quote.len()..];
        let near = target.starts_with("./") || target.starts_with("../") || target.starts_with(|c: char| c.is_ascii_alphanumeric());
        let name = target.split([')', '"', '\'']).next().unwrap_or_default();
        if !near || name.contains(':') {
            whole.push_str(part);
            continue;
        }
        let (mut folder, mut target) = (folder, target);
        while let Some(rest) = target.strip_prefix("./").or_else(|| target.strip_prefix("../")) {
            if target.starts_with("..") {
                folder = folder.rsplit_once('/').map(|(above, _)| above).filter(|above| above.len() > 8).unwrap_or(folder);
            }
            target = rest;
        }
        whole.push_str(&format!("{quote}{folder}/{target}"));
    }
    return whole;
}

// the regular and bold faces a theme loads from the web, kept with it
fn fonts(files: &[(String, Vec<u8>)], fetch: Fetch) -> Vec<Vec<u8>> {
    let Some((_, css)) = files.iter().find(|(name, _)| name == "user.css") else {
        return Vec::new();
    };
    let mut sheets = vec![String::from_utf8_lossy(css).to_string()];
    let imported: Vec<String> = sheets[0].split("https://fonts.googleapis.com/").skip(1).take(3).map(|rest| {
        let path = rest.split(['"', '\'', ')']).next().unwrap_or_default();
        return format!("https://fonts.googleapis.com/{path}");
    }).collect();
    sheets.extend(imported.iter().filter_map(|address| Some(String::from_utf8_lossy(&fetch(address, MAX_MANIFEST).ok()?).to_string())));
    let mut found = Vec::new();
    for face in sheets.iter().flat_map(|sheet| sheet.split("@font-face").skip(1)) {
        let face = face.split('}').next().unwrap_or_default();
        let value = |name: &str| face.split(name).nth(1).and_then(|rest| rest.split(';').next()).map(|value| value.trim_matches([':', ' ']).to_string()).unwrap_or_default();
        let weight = value("font-weight");
        let plain = !value("font-style").contains("italic") && (weight.is_empty() || weight.contains(' ') || ["400", "700", "normal", "bold"].contains(&weight.as_str()));
        let address = face.split("url(").skip(1).filter_map(|rest| rest.split(')').next()).map(|url| url.trim_matches(['"', '\'', ' '])).find(|url| {
            url.starts_with("https://") && (url.ends_with(".ttf") || url.ends_with(".otf"))
        });
        if let Some(bytes) = address.filter(|_| plain && found.len() < MAX_FONTS).and_then(|address| fetch(address, MAX_FILE).ok()) {
            found.push(bytes);
        }
    }
    return found;
}

pub fn remove(name: &str, themes: &Path) -> Result<(), String> {
    if !isPlainName(name) {
        return Err(format!("{name} is not an installed theme"));
    }
    return std::fs::remove_dir_all(themes.join(name)).map_err(|error| error.to_string());
}

fn origin(folder: &Path) -> (Option<String>, Option<String>) {
    let manifest = std::fs::read(folder.join("manifest.json")).ok().and_then(|bytes| parse(&bytes).ok()).unwrap_or_default();
    let text = |key: &str| manifest[key].as_str().map(str::to_string);
    return (text("repository"), text("preview").filter(|preview| preview.starts_with("https://")));
}

pub fn installed(themes: &Path) -> Vec<Installed> {
    let mut found: Vec<Installed> = std::fs::read_dir(themes).into_iter().flatten().flatten().filter_map(|entry| {
        let name = entry.file_name().into_string().ok().filter(|name| isPlainName(name))?;
        let folder = entry.path();
        let colors = std::fs::read_to_string(folder.join("color.ini"));
        if colors.is_err() && !folder.join("user.css").exists() {
            return None;
        }
        let (repository, preview) = origin(&folder);
        let schemes = parseSchemes(&colors.unwrap_or_default()).into_iter().map(|scheme| scheme.name).collect();
        return Some(Installed { name, schemes, repository, preview });
    }).collect();
    found.sort_by_key(|theme| theme.name.to_lowercase());
    return found;
}

impl Choice {
    pub fn read(home: &Path) -> Result<Self, String> {
        let bytes = match std::fs::read(home.join("config.json")) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(format!("config.json: {error}")),
        };
        let config = parse(&bytes).map_err(|error| format!("config.json: {error}"))?;
        let text = |key: &str| config[key].as_str().map(str::trim).filter(|text| !text.is_empty()).map(str::to_string);
        let choice = Self { theme: text("theme"), scheme: text("scheme"), faint: config["faint"].as_bool().unwrap_or(false) };
        if let Some(name) = choice.theme.as_ref().filter(|name| !isPlainName(name)) {
            return Err(format!("{name} is not the name of a theme folder"));
        }
        return Ok(choice);
    }

    pub fn write(&self, home: &Path) -> Result<(), String> {
        let failed = |error: std::io::Error| error.to_string();
        std::fs::create_dir_all(home).map_err(failed)?;
        let config = json!({ "theme": self.theme, "scheme": self.scheme, "faint": self.faint });
        // written beside and moved over, so a crash never leaves half a file
        let temp = home.join("config.json.new");
        std::fs::write(&temp, config.to_string()).map_err(failed)?;
        return std::fs::rename(&temp, home.join("config.json")).map_err(failed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("fastspicetify-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        return folder;
    }

    fn github(url: &str, _: usize) -> Result<Vec<u8>, String> {
        let reply = match url {
            BLACKLIST => json!({ "repos": ["// note", "https://github.com/bad/*", "https://github.com/*/stolen"] }),
            _ if url.starts_with(SEARCH) => json!({ "total_count": 5, "items": [
                { "full_name": "ana/themes", "default_branch": "main", "stargazers_count": 5 },
                { "full_name": "bad/one", "default_branch": "main", "stargazers_count": 900 },
                { "full_name": "x/Stolen", "default_branch": "main", "stargazers_count": 900 },
                { "full_name": "old/theme", "default_branch": "main", "stargazers_count": 900, "archived": true },
                { "full_name": "bob/tool", "default_branch": "main", "stargazers_count": 90 },
            ] }),
            "https://raw.githubusercontent.com/ana/themes/main/manifest.json" => json!([
                { "name": "One", "description": "d", "usercss": "one/user.css", "schemes": "./one/color.ini",
                  "preview": "one/a b.png", "include": ["https://x.dev/a.js?v=2", "http://x.dev/b.js"], "authors": [{ "name": "Ana" }] },
                { "name": "Two", "usercss": "two.css", "branch": "dev" },
                { "name": "no css" },
            ]),
            _ => return Err("404".into()),
        };
        return Ok(reply.to_string().into_bytes());
    }

    #[test]
    fn listsOnlyRealAllowedThemes() {
        let found = catalogue(&github).unwrap();
        assert_eq!(found.iter().map(|theme| theme.name.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
        assert_eq!(found[0].author, "Ana");
        assert_eq!(found[0].schemes.as_deref(), Some("https://raw.githubusercontent.com/ana/themes/main/one/color.ini"));
        assert_eq!(found[0].preview.as_deref(), Some("https://raw.githubusercontent.com/ana/themes/main/one/a%20b.png"));
        assert_eq!(found[0].scripts, ["https://x.dev/a.js?v=2"], "plain http is left out");
        assert_eq!(found[1].css, "https://raw.githubusercontent.com/ana/themes/dev/two.css");
        assert_eq!(found[1].author, "ana");
    }

    #[test]
    fn installsReplacesAndRemoves() {
        let themes = folder("install");
        let listing = Listing {
            name: "../Nice: Theme".into(), repository: "ana/themes".into(), css: "css".into(),
            schemes: Some("ini".into()), scripts: vec!["one".into(), "two".into()], ..Listing::default()
        };
        let files = |url: &str, _: usize| Ok(match url {
            "ini" => "[Dark]\nmain=101010\n[Light]\nmain=ffffff",
            other => other,
        }.as_bytes().to_vec());
        let name = install(&listing, &themes, &files).unwrap();
        assert_eq!(name, "Nice Theme");
        assert_eq!(installed(&themes)[0].schemes, ["Dark", "Light"]);
        let scripts: Vec<_> = Theme::load(&themes.join(&name)).unwrap().scripts.into_iter().map(|script| script.source).collect();
        assert_eq!(scripts, ["one", "two"]);

        // a failed update keeps what was there, a good one replaces it
        assert!(install(&listing, &themes, &|_, _| Err("offline".into())).is_err());
        assert_eq!(installed(&themes).len(), 1);
        install(&listing, &themes, &files).unwrap();
        assert_eq!(std::fs::read_dir(&themes).unwrap().count(), 1);

        // files that are gone are left out, as long as something is left
        let part = |url: &str, most: usize| if url == "css" || url == "two" { Err("the server answered 404".into()) } else { files(url, most) };
        install(&listing, &themes, &part).unwrap();
        assert_eq!(Theme::load(&themes.join(&name)).unwrap().scripts.len(), 1);
        assert!(install(&listing, &themes, &|_, _| Err("404".into())).is_err());
        install(&listing, &themes, &files).unwrap();

        // the same name from someone else does not overwrite it
        let other = Listing { repository: "bob/x".into(), ..listing };
        assert_eq!(install(&other, &themes, &files).unwrap(), "Nice Theme by bob");

        for outside in ["..", "../x", "", "a/b", "C:x"] {
            assert!(remove(outside, &themes).is_err(), "{outside}");
        }
        remove("Nice Theme", &themes).unwrap();
        assert_eq!(installed(&themes).len(), 1);
        std::fs::remove_dir_all(themes).unwrap();
    }

    #[test]
    fn importedSheetsAreKeptInTheTheme() {
        let files = |url: &str, _: usize| match url {
            "https://x.dev/a/real.css" => Ok(b".real{}\n@import \"./more.css\";\n".to_vec()),
            "https://x.dev/a/more.css" => Ok(b".more{}".to_vec()),
            _ => Err("404".to_string()),
        };
        let css = "@import url(https://fonts.googleapis.com/x);\n@import url('https://x.dev/a/real.css');\n@import url(http://x.dev/b.css);\n.own{}";
        let whole = withImports(css, "https://y.dev/user.css", &files, 0);
        assert!(whole.contains(".real{}\n.more{}") && whole.contains("fonts.googleapis") && whole.contains("http://x.dev") && whole.ends_with(".own{}"));
    }

    #[test]
    fn picturesBesideTheSheetAreFound() {
        let files = |url: &str, _: usize| match url {
            "https://x.dev/t/assets/a.jpg" | "https://x.dev/t/b.png" => Ok(Vec::new()),
            _ => Err("404".to_string()),
        };
        let css = "a{b:url(./a.jpg)} c{d:url('b.png')} e{f:url(\"./a.jpg\")} g{h:url(gone.png)} i{j:url(data:image/png;base64,x)}";
        let whole = withPictures(css, "https://x.dev/t/user.css", &files);
        assert_eq!(whole, "a{b:url(https://x.dev/t/assets/a.jpg)} c{d:url('https://x.dev/t/b.png')} e{f:url(\"https://x.dev/t/assets/a.jpg\")} g{h:url(gone.png)} i{j:url(data:image/png;base64,x)}");
    }

    #[test]
    fn picturesOfImportedSheetsKeepTheirAddress() {
        let css = "a{mask:url(./i/a.svg)} b{mask:url(\"../b.svg\")} c{d:url('c.png')} e{f:url(data:x,y)} g{h:url(https://z/w)} i{j:url(#k)}";
        let whole = withFullAddresses(css, "https://x.dev/t/s/u.css");
        assert_eq!(whole, "a{mask:url(https://x.dev/t/s/i/a.svg)} b{mask:url(\"https://x.dev/t/b.svg\")} c{d:url('https://x.dev/t/s/c.png')} e{f:url(data:x,y)} g{h:url(https://z/w)} i{j:url(#k)}");
    }

    #[test]
    fn keepsTheFontsAThemeLoads() {
        let files = |url: &str, _: usize| match url {
            "https://fonts.googleapis.com/css2?family=A" => Ok("@font-face{font-family:'A';font-style:normal;font-weight:400;src:url(https://f/a.ttf) format('truetype');}
                @font-face{font-style:italic;font-weight:400;src:url(https://f/i.ttf);} @font-face{font-weight:300;src:url(https://f/l.ttf);}".into()),
            _ => Ok(url.as_bytes().to_vec()),
        };
        let css = "@import url('https://fonts.googleapis.com/css2?family=A'); @font-face { font-weight: 700; src: url(\"https://f/b.woff2\"), url(\"https://f/b.ttf\") }";
        let found = fonts(&[("user.css".into(), css.into())], &files);
        assert_eq!(found, [b"https://f/b.ttf".to_vec(), b"https://f/a.ttf".to_vec()]);
    }

    #[test]
    fn folderNamesAreSafeOnWindows() {
        for (name, expected) in [("a/b\\c", "abc"), ("..", "theme"), ("NUL", "theme NUL"), ("com1.x", "theme com1.x"), ("Café ☕", "Café")] {
            assert_eq!(folderName(name), expected);
        }
    }

    #[test]
    fn theChoiceSurvivesAndRefusesPaths() {
        let home = folder("choice");
        assert_eq!(Choice::read(&home).unwrap(), Choice::default());
        let choice = Choice { theme: Some("A".into()), scheme: None, faint: true };
        choice.write(&home).unwrap();
        assert_eq!(Choice::read(&home).unwrap(), choice);
        let kept = std::collections::BTreeMap::from([("a".to_string(), "é\"".to_string())]);
        writeStorage(&home, "A.b", &kept).unwrap();
        assert_eq!(readStorage(&home, "A.b"), kept);
        assert!(readStorage(&home, "none").is_empty() && writeStorage(&home, "../x", &kept).is_err());
        std::fs::write(home.join("config.json"), r#"{"theme":"../x"}"#).unwrap();
        assert!(Choice::read(&home).is_err());
        std::fs::remove_dir_all(home).unwrap();
    }
}
