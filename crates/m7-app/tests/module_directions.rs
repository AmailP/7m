//! The simulation and the bricks in memory stand below the rest of the game: they name nothing that
//! draws, shows or listens, nor the engine. This test reads the code of the modules under `below` in
//! `module_directions.ron` and compares what they name above them with the list `still_named` there,
//! which gets shorter. Comments and tests may name what they like.

use std::collections::{BTreeMap, BTreeSet};

#[path = "common/source.rs"]
mod source;
use source::{game_files, root, without_comments};

#[derive(serde::Deserialize)]
struct Directions {
    crates: BTreeSet<String>,
    below: BTreeSet<String>,
    still_named: BTreeMap<String, BTreeSet<String>>,
}

/// A thing by its module (or library) and its name there: `lamps`, `Switches`.
type Named = (String, String);

/// The libraries that count as above: the engine, and those that draw, show or listen beside it.
const ENGINE: [&str; 6] = ["bevy", "bevy_egui", "egui", "egui_plot", "hidapi", "winit"];

/// The paths of a `use` or of an expression, from after its first `::` on, each with the word it is
/// known by after it: `{a::B, c as d}` is `a::B` as `B` and `c` as `d`.
fn paths(s: &mut &str, before: &[String], out: &mut Vec<(Vec<String>, String)>) {
    let mut path = before.to_vec();
    loop {
        *s = s.trim_start();
        if let Some(rest) = s.strip_prefix('{') {
            *s = rest;
            while !s.is_empty() && !s.starts_with('}') {
                let left = s.len();
                paths(s, &path, out);
                *s = s.trim_start();
                *s = s.strip_prefix(',').unwrap_or(s).trim_start();
                if s.len() == left {
                    return; // (not a list of names)
                }
            }
            *s = s.strip_prefix('}').unwrap_or(s);
            return;
        }
        let word = word(s);
        *s = &s[word.len()..];
        if !word.is_empty() && word != "self" {
            path.push(word.to_string());
        }
        match s.trim_start().strip_prefix("::") {
            Some(rest) if !word.is_empty() => *s = rest,
            _ => break,
        }
    }
    let Some(mut name) = path.last().cloned() else {
        return;
    };
    if let Some(rest) = s.trim_start().strip_prefix("as ") {
        name = word(rest.trim_start()).to_string();
        *s = &rest.trim_start()[name.len()..];
    }
    out.push((path, name));
}

/// The name (or the `*`) that a text begins with.
fn word(s: &str) -> &str {
    let in_a_name = |c: char| c.is_alphanumeric() || c == '_';
    match s.starts_with('*') {
        true => "*",
        false => &s[..s.find(|c| !in_a_name(c)).unwrap_or(s.len())],
    }
}

/// The places where `name::` begins a path, each as the place of the name and the text after it.
fn after<'a>(code: &'a str, name: &str) -> Vec<(usize, &'a str)> {
    let begins =
        |at: usize| !code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == ':');
    let of = |(at, all): (usize, &str)| begins(at).then(|| (at, &code[at + all.len()..]));
    code.match_indices(&format!("{name}::"))
        .filter_map(of)
        .collect()
}

/// What a path names in its module: its first type or constant, else its first word.
fn thing(path: &[String]) -> Option<String> {
    let large = |w: &&String| w.starts_with(char::is_uppercase);
    path.iter().find(large).or(path.first()).cloned()
}

/// What this code names of the game's modules and of the engine, with the line it does so in.
/// `deep` is how many `super` lead from the file to the crate.
fn named(code: &str, deep: usize, modules: &BTreeSet<String>) -> Vec<(Named, usize)> {
    let mut found = Vec::new();
    let mut known: BTreeMap<String, Vec<String>> =
        ENGINE.map(|e| (e.to_string(), vec![e.to_string()])).into();
    let add = |path: &[String], at: usize, found: &mut Vec<(Named, usize)>| {
        if let Some(what) = thing(&path[1..]) {
            found.push((
                (path[0].clone(), what),
                code[..at].matches('\n').count() + 1,
            ));
        }
    };
    for root in ["crate".to_string(), vec!["super"; deep].join("::")] {
        for (at, mut text) in after(code, &root) {
            let mut all = Vec::new();
            paths(&mut text, &[], &mut all);
            for (path, name) in all {
                if modules.contains(&path[0]) {
                    // (A module brought in by its name: what is named of it stands further on.)
                    if path.len() == 1 {
                        known.insert(name, path);
                    } else {
                        add(&path, at, &mut found);
                    }
                } else if root == "crate" {
                    add(&["main".to_string(), path[0].clone()], at, &mut found);
                }
            }
        }
    }
    for (name, module) in known {
        for (at, mut text) in after(code, &name) {
            let mut all = Vec::new();
            paths(&mut text, &module, &mut all);
            all.iter().for_each(|(path, _)| add(path, at, &mut found));
        }
    }
    found
}

/// What is named and not listed, and what is listed and not named. A thing that moved from one
/// module above to another is neither: each one gone excuses one new one of its name.
fn compare(named: &BTreeSet<Named>, listed: &BTreeSet<Named>) -> (Vec<Named>, Vec<Named>) {
    let only = |a: &BTreeSet<Named>, b: &BTreeSet<Named>| -> Vec<Named> {
        let mut moved: Vec<&String> = b.difference(a).map(|n| &n.1).collect();
        let mut out = Vec::new();
        for n in a.difference(b) {
            match moved.iter().position(|m| **m == n.1) {
                Some(k) => _ = moved.swap_remove(k),
                None => out.push(n.clone()),
            }
        }
        out
    };
    (only(named, listed), only(listed, named))
}

#[test]
fn the_simulation_names_nothing_above_it() {
    let list = root().join("crates/m7-app/tests/module_directions.ron");
    let list: Directions =
        ron::from_str(&std::fs::read_to_string(list).unwrap()).expect("module_directions.ron");
    let src = root().join("crates/m7-app/src");
    let files: Vec<(String, usize, String, String)> = game_files(&[src.clone()])
        .into_iter()
        .map(|(path, code)| {
            let inside = path.strip_prefix(&src).unwrap();
            let module = inside
                .iter()
                .next()
                .unwrap()
                .to_str()
                .unwrap()
                .trim_end_matches(".rs")
                .to_string();
            let code =
                String::from_utf8(without_comments(&code).1).expect("whole characters blanked");
            // (`cars/mod.rs` is the module `cars`, as `cars.rs` would be)
            let deep = inside.iter().count() - usize::from(inside.ends_with("mod.rs"));
            (module, deep, inside.display().to_string(), code)
        })
        .collect();
    let mut modules: BTreeSet<String> = files.iter().map(|f| f.0.clone()).collect();
    assert!(
        modules.len() > 100,
        "the code was read: {} modules",
        modules.len()
    );
    let both: Vec<&String> = list.crates.intersection(&modules).collect();
    assert!(both.is_empty(), "under `crates`, and modules of the game: {both:?}");
    modules.extend(list.crates.iter().cloned());

    let mut places: BTreeMap<Named, BTreeSet<String>> = BTreeMap::new();
    for (_, deep, file, code) in files.iter().filter(|f| list.below.contains(&f.0)) {
        for (what, line) in named(code, *deep, &modules) {
            if !list.below.contains(&what.0) && !list.crates.contains(&what.0) {
                places
                    .entry(what)
                    .or_default()
                    .insert(format!("src/{file}:{line}"));
            }
        }
    }
    let listed = list
        .still_named
        .iter()
        .flat_map(|(m, all)| all.iter().map(|n| (m.clone(), n.clone())))
        .collect();
    let (new, gone) = compare(&places.keys().cloned().collect(), &listed);
    let mut say = String::new();
    if !new.is_empty() {
        say += "\nThe simulation and the bricks in memory name nothing that draws, shows or listens, nor the engine\n\
                (docs/architecture.md, \"Components of the game\"). These names are new:\n";
        for what in &new {
            let at = places[what].iter().cloned().collect::<Vec<_>>().join(", ");
            say += &format!("    {}::{}  in {at}\n", what.0, what.1);
        }
        say += "What to do, the first that fits:\n\
                - Hand the value in as plain data, or let the module above ask the simulation for it.\n\
                - Move the thing to a module of the simulation, if nothing in it draws, shows or listens.\n\
                - Its module is new or has a new name, and is part of the simulation: write it under `below` in\n  \
                  crates/m7-app/tests/module_directions.ron.\n\
                - It is an old one under a new name: change the name under `still_named` in the same file.\n\
                The list `still_named` there is what is left from before; it gets shorter.\n";
    }
    if !gone.is_empty() {
        say += "\nWell done: the simulation names these no more. Take them off `still_named` in\n\
                crates/m7-app/tests/module_directions.ron, and the test passes:\n";
        gone.iter()
            .for_each(|(module, name)| say += &format!("    \"{module}\": \"{name}\"\n"));
    }
    let missing: Vec<&String> = list.below.difference(&modules).collect();
    if !missing.is_empty() {
        say += &format!(
            "\nNo module has these names any more. Write the new name, or take the line out, under `below` in\n\
             crates/m7-app/tests/module_directions.ron: {missing:?}\n"
        );
    }
    assert!(say.is_empty(), "{say}");
}

/// What the test above rests on: a name is seen however it is written.
#[test]
fn a_name_is_seen_in_every_form() {
    let modules = ["lamps", "hud", "sim"].map(String::from).into();
    let of = |code: &str, deep: usize| -> Vec<String> {
        named(code, deep, &modules)
            .into_iter()
            .map(|((m, n), line)| format!("{line} {m}::{n}"))
            .collect()
    };
    let code = "use crate::{\n    hud::{self, note as say},\n    lamps as lights, SimRes};\nuse bevy::prelude::{Res, *};\n\
                fn a(l: lights::Switches) { hud::shift::<u8>(); crate::lamps::Switches::On; bevy::log::warn!(\"\") }\n\
                fn b() { chud::x(); m7_scene::hud::x(); self::hud::x(); warn(hud) }";
    let mut seen = of(code, 1);
    seen.sort();
    assert_eq!(
        seen,
        [
            "1 hud::note",
            "1 main::SimRes",
            "2 hud::note",
            "4 bevy::Res",
            "4 bevy::prelude",
            "5 bevy::log",
            "5 hud::shift",
            "5 lamps::Switches",
            "5 lamps::Switches"
        ]
    );
    assert_eq!(of("\nuse super::hud::note;", 1), ["2 hud::note"]);
    assert_eq!(of("use super::hud::note;", 2), [""; 0]);
    assert_eq!(of("use super::super::hud::note;", 2), ["1 hud::note"]);

    let set = |all: &[(&str, &str)]| {
        all.iter()
            .map(|(m, n)| (m.to_string(), n.to_string()))
            .collect()
    };
    let (new, gone) = compare(
        &set(&[("hud", "a"), ("lamps", "b"), ("sim", "b")]),
        &set(&[("hud", "b"), ("hud", "c")]),
    );
    assert_eq!(
        (new, gone),
        (
            vec![("hud".into(), "a".into()), ("sim".into(), "b".into())],
            vec![("hud".into(), "c".into())]
        )
    );
}
