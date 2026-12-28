// picks the Spicetify theme the patched spotifast draws with
#![allow(non_snake_case, clippy::needless_return)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use fastspicetify::Theme;
use fastspicetify::market::{self, Choice};

const USAGE: &str = "fastspicetify_cli use <theme folder> [scheme]   copy a theme into spotifast and choose it
fastspicetify_cli scheme <name>                 change the colour scheme
fastspicetify_cli list                          show the installed themes and their schemes
fastspicetify_cli off                           go back to spotifast's own look

SPOTIFAST_CONFIG names another spotifast config folder.
Restart spotifast to see a change.";

fn home() -> Result<PathBuf, String> {
    if let Some(folder) = std::env::var_os("SPOTIFAST_CONFIG") {
        return Ok(PathBuf::from(folder).join("spicetify"));
    }
    // beside a portable spotifast, its own data folder is the one in use. only Windows has portable ones
    let beside = std::env::current_exe().ok().and_then(|path| path.parent().map(Path::to_path_buf));
    if let Some(folder) = beside.filter(|folder| cfg!(windows) && folder.join("spotifast-portable.txt").exists()) {
        return Ok(folder.join("spotifast-data").join("config").join("spicetify"));
    }
    let config = if cfg!(windows) {
        std::env::var_os("APPDATA").map(|root| PathBuf::from(root).join("paolino/spotifast/config"))
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|root| PathBuf::from(root).join("Library/Application Support/me.paolino.spotifast"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or(std::env::var_os("HOME").map(|root| PathBuf::from(root).join(".config")))
            .map(|root| root.join("spotifast"))
    };
    return config.map(|folder| folder.join("spicetify")).ok_or("cannot find spotifast's config folder".to_string());
}

fn choose(home: &Path, theme: &Theme, scheme: Option<&str>) -> Result<(), String> {
    if let Some(name) = scheme
        && !theme.schemes.iter().any(|scheme| scheme.name.eq_ignore_ascii_case(name))
    {
        return Err(format!("{} has no scheme {name}; it has: {}", theme.name, schemes(theme)));
    }
    let faint = Choice::read(home).unwrap_or_default().faint;
    Choice { theme: Some(theme.name.clone()), scheme: scheme.map(str::to_string), faint }.write(home)?;
    println!("{} is chosen, scheme {}", theme.name, theme.scheme(scheme).name);
    return Ok(());
}

fn schemes(theme: &Theme) -> String {
    return theme.schemes.iter().map(|scheme| scheme.name.as_str()).collect::<Vec<_>>().join(", ");
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() && entry.file_name() != ".git" {
            copy(&entry.path(), &to.join(entry.file_name()))?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    return Ok(());
}

fn run(args: &[&str]) -> Result<(), String> {
    let home = home()?;
    let themes = home.join("Themes");
    match args {
        ["use", folder, rest @ ..] if rest.len() < 2 => {
            let source = std::fs::canonicalize(folder).map_err(|error| format!("{folder}: {error}"))?;
            let theme = Theme::load(&source)?;
            let target = themes.join(&theme.name);
            if !std::fs::canonicalize(&target).is_ok_and(|target| target == source) {
                copy(&source, &target).map_err(|error| format!("{}: {error}", target.display()))?;
            }
            return choose(&home, &theme, rest.first().copied());
        }
        ["scheme", name] => {
            let current = Choice::read(&home)?.theme.ok_or("no theme is chosen yet")?;
            return choose(&home, &Theme::load(&themes.join(current))?, Some(name));
        }
        ["list"] => {
            let current = Choice::read(&home)?.theme;
            for theme in market::installed(&themes) {
                let mark = if Some(&theme.name) == current.as_ref() { "*" } else { " " };
                println!("{mark} {} ({})", theme.name, theme.schemes.join(", "));
            }
            return Ok(());
        }
        ["off"] => {
            return match std::fs::remove_file(home.join("config.json")) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
                _ => {
                    println!("spotifast's own look is back; the themes stay installed");
                    Ok(())
                }
            };
        }
        _ => return Err(USAGE.to_string()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if let Err(error) = run(&args) {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    return ExitCode::SUCCESS;
}
