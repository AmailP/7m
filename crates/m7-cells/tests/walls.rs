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
    ("m7-inputs", &["ron", "serde"]),
    ("m7-osm-format", &["m7-cells"]),
    ("m7-open-format", &["m7-cells"]),
    ("m7-osm", &["m7-cells", "m7-inputs", "m7-osm-format", "serde_json"]),
    ("m7-open", &["crs-definitions", "flate2", "m7-cells", "m7-inputs", "m7-open-format", "proj4rs", "ron", "ruzstd", "serde", "tiff", "weezl"]),
];

/// The game's side: of ours these, never a baker or its door; of others' what it needs.
const GAME: [(&str, &[&str]); 6] = [
    ("m7-files", &[]),
    ("m7-controls", &["m7-files", "m7-physics"]),
    ("m7-physics", &[]),
    ("m7-mcp", &[]),
    ("m7-scene", &["m7-cells", "m7-open-format", "m7-osm-format", "m7-physics"]),
    ("m7-app", &["m7-cells", "m7-controls", "m7-files", "m7-open-format", "m7-osm-format", "m7-physics", "m7-scene"]),
];

/// The crates taken out of the game, each with all that it depends on: of the engine only what is
/// said here, and no library that draws, shows or listens.
const OUT_OF_THE_GAME: [(&str, &[&str]); 2] = [
    ("m7-files", &["serde_json", "web-sys"]),
    ("m7-controls", &["bevy_ecs", "bevy_input", "m7-files", "m7-physics", "serde_json", "web-sys"]),
];

/// Copies of a library in the repository (`vendor/`), each with the one crate that may use it.
const COPIES: [(&str, &str); 1] = [("gilrs-core", "gilrs")];

/// A package as `Cargo.lock` has it.
struct Package {
    /// From the public registry, held by its checksum. (Else it is a folder: one of ours, or a copy.)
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
        let copy = COPIES.iter().find(|c| c.0 == name);
        let own = ours.contains(name.as_str()) || copy.is_some();
        if p.iter().any(|p| p.registry == own) || own && p.len() != 1 {
            out.push(format!("{name}: a crate this test does not know, or one from elsewhere under a name of ours"));
        }
        // (a copy could carry anything to whoever uses it)
        let Some((_, user)) = copy else { continue };
        for (by, _) in all.iter().filter(|(by, p)| by != user && p.iter().any(|p| p.dependencies.contains(name))) {
            out.push(format!("{by} depends on the copy of {name}, which is for {user}"));
        }
        for d in p[0].dependencies.iter().filter(|d| ours.contains(d.as_str()) || COPIES.iter().any(|c| c.0 == *d)) {
            out.push(format!("the copy of {name} depends on {d}"));
        }
    }
    for (name, may) in WALLED.iter().chain(&OUT_OF_THE_GAME).copied() {
        let deps = &all[name][0].dependencies;
        if !deps.iter().map(String::as_str).eq(may.iter().copied()) {
            out.push(format!("{name} depends on {deps:?}, not on {may:?}"));
        }
        // Nor by way of another's crate, however far, on a copy.
        let (mut reached, mut todo) = (BTreeSet::new(), vec![name]);
        while let Some(at) = todo.pop() {
            if reached.insert(at) {
                todo.extend(all.get(at).into_iter().flatten().flat_map(|p| p.dependencies.iter().map(String::as_str)));
            }
        }
        for (copy, _) in COPIES.iter().filter(|c| reached.contains(c.0)) {
            out.push(format!("{name} reaches the copy of {copy}"));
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
        ("m7-app", "m7-inputs"),
        ("m7-app", "gilrs-core"),
        ("m7-files", "bevy_log"),
        ("m7-controls", "egui"),
        ("gilrs-core", "m7-open"),
    ] {
        assert_eq!(with(name, more).len(), 1, "{name} on {more}");
    }
    // Another's crate on the copy, itself or by its user: said for each crate of ours that reaches it.
    for more in ["gilrs", "gilrs-core"] {
        let said = with("flate2", more);
        assert!(said.contains(&"m7-open reaches the copy of gilrs-core".to_string()), "{said:?}");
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
        if !["derive(", "test]", "cfg(test)]", "inline]", "ignore=\"", "serde(deny_unknown_fields)]", "serde(default)]", "serde(default,deny_unknown_fields)]"].iter().any(|k| a.starts_with(k)) {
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
    // (what a folder is to a baker, which folders happen to be called too)
    places.retain(|p| !["ground", "surface", "outlines", "surveyed"].contains(&p.as_str()));
    // The coordinates in the rule files.
    let numbers: BTreeSet<String> = ["osm-edits.json", "open-rules.ron"]
        .iter()
        .flat_map(|f| {
            let t = std::fs::read_to_string(crates().join("../packaging/inputs").join(f)).unwrap();
            t.split(|c: char| !c.is_ascii_digit() && c != '.').filter(|n| n.len() >= 7).map(String::from).collect::<Vec<_>>()
        })
        .collect();
    assert!(numbers.len() > 50);
    let mut found = Vec::new();
    for (name, _) in WALLED {
        for p in std::fs::read_dir(crates().join(name).join("src")).unwrap().map(|e| e.unwrap().path()).filter(|p| !p.ends_with("outside.rs")) {
            let t = std::fs::read_to_string(&p).unwrap();
            for l in code(name, &t).unwrap().lines().map(str::trim).filter(|l| !l.starts_with("//")) {
                if let Some(n) = named(l, &sources, &places).or_else(|| numbers.iter().find(|n| l.replace('_', "").contains(*n))) {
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

/// The third folder of a set, `metadata/`, is what we choose for the game: no baker knows of it, and
/// what its sources (`assets/metadata/`) say is compiled into no program.
#[test]
fn what_we_choose_for_the_game_is_no_bakers_and_in_no_program() {
    let (mut found, mut known) = (Vec::new(), 0);
    let mut todo: Vec<PathBuf> = std::fs::read_dir(crates()).unwrap().map(|e| e.unwrap().path().join("src")).filter(|p| p.is_dir()).collect();
    while let Some(at) = todo.pop() {
        for p in std::fs::read_dir(at).unwrap().map(|e| e.unwrap().path()) {
            if p.is_dir() {
                todo.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let t = std::fs::read_to_string(&p).unwrap();
                let walled = WALLED.iter().any(|w| p.starts_with(crates().join(w.0)));
                known += usize::from(t.contains("metadata::starts_of"));
                // (the path may stand on another line, or after a macro of its own)
                let embeds = t.split("include").skip(1).filter(|r| r.split(';').next().unwrap().contains("assets/metadata"));
                found.extend(embeds.map(|r| format!("{}: include{}", p.display(), r.lines().next().unwrap())));
                let bakes = |l: &str| walled && ["\"metadata", "metadata/", "LICENCE-metadata"].iter().any(|w| l.contains(w));
                found.extend(t.lines().filter(|l| bakes(l)).map(|l| format!("{}: {}", p.display(), l.trim())));
            }
        }
    }
    assert_eq!(found, Vec::<String>::new());
    assert!(known > 0, "the game reads it by another name: this test looks for the wrong one");
}

/// What the game puts over the bricks (`assets/overrides/`) is read beside them: no baker knows of
/// it, and it is compiled into no program, ours or a baker's.
#[test]
fn the_overrides_are_no_bakers_and_in_no_program() {
    let (mut found, mut known) = (Vec::new(), 0);
    let mut todo: Vec<PathBuf> = std::fs::read_dir(crates()).unwrap().map(|e| e.unwrap().path().join("src")).filter(|p| p.is_dir()).collect();
    while let Some(at) = todo.pop() {
        for p in std::fs::read_dir(at).unwrap().map(|e| e.unwrap().path()) {
            if p.is_dir() {
                todo.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let t = std::fs::read_to_string(&p).unwrap();
                let walled = WALLED.iter().any(|w| p.starts_with(crates().join(w.0)));
                known += usize::from(t.contains("m7_scene::overrides"));
                let embeds = t.split("include").skip(1).filter(|r| r.split(';').next().unwrap().contains("assets/overrides"));
                found.extend(embeds.map(|r| format!("{}: include{}", p.display(), r.lines().next().unwrap())));
                found.extend(t.lines().filter(|l| walled && words(l).any(|w| w == "overrides")).map(|l| format!("{}: {}", p.display(), l.trim())));
            }
        }
    }
    assert_eq!(found, Vec::<String>::new());
    assert!(known > 0, "our own programs know it by another name: this test looks for the wrong one");
}

/// A file without its module of tests: from its first line to the first that closes at the margin.
fn without_tests(t: &str) -> String {
    // (a module whose helpers other tests use is seen by the crate)
    let own = ["", "pub(crate) "].into_iter().find_map(|seen| t.split_once(&format!("\n#[cfg(test)]\n{seen}mod tests {{\n")));
    let Some((code, rest)) = own else { return t.into() };
    let after = rest.split_once("\n}\n").map_or("", |r| r.1);
    format!("{code}\n{after}")
}

/// The first `n` letters of a text.
fn head(t: &str, n: usize) -> String {
    t.chars().take(n).collect()
}

/// A text without its lines of comment, and without white space but for one space between two words
/// (`return Object`), so that no line break hides anything.
fn squeezed(t: &str) -> String {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::new();
    let mut gap = false;
    for c in t.lines().filter(|l| !l.trim_start().starts_with("//")).flat_map(|l| l.chars().chain(['\n'])) {
        if c.is_whitespace() {
            gap = true;
            continue;
        }
        if gap && word(c) && out.ends_with(word) {
            out.push(' ');
        }
        gap = false;
        out.push(c);
    }
    out
}

/// What makes an object of either folder, or writes one, in a file of the game: its module of tests apart,
/// which may write a made-up folder to read. Whatever a piece of the map or of the ground is built
/// from, it becomes an object by `Object::new`, by `Object { .. }` or by its own `object(..)`: each is
/// found, of any kind; so is another name for `Object`. An object read, changed and written again goes through `to_bytes`: found in a file
/// that takes more from a format than `frame_of`, or takes the objects both are made of. Reading is allowed. (A macro, or a format crate under
/// another name in `Cargo.toml`, would hide one.)
fn written(t: &str) -> Vec<String> {
    let t = squeezed(&without_tests(t));
    let mut found: Vec<String> = Vec::new();
    for w in ["write_set", "Kind::Map", "Kind::Ground", "osm_format::compile", "Object as ", "object::Kind as ", "object::*"] {
        found.extend(t.match_indices(w).map(|_| w.to_string()));
    }
    // The format crates: their writers by path or taken in by name, and all of a crate at once or under
    // another name, where nothing would be seen.
    let name_of = |t: &str| t.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap().to_string();
    let names = |t: &str, n: &[&str]| t.split(|c: char| !c.is_alphanumeric()).any(|w| n.contains(&w));
    let mut more = t.match_indices("object::").any(|(i, w)| {
        let taken = &t[i + w.len()..];
        let list = if taken.starts_with('{') { taken.split(';').next().unwrap().to_string() } else { name_of(taken) };
        names(&list, &["Object", "List", "Kind", "index_bytes"])
    });
    for krate in ["m7_osm_format", "m7_open_format"] {
        for (i, _) in t.match_indices(krate) {
            let rest = &t[i + krate.len()..];
            let taken = rest.strip_prefix("::").unwrap_or("");
            // (a list's names, those of lists in it too)
            let list = taken.strip_prefix('{').map_or(taken, |l| l.split(';').next().unwrap());
            let list = if taken.starts_with('{') { list } else { taken.split(|c: char| !c.is_alphanumeric() && !"_*: ".contains(c)).next().unwrap() };
            let name = |n: &str| list.split(['{', '}', ',', ':']).any(|w| w == n || w.starts_with(&format!("{n} as ")));
            more |= name_of(taken) != "frame_of";
            if taken.is_empty() || ["write", "write_set", "self", "*"].into_iter().any(name) {
                found.push(format!("{krate}{}", head(rest, 40)));
            }
        }
    }
    if more {
        for w in ["to_bytes", "List::of", "index_bytes"] {
            // (a type's own `fn to_bytes` writes nothing: what calls it does)
            found.extend(t.match_indices(w).filter(|(i, _)| !t[..*i].ends_with("fn ")).map(|(i, _)| head(&t[i..], 12)));
        }
    }
    // (`from`: where what is found begins, `kind`: where its first argument does)
    let mut made = |from: usize, kind: usize| {
        let end = t[kind..].find([')', '}', ';']).map_or(t.len(), |e| kind + e + 1);
        found.push(t[from..end].into());
    };
    for (i, w) in t.match_indices("Object") {
        let (before, after) = (&t[..i], &t[i + w.len()..]);
        if before.ends_with(|c: char| c.is_alphanumeric() || c == '_') {
            continue;
        }
        // (past `::<K>`, `<K>` and the end of `<Object<K>>`)
        let args = after.strip_prefix("::<").or(after.strip_prefix('<')).and_then(|a| a.find('>').map(|e| after.len() - a.len() + e + 1));
        let mut at = i + w.len() + args.unwrap_or(0);
        at += usize::from(t[at..].starts_with(">::"));
        let rest = &t[at..];
        let body = rest.split('}').next().unwrap();
        let named = ["{kind:", ",kind:", "{kind,", ",kind,", "{cell:", ",cell:", "{cell,", ",cell,"].iter().any(|f| body.contains(f));
        // (a type's or a function's head, or a pattern, is no object made)
        let other = ["->", "struct ", "impl ", "for ", "::", "let "].iter().any(|b| before.ends_with(b));
        if rest.starts_with("::new") {
            made(i, at + if rest.starts_with("::new(") { 6 } else { 5 });
        } else if rest.starts_with('{') && (!other || named && !before.ends_with("let ")) {
            made(i, at);
        }
        // `type A = Object;`
        let line = before.rfind([';', '{', '}']).map_or(0, |e| e + 1);
        if before[line..].contains("type ") && before[line..].contains('=') {
            let from = line + before[line..].find("type ").unwrap();
            made(from, from);
        }
    }
    for (i, w) in t.match_indices("object") {
        let (before, after) = (&t[..i], &t[i + w.len()..]);
        let called = after.starts_with('(') && (before.ends_with('.') || before.ends_with("::"));
        // (as a function given to another)
        let given = before.ends_with("::") && after.starts_with([')', ',', ';', '}']) && !before.ends_with("m7_cells::");
        if called || given {
            made(i, i + w.len() + usize::from(called));
        }
    }
    found
}

#[test]
fn a_write_outside_a_files_tests_is_found() {
    let tests = |inside: &str| format!("#[cfg(test)]\nmod tests {{\n    fn b() {{\n        {inside}\n    }}\n}}\n");
    let f = |inside: &str| format!("fn a() {{\n    {inside}\n}}\n");
    // Every way the two format crates have to make an object, or to write a folder.
    let made = [
        "m7_osm_format::write_set(root)",
        "m7_osm_format::write(objects, &root)",
        "m7_open_format::write(objects, &root)",
        "m7_open_format::\n        write(objects, &root)",
        "use m7_open_format::{Far, write as put};",
        "use m7_osm_format::{Kind as Osm, write};",
        "use m7_osm_format::*;",
        "use m7_osm_format as f;",
        "use m7_osm_format::{self as f, Brick};",
        "use m7_osm_format::Object as O;",
        "Object::new(Osm::Map, c)",
        "Object::new(Osm::Far, c)",
        "Object::new(Open::Ground, c)",
        "Object::new(Open::Far, c)",
        "Object::new(\n        Open::Far,\n        c,\n    )",
        "Object::new(kind, c)",
        "return Object::new(Osm::Map, c);",
        "return Object::new(Open::Ground, c);",
        "let o = &mut Object::new(Osm::Map, c);",
        "let o = match Object::new(Osm::Map, c) { o => o };",
        "return Object { kind: Osm::Map, cell: c, sections };",
        "m7_osm_format::Object { sections, kind: Osm::Map, cell: c }",
        "<Object<Osm>>::new(Osm::Map, c)",
        "type MapObject = object::Object<Osm>;",
        "type Made = m7_osm_format::Object;",
        "let mut o = m7_osm_format::Object::from_bytes(&b)?; o.put(tag, b); std::fs::write(path, o.to_bytes())",
        "m7_osm_format::List::of(rows)",
        "use m7_scene::object::{self, Object}; std::fs::write(path, o.to_bytes())",
        "fn put<K: object::Kind>(o: &object::Object<K>) { std::fs::write(path, o.to_bytes()) }",
        "object::Object::<Osm>::new(Osm::Far, c)",
        "m7_open_format::Object::new(k, c)",
        "[k].map(|k| (Object::new)(k, c))",
        "Object { kind: Osm::Far, cell: c, sections }",
        "let o: Object<Osm> = Object { sections, kind: Osm::Far, cell: c };",
        "map.clone().object(Osm::Map, c)",
        "map.clone().object(Osm::Far, c)",
        "map.object(kind, c)",
        "map\n        .object(\n            Osm::Far, c)",
        "Map::object(map, Osm::Far, c)",
        "Ground { from, nodes, ..Default::default() }.object(c)",
        "Ground::default().object(c)",
        "Far { nodes, ..Default::default() }.object(c)",
        "Far::default().object(c)",
        "let g = ground(c); g.object(c)",
        "Ground::object(&g, c)",
        "cells.iter().zip(&all).map(Far::object)",
    ];
    for w in made {
        assert!(!written(&f(w)).is_empty(), "{w}");
        assert_eq!(written(&(f("read()") + &tests(w) + &f("read()"))), Vec::<String>::new(), "{w}");
    }
    // The game's own reading of both.
    let read = [
        "use m7_open_format::{Far, Ground, Kind as Open};",
        "use m7_osm_format::{Brick as Map, Kind as Osm};",
        "read(&self.root, &self.osm, Osm::Map, c)?.map(|o| Map::read(&o)).transpose()?",
        "read(&self.root, &self.open, Open::Ground, c)?.map(|o| Ground::of(&o)).transpose()",
        "open.keys().filter(|k| k.1 == Open::Ground).filter_map(|k| Cell::from_id(k.0))",
        "let (osm, open) = if c.level == object::LEVEL { (Osm::Map, Open::Ground) } else { (Osm::Far, Open::Far) };",
        "self.cells_of(Open::Far)",
        "let o = object::Object::<K>::from_bytes(&b)?;",
        "read_object(root, &rel)?; object::path(kind, c, sum); object::index_of(&b)",
        "m7_open_format::frame_of(c); m7_osm_format::FOLDER;",
        "let Object { sections, .. } = o;",
    ];
    for r in read {
        assert_eq!(written(&f(r)), Vec::<String>::new(), "{r}");
    }
    assert_eq!(written("fn head_over(c: Cell) -> Object {\n}\nstruct MeshObject {\n}\n"), Vec::<String>::new());
    let w = made[0];
    assert_eq!(written(&(f("read()") + &tests(w).replace("mod tests", "pub(crate) mod tests"))), Vec::<String>::new());
    for t in [f(w), f(w) + &tests(w), f("read()") + &tests(w) + &f(w), tests("read()") + &f(w), f("read()") + &tests("read()") + &tests(w)] {
        assert!(!written(&t).is_empty(), "{t}");
    }
    // (a module of another name, and one that is no test's, are the game's own)
    for t in [tests(w).replace("mod tests", "mod made"), f("read()") + &tests(w).replace("#[cfg(test)]\n", "")] {
        assert!(!written(&t).is_empty(), "{t}");
    }
}

#[test]
fn the_game_writes_neither_folder() {
    // It may read both formats; what makes an object of one, or writes the folder, stays in
    // that folder's baker.
    let mut found = Vec::new();
    for (name, _) in GAME {
        let mut todo = vec![crates().join(name)];
        while let Some(at) = todo.pop() {
            for p in std::fs::read_dir(at).unwrap().map(|e| e.unwrap().path()) {
                if p.is_dir() {
                    todo.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let file = p.file_name().unwrap().to_str().unwrap();
                    found.extend(written(&std::fs::read_to_string(&p).unwrap()).iter().map(|w| format!("{file}: {w}")));
                }
            }
        }
    }
    assert_eq!(found, Vec::<String>::new(), "making an object of a folder, or writing one, is a baker's");
}
