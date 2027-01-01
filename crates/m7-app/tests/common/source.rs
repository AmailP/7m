//! The game's source as the tests of the code read it: without comments and without what is only
//! built for tests.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Rust source with its comments blanked, and the same with its strings and characters blanked too
/// (to count brackets in); both as long as the source.
pub fn without_comments(src: &str) -> (Vec<u8>, Vec<u8>) {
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

/// What stands before an item that is only built for tests; the last, for those of other crates too.
const MARKS: [&str; 4] = ["#[cfg(test)]", "#[test]", "#[cfg(all(test,", "#[cfg(any(test, feature"];

/// The code of a source file without its comments and what is only built for tests, and the modules
/// among that which are files of their own (`x`, or `x.rs` where the code names the file itself).
pub fn game_code(src: &str) -> (String, Vec<String>) {
    let (mut code, bare) = without_comments(src);
    let mut files = Vec::new();
    let text = String::from_utf8_lossy(&bare).into_owned();
    let mut done = 0;
    for mark in MARKS {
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
    assert_eq!(done, MARKS.iter().map(|m| text.matches(m).count()).sum::<usize>());
    (String::from_utf8(code).expect("whole characters blanked"), files)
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

/// The code of the game in these folders and files (those that exist), file by file: what is only
/// built for tests is left out, a whole file or a part of one, and comments are blanked.
pub fn game_files(from: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for path in from {
        if path.is_dir() {
            sources(path, &mut files);
        } else if path.is_file() {
            files.push(path.clone());
        }
    }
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
    read.retain(|(path, _)| !path.ancestors().any(|p| only_tests.contains(p)));
    read
}
