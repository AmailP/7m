//! La Cassapanca, the long rear-drive estate (`assets/cars/cassapanca/car.ron`): masses and rest state, the file's worked-out
//! figures, steering, her live axle's motion, performance beside its published figures, engines and tyres, braking, handling, a full
//! load, energy, step cost. Every test prints its numbers (`-- --nocapture`). The sources are at the head of the car's file. The axle's
//! kind has tests of its own (`tests/panhard_axle.rs`).
//!
//! What only a run can tell is held to a band of the list below. A band is a regression band around what the model gives, with the
//! published figure beside it: a miss stays a miss, and neither the band nor the car's file is moved to hide it.

use m7_physics::nalgebra::{Point3, Vector3};
use m7_physics::params::{CarParams, Suspension};
use m7_physics::{springs, Car, CarFile, Controls};
use std::f64::consts::PI;

#[allow(dead_code)] // (her valve's cut-in is a published one: she needs nothing of what works one out)
mod brakes;
mod built;
use built::as_built;
mod sprint;
use sprint::{flat_out, from_rest, with_change};

const DT: f64 = 0.001;
const WB: f64 = 2.65;
const G: f64 = 9.81;

/// Lowest and highest value of a result: what she did when she was made, not a fit to the period figure beside it.
type Band = (f64, f64);

/// Body's torsional stiffness [Nm/deg]. No figure found; la Peperina's road car, on the same sections, has about 9000.
const TORSION: Band = (9800.0, 10350.0);
/// Ride frequencies with the driver alone, on the springs (the tyres left out) [Hz]. No figure found; by hand 0.98 and 1.50.
const RIDE_FRONT: Band = (0.96, 1.01);
const RIDE_REAR: Band = (1.46, 1.53);
/// Circle to the outer front tyre's outside [m]. Owner's manual: 9.8 between kerbs. A miss of 0.7 m, with the lock that the service
/// manual's turns and ratio give: 10.3 to 10.4 by hand
/// wherever the joints stand, so the lock makes the miss.
const TURNING_CIRCLE: Band = (10.3, 10.8);
/// Height of the rear roll centre [mm]. By hand 335: the Panhard rod's height, which is an estimate.
const ROLL_CENTRE_REAR: Band = (330.0, 340.0);
/// Top speed [km/h]. With her own engine: 171 to 180 in tables without a source; 174 a maker's claim at second hand (a forum), body not
/// said; no named road test found. With the 2.3hc: 180 on an enthusiast's page without a source, for the estate with the 129 PS engine
/// before it: 7 over.
const TOP_115: Band = (176.0, 182.0);
const TOP_131: Band = (184.0, 190.0);
/// 0-100 km/h with a driver's changes [s]. With her own engine: 12.0 to 13.0 in tables without a source, whose way of changing is not
/// said: she is among them (with the game's quick changes 12.0); one of them has 11.8 to 60 mph. A named road test of the
/// estate says only more than 13.5, with an automatic. With the 2.3hc: 11.4 on the enthusiast's page above: 0.7 slower.
/// The bands moved on 30 December 2026 with the shared driver of `sprint`, whose changes take 0.84 s in all; the car is as before.
const TO_100_115: Band = (12.43, 13.2);
const TO_100_131: Band = (11.73, 12.46);
/// Standing kilometre with a driver's changes [s]. No figure found.
const KILOMETRE_115: Band = (32.95, 34.98);
/// Shortest stop from 100 km/h on one steady pedal [m]. A road test of 1975 of a saloon of her family: 180 ft from 60 mph (a search's
/// extract), 58.8 m from 100 km/h by the square of the speed. A named road test of an estate, made in 2009: 39.1, its year and tyres
/// not said, on whatever tyres were sold then. She is 6.2 longer than that one: a miss, stated; tyres with a fifth more grip than hers of
/// 1987 would make it (the design note). The band moved from 48.2 with one fixed split to 45.3 with the valve of the workshop manual.
const STOP_185: Band = (43.5, 47.1);
const STOP_70: Band = (43.6, 47.2);
/// Deceleration at which the first wheel locks, the pedal pressed slowly [g]. No figure found.
const FIRST_LOCK: Band = (0.89, 0.97);
/// On a radius of 40 m: highest lateral acceleration [g], understeer [deg/g] and roll [deg/g] from 0.1 to 0.4 g. No figures
/// found; plausible for the kind, our estimate: 5 to 10 deg/g of roll. By hand 10.9: springs and bar 9.2, tyres 1.7.
const LIMIT_185: Band = (0.66, 0.73);
const LIMIT_70: Band = (0.66, 0.73);
const UNDERSTEER: Band = (1.11, 1.41);
const ROLL: Band = (10.5, 11.5);
/// Largest body slip after lifting off, and after lifting off with a light brake, at 0.5 g and 79 km/h [deg]. No figure found.
const LIFT_OFF: Band = (2.6, 4.4);
const LIFT_OFF_BRAKING: Band = (3.6, 5.9);

const BANDS: [(&str, Band); 19] = [
    ("TORSION", TORSION),
    ("RIDE_FRONT", RIDE_FRONT),
    ("RIDE_REAR", RIDE_REAR),
    ("TURNING_CIRCLE", TURNING_CIRCLE),
    ("ROLL_CENTRE_REAR", ROLL_CENTRE_REAR),
    ("TOP_115", TOP_115),
    ("TOP_131", TOP_131),
    ("TO_100_115", TO_100_115),
    ("TO_100_131", TO_100_131),
    ("KILOMETRE_115", KILOMETRE_115),
    ("STOP_185", STOP_185),
    ("STOP_70", STOP_70),
    ("FIRST_LOCK", FIRST_LOCK),
    ("LIMIT_185", LIMIT_185),
    ("LIMIT_70", LIMIT_70),
    ("UNDERSTEER", UNDERSTEER),
    ("ROLL", ROLL),
    ("LIFT_OFF", LIFT_OFF),
    ("LIFT_OFF_BRAKING", LIFT_OFF_BRAKING),
];

/// Print a result beside its band and hold it to the band.
fn held(name: &str, value: f64) {
    let (_, (lo, hi)) = BANDS.iter().find(|(n, _)| *n == name).expect("a band of the list");
    println!("{name}: {value:.3} ({lo} to {hi})");
    assert!((*lo..*hi).contains(&value), "{name}: {value}");
}

fn file() -> CarFile {
    CarFile::of_the_repository("cassapanca")
}

fn params() -> CarParams {
    file().params()
}

fn car() -> Car {
    Car::new(params())
}

/// The car on a tyre set with one of its engines.
fn fitted(tyres: &str, engine: &str) -> CarParams {
    let file = file();
    let mut p = file.params_on(tyres).expect("a tyre set of hers");
    p.engine = file.engine(engine).expect("an engine of hers").clone();
    p
}

/// Roll, positive right side down [rad].
fn roll(car: &Car) -> f64 {
    (-(car.chassis_pose().rotation * Vector3::z()).y).asin()
}

/// Lateral acceleration of the car's path [g].
fn centripetal_g(car: &Car) -> f64 {
    let t = car.telemetry();
    (t.speed * t.yaw_rate / G).abs()
}

/// Angle between where the body points and where it goes [deg].
fn body_slip(car: &Car) -> f64 {
    let v = car.chassis_pose().rotation.inverse() * car.velocity();
    v.z.atan2(v.x).to_degrees().abs()
}

/// Owner's manual: 1376 kg, taken as with a full tank and without driver; with one of 75 kg 1451. The front's share, 50.4 %, is what
/// the list of masses gives (worked out by hand); a forum has "around 55/45" for a car of the family.
#[test]
fn mass_and_corner_weights() {
    let car = car();
    assert_eq!(car.fault(), None);
    let i = car.info();
    let fz = car.telemetry().wheels.map(|w| w.fz);
    let total: f64 = fz.iter().sum();
    let front = (fz[0] + fz[1]) / total;
    println!("total {:.2} kg, sprung {:.2}, unsprung {:.2}; frame {:.2} + {:.2}", i.total_mass, i.sprung_mass, i.unsprung_mass, i.frame_tube_mass, i.frame_panel_mass);
    println!("mass centre {:.3?}; loads {fz:.0?} N, design {:.0?}; front {:.1} %, left {:.1} %", i.cg, i.design_loads, 100.0 * front, 100.0 * (fz[0] + fz[2]) / total);
    println!("track over twice the mass centre's height {:.2} (1.37 for the saloon of the family)", (1.43 + 1.36) / 4.0 / i.cg.y);
    assert!((i.total_mass - (1376.0 + 75.0)).abs() < 0.5, "{}", i.total_mass);
    assert!((i.unsprung_mass - (2.0 * 40.0 + 120.0)).abs() < 0.01);
    assert!((front - 0.504).abs() < 0.005, "{front}");
    for (f, d) in fz.iter().zip(i.design_loads) {
        assert!((f / d - 1.0).abs() < 0.02, "{f} {d}");
    }
}

/// She stands as the file says: wheel centres, and the sill's underside at the 235 mm of the design note.
#[test]
fn ride_height_and_ride_frequencies() {
    let car = car();
    let p = car.params();
    let i = car.info();
    let origin = car.chassis_pose().translation.y;
    assert!(origin.abs() < 0.005, "{origin}");
    for (w, y) in [(0, 0.3014), (2, 0.3039)] {
        // (each side carries its own load: the driver sits on the left)
        let mean = 0.5 * (car.wheel_pose(w).translation.y + car.wheel_pose(w + 1).translation.y);
        println!("axle of wheel {w}: centres {:.1} mm up (file {:.1})", 1e3 * mean, 1e3 * y);
        assert!((mean - y).abs() < 0.003, "{mean}");
    }
    let def = &car.frame_model().def;
    let height = |name: &str| {
        let (_, dy) = p.body.contact.points.iter().find(|(n, _)| n.as_str() == name).expect("a contact point");
        car.frame_nodes()[def.index(&format!("{name}_r"))].y + dy + origin
    };
    let (front, rear) = (height("BB"), height("SR"));
    println!("sill {:.0} mm up in front, {:.0} behind", 1e3 * front, 1e3 * rear);
    assert!([front, rear].iter().all(|h| (h - 0.235).abs() < 0.006), "{front} {rear}");
    println!("wheel rates {:.0?} N/m, motion ratios {:.3?}", i.wheel_rate, i.motion_ratio);
    held("RIDE_FRONT", i.ride_freq_hz[0]);
    held("RIDE_REAR", i.ride_freq_hz[1]);
    held("TORSION", i.torsional_stiffness);
}

/// The file's worked-out figures, worked out again from the sizes its comments give.
#[test]
fn the_files_figures_follow_from_their_workings() {
    let file = file();
    let p = file.params();
    let close = |what: &str, a: f64, b: f64| {
        println!("{what}: {a:.5} in the file, {b:.5} worked out");
        assert!((a / b - 1.0).abs() < 2e-3, "{what}: {a} {b}");
    };
    close("wheelbase", p.wheelbase, WB);
    let area = |d: f64| PI / 4.0 * d * d;
    let line = 100e5;
    // (Four pistons, two on each of the disc's faces; behind, two, one on each.)
    close("front brake", p.brakes.front_max, 2.0 * 0.38 * line * 2.0 * area(0.038) * 0.1075);
    close("rear brake at the full line pressure", p.brakes.rear_max, 2.0 * 0.38 * line * area(0.038) * 0.118);
    let valve = p.brakes.rear_valve.as_ref().unwrap();
    close("line pressure", valve.line, line);
    assert_eq!((valve.cut_in, valve.share), (50e5, 0.4), "50 bar: workshop manual; the share is assumed");
    // (The rule that works out the cut-ins of the cars without a published one gives her 54.3 bar, 9 % over the manual's: trial.)
    // The line pressure is that of a firm push on the pedal: lever, servo, master cylinder.
    let push = line * area(0.0223) / 4.3 / 3.75;
    println!("pedal for the line pressure: {push:.0} N");
    assert!((200.0..300.0).contains(&push), "{push}");
    close("hand brake", p.brakes.handbrake_max, 400.0 * 7.0 * 0.7 / 2.0 * 3.9 * 2.0 * 0.08);
    close("rack [m/rad]", p.steering.rack_per_rad, 0.055 / (2.0 * PI));
    close("rack's travel", p.steering.rack_travel, 3.5 / 2.0 * 0.055);
    close("drag area", p.aero.cda, 0.45 * 2.12);
    close("clutch", p.driveline.clutch_capacity, 2.0 * 0.35 * 4500.0 * 0.09);
    // Owner's manual: 42.0 km/h per 1000 rpm in fifth, read as on the saloon's 185/70 R14 (inferred: the 185 R14
    // would give over 2 km/h more; the rolling radius 0.97 of the free one, estimate).
    let per_1000 = 1000.0 / 60.0 * 2.0 * PI * 0.97 * 0.3073 * 3.6 / (p.driveline.ratios[4] * p.driveline.final_drive);
    println!("fifth, 185/70 R14: {per_1000:.1} km/h per 1000 rpm (owner's manual 42.0)");
    assert!((per_1000 / 42.0 - 1.0).abs() < 0.02, "{per_1000}");

    // The motion ratios the workings use are the geometry's.
    let car = Car::new(p.clone());
    let ratio = car.info().motion_ratio.map(f64::abs);
    close("front motion ratio", ratio[1], 0.945);
    let lb_in = 4.448_222 / 0.0254;
    close("front spring", p.front_coilover.rate, 79.5 * lb_in);
    let lever = 692.0 / 568.0;
    close("rear spring's lever", p.rear_coilover.lever.expect("a lever"), lever);
    close("rear spring, at the arm's axle end", p.rear_coilover.rate, 102.0 * lb_in * lever * lever);
    // The arm's places are the measured ones: pivot to damper, axle, spring.
    let Suspension::PanhardAxle(pa) = &p.rear.suspension else { panic!("her live axle") };
    let at = |n: &str| car.frame_nodes()[car.frame_model().def.index(&format!("{n}_r"))].coords;
    let pivot = at(&pa.arm_node);
    close("damper on the arm", pivot.x - at(&pa.damper_node).x, 0.424);
    close("axle on the arm", pivot.x - pa.arm_axle.x, 0.568);
    close("spring on the arm", pivot.x - at(&pa.spring_node).x, 0.692);
    close("torque rod", (at(&pa.rod_node) - pa.rod_axle).norm(), 0.400);
    // How long the rear spring stands under its load at rest: it must fit between the arm and the rail (free length 422 to 449 mm).
    let on_spring = (0.5 * (car.info().design_loads[2] + car.info().design_loads[3]) - 0.5 * pa.mass * G) / lever;
    let (free, room) = (0.5 * (0.422 + 0.449), at(&pa.spring_node).y - pivot.y);
    let stands = free - on_spring / (102.0 * lb_in);
    println!("rear spring at rest {:.0} mm long, room {:.0} mm", 1e3 * stands, 1e3 * room);
    assert!((stands - room).abs() < 0.02, "{stands} {room}");
    // An anti-roll bar at its ends [N/m]: its torsion over the arm, and the two arms' bending as cantilevers.
    let bar = |d: f64, length: f64, arm: f64| {
        let bend = 3.0 * 206e9 * PI * d.powi(4) / 64.0 / arm.powi(3);
        1.0 / (arm * arm / springs::bar_rate(d, length) + 2.0 / bend)
    };
    let on_arm = (0.52 - 0.33) / (0.6446 - 0.33) * 0.9744;
    close("front bar", p.front_arb, bar(0.0195, 0.95, 0.25) * on_arm * on_arm);
    assert_eq!(p.rear_arb, 0.0);

    // Tyres: the size gives the radial rate, the pressure too.
    for (key, radius) in [("185", 0.325), ("70", 14.0 * 0.0254 / 2.0 + 0.70 * 0.185)] {
        let set = file.tyre_set(key).expect("her tyres");
        let size = (0.185 * 2.0 * radius / (0.145 * 0.5622f64)).sqrt();
        for (t, bar) in [(&set.front, 1.9), (&set.rear, 2.1)] {
            close("tyre radius", t.radius, radius);
            close("radial rate", t.k_radial, 118_324.607 * bar / 1.8 * size);
            close("pressure", t.pressure().expect("an inflation law"), bar);
        }
    }
    // Wheel-centre heights: the radius less the sag under the corner's load.
    let loads = car.info().design_loads;
    for (axle, t, y) in [(0, &p.tyre_front, 0.3014), (2, &p.tyre_rear, 0.3039)] {
        let sag = 0.5 * (loads[axle] + loads[axle + 1]) / t.k_radial;
        close("wheel centre", y, t.radius - sag);
    }
}

/// Each engine's two published points: largest torque and largest power, and that nothing on the curve exceeds them.
#[test]
fn engines_have_their_published_points() {
    // id, Nm at rpm, kW at rpm
    for (id, nm, nm_at, most, at) in [("2.3", 185.0, 2750.0, 85.0, 5400.0), ("2.3hc", 190.0, 3600.0, 96.0, 5400.0)] {
        let e = file().engine(id).expect("an engine of hers").clone();
        let torque = e.wot.iter().max_by(|a, b| a.1.total_cmp(&b.1)).expect("a curve");
        let kw = |w: &(f64, f64)| w.0 * PI / 30.0 * w.1 / 1e3;
        let best = e.wot.iter().max_by(|a, b| kw(a).total_cmp(&kw(b))).expect("a curve");
        println!("{id}: {:.1} Nm at {:.0} rpm ({nm:.1}, {nm_at}), {:.2} kW at {:.0} ({most:.2}, {at})", torque.1, torque.0, kw(best), best.0);
        assert!(torque.1 == nm && torque.0 == nm_at);
        assert!((kw(best) / most - 1.0).abs() < 2e-3 && best.0 == at);
    }
}

/// Full lock, and the circle driven at walking pace both ways. Owner's manual: 9.8 m between kerbs.
#[test]
fn lock_and_turning_circle() {
    let mut car = car();
    println!("lock {:.1} deg; toe {:.3?} and camber {:.2?} deg at -30, 0 and +30 mm", car.info().full_lock_deg, car.info().front_toe_deg, car.info().front_camber_deg);
    // By hand 38.3 deg on the inner wheel, which this is, and 34.4 on the outer, 36.3 in the mean (service manual: 3.5 turns at
    // 17.2 to 1, 36.6).
    assert!((car.info().full_lock_deg.abs() - 38.3).abs() < 0.5, "{}", car.info().full_lock_deg);
    // The front roll centre from the contact point's path, by hand 73 mm.
    let contact = |s: f64| {
        let pose = car.wheel_poses_at([s, s, 0.0, 0.0], 0.0).expect("a pose")[1];
        let axis = pose.rotation * Vector3::z();
        pose.translation.vector + (axis * axis.y - Vector3::y()).normalize() * 0.3014
    };
    let d = contact(1e-3) - contact(-1e-3);
    let centre = contact(0.0).y + contact(0.0).z * d.z / d.y;
    println!("front roll centre {:.0} mm up", 1e3 * centre);
    assert!((centre - 0.073).abs() < 0.004, "{centre}");
    let mut widest = 0.0f64;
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
        assert!((x - z).abs() < 0.05, "not a whole circle: {x} {z}");
        println!("way {way:+}: {:.2} m to the outer tyre's outside", x + 0.148);
        widest = widest.max(x + 0.148);
    }
    held("TURNING_CIRCLE", widest);
}

/// Each engine on the 185 R14: top speed, and the sprints with the game's quick changes and with a driver's
/// (`sprint::CHANGE`), which is the fair comparison. Changes a little past the power's peak. Top speed is in fourth, the direct gear, or in
/// fifth, whichever is more: both are driven.
#[test]
fn performance_with_each_engine() {
    let mut to_100 = Vec::new();
    for (id, top_band, sprint_band) in [("2.3", "TOP_115", "TO_100_115"), ("2.3hc", "TOP_131", "TO_100_131")] {
        let p = fitted("185", id);
        let mut top = 0.0f64;
        for highest in [4, 5] {
            let mut car = Car::new(p.clone());
            flat_out(&mut car, 5700.0, highest, 120.0, |_, _| false);
            let t = car.telemetry();
            println!("{id}: {:.1} km/h in gear {} at {:.0} rpm", 3.6 * t.speed, car.gear(), t.rpm);
            top = top.max(3.6 * t.speed);
        }
        held(top_band, top);
        let run = |p: &CarParams| from_rest(p, 5700.0, 5, 100.0 / 3.6, 1000.0);
        let (quick, km, _) = run(&p);
        println!("{id}, the game's changes: 0-100 km/h {quick:.1} s, kilometre {km:.1} s");
        let (slow, km, _) = run(&with_change(&p, sprint::CHANGE));
        println!("{id}, a driver's changes: 0-100 km/h {slow:.1} s, kilometre {km:.1} s (with her own engine: 12.0 to 13.0 in tables without a source); {}", sprint::range(&p, 5700.0, 5, 100.0 / 3.6));
        held(sprint_band, slow);
        if id == "2.3" {
            held("KILOMETRE_115", km);
        }
        to_100.push(slow);
    }
    assert!(to_100[0] > to_100[1], "the stronger engine is the quicker: {to_100:?}");
}

/// Shortest stop from 100 km/h over several pedals, in neutral, on either tyre set.
#[test]
fn braking_from_100() {
    for (tyres, band) in [("185", "STOP_185"), ("70", "STOP_70")] {
        let mut car = Car::new(fitted(tyres, "2.3"));
        let mut best = f64::MAX;
        for pedal in [0.4, 0.5, 0.6, 0.7, 0.8, 1.0] {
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
            assert_eq!(car.fault(), None);
            let d = (car.cg_position() - x0).norm();
            println!("{tyres}, pedal {pedal:.1}: {d:.1} m, locked {locked:?}");
            best = best.min(d);
        }
        held(band, best);
    }
}

/// The front axle locks first at every pedal and grip `brakes::first_axles` tries, and below its 50 bar the valve lets the line through.
#[test]
fn which_axle_locks_first() {
    assert_eq!(brakes::first_axles(&params()), "FFFFFF");
    brakes::a_light_pedal_is_let_through(&params());
    println!("on dry tarmac, the steering wheel straight ahead:");
    let (_, g) = brakes::first_to_lock(params(), false);
    held("FIRST_LOCK", g);
}

/// The shortest stop from 100 km/h with no wheel locked, her heading held and the steering wheel still, beside the same with one fixed
/// split, the rear's pressure at the share of the front's that the valve gives in a stop of 0.85 g. What the valve gives and costs.
#[test]
fn stops_with_no_wheel_locked() {
    let car = Car::new(params());
    // (At 0.85 g her front brakes need 65.3 bar: trial.)
    let share = car.params().brakes.rear_valve.as_ref().unwrap().passed(0.653, 0.0) / 0.653;
    let [heading_held, wheel_still] = brakes::stops_beside_one_split(car.params(), share);
    assert!((heading_held - 45.0).abs() < 0.5 && (wheel_still - 49.4).abs() < 1.0, "{heading_held} {wheel_still}");
}

/// A left-hand circle of 40 m, the speed rising slowly, the steering held on the radius: highest lateral acceleration [g],
/// understeer and roll per g between 0.1 and 0.4 g [deg/g].
fn on_40m(p: CarParams) -> [f64; 3] {
    let radius = 40.0;
    let mut car = Car::new(p);
    car.set_motion(Vector3::new(6.0, 0.0, 0.0), Vector3::zeros());
    let (mut sum, mut ie, mut avg, mut limit) = (-0.1f64, 0.0f64, 0.0, 0.0f64);
    let (mut last, mut lost, mut kept) = (-1.0, 0.0, 0.0);
    // lateral g, understeer angle, roll
    let mut lin: Vec<(f64, f64, f64)> = Vec::new();
    for i in 0..160_000 {
        let t = i as f64 * DT;
        let tl = *car.telemetry();
        let e = 6.0 + 0.12 * t - tl.speed;
        ie = (ie + e * DT).clamp(-2.0, 2.0);
        // (on the error and on its sum: on the sum alone the driver hunts after a change of gear, to and fro into a spin)
        let off = tl.speed / radius - tl.yaw_rate;
        sum = (sum - 1.5 * off * DT).clamp(-1.0, 1.0);
        let steer = (sum - 0.5 * off).clamp(-1.0, 1.0);
        let shift_up = tl.rpm > 5000.0 && (1..5).contains(&car.gear()) && t - last > 1.2;
        if shift_up {
            last = t;
        }
        car.step(DT, &Controls { steer, throttle: (0.2 + 0.5 * e + 0.3 * ie).clamp(0.0, 1.0), shift_up, ..Default::default() });
        let tl = *car.telemetry();
        let g = centripetal_g(&car);
        avg += (g - avg) * DT;
        let on = (tl.yaw_rate - tl.speed / radius).abs() < 0.03 * tl.speed / radius;
        if on {
            // (a second on the circle: a car that spins passes the right yaw rate for a moment)
            kept += DT;
            if kept > 1.0 {
                limit = limit.max(avg);
            }
            lost = 0.0;
        } else {
            kept = 0.0;
            if t > 10.0 {
                lost += DT;
                if lost > 3.0 {
                    break;
                }
            }
        }
        if on && t > 4.0 && t - last > 1.2 && i % 50 == 0 && (0.1..0.4).contains(&g) {
            lin.push((g, tl.road_wheel_angle.abs() - WB / radius, roll(&car) * tl.yaw_rate.signum()));
        }
    }
    assert_eq!(car.fault(), None);
    assert!(lin.len() > 100, "too few samples: {}", lin.len());
    let slope = |f: fn(&(f64, f64, f64)) -> f64| {
        let n = lin.len() as f64;
        let (mx, my) = (lin.iter().map(|p| p.0).sum::<f64>() / n, lin.iter().map(f).sum::<f64>() / n);
        (lin.iter().map(|p| (p.0 - mx) * (f(p) - my)).sum::<f64>() / lin.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>()).to_degrees()
    };
    let out = [limit, slope(|p| p.1), slope(|p| p.2)];
    println!("40 m: limit {:.2} g, understeer {:.2} deg/g, roll {:.2} deg/g", out[0], out[1], out[2]);
    out
}

#[test]
fn steady_state_cornering() {
    let [limit, understeer, lean] = on_40m(fitted("185", "2.3"));
    held("LIMIT_185", limit);
    held("UNDERSTEER", understeer);
    held("ROLL", lean);
    // She leans out of the bend and does not oversteer at small slip.
    assert!(lean > 0.0 && understeer > 0.0, "{lean} {understeer}");
    let [limit, ..] = on_40m(fitted("70", "2.3"));
    held("LIMIT_70", limit);
}

/// Lifting off, and lifting off with a light brake, in a steady bend of 0.5 g at 22 m/s in 3rd, the steering wheel held for
/// six seconds after.
#[test]
fn lift_off_in_a_bend() {
    let (v, gear) = (22.0, 3);
    for (brake, band) in [(0.0, "LIFT_OFF"), (0.15, "LIFT_OFF_BRAKING")] {
        let mut car = car();
        for _ in 1..gear {
            car.step(DT, &Controls { shift_up: true, ..Default::default() });
            for _ in 0..600 {
                car.step(DT, &Controls::default());
            }
        }
        assert_eq!(car.gear(), gear);
        car.set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
        let (mut steer, mut ie, mut g, mut before, mut after) = (0.0f64, 0.0f64, 0.0, 0.0, 0.0f64);
        for i in 0..16_000 {
            let c = if i < 10_000 {
                g = centripetal_g(&car);
                let want = 0.5 * (i as f64 / 6000.0).min(1.0);
                steer = (steer + 0.0004 * (want - g)).clamp(0.0, 1.0);
                let e = v - car.telemetry().speed;
                ie = (ie + e * DT).clamp(-2.0, 2.0);
                before = body_slip(&car);
                Controls { steer, throttle: (0.2 + 0.5 * e + 0.3 * ie).clamp(0.0, 1.0), ..Default::default() }
            } else {
                Controls { steer, brake, ..Default::default() }
            };
            car.step(DT, &c);
            if i >= 10_000 && car.telemetry().speed > 3.0 {
                after = after.max(body_slip(&car));
            }
        }
        assert_eq!(car.fault(), None);
        println!("{g:.2} g, brake {brake}: body slip {before:.1} deg, then up to {after:.1}");
        assert!((g - 0.5).abs() < 0.03 && before < 6.0, "not steady: {g} {before}");
        held(band, after);
    }
}

/// Her axle on the Panhard rod: the roll centre at the rod's height, no steer of its own in roll or heave with level arms, and a few
/// millimetres of side travel over its bumps.
#[test]
fn the_axle_moves_on_its_panhard_rod() {
    let car = car();
    let Suspension::PanhardAxle(pa) = &car.params().rear.suspension else { panic!("her live axle") };
    let rest = car.wheel_poses_at([0.0; 4], 0.0).expect("a pose")[3];
    let moved = |l: f64, r: f64| car.wheel_poses_at([0.0, 0.0, l, r], 0.0).expect("a pose")[3] * rest.inverse();
    let axle = Vector3::new(pa.wheel_centre.x, pa.wheel_centre.y, 0.0);
    for s in [-0.08, -0.04, 0.04, 0.08] {
        let m = moved(s, s);
        let aside = (m * Point3::from(axle)).z;
        let steer = (m.rotation * Vector3::x()).z.to_degrees();
        println!("{:+.0} mm of heave: {:+.2} mm aside, {steer:+.4} deg of steer", 1e3 * s, 1e3 * aside);
        assert!(aside.abs() < 5e-3 && steer.abs() < 0.02, "{aside} {steer}");
    }
    let s = 1e-3;
    let (up, down) = (moved(-s, s), moved(s, -s));
    let sideways = |y: f64| {
        let q = Point3::new(axle.x, y, 0.0);
        (up * q).z - (down * q).z
    };
    held("ROLL_CENTRE_REAR", 1e3 * -sideways(0.0) / (sideways(1.0) - sideways(0.0)));
}

/// Loaded to the manual's 1950 kg, the springs as they are: four more people and the rest as luggage, spread over the load floor, which runs from
/// the bench's back, 1.0 m behind the middle, to the tailgate at 2.3: its middle, 1.66. She stands and drives a bend. The manual allows 855
/// and 1180 kg on the axles: she is within 5 kg of the rear one, less than the places are known to. (For another market
/// the same page allows 1120.) Her right rear bump stop is touched, by 6 mm (the gap is 80). The manual's clearance at full load is 120 mm: printed beside the
/// model's lowest points, whose places are estimates.
#[test]
fn a_full_load() {
    let mut p = params();
    let f = &mut p.body.frame;
    let load = 1950.0 - 1451.0;
    for (node, kg) in [("BM_r", 75.0), ("SR_r", 75.0), ("WU", 75.0), ("SR_l", 75.0), ("RC", 0.6 * (load - 300.0)), ("WA_r", 0.2 * (load - 300.0)), ("WA_l", 0.2 * (load - 300.0))] {
        let n = f.index(node);
        f.aboard.push((n, kg, "load".into()));
    }
    let mut car = Car::new(p);
    for _ in 0..4000 {
        car.step(DT, &Controls::default());
    }
    assert_eq!(car.fault(), None);
    let fz = car.telemetry().wheels.map(|w| w.fz);
    let axle = [fz[0] + fz[1], fz[2] + fz[3]].map(|n| n / G);
    println!("axles {axle:.0?} kg, limits 855 and 1180; travel {:.0?} mm", car.telemetry().wheels.map(|w| 1e3 * w.travel));
    assert!((0.080..0.095).contains(&car.telemetry().wheels[3].travel), "the right rear bump stop");
    assert!((axle[0] + axle[1] - 1950.0).abs() < 5.0 && (axle[1] - 1176.0).abs() < 10.0, "{axle:?}");
    let pose = car.chassis_pose();
    let lowest = car.params().body.contact.points.iter().map(|(n, dy)| {
        let at = car.frame_nodes()[car.frame_model().def.index(&format!("{n}_r"))];
        ((pose * Point3::new(at.x, at.y + dy, at.z)).y, n.clone())
    });
    let (height, node) = lowest.min_by(|a, b| a.0.total_cmp(&b.0)).expect("a point");
    println!("lowest point {node}, {:.0} mm up (owner's manual: 120 at full load)", 1e3 * height);
    car.set_motion(Vector3::new(15.0, 0.0, 0.0), Vector3::zeros());
    for _ in 0..6000 {
        car.step(DT, &Controls { steer: 0.12, throttle: 0.2, ..Default::default() });
    }
    assert_eq!(car.fault(), None);
}

/// In the air with nothing damped and no friction in the struts, the springs' and the car's energy stays what it was while the wheels work on the springs and the
/// front bar. The run takes quarter steps: what is gained at a whole one is the integration's error, which goes with the step.
#[test]
fn energy_is_conserved() {
    let mut p = params();
    p.n_flex = 0;
    p.modal_damping = 0.0;
    for c in [&mut p.front_coilover, &mut p.rear_coilover] {
        c.bump_damping = 0.0;
        c.rebound_damping = 0.0;
    }
    let Suspension::MacPherson(strut) = &mut p.front.suspension else { panic!("struts in front") };
    strut.friction.mu = 0.0;
    p.driveline.spin_loss = 0.0;
    p.aero.cda = 0.0;
    p.aero.cla_front = 0.0;
    p.aero.cla_rear = 0.0;
    p.start_gear = 0;
    let mut car = Car::new(p);
    let pose = car.chassis_pose();
    car.set_pose(pose.translation.vector + Vector3::new(0.0, 30.0, 0.0), pose.rotation);
    car.set_motion(Vector3::zeros(), Vector3::new(1.2, 0.0, 0.5));
    let e = |c: &Car| c.energy() + c.stored_energy();
    let e0 = e(&car);
    let (mut lo, mut hi, mut swing, mut apart) = (e0, e0, 0.0f64, 0.0f64);
    for _ in 0..8000 {
        car.step(0.25 * DT, &Controls::default());
        (lo, hi, swing) = (lo.min(e(&car)), hi.max(e(&car)), swing.max(car.stored_energy()));
        let w = &car.telemetry().wheels;
        apart = apart.max((w[1].travel - w[0].travel).abs());
    }
    assert_eq!(car.fault(), None);
    println!("{e0:.1} J, range {:.4} J, stored up to {swing:.1} J; front wheels up to {:.1} mm apart", hi - lo, 1e3 * apart);
    assert!(apart > 0.005, "the front bar never worked: {apart}");
    assert!(hi - lo < 2e-4 * swing, "energy not kept: {}", hi - lo);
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
    println!("step cost: la Scheggia {roadster:.1} us, la Cassapanca {out:.1} us; 1 kHz real time needs < 1000 us");
    // (A timing: asserted only with M7_PERF_ASSERT set, on an idle machine. The bound is la Gipippa's.)
    assert!(std::env::var_os("M7_PERF_ASSERT").is_none() || out < 200.0);
}

#[test]
fn rough_driving_stays_finite() {
    for tyres in ["185", "70"] {
        let mut car = Car::new(fitted(tyres, "2.3"));
        for i in 0..30_000 {
            let t = i as f64 * DT;
            // (a push from the side now and then)
            if i % 5000 < 50 {
                let at = car.cg_position();
                car.add_external_force(Vector3::new(0.0, 0.0, 5000.0), at + Vector3::new(0.0, 0.4, 0.0));
            }
            let c = Controls {
                steer: 0.5 * (t * 1.3).sin(),
                throttle: if (t * 0.7).sin() > 0.0 { 1.0 } else { 0.0 },
                brake: if (t * 0.7).sin() < -0.6 { 1.0 } else { 0.0 },
                handbrake: if i % 7000 < 400 { 1.0 } else { 0.0 },
                shift_up: i % 4000 == 1000 && car.gear() < 5,
                shift_down: i % 4000 == 3000 && car.gear() > 1,
                ..Default::default()
            };
            car.step(DT, &c);
        }
        assert_eq!(car.fault(), None);
        assert!(car.state().iter().all(|v| v.is_finite()));
    }
}
