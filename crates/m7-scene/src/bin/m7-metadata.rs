//! Puts what we choose ourselves for the game (`assets/metadata/`) into a set of scene bricks, as its
//! folder `metadata/` (`m7_scene::metadata`): checked first, and written only when all of it is right.
//!
//!   m7-metadata SET [SOURCES]     SET: the folder of a set of format v12 (`osm/`, `open/`);
//!                                 SOURCES: `assets/metadata` unless given

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (set, from) = match &args[..] {
        [set] if !set.starts_with('-') => (set.as_str(), "assets/metadata"),
        [set, from] => (set.as_str(), from.as_str()),
        _ => {
            eprintln!("m7-metadata SET [SOURCES]: puts the sources (assets/metadata) into a set of scene bricks, as its folder metadata/");
            std::process::exit(2);
        }
    };
    match m7_scene::metadata::put(Path::new(from), Path::new(set)) {
        Ok(lines) => lines.iter().for_each(|l| println!("{l}")),
        Err(e) => {
            eprintln!("m7-metadata: {e}");
            std::process::exit(1);
        }
    }
}
