//! No car is named in the game's code: every car is its folder in `assets/cars`, read when the game
//! starts. This test reads the code (every crate and the web page) and the
//! folders' names and labels, and fails on any of them it finds there. Comments may name a car, and
//! tests may name the cars they are about.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Rust source with its comments blanked, and the same with its strings and characters blanked too
/// (to count brackets in); both as long as the source.
fn without_comments(src: &str) -> (Vec<u8>, Vec<u8>) {
    let s = src.as_bytes();
    let (mut code, mut bare) = (s.to_vec(), s.to_vec());
    let blank = |to: &mut [u8]| to.iter_mut().filter(|c| **c != b'\n').for_each(|c| *c = b' ');
    let at = |i: usize, what: &[u8]| s[i..].starts_with(what);
    let mut i = 0;
    while i < s.len() {
        let from = i;
        let in_a_name = i > 0 && (s[i - 1].is_ascii_alphanumeric() || s[i - 1] == b'_');
        if at(i, b"//") {
            while i < s.len() && s[i] != b'\n' {
                i += 1;
            }
            blank(&mut code[from..i]);
        } else if at(i, b"/*") {
            let mut deep = 0;
            loop {
                (deep, i) = match () {
                    () if at(i, b"/*") => (deep + 1, i + 2),
                    () if at(i, b"*/") => (deep - 1, i + 2),
                    () => (deep, i + 1),
                };
                if deep == 0 || i >= s.len() {
                    break;
                }
            }
            blank(&mut code[from..i]);
        } else if s[i] == b'r' && !in_a_name && (at(i, b"r\"") || at(i, b"r#")) {
            let hashes = s[i + 1..].iter().take_while(|c| **c == b'#').count();
            i += 1 + hashes;
            if s.get(i) != Some(&b'"') {
                continue; // (a raw name, r#type)
            }
            let end = [b"\"".as_slice(), &b"#".repeat(hashes)].concat();
            i += 1;
            while !at(i, &end) {
                i += 1;
            }
            i += end.len();
        } else if s[i] == b'"' {
            i += 1;
            while s[i] != b'"' {
                i += if s[i] == b'\\' { 2 } else { 1 };
            }
            i += 1;
        } else if s[i] == b'\'' {
            // (A character, or the start of a lifetime.)
            let width = src[i + 1..].chars().next().map_or(1, char::len_utf8);
            if s[i + 1] == b'\\' {
                i += 3;
                while s[i] != b'\'' {
                    i += 1;
                }
                i += 1;
            } else if s.get(i + 1 + width) == Some(&b'\'') {
                i += width + 2;
            } else {
                i += 1;
                continue;
            }
        } else {
            i += 1;
            continue;
        }
        blank(&mut bare[from..i]);
    }
    (code, bare)
}

/// The code of a source file without its comments and what is only built for tests, and the modules
/// among that which are files of their own (`x`, or `x.rs` where the code names the file itself).
fn game_code(src: &str) -> (String, Vec<String>) {
    let (mut code, bare) = without_comments(src);
    let mut files = Vec::new();
    let text = String::from_utf8_lossy(&bare).into_owned();
    let mut done = 0;
    for mark in ["#[cfg(test)]", "#[test]", "#[cfg(all(test,"] {
        for (from, _) in text.match_indices(mark) {
            let (mut i, mut deep) = (from + text[from..].find(']').unwrap() + 1, 0);
            let item = i;
            while i < bare.len() {
                match bare[i] {
                    b'{' | b'(' | b'[' => deep += 1,
                    b'}' | b')' | b']' if deep == 0 => break,
                    b'}' if deep == 1 => {
                        i += 1;
                        break;
                    }
                    b'}' | b')' | b']' => deep -= 1,
                    // (A field or a variant ends with a comma; a function's type may have one.)
                    b',' if deep == 0 && text[item..i].contains("fn ") => {}
                    b';' | b',' if deep == 0 => {
                        i += 1;
                        break;
                    }
                    _ => {}
                }
                i += 1;
            }
            if let Some(name) = text[item..i].trim().strip_suffix(';') {
                let name = name.split_whitespace().skip_while(|w| *w != "mod").nth(1);
                let path = src[item..i].split_once("#[path = \"").and_then(|(_, p)| p.split('"').next());
                files.extend(path.or(name).map(str::to_string));
            }
            code[from..i].iter_mut().filter(|c| **c != b'\n').for_each(|c| *c = b' ');
            done += 1;
        }
    }
    assert_eq!(done, text.matches("#[cfg(test)]").count() + text.matches("#[test]").count() + text.matches("#[cfg(all(test,").count());
    (String::from_utf8(code).expect("whole characters blanked"), files)
}

/// The words of a line, small: `CarKind::BigTruck` and `big_truck` have "big" and "truck".
fn words(line: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut before = ' ';
    for c in line.chars() {
        if !c.is_alphanumeric() || (c.is_uppercase() && before.is_lowercase()) {
            all.push(String::new());
        }
        if c.is_alphanumeric() {
            all.last_mut().unwrap().extend(c.to_lowercase());
        }
        before = c;
    }
    all.retain(|w| !w.is_empty());
    all
}

/// The names in the cars' folders: each folder's own, and the label the game shows without its
/// article.
fn names() -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for folder in std::fs::read_dir(root().join("assets/cars")).unwrap() {
        let folder = folder.unwrap().path();
        let Ok(text) = std::fs::read_to_string(folder.join("car.ron")) else {
            continue;
        };
        // (A name in two words, big-truck, is found where they stand side by side.)
        names.insert(words(&folder.file_name().unwrap().to_string_lossy()).join(" "));
        let label = text.lines().find_map(|l| l.strip_prefix("        label: \"")).expect("a label");
        let label = label.split('"').next().unwrap();
        names.insert(label.split_whitespace().last().unwrap().to_lowercase());
    }
    names
}

fn sources(folder: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(folder).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
}

/// What the map's data calls a thing beside the road, in words a car's name is one of, and the
/// crates that read the map.
const ON_THE_MAP: &str = " bus stop ";
const MAP_READERS: [&str; 2] = ["crates/m7-osm/", "crates/m7-osm-format/"];

fn found(file: &str, code: &str, names: &BTreeSet<String>) -> Vec<String> {
    let of = |(n, line): (usize, &str)| {
        let mut line_words = format!(" {} ", words(line).join(" "));
        if MAP_READERS.iter().any(|c| file.starts_with(c)) {
            line_words = line_words.replace(ON_THE_MAP, " | ");
        }
        let named = names.iter().find(|n| line_words.contains(&format!(" {n} ")))?;
        Some(format!("{file}:{}: \"{named}\" in: {}", n + 1, line.trim()))
    };
    code.lines().enumerate().filter_map(of).collect()
}

#[test]
fn no_car_is_named_in_the_games_code() {
    let names = names();
    assert!(names.len() >= 9, "the cars' folders were read: {names:?}");
    let mut files = Vec::new();
    // (Every crate, a new one too; a crate's `tests` folder is tests.)
    for a_crate in std::fs::read_dir(root().join("crates")).unwrap() {
        let a_crate = a_crate.unwrap().path();
        for folder in ["src", "examples", "benches"].map(|f| a_crate.join(f)) {
            if folder.is_dir() {
                sources(&folder, &mut files);
            }
        }
        files.extend(Some(a_crate.join("build.rs")).filter(|f| f.is_file()));
    }
    assert!(files.len() > 100, "the code was read: {} files", files.len());
    let mut read = Vec::new();
    let mut only_tests = BTreeSet::new();
    for path in files {
        let (code, tests) = game_code(&std::fs::read_to_string(&path).unwrap());
        // (`mod x;` in a/b.rs is a/b/x.rs, in a/mod.rs or a/main.rs a/x.rs.)
        let folder = match path.file_stem().unwrap().to_str().unwrap() {
            "mod" | "main" | "lib" => path.parent().unwrap().to_path_buf(),
            stem => path.with_file_name(stem),
        };
        for name in tests {
            if name.ends_with(".rs") {
                only_tests.insert(path.with_file_name(name));
                continue;
            }
            only_tests.insert(folder.join(format!("{name}.rs")));
            only_tests.insert(folder.join(&name));
        }
        read.push((path, code));
    }
    let mut wrong = Vec::new();
    for (path, code) in read {
        if !path.ancestors().any(|p| only_tests.contains(p)) {
            wrong.extend(found(&path.strip_prefix(root()).unwrap().display().to_string(), &code, &names));
        }
    }
    for file in ["web/index.html", "web/build.sh"] {
        wrong.extend(found(file, &std::fs::read_to_string(root().join(file)).unwrap(), &names));
    }
    assert!(wrong.is_empty(), "a car's name in the code (a car is its folder in assets/cars):\n{}", wrong.join("\n"));
}

/// What the test above rests on: names are seen in code and in strings, not in comments and tests.
#[test]
fn a_name_is_found_where_it_counts() {
    let names = BTreeSet::from(["zanzara", "big truck"].map(String::from));
    let src = r##"
// zanzara
fn a<'a>(x: &'a str) -> char { /* zanzara /* deep */ zanzara */ '"' }
#[cfg(test)]
mod zanzara_tests;
#[cfg(test)] #[path = "lab.rs"] mod zanzara_lab;
fn b() { f("// --car zanzara", r#"a "zanzara""#); }
#[cfg(test)]
mod tests { fn c() { CarKind::Zanzara; "}"; } }
#[cfg(test)] fn e() -> Result<(A, B), C> { CarKind::Zanzara }
fn d() { CarKind::Zanzara.x(zanzara_roof, ZANZARA_ROOF, zanzaras) }
fn g() { "big-truck"; }
fn h() { CarKind::BigTruck }
fn i() { "a truck, big" }
"##;
    let (code, files) = game_code(src);
    assert_eq!(files, ["zanzara_tests", "lab.rs"]);
    let lines: Vec<String> = found("x", &code, &names).iter().map(|f| f.split(':').nth(1).unwrap().into()).collect();
    assert_eq!(lines, ["7", "11", "12", "13"], "{code}");
    let bus = BTreeSet::from(["bus".to_string()]);
    let of = |file: &str, line: &str| found(file, line, &bus).len();
    let map = "crates/m7-osm/src/land.rs";
    assert_eq!([of(map, "BUS_STOP: u8 = 8;"), of(map, "BUS_STOP, Bus"), of("crates/m7-app/src/x.rs", "Bus.stop()")], [0, 1, 1]);
}
