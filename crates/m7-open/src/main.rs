//! `m7-open OUT_DIR DATA_DIR...`: the measured ground's own folder of the scene bricks
//! (`OUT_DIR/open/`) from the elevation files of these data folders. It reads nothing else.

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [out, folders @ ..] = args.as_slice() else { usage() };
    if folders.is_empty() || args.iter().any(|a| a.starts_with('-')) {
        usage();
    }
    let folders: Vec<&Path> = folders.iter().map(Path::new).collect();
    match m7_open::write(&folders, Path::new(out)) {
        Ok((n, bytes, without)) => {
            println!("{out}/open: {n} objects, {:.2} MB", bytes as f64 / 1e6);
            if !without.is_empty() {
                let names: Vec<String> = without.iter().map(|s| format!("{} N {} E", s[0], s[1])).collect();
                println!("no tile of the coarse model (sea, or missing from the data folder): {}", names.join(", "));
            }
        }
        Err(e) => {
            eprintln!("m7-open: {e}");
            std::process::exit(1);
        }
    }
}

fn usage() -> ! {
    eprintln!("usage: m7-open OUT_DIR DATA_DIR...\n  writes OUT_DIR/open/ from the elevation files that the data folders' window.json names, all regions in one run");
    std::process::exit(2);
}
