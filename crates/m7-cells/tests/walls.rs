//! The walls between the scene bricks' two folders, read from the crates' own dependency
//! lists: `osm/` is written by the ODbL Baker (`m7-osm`) from the map alone, `open/` by the CC
//! Baker (`m7-open`) from open data alone, and the game depends on neither.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

fn crates() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The crates behind the walls, and all that each depends on: for itself, its tests, its build
/// or one target.
const WALLED: [(&str, &[&str]); 6] = [
    ("m7-cells", &["miniz_oxide"]),
    ("m7-inputs", &["ron", "serde"]),
    ("m7-osm-format", &["m7-cells"]),
    ("m7-open-format", &["m7-cells"]),
    ("m7-osm", &["m7-cells", "m7-inputs", "m7-osm-format", "serde_json"]),
    ("m7-open", &["crs-definitions", "flate2", "m7-cells", "m7-inputs", "m7-open-format", "proj4rs", "ron", "ruzstd", "serde", "tiff", "weezl"]),
];

/// The game's side: of ours these, never a baker or its door; of others' what it needs. (It does
/// not read the two folders yet, so their formats are not among them.)
const GAME: [(&str, &[&str]); 4] = [
    ("m7-physics", &[]),
    ("m7-mcp", &[]),
    ("m7-scene", &["m7-cells", "m7-physics"]),
    ("m7-app", &["m7-cells", "m7-physics", "m7-scene"]),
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
        // (one of each of ours: a second of the same name could stand in for it)
        let own = ours.contains(name.as_str());
        if p.iter().any(|p| p.registry == own) || own && p.len() != 1 {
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
        ("m7-inputs", "serde_json"),
        ("m7-cells", "m7-osm-format"),
        ("m7-open-format", "m7-osm-format"),
        ("m7-scene", "m7-osm"),
        ("m7-app", "m7-open"),
        ("m7-scene", "m7-osm-format"),
        ("m7-app", "m7-open-format"),
        ("m7-app", "m7-inputs"),
    ] {
        assert_eq!(with(name, more).len(), 1, "{name} on {more}");
    }
    // A second crate under a name of ours.
    assert_eq!(crossed(&format!("{lock}\n[[package]]\nname = \"m7-cells\"\nversion = \"0.0.1\"\n")).len(), 1);
    // A crate of the registry put aside for a folder.
    let at = lock.find("name = \"miniz_oxide\"\n").unwrap();
    let source = at + lock[at..].find("source = ").unwrap();
    let end = source + lock[source..].find('\n').unwrap();
    assert_eq!(crossed(&format!("{}{}", &lock[..source], &lock[end + 1..])).len(), 1);
}

#[test]
fn a_crate_behind_the_walls_is_built_from_its_src_alone() {
    let mut lines = String::new();
    for (name, _) in WALLED {
        let at = crates().join(name);
        assert!(!at.join("build.rs").exists(), "{name}: a build script can read anything");
        let t = std::fs::read_to_string(at.join("Cargo.toml")).unwrap();
        for l in t.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
            lines += &format!("{name}: {l}\n");
        }
        for e in std::fs::read_dir(&at).unwrap().map(|e| e.unwrap().file_name()) {
            assert!(["Cargo.toml", "src", "tests", ".DS_Store"].iter().any(|k| e == *k), "{name}: {e:?}: nothing looks at it");
        }
        for e in std::fs::read_dir(at.join("src")).unwrap() {
            let p = e.unwrap().path();
            assert!(p.is_file() && p.extension().is_some_and(|x| x == "rs"), "{}: not a source this test reads", p.display());
        }
    }
    // Every line of the manifests, as they were read: there are more ways to write one than to
    // look for.
    let known = include_str!("data/manifests.txt");
    for (l, k) in lines.lines().zip(known.lines()) {
        assert_eq!(l, k);
    }
    assert_eq!(lines, known);
    // Cargo's own settings can put a folder in a crate's place and leave the lock as it is.
    for at in WALLED.iter().map(|c| crates().join(c.0)).chain([crates(), crates().join("..")]) {
        for f in [".cargo/config", ".cargo/config.toml"] {
            assert!(!at.join(f).exists(), "{}", at.join(f).display());
        }
    }
}

fn words(l: &str) -> impl Iterator<Item = &str> {
    l.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty())
}

/// Can this line take in something from outside the program, or (a baker's) open the door? By
/// bare words, so that no way of importing a name hides it.
fn reaches_out(file: &str, l: &str) -> bool {
    let bare = [
        "fs", "File", "OpenOptions", "read_dir", "read_link", "canonicalize", "stdin", "process", "Command", "net", "env", "option_env", "os", "extern", "unsafe", "asm",
        "macro_rules", "cfg_attr",
    ];
    let door = ["Inputs", "Source", "Takes", "Form", "m7_inputs", "held_to", "TAKES"];
    let baker = file.starts_with("m7-osm/") || file.starts_with("m7-open/");
    words(l).any(|w| bare.contains(&w) || w.starts_with("include") || baker && door.contains(&w))
}

/// A source without its tests: those in the module `tests` at its end. `Err`: what is written so
/// that this test would not see it.
fn code<'a>(file: &str, t: &'a str) -> Result<&'a str, String> {
    let tight: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    for (w, what) in [("/*", "a comment a line does not show"), ("r#", "a name or a text in disguise"), ("#//", "an attribute in disguise"), ("#!//", "an attribute in disguise")] {
        if tight.contains(w) {
            return Err(format!("{file}: {w}: {what}"));
        }
    }
    // Attributes by a list: one that names a path takes in a module from elsewhere, and there are
    // more ways to write it than to look for.
    for a in tight.split("#[").skip(1).chain(tight.split("#![").skip(1)) {
        if !["derive(", "test]", "cfg(test)]", "inline]", "ignore=\"", "serde(deny_unknown_fields)]"].iter().any(|k| a.starts_with(k)) {
            return Err(format!("{file}: #[{}: an attribute this test does not know", a.chars().take(20).collect::<String>()));
        }
    }
    let Some((code, tests)) = t.split_once("\n#[cfg(test)]\nmod tests {\n") else { return Ok(t) };
    let ends: Vec<&str> = tests.lines().filter(|l| l.starts_with('}')).collect();
    if ends != ["}"] || !tests.ends_with("\n}\n") {
        return Err(format!("{file}: code below its tests, where nothing looks at it"));
    }
    Ok(code)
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
            // (the bakers' tests in a file of their own, which no build but the tests' takes in)
            if ["m7-osm/outside.rs", "m7-open/outside.rs"].contains(&file.as_str()) {
                continue;
            }
            let t = std::fs::read_to_string(&p).unwrap();
            let code = code(&file, &t).unwrap();
            let outside = code.split_whitespace().collect::<String>().matches("modoutside").count();
            let own = file.ends_with("/lib.rs") && code.contains("\n#[cfg(test)]\nmod outside;\n");
            assert_eq!(outside, own as usize, "{file}: the tests' file is taken in");
            // (a line that begins as a comment and has a quote may be the end of a text, and code)
            for l in code.lines().map(str::trim).filter(|l| (!l.starts_with("//") || l.contains('"')) && reaches_out(&file, l)) {
                found.push(format!("{file}: {l}"));
            }
        }
    }
    let known: Vec<&str> = include_str!("data/reaches_out.txt").lines().collect();
    assert_eq!(found, known, "a line that reads, writes or runs something: is it the door's, or a folder's writer's?");
    // What this looks for, in the ways it can be written.
    for l in [
        "use std::{fs as f};",
        "use std::fs::{read};",
        "std::io::stdin().read_line(&mut s)",
        "use std::process::{Command};",
        "#[cfg_attr(all(), path = \"x.rs\")]",
        "include_bytes!(\"x\")",
        "p.read_dir()",
        "m7_inputs::Inputs::open(root, &[MAP], LINE)",
        "Sources::of(Inputs::held_to(root, &TAKES, MAP, LINE)?)",
    ] {
        assert!(reaches_out("m7-open/x.rs", l), "{l}");
    }
    for t in ["# [path = \"x.rs\"]\nmod x;\n", "#[path = r\"../x.rs\"]\npub mod x;\n", "#![allow(unused)]\n", "#! // x\n[path = \"x.rs\"]\n", "#[ // the map\npath = \"x.rs\"]\nmod x;\n", "#[\npath = \"x.rs\"\n]\nmod x;\n", "/*\n// */ let a = 1;\n", "\n#[cfg(test)]\nmod tests {\n} pub mod z {\n}\n", "\n#[cfg(test)]\nmod tests {\n}\nfn f() {\n}\n"] {
        assert!(code("x", t).is_err(), "{t}");
    }
}

/// The texts a line of code has.
fn texts(l: &str) -> impl Iterator<Item = &str> {
    l.split('"').skip(1).step_by(2)
}

/// What of these a line of a baker's code names: a source's name anywhere, a folder or a file as a
/// text or a word of one.
fn named<'a>(l: &str, sources: &'a BTreeSet<String>, places: &'a BTreeSet<String>) -> Option<&'a String> {
    let low = l.to_lowercase();
    let word = |t: &str, p: &str| t.split(|c: char| !c.is_alphanumeric() && !"_-.".contains(c)).any(|w| w.trim_matches('.') == p);
    sources.iter().find(|s| low.contains(&s.to_lowercase())).or_else(|| places.iter().find(|p| texts(l).any(|t| word(t, p))))
}

/// (Names in the code's texts. A number that stands for a place, or a function called after one, is
/// for the reader of a change to see.)
#[test]
fn no_source_file_or_place_stands_in_the_bakers_code() {
    // All there are, from the lists and the descriptions the bakers are given.
    let (mut sources, mut places): (BTreeSet<String>, BTreeSet<String>) = Default::default();
    for f in ["osm", "open"] {
        let read = |n: &str| std::fs::read_to_string(crates().join("../packaging/inputs").join(n)).unwrap();
        for l in read(&format!("{f}.txt")).lines().filter(|l| !l.starts_with('#')) {
            let f: Vec<&str> = l.split('\t').collect();
            sources.insert(f[3].into());
            places.extend(f[0].split('/').map(String::from));
        }
        let text = read(&format!("{f}-sources.ron"));
        sources.extend(text.lines().filter_map(|l| Some(l.trim().strip_prefix("name: \"")?.strip_suffix("\",")?.to_string())));
    }
    assert!(sources.len() >= 4 && places.len() > 700);
    // (what a folder is to a baker, which two folders happen to be called too)
    places.retain(|p| !["ground", "surface"].contains(&p.as_str()));
    let mut found = Vec::new();
    for (name, _) in WALLED {
        for p in std::fs::read_dir(crates().join(name).join("src")).unwrap().map(|e| e.unwrap().path()).filter(|p| !p.ends_with("outside.rs")) {
            let t = std::fs::read_to_string(&p).unwrap();
            for l in code(name, &t).unwrap().lines().map(str::trim).filter(|l| !l.starts_with("//")) {
                if let Some(n) = named(l, &sources, &places) {
                    found.push(format!("{n}: {l}"));
                }
            }
        }
    }
    // The one that is there: what the map's service writes at the head of an extract, by which the
    // door knows the map whatever a file is called, to keep it out of the other baker.
    assert_eq!(found, ["OpenStreetMap: before(b\"\\\"osm3s\\\"\") && before(b\"www.openstreetmap.org\")"]);
    // What this looks for.
    let place = places.iter().find(|p| p.contains('.')).unwrap();
    for l in [format!("if name == \"{}\" {{", sources.first().unwrap()), format!("const F: &str = \"{place}\";"), format!("let at = \"x/{place}\";"), "const DIR: &str = \"copernicus\";".to_string()] {
        assert!(named(&l, &sources, &places).is_some(), "{l}");
    }
}

#[test]
fn the_game_writes_neither_folder() {
    // (It has neither format, above; nor may it write a folder of its own by their packing.)
    for name in ["m7-physics", "m7-mcp", "m7-scene", "m7-app"] {
        let mut todo = vec![crates().join(name)];
        while let Some(at) = todo.pop() {
            for p in std::fs::read_dir(at).unwrap().map(|e| e.unwrap().path()) {
                if p.is_dir() {
                    todo.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let t = std::fs::read_to_string(&p).unwrap();
                    for w in ["write_set", "m7_osm_format", "m7_open_format"] {
                        assert!(!t.contains(w), "{}: {w} is a baker's", p.display());
                    }
                }
            }
        }
    }
}
