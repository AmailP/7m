//! Which axle locks first as the pedal goes down, and the rear brake valve's figures worked out again.

use m7_physics::nalgebra::Vector3;
use m7_physics::params::CarParams;
use m7_physics::{Car, Controls};

const DT: f64 = 0.001;
const G: f64 = 9.81;
/// What the valves let on beyond the cut-in: assumed for the cars whose own was not found, between the 0.36 of a workshop
/// manual (la Grintosa's own) and the 0.46 an owners' forum relays from one (il Soffione's).
const SHARE: f64 = 0.4;

/// The pedal pressed over five seconds from 100 km/h, in neutral, until a wheel locks: the wheel, and the deceleration then [g].
/// With `held` the steering wheel keeps her heading, as a driver does; without it the wheel stays straight ahead, and the driver's
/// weight on the left turns her a little, which unloads the right rear wheel.
pub fn first_to_lock(p: CarParams, held: bool) -> (usize, f64) {
    let mut car = Car::new(p);
    car.shift_neutral();
    car.set_motion(Vector3::new(100.0 / 3.6, 0.0, 0.0), Vector3::zeros());
    for i in 0..10_000 {
        let brake = (i as f64 * DT * 0.2).min(1.0);
        let nose = car.chassis_pose().rotation * Vector3::x();
        let steer = if held { (2.0 * (-nose.z).atan2(nose.x) + 0.4 * car.angular_velocity().y).clamp(-0.3, 0.3) } else { 0.0 };
        car.step(DT, &Controls { brake, steer, ..Default::default() });
        let t = car.telemetry();
        assert!(t.speed > 3.0, "stopped with no wheel locked");
        if let Some(w) = t.wheels.iter().position(|w| w.spin_speed.abs() < 0.5) {
            println!("  wheel {w} locks first, at pedal {brake:.2}, {:.2} g, {:.0} km/h", -t.long_g, 3.6 * t.speed);
            assert_eq!(car.fault(), None);
            return (w, -t.long_g);
        }
    }
    panic!("no wheel locked");
}

/// The axle of the first wheel to lock, her heading held, on 0.5, 0.6 .. 1.0 of the tyres' grip (locking at about 0.5 to 1 g): a
/// letter each, F or R.
pub fn first_axles(p: &CarParams) -> String {
    [0.5, 0.6, 0.7, 0.8, 0.9, 1.0]
        .map(|grip| {
            let mut p = p.clone();
            for t in [&mut p.tyre_front, &mut p.tyre_rear] {
                t.mux *= grip;
            }
            println!("on {grip} of the grip:");
            if first_to_lock(p, true).0 < 2 { 'F' } else { 'R' }
        })
        .iter()
        .collect()
}

/// The valve's cut-in worked out again from what the files assume: front and rear reach the grip together in a stop of 0.85 g, the
/// driver alone and a full tank. With `follows_the_load`, in proportion to the rear wheels' load. And the law itself, at that stop, gives
/// the rear what it needs. Gives the rear's share of the front's pressure there: what one fixed split set by the same assumption has.
pub fn the_valve_follows_from_its_assumption(car: &Car, follows_the_load: bool) -> f64 {
    the_valve_follows_with_a_share_of(car, follows_the_load, SHARE)
}

/// The same for a car whose valve's share beyond the cut-in is published.
pub fn the_valve_follows_with_a_share_of(car: &Car, follows_the_load: bool, let_on: f64) -> f64 {
    let (p, i) = (car.params(), car.info());
    let v = p.brakes.rear_valve.as_ref().expect("a car with a valve");
    let (z, weight) = (0.85, i.total_mass * G);
    let share = |z: f64| (p.wheelbase / 2.0 - i.cg.x - z * i.cg.y) / p.wheelbase;
    let (front, rear) = (weight * (1.0 - share(z)) / 2.0, weight * share(z) / 2.0);
    // The line pressure at which a wheel's brake holds z of its load.
    let needs = |t: &m7_physics::tyre::TyreParams, load: f64, full: f64| z * load * (t.radius - load / t.k_radial) / full * v.line;
    let (pf, pr) = (needs(&p.tyre_front, front, p.brakes.front_max), needs(&p.tyre_rear, rear, p.brakes.rear_max));
    let there = (pr - let_on * pf) / (1.0 - let_on);
    let (cut_in, per_travel) = if follows_the_load {
        (there * share(0.0) / share(z), there / rear * i.wheel_rate[1])
    } else {
        (there, 0.0)
    };
    println!("at {z} g: rear share {:.4}, front {:.1} bar, rear {:.1} bar, cut-in there {:.1} bar", share(z), pf / 1e5, pr / 1e5, there / 1e5);
    println!("cut-in {:.1} bar (file {:.1}), {:.0} bar/m (file {:.0})", cut_in / 1e5, v.cut_in / 1e5, per_travel / 1e5, v.cut_in_per_travel / 1e5);
    assert_eq!(v.share, let_on);
    assert!((v.cut_in - cut_in).abs() < 0.5e5 && (v.cut_in_per_travel - per_travel).abs() < 0.01 * per_travel + 1.0);
    // (The wheels' travel in that stop: what their springs give back as the load goes.)
    let travel = (rear - weight * share(0.0) / 2.0) / i.wheel_rate[1];
    let passed = v.passed(pf / v.line, travel) * v.line;
    assert!((passed / pr - 1.0).abs() < 0.01, "the law gives {passed} Pa, the rear needs {pr}");
    pr / pf
}

/// The shortest stop from 100 km/h on a steady pedal with no wheel locked, the clutch open, the pedal pressed 0.002 harder each time: metres
/// and pedal. `held` as in `first_to_lock`.
pub fn shortest_unlocked(p: &CarParams, held: bool) -> (f64, f64) {
    let stop = |brake: f64| {
        let mut car = Car::new(p.clone());
        car.shift_neutral();
        car.set_motion(Vector3::new(100.0 / 3.6, 0.0, 0.0), Vector3::zeros());
        let from = car.cg_position();
        for _ in 0..15_000 {
            let nose = car.chassis_pose().rotation * Vector3::x();
            let steer = if held { (2.0 * (-nose.z).atan2(nose.x) + 0.4 * car.angular_velocity().y).clamp(-0.3, 0.3) } else { 0.0 };
            car.step(DT, &Controls { brake, steer, ..Default::default() });
            let t = car.telemetry();
            if t.speed > 3.0 && t.wheels.iter().any(|w| w.spin_speed.abs() < 0.5) {
                return None;
            }
            if t.speed < 0.05 {
                break;
            }
        }
        assert_eq!(car.fault(), None);
        Some((car.cg_position() - from).norm())
    };
    let mut best = (f64::MAX, 0.0);
    // (First in coarse steps, then on from the last pedal that locked nothing.)
    for step in [0.05, 0.01, 0.002] {
        let mut brake = if best.1 == 0.0 { 0.35 } else { best.1 + step };
        while let Some(d) = stop(brake) {
            best = (d, brake);
            brake += step;
            assert!(brake < 1.0, "no wheel locks");
        }
    }
    assert!(best.1 > 0.0, "a wheel locks on a light pedal");
    best
}

/// `shortest_unlocked` with her valve, the heading held and the steering wheel still [m]; printed beside it the same with one fixed
/// split of `share` in the valve's place.
pub fn stops_beside_one_split(p: &CarParams, share: f64) -> [f64; 2] {
    let mut split = p.clone();
    split.brakes.rear_valve = None;
    split.brakes.rear_max *= share;
    [("heading held", true), ("steering wheel still", false)].map(|(what, held)| {
        let ((valve, at), (fixed, fixed_at)) = (shortest_unlocked(p, held), shortest_unlocked(&split, held));
        println!("shortest stop with no wheel locked, {what}: {valve:.1} m at pedal {at:.3}; with one fixed split {fixed:.1} m at {fixed_at:.3}");
        valve
    })
}

/// On a light pedal, below the cut-in, she brakes to the bit as she would without the valve; on a heavy one the rear wheels slip less.
pub fn a_light_pedal_is_let_through(p: &CarParams) {
    let rear = |valve: bool, brake: f64| {
        let mut p = p.clone();
        if !valve {
            p.brakes.rear_valve = None;
        }
        let mut car = Car::new(p);
        car.shift_neutral();
        car.set_motion(Vector3::new(100.0 / 3.6, 0.0, 0.0), Vector3::zeros());
        for _ in 0..300 {
            car.step(DT, &Controls { brake, ..Default::default() });
        }
        let w = car.telemetry().wheels;
        [w[2].fx + w[3].fx, w[2].kappa + w[3].kappa]
    };
    let (light, heavy) = ([true, false].map(|v| rear(v, 0.12)), [true, false].map(|v| rear(v, 0.6)));
    println!("rear tyres' force [N] and slip, with and without the valve: light pedal {light:.3?}, heavy {heavy:.3?}");
    assert_eq!(light[0], light[1]);
    assert!(heavy[0][1] > heavy[1][1] && light[0][0] < -100.0, "{light:?} {heavy:?}");
}
