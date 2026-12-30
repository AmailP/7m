//! No car is named in the game's code: every car is its folder in `assets/cars`, read when the game
//! starts. This test reads the code (every crate and the web page) and the
//! folders' names and labels, and fails on any of them it finds there. Comments may name a car, and
//! tests may name the cars they are about.

use std::collections::BTreeSet;

#[path = "common/source.rs"]
mod source;
use source::{game_code, game_files, root};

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
    let mut folders = Vec::new();
    // (Every crate, a new one too; a crate's `tests` folder is tests.)
    for a_crate in std::fs::read_dir(root().join("crates")).unwrap() {
        let a_crate = a_crate.unwrap().path();
        folders.extend(["src", "examples", "benches", "build.rs"].map(|f| a_crate.join(f)));
    }
    let code = game_files(&folders);
    assert!(code.len() > 100, "the code was read: {} files", code.len());
    let mut wrong = Vec::new();
    for (path, code) in code {
        wrong.extend(found(&path.strip_prefix(root()).unwrap().display().to_string(), &code, &names));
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
