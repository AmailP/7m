//! The rules that keep the controls apart from the cars and the devices apart from each
//! other, each held by a search of the sources: the game's, those of the controls' crate
//! (`controls/...` here) and of the files' (`files/...`). A failure names every offending file
//! and line. What the controls' crate cannot name at all, the game's cars, its simulation and
//! its devices, the compiler holds.

use std::path::{Path, PathBuf};

/// This file: it names what it looks for.
const SELF: &str = "controls_rules.rs";

/// A source file: its path (`file`), and its lines without their comments.
struct Source {
    path: String,
    lines: Vec<String>,
}

/// The crates below the game whose sources are read with its own, by the folder that stands for
/// each in a path here.
const BELOW: [(&str, &str); 2] = [("controls", "m7-controls"), ("files", "m7-files")];

/// Where the path of a source (or a folder of them) is on the disk: under the game's `src/`, or
/// under that of a crate below.
fn file(path: &str) -> PathBuf {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let (first, rest) = path.split_once('/').unwrap_or((path, ""));
    match BELOW.iter().find(|b| b.0 == first) {
        Some((_, name)) => crates.join(name).join("src").join(rest),
        None => crates.join("m7-app/src").join(path),
    }
}

fn read(path: &str) -> Source {
    let text = std::fs::read_to_string(file(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    Source {
        path: path.to_string(),
        lines: text.lines().map(|l| code(l).to_string()).collect(),
    }
}

/// A line without its comment: from the first `//` outside a string.
fn code(line: &str) -> &str {
    let b = line.as_bytes();
    let (mut i, mut quoted) = (0, false);
    while i < b.len() {
        match b[i] {
            // (The next character is part of an escape.)
            b'\\' => i += 1,
            // (Not the character '"'.)
            b'"' if quoted || i == 0 || b[i - 1] != b'\'' => quoted = !quoted,
            b'/' if !quoted && b.get(i + 1) == Some(&b'/') => return line[..i].trim_end(),
            _ => {}
        }
        i += 1;
    }
    line.trim_end()
}

#[test]
fn a_comment_ends_the_code_but_not_in_a_string() {
    assert_eq!(code("let a = 1; // crate::cars"), "let a = 1;");
    assert_eq!(code("/// crate::cars"), "");
    let url = r#"get("http://host/", b); // why"#;
    assert_eq!(code(url), r#"get("http://host/", b);"#);
    let quote = r#"say("a \" // b"); // why"#;
    assert_eq!(code(quote), r#"say("a \" // b");"#);
    assert_eq!(code(r#"c == '"' // why"#), r#"c == '"'"#);
}

/// Every Rust file under the folder `dir` ("": all of the game's and of the crates below), this
/// one apart.
fn sources(dir: &str) -> Vec<Source> {
    let mut found = Vec::new();
    let mut dirs = vec![dir.to_string()];
    if dir.is_empty() {
        dirs.extend(BELOW.map(|b| b.0.to_string()));
    }
    while let Some(d) = dirs.pop() {
        let on_disk = file(&d);
        for e in std::fs::read_dir(&on_disk).unwrap_or_else(|e| panic!("{}: {e}", on_disk.display())) {
            let e = e.expect("a folder entry");
            let name = e.file_name().to_string_lossy().into_owned();
            let path = if d.is_empty() { name } else { format!("{d}/{name}") };
            if e.path().is_dir() {
                dirs.push(path);
            } else if path.ends_with(".rs") && path != SELF {
                found.push(read(&path));
            }
        }
    }
    assert!(!found.is_empty(), "no sources in {dir}");
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// The words (names) of a line of code.
fn words(line: &str) -> impl Iterator<Item = &str> {
    line.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
}

/// "file:line: text" of every line `bad` holds for.
fn places<'a>(
    files: impl IntoIterator<Item = &'a Source>,
    bad: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut out = Vec::new();
    for f in files {
        for (i, l) in f.lines.iter().enumerate() {
            if bad(l) {
                out.push(format!("{}:{}: {}", f.path, i + 1, l.trim()));
            }
        }
    }
    out
}

/// What the shaping needs of a car comes as numbers (`CarSide`): no file of the controls
/// names the physics' car or its parameters. (The physics' `Controls`, what a controller gives,
/// is theirs to name. The game's cars and its simulation are out of their crate's reach.)
#[test]
fn nothing_under_controls_knows_a_car() {
    let found = places(&sources("controls"), |l| {
        let listed = l.contains("m7_physics::{") && words(l).any(|w| w == "Car");
        listed || l.contains("m7_physics::Car") || words(l).any(|w| ["CarParams", "CarFile"].contains(&w))
    });
    assert!(found.is_empty(), "{found:#?}");
}

/// The kinds of device, a shaping file each.
const KINDS: [&str; 3] = ["keyboard", "gamepad", "wheel"];

/// A kind's shaping without its tests.
fn kind(name: &str) -> Source {
    let mut f = read(&format!("controls/shaping/{name}.rs"));
    without_tests(&mut f);
    f
}

/// Blanks the test modules written in a file, each from its first line to the brace that closes it at the start of a
/// line; what stands below one is the game's code again. (A test module in a file of its own, or a name for tests alone, is
/// one line, and stays.)
fn without_tests(f: &mut Source) {
    let mut from = 1;
    while let Some(n) = (from..f.lines.len()).find(|n| {
        let module = f.lines[*n].trim_start_matches("pub(crate) ");
        f.lines[n - 1] == "#[cfg(test)]" && module.starts_with("mod ") && module.ends_with('{')
    }) {
        let last = (n..f.lines.len()).find(|m| f.lines[*m] == "}");
        from = last.unwrap_or(f.lines.len() - 1) + 1;
        f.lines[n - 1..from].iter_mut().for_each(String::clear);
    }
}

#[test]
fn a_files_tests_are_its_modules_with_a_body() {
    let lines = [
        "#[cfg(test)]",
        "mod rules;",
        "#[cfg(test)]",
        "use a::b;",
        "fn game() {}",
        "#[cfg(test)]",
        "pub(crate) mod count {",
        "    fn a() {}",
        "}",
        "fn more_of_the_game() {}",
        "#[cfg(test)]",
        "mod tests {",
        "}",
    ];
    let mut f = Source {
        path: String::new(),
        lines: lines.map(String::from).to_vec(),
    };
    without_tests(&mut f);
    let mut left = lines;
    left[5..9].fill("");
    left[10..].fill("");
    assert_eq!(f.lines, left);
    let mut controls = read("controls/lib.rs");
    let whole = controls.lines.clone();
    without_tests(&mut controls);
    assert_eq!(controls.lines, whole, "it has no tests of its own");
}

/// The names a file offers at its top level, to the crate or beyond.
fn offered(f: &Source) -> Vec<String> {
    const ITEMS: [&str; 7] = [
        "fn ",
        "const fn ",
        "const ",
        "static ",
        "struct ",
        "enum ",
        "type ",
    ];
    let name = |l: &String| -> Option<String> {
        let item = l
            .strip_prefix("pub(crate) ")
            .or_else(|| l.strip_prefix("pub "))?;
        ITEMS
            .iter()
            .find_map(|p| words(item.strip_prefix(p)?).next().map(str::to_string))
    };
    f.lines.iter().filter_map(name).collect()
}

/// A change to one kind of device leaves the others alone: outside its tests no kind
/// imports another's file, nor a name of its by way of the parent module, which offers them
/// all. (Figures two kinds have in common today, as the
/// handbrake's, are written in each one's file.)
#[test]
fn a_kind_imports_no_other_kind() {
    for name in KINDS {
        let file = kind(name);
        let others = KINDS.into_iter().filter(|k| *k != name);
        let theirs: Vec<String> = others
            .flat_map(|k| {
                let mut names = offered(&kind(k));
                assert!(!names.is_empty(), "{k}.rs offers nothing");
                names.push(k.to_string());
                names
            })
            .collect();
        // The names after a `use` or a path through a module (`super::x`, `keyboard::x`); a
        // `use` may run over several lines.
        let mut in_use = false;
        let mut found = Vec::new();
        for (i, l) in file.lines.iter().enumerate() {
            in_use |= l.trim_start().starts_with("use ");
            let foreign = |w: &str| theirs.iter().any(|t| t == w);
            let by_path = l
                .split("::")
                .skip(1)
                .filter_map(|s| words(s).next())
                .any(foreign);
            let through = KINDS
                .iter()
                .any(|k| *k != name && l.contains(&format!("{k}::")));
            // (`super::*` would bring in every kind's names.)
            let all = in_use && l.contains("super::*");
            if by_path || through || all || (in_use && words(l).any(foreign)) {
                found.push(format!("{}:{}: {}", file.path, i + 1, l.trim()));
            }
            if l.contains(';') {
                in_use = false;
            }
        }
        assert!(found.is_empty(), "{found:#?}");
    }
}

/// The traction aid is a layer over the throttle (`traction.rs`): the pedals take a limit,
/// a number, and do not name whose it is. The keys' pedals are in the keyboard's file.
#[test]
fn the_pedals_do_not_name_the_traction_aid() {
    const AID: [&str; 6] = [
        "traction",
        "throttle_cap",
        "AidSettings",
        "TractionSettings",
        "Aids",
        "rear_slip",
    ];
    let pedals = [kind("keyboard")];
    assert!(
        pedals[0].lines.iter().any(|l| l.contains("fn key_pedals(")),
        "the keys' pedals are elsewhere"
    );
    let found = places(&pedals, |l| words(l).any(|w| AID.contains(&w)));
    assert!(found.is_empty(), "{found:#?}");
}

/// The traction aid's figures are the player's (`assets/controls/aids.json`), not a device's:
/// no kind reads them, in its code or in its settings. (The stick asks whether the player's
/// aids are on, `Aids`, which its own aid follows.)
#[test]
fn no_kind_has_the_traction_aids_figures() {
    const FIGURES: [&str; 4] = [
        "AidSettings",
        "TractionSettings",
        "throttle_cap",
        "rear_slip",
    ];
    let found = places(&KINDS.map(kind), |l| {
        words(l).any(|w| FIGURES.contains(&w)) || l.contains("traction::")
    });
    assert!(found.is_empty(), "{found:#?}");
}

/// The shaping is given its figures as arguments: outside its tests nothing in it asks which
/// settings are in use, nor takes the game's own by itself.
#[test]
fn the_shaping_is_given_its_figures() {
    let mut files = sources("controls/shaping");
    for f in &mut files {
        without_tests(f);
    }
    let found = places(&files, |l| {
        let asks = ["settings()", "load_player", "built_in()", "fixture()"];
        !l.contains("fn built_in()") && asks.iter().any(|a| l.contains(a))
    });
    assert!(found.is_empty(), "{found:#?}");
}

/// The self-test and the tests' scripted drivers drive on the frozen figures
/// (`Settings::fixture`), never on the game's or the player's: what they print and assert does
/// not move when a figure is tuned. (`Sim::new`, the tests' own, is on the frozen ones too.)
#[test]
fn the_scripted_drivers_are_on_the_frozen_figures() {
    // (`read` fails on a file that is not there.)
    const DRIVERS: [&str; 9] = [
        "selftest.rs",
        "course_tests.rs",
        "loop_tests.rs",
        "training.rs",
        "road_eval.rs",
        "road_course_tests.rs",
        "setts_drive_tests.rs",
        "model_car.rs",
        "controls_parity.rs",
    ];
    let mut files: Vec<Source> = DRIVERS.map(read).into();
    let cars = sources("cars").into_iter();
    let cars: Vec<Source> = cars.filter(|f| f.path.ends_with("/selftest.rs")).collect();
    assert!(!cars.is_empty(), "no car has a part of the self-test");
    files.extend(cars);
    // The controls' own tests: what only defines the game's set apart.
    files.push(read("controls/scripted.rs"));
    files.extend(sources("controls/shaping"));
    let found = places(&files, |l| {
        const OTHERS: [&str; 5] = [
            "built_in(",
            "read_game(",
            "settings::settings",
            "settings::{settings",
            "load_player",
        ];
        // (Where a kind's `built_in` is defined: its name, and the line that reads it once.)
        let defined = l.contains("fn built_in(") || l.contains(".get_or_init(");
        !defined && OTHERS.iter().any(|o| l.contains(o))
    });
    assert!(found.is_empty(), "{found:#?}");
    let runs = places(&files[..1], |l| {
        l.contains("Sim::with_settings(Settings::fixture())")
    });
    assert_eq!(runs.len(), 1, "the self-test's sim: {runs:#?}");
    // Everywhere else: the game's set and the player's are asked for by the game's start
    // alone (`main.rs`) and defined in `settings.rs`, so no other test or tool comes to
    // drive on them.
    let all = sources("");
    let askers = ["main.rs", "controls/settings.rs"];
    let elsewhere = all
        .iter()
        .filter(|f| !askers.contains(&f.path.as_str()));
    let found = places(elsewhere, |l| {
        const GAMES: [&str; 4] = [
            "settings::settings(",
            "settings::{settings",
            "Settings::built_in(",
            "load_player",
        ];
        GAMES.iter().any(|g| l.contains(g))
    });
    assert!(found.is_empty(), "{found:#?}");
}

/// A file of the controls is opened and its header checked in one place (`device_file.rs`),
/// which two readers go through: every kind of device and the aids by their tables
/// (`figures.rs`), and who has which layout (`players.rs`).
#[test]
fn device_files_are_read_one_way() {
    let mut files = sources("controls");
    for f in &mut files {
        without_tests(f);
    }
    let by_hand = places(&files, |l| {
        l.contains("data_file::parse(") || l.contains("Reader {")
    });
    assert!(
        by_hand
            .iter()
            .all(|p| p.starts_with("controls/device_file.rs:")),
        "{by_hand:#?}"
    );
    let opened = places(&files, |l| l.contains("DeviceFile::open("));
    let readers = ["controls/figures.rs:", "controls/players.rs:"];
    assert!(
        opened.len() == readers.len()
            && readers
                .iter()
                .all(|r| opened.iter().any(|o| o.starts_with(r))),
        "{opened:#?}"
    );
}

/// No game code names a key: which one gives a function is the keyboard's file's, and whoever
/// needs a key or its name asks by the function (`bindings::keyboard`, `keymap::KeyMap`,
/// `keymap::fixed_label`). `controls/keymap.rs` has the tables of the keys' names, the command modifier
/// and the defaults of old; the tests press what they like.
#[test]
fn no_game_code_names_a_key() {
    let mut tests = Vec::new();
    for (file, dir) in [("main.rs", ""), ("controls/lib.rs", "controls/")] {
        for w in read(file).lines.windows(2) {
            let name = w[1].strip_prefix("mod ").and_then(|m| m.strip_suffix(';'));
            if let Some(name) = name.filter(|_| w[0] == "#[cfg(test)]") {
                tests.push(format!("{dir}{name}.rs"));
            }
        }
    }
    assert!(tests.contains(&"course_tests.rs".to_string()), "{tests:?}");
    let mut files: Vec<Source> = sources("")
        .into_iter()
        .filter(|f| f.path != "controls/keymap.rs" && !tests.contains(&f.path))
        .collect();
    for f in &mut files {
        without_tests(f);
    }
    let found = places(&files, |l| {
        l.contains("KeyCode::") || l.contains("KeyCode as ")
    });
    assert!(found.is_empty(), "{found:#?}");
}

/// The simulation is told what is asked (`RawInput`, handed to each car's `Controller`) and
/// never looks at a device.
#[test]
fn the_sim_takes_input_only_as_controllers() {
    const DEVICES: [&str; 11] = [
        "gilrs",
        "hidapi",
        "KeyCode",
        "ButtonInput",
        "MouseButton",
        "Gamepad",
        "GamepadAxis",
        "GamepadButton",
        "Touches",
        "TouchFrame",
        "WheelState",
    ];
    let files = [read("sim.rs"), read("sim_car.rs")];
    let found = places(&files, |l| words(l).any(|w| DEVICES.contains(&w)));
    assert!(found.is_empty(), "{found:#?}");
    let car = places(&files[1..], |l| l.contains("self.controller.step("));
    assert_eq!(
        car.len(),
        1,
        "a car's controls come from its controller: {car:#?}"
    );
}

/// A device's own protocol is the last resort: one file talks to a device past the engine's
/// layers, the force feedback's.
#[test]
fn one_file_uses_hidapi() {
    let files: Vec<String> = sources("")
        .into_iter()
        .filter(|f| f.lines.iter().any(|l| words(l).any(|w| w == "hidapi")))
        .map(|f| f.path)
        .collect();
    assert_eq!(files, ["ffb/classic_hid.rs"]);
}

/// Whether a run reads the controllers is decided in one file. It alone adds what brings them in, and ours for iOS
/// alone writes what they do; so `gamepad.rs`, `wheel.rs` and the rest find none in a run that is to have none. The
/// wheel's force feedback starts by the same word.
#[test]
fn one_file_lets_the_controllers_in() {
    let mut all = sources("");
    all.iter_mut().for_each(without_tests);
    for (what, homes) in [
        ("DefaultPlugins", &["devices.rs"][..]),
        ("GilrsPlugin", &["devices.rs"]),
        ("IosPadPlugin", &["devices.rs", "ios_pad.rs"]),
        ("Gamepad::default(", &[]),
        ("GamepadConnectionEvent::new(", &["ios_pad.rs"]),
        ("RawGamepadAxisChangedEvent::new(", &["ios_pad.rs"]),
        ("RawGamepadButtonChangedEvent::new(", &["ios_pad.rs"]),
        ("objc2_game_controller", &["ios_pad.rs"]),
        ("Ffb::start(", &["ffb/mod.rs"]),
    ] {
        let elsewhere = all.iter().filter(|f| !homes.contains(&f.path.as_str()));
        let found = places(elsewhere, |l| l.contains(what));
        assert!(
            found.is_empty(),
            "`{what}` belongs in {homes:?} alone: {found:#?}"
        );
    }
    // `main` adds them by the word of `devices` alone, and the force feedback by that and more.
    let asked = places(&all, |l| {
        l.contains("devices::Sources") && l.trim() != "devices.add(&mut app, devices::Sources);"
    });
    assert!(asked.is_empty(), "{asked:#?}");
    let main = read("main.rs").lines.join("\n");
    let ffb = main.split("ffb::FfbPlugin {").nth(1).expect("the plugin");
    let enabled = ffb.split("demo:").next().expect("its first field").trim();
    let asks = enabled.starts_with("enabled: devices.read()\n") && !enabled.contains("||");
    assert!(asks, "the force feedback asks `devices` first: {enabled}");
}

/// The shared pieces of the shaping are written once. (`shape` is a common word: the
/// curve's is known by its arguments.)
#[test]
fn each_piece_is_defined_once() {
    let all = sources("");
    for (piece, home) in [
        ("fn towards(", "controls/shaping/rate.rs"),
        ("fn key_rate(", "controls/shaping/rate.rs"),
        ("fn hand_rate_for(", "controls/shaping/rate.rs"),
        ("fn curve_k(", "controls/shaping/curve.rs"),
        ("fn shape(x: f64, curve: f64)", "controls/shaping/curve.rs"),
        ("fn power_for(", "controls/shaping/gamepad.rs"),
        ("fn spread(", "controls/shaping/gamepad.rs"),
        ("fn throttle_cap(", "controls/shaping/traction.rs"),
    ] {
        let found = places(&all, |l| l.contains(piece));
        assert!(
            found.len() == 1 && found[0].starts_with(home),
            "`{piece}` belongs in {home} alone: {found:#?}"
        );
    }
    // (The files they were in before.)
    for old in ["shaping.rs", "response.rs"] {
        assert!(!file(old).exists(), "src/{old} is back");
    }
}
