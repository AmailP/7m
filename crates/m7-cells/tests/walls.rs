//! The walls between the scene bricks' two folders, read from the crates' own dependency
//! lists: `osm/` is written by the ODbL Baker (`m7-osm`) from the map alone, `open/` by the CC
//! Baker (`m7-open`) from open data alone, and the game reads both and depends on neither.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

fn crates() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Every dependency of a crate: for itself, its tests, its build, or one target.
fn dependencies(name: &str) -> BTreeSet<String> {
    let t = std::fs::read_to_string(crates().join(name).join("Cargo.toml")).unwrap();
    let mut out = BTreeSet::new();
    let mut on = false;
    for l in t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if let Some(table) = l.strip_prefix('[') {
            assert!(!table.contains("dependencies."), "{name}: write a dependency in its table, where this test reads it: {l}");
            on = table.contains("dependencies");
        } else if on {
            assert!(!l.contains("package"), "{name}: a dependency under another name: {l}");
            if let Some((d, _)) = l.split_once('=') {
                out.insert(d.split('.').next().unwrap().trim().trim_matches('"').to_string());
            }
        }
    }
    out
}

#[test]
fn no_crate_crosses_the_walls() {
    // What each may depend on, of ours and, where no reader of a source may come in, of others'.
    let all: BTreeMap<&str, &[&str]> = BTreeMap::from([
        ("m7-cells", &["miniz_oxide"][..]),
        ("m7-inputs", &[]),
        ("m7-osm-format", &["m7-cells"]),
        ("m7-open-format", &["m7-cells"]),
        ("m7-osm", &["m7-cells", "m7-osm-format", "m7-inputs", "serde_json"]),
        ("m7-open", &["m7-cells", "m7-open-format", "m7-inputs", "miniz_oxide"]),
    ]);
    // The game's side: of ours these, never a baker or its door; of others' what it needs.
    let game: BTreeMap<&str, &[&str]> = BTreeMap::from([
        ("m7-physics", &[][..]),
        ("m7-mcp", &[]),
        ("m7-scene", &["m7-physics", "m7-cells", "m7-osm-format", "m7-open-format"]),
        ("m7-app", &["m7-physics", "m7-scene", "m7-cells", "m7-osm-format", "m7-open-format"]),
    ]);
    let mut there = BTreeSet::new();
    for c in std::fs::read_dir(crates()).unwrap().map(|c| c.unwrap()).filter(|c| c.path().join("Cargo.toml").exists()) {
        let name = c.file_name().into_string().unwrap();
        let deps = dependencies(&name);
        if let Some(may) = all.get(name.as_str()) {
            assert_eq!(deps, may.iter().map(|d| d.to_string()).collect(), "{name}");
            assert!(!c.path().join("build.rs").exists(), "{name}: a build script can read anything");
        } else {
            let may = game.get(name.as_str()).unwrap_or_else(|| panic!("{name}: a new crate: say here what it may depend on"));
            for d in deps.iter().filter(|d| d.starts_with("m7-") || d.starts_with("m7_")) {
                assert!(may.contains(&d.as_str()), "{name} depends on {d}");
            }
        }
        there.insert(name);
    }
    assert_eq!(there, all.keys().chain(game.keys()).map(|n| n.to_string()).collect());
}

#[test]
fn a_file_is_taken_into_the_code_only_where_it_is_named_here() {
    // `include_str!` and the like of the crates behind the walls, and whatever opens a file.
    let mut found = Vec::new();
    for name in ["m7-cells", "m7-osm-format", "m7-open-format"] {
        for e in std::fs::read_dir(crates().join(name).join("src")).unwrap() {
            let p = e.unwrap().path();
            assert!(p.is_file(), "{}: a folder this test does not walk", p.display());
            for l in std::fs::read_to_string(&p).unwrap().lines().map(str::trim).filter(|l| !l.starts_with("//")) {
                if ["include", "fs::read", "read_to", "File::", "OpenOptions", "#[path", "env!", "env::var", "process::Command", "net::"].iter().any(|w| l.contains(w)) {
                    found.push((name, l.to_string()));
                }
            }
        }
    }
    let of = |name: &str| found.iter().filter(|f| f.0 == name).map(|f| f.1.as_str()).collect::<Vec<_>>();
    assert!(matches!(of("m7-osm-format")[..], [l] if l.contains("LICENCE-osm.txt")), "{found:#?}");
    assert!(matches!(of("m7-open-format")[..], [l] if l.contains("LICENCE-open.txt")), "{found:#?}");
    assert!(matches!(of("m7-cells")[..], [l] if l.contains("s2_reference.txt")), "{found:#?}");
}

#[test]
fn the_game_writes_neither_folder() {
    // It may read both formats; what makes an object of one, or writes the folder, stays in
    // that folder's baker.
    for name in ["m7-physics", "m7-mcp", "m7-scene", "m7-app"] {
        let mut todo = vec![crates().join(name)];
        while let Some(at) = todo.pop() {
            for p in std::fs::read_dir(at).unwrap().map(|e| e.unwrap().path()) {
                if p.is_dir() {
                    todo.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let t = std::fs::read_to_string(&p).unwrap();
                    for w in ["write_set", "Kind::Map", "Kind::Ground", "osm_format::write", "osm_format::compile", "open_format::write"] {
                        assert!(!t.contains(w), "{}: {w} is a baker's", p.display());
                    }
                }
            }
        }
    }
}
