//! Reverse goes in when the car stands: every car's gearbox refuses it while the car rolls forward, and the lever stays in neutral.

use m7_physics::nalgebra::Vector3;
use m7_physics::driveline::{DogStage, Forward, ShiftPhase, ShiftRefusal};
use m7_physics::{Car, CarFile, Controls, Flat, Terrain};
use std::sync::Arc;

#[path = "common/folders.rs"]
mod folders;

const DT: f64 = 0.001;

/// Every car of the game; one with a shift assist once more without it.
fn cars() -> Vec<(String, Car)> {
    let mut all = Vec::new();
    for f in folders::driven() {
        let mut p = CarFile::of_the_repository(&f.key).params();
        p.start_gear = 1;
        all.push((f.label.clone(), Car::new(p.clone())));
        if let Some(cb) = &mut p.driveline.crash_box {
            cb.assist = !cb.assist;
            all.push((format!("{}, the other way of shifting", f.label), Car::new(p)));
        }
    }
    assert!(!all.is_empty());
    all
}

fn hold(car: &mut Car, c: &Controls, seconds: f64) {
    for _ in 0..(seconds / DT) as usize {
        car.step(DT, c);
    }
}

fn press(car: &mut Car, c: &Controls, up: bool) {
    car.step(DT, &Controls { shift_up: up, shift_down: !up, ..*c });
}

fn kmh(car: &Car) -> f64 {
    car.telemetry().speed * 3.6
}

/// The lever pushed towards reverse. (La Piera's remembers the gear it came from: from first she is asked twice.)
fn ask_for_reverse(car: &mut Car, c: &Controls) {
    let refusals = car.gearbox().refusals;
    press(car, c, false);
    if car.gearbox().target == 0 && car.gearbox().refusals == refusals {
        press(car, c, false);
    }
}

/// The gearbox's output shaft [rad/s]: the faster axle's middle by the final drive (the driven axle's, unless its wheels are locked and
/// the other's are not; then it is said too high, never too low).
fn shaft(car: &Car) -> f64 {
    let w = car.telemetry().wheels;
    let mean = |i: usize| 0.5 * (w[i].spin_speed + w[i + 1].spin_speed);
    mean(0).max(mean(2)) * car.params().driveline.final_drive
}

/// Whether reverse goes in within `seconds`, and at what speed [km/h].
fn reverse_goes_in(car: &mut Car, c: &Controls, seconds: f64) -> Option<f64> {
    for _ in 0..(seconds / DT) as usize {
        car.step(DT, c);
        if car.gear() < 0 {
            return Some(kmh(car));
        }
    }
    None
}

/// The drive of 31 December 2026: down through the gears in a hard stop, one press too many. The wheels are locked or nearly so, so the
/// gearbox's output shaft stands while the car still rolls.
#[test]
fn one_shift_too_many_in_a_hard_stop_leaves_neutral() {
    let (mut wrong, mut standing) = (Vec::new(), [0, 0]);
    for (name, mut car) in cars() {
        car.shift_neutral();
        car.set_motion(Vector3::new(70.0 / 3.6, 0.0, 0.0), Vector3::zeros());
        // (la Piera's brakes do not lock her wheels here: the handbrake does)
        let handbrake = car.params().driveline.crash_box.is_some() as i32 as f64;
        let braking = Controls { brake: 1.0, handbrake, ..Default::default() };
        hold(&mut car, &braking, if handbrake > 0.0 { 0.6 } else { 0.3 });
        let (v, refusals) = (kmh(&car), car.gearbox().refusals);
        let shaft = shaft(&car);
        if shaft < car.params().driveline.reverse_tolerance() {
            standing[car.params().driveline.crash_box.is_some() as usize] += 1;
        }
        ask_for_reverse(&mut car, &braking);
        let went = reverse_goes_in(&mut car, &braking, 0.9);
        println!("{name}: asked at {v:.0} km/h, the shaft at {shaft:.1} rad/s: reverse in at {went:?}, {:?}", car.gearbox().refusal);
        if went.is_some() || car.gear() != 0 || car.gearbox().refusals == refusals || car.telemetry().shift_refusal != ShiftRefusal::RollingForward.code() {
            wrong.push(format!("{name}: {went:?}, gear {}, refusals {}", car.gear(), car.gearbox().refusals - refusals));
        }
        assert!(v > 40.0, "{name}: {v:.0} km/h is no stop");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(standing[0] > 0 && standing[1] > 0, "{standing:?}: no car's driven wheels were locked: the test shows nothing");
}

/// Coasting, at any speed from a walk up: refused; and once the car stands, the same press puts it in and the car drives back.
#[test]
fn reverse_waits_for_the_car_to_stand() {
    let mut wrong = Vec::new();
    for (name, mut car) in cars() {
        for v in [80.0, 47.0, 20.0, 5.0] {
            car.reset(Vector3::zeros(), 0.0);
            car.shift_neutral();
            car.set_motion(Vector3::new(v / 3.6, 0.0, 0.0), Vector3::zeros());
            hold(&mut car, &Controls::default(), 0.1);
            ask_for_reverse(&mut car, &Controls::default());
            if let Some(at) = reverse_goes_in(&mut car, &Controls::default(), 0.8) {
                wrong.push(format!("{name}: in at {at:.1} km/h, asked at {v}"));
            }
        }
        // (the clutch down, for la Piera's box shifted by hand: her gears must stand too)
        let stop = Controls { brake: 1.0, clutch: 1.0, ..Default::default() };
        hold(&mut car, &stop, 4.0);
        ask_for_reverse(&mut car, &stop);
        hold(&mut car, &stop, 3.0);
        if car.gear() != -1 {
            wrong.push(format!("{name}: standing at {:.2} km/h, gear {}", kmh(&car), car.gear()));
            continue;
        }
        hold(&mut car, &Controls { throttle: 0.6, ..Default::default() }, 3.0);
        if kmh(&car) > -3.0 {
            wrong.push(format!("{name}: in reverse, {:.1} km/h", kmh(&car)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A road that climbs ahead of the car by this much.
struct Slope(f64);

impl Terrain for Slope {
    fn height(&self, x: f64, _z: f64) -> f64 {
        self.0 * x
    }
    fn mu_scale(&self, _x: f64, _z: f64) -> f64 {
        1.0
    }
}

/// Turning round in a narrow street: at a walk in neutral, the brake down, and reverse asked for `lead` seconds before the car stands (a
/// negative one: after). Whether it goes in, without a second press.
fn narrow_street(car: &mut Car, grade: f64, brake: f64, lead: Option<f64>, stands: f64) -> (bool, f64) {
    car.set_terrain(Arc::new(Slope(grade)));
    car.reset(Vector3::zeros(), 0.0);
    car.shift_neutral();
    hold(car, &Controls { brake: 1.0, clutch: 1.0, ..Default::default() }, 1.5);
    if car.params().driveline.crash_box.is_some() && !matches!(car.gearbox().phase, m7_physics::driveline::ShiftPhase::Engaged) {
        // (la Piera's lever goes to neutral first: a press of its own)
        press(car, &Controls { brake: 1.0, clutch: 1.0, ..Default::default() }, false);
    }
    car.set_motion(Vector3::new(15.0 / 3.6, 0.0, 0.0), Vector3::zeros());
    // (the pedal only where the driver shifts by hand)
    let by_hand = car.params().driveline.crash_box.as_ref().is_some_and(|cb| !cb.assist);
    let c = Controls { brake, clutch: by_hand as i32 as f64, ..Default::default() };
    let at = lead.map(|l| ((stands - l) / DT).round() as i32);
    for i in 0..5500 {
        car.step(DT, &Controls { shift_down: at == Some(i), ..c });
        if lead.is_none() && car.telemetry().speed < 0.02 {
            return (false, i as f64 * DT);
        }
        if car.gear() == -1 {
            break;
        }
    }
    (car.gear() == -1, 0.0)
}

/// How early the press may come: a moment before the car stands is early enough for every car, on the level and up and down a slope of 10 %;
/// parked on the slope with the brake down it goes in too. By hand la Piera's gears must match besides, as in every gear of hers.
#[test]
fn a_press_just_before_the_car_stands_is_not_lost() {
    let mut wrong = Vec::new();
    for (name, mut car) in cars() {
        for (grade, brake) in [(0.0, 0.25), (0.1, 0.5), (-0.1, 0.25)] {
            let (_, stands) = narrow_street(&mut car, grade, brake, None, 0.0);
            for lead in [-0.5, 0.3] {
                if !narrow_street(&mut car, grade, brake, Some(lead), stands).0 {
                    wrong.push(format!("{name}: {:+.0} %, brake {brake}: pressed {lead} s before she stands", grade * 100.0));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The lever's push ends with another shift, up or to neutral; asked for again, reverse is pushed for anew.
#[test]
fn another_shift_ends_the_push() {
    for (name, mut car) in cars() {
        let none = Controls::default();
        let rolling = |car: &mut Car| {
            car.reset(Vector3::zeros(), 0.0);
            car.shift_neutral();
            car.set_motion(Vector3::new(30.0 / 3.6, 0.0, 0.0), Vector3::zeros());
            ask_for_reverse(car, &none);
            hold(car, &none, 0.35);
            assert_eq!((car.gear(), car.gearbox().target), (0, -1), "{name}");
            car.gearbox().refusals
        };
        let before = rolling(&mut car);
        press(&mut car, &none, true);
        hold(&mut car, &none, 1.0);
        assert_eq!((car.gear(), car.gearbox().target, car.gearbox().refusals), (0, 0, before), "{name}: up");
        let before = rolling(&mut car);
        car.shift_neutral();
        hold(&mut car, &none, 1.0);
        assert_eq!((car.gear(), car.gearbox().target, car.gearbox().refusals), (0, 0, before), "{name}: neutral");
        let before = rolling(&mut car);
        press(&mut car, &none, false);
        hold(&mut car, &none, 0.35);
        assert_eq!((car.gearbox().target, car.gearbox().refusals), (-1, before), "{name}: down again");
        hold(&mut car, &none, 0.3);
        assert_eq!((car.gear(), car.gearbox().target, car.gearbox().refusals), (0, 0, before + 1), "{name}: its end");
    }
}

/// Rolling backwards, reverse goes in as before; and so does first, except in a box whose shift assist refuses it.
#[test]
fn rolling_backwards_nothing_is_refused_but_by_the_assist() {
    for (name, mut car) in cars() {
        for up in [false, true] {
            car.reset(Vector3::zeros(), 0.0);
            car.shift_neutral();
            car.set_motion(Vector3::new(-10.0 / 3.6, 0.0, 0.0), Vector3::zeros());
            let refusals = car.gearbox().refusals;
            press(&mut car, &Controls::default(), up);
            if car.gearbox().target == 0 {
                press(&mut car, &Controls::default(), up);
            }
            hold(&mut car, &Controls::default(), 3.0);
            // (by hand without synchromesh nothing matches the speeds: neither gear goes in)
            let want = match &car.params().driveline.crash_box {
                None => if up { 1 } else { -1 },
                Some(cb) if cb.assist && !up => -1,
                Some(_) => 0,
            };
            assert_eq!(car.gear(), want, "{name}, up {up}: {:?}, {} refusals", car.gearbox().refusal, car.gearbox().refusals - refusals);
        }
    }
}

/// At a speed between the assist's limit and the gears' own she is refused because she rolls, not because of her wheels.
#[test]
fn the_reason_is_the_cars_speed_when_she_rolls() {
    for (name, mut car) in cars() {
        for v in [2.0, 6.0] {
            car.reset(Vector3::zeros(), 0.0);
            car.shift_neutral();
            car.set_motion(Vector3::new(v / 3.6, 0.0, 0.0), Vector3::zeros());
            ask_for_reverse(&mut car, &Controls::default());
            // (kept at its speed: the slowest would else stand by the end)
            for _ in 0..700 {
                let push = car.chassis_pose().rotation * Vector3::x() * (2e5 * (v / 3.6 - car.telemetry().speed)).clamp(-3000.0, 3000.0);
                car.add_external_force(push, car.cg_position());
                car.step(DT, &Controls::default());
            }
            let refusal = car.gearbox().refusal;
            // (by hand la Piera's gears may just not match: no refusal of this rule's)
            let by_hand = car.params().driveline.crash_box.as_ref().is_some_and(|cb| !cb.assist);
            let unmatched = by_hand && v < 2.5 && refusal == ShiftRefusal::None;
            assert!(car.gear() == -1 || refusal == ShiftRefusal::RollingForward || unmatched, "{name} at {v} km/h: {refusal:?}");
            assert!(car.gear() == 0 || v < 6.0, "{name}: in at {v} km/h");
        }
    }
}

/// The assist waits for the car to slow down with the gears apart: no grinding, with the driven wheels locked and the input shaft stopped too.
#[test]
fn the_assist_does_not_grind_while_it_waits() {
    let mut seen = 0;
    for (name, mut car) in cars().into_iter().filter(|(_, c)| c.params().driveline.crash_box.as_ref().is_some_and(|cb| cb.assist)) {
        car.shift_neutral();
        car.set_motion(Vector3::new(70.0 / 3.6, 0.0, 0.0), Vector3::zeros());
        let stop = Controls { brake: 1.0, handbrake: 1.0, clutch: 1.0, ..Default::default() };
        hold(&mut car, &stop, 0.8);
        assert!(shaft(&car) < car.params().driveline.reverse_tolerance() && kmh(&car) > 20.0, "{name}: {} at {}", shaft(&car), kmh(&car));
        ask_for_reverse(&mut car, &stop);
        for _ in 0..380 {
            car.step(DT, &stop);
            assert_eq!((car.gear(), car.telemetry().grind_rate), (0, 0.0), "{name}");
            // (with both sides standing nothing grinds even while the lever is pushed: it must not be)
            assert!(!matches!(car.gearbox().phase, ShiftPhase::Dog { stage: DogStage::Push, .. }), "{name}: pushed against the gears");
        }
        seen += 1;
    }
    assert!(seen > 0);
}

/// Where the limit lies: under a walk for every car.
#[test]
fn the_limit_is_the_gears_own() {
    for f in folders::driven() {
        let p = CarFile::of_the_repository(&f.key).params();
        let d = &p.driveline;
        let tol = d.reverse_tolerance();
        let of = |shaft: f64, rolling: f64| d.reverse_meshes(Forward { shaft, rolling });
        assert!(of(0.999 * tol, 0.0) && of(0.0, 0.999 * tol) && of(-100.0, -100.0));
        assert!(!of(1.001 * tol, 0.0) && !of(0.0, 1.001 * tol));
        let kmh = tol / d.final_drive * p.tyre_rear.radius.max(p.tyre_front.radius) * 3.6;
        println!("{}: the output shaft at {tol:.1} rad/s, {kmh:.2} km/h", f.label);
        assert!((0.5..5.0).contains(&kmh), "{}: {kmh}", f.label);
    }
}

/// The wheels spun on the spot, the car held on a ground with a twentieth of asphalt's grip, where they turn on for a while: the shaft
/// turns while the car stands, so reverse stays out until they are slow.
#[test]
fn spinning_wheels_keep_reverse_out() {
    let (mut wrong, mut refused) = (Vec::new(), 0);
    for (name, mut car) in cars() {
        car.set_terrain(Arc::new(Flat { mu_scale: 0.05, ..Default::default() }));
        let at = car.cg_position();
        let held = |car: &mut Car, c: &Controls| {
            let (off, v) = (car.cg_position() - at, car.velocity());
            car.add_external_force(Vector3::new(-2e5 * off.x - 2e4 * v.x, 0.0, -2e5 * off.z - 2e4 * v.z), car.cg_position());
            car.step(DT, c);
        };
        for _ in 0..2000 {
            held(&mut car, &Controls { throttle: 1.0, ..Default::default() });
        }
        car.shift_neutral();
        let before = shaft(&car);
        assert!(before > 2.0 * car.params().driveline.reverse_tolerance(), "{name}: the wheels hardly turn");
        for _ in 0..2 {
            // (la Piera's lever remembers the gear it came from: asked twice)
            if car.gearbox().target == 0 {
                held(&mut car, &Controls { shift_down: true, ..Default::default() });
            }
        }
        assert_eq!(car.gearbox().target, -1, "{name}");
        let mut went = None;
        for _ in 0..900 {
            held(&mut car, &Controls::default());
            if car.gear() < 0 {
                went = Some(shaft(&car));
                break;
            }
        }
        let limit = car.params().driveline.reverse_tolerance();
        println!("{name}: the shaft at {before:.0} rad/s, held at {:.2} km/h; reverse in at {went:.2?}, limit {limit:.1}", kmh(&car));
        refused += car.gearbox().refusals;
        if went.is_none() && car.gearbox().refusal != ShiftRefusal::WheelsTurning {
            wrong.push(format!("{name}: {:?}", car.gearbox().refusal));
        }
        if went.is_some_and(|s| s > 1.05 * limit) {
            wrong.push(name);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
    assert!(refused >= 5, "only {refused} refused: the wheels were not turning, and the test shows nothing");
}
