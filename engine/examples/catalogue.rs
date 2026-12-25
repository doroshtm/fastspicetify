// lists the live catalogue, to check it against the real GitHub
#![allow(non_snake_case)]
use std::process::Command;

fn main() {
    let fetch = |url: &str, most: usize| {
        let output = Command::new("curl").args(["-sfL", "-m", "20", url]).output().map_err(|error| error.to_string())?;
        if !output.status.success() || output.stdout.len() > most {
            return Err(format!("{url}: {}", output.status));
        }
        Ok(output.stdout)
    };
    let start = std::time::Instant::now();
    match fastspicetify::market::catalogue(&fetch) {
        Ok(found) => {
            println!("{} themes in {:?}, {} with scripts", found.len(), start.elapsed(), found.iter().filter(|theme| !theme.scripts.is_empty()).count());
            for theme in found.iter().take(25) {
                println!("{:5} {} by {} | {} scripts | {}", theme.stars, theme.name, theme.author, theme.scripts.len(), theme.preview.as_deref().unwrap_or("no picture"));
            }
        }
        Err(error) => println!("failed: {error}"),
    }
}
