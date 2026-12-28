// downloads every extension of the live catalogue into a folder, as the app installs them
#![allow(non_snake_case, clippy::needless_return)]
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use fastspicetify::addons;

fn main() {
    let home = PathBuf::from(std::env::args().nth(1).expect("a folder to put them in"));
    let folder = home.join("Extensions");
    std::fs::create_dir_all(&folder).unwrap();
    let fetch = |url: &str, most: usize| {
        let output = Command::new("curl").args(["-sfL", "-m", "20", "-A", "catalogue-check", url]).output().map_err(|error| error.to_string())?;
        if !output.status.success() || output.stdout.len() > most {
            return Err(format!("{url}: {}", output.status));
        }
        return Ok(output.stdout);
    };
    let all = addons::catalogue(&fetch).expect("the catalogue");
    println!("{} extensions", all.len());
    for addon in all.iter().take(20) {
        println!("{:6} {} ({}) {}", addon.stars, addon.name, addon.repository, addons::unfit(&addon.repository, &addon.name).map(|why| format!("{why:?}")).unwrap_or_default());
    }
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                while let Some(addon) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(error) = addons::install(addon, &folder, &fetch) {
                        println!("{}: {}", addon.name, error.chars().take(120).collect::<String>());
                    }
                }
            });
        }
    });
    println!("{} installed", addons::installed(&home).len());
}
