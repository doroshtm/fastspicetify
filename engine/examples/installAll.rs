// installs every theme of the live catalogue into a folder, to try the engine on all of them
#![allow(non_snake_case)]
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use fastspicetify::market;

fn main() {
    let target = PathBuf::from(std::env::args().nth(1).expect("a folder to install into"));
    let fetch = |url: &str, most: usize| {
        let output = Command::new("curl").args(["-sfL", "-m", "15", url]).output().map_err(|error| error.to_string())?;
        if !output.status.success() || output.stdout.len() > most {
            return Err(format!("{url}: {}", output.status));
        }
        Ok(output.stdout)
    };
    let found = market::catalogue(&fetch).unwrap();
    let next = AtomicUsize::new(0);
    // each worker has a folder of its own, since an install uses fixed names while it works
    std::thread::scope(|scope| {
        for worker in 0..12 {
            let (found, next, target, fetch) = (&found, &next, &target, &fetch);
            scope.spawn(move || {
                let folder = target.join(format!("w{worker}"));
                std::fs::create_dir_all(&folder).unwrap();
                while let Some(listing) = found.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(error) = market::install(listing, &folder, fetch) {
                        println!("{} ({}): {error}", listing.name, listing.repository);
                    }
                }
            });
        }
    });
    println!("{} themes", found.len());
}
