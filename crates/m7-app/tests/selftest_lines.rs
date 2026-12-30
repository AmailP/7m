//! The self-test's lines, held: `7m --selftest` must print the lines saved, each car's in
//! `recorded/<key>/selftest_lines.txt` and the rest in `data/selftest-lines.txt`, apart from its wall-clock times and the files it names.
//! The lot's record must leave them as they are (`docs/superpowers/specs/
//! 2026-12-24-lot-on-bricks-design.md`); so must every change that is not meant to change
//! a car. Meant for `--release`, as the project's checks run it: the whole self-test runs
//! inside this test.
//!
//! The lines are of a macOS arm64 build: the physics' last bits follow the platform's
//! maths library (`docs/developing.md`), so a printed figure can round the other way
//! elsewhere. They are checked letter by letter there; elsewhere each number with a decimal
//! point may be one unit of its last digit away, and the rest is the same.
//!
//! A new car brings its own file: `M7_RECORD_SELFTEST=<key> cargo test --profile quick -p m7-app --test
//! selftest_lines -- the_self_test_prints_the_saved_lines` writes it on a macOS arm64 machine (`all`: every car's).

use std::process::Command;

#[path = "../../m7-physics/tests/common/near.rs"]
mod near;
#[path = "../../m7-physics/tests/common/folders.rs"]
mod folders;
#[path = "common/recorded.rs"]
mod recorded;

use recorded::{CONTROLS, DRAWN, SELFTEST};

/// Where the cars' lines stand among the rest.
const CARS_HERE: &str = "(the cars)";

/// The printed lines of the car `key`: from the first that begins with the name it is shown by to the next car's. The first car's
/// have no name before them, and stand after the title.
fn of_car<'a>(got: &'a [String], cars: &[folders::Folder], key: &str) -> &'a [String] {
    let from = |i: usize| match i {
        0 => Some(1),
        _ if i == cars.len() => got.iter().position(|l| l.starts_with("  models: ")),
        _ => got.iter().position(|l| l.starts_with(&format!("  {} ", cars[i].label))),
    };
    let i = cars.iter().position(|c| c.key == key).unwrap();
    let from = |i| from(i).unwrap_or_else(|| panic!("no lines of the car after {}", cars[i - 1].key));
    &got[from(i)..from(i + 1)]
}

/// A line as compared: the wall-clock part of a timing line cut out
/// ("... 41.7 s simulated in 1.23 s wall (456x real time), ..." -> "... 41.7 s simulated,
/// ..."), the files line dropped.
fn kept(line: &str) -> Option<String> {
    if line.trim_start().starts_with("files:") {
        return None;
    }
    const FROM: &str = " s simulated in ";
    const TO: &str = "x real time)";
    if let Some(i) = line.find(FROM) {
        if let Some(j) = line[i..].find(TO) {
            let keep = i + " s simulated".len();
            return Some(format!("{}{}", &line[..keep], &line[i + j + TO.len()..]));
        }
    }
    Some(line.to_string())
}

#[test]
fn the_self_test_prints_the_saved_lines() {
    let home = std::env::temp_dir().join(format!("m7-selftest-lines-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_7m"));
    cmd.arg("--selftest");
    // (Only the variables set here: `M7_TRACE`, say, adds lines of its own.)
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("M7_") {
            cmd.env_remove(&k);
        }
    }
    // (The self-test opens no window and leaves before any drawing; its settings and
    // files go to this run's own folder.)
    let out = cmd.env("M7_HOME", &home).output().expect("7m runs");
    let _ = std::fs::remove_dir_all(&home);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "the self-test failed:\n{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let got: Vec<String> = text.lines().filter_map(kept).collect();
    let cars = folders::driven();
    let [file] = SELFTEST.files else { unreachable!() };
    if let Some(keys) = SELFTEST.asked() {
        assert!(
            near::EXACT_HERE,
            "the saved lines are written on a macOS arm64 build only"
        );
        for key in &keys {
            SELFTEST.write(key, file, of_car(&got, &cars, key));
        }
        return;
    }
    let (of_cars, missing) = SELFTEST.lines(file);
    assert!(missing.is_empty(), "{missing:#?}");
    let rest = include_str!("data/selftest-lines.txt")
        .replace("CARS", &cars.len().to_string())
        .replace("PARKED", &folders::parked_kinds().to_string());
    let mut want: Vec<String> = rest.lines().map(str::to_string).collect();
    let here = want.iter().position(|l| l == CARS_HERE).unwrap();
    want.splice(here..here + 1, of_cars);
    let mut diff = Vec::new();
    for i in 0..got.len().max(want.len()) {
        let (g, w) = (got.get(i), want.get(i));
        let same = match (g, w) {
            (Some(g), Some(w)) if !near::EXACT_HERE => near::lines_agree(g, w),
            _ => g == w,
        };
        if !same {
            diff.push(format!(
                "line {}:\n  saved: {}\n  now:   {}",
                i + 1,
                w.map_or("(none)", |s| s),
                g.map_or("(none)", |s| s)
            ));
        }
    }
    assert!(
        diff.is_empty(),
        "the self-test's lines differ from the saved ones:\n{}",
        diff.join("\n")
    );
}

/// Every car has its recorded files, and every folder of them is a car's: said in a moment, before the tests that take long.
#[test]
fn every_car_has_its_recorded_files() {
    let cars = folders::driven();
    let mut bad = Vec::new();
    for car in &cars {
        for of in [&CONTROLS, &DRAWN, &SELFTEST] {
            let files = of.files.iter().filter(|f| !recorded::folder().join(&car.key).join(f).is_file());
            bad.extend(files.map(|f| of.missing(&car.key, f)));
        }
    }
    for entry in std::fs::read_dir(recorded::folder()).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        if !name.starts_with('.') && !cars.iter().any(|c| c.key == name) {
            bad.push(format!("tests/recorded/{name} is of no car"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// What the comparison elsewhere lets through and what it does not.
#[test]
fn lines_agree_to_one_unit_of_the_last_digit() {
    let line = "launch: 3 s -> 59.9 km/h in gear 2, at x = -54.9 m, strain 4.2e-4";
    for (other, same) in [
        (
            "launch: 3 s -> 60.0 km/h in gear 2, at x = -55.0 m, strain 4.3e-4",
            true,
        ),
        (
            "launch: 3 s -> 60.1 km/h in gear 2, at x = -54.9 m, strain 4.2e-4",
            false,
        ),
        (
            "launch: 3 s -> 59.9 km/h in gear 3, at x = -54.9 m, strain 4.2e-4",
            false,
        ),
        (
            "launch: 3 s -> 59.9 km/h in gear 2, at x = -54.9 m, strain 4.4e-4",
            false,
        ),
        (
            "launch: 3 s -> 59.90 km/h in gear 2, at x = -54.9 m, strain 4.2e-4",
            false,
        ),
    ] {
        assert_eq!(near::lines_agree(line, other), same, "{other}");
    }
}
