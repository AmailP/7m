//! The open 4x4 with two live axles (`assets/cars/gipippa/car.ron`): rest state and moments of inertia against a published
//! measurement of a real car, its hardware's figures, steering lock and turning circle, performance beside a period test,
//! braking, handling, side slope, low range, suspension kinematics, energy and step cost. Every test prints its numbers
//! (`-- --nocapture`); the tolerances are stated at each check.
//!
//! The figures it is held to, and their sources, are at the head of the car's file. The steered axle's own mechanics and
//! the low range's are tested in `steered_axle.rs`, on a made-up car.

use m7_physics::nalgebra::{Isometry3, Matrix3, Point3, UnitQuaternion, Vector3};
use m7_physics::params::{CarParams, LeafAxle, Suspension};
use m7_physics::{Car, CarFile, Controls, Terrain, TransferPlace};
use std::f64::consts::PI;
use std::sync::Arc;

mod built;
use built::as_built;

const DT: f64 = 0.001;
const WB: f64 = 2.372;
const MPH: f64 = 0.44704;

fn params() -> CarParams {
    CarFile::of_the_repository("gipippa").params()
}

fn car() -> Car {
    Car::new(params())
}

fn leaves(s: &Suspension) -> &LeafAxle {
    match s {
        Suspension::LeafAxle(a) => a,
        Suspension::SteeredLeafAxle(s) => &s.axle,
        _ => panic!("not on leaf springs"),
    }
}

fn leaves_mut(s: &mut Suspension) -> &mut LeafAxle {
    match s {
        Suspension::LeafAxle(a) => a,
        Suspension::SteeredLeafAxle(s) => &mut s.axle,
        _ => panic!("not on leaf springs"),
    }
}

/// Roll, positive right side down [rad].
fn roll(car: &Car) -> f64 {
    (-(car.chassis_pose().rotation * Vector3::z()).y).asin()
}

/// Lateral acceleration of the car's path [g]. (The telemetry's `lat_g` is an accelerometer's in the car: it feels the lean too.)
fn centripetal_g(car: &Car) -> f64 {
    let t = car.telemetry();
    (t.speed * t.yaw_rate / 9.81).abs()
}

/// Steer (positive to the right) and camber [deg] of a wheel's pose.
fn steer_camber(w: &Isometry3<f64>) -> (f64, f64) {
    let (x, z) = (w.rotation * Vector3::x(), w.rotation * Vector3::z());
    (x.z.atan2(x.x).to_degrees(), z.y.asin().to_degrees())
}

/// The mass, its centre and the moments of inertia of the whole car without its driver, about that centre, beside
/// those measured on a 1983 car. The body's share of the masses was set to them (see the file), so this holds the file to it.
#[test]
fn mass_and_inertia_are_the_measured_cars() {
    let car = car();
    let (p, m) = (car.params(), car.frame_model());
    let mut parts = vec![(m.mass, m.cg, m.inertia)];
    for (n, kg) in [("TM_l", 40.0), ("TS_l", 35.0)] {
        parts.push((-kg, m.nodes[m.def.index(n)].coords, Matrix3::zeros()));
    }
    for a in [leaves(&p.front.suspension), leaves(&p.rear.suspension)] {
        parts.push((a.mass, a.cg, Matrix3::from_diagonal(&a.inertia)));
    }
    let mass: f64 = parts.iter().map(|q| q.0).sum();
    let cg = parts.iter().map(|q| q.1 * q.0).sum::<Vector3<f64>>() / mass;
    let i: Matrix3<f64> = parts
        .iter()
        .map(|&(m, c, i)| {
            let d = c - cg;
            i + (Matrix3::identity() * d.norm_squared() - d * d.transpose()) * m
        })
        .sum();
    let behind = WB / 2.0 - cg.x;
    println!("without driver {mass:.1} kg (1391.2), centre {behind:.3} m behind the front axle (1.217), {:.3} m up (0.664)", cg.y);
    println!("roll {:.0} (486), yaw {:.0} (1986), pitch {:.0} (1872) kg m2", i[(0, 0)], i[(1, 1)], i[(2, 2)]);
    assert!((mass - 1391.2).abs() < 2.0 && (behind - 1.217).abs() < 0.005 && (cg.y - 0.664).abs() < 0.005);
    // (Roll is a miss, 7 % high: the parts stand on the frame's nodes, wider apart than the parts are.)
    for (k, measured, within) in [(0, 486.0, 0.12), (1, 1986.0, 0.03), (2, 1872.0, 0.03)] {
        assert!((i[(k, k)] / measured - 1.0).abs() < within, "{k}: {}", i[(k, k)]);
    }
}

#[test]
fn rest_loads_ride_height_and_clearance() {
    let car = car();
    assert_eq!(car.fault(), None);
    let i = car.info();
    let fz = car.telemetry().wheels.map(|w| w.fz);
    println!("with the driver {:.1} kg, loads {fz:.0?} N, design {:.0?}", i.total_mass, i.design_loads);
    for (f, d) in fz.iter().zip(i.design_loads) {
        assert!((f / d - 1.0).abs() < 0.02, "{f} {d}");
    }
    let origin = car.chassis_pose().translation.y;
    let y: Vec<f64> = (0..4).map(|w| car.wheel_pose(w).translation.y).collect();
    println!("origin {:+.1} mm; wheel centres {y:.4?} m (loaded radius, estimate: 0.350)", 1e3 * origin);
    assert!(origin.abs() < 0.005 && y.iter().all(|y| (y - 0.350).abs() < 0.006));
    // The lowest part is a final drive's housing: 0.156 m from the tube's centre to its foot leaves the manual's 191 mm
    // under a wheel centre at 0.347. The body's lowest point must stand above that.
    let def = &car.frame_model().def;
    let low = car.params().body.contact.points.iter().map(|(n, dy)| car.frame_nodes()[def.index(&format!("{n}_r"))].y + dy).fold(f64::MAX, f64::min);
    println!("body's lowest point {:.0} mm up", 1e3 * (low + origin));
    assert!(low + origin > 0.191);
    // The springs' ride frequencies, from two weak rates: a plausibility band for a utility car on leaves.
    println!("ride frequencies {:.2?} Hz, body {:.0} Nm/deg", i.ride_freq_hz, i.torsional_stiffness);
    assert!(i.ride_freq_hz.iter().all(|f| (1.3..2.0).contains(f)));
}

/// The file's figures that were worked out from hardware, worked out again.
#[test]
fn the_files_figures_follow_from_their_workings() {
    let p = params();
    let close = |a: f64, b: f64, what: &str| {
        println!("{what}: {a:.1} in the file, {b:.1} worked out");
        assert!((a / b - 1.0).abs() < 2e-3, "{what}");
    };
    let area = |d: f64| PI / 4.0 * d * d;
    let line = (500.0 * 4.0 + 0.9 * area(0.203) * 67_000.0) / area(0.0254);
    let front = 2.0 * 0.38 * line * area(0.066) * (0.297 / 2.0 - 0.0225);
    close(p.brakes.front_max, front, "front brake");
    close(p.brakes.rear_max, front * 0.28 / 0.72, "rear brake");
    close(p.brakes.handbrake_max, 3822.0 * 5.0 * 0.127, "hand brake");
    let size = ((0.235 * 0.7335) / (0.145 * 0.5622f64)).sqrt();
    close(p.tyre_front.k_radial, 118_324.607 * 28.0 * 0.068_947_6 / 1.8 * size, "tyre rate");
    close(1e3 * p.tyre_front.radius, 15.0 * 12.7 + 0.75 * 235.0, "tyre radius [mm]");
    // What follows from il Camoscio's like tread: the same share of the section's height, and the lengths with the contact's.
    let his = CarFile::of_the_repository("camoscio").params().tyre_front;
    let (t, section) = (&p.tyre_front, [0.75 * 0.235, 0.8 * 0.145]);
    let load = his.fz0 / his.k_radial / section[1] * section[0] * t.k_radial;
    close(t.fz0, load, "tyre reference load");
    let contact = |t: &m7_physics::tyre::TyreParams, d: f64| (2.0 * t.radius * d - d * d).sqrt();
    let longer = contact(t, t.fz0 / t.k_radial) / contact(&his, his.fz0 / his.k_radial);
    close(1e3 * t.trail0, 1e3 * his.trail0 * longer, "pneumatic trail [mm]");
    let lb_in = 4.448_222 / 0.0254;
    close(leaves(&p.front.suspension).leaf_rate, 144.0 * lb_in, "front leaf");
    close(leaves(&p.rear.suspension).leaf_rate, 214.33 * lb_in, "rear leaf");
    close(1e3 * p.aero.cda, 650.0 * 2.473, "drag area");
    // The share of the load on the rear axle in a stop of 0.85 g, which the rear brakes were set by.
    let i = car().info().clone();
    let share = (WB / 2.0 - i.cg.x - 0.85 * i.cg.y) / WB;
    println!("rear's share of the load at 0.85 g: {share:.3} (0.28)");
    assert!((share - 0.28).abs() < 0.01);
    // First gear in low.
    let low = p.drive.transfer.as_ref().unwrap().low_range.unwrap().ratio;
    close(p.driveline.overall_ratio(1).unwrap() * low, 34.7, "first gear in low, overall");
}

/// Lock against the manual's 30-31 degrees, and the turning circle, driven at walking pace in two-wheel drive, beside
/// its 10.9 m, within 5 %.
#[test]
fn lock_and_turning_circle() {
    let mut car = car();
    let travel = car.params().steering.rack_travel;
    for (rack, name) in [(travel, "right"), (-travel, "left")] {
        let poses = car.wheel_poses_at([0.0; 4], rack).expect("pose");
        let (l, r) = (steer_camber(&poses[0]), steer_camber(&poses[1]));
        println!("full lock {name}: left wheel {:.2} deg, camber {:.1}; right wheel {:.2} deg, camber {:.1}", l.0, l.1, r.0, r.1);
        assert!([l.0, r.0].iter().all(|a| (30.0..31.0).contains(&a.abs()) && a.signum() == rack.signum()));
        // The knuckle's stop ends it with the axle anywhere on its way too, not the drop arm.
        for up in [-0.1, 0.08] {
            let poses = car.wheel_poses_at([up; 4], rack).expect("pose");
            let most = poses[..2].iter().map(|p| steer_camber(p).0.abs()).fold(0.0, f64::max);
            println!("full lock {name}, axle {:+.0} mm: {most:.2} deg", 1e3 * up);
            assert!((most - 30.33).abs() < 0.1, "{name} {up}: {most}");
        }
    }
    for (way, outer) in [(1.0, 0), (-1.0, 1)] {
        as_built(&mut car);
        car.set_motion(Vector3::new(1.5, 0.0, 0.0), Vector3::zeros());
        let (mut lo, mut hi) = (Vector3::repeat(f64::MAX), Vector3::repeat(f64::MIN));
        for i in 0..40_000 {
            let v = car.telemetry().speed;
            car.step(DT, &Controls { steer: way, throttle: (0.3 * (1.5 - v)).clamp(0.0, 0.3), ..Default::default() });
            if i >= 10_000 {
                let at = car.wheel_pose(outer).translation.vector;
                (lo, hi) = (lo.inf(&at), hi.sup(&at));
            }
        }
        assert_eq!(car.fault(), None);
        let (x, z) = (hi.x - lo.x, hi.z - lo.z);
        // (the contact is 0.188 m wide: half of it on each side of the circle)
        println!("way {way:+}: {x:.2} m to the outer front tyre's middle, {:.2} m to its outside (manual 10.9)", x + 0.188);
        assert!((x - z).abs() < 0.05, "not a whole circle: {x} {z}");
        assert!(((x + 0.188) / 10.9 - 1.0).abs() < 0.05, "{x}");
    }
}

/// One front wheel 100 mm up, the steering straight: the axle tilts, both wheels lean with it, and the drag link steers them a
/// little. The tilt by hand: 100 mm over the track.
#[test]
fn one_wheel_up() {
    let car = car();
    let rest = steer_camber(&car.wheel_poses_at([0.0; 4], 0.0).unwrap()[0]);
    for (s, name) in [([0.1, 0.0, 0.0, 0.0], "left"), ([0.0, 0.1, 0.0, 0.0], "right")] {
        let w = car.wheel_poses_at(s, 0.0).expect("pose");
        let (l, r) = (steer_camber(&w[0]), steer_camber(&w[1]));
        println!("{name} wheel 100 mm up: steer {:+.2} / {:+.2} deg, lean {:+.2} / {:+.2} deg", l.0 - rest.0, r.0 - rest.0, l.1, r.1);
        let tilt = (0.1f64 / 1.417).atan().to_degrees();
        assert!((l.1.abs() - tilt).abs() < 0.3 && (r.1.abs() - tilt).abs() < 0.3, "{tilt}");
        // The drag link, level at rest, steers both knuckles alike. By hand: the axle's middle rises 50 mm, and the link's arc
        // draws its ball 50^2 / (2 x 813) = 1.5 mm to the left, 0.5 degrees on the 165 mm arm, whichever wheel rises; the tilt
        // steers to the side of the wheel that rises. Regression bands.
        let steer = l.0 - rest.0;
        let (lo, hi) = if name == "left" { (-1.7, -0.7) } else { (-0.1, 0.9) };
        assert!((lo..hi).contains(&steer) && (steer - (r.0 - rest.0)).abs() < 0.2, "{steer}");
    }
}

/// Flat out from where it is, changing up at `up` rpm; `each(car, t)` ends it.
fn flat_out(car: &mut Car, up: f64, top: i32, t_end: f64, mut each: impl FnMut(&Car, f64) -> bool) {
    let (mut t, mut last) = (0.0, -1.0);
    while t < t_end {
        let shift_up = car.telemetry().rpm > up && (1..top).contains(&car.gear()) && t - last > 0.6;
        if shift_up {
            last = t;
        }
        car.step(DT, &Controls { throttle: 1.0, shift_up, ..Default::default() });
        t += DT;
        if each(car, t) {
            break;
        }
    }
    assert_eq!(car.fault(), None);
}

/// Time to 60 mph and over a quarter mile from rest, and the speed there [s, s, mph].
fn sprint(car: &mut Car, up: f64) -> (f64, f64, f64) {
    let (mut to_60, mut quarter, mut x) = (None, None, 0.0);
    flat_out(car, up, 4, 40.0, |c, t| {
        let v = c.telemetry().speed;
        x += v * DT;
        if to_60.is_none() && v > 60.0 * MPH {
            to_60 = Some(t);
        }
        if x > 402.336 {
            quarter = Some((t, v / MPH));
        }
        quarter.is_some()
    });
    let (quarter, mph) = quarter.unwrap();
    (to_60.unwrap(), quarter, mph)
}

/// Beside a period test of a 1982 car: 0-60 mph 13.7 s, quarter mile 19.0 s at 71 mph (its final drive and tyres are not
/// stated). Once with the game's quick changes and once with a driver's, 0.8 s without drive (assumed), which is the fair
/// comparison: the quarter mile then agrees within 3 %. The time to 60 mph hangs on where the driver changes, which the test does
/// not say: at 4000 rpm third gear lasts past 60 and she is 1.4 s quick; at 3600 the change into fourth comes just before it.
#[test]
fn acceleration_beside_the_period_test() {
    let (to_60, quarter, mph) = sprint(&mut car(), 4000.0);
    println!("the game's changes: 0-60 mph {to_60:.1} s, quarter mile {quarter:.1} s at {mph:.0} mph");
    assert!((10.5..12.0).contains(&to_60) && (17.8..19.0).contains(&quarter), "{to_60} {quarter}");
    let mut p = params();
    p.driveline.upshift_cut = 0.8;
    let (to_60, quarter, mph) = sprint(&mut Car::new(p.clone()), 4000.0);
    println!("a driver's changes: 0-60 mph {to_60:.1} s (13.7), quarter mile {quarter:.1} s at {mph:.0} mph (19.0 at 71)");
    assert!((quarter / 19.0 - 1.0).abs() < 0.03 && (mph / 71.0 - 1.0).abs() < 0.03, "{quarter} {mph}");
    assert!((11.8..13.2).contains(&to_60), "{to_60}");
    let (early, quarter, mph) = sprint(&mut Car::new(p), 3600.0);
    println!("changing at 3600 rpm: 0-60 mph {early:.1} s, quarter mile {quarter:.1} s at {mph:.0} mph");
    assert!((early / 13.7 - 1.0).abs() < 0.05 && (quarter / 19.0 - 1.0).abs() < 0.03, "{early} {quarter}");
}

/// Top speed in fourth and in fifth, the overdrive, which is slower. No period figure was found: regression bands.
#[test]
fn top_speed() {
    let mut car = car();
    flat_out(&mut car, 4000.0, 4, 90.0, |_, _| false);
    let fourth = (car.gear(), 3.6 * car.telemetry().speed, car.telemetry().rpm);
    car.step(DT, &Controls { throttle: 1.0, shift_up: true, ..Default::default() });
    flat_out(&mut car, 4000.0, 5, 60.0, |_, _| false);
    let fifth = (car.gear(), 3.6 * car.telemetry().speed, car.telemetry().rpm);
    println!("top speed: gear, km/h, rpm {fourth:.0?} {fifth:.0?}");
    assert_eq!((fourth.0, fifth.0), (4, 5));
    assert!((143.0..157.0).contains(&fourth.1) && (134.0..149.0).contains(&fifth.1));
}

/// No period figure found: a plausibility band, about 0.65 to 1.0 g. Both axles lock at the full pedal.
#[test]
fn braking_from_100() {
    let mut car = car();
    let mut best = f64::MAX;
    for pedal in [0.5, 0.6, 0.7, 0.8, 1.0] {
        as_built(&mut car);
        car.shift_neutral();
        car.set_motion(Vector3::new(100.0 / 3.6, 0.0, 0.0), Vector3::zeros());
        let x0 = car.cg_position();
        let mut locked = [false; 4];
        for _ in 0..15_000 {
            car.step(DT, &Controls { brake: pedal, ..Default::default() });
            let t = car.telemetry();
            if t.speed < 0.05 {
                break;
            }
            for (l, w) in locked.iter_mut().zip(&t.wheels) {
                *l |= t.speed > 3.0 && w.spin_speed.abs() < 0.5;
            }
        }
        let d = (car.cg_position() - x0).norm();
        println!("pedal {pedal:.1}: {d:.1} m, locked {locked:?}");
        best = best.min(d);
    }
    assert_eq!(car.fault(), None);
    assert!((39.0..60.0).contains(&best), "{best}");
}

/// On `steer` of lock with slowly rising speed: understeer at the road wheels, understeer at the steering wheel (what the drag
/// link steers as she leans counts, in degrees of the road wheels) and roll per g, between 0.1 and 0.35 g [deg/g], and the
/// highest lateral acceleration, over about a second [g].
fn circle(steer: f64) -> [f64; 4] {
    let mut car = car();
    car.set_motion(Vector3::new(4.0, 0.0, 0.0), Vector3::zeros());
    let (mut ie, mut last, mut avg, mut limit) = (0.0, -1.0, 0.0, 0.0f64);
    let mut lin = Vec::new();
    // (until she no longer gathers speed: the inner rear wheel spins, or she slides)
    for i in 0..130_000 {
        let t = i as f64 * DT;
        let e = 4.0 + 0.12 * t - car.telemetry().speed;
        if e > 1.0 {
            break;
        }
        ie = (ie + e * DT).clamp(-2.0, 2.0);
        let shift_up = car.telemetry().rpm > 3200.0 && car.gear() < 4 && t - last > 1.0;
        if shift_up {
            last = t;
        }
        car.step(DT, &Controls { steer: -steer, throttle: (0.2 + 0.5 * e + 0.3 * ie).clamp(0.0, 1.0), shift_up, ..Default::default() });
        let g = centripetal_g(&car);
        avg += (g - avg) * DT;
        limit = limit.max(avg);
        let tl = car.telemetry();
        if t > 3.0 && i % 50 == 0 && (0.1..0.35).contains(&avg) {
            let turn = tl.yaw_rate.signum();
            lin.push((avg, turn * (tl.road_wheel_angle - WB * tl.yaw_rate / tl.speed), turn * roll(&car), -turn * WB * tl.yaw_rate / tl.speed));
        }
    }
    assert_eq!(car.fault(), None);
    let slope = |f: fn(&(f64, f64, f64, f64)) -> f64| {
        let n = lin.len() as f64;
        let (mx, my) = (lin.iter().map(|p| p.0).sum::<f64>() / n, lin.iter().map(f).sum::<f64>() / n);
        (lin.iter().map(|p| (p.0 - mx) * (f(p) - my)).sum::<f64>() / lin.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>()).to_degrees()
    };
    let t = car.telemetry();
    println!("{steer} of lock: understeer {:.2} deg/g, at the steering wheel {:.2}, roll {:.2} deg/g, limit {limit:.2} g; at the end {:.1} m/s, loads {:.0?}", slope(|p| p.1), slope(|p| p.3), slope(|p| p.2), t.speed, t.wheels.map(|w| w.fz));
    [slope(|p| p.1), slope(|p| p.3), slope(|p| p.2), limit]
}

/// No period figures found: regression bands around what the model gives.
/// The springs without the leaves' twist would give 20 deg/g; the bounds of the twist's calculation 13 and 17.
#[test]
fn steady_state_cornering() {
    let [understeer, at_the_wheel, phi, _] = circle(0.2);
    let limit = [0.4, 0.6].map(|s| circle(s)[3]);
    assert!((0.05..0.6).contains(&understeer) && (13.5..16.5).contains(&phi), "{understeer} {phi}");
    assert!((1.8..3.0).contains(&at_the_wheel), "{at_the_wheel}");
    assert!(limit.iter().all(|g| (0.62..0.80).contains(g)), "{limit:?}");
}

/// A plane that falls to the right by `side` and rises ahead by `ahead` (tangents), on dry tarmac.
struct Plane {
    side: f64,
    ahead: f64,
}

impl Terrain for Plane {
    fn height(&self, x: f64, z: f64) -> f64 {
        self.ahead * x - self.side * z
    }
}

/// Standing across a slope that steepens by half a degree a second, brakes on, until the upper wheels carry nothing. By
/// hand a rigid car tips at the half track over the mass centre's height, 1.4085 / 2 / 0.67 = 46 degrees; on its springs it leans
/// out and tips earlier. Tarmac's grip ends sooner, at about 41 degrees, so the tyres are given all the grip they need.
/// (Nearest measured figure: a ratio of 0.825, 39.5 degrees, on a tilt table for a 1981 car, four aboard and laden to its full
/// weight, on narrower tracks.)
#[test]
fn side_slope() {
    let mut p = params();
    for t in [&mut p.tyre_front, &mut p.tyre_rear] {
        t.muy = 3.0;
        t.muy_load = 0.0;
    }
    let mut car = Car::new(p);
    let mut tips = None;
    for i in 0..100_000 {
        let deg = i as f64 * DT * 0.5;
        if i % 20 == 0 {
            car.set_terrain(Arc::new(Plane { side: deg.to_radians().tan(), ahead: 0.0 }));
        }
        car.step(DT, &Controls { brake: 1.0, handbrake: 1.0, ..Default::default() });
        let w = &car.telemetry().wheels;
        if i % 10_000 == 0 {
            println!("{deg:.0} degrees: body leans {:.1} more, upper wheels carry {:.0} N", roll(&car).to_degrees() - deg, w[0].fz + w[2].fz);
        }
        if w[0].fz + w[2].fz < 1.0 {
            tips = Some(deg);
            break;
        }
    }
    assert_eq!(car.fault(), None);
    let tips = tips.expect("never tipped");
    println!("tips at {tips:.1} degrees");
    assert!((37.0..43.5).contains(&tips), "{tips}");
}

/// How far the car climbs in 8 s from rest, first gear, on a slope of `grade` [m].
fn climb(grade: f64, place: TransferPlace) -> f64 {
    let mut car = car();
    car.set_terrain(Arc::new(Plane { side: 0.0, ahead: grade }));
    car.set_transfer_place(place);
    let at = car.chassis_pose().translation.vector;
    car.set_pose(at + Vector3::new(0.0, 0.01, 0.0), UnitQuaternion::from_axis_angle(&Vector3::z_axis(), grade.atan()));
    for _ in 0..2000 {
        car.step(DT, &Controls { brake: 1.0, handbrake: 1.0, ..Default::default() });
    }
    let x0 = car.cg_position().x;
    for i in 0..8000 {
        car.step(DT, &Controls { throttle: (i as f64 * DT / 1.5).min(0.6), ..Default::default() });
    }
    assert_eq!(car.fault(), None);
    (car.cg_position().x - x0) * (1.0 + grade * grade).sqrt()
}

/// Dry tarmac: with both axles driven in low, grip sets the limit (0.92 at the reference load, less on open differentials);
/// the driven rear axle alone gives up sooner.
#[test]
fn low_range_climbs_to_the_grip() {
    let mut steepest = [0.0; 2];
    for grade in [0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9] {
        let d = [climb(grade, TransferPlace::High2), climb(grade, TransferPlace::Low4)];
        println!("{:.0} %: rear drive {:+.1} m, both axles in low {:+.1} m", 100.0 * grade, d[0], d[1]);
        for (s, d) in steepest.iter_mut().zip(d) {
            if d > 1.0 {
                *s = grade;
            }
        }
    }
    println!("steepest climbed: rear drive {}, low {}", steepest[0], steepest[1]);
    assert!(steepest[1] >= 0.6 && steepest[1] > steepest[0]);
}

/// At idle in first gear, low range, the clutch closed: the engine's 680 rpm over 34.7, on a rolling radius of about 0.36 m, is 2.66 km/h.
#[test]
fn walks_at_idle_in_low() {
    let mut car = car();
    car.set_transfer_place(TransferPlace::Low4);
    car.set_motion(Vector3::new(0.8, 0.0, 0.0), Vector3::zeros());
    for _ in 0..8000 {
        car.step(DT, &Controls::default());
    }
    let t = car.telemetry();
    println!("{:.2} km/h at {:.0} rpm", 3.6 * t.speed, t.rpm);
    assert!((3.6 * t.speed * 680.0 / t.rpm - 2.66).abs() < 0.1);
}

/// In the air with nothing damped, the springs' and the car's energy stays what it was while the axles work.
#[test]
fn energy_is_conserved() {
    let mut p = params();
    p.n_flex = 0;
    for c in [&mut p.front_coilover, &mut p.rear_coilover] {
        c.bump_damping = 0.0;
        c.rebound_damping = 0.0;
    }
    for s in [&mut p.front.suspension, &mut p.rear.suspension] {
        leaves_mut(s).interleaf_friction = 0.0;
    }
    p.driveline.spin_loss = 0.0;
    p.aero.cda = 0.0;
    let mut car = Car::new(p);
    car.shift_neutral();
    car.set_pose(Vector3::new(0.0, 60.0, 0.0), UnitQuaternion::identity());
    car.set_motion(Vector3::new(15.0, 0.0, 0.0), Vector3::new(0.8, 0.3, 0.5));
    let e = |c: &Car| c.energy() + c.stored_energy();
    let e0 = e(&car);
    let (mut lo, mut hi, mut swing) = (e0, e0, 0.0f64);
    for _ in 0..1500 {
        car.step(DT, &Controls::default());
        (lo, hi, swing) = (lo.min(e(&car)), hi.max(e(&car)), swing.max(car.stored_energy()));
    }
    assert_eq!(car.fault(), None);
    println!("{e0:.1} J, range {:.4} J, stored up to {swing:.1} J", hi - lo);
    assert!(hi - lo < 1e-3 * swing);
}

/// The leaves' twist against its hand calculation: the standing car is pushed over by a couple, one way and the other, and
/// each axle's moment, read from its wheels' loads, set against the body's roll relative to that axle. Between the car with
/// the twist and without, leaning alike (hence the two couples), the slope differs by the file's figure. The springs alone
/// come out up to 7 % over 2 k s2, the same in both: the axle's load, held at the roll centre above the seats, and the axle's own
/// tilt on its tyres add a moment that goes with the weight (at a tenth of gravity the excess is under 1 %).
#[test]
fn the_leaves_twist_adds_its_moment() {
    let slopes = |twist: bool| {
        let mut p = params();
        p.n_flex = 0;
        for s in [&mut p.front.suspension, &mut p.rear.suspension] {
            let a = leaves_mut(s);
            a.interleaf_friction = 0.0;
            a.leaf_twist *= f64::from(twist);
        }
        let mut car = Car::new(p);
        // [axle]: (moment [Nm], relative roll [rad]) at each push
        let at = (if twist { [1500.0, -1500.0] } else { [1120.0, -1120.0] }).map(|couple: f64| {
            as_built(&mut car);
            for _ in 0..6000 {
                let c = car.cg_position();
                let f = Vector3::new(0.0, couple, 0.0);
                car.add_external_force(f, c + Vector3::new(0.0, 0.0, -0.5));
                car.add_external_force(-f, c + Vector3::new(0.0, 0.0, 0.5));
                car.step(DT, &Controls { brake: 1.0, ..Default::default() });
            }
            [0, 1].map(|a| {
                let (l, r) = (car.wheel_pose(2 * a).translation.vector, car.wheel_pose(2 * a + 1).translation.vector);
                let w = &car.telemetry().wheels;
                let track = r.z - l.z;
                (0.5 * track * (w[2 * a + 1].fz - w[2 * a].fz), roll(&car) - ((l.y - r.y) / track).atan())
            })
        });
        assert_eq!(car.fault(), None);
        [0, 1].map(|a| (at[0][a].0 - at[1][a].0) / (at[0][a].1 - at[1][a].1))
    };
    let (with, without) = (slopes(true), slopes(false));
    let p = params();
    for (a, s) in [&p.front.suspension, &p.rear.suspension].into_iter().enumerate() {
        let la = leaves(s);
        let springs = 2.0 * la.leaf_rate * la.seat.z * la.seat.z;
        println!("axle {a}: {:.0} Nm/rad on the springs ({springs:.0} by hand), {:.0} more with the twist ({:.0} in the file)", without[a], with[a] - without[a], la.leaf_twist);
        assert!((without[a] / springs - 1.0).abs() < 0.07);
        assert!(((with[a] - without[a]) / la.leaf_twist - 1.0).abs() < 0.03);
    }
}

/// Straight on at 40 m/s, close to her top speed, a short push from the side: she comes back without a weave. It hangs
/// on the drag link's height, an estimate: with its balls 25 and 75 mm higher she steers half a degree per degree of roll and
/// weaves for ten seconds and more. The leaves' twist, at either bound of its calculation, changes little.
#[test]
fn a_push_at_speed_dies_away() {
    let mut car = car();
    for _ in 1..4 {
        car.step(DT, &Controls { shift_up: true, ..Default::default() });
        for _ in 0..600 {
            car.step(DT, &Controls::default());
        }
    }
    car.set_motion(Vector3::new(40.0, 0.0, 0.0), Vector3::zeros());
    let (mut ie, mut early, mut late) = (0.0, 0.0f64, 0.0f64);
    for i in 0..14_000 {
        let e = 40.0 - car.telemetry().speed;
        ie = (ie + e * DT).clamp(-2.0, 2.0);
        if (2000..2200).contains(&i) {
            let at = car.cg_position();
            car.add_external_force(Vector3::new(0.0, 0.0, 2500.0), at);
        }
        car.step(DT, &Controls { throttle: (0.3 + 0.5 * e + 0.3 * ie).clamp(0.0, 1.0), ..Default::default() });
        let r = car.telemetry().yaw_rate.abs();
        match i {
            2200..=5000 => early = early.max(r),
            11_200..=14_000 => late = late.max(r),
            _ => {}
        }
    }
    println!("yaw rate up to {early:.3} rad/s after the push, {late:.3} nine seconds on");
    assert_eq!(car.fault(), None);
    assert!(late < 0.4 * early, "{early} {late}");
}

/// Lifting off, and lifting off with a light brake, in a steady bend, the steering wheel held for twelve seconds after.
///
/// At 0.5 g she holds at 43 km/h in 2nd, on lifting off at 72 in 3rd, and with the brake at 68. The edge is close and sharp: with
/// the brake it is 14 degrees at 72 km/h and a spin at 76, on lifting off a spin at 90 in 3rd. Those are printed and not held to:
/// no measured handling was found, and a small change of an estimate moves them far (`docs/design.md`).
#[test]
fn lift_off_in_a_bend() {
    let run = |v: f64, gear: i32, brake: f64| {
        let mut car = car();
        for _ in 1..gear {
            car.step(DT, &Controls { shift_up: true, ..Default::default() });
            for _ in 0..600 {
                car.step(DT, &Controls::default());
            }
        }
        car.set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
        let slip = |car: &Car| {
            let v = car.chassis_pose().rotation.inverse() * car.velocity();
            v.z.atan2(v.x).to_degrees().abs()
        };
        let (mut steer, mut ie, mut g, mut before, mut after, mut lean) = (0.0f64, 0.0f64, 0.0, 0.0, 0.0f64, 0.0f64);
        for i in 0..22_000 {
            let c = if i < 10_000 {
                g = centripetal_g(&car).abs();
                let want = 0.5 * (i as f64 / 6000.0).min(1.0);
                steer = (steer + 0.0004 * (want - g)).clamp(0.0, 1.0);
                let e = v - car.telemetry().speed;
                ie = (ie + e * DT).clamp(-2.0, 2.0);
                before = slip(&car);
                Controls { steer, throttle: (0.2 + 0.5 * e + 0.3 * ie).clamp(0.0, 1.0), ..Default::default() }
            } else {
                Controls { steer, brake, ..Default::default() }
            };
            car.step(DT, &c);
            if i >= 10_000 && car.telemetry().speed > 3.0 {
                after = after.max(slip(&car));
                lean = lean.max(roll(&car).to_degrees().abs());
            }
        }
        assert_eq!(car.fault(), None);
        println!("{:.0} km/h, {g:.2} g, lift off with brake {brake}: body slip {before:.1} deg, then up to {after:.1}, roll up to {lean:.1} deg", 3.6 * v);
        assert!((g - 0.5).abs() < 0.02 && before < 5.0, "not steady: {g} {before}");
        // (She tips at 41 degrees of slope.)
        assert!(lean < 16.0 || after > 20.0, "{lean}");
        after
    };
    for brake in [0.0, 0.15] {
        let slip = run(12.0, 2, brake);
        assert!(slip < 5.0, "{slip}");
        let slip = run(if brake > 0.0 { 19.0 } else { 20.0 }, 3, brake);
        assert!(slip < 8.0, "{slip}");
    }
    for (v, brake) in [(20.0, 0.15), (21.0, 0.15), (25.0, 0.0)] {
        run(v, 3, brake);
    }
}

#[test]
fn step_cost_against_scheggia() {
    let run = |mut car: Car| {
        let n = if std::env::var_os("M7_PERF_ASSERT").is_some() { 20_000 } else { 2_000 };
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            car.step(DT, &Controls { throttle: 0.6, steer: 0.2, ..Default::default() });
        }
        assert_eq!(car.fault(), None);
        t0.elapsed().as_secs_f64() / n as f64 * 1e6
    };
    let roadster = run(Car::new(CarFile::of_the_repository("scheggia").params()));
    let out = run(car());
    println!("step cost: la Scheggia {roadster:.1} us, la Gipippa {out:.1} us; 1 kHz real time needs < 1000 us");
    // (A timing: asserted only with M7_PERF_ASSERT set, on an idle machine.)
    assert!(std::env::var_os("M7_PERF_ASSERT").is_none() || out < 200.0);
}

#[test]
fn rough_driving_stays_finite() {
    let mut car = car();
    for i in 0..30_000 {
        let t = i as f64 * DT;
        match i {
            10_000 => car.set_transfer_place(TransferPlace::High4),
            20_000 => car.set_transfer_place(TransferPlace::Low4),
            _ => {}
        }
        // (a push on the hoop now and then)
        if i % 5000 < 50 {
            let at = car.cg_position();
            car.add_external_force(Vector3::new(0.0, 0.0, 8000.0), Point3::new(at.x, at.y + 0.5, at.z));
        }
        let c = Controls {
            steer: 0.4 * (t * 1.3).sin(),
            throttle: if (t * 0.7).sin() > 0.0 { 1.0 } else { 0.0 },
            brake: if (t * 0.7).sin() < -0.6 { 1.0 } else { 0.0 },
            shift_up: i % 4000 == 1000 && car.gear() < 3,
            shift_down: i % 4000 == 3000,
            ..Default::default()
        };
        car.step(DT, &c);
    }
    assert_eq!(car.fault(), None);
    assert!(car.state().iter().all(|v| v.is_finite()));
}
