//! A car needs no build: a seventh folder, a copy of one of the game's cars under a name the
//! code has never seen, is put into a player's own folder of cars, and the built game lists it,
//! drives it and draws it.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[path = "../../m7-physics/tests/common/folders.rs"]
mod folders;

/// A player's folder of this test's own with the car "prova" in it, a copy of `of`: gone when
/// dropped.
struct Home(PathBuf);

impl Home {
    fn new(name: &str, of: &str, label: &str) -> Home {
        let home = Home(std::env::temp_dir().join(format!("m7-seventh-{name}-{}", std::process::id())));
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/cars").join(of);
        let to = home.0.join("cars/prova");
        std::fs::create_dir_all(&to).unwrap();
        let text = std::fs::read_to_string(from.join("car.ron")).unwrap();
        let named = text.replacen(&format!("label: \"{label}\""), "label: \"la Prova\"", 1);
        assert_ne!(named, text, "{of} is {label}");
        std::fs::write(to.join("car.ron"), named).unwrap();
        std::fs::copy(from.join(format!("{of}.glb")), to.join("prova.glb")).unwrap();
        home
    }

    /// The built game with `args`, on this folder and nothing else of the environment's.
    fn run(&self, args: &[&str]) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_7m"));
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("M7_") {
                cmd.env_remove(&k);
            }
        }
        // (A picture is taken offscreen: the window stays hidden until a frame never reached.)
        cmd.args(args).env("M7_HOME", &self.0).env("M7_SNAPSHOT_AT_FRAME", "999999");
        cmd.output().expect("7m runs")
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn said(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

/// `--help` lists it for `--car`; the self-test takes it through the drives its file names, and
/// it does there what the car it was copied from does, figure for figure (the wall-clock times
/// apart).
#[test]
fn a_seventh_car_is_listed_and_driven() {
    let home = Home::new("drive", "camoscio", "il Camoscio");
    // (And a vehicle that is only parked, copied, with no car behind it: its model's root still has the name it had.)
    let (from, to) = (Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/cars/bus"), home.0.join("cars/coniglio"));
    std::fs::create_dir_all(&to).unwrap();
    let parked = std::fs::read_to_string(from.join("car.ron")).unwrap();
    assert!(parked.contains("car: \"berta\","));
    std::fs::write(to.join("car.ron"), parked.replacen("car: \"berta\",", "", 1)).unwrap();
    std::fs::copy(from.join("bus.glb"), to.join("coniglio.glb")).unwrap();
    let help = said(&home.run(&["--help"]));
    assert!(help.contains("prova"), "{help}");
    let out = home.run(&["--selftest"]);
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(text.contains(&format!("{} cars and {} parked kinds", folders::driven().len() + 1, folders::parked_kinds() + 2)), "{text}");
    assert!(!text.contains("left out"), "{text}");
    let lines = |key: &str, label: &str| -> Vec<String> {
        let of = |l: &&str| l.contains(key) || l.contains(label);
        let untimed = |l: &str| match (l.find(" s simulated in "), l.find("x real time)")) {
            (Some(a), Some(b)) => format!("{}{}", &l[..a], &l[b..]),
            _ => l.to_string(),
        };
        text.lines().filter(of).map(|l| untimed(l).replace(key, "KEY").replace(label, "LABEL")).collect()
    };
    let (copy, own) = (lines("prova", "la Prova"), lines("camoscio", "il Camoscio"));
    assert!(copy.len() > 3, "{text}");
    assert_eq!(copy, own);
}

/// A run that drives it draws a picture and ends well. What is in the picture is for eyes:
/// `SEVENTH_CAR_PICTURE=out.png` keeps it. Needs a graphics unit:
/// `cargo test --release -p m7-app --test seventh_car -- --ignored`.
#[test]
#[ignore = "draws: needs a graphics unit"]
fn a_seventh_car_is_drawn() {
    let home = Home::new("draw", "camoscio", "il Camoscio");
    let to = home.0.join("prova.png");
    let out = home.run(&["--car", "prova", "--time", "2026-06-21T10:00", "--frames", "200", "--size", "1600x900", "--screenshot", to.to_str().unwrap()]);
    assert!(out.status.success(), "{}", said(&out));
    assert!(std::fs::metadata(&to).expect("the picture").len() > 10_000);
    if let Ok(keep) = std::env::var("SEVENTH_CAR_PICTURE") {
        std::fs::copy(&to, keep).unwrap();
    }
}

/// A wrong file in the place of one of the game's cars leaves that car out with the fault said,
/// and the self-test, which speaks for a package, does not pass without it.
#[test]
fn the_self_test_misses_a_car_that_is_left_out() {
    let home = Home::new("missing", "camoscio", "il Camoscio");
    let berta = home.0.join("cars/berta");
    std::fs::create_dir_all(&berta).unwrap();
    std::fs::write(berta.join("car.ron"), "(format: 1, physics: (wheelbas: 1.0))").unwrap();
    let out = home.run(&["--selftest"]);
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("wheelbas") && text.contains("missing or left out: berta"), "{text}");
}

/// A player's folder in which la Scheggia's `car.ron` and il Camoscio's model are wrong: the first
/// car is out before the models are read, one from the middle of the list after.
fn with_two_out(name: &str) -> Home {
    let home = Home::new(name, "camoscio", "il Camoscio");
    for (key, file) in [("scheggia", "car.ron"), ("camoscio", "camoscio.glb")] {
        std::fs::create_dir_all(home.0.join("cars").join(key)).unwrap();
        std::fs::write(home.0.join("cars").join(key).join(file), "no such thing").unwrap();
    }
    home
}

/// The other cars drive on when two are left out: a recording of the lot is driven again.
#[test]
fn a_run_goes_on_without_the_cars_left_out() {
    let home = with_two_out("goes-on");
    let drive = home.0.join("drive.csv");
    let head =
        "t,raw_steer,raw_throttle,raw_brake,raw_handbrake,analog,steer,throttle,brake,clutch,gear";
    std::fs::write(
        &drive,
        format!("{head}\n0,0,0,0,0,1,0,0,0,0,1\n3,0.1,0.6,0,0,1,0,0,0,0,1\n"),
    )
    .unwrap();
    let out = home.run(&["--replay", drive.to_str().unwrap()]);
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert_eq!(text.matches("this car is left out").count(), 2, "{text}");
    assert!(text.contains("camoscio.glb") && text.contains("aids on, 3.0 s"), "{text}");
}

/// And one of them is drawn, with its own options, among the parked cars
/// (`CARS_OUT_PICTURE=out.png` keeps the picture).
#[test]
#[ignore = "draws: needs a graphics unit"]
fn a_car_is_drawn_without_the_cars_left_out() {
    let home = with_two_out("drawn");
    let to = home.0.join("piera.png");
    let out = home.run(&["--car", "piera", "--time", "2026-06-21T10:00", "--frames", "200", "--size", "1600x900", "--screenshot", to.to_str().unwrap()]);
    assert!(out.status.success(), "{}", said(&out));
    assert!(std::fs::metadata(&to).expect("the picture").len() > 10_000);
    if let Ok(keep) = std::env::var("CARS_OUT_PICTURE") {
        std::fs::copy(&to, keep).unwrap();
    }
}

/// A model that is no model leaves its car out like a wrong `car.ron`; and with la Scheggia out,
/// a recording that names no car is not taken for another car's.
#[test]
fn a_car_with_a_wrong_model_is_left_out() {
    let home = Home::new("model", "camoscio", "il Camoscio");
    for (key, file, text) in [("berta", "berta.glb", "no model"), ("scheggia", "car.ron", "no car")] {
        std::fs::create_dir_all(home.0.join("cars").join(key)).unwrap();
        std::fs::write(home.0.join("cars").join(key).join(file), text).unwrap();
    }
    let text = said(&home.run(&["--selftest"]));
    assert!(text.contains("berta.glb") && text.contains("missing or left out: berta, scheggia"), "{text}");
    let old = home.0.join("old.csv");
    std::fs::write(&old, "t,speed_kmh,long_g,lat_g,x,z\n0,0,0,0,0,0\n").unwrap();
    let out = home.run(&["--where", old.to_str().unwrap()]);
    assert!(!out.status.success() && said(&out).contains("names no car"), "{}", said(&out));
}
