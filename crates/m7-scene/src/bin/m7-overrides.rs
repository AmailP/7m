//! The folder `overrides/` of a set of scene bricks, by hand (`m7_scene::overrides`).
//!
//!   m7-overrides list DIR      writes the list `files.txt` of each part of DIR, an `overrides`
//!                              folder (the repository's: `assets/overrides`)
//!   m7-overrides put DIR SET   checks DIR and copies it into the set SET (the folder that holds
//!                              `osm/` and `open/`), in the place of its folder `overrides/`

use m7_scene::overrides::{put, write_lists};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        ["list", dir] => write_lists(Path::new(dir)),
        ["put", dir, set] => put(Path::new(dir), Path::new(set)),
        _ => {
            eprintln!("m7-overrides list DIR: writes the lists of the files of DIR (assets/overrides)\nm7-overrides put DIR SET: copies DIR into the set of scene bricks SET, as its folder overrides/");
            std::process::exit(2);
        }
    };
    match done {
        Ok(lines) => lines.iter().for_each(|l| println!("{l}")),
        Err(e) => {
            eprintln!("m7-overrides: {e}");
            std::process::exit(1);
        }
    }
}
