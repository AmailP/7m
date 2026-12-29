//! No place is known to a program by its name. What the game, the join and the two bakers say of
//! one place comes from data: the bricks, the files of starts, the challenge files, the bakers' rule
//! files. This reads the names those have and looks for them in the texts of the running code.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A name as it is compared: small letters, no accents, one space between two words.
fn plain(t: &str) -> String {
    let letter = |c: char| match c {
        'à' | 'á' => 'a',
        'è' | 'é' => 'e',
        'ì' | 'í' => 'i',
        'ò' | 'ó' => 'o',
        'ù' | 'ú' => 'u',
        c if c.is_alphanumeric() => c,
        _ => ' ',
    };
    let t: String = t.to_lowercase().chars().map(letter).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every text under the keys `name` and `note` of a file of ours, at any depth.
fn texts_under_keys(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Object(m) => {
            for (k, v) in m {
                if let (true, Some(t)) = (["name", "note"].contains(&k.as_str()), v.as_str()) {
                    out.push(t.into());
                }
                texts_under_keys(v, out);
            }
        }
        serde_json::Value::Array(v) => v.iter().for_each(|v| texts_under_keys(v, out)),
        _ => {}
    }
}

/// What we call the regions the bricks are baked for: no file of the data holds these as names.
const REGIONS: [&str; 3] = ["Busa", "Tusa", "Etna"];

/// The names of the places the data knows, the regions', and of the ones in the bricks of `M7_WORLD` where it is set.
fn names() -> BTreeSet<String> {
    let json = |p: &Path| -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap() };
    let mut found: Vec<String> = Vec::new();
    let mut whole = |v: &serde_json::Value| texts_under_keys(v, &mut found);
    for p in std::fs::read_dir(root().join("assets/metadata/starts")).unwrap() {
        whole(&json(&p.unwrap().path())["starts"]);
    }
    // A race on the roads is a file of its own beside the list, which has the lot's challenges alone:
    // those stand on ground the game builds, and are named by it.
    let challenges = root().join("assets/challenges");
    let list = json(&challenges.join("list.json"));
    let of_the_lot: Vec<&str> = list["challenges"].as_array().unwrap().iter().map(|c| c["file"].as_str().unwrap()).collect();
    let mut races = 0;
    for p in std::fs::read_dir(&challenges).unwrap().map(|e| e.unwrap()) {
        let name = p.file_name().into_string().unwrap();
        if name.ends_with(".json") && name != "list.json" && !of_the_lot.contains(&&*name) {
            whole(&json(&p.path()));
            races += 1;
        }
    }
    assert!(races >= 2, "{races} races");
    if std::env::var_os("M7_WORLD").is_some() {
        let set = crate::world_fetch::home().expect("M7_WORLD: a set of bricks");
        found.extend(crate::scene::listed(&set).expect("its places").into_iter().map(|p| p.name));
    }
    // The rule files say in a sentence what a rule is about: each word of it that begins with a capital.
    let mut said = Vec::new();
    texts_under_keys(&json(&root().join("packaging/inputs/osm-edits.json")), &mut said);
    let open = std::fs::read_to_string(root().join("packaging/inputs/open-rules.ron")).unwrap();
    said.extend(open.lines().filter_map(|l| Some(l.trim().strip_prefix("label: \"")?.to_string())));
    found.extend(said.iter().flat_map(|t| t.split(|c: char| !c.is_alphanumeric())).map(String::from));
    found.extend(REGIONS.map(String::from));
    // (a leg is "the climb": no name. Three letters are no name to look for)
    found.iter().filter(|n| n.starts_with(char::is_uppercase)).map(|n| plain(n)).filter(|n| n.len() > 3).collect()
}

/// The texts of a source outside its comments, each with its line.
fn texts(t: &str) -> Vec<(usize, String)> {
    let c: Vec<char> = t.chars().collect();
    let (mut i, mut line, mut out) = (0, 1, Vec::new());
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    while i < c.len() {
        let from = line;
        match (at(i), at(i + 1)) {
            ('/', '/') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            // (a quote or a backslash as a letter)
            ('\'', '\\') => i += 3,
            ('\'', '"') => i += 2,
            ('r', '"' | '#') if i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_') => {
                let marks = c[i + 1..].iter().take_while(|c| **c == '#').count();
                if at(i + 1 + marks) == '"' {
                    let mut s = String::new();
                    i += marks + 2;
                    while !(at(i) == '"' && (1..=marks).all(|k| at(i + k) == '#')) {
                        line += usize::from(c[i] == '\n');
                        s.push(c[i]);
                        i += 1;
                    }
                    i += marks;
                    out.push((from, s));
                }
            }
            ('"', _) => {
                let mut s = String::new();
                i += 1;
                while at(i) != '"' {
                    if c[i] == '\\' {
                        i += 1;
                        // (`\n` ends a word; a line that goes on does not)
                        s.push(if "nrt".contains(at(i)) { ' ' } else { at(i) });
                    } else {
                        s.push(c[i]);
                    }
                    line += usize::from(c[i] == '\n');
                    i += 1;
                }
                out.push((from, s));
            }
            ('\n', _) => line += 1,
            _ => {}
        }
        i += 1;
    }
    out
}

/// A source with each item that is there for the tests alone made empty, line for line, and the names of the
/// files taken in for them.
fn running(t: &str) -> (String, Vec<String>) {
    let (mut out, mut files) = (String::new(), Vec::new());
    let mut lines = t.lines();
    while let Some(l) = lines.next() {
        if !l.trim_start().starts_with("#[cfg(test)]") && l.trim() != "#[test]" {
            out += l;
            out.push('\n');
            continue;
        }
        out.push('\n');
        let margin = &l[..l.len() - l.trim_start().len()];
        for l in lines.by_ref() {
            out.push('\n');
            if let Some(m) = l.trim().strip_prefix("mod ").and_then(|m| m.strip_suffix(';')) {
                files.push(m.to_string());
            }
            // (its end: a line at its own margin that closes it, or a whole item in one)
            let own = l.strip_prefix(margin).is_some_and(|r| !r.starts_with(char::is_whitespace));
            let attribute = l.trim_start().starts_with("#[") || l.trim_start().starts_with("//");
            if own && !attribute && (l.ends_with('}') || l.ends_with(';') || l.ends_with(',')) {
                break;
            }
        }
    }
    (out, files)
}

/// The sources below `at`.
fn sources(at: &Path, out: &mut Vec<PathBuf>) {
    for p in std::fs::read_dir(at).unwrap().map(|e| e.unwrap().path()) {
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// The name a text has as words of its own.
fn named<'a>(text: &str, names: &'a BTreeSet<String>) -> Option<&'a String> {
    let t = format!(" {} ", plain(text));
    names.iter().find(|n| t.contains(&format!(" {n} ")))
}

#[test]
fn no_place_is_named_in_the_running_code() {
    let names = names();
    assert!(names.len() > 10, "{names:?}");
    let (mut all, mut for_tests) = (Vec::new(), BTreeSet::new());
    for k in std::fs::read_dir(root().join("crates")).unwrap().map(|e| e.unwrap().path().join("src")) {
        sources(&k, &mut all);
    }
    let read: Vec<(PathBuf, String)> = all
        .into_iter()
        .map(|p| {
            let (t, files) = running(&std::fs::read_to_string(&p).unwrap());
            for_tests.extend(files.iter().flat_map(|f| [p.with_file_name(format!("{f}.rs")), p.with_extension("").join(format!("{f}.rs"))]));
            (p, t)
        })
        .collect();
    let mut found = Vec::new();
    for (p, t) in read.iter().filter(|(p, _)| !for_tests.contains(p)) {
        for (line, text) in texts(t) {
            if let Some(n) = named(&text, &names) {
                found.push(format!("{}:{line}: {n}: {text}", p.strip_prefix(root().join("crates")).unwrap().display()));
            }
        }
    }
    assert!(read.len() > 150 && for_tests.len() > 10, "{} sources, {} for the tests", read.len(), for_tests.len());
    // What this looks for, and what it leaves out.
    let of = |t: &str| texts(&running(t).0).iter().filter_map(|(l, t)| Some((*l, named(t, &names)?.clone()))).collect::<Vec<_>>();
    assert_eq!(of("fn f() {\n    g('\"', \"at Cefalù, 5 km\");\n}\n"), [(2, "cefalu".to_string())]);
    assert_eq!(of("const A: &str = r#\"{\"name\": \"CEFALU\"}\"#;\n"), [(1, "cefalu".to_string())]);
    assert_eq!(of("// \"Cefalù\"\nlet a = \"Cefalùs\"; // \"Cefalù\"\n#[cfg(test)]\nmod tests {\n    const A: &str = \"Cefalù\";\n}\n"), []);
    assert!(found.is_empty(), "{} of them:\n{}", found.len(), found.join("\n"));
}
