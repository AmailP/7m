//! The walls between the scene bricks' two folders, read from the crates' own dependency
//! lists: `osm/` is written by the ODbL Baker (`m7-osm`) from the map alone, `open/` by the CC
//! Baker (`m7-open`) from open data alone, and the game reads both and depends on neither.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

fn crates() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The crates behind the walls, and all that each depends on: for itself, its tests, its build
/// or one target.
const WALLED: [(&str, &[&str]); 6] = [
    ("m7-cells", &["miniz_oxide"]),
    ("m7-inputs", &[]),
    ("m7-osm-format", &["m7-cells"]),
    ("m7-open-format", &["m7-cells"]),
    ("m7-osm", &["m7-cells", "m7-inputs", "m7-osm-format", "serde_json"]),
    ("m7-open", &["m7-cells", "m7-inputs", "m7-open-format", "miniz_oxide"]),
];

/// The game's side: of ours these, never a baker or its door; of others' what it needs.
const GAME: [(&str, &[&str]); 4] = [
    ("m7-physics", &[]),
    ("m7-mcp", &[]),
    ("m7-scene", &["m7-cells", "m7-open-format", "m7-osm-format", "m7-physics"]),
    ("m7-app", &["m7-cells", "m7-open-format", "m7-osm-format", "m7-physics", "m7-scene"]),
];

/// A package as `Cargo.lock` has it.
struct Package {
    /// From the public registry, held by its checksum. (Else it is a folder: one of ours.)
    registry: bool,
    dependencies: BTreeSet<String>,
}

/// What cargo builds from: `Cargo.lock`, which has each package under its real name, whichever
/// way a manifest writes it, renames it or puts another in its place.
fn locked(text: &str) -> BTreeMap<String, Vec<Package>> {
    let mut out: BTreeMap<String, Vec<Package>> = BTreeMap::new();
    for p in text.split("[[package]]").skip(1) {
        let value = |k: &str| p.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(" = \"")?.strip_suffix('"'));
        let list = p.split_once("dependencies = [").map_or("", |d| d.1.split(']').next().unwrap());
        // ("name", or "name version" where two versions are there)
        let dependencies = list.split('"').skip(1).step_by(2).map(|d| d.split(' ').next().unwrap().to_string()).collect();
        let registry = value("source") == Some("registry+https://github.com/rust-lang/crates.io-index") && value("checksum").is_some();
        out.entry(value("name").unwrap().to_string()).or_default().push(Package { registry, dependencies });
    }
    out
}

/// Every line crossed in a `Cargo.lock`.
fn crossed(text: &str) -> Vec<String> {
    let all = locked(text);
    let mut out = Vec::new();
    let ours: BTreeSet<&str> = WALLED.iter().chain(&GAME).map(|c| c.0).collect();
    for (name, p) in &all {
        if p.iter().any(|p| !p.registry) != ours.contains(name.as_str()) {
            out.push(format!("{name}: a crate this test does not know, or one from elsewhere under a name of ours"));
        }
    }
    for (name, may) in WALLED {
        let deps = &all[name][0].dependencies;
        if !deps.iter().map(String::as_str).eq(may.iter().copied()) {
            out.push(format!("{name} depends on {deps:?}, not on {may:?}"));
        }
    }
    for (name, may) in GAME {
        for d in all[name][0].dependencies.iter().filter(|d| ours.contains(d.as_str()) && !may.contains(&d.as_str())) {
            out.push(format!("{name} depends on {d}"));
        }
    }
    out
}

#[test]
fn no_crate_crosses_the_walls() {
    let lock = std::fs::read_to_string(crates().join("../Cargo.lock")).unwrap();
    assert_eq!(crossed(&lock), Vec::<String>::new());
    // Each line, crossed.
    let with = |name: &str, more: &str| {
        let at = lock.find(&format!("name = \"{name}\"\n")).unwrap();
        let (a, b) = lock.split_at(at);
        let (b, c) = b.split_at(b.find("\n\n").unwrap_or(b.len()));
        let b = if b.contains("dependencies = [") { b.replace("dependencies = [", &format!("dependencies = [\n \"{more}\",")) } else { format!("{b}\ndependencies = [\n \"{more}\",\n]") };
        crossed(&format!("{a}{b}{c}"))
    };
    for (name, more) in [
        ("m7-open", "m7-osm-format"),
        ("m7-open", "m7-osm"),
        ("m7-osm", "m7-open-format"),
        ("m7-osm", "m7-scene"),
        ("m7-open", "serde_json"),
        ("m7-inputs", "serde"),
        ("m7-cells", "m7-osm-format"),
        ("m7-open-format", "m7-osm-format"),
        ("m7-scene", "m7-osm"),
        ("m7-app", "m7-open"),
        ("m7-app", "m7-inputs"),
    ] {
        assert_eq!(with(name, more).len(), 1, "{name} on {more}");
    }
    // A crate of the registry put aside for a folder.
    let at = lock.find("name = \"miniz_oxide\"\n").unwrap();
    let source = at + lock[at..].find("source = ").unwrap();
    let end = source + lock[source..].find('\n').unwrap();
    assert_eq!(crossed(&format!("{}{}", &lock[..source], &lock[end + 1..])).len(), 1);
}

#[test]
fn a_crate_behind_the_walls_is_built_from_its_src_alone() {
    for (name, _) in WALLED {
        let at = crates().join(name);
        assert!(!at.join("build.rs").exists(), "{name}: a build script can read anything");
        for l in std::fs::read_to_string(at.join("Cargo.toml")).unwrap().lines().filter(|l| !l.starts_with('#')) {
            assert!(!words(l).any(|w| ["build", "links", "metadata"].contains(&w)) || l.starts_with("description"), "{name}: {l}");
            if words(l).any(|w| w == "path") {
                assert!(l == "path = \"src/main.rs\"" || l.contains("{ path = \"../m7-"), "{name}: {l}");
            }
        }
        for e in std::fs::read_dir(at.join("src")).unwrap() {
            let p = e.unwrap().path();
            assert!(p.is_file() && p.extension().is_some_and(|x| x == "rs"), "{}: not a source this test reads", p.display());
        }
    }
}

fn words(l: &str) -> impl Iterator<Item = &str> {
    l.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty())
}

/// Can this line take in something from outside the program? By bare words, so that no way of
/// importing a name hides it.
fn reaches_out(l: &str) -> bool {
    let bare = ["fs", "File", "OpenOptions", "stdin", "process", "Command", "net", "env", "option_env", "os", "extern", "unsafe", "asm", "macro_rules"];
    words(l).any(|w| bare.contains(&w) || w.starts_with("include")) || (l.contains("#[") || l.contains("#![")) && words(l).any(|w| w == "path" || w == "cfg_attr")
}

/// A source without its tests: those in the module `tests` at its end.
fn code<'a>(name: &str, t: &'a str) -> &'a str {
    let Some((code, tests)) = t.split_once("\n#[cfg(test)]\nmod tests {\n") else { return t };
    assert!(tests.ends_with("\n}\n") && tests.lines().filter(|l| *l == "}").count() == 1, "{name}: code below its tests, where nothing looks at it");
    code
}

#[test]
fn only_the_door_opens_a_file() {
    // Every line behind the walls that reaches out of the program.
    let mut found = Vec::new();
    for (name, _) in WALLED {
        let mut files: Vec<PathBuf> = std::fs::read_dir(crates().join(name).join("src")).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        for p in files {
            let file = format!("{name}/{}", p.file_name().unwrap().to_str().unwrap());
            let t = std::fs::read_to_string(&p).unwrap();
            // (the bakers' tests in a file of their own)
            if file.ends_with("/outside.rs") {
                assert!(std::fs::read_to_string(p.with_file_name("lib.rs")).unwrap().contains("\n#[cfg(test)]\nmod outside;\n"), "{file}");
                continue;
            }
            for l in code(&file, &t).lines().map(str::trim).filter(|l| !l.starts_with("//") && reaches_out(l)) {
                found.push(format!("{file}: {l}"));
            }
        }
    }
    let known: Vec<&str> = include_str!("data/reaches_out.txt").lines().collect();
    assert_eq!(found, known, "a line that reads, writes or runs something: is it the door's, or a folder's writer's?");
    for l in ["use std::{fs as f};", "use std::fs::{read};", "std::io::stdin().read_line(&mut s)", "use std::process::{Command};", "#[cfg_attr(all(), path = \"x.rs\")]", "#[path = \"x.rs\"]", "include_bytes!(\"x\")"] {
        assert!(reaches_out(l), "{l}");
    }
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
