//! The turbocharger in a car (`m7_physics::turbo`): what `car.ron` says of it, and its two states among the car's. The law alone is
//! tested beside it. The car is la Scheggia with a turbocharger on her smaller engine: no car that ever was, a carrier for the code.

use m7_physics::car_file::notation;
use m7_physics::turbo::P0;
use m7_physics::{Car, CarFile, Controls};

const TURBO: &str = "turbo: (
    rotor_inertia: 1.0e-4,
    compressor: (inlet: 0.044, outlet: 0.066),
    turbine: (wheel: 0.065, throat: 6.0e-4),
    wastegate: (valve: 0.038, boost: [(3000.0, 175000.0), (5800.0, 152000.0)], band: 6000.0),
    intake_volume: 0.009, displacement: 0.002, filling: 0.84,
    charge_temp: 316.0, exhaust_temp: 1200.0, bearing_drag: 3.0e-6,
), ";

fn read(turbo: &str) -> Result<CarFile, String> {
    let path = format!("{}/../../assets/cars/scheggia/car.ron", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).expect("her file");
    let at = text.find("id: \"1.6\"").expect("her smaller engine");
    CarFile::read("scheggia", &format!("{}{turbo}{}", &text[..at], &text[at..])).map_err(|e| e.to_string())
}

fn car() -> Car {
    let file = read(TURBO).expect("a turbocharger");
    let mut p = file.params();
    p.engine = file.engine("1.6").expect("her smaller engine").clone();
    Car::new(p)
}

fn drive(car: &mut Car, throttle: f64, time: f64) {
    for _ in 0..(time * 1e3) as usize {
        car.step(1e-3, &Controls { throttle, ..Default::default() });
    }
    assert_eq!(car.fault(), None);
}

/// A turbocharger that cannot work, does not hold its own wastegate's pressure, or is too quick for the step, is told when the file is read.
#[test]
fn a_wrong_turbocharger_is_told() {
    let mut wrong = Vec::new();
    for (from, to, why) in [
        ("rotor_inertia: 1.0e-4", "rotor_inertia: 0.0", "rotor_inertia is 0, and it is above 0"),
        ("inlet: 0.044", "inlet: -0.044", "compressor: inlet"),
        ("throat: 6.0e-4", "throat: 0.0", "turbine: throat"),
        ("band: 6000.0", "band: 0.0", "wastegate: band"),
        ("bearing_drag: 3.0e-6", "bearing_drag: -1.0", "bearing_drag is -1, and it is not below 0"),
        ("[(3000.0, 175000.0), (5800.0, 152000.0)]", "[]", "wastegate: boost needs a point or more, by rising rpm"),
        ("(5800.0, 152000.0)", "(3000.0, 152000.0)", "wastegate: boost needs a point or more, by rising rpm"),
        ("(5800.0, 152000.0)", "(5800.0, 1.52)", "wastegate: boost: 1.52 Pa is below the ambient 101325"),
        ("intake_volume: 0.009", "intake_volume: 0.0005", "intake_volume is too small for a step of 0.001 s"),
        ("inlet: 0.044", "inlet: 0.070", "compressor: inlet is wider than the outlet"),
        // (sizes no turbocharger has, by a slipped unit or decimal)
        ("inlet: 0.044", "inlet: 0.0044", "rpm, and its wastegate is to hold"),
        ("valve: 0.038", "valve: 0.0", "rpm, and its wastegate is to hold"),
        ("throat: 6.0e-4", "throat: 6.0", "rpm, and its wastegate is to hold"),
        ("displacement: 0.002", "displacement: 2.0", "rpm, and its wastegate is to hold"),
        ("charge_temp: 316.0", "charge_temp: 43.0", "rpm, and its wastegate is to hold"),
        ("rotor_inertia: 1.0e-4", "rotor_inertia: 1.0e-3", "rotor_inertia is 0.001, and wheels of these diameters have about 0.000105"),
        ("rotor_inertia: 1.0e-4", "rotor_inertia: 1.0e-5", "rotor_inertia is 0.00001, and wheels of these diameters have about 0.000105"),
        ("bearing_drag: 3.0e-6", "bearing_drag: 3.0", "rpm, and its wastegate is to hold"),
    ] {
        assert!(TURBO.contains(from), "{from}");
        match read(&TURBO.replacen(from, to, 1)) {
            Err(e) if e.contains("engine \"1.6\": turbo") && e.contains(why) => (),
            Err(e) => wrong.push(format!("{to}: {e}")),
            Ok(_) => wrong.push(format!("{to}: taken")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The pressures' table may end anywhere: they are held to what the turbocharger does where the engine has its most power.
#[test]
fn a_table_of_pressures_may_end_at_any_speed() {
    for boost in ["[(0.0, 175000.0)]", "[(1500.0, 160000.0)]", "[(3000.0, 175000.0), (9000.0, 110000.0)]"] {
        let taken = read(&TURBO.replacen("[(3000.0, 175000.0), (5800.0, 152000.0)]", boost, 1));
        assert!(taken.is_ok(), "{boost}: {}", taken.err().unwrap());
    }
}

#[test]
fn a_turbocharger_written_again_keeps_every_figure() {
    let file = read(TURBO).expect("a turbocharger");
    let text = notation().to_string_pretty(&file, Default::default()).expect("written");
    assert_eq!(format!("{file:?}"), format!("{:?}", CarFile::read("scheggia", &text).expect("read again")));
}

/// The boost builds on the road and the engine follows it; a change of the set-up keeps it, a reset takes it back to the rest's, and
/// an engine without a turbocharger has none.
#[test]
fn the_boost_is_part_of_the_cars_state() {
    let mut car = car();
    let rest = *car.telemetry();
    assert!(rest.boost.abs() < 5e3, "{}", rest.boost);
    drive(&mut car, 1.0, 5.0);
    let before = *car.telemetry();
    println!("{:.0} rpm: {:.0} Pa, rotor {:.0} rpm, {:.0} Nm", before.rpm, before.boost, before.turbo_rpm, before.engine_torque);
    assert!(before.boost > 2e4 && before.turbo_rpm > 3e4);
    let e = &car.params().engine;
    let w = before.rpm * std::f64::consts::PI / 30.0;
    let (held, fric) = (e.turbo.as_ref().unwrap().held(before.rpm), e.friction_torque(w));
    let expected = (e.torque(w, before.throttle_actual, 1.0) + fric) * (P0 + before.boost) / held - fric;
    assert!((before.engine_torque - expected).abs() < 0.5, "{} {expected}", before.engine_torque);

    let mut p = car.params().clone();
    p.wheelbase += 0.001; // the car is built anew
    car.apply_params(p).expect("taken");
    // (the telemetry of a step is of its beginning)
    let kept = car.telemetry();
    assert!((kept.boost - before.boost).abs() < 100.0 && (kept.turbo_rpm - before.turbo_rpm).abs() < 100.0);

    let mut plain = car.params().engine.clone();
    let blown = plain.clone();
    plain.turbo = None;
    car.set_engine(plain);
    drive(&mut car, 1.0, 0.1);
    assert_eq!((car.telemetry().boost, car.telemetry().turbo_rpm), (0.0, 0.0));

    car.reset(Default::default(), 0.0);
    assert_eq!((car.telemetry().boost, car.telemetry().turbo_rpm), (0.0, 0.0));

    car.set_engine(blown.clone());
    drive(&mut car, 1.0, 3.0);
    let mut p = car.params().clone();
    p.engine.turbo = None;
    car.apply_params(p).expect("taken");
    assert_eq!((car.telemetry().boost, car.telemetry().turbo_rpm), (0.0, 0.0));

    car.set_engine(blown);
    drive(&mut car, 1.0, 3.0);
    assert!(car.telemetry().boost > 1e3);
    car.reset(Default::default(), 0.0);
    assert_eq!((car.telemetry().boost, car.telemetry().turbo_rpm), (rest.boost, rest.turbo_rpm));
}
