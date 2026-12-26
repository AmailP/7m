//! What a browser refuses: a thread started or put to sleep, the standard library's clocks
//! read (`std::time::Instant` and `SystemTime`), the process's number and the folder for
//! temporary files, each a panic there. Such a line compiles for
//! `wasm32` without a word and stops the page at its start, so this reads the source as the
//! browser build has it (tests and items kept out of that build left aside) and asks for a
//! reason beside every one, in `NEVER_REACHED`.

use std::path::{Path, PathBuf};

/// The functions with such a line that no run in the browser enters: file, function (`*`:
/// the whole file) and why. A function the browser does run is not named here, whatever
/// branch the line is on: it takes the time from `bevy::platform::time::Instant`.
const NEVER_REACHED: &[(&str, &str, &str)] = &[
    ("m7-app/cars/bus/selftest.rs", "cases", SELFTEST),
    ("m7-app/cars/piera/selftest.rs", "cases", SELFTEST),
    ("m7-app/cars/peperina/selftest.rs", "cases", SELFTEST),
    ("m7-app/cars/camoscio/selftest.rs", "cases", SELFTEST),
    ("m7-app/cars/paciosa/selftest.rs", "cases", SELFTEST),
    ("m7-app/selftest.rs", "run", SELFTEST),
    ("m7-app/selftest.rs", "scratch_home", SELFTEST),
    ("m7-app/control.rs", "start_server_on", CONTROL),
    ("m7-app/control_web.rs", "new_key", CONTROL),
    ("m7-app/control_web.rs", "serve", CONTROL),
    (
        "m7-app/ffb/writer.rs",
        "start",
        "only with the force feedback on, which `main` leaves off there (`FfbPlugin::enabled`)",
    ),
    ("m7-app/globe_ahead.rs", "begin", AHEAD),
    ("m7-app/globe_top.rs", "*", TOP),
    ("m7-app/world_fetch.rs", "*", DOWNLOAD),
    ("m7-app/world_store.rs", "open_round", WORLD),
    ("m7-app/world_store.rs", "pump_round", WORLD),
    ("m7-app/world_store.rs", "read_round", WORLD),
    ("m7-app/world_view.rs", "start", WORLD),
    ("m7-app/world_bricks.rs", "bake_road_with", TOOL),
    ("m7-scene/ascgrid.rs", "*", BAKER),
    ("m7-scene/bake/mod.rs", "bake_with_options", BAKER),
    ("m7-scene/bake/ground.rs", "par_map", BAKER),
    ("m7-scene/bake/ocache.rs", "today", BAKER),
    ("m7-scene/bake/panorama.rs", "build", BAKER),
    ("m7-scene/mosaic.rs", "reconstruct", BAKER),
    ("m7-scene/utmdem.rs", "resample", BAKER),
];

const WORLD: &str =
    "only with a world open: a browser has no folder of bricks and no download yet (`world_fetch::net`)";
const AHEAD: &str =
    "only for a place chosen on the globe that can be driven to: with no bricks listed `globe::can_drive_to` refuses the click first";
const DOWNLOAD: &str = "only after a download, which a browser has not yet (`world_fetch::net`), or a file of its cache";
const TOP: &str = "only with pictures from above in a folder of bricks, or the tool that makes them";
const CONTROL: &str = "only with --control, which the page does not pass on (`web::OPTIONS`)";
const SELFTEST: &str = "only with --selftest, which the page does not pass on (`web::OPTIONS`)";
const TOOL: &str =
    "a tool's option (--bake-world and the like), which the page does not pass on (`web::OPTIONS`)";
const BAKER: &str = "the baker's (`m7-bake`), not the game's";

/// The lines of `text` that the browser build has: without the items under `#[cfg(test)]`
/// and `#[cfg(not(... "wasm32" ...))]`. An item ends where the source's layout ends it: a
/// closing brace, or a line ending in `;` or `,`, no deeper than its first line.
fn browser_lines(text: &str) -> Vec<(usize, &str)> {
    let deep = |l: &str| l.len() - l.trim_start().len();
    let mut out = Vec::new();
    let mut lines = text.lines().enumerate().peekable();
    while let Some((n, l)) = lines.next() {
        let t = l.trim_start();
        if t.starts_with("//") {
            continue;
        }
        let left_out = t.starts_with("#[cfg(test)]")
            || t.starts_with("#[cfg(all(test")
            || ((t.starts_with("#[cfg(not(") || t.starts_with("#[cfg(all(not("))
                && t.contains("\"wasm32\""));
        if !left_out {
            out.push((n + 1, l));
            continue;
        }
        let at = deep(l);
        for (_, l) in lines.by_ref() {
            let t = l.split(" //").next().unwrap_or(l).trim();
            if t.is_empty() || t.starts_with("#[") || t.starts_with("//") || deep(l) > at {
                continue;
            }
            if t.ends_with('}') || t.ends_with("};") || t.ends_with(';') || t.ends_with(',') {
                break;
            }
        }
    }
    out
}

/// The name of the function `line` begins, if it does.
fn function(line: &str) -> Option<&str> {
    let (before, after) = line.split_once("fn ")?;
    let words = [
        "pub",
        "pub(crate)",
        "pub(super)",
        "const",
        "unsafe",
        "async",
    ];
    if !before.split_whitespace().all(|w| words.contains(&w)) {
        return None;
    }
    after
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .next()
        .filter(|n| !n.is_empty())
}

/// Every refused call in a source text: line, function, the line itself.
fn refused(text: &str) -> Vec<(usize, String, String)> {
    let lines = browser_lines(text);
    // (`Instant` alone is the standard one only where the file brings that one in; the
    // game's own, `bevy::platform::time::Instant`, works in a browser)
    let code: String = lines
        .iter()
        .map(|(_, l)| l.split("//").next().unwrap_or(l))
        .collect::<Vec<_>>()
        .join(" ");
    let std_clock = code
        .split("use std::")
        .skip(1)
        .map(|u| u.split(';').next().unwrap_or(u))
        .any(|u| u.contains("time") && u.contains("Instant"));
    // (without the parenthesis: also handed on as a function, `get_or_init(Instant::now)`)
    let mut calls = vec![
        "thread::spawn",
        "thread::scope",
        "thread::Builder",
        "thread::sleep",
        "std::time::Instant::now",
        "SystemTime::now",
        "process::id",
        "env::temp_dir",
    ];
    if std_clock {
        calls.push("Instant::now");
    }
    let mut inside = String::new();
    let mut out = Vec::new();
    for &(n, l) in &lines {
        if let Some(f) = function(l) {
            inside = f.to_string();
        }
        // (a thread function brought in by name would pass unseen)
        let by_name = l.trim_start().starts_with("use std::thread::")
            && ["spawn", "scope", "Builder", "sleep"]
                .iter()
                .any(|w| l.contains(w));
        let code = l.split(" // ").next().unwrap_or(l);
        if by_name || calls.iter().any(|c| code.contains(c)) {
            out.push((n, inside.clone(), l.trim().to_string()));
        }
    }
    out
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            // (`bin`: programs of their own; the web build is the game's alone)
            if p.file_name().is_some_and(|n| n != "bin") {
                sources(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// The files (or folders) of the modules a crate's root keeps out of the browser build.
fn kept_out(root: &str) -> Vec<String> {
    let has: Vec<usize> = browser_lines(root).iter().map(|l| l.0).collect();
    let name = |l: &str| {
        Some(
            l.trim()
                .strip_prefix("pub ")
                .unwrap_or(l.trim())
                .strip_prefix("mod ")?
                .strip_suffix(';')?
                .to_string(),
        )
    };
    root.lines()
        .enumerate()
        .filter(|(n, _)| !has.contains(&(n + 1)))
        .filter_map(|(_, l)| name(l))
        .collect()
}

#[test]
fn nothing_the_browser_refuses_is_reached_there() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut wrong = Vec::new();
    let mut used = vec![false; NEVER_REACHED.len()];
    for (name, root) in [
        ("m7-app", "main.rs"),
        ("m7-scene", "lib.rs"),
        ("m7-physics", "lib.rs"),
    ] {
        let src = crates.join(name).join("src");
        let out = kept_out(&std::fs::read_to_string(src.join(root)).unwrap());
        let mut files = Vec::new();
        sources(&src, &mut files);
        files.sort();
        for f in files {
            let rel = f
                .strip_prefix(&src)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let top = rel.split('/').next().unwrap().trim_end_matches(".rs");
            // (`..._tests.rs`: brought in under `cfg(test)`, from other files than the root too)
            if out.iter().any(|m| m == top) || rel.ends_with("_tests.rs") {
                continue;
            }
            let rel = format!("{name}/{rel}");
            for (n, inside, line) in refused(&std::fs::read_to_string(&f).unwrap()) {
                match NEVER_REACHED
                    .iter()
                    .position(|r| r.0 == rel && (r.1 == inside || r.1 == "*"))
                {
                    Some(i) => used[i] = true,
                    None => wrong.push(format!("{rel}:{n} in {inside}: {line}")),
                }
            }
        }
    }
    let stale: Vec<_> = NEVER_REACHED
        .iter()
        .zip(&used)
        .filter(|u| !u.1)
        .map(|(r, _)| format!("{} {}", r.0, r.1))
        .collect();
    assert!(
        wrong.is_empty() && stale.is_empty(),
        "a browser stops at these lines. Start the thread only where a run in the browser does not come \
         (or keep the item out of that build with #[cfg(not(target_arch = \"wasm32\"))]), and take the time from \
         bevy::platform::time::Instant; then name the function in NEVER_REACHED with its reason:\n{}\n\
         in NEVER_REACHED with no such line any more:\n{}",
        wrong.join("\n"),
        stale.join("\n")
    );
}

#[test]
fn a_refused_line_is_seen_and_a_kept_out_one_is_not() {
    let seen = |t: &str| {
        refused(t)
            .into_iter()
            .map(|r| (r.0, r.1))
            .collect::<Vec<_>>()
    };
    let start = "impl Default for View {\n    fn default() -> Self {\n        std::thread::spawn(move || loop {});\n    }\n}\n";
    assert_eq!(seen(start), [(3, "default".to_string())]);
    assert_eq!(seen(&format!("#[cfg(test)]\nmod tests {{\n    fn a() {{\n        std::thread::spawn(f);\n    }}\n}}\n{start}")), [(9, "default".to_string())]);
    let gated = "fn new() {\n    #[cfg(not(target_arch = \"wasm32\"))]\n    for _ in 0..3 {\n        std::thread::Builder::new();\n    }\n    std::time::Instant::now();\n}\n";
    assert_eq!(seen(gated), [(6, "new".to_string())]);
    assert!(
        seen("use bevy::platform::time::Instant;\nfn a() {\n    Instant::now();\n}\n").is_empty()
    );
    assert_eq!(
        seen("use std::time::Instant;\nfn a() {\n    Instant::now();\n}\n").len(),
        1
    );
    assert_eq!(seen("use std::{sync::Arc, time::{\n    Duration, Instant,\n}};\nfn a() {\n    T0.get_or_init(Instant::now);\n}\n"), [(5, "a".to_string())]);
    assert_eq!(seen("use std::thread::spawn;\n").len(), 1);
    assert_eq!(
        seen("#[cfg(test)]\nconst A: f64 = 1.0; // [m]\nfn a() {\n    std::thread::sleep(d);\n}\n"),
        [(4, "a".to_string())]
    );
}
