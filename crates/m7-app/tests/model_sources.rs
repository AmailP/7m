//! The models' sources (`models/`), the files the game reads (`assets/models/`) and those a set of
//! scene bricks gets (`assets/overrides/`) are public: none of them names a folder of the machine
//! it was made on, as a measurement's report easily does. Blender writes such names into every
//! `.blend`, compressed, where a search does not find them: so no `.blend` is kept at all, as the
//! scripts make it again.

use std::path::{Path, PathBuf};

/// What a path of somebody's machine begins with.
const MACHINE_PATHS: [&str; 7] = [
    "/Users/",
    "/home/",
    "/private/",
    "/var/folders/",
    "/tmp/",
    "/Volumes/",
    "\\Users\\",
];

/// The files under `dir`, without the `.DS_Store` macOS leaves (git ignores it).
fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    for entry in entries {
        let path = entry.unwrap().path();
        if path.file_name().unwrap() == ".DS_Store" {
            continue;
        }
        if path.is_dir() {
            files(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn machine_paths(bytes: &[u8]) -> Vec<&'static str> {
    MACHINE_PATHS
        .into_iter()
        .filter(|p| bytes.windows(p.len()).any(|w| w == p.as_bytes()))
        .collect()
}

#[test]
fn no_model_file_names_a_folder_of_a_machine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut wrong = Vec::new();
    for folder in ["models", "assets/models", "assets/overrides"] {
        let mut all = Vec::new();
        files(&root.join(folder), &mut all);
        assert!(!all.is_empty(), "{folder} holds no files");
        for file in all {
            // (`.blend1` and so on are the copies Blender keeps of the state before.)
            let kind = file.extension().unwrap_or_default().to_string_lossy();
            if kind.starts_with("blend") {
                wrong.push(format!("{}: a .blend", file.display()));
                continue;
            }
            let found = machine_paths(&std::fs::read(&file).unwrap());
            if !found.is_empty() {
                wrong.push(format!("{}: {}", file.display(), found.join(", ")));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "not for a public folder:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn a_machine_path_is_found_in_text_and_among_other_bytes() {
    assert_eq!(machine_paths(b"see /Users/someone/car.blend"), ["/Users/"]);
    assert_eq!(machine_paths(b"\x00\xff/tmp/x\x00"), ["/tmp/"]);
    assert_eq!(machine_paths(b"C:\\Users\\someone"), ["\\Users\\"]);
    assert!(machine_paths(b"models/cars/bus/start.glb target/models/bus").is_empty());
}
