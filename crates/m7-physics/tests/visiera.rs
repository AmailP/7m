//! La Visiera, the very short wedge coupé with a V6 across the car behind the seats (`assets/cars/visiera/car.ron`): masses, the split
//! and the yaw inertia worked out from them, rest state, the file's worked-out figures, gearing, steering, wheel movements,
//! performance beside its published figures, engines and tyres, braking, handling, energy, step cost.
//! Every test prints its numbers (`-- --nocapture`). The sources are at the head of the car's file.
//!
//! What only a run can tell is held to a band of the list below. A band is a regression band around what the model gives, with the
//! published figure beside it: a miss stays a miss, and neither the band nor the car's file is moved to hide it.

use m7_physics::nalgebra::Vector3;
use m7_physics::params::{CarParams, Suspension};
use m7_physics::{springs, Car, CarFile, Controls};
use std::f64::consts::PI;

mod built;
use built::as_built;
mod sprint;
use sprint::{flat_out, from_rest, with_change};

const DT: f64 = 0.001;
const WB: f64 = 2.18;
/// See `she_steadies_after_a_nudge_at_speed`: a floor for her own result, with no source; 0.018 is about half a degree of the front wheels.
const NUDGE: f64 = 0.018;
const G: f64 = 9.81;

/// Lowest and highest value of a result: what she did when she was made, not a fit to the period figure beside it.
type Band = (f64, f64);

/// Body's torsional stiffness [Nm/deg]. No figure found; high beside the saloons' 9000 to 10000 on the same sections: a short, closely braced
/// frame. Probably too stiff.
const TORSION: Band = (23600.0, 25000.0);
/// Ride frequencies with the driver alone, on the springs (the tyres left out) [Hz]. No figure found; by hand 1.45 and 1.68.
const RIDE_FRONT: Band = (1.4, 1.49);
const RIDE_REAR: Band = (1.63, 1.73);
/// Circle to the outer front tyre's outside [m]. No figure found.
const TURNING_CIRCLE: Band = (10.25, 10.88);
/// Top speed [km/h]. Tests: 237 (test 1975), 225 (second test 1975, 140 mph). Claims: "over 230" (form), 232 (maker), 230 (handbook).
/// The kinds are explained at the head of the car's file. The rally tune: no figure for these gears.
const TOP_190: Band = (238.5, 245.8);
const TOP_240: Band = (259.1, 267.0);
/// 0-100, 0-160 km/h and the standing kilometre with a driver's changes [s]. Test 1975: 6.8, 16.0 and 26.7; the maker's claims:
/// 6.8 and 26.4. At other speeds, second test 1975: 6.8 to 60 mph, 17.6 to 100 mph; test 1976: under six to 60 mph. Who was
/// aboard is not said. The rally tune: no figure for this weight and these gears.
/// To 160 km/h she is 1.2 s quicker than the test of 1975: a miss. The bands moved on 30 December 2026 with the shared driver of `sprint`, whose changes take 0.84 s in all; the car is as before.
const TO_100_190: Band = (6.73, 7.16);
const TO_160_190: Band = (14.33, 15.21);
const KILOMETRE_190: Band = (25.65, 27.24);
const TO_100_240: Band = (6.07, 6.45);
/// Shortest stop from 100 km/h [m]. No figure found; plausible for the kind: 38 to 48.
const STOP_70: Band = (41.26, 44.7);
const STOP_50: Band = (41.45, 44.91);
/// Deceleration at which the first wheel locks, the pedal pressed slowly [g]. No figure found.
const FIRST_LOCK: Band = (0.92, 0.99);
/// On a radius of 40 m: highest lateral acceleration [g], understeer [deg/g] and roll [deg/g] from 0.1 to 0.4 g. No figures found;
/// plausible for the kind: 0.8 to 0.95 g, 0 to 3 deg/g, 2 to 5 deg/g. Words: without understeer (a test of
/// 1975); others of her kind strongly at first, by their settings (1976).
const LIMIT_70: Band = (0.79, 0.85);
const LIMIT_50: Band = (0.8, 0.87);
const UNDERSTEER: Band = (-0.28, -0.12);
const ROLL: Band = (3.73, 4.04);
/// Largest body slip after lifting off, and after lifting off with a light brake, at 0.5 g and 79 km/h [deg]. No figure found; in
/// words, nervous near the limit.
const LIFT_OFF: Band = (2.18, 3.63);
const LIFT_OFF_BRAKING: Band = (2.91, 4.86);

const BANDS: [(&str, Band); 19] = [
    ("TORSION", TORSION),
    ("RIDE_FRONT", RIDE_FRONT),
    ("RIDE_REAR", RIDE_REAR),
    ("TURNING_CIRCLE", TURNING_CIRCLE),
    ("TOP_190", TOP_190),
    ("TOP_240", TOP_240),
    ("TO_100_190", TO_100_190),
    ("TO_160_190", TO_160_190),
    ("KILOMETRE_190", KILOMETRE_190),
    ("TO_100_240", TO_100_240),
    ("STOP_70", STOP_70),
    ("STOP_50", STOP_50),
    ("FIRST_LOCK", FIRST_LOCK),
    ("LIMIT_70", LIMIT_70),
    ("LIMIT_50", LIMIT_50),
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
    CarFile::of_the_repository("visiera")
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

/// Test 1975: 1030 kg, 37 % of it on the front wheels, read as with full tanks (a database quotes it and does not say). With a
/// driver of 75 kg: 1105. The file's list of masses gives 39.0 % as weighed, by hand, and 39.6 % with the driver: a miss, said at
/// the head of the car's file.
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
    // How she stands, for her model: the wheels in the car's own frame.
    let pose = car.chassis_pose();
    for (w, name) in ["front left", "front right", "rear left", "rear right"].into_iter().enumerate() {
        let wheel = pose.inverse() * car.wheel_pose(w);
        println!("{name}: centre {:.4?}, axle {:.5?}", wheel.translation.vector, wheel.rotation * Vector3::z());
    }
    assert!((i.total_mass - (1030.0 + 75.0)).abs() < 0.5, "{}", i.total_mass);
    assert!((i.unsprung_mass - 2.0 * (39.0 + 45.0)).abs() < 0.01);
    assert!((front - 0.3962).abs() < 0.005, "{front}");
    for (f, d) in fz.iter().zip(i.design_loads) {
        assert!((f / d - 1.0).abs() < 0.02, "{f} {d}");
    }
    // As she was weighed: the driver's share taken off.
    let (mut kg, mut moment) = (i.total_mass, i.total_mass * i.cg.x);
    let def = &car.frame_model().def;
    for (node, m, _) in def.masses.iter().filter(|(_, _, label)| label == "driver") {
        kg -= m;
        moment -= m * def.nodes[*node].x;
    }
    let weighed = 0.5 + moment / kg / WB;
    println!("as weighed: {kg:.1} kg, {:.1} % in front (measured 1030 kg, 37 %)", 100.0 * weighed);
    assert!((weighed - 0.390).abs() < 0.005, "{weighed}");
}

/// The yaw inertia is that of the placed masses: the body's own about its mass centre, and the wheels' at their places. A short
/// wheelbase and the heavy parts between the axles make it small: the square of its radius of gyration beside the product of the
/// mass centre's distances to the axles (1 would be a car whose axles do not feel each other).
#[test]
fn yaw_inertia_from_the_placed_masses() {
    let car = car();
    let i = car.info();
    let arm = |p: Vector3<f64>| (p.x - i.cg.x).powi(2) + (p.z - i.cg.z).powi(2);
    let body = i.sprung_inertia[(1, 1)] + i.sprung_mass * arm(i.sprung_cg);
    let wheels: f64 = [(39.0, 1.09, 0.685), (45.0, -1.09, 0.690)].iter().map(|&(m, x, z)| m * (arm(Vector3::new(x, 0.0, z)) + arm(Vector3::new(x, 0.0, -z)))).sum();
    let yaw = body + wheels;
    let k = yaw / i.total_mass / ((WB / 2.0 - i.cg.x) * (WB / 2.0 + i.cg.x));
    println!("yaw inertia {yaw:.0} kg m2: body {body:.0}, wheels {wheels:.0}; k2 / ab {k:.3}");
    // By hand, from the same list: 1188.
    assert!((yaw / 1188.0 - 1.0).abs() < 0.02, "{yaw}");
}

/// 155 mm to the sill (photograph, nobody aboard); 130 mm of least clearance (database, how loaded not said).
#[test]
fn ride_height_clearance_and_ride_frequencies() {
    let car = car();
    let p = car.params();
    let i = car.info();
    let origin = car.chassis_pose().translation.y;
    assert!(origin.abs() < 0.005, "{origin}");
    for (w, y) in [(0, 0.3070), (2, 0.3027)] {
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
    let (front, rear, sump) = (height("BB"), height("SR"), height("GB"));
    println!("sill {:.0} mm up in front, {:.0} behind (155); sump {:.0} (130)", 1e3 * front, 1e3 * rear, 1e3 * sump);
    assert!([front, rear].iter().all(|h| (h - 0.155).abs() < 0.006) && (sump - 0.130).abs() < 0.006, "{front} {rear} {sump}");
    println!("wheel rates {:.0?} N/m, motion ratios {:.4?}", i.wheel_rate, i.motion_ratio);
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
    let line = 80e5;
    // The pads, 56 and 42 mm high, at the edge of the 271 mm discs.
    let (front, rear) = (0.271 / 2.0 - 0.056 / 2.0, 0.271 / 2.0 - 0.042 / 2.0);
    close("front brake", p.brakes.front_max, 2.0 * 0.38 * line * area(0.048) * front);
    close("rear brake", p.brakes.rear_max, 2.0 * 0.38 * line * area(0.038) * rear);
    close("hand brake", p.brakes.handbrake_max, 400.0 * 7.0 * 0.7 / 2.0 * 12.0 * 2.0 * 0.38 * rear);
    close("rack [m/rad]", p.steering.rack_per_rad, 2.0 * p.steering.rack_travel / (3.3 * 2.0 * PI));
    close("drag area", p.aero.cda, 0.38 * 0.81 * 1.76 * 1.11);
    // The transfer train, once, and the box's wheels: the form's teeth, those of fourth and fifth hard to read on the scan.
    let train = 33.0 / 30.0;
    for (got, teeth) in p.driveline.ratios.iter().zip([42.0 / 13.0, 38.0 / 17.0, 34.0 / 21.0, 30.0 / 25.0, 26.0 / 29.0]) {
        close("gear", *got, train * teeth);
    }
    close("final drive", p.driveline.final_drive, 65.0 / 17.0);
    // 40 % of locking: the wheels' torques differ by twice what the plates carry.
    close("differential's ramp", p.driveline.lsd_ramp, 0.40 / 2.0);
    close("clutch", p.driveline.clutch_capacity, 2.0 * 0.35 * 5500.0 * 0.095);
    let tyre = 10.9 * 0.290f64.powi(2) + 6.5 * 0.150f64.powi(2);
    let disc = |kg: f64| kg * (0.070f64.powi(2) + 0.1355f64.powi(2)) / 2.0;
    close("front wheel's spin inertia", p.driveline.wheel_inertia_front, tyre + disc(5.5));
    close("rear wheel's spin inertia", p.driveline.wheel_inertia_rear, tyre + disc(5.2) + 0.015 + 0.001 * p.driveline.final_drive.powi(2));
    let rods = 6.0 * 0.030f64.powi(2) * (0.565 * 2.0 / 3.0 + 0.5 * (0.565 / 3.0 + 0.534));
    for e in ["190", "240"] {
        let e = file.engine(e).expect("an engine of hers");
        close("engine's inertia", e.inertia, 16.3 * 0.030f64.powi(2) + 8.1 * 0.125f64.powi(2) / 2.0 + 7.6 * 0.085f64.powi(2) + rods);
        for (got, of_2_0) in e.friction.iter().zip([12.0, 0.025, 2.0e-5]) {
            close("engine's friction", *got, of_2_0 * 2.418 / 2.0);
        }
    }

    // The motion ratios the workings use are the geometry's.
    let car = Car::new(p.clone());
    let ratio = car.info().motion_ratio.map(f64::abs);
    let (ball, strut) = (0.9652, 0.9518);
    close("front motion ratio", ratio[1], ball);
    close("rear motion ratio", ratio[3], strut);
    let at_arm = 0.6;
    let front = springs::coil_rate(0.0125, 0.090 + 0.0125, 7.5) * at_arm * at_arm;
    let rear = springs::coil_rate(0.013, 0.110 + 0.013, 6.0);
    close("front spring, at the ball joint", p.front_coilover.rate, front);
    close("rear spring", p.rear_coilover.rate, rear);
    // Dampers: 0.25 of critical in bump and 0.5 in rebound, at the wheel.
    let loads = car.info().design_loads;
    for (what, c, rate, mr, w, unsprung) in [("front damper", &p.front_coilover, front, ball, 0, 39.0), ("rear damper", &p.rear_coilover, rear, strut, 2, 45.0)] {
        let kg = 0.5 * (loads[w] + loads[w + 1]) / G - unsprung;
        let critical = 2.0 * (rate * mr * mr * kg).sqrt() / (mr * mr);
        close(what, c.bump_damping, 0.25 * critical);
        close(what, c.rebound_damping, 0.5 * critical);
    }
    // An anti-roll bar at its ends [N/m]: its torsion over the arm, and the two arms' bending as cantilevers.
    let bar = |d: f64, length: f64, arm: f64| {
        let bend = 3.0 * springs::E_STEEL * PI * d.powi(4) / 64.0 / arm.powi(3);
        1.0 / (arm * arm / springs::bar_rate(d, length) + 2.0 / bend)
    };
    close("front bar", p.front_arb, bar(0.018, 0.76, 0.25) * (0.75 * ball).powi(2));
    close("rear bar", p.rear_arb, bar(0.014, 0.92, 0.25) * 0.95 * 0.95);

    // Tyres: the size gives the diameter, the pressure the radial rate.
    for (key, sizes) in [("70", [(0.205, 0.70, 14.0), (0.205, 0.70, 14.0)]), ("50", [(0.205, 0.50, 15.0), (0.225, 0.50, 15.0)])] {
        let set = file.tyre_set(key).expect("her tyres");
        for ((t, (section, aspect, rim)), bar) in [&set.front, &set.rear].into_iter().zip(sizes).zip([1.8, 2.1]) {
            let radius = rim * 0.0254 / 2.0 + aspect * section;
            let size = (section * 2.0 * radius / (0.145 * 0.5622f64)).sqrt();
            close("tyre radius", t.radius, radius);
            close("radial rate", t.k_radial, 118_324.607 * bar / 1.8 * size);
            close("pressure", t.pressure().expect("an inflation law"), bar);
            // The reference load and the carcass go with what the tyre may carry [kg], beside 530 at 3000 N.
            let (may_carry, per_degree) = if key == "70" { (580.0, 0.20) } else if section < 0.21 { (530.0, 0.22) } else { (615.0, 0.22) };
            close("reference load", t.fz0, 3000.0 * may_carry / 530.0);
            close("carcass, along", t.carcass_kx, 245_454.545 * may_carry / 530.0);
            close("carcass, across", t.carcass_ky, per_degree * 180.0 / PI * t.fz0 / 0.55);
        }
    }
    // Wheel-centre heights: the radius less the sag under the corner's load.
    for (axle, t, y) in [(0, &p.tyre_front, 0.3070), (2, &p.tyre_rear, 0.3027)] {
        let sag = 0.5 * (loads[axle] + loads[axle + 1]) / t.k_radial;
        close("wheel centre", y, t.radius - sag);
    }
}

/// At the form's highest engine speed, 7800 rpm, fifth is good for more than the 237 km/h of the test of 1975, and at the power's peak,
/// 7000, for less: she is geared for her top speed. No figure was taken from this.
#[test]
fn she_is_geared_for_her_top_speed() {
    let p = params();
    let at = |rpm: f64| rpm * PI / 30.0 / (p.driveline.ratios[4] * p.driveline.final_drive) * p.tyre_front.radius * 3.6;
    println!("in fifth {:.1} km/h at 7000 rpm, {:.1} at 7800", at(7000.0), at(7800.0));
    assert!(at(7000.0) < 237.0 && at(7800.0) > 237.0);
    assert_eq!(p.engine.limiter_rpm, 7800.0);
}

/// The wheels' movements over 30 mm either way: no figure found, the geometry is an estimate. The frame is taken as rigid.
#[test]
fn the_wheels_keep_their_toe() {
    let car = car();
    let i = car.info();
    println!("front: toe {:.3?}, camber {:.2?} deg at -30, 0 and +30 mm", i.front_toe_deg, i.front_camber_deg);
    let [droop, rest, bump] = i.front_toe_deg;
    assert!((droop - rest).abs() < 0.35 && (bump - rest).abs() < 0.35);
    // It leans into the body as it rises: 0.8 to 1.1 deg by hand.
    let [droop, rest, bump] = i.front_camber_deg;
    assert!((0.6..1.3).contains(&(rest - bump)) && (0.6..1.3).contains(&(droop - rest)), "{:?}", i.front_camber_deg);

    let toe = |mm: f64| {
        let axis = car.wheel_poses_at([0.0, 0.0, 0.001 * mm, 0.001 * mm], 0.0).expect("a pose")[3].rotation * Vector3::z();
        axis.x.atan2(axis.z).to_degrees()
    };
    let (droop, bump) = (toe(-30.0) - toe(0.0), toe(30.0) - toe(0.0));
    println!("rear: toe changes by {droop:.3} deg at -30 mm and {bump:.3} at +30");
    // By hand 0.149 and 0.057.
    assert!((droop - 0.149).abs() < 0.015 && (bump - 0.057).abs() < 0.015, "{droop} {bump}");
}

/// Each engine's two published points: largest torque and largest power, and that nothing on the curve exceeds them.
#[test]
fn engines_have_their_published_points() {
    // id, Nm, PS, at rpm
    for (id, nm, ps, at) in [("190", 225.6, 190.0, 7000.0), ("240", 274.6, 240.0, 7800.0)] {
        let e = file().engine(id).expect("an engine of hers").clone();
        let torque = e.wot.iter().map(|w| w.1).fold(0.0, f64::max);
        let kw = |w: &(f64, f64)| w.0 * PI / 30.0 * w.1 / 1e3;
        let best = e.wot.iter().max_by(|a, b| kw(*a).total_cmp(&kw(*b))).expect("a curve");
        println!("{id}: {torque:.1} Nm ({nm:.1}), {:.2} kW ({:.2}) at {:.0} rpm ({at})", kw(best), ps * 0.735_499, best.0);
        assert!((torque / nm - 1.0).abs() < 2e-3);
        assert!((kw(best) / (ps * 0.735_499) - 1.0).abs() < 2e-3 && best.0 == at);
    }
}

/// Full lock, and the circle driven at walking pace both ways. No published figure was given.
#[test]
fn lock_and_turning_circle() {
    let mut car = car();
    println!("lock {:.1} deg; toe {:.3?} and camber {:.2?} deg at -30, 0 and +30 mm", car.info().full_lock_deg, car.info().front_toe_deg, car.info().front_camber_deg);
    // By hand 30.9 as the inner wheel and 29.5 as the outer.
    assert!((car.info().full_lock_deg.abs() - 30.2).abs() < 1.2);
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
        println!("way {way:+}: {:.2} m to the outer tyre's outside", x + 0.164);
        widest = widest.max(x + 0.164);
    }
    held("TURNING_CIRCLE", widest);
}

/// Each engine on the 70s: top speed, and the sprints with the game's quick changes and with a driver's
/// (`sprint::CHANGE`), which is the fair comparison. Changes a little past the power's peak.
#[test]
fn performance_with_each_engine() {
    let mut to_100 = Vec::new();
    for (id, up, top_band, sprint_band) in [("190", 7700.0, "TOP_190", "TO_100_190"), ("240", 8200.0, "TOP_240", "TO_100_240")] {
        let p = fitted("70", id);
        let mut car = Car::new(p.clone());
        flat_out(&mut car, up, 5, 120.0, |_, _| false);
        let t = car.telemetry();
        println!("{id}: {:.1} km/h in gear {} at {:.0} rpm", 3.6 * t.speed, car.gear(), t.rpm);
        assert_eq!(car.gear(), 5);
        held(top_band, 3.6 * t.speed);
        let run = |p: &CarParams| {
            let (to_160, km, _) = from_rest(p, up, 5, 160.0 / 3.6, 1000.0);
            [from_rest(p, up, 5, 100.0 / 3.6, 0.0).0, to_160, km]
        };
        println!("{id}, the game's changes: 0-100, 0-160 km/h, kilometre {:.1?} s", run(&p));
        let [slow, to_160, km] = run(&with_change(&p, sprint::CHANGE));
        println!("{id}, a driver's changes: 0-100, 0-160 km/h, kilometre {:.1?} s (190 PS in 1975: 6.8, 16.0, 26.7); {}", [slow, to_160, km], sprint::range(&p, up, 5, 100.0 / 3.6));
        held(sprint_band, slow);
        if id == "190" {
            held("TO_160_190", to_160);
            held("KILOMETRE_190", km);
        }
        to_100.push(slow);
    }
    assert!(to_100[0] > to_100[1], "the stronger engine is the quicker: {to_100:?}");
}

/// Shortest stop from 100 km/h over several pedals, in neutral, on either tyre set.
#[test]
fn braking_from_100() {
    for (tyres, band) in [("70", "STOP_70"), ("50", "STOP_50")] {
        let mut car = Car::new(fitted(tyres, "190"));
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

/// The pedal pressed slowly from 160 km/h, so that the wheels lock before she stops, in neutral, until a wheel locks: the wheel, and the deceleration then [g].
fn first_to_lock(p: CarParams) -> (usize, f64) {
    let mut car = Car::new(p);
    car.shift_neutral();
    car.set_motion(Vector3::new(160.0 / 3.6, 0.0, 0.0), Vector3::zeros());
    for i in 0..10_000 {
        let pedal = (i as f64 * DT * 0.2).min(1.0);
        car.step(DT, &Controls { brake: pedal, ..Default::default() });
        let t = car.telemetry();
        assert!(t.speed > 3.0, "stopped with no wheel locked");
        if let Some(w) = t.wheels.iter().position(|w| w.spin_speed.abs() < 0.5) {
            println!("wheel {w} locks first, at pedal {pedal:.2}, {:.2} g, {:.0} km/h", -t.long_g, 3.6 * t.speed);
            assert_eq!(car.fault(), None);
            return (w, -t.long_g);
        }
    }
    panic!("no wheel locked");
}

/// With no valve found for the rear line, the brakes' split is the pistons': 60.0 % in front. The front's share of the load reaches that
/// at 1.06 g (by hand), past the tyres' grip: so the front axle locks first, on dry tarmac and on 0.7 of its grip.
#[test]
fn the_front_axle_locks_first() {
    let mut p = params();
    for t in [&mut p.tyre_front, &mut p.tyre_rear] {
        t.mux *= 0.7;
    }
    let (wheel, _) = first_to_lock(p);
    assert!(wheel < 2, "wheel {wheel}");
    println!("on dry tarmac:");
    let (wheel, g) = first_to_lock(params());
    assert!(wheel < 2, "wheel {wheel}");
    held("FIRST_LOCK", g);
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
    let [limit, understeer, lean] = on_40m(fitted("70", "190"));
    held("LIMIT_70", limit);
    held("UNDERSTEER", understeer);
    held("ROLL", lean);
    assert!(lean > 0.0, "she leans out of the bend: {lean}");
    let [limit, ..] = on_40m(fitted("50", "190"));
    held("LIMIT_50", limit);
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

/// The rear anti-roll bar works on the struts: with it she rolls less.
#[test]
fn the_rear_bar_holds_her_up() {
    let with = params();
    assert!(with.rear_arb > 0.0);
    let mut without = with.clone();
    without.rear_arb = 0.0;
    let run = |p: CarParams| {
        let mut car = Car::new(p);
        car.set_motion(Vector3::new(15.0, 0.0, 0.0), Vector3::zeros());
        for _ in 0..2000 {
            car.step(DT, &Controls { steer: 0.1, ..Default::default() });
        }
        assert_eq!(car.fault(), None);
        // (per g of her own: without the bar she also corners less at the same lock)
        roll(&car).to_degrees().abs() / centripetal_g(&car)
    };
    let (a, b) = (run(with), run(without));
    println!("roll with the bar {a:.2} deg/g, without {b:.2}");
    assert!(a < 0.99 * b, "the rear bar does too little: {a} {b}");
}

/// In the air with nothing damped, the springs' and the car's energy stays what it was while the wheels work on the springs, their
/// stops and the front bar. What it moves by is the integration's error, for it falls with the step. In the other cars' quarter steps
/// she gains more than a ten-thousandth of what the springs hold; in eighths she stays within it, gain and loss together.
#[test]
fn energy_is_conserved() {
    let gained = |parts: usize| {
        let mut p = params();
        p.n_flex = 0;
        p.modal_damping = 0.0;
        for c in [&mut p.front_coilover, &mut p.rear_coilover] {
            c.bump_damping = 0.0;
            c.rebound_damping = 0.0;
        }
        let Suspension::MacPherson(m) = &mut p.rear.suspension else { panic!("struts behind") };
        m.friction.mu = 0.0;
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
        for _ in 0..2000 * parts {
            car.step(DT / parts as f64, &Controls::default());
            (lo, hi, swing) = (lo.min(e(&car)), hi.max(e(&car)), swing.max(car.stored_energy()));
            let w = &car.telemetry().wheels;
            apart = apart.max((w[1].travel - w[0].travel).abs());
        }
        assert_eq!(car.fault(), None);
        println!("1/{parts} ms: {e0:.1} J, gained up to {:.4}, lost up to {:.4}, stored up to {swing:.1}; front wheels up to {:.1} mm apart", hi - e0, e0 - lo, 1e3 * apart);
        assert!(apart > 0.005, "the front bar never worked: {apart}");
        (hi - lo, swing)
    };
    let (coarse, _) = gained(4);
    let (fine, swing) = gained(8);
    assert!(fine < 1e-4 * swing && fine < 0.5 * coarse, "energy moved by {coarse}, {fine}");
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
    println!("step cost: la Scheggia {roadster:.1} us, la Visiera {out:.1} us; 1 kHz real time needs < 1000 us");
    // (A timing: asserted only with M7_PERF_ASSERT set, on an idle machine. The bound is la Gipippa's.)
    assert!(std::env::var_os("M7_PERF_ASSERT").is_none() || out < 200.0);
}

#[test]
fn rough_driving_stays_finite() {
    for tyres in ["70", "50"] {
        let mut car = Car::new(fitted(tyres, "190"));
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

/// Coasting in neutral, with the steering wheel held a little over for 0.3 s and then put straight and held there, she stops turning: from
/// `NUDGE` of the lock at least, up to near her top speed. How far more is printed, with the most she pulled aside on the way. A hard jerk
/// still spins her. No figure found; in words, nervous. (With la Zeppa's reference load on these larger tyres it was 0.012 at 235 km/h.) The search ends at 0.096: there it means at least that.
#[test]
fn she_steadies_after_a_nudge_at_speed() {
    for tyres in ["70", "50"] {
        for kmh in [160.0, 200.0, 220.0, 235.0] {
            let mut last = (0.0, 0.0);
            for n in 1..=24 {
                let over = 0.004 * n as f64;
                let mut car = Car::new(fitted(tyres, "190"));
                car.shift_neutral();
                car.set_motion(Vector3::new(kmh / 3.6, 0.0, 0.0), Vector3::zeros());
                let mut peak = 0.0f64;
                for i in 0..8000 {
                    let steer = if (200..500).contains(&i) { over } else { 0.0 };
                    car.step(DT, &Controls { steer, ..Default::default() });
                    peak = peak.max(car.telemetry().lat_g.abs());
                    if car.telemetry().yaw_rate.abs() > 1.0 {
                        break;
                    }
                }
                if car.telemetry().yaw_rate.to_degrees().abs() > 1.5 {
                    break;
                }
                last = (over, peak);
            }
            println!("{tyres}, {kmh} km/h: she comes back from {:.3} of the lock, {:.2} g", last.0, last.1);
            assert!(last.0 >= NUDGE, "{tyres}, {kmh} km/h: {last:?}");
        }
    }
}
