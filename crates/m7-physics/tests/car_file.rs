//! The reader of `car.ron` (`car_file`): what a wrong file is told, what a file written out
//! again keeps, and that a player's change is taken on every car.

use m7_physics::car_file::{notation, CarFile};
use m7_physics::nalgebra::Vector3;
use m7_physics::Car;

#[path = "common/folders.rs"]
mod folders;

fn text(key: &str) -> String {
    let path = format!("{}/../../assets/cars/{key}/car.ron", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
}

/// What the reader says of la Piera's file with `from` changed to `to`.
fn said(from: &str, to: &str) -> String {
    let good = text("piera");
    assert!(good.contains(from), "{from}");
    match CarFile::read("piera/car.ron", &good.replacen(from, to, 1)) {
        Ok(_) => panic!("{to}: taken"),
        Err(e) => e.to_string(),
    }
}

fn line_of(what: &str) -> String {
    let n = text("piera").lines().position(|l| l.contains(what)).unwrap();
    format!("piera/car.ron, line {}:", n + 1)
}

#[test]
fn a_wrong_file_is_told_where_and_why() {
    let e = said("wheelbase:", "wheelbas:");
    assert!(e.starts_with(&line_of("wheelbase:")) && e.contains("wheelbas"), "{e}");
    let e = said("clamp_node: \"LC\"", "clamp_node: \"LX\"");
    assert!(e.starts_with(&line_of("clamp_node:")) && e.contains("\"LX\" is no node"), "{e}");
    let e = said("format: 1", "format: 2");
    assert!(e.contains("format 2") && e.contains("reads format 1"), "{e}");
    let e = said("wheelbase: 1.84", "wheelbase: 0.0");
    assert!(e.contains("wheelbase: 0 is no length"), "{e}");
    let e = said("TransverseLeaf(", "AirSprings(");
    assert!(e.starts_with(&line_of("TransverseLeaf(")) && e.contains("AirSprings"), "{e}");
}

/// The game's part of a file is not the physics': whatever it holds, it is passed over.
#[test]
fn the_games_part_is_passed_over() {
    let good = text("piera");
    let (physics, game) = good.split_at(good.find("\n    game: (").unwrap());
    let car = CarFile::read("piera/car.ron", &good).unwrap();
    for game in ["\n)\n", "\n    game: (a: Some(B(1, [C(d: \"e\"), F])), g: {\"h\": (1.0, -2)}),\n)\n", game] {
        let other = CarFile::read("piera/car.ron", &format!("{physics}{game}")).unwrap();
        assert_eq!(format!("{:?}", other.params()), format!("{:?}", car.params()));
    }
    let e = said("key: \"radial\",", "key: \"radial\", section: 0.0,");
    assert!(e.contains("section is above 0"), "{e}");
}

/// A node is named as its place wants it, one that would fail only when the car is built is told
/// before; so are the mounts, the masses, and a figure that is none.
#[test]
fn what_would_fail_in_the_building_is_told_before() {
    for (from, to, line, why) in [
        ("At(\"EL_r\", 11.0", "At(\"EL\", 11.0", "At(\"EL_r\", 11.0", "is a pair, and one node is wanted: \"EL_r\" or \"EL_l\""),
        ("clamp_node: \"LC\"", "clamp_node: \"LC_r\"", "clamp_node:", "is one side of a pair"),
        ("clamp_node: \"LC\"", "clamp_node: \"TM\"", "clamp_node:", "is a node on the centreline"),
        ("twist_nodes: (\"LC\"", "twist_nodes: (\"TF\"", "twist_nodes:", "is a node on the centreline"),
        ("engine_mounts: [\"EM_r\", \"EM_l\", \"EC\", \"TX_r\", \"TX_l\"]", "engine_mounts: [\"EM_r\", \"EM_l\"]", "", "2 nodes, and it takes 3 to 8"),
        ("engine_mounts: [\"EM_r\", \"EM_l\", \"EC\", \"TX_r\", \"TX_l\"]", "engine_mounts: [\"TF\", \"TF\", \"TM\"]", "", "on one line"),
        ("wheelbase: 1.84", "wheelbase: inf", "wheelbase: 1.84", "finite"),
        ("At(\"EL_r\", 11.0", "At(\"EL_r\", -11.0", "", "is -11 kg"),
        ("(\"FT\", (1.38", "(\"FB\", (1.38", "(\"FT\", (1.38", "is there twice"),
    ] {
        let e = said(from, to);
        assert!(e.contains(why), "{to}: {e}");
        assert!(line.is_empty() || e.starts_with(&line_of(line)), "{to}: {e}");
    }
    for numerics in ["max_step: 0.0", "max_step: 1e-12", "max_step: 1e-12, settle_time: 0.0", "max_step: 1.0", "settle_time: 1e9", "gravity: 0.0"] {
        let e = said("wheelbase: 1.84,", &format!("wheelbase: 1.84, numerics: ({numerics}),"));
        assert!(e.contains("numerics: max_step"), "{numerics}: {e}");
    }
    // (A figure too large to be one, as RON writes them, after a name with two strokes too; and a wrong sign, which stands still.)
    for wrong in ["1e999", "inff64", "-NaNf32", "1.5e+400"] {
        let e = said("wheelbase: 1.84,", &format!("wheelbase: {wrong},"));
        assert!(e.contains("finite"), "{wrong}: {e}");
    }
    let good = text("piera");
    let e = CarFile::read("piera/car.ron", &good.replacen("label: \"la Piera\",", "label: \"la // Piera\", order: 1e999, //", 1)).unwrap_err();
    assert!(e.to_string().contains("finite"), "{e}");
    let mut car = CarFile::of_the_repository("peperina");
    car.physics.engines[1].inertia = 0.0;
    car.physics.gearbox.ratios[1] = -2.0;
    car.physics.brakes.front_max = -1.0;
    car.physics.aero.cda = -0.6;
    car.physics.tyres[0].rear.muy = 0.0;
    let of = |car: &CarFile| CarFile::read("x", &notation().to_string_pretty(car, ron::ser::PrettyConfig::new()).unwrap()).unwrap_err().to_string();
    let e = of(&car);
    for why in ["inertia is 0", "gearbox: ratios is -2", "brakes: front_max is -1", "aero: cda is -0.6", "rear: muy is 0"] {
        assert!(e.contains(why), "{why}: {e}");
    }
    for give in [0.0, -0.1, 0.5] {
        let mut car = CarFile::of_the_repository("peperina");
        car.physics.tyres[1].rim.bottoming = give;
        let e = of(&car);
        assert!(e.contains("rim: bottoming is above 0"), "{give}: {e}");
    }
    // (Too many of what takes long is told alone, before anything goes through them.)
    let mut car = CarFile::of_the_repository("peperina");
    let set = car.physics.tyres[0].clone();
    car.physics.tyres.extend((0..20).map(|_| set.clone()));
    let e = of(&car);
    assert!(e.contains("20 at most") && !e.contains("twice"), "{e}");
    car.physics.chassis.nodes.extend((0..100).map(|_| ("X".to_string(), (0.0, 0.5, 0.1))));
    let e = of(&car);
    assert!(e.contains("it takes 100 at most") && !e.contains("twice"), "{e}");
    let e = said("format: 1,", "format: 2, colour: \"red\",");
    assert!(e.contains("reads format 1"), "{e}");
}

/// The fitted tyre set is known whatever a player has changed of the tyres' figures.
#[test]
fn the_fitted_tyres_are_known_by_their_name() {
    for key in folders::driven().iter().map(|f| f.key.as_str()) {
        let car = CarFile::of_the_repository(key);
        for (i, set) in car.physics.tyres.iter().enumerate() {
            let mut p = car.params();
            car.fit_tyres(&mut p, i);
            for t in [&mut p.tyre_front, &mut p.tyre_rear] {
                t.carcass_kx *= 1.3;
                t.k_radial *= 0.8;
                t.radius *= 1.01;
            }
            assert_eq!(car.fitted_tyres(&p), i, "{key} on {}", set.key);
        }
    }
}

/// Every fault that can be told is told at once, not the first alone.
#[test]
fn every_fault_is_told_at_once() {
    let bad = text("piera").replacen("wheelbase: 1.84", "wheelbase: 0.0", 1).replacen("clamp_node: \"LC\"", "clamp_node: \"LX\"", 1);
    let e = CarFile::read("piera/car.ron", &bad).unwrap_err().to_string();
    assert_eq!(e.lines().count(), 2, "{e}");
}

/// An anti-roll bar that nothing takes is a fault, not a bar without effect.
#[test]
fn a_bar_that_nothing_takes_is_told() {
    let bar = |file: &str| CarFile::read("scheggia/car.ron", file).map(|_| ()).map_err(|e| e.to_string());
    let (front, rear) = text("scheggia").split_once("        rear: (").map(|(f, r)| (f.to_owned(), r.to_owned())).unwrap();
    let with = format!("{front}        rear: (\n            anti_roll_bar: 5000.0,{rear}");
    let e = bar(&with).unwrap_err();
    assert!(e.contains("rear suspension: nothing takes its anti_roll_bar"), "{e}");
    let taken = with.replacen("coilover_node: \"QT\",", "coilover_node: \"QT\", bar_nodes: (\"QT\", \"BM\"),", 1);
    assert_eq!(bar(&taken), Ok(()));
    let e = bar(&taken.replacen("\"BM\"),", "\"XX\"),", 1)).unwrap_err();
    assert!(e.contains("XX"), "{e}");
}

/// A valve in the rear brake line that lets on more than the line has, whose line has no pressure, or that never cuts in, is a fault.
#[test]
fn a_wrong_brake_valve_is_told() {
    let brakes = "brakes: (";
    let with = |line: f64, share: f64| said(brakes, &format!("{brakes}rear_valve: (line: {line:?}, cut_in: 2e6, share: {share:?}),"));
    let e = with(1e7, 1.5);
    assert!(e.contains("rear_valve: share is 1.5, and it is 1 at most"), "{e}");
    let e = with(0.0, 0.4);
    assert!(e.contains("rear_valve") && e.contains("line"), "{e}");
    let e = with(2e6, 0.4);
    assert!(e.contains("so it does nothing"), "{e}");
}

/// Semi-trailing arms take a bar as a De Dion axle does, where `bar_nodes` says.
#[test]
fn semi_trailing_arms_take_a_bar() {
    let read = |bar: &str, nodes: &str| {
        let text = text("piera");
        let (front, rear) = text.split_once("        rear: (").expect("a rear axle");
        let text = format!("{front}        rear: (\n            anti_roll_bar: {bar},{}", rear.replacen("damper_node: \"RD\",", &format!("damper_node: \"RD\", {nodes}"), 1));
        CarFile::read("piera/car.ron", &text).map_err(|e| e.to_string())
    };
    let e = read("3000.0", "").map(|_| ()).unwrap_err();
    assert!(e.contains("rear suspension: nothing takes its anti_roll_bar"), "{e}");
    let e = read("3000.0", "bar_nodes: (\"PO\", \"XX\"),").map(|_| ()).unwrap_err();
    assert!(e.contains("XX"), "{e}");
    // Leaned on by a moment, she leans less with the bar than without.
    let lean = |bar: &str| {
        let mut car = Car::new(read(bar, "bar_nodes: (\"PO\", \"SP\"),").expect("taken").params());
        for _ in 0..1500 {
            let up = 600.0;
            let cg = car.cg_position();
            car.add_external_force(Vector3::new(0.0, up, 0.0), cg + Vector3::new(0.0, 0.0, 0.5));
            car.add_external_force(Vector3::new(0.0, -up, 0.0), cg + Vector3::new(0.0, 0.0, -0.5));
            car.step(1e-3, &Default::default());
        }
        let d = car.telemetry().coil_defl;
        d[2] - d[3]
    };
    let (without, with) = (lean("0.0"), lean("6000.0"));
    println!("difference of the rear springs' travel: {without:.4} without, {with:.4} with");
    assert!(without > 1e-3 && with < 0.95 * without && with > 0.0, "{without} {with}");
}

/// A car written out and read again is the same car to the bit.
#[test]
fn a_file_written_again_keeps_every_figure() {
    for key in folders::driven().iter().map(|f| f.key.as_str()) {
        let car = CarFile::of_the_repository(key);
        let again = CarFile::read(key, &notation().to_string_pretty(&car, ron::ser::PrettyConfig::new()).unwrap()).unwrap();
        assert_eq!(format!("{car:?}"), format!("{again:?}"), "{key}");
    }
}

/// Parameters changed while driving are taken on every car, and one that is no number is
/// refused.
#[test]
fn every_car_takes_a_change_while_driving() {
    for key in folders::driven().iter().map(|f| f.key.as_str()) {
        let mut car = Car::new(CarFile::of_the_repository(key).params());
        let mut p = car.params().clone();
        p.tyre_front.mux *= 0.99;
        car.apply_params(p.clone()).unwrap_or_else(|e| panic!("{key}: {e}"));
        for wrong in [f64::NAN, f64::INFINITY] {
            p.tyre_front.mux = wrong;
            assert!(car.apply_params(p.clone()).is_err(), "{key}: {wrong} taken");
        }
    }
}
