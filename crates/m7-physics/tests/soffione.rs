//! Il Soffione, the 2+2 coupe with a turbocharger (`assets/cars/soffione/car.ron`): masses and rest state, the file's worked-out
//! figures, suspension curves, steering, the engine's torque and its lag, performance beside the published figures, tyres, braking,
//! handling, energy, step cost. Every test prints its numbers (`-- --nocapture`). The sources are at the head of the car's file.
//!
//! What only a run can tell is held to a band of the list below. A band is a regression band around what the model gives, with the
//! published figure beside it: a miss stays a miss, and neither the band nor the car's file is moved to hide it.

use m7_physics::engine::EngineParams;
use m7_physics::integrate::rk4_step;
use m7_physics::nalgebra::{Isometry3, Vector3};
use m7_physics::occupants::Occupants;
use m7_physics::params::CarParams;
use m7_physics::turbo::P0;
use m7_physics::{springs, Car, CarFile, Controls};
use std::f64::consts::PI;

// (His valve's two figures are published ones, so nothing of theirs is worked out again.)
#[allow(dead_code)]
mod brakes;
mod built;
mod sprint;
use built::as_built;
use sprint::{flat_out, from_rest, with_change};

const DT: f64 = 0.001;
const WB: f64 = 2.4;
const G: f64 = 9.81;
const RPM: f64 = PI / 30.0;

/// Lowest and highest value of a result: what he did when he was made, not a fit to the period figure beside it.
type Band = (f64, f64);

/// Wheel rate over sprung corner [Hz]: no figure found. By hand 1.31 and 1.39.
const RIDE_FRONT: Band = (1.27, 1.34);
const RIDE_REAR: Band = (1.35, 1.43);
/// Frame, strut mounts against the rear mounts [Nm/deg]: no figure found.
const TORSION: Band = (7580.0, 8050.0);
/// Torque in steady running at full load, the 220 [Nm]. The maker's brochure: 192 or 232 at 1500 rpm, by its torque and its power curve;
/// 271 and 272 at 2000, a miss.
const NM_220_1500: Band = (225.66, 235.81);
const NM_220_2000: Band = (299.17, 312.63);
/// Throttle opened from a tenth at constant revs, to 90 % of the boost's rise [s], for each engine. Unproven: no published
/// time was found.
const LAG_220_2000: Band = (2.14, 2.46);
const LAG_220_2500: Band = (1.24, 1.43);
const LAG_220_3000: Band = (0.86, 0.99);
const LAG_220_4000: Band = (0.53, 0.62);
const LAG_220_5000: Band = (0.39, 0.45);
const LAG_250_2000: Band = (3.85, 4.43);
const LAG_250_2500: Band = (1.78, 2.05);
const LAG_250_3000: Band = (1.13, 1.30);
const LAG_250_4000: Band = (0.69, 0.80);
const LAG_250_5000: Band = (0.51, 0.59);
/// In fourth, from full boost off the throttle for three seconds and then flat out at about these revs, to 1.5 bar [s]. Unproven, as above.
const ROAD_LAG_2500: Band = (0.69, 0.79);
const ROAD_LAG_3500: Band = (0.45, 0.52);
/// Flat out in one gear from a steady speed [s]. With the 220: 11.9 and 15.1, a named magazine's test of July 1985 (a lap-times site's figures,
/// seen in a search's extract). With the 250: 8.5 and 10.3, a named magazine's comparison of 1988 (as an owners' forum copies it). Too quick:
/// a miss, and the size in seconds of the boost that comes too early.
const IN_4TH_40_100_220: Band = (10.02, 10.47);
const IN_5TH_60_120_220: Band = (12.24, 12.79);
const IN_4TH_60_100_250: Band = (6.14, 6.42);
const IN_5TH_80_120_250: Band = (7.79, 8.14);
/// Kerb to kerb [m]: 10.3 (two databases), which his rack's travel is set by; a road test of the later open car has 10.75.
const TURNING_CIRCLE: Band = (10.15, 10.45);
/// Top speed [km/h]. With the 220: 244.4 in a named magazine's test of November 1986, 252 in another's; 245 is the maker's claim; 255 a
/// named magazine's test, of a car whose engine is not said. With the 250: 260 in a table without a source.
const TOP_220: Band = (250.0, 260.0);
const TOP_250: Band = (259.5, 270.0);
/// 0-100 km/h with a driver's changes [s], from a tester's start and from idle. With the 220: 6.3 in a named magazine's test of
/// November 1986 (1470 kg as tested), as the maker claims; 5.9 in another named
/// magazine's test, as a collectors' page quotes it; 6.1 in a named weekly's comparison of 1986, not said whether measured. The named tests are to 60 mph: 6.30 (television, 1986 car) and 5.9 (a magazine, 1987). With the 250: 5.9 in a table without a
/// source. A miss.
const TO_100_220: Band = (6.56, 6.97);
const TO_100_250: Band = (6.28, 6.67);
const TO_100_FROM_IDLE_220: Band = (6.70, 7.11);
const TO_100_FROM_IDLE_250: Band = (6.39, 6.79);
/// A kilometre from idle [s]. With the 220: 26.5, the maker's claim (an owners' club).
const KILOMETRE_220: Band = (26.43, 27.62);
const KILOMETRE_250: Band = (25.61, 26.76);
/// 100-0 km/h, the best pedal [m]. An owners' forum has 123 ft from 60 mph, 40.2 m from 100 km/h.
const STOP_55: Band = (39.8, 43.2);
const STOP_50: Band = (39.7, 43.1);
/// Deceleration at which the first wheel locks [g]: no figure found. It was a front one.
const FIRST_LOCK: Band = (0.92, 1.0);
/// From 100 km/h with no wheel locked, the heading held and the steering wheel still [m]: no figure found.
const STOP_UNLOCKED: Band = (42.09, 44.69);
const STOP_UNLOCKED_STILL: Band = (42.18, 44.79);
/// On 40 m. An owners' forum has 0.88 to 0.91 g, without a source. A miss.
const LIMIT_55: Band = (0.81, 0.87);
const LIMIT_50: Band = (0.82, 0.88);
/// On 40 m, understeer [deg/g] and roll [deg/g]: no figure found.
const UNDERSTEER: Band = (0.82, 0.98);
const ROLL: Band = (3.59, 3.89);
/// Largest body slip after lifting off in a bend [deg], without and with a little brake.
const LIFT_OFF: Band = (1.25, 2.09);
const LIFT_OFF_BRAKING: Band = (1.48, 2.46);

const BANDS: [(&str, Band); 41] = [
    ("NM_220_1500", NM_220_1500),
    ("NM_220_2000", NM_220_2000),
    ("RIDE_FRONT", RIDE_FRONT),
    ("RIDE_REAR", RIDE_REAR),
    ("TORSION", TORSION),
    ("LAG_220_2000", LAG_220_2000),
    ("LAG_220_2500", LAG_220_2500),
    ("LAG_220_3000", LAG_220_3000),
    ("LAG_220_4000", LAG_220_4000),
    ("LAG_220_5000", LAG_220_5000),
    ("LAG_250_2000", LAG_250_2000),
    ("LAG_250_2500", LAG_250_2500),
    ("LAG_250_3000", LAG_250_3000),
    ("LAG_250_4000", LAG_250_4000),
    ("LAG_250_5000", LAG_250_5000),
    ("ROAD_LAG_2500", ROAD_LAG_2500),
    ("ROAD_LAG_3500", ROAD_LAG_3500),
    ("IN_4TH_40_100_220", IN_4TH_40_100_220),
    ("IN_5TH_60_120_220", IN_5TH_60_120_220),
    ("IN_4TH_60_100_250", IN_4TH_60_100_250),
    ("IN_5TH_80_120_250", IN_5TH_80_120_250),
    ("TURNING_CIRCLE", TURNING_CIRCLE),
    ("TOP_220", TOP_220),
    ("TOP_250", TOP_250),
    ("TO_100_220", TO_100_220),
    ("TO_100_250", TO_100_250),
    ("TO_100_FROM_IDLE_220", TO_100_FROM_IDLE_220),
    ("TO_100_FROM_IDLE_250", TO_100_FROM_IDLE_250),
    ("KILOMETRE_220", KILOMETRE_220),
    ("KILOMETRE_250", KILOMETRE_250),
    ("STOP_55", STOP_55),
    ("STOP_50", STOP_50),
    ("FIRST_LOCK", FIRST_LOCK),
    ("STOP_UNLOCKED", STOP_UNLOCKED),
    ("STOP_UNLOCKED_STILL", STOP_UNLOCKED_STILL),
    ("LIMIT_55", LIMIT_55),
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
    CarFile::of_the_repository("soffione")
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
    let mut p = file.params_on(tyres).expect("a tyre set of his");
    p.engine = file.engine(engine).expect("an engine of his").clone();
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

/// Published: 1280 kg ready to drive (databases), 50.7 % of it on the front wheels; both are what the file's list of masses was
/// filled up to. With the driver of 75 kg: 1355 kg, 50.2 %.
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
    assert!((i.total_mass - (1280.0 + 75.0)).abs() < 0.5, "{}", i.total_mass);
    assert!((i.unsprung_mass - 2.0 * (40.55 + 46.2)).abs() < 0.01);
    assert!((front - 0.5022).abs() < 0.005, "{front}");
    for (f, d) in fz.iter().zip(i.design_loads) {
        assert!((f / d - 1.0).abs() < 0.02, "{f} {d}");
    }
}

/// Published: 125 mm of clearance, unladen (database).
#[test]
fn ride_height_clearance_and_ride_frequencies() {
    let car = car();
    let p = car.params();
    let i = car.info();
    let origin = car.chassis_pose().translation.y;
    assert!(origin.abs() < 0.005, "{origin}");
    for (w, y) in [(0, p.front.suspension.wheel_centre().y), (2, p.rear.suspension.wheel_centre().y)] {
        // (each side carries its own load: the driver sits on the left)
        let mean = 0.5 * (car.wheel_pose(w).translation.y + car.wheel_pose(w + 1).translation.y);
        println!("axle of wheel {w}: centres {:.1} mm up (file {:.1})", 1e3 * mean, 1e3 * y);
        assert!((mean - y).abs() < 0.003, "{mean}");
    }
    let def = &car.frame_model().def;
    let low = p.body.contact.points.iter().map(|(n, dy)| car.frame_nodes()[def.index(&format!("{n}_r"))].y + dy + origin).fold(f64::MAX, f64::min);
    println!("clearance {:.0} mm with the driver (125 unladen)", 1e3 * low);
    assert!((0.108..0.125).contains(&low), "{low}");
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
    close("front brake", p.brakes.front_max, 2.0 * 0.38 * line * (area(0.036) + area(0.038)) * (0.298 + 0.194) / 4.0);
    close("rear brake", p.brakes.rear_max, 2.0 * 0.38 * line * (area(0.028) + area(0.030)) * (0.299 + 0.195) / 4.0);
    let valve = p.brakes.rear_valve.as_ref().expect("a valve");
    close("line pressure", valve.line, line);
    assert_eq!((valve.cut_in, valve.share, valve.cut_in_per_travel), (18e5, 0.46, 0.0));
    close("hand brake", p.brakes.handbrake_max, 400.0 * 7.0 * 0.7 / 2.0 * 4.0 * 2.5 * 0.09);
    close("rack [m/rad]", p.steering.rack_per_rad, 0.130 / 18.85);
    close("drag area", p.aero.cda, 0.33 * 1.89);
    for (got, (a, b)) in p.driveline.ratios.iter().zip([(35.0, 10.0), (35.0, 17.0), (35.0, 25.0), (30.0, 29.0), (29.0, 35.0)]) {
        close("gear", *got, a / b);
    }
    close("reverse", p.driveline.reverse, 42.0 / 12.0);
    close("final drive", p.driveline.final_drive, 27.0 / 8.0);
    close("clutch", p.driveline.clutch_capacity, 2.0 * 0.35 * 6800.0 * 0.098);

    let car = Car::new(p.clone());
    let ratio = car.info().motion_ratio.map(f64::abs);
    close("front motion ratio", ratio[1], 0.9637);
    close("rear motion ratio", ratio[3], 0.9257);
    let lb_in = 4.448_222 / 0.0254;
    close("rear spring", p.rear_coilover.rate, 126.0 * lb_in / 0.9257f64.powi(2));
    // The torsion bar's length for that rate, 23.5 mm thick on an arm of 0.419 m: half the car's width at its tube.
    let length = springs::bar_rate(0.0235, 1.0) / (126.0 * lb_in * 0.419f64.powi(2));
    println!("torsion bar's length: {length:.2} m");
    assert!((0.5..0.7).contains(&length), "{length}");
    // An anti-roll bar at its ends [N/m]: its torsion over the arm, and the two arms' bending as cantilevers.
    let bar = |d: f64, length: f64, arm: f64| {
        let bend = 3.0 * 206e9 * PI * d.powi(4) / 64.0 / arm.powi(3);
        1.0 / (arm * arm / springs::bar_rate(d, length) + 2.0 / bend)
    };
    close("front bar", p.front_arb, bar(0.0225, 0.787, 0.1905) * 0.625 * 0.625);
    close("rear bar", p.rear_arb, bar(0.018, 0.95, 0.20) * 0.43 * 0.43);

    // Tyres: the size gives the diameter, the pressure the radial rate.
    for (key, front, rear) in [("55", (0.205, 0.55), (0.225, 0.50)), ("50", (0.225, 0.50), (0.245, 0.45))] {
        let set = file.tyre_set(key).expect("his tyres");
        for (t, (width, aspect)) in [(&set.front, front), (&set.rear, rear)] {
            let radius = 8.0 * 0.0254 + aspect * width;
            close("tyre radius", t.radius, radius);
            close("radial rate", t.k_radial, 118_324.607 * 2.5 / 1.8 * (width * 2.0 * radius / (0.145 * 0.5622f64)).sqrt());
            close("pressure", t.pressure().expect("an inflation law"), 2.5);
        }
    }
    // Dampers: 0.2 and 0.4 of critical at the wheel, over the unit's motion ratio squared; half the sprung mass of each corner.
    for (unit, wheel_rate, kg, r) in [(&p.front_coilover, 20246.0, 299.7, 0.9637f64), (&p.rear_coilover, 22066.0, 291.1, 1.0259)] {
        let critical = 2.0 * (wheel_rate * kg as f64).sqrt() / (r * r);
        close("bump damping", unit.bump_damping, 0.2 * critical);
        close("rebound damping", unit.rebound_damping, 0.4 * critical);
    }
    // Both engines: friction by the displacement, inertia from the parts, published points and the torque per bar between them.
    let disc = |kg: f64, r: f64| 0.5 * kg * r * r;
    for (id, points, per_bar) in [
        ("220", [(3500.0, 330.0), (5800.0, 220.0 * 735.499 / (5800.0 * RPM))], [(0.0, 100.0), (1000.0, 168.0), (2000.0, 190.0), (3000.0, 202.0), (5000.0, 208.0)]),
        ("250", [(4000.0, 350.0), (6000.0, 250.0 * 735.499 / (6000.0 * RPM))], [(0.0, 103.0), (1000.0, 173.0), (2000.0, 197.0), (3000.0, 209.0), (5000.0, 210.0)]),
    ] {
        let e = file.engine(id).expect("his engine");
        let turbo = e.turbo.as_ref().expect("his turbocharger");
        let wot = |rpm: f64| e.wot.iter().find(|w| w.0 == rpm).expect("a point of the table").1;
        let litres = 2.479 / 2.0;
        close("friction", e.friction[0], 12.0 * litres);
        close("friction with speed", e.friction[1], 0.025 * litres);
        for (rpm, nm) in points {
            close("published torque", wot(rpm), nm);
        }
        for (rpm, nm) in per_bar {
            let omega = rpm * RPM;
            close("torque at a pressure", wot(rpm), nm * turbo.held(rpm) / 1e5 - e.friction[0] - e.friction[1] * omega - e.friction[2] * omega * omega);
        }
        let parts = 0.035 + disc(7.95, 0.14) + disc(8.0, 0.12) + 0.004 + 0.004 + 0.002;
        assert!((e.inertia / parts - 1.0).abs() < 5e-3, "engine inertia {parts}");
        assert!((turbo.rotor_inertia / turbo.inertia_by_size() - 1.0).abs() < 5e-3, "rotor inertia {}", turbo.inertia_by_size());
        close("displacement", turbo.displacement, PI / 4.0 * 0.1 * 0.1 * 0.0789 * 4.0);
        assert!((turbo.intake_volume / (PI / 4.0 * 0.052 * 0.052 * 2.0 + 0.005) - 1.0).abs() < 0.03);
    }
    // Wheel-centre heights: the radius less the sag under the corner's load.
    let loads = car.info().design_loads;
    for (axle, t, y) in [(0, &p.tyre_front, p.front.suspension.wheel_centre().y), (2, &p.tyre_rear, p.rear.suspension.wheel_centre().y)] {
        close("wheel centre", y, t.radius - 0.5 * (loads[axle] + loads[axle + 1]) / t.k_radial);
    }
}

/// Camber [deg], toe-in [deg] and contact point of an axle's right wheel, both wheels `s` metres up.
fn wheel_at(car: &Car, axle: usize, s: f64) -> (f64, f64, Vector3<f64>) {
    let mut v = [0.0; 4];
    (v[2 * axle], v[2 * axle + 1]) = (s, s);
    let p: Isometry3<f64> = car.wheel_poses_at(v, 0.0).expect("a pose")[2 * axle + 1];
    let (across, ahead) = (p.rotation * Vector3::z(), p.rotation * Vector3::x());
    let contact = p.translation.vector + (across * across.y - Vector3::y()).normalize() * 0.300;
    (-across.y.asin().to_degrees(), (-ahead.z.atan2(ahead.x)).to_degrees(), contact)
}

/// Camber and toe over the travel, and the roll centres. Rear: an owner measured 0.23 to 0.25 deg of camber for a degree of the half
/// shaft, 31 to 34 deg/m on a shaft of 0.42 m (the arm's sweep was worked out from it). Front: 4 to 6 in of roll centre reckoned by owners.
#[test]
fn suspension_curves() {
    let car = car();
    for (axle, name, gain, centre) in [(0, "front", (-0.035, -0.003), (0.08, 0.12)), (1, "rear", (-0.037, -0.030), (0.08, 0.12))] {
        for mm in [-60.0, -30.0, 0.0, 30.0, 60.0] {
            let (camber, toe, at) = wheel_at(&car, axle, 1e-3 * mm);
            println!("{name} {mm:+.0} mm: camber {camber:+.2} deg, toe-in {toe:+.3} deg, half track {:.1} mm", 1e3 * at.z);
        }
        let (up, mid, down) = (wheel_at(&car, axle, 0.03), wheel_at(&car, axle, 0.0), wheel_at(&car, axle, -0.03));
        let per_mm = (up.0 - down.0) / 60.0;
        let path = (up.2 - down.2) / 0.06;
        let roll_centre = mid.2.y + mid.2.z * path.z / path.y;
        println!("{name}: {per_mm:+.4} deg/mm, roll centre {:.0} mm", 1e3 * roll_centre);
        assert!((gain.0..gain.1).contains(&per_mm), "{name}: {per_mm}");
        assert!((centre.0..centre.1).contains(&roll_centre), "{name}: {roll_centre}");
        assert!((up.1 - mid.1).abs() < 0.2 && (down.1 - mid.1).abs() < 0.2, "{name}: steers in bump");
    }
}

/// Rotor [rad/s] and pressure above the ambient [Pa] after `time` seconds at one engine speed and throttle.
fn blown(e: &EngineParams, from: [f64; 2], rpm: f64, m: f64, time: f64, mut each: impl FnMut(f64, [f64; 2])) -> [f64; 2] {
    let mut x = from;
    for i in 0..(time / DT) as usize {
        rk4_step(&mut x, DT, |s, d| {
            let f = e.turbo.as_ref().expect("a turbocharger").flow(rpm, m, 1.0, s[0], s[1]);
            (d[0], d[1]) = (f.rotor, f.pressure);
        });
        each((i + 1) as f64 * DT, x);
    }
    x
}

/// Full-load torque with the pressure the turbocharger really gives [Nm], and that pressure [bar].
fn full_load(e: &EngineParams, rpm: f64) -> (f64, f64) {
    let x = blown(e, [5000.0, 0.0], rpm, 1.0, 40.0, |_, _| ());
    (e.torque_blown(rpm * RPM, 1.0, 1.0, x[1]), (P0 + x[1]) / 1e5)
}

/// Each engine's two published points, with the turbocharger's own pressure: largest torque and largest power. And the boost by the
/// workshop manual: 1.75 bar at about 3000 rpm, 1.52 +- 0.03 at 5800, for the later engine 1.75 at both.
#[test]
fn engines_have_their_published_points() {
    for (id, nm, nm_at, ps, ps_at, end) in [("220", 330.0, 3500.0, 220.0, 5800.0, 1.52), ("250", 350.0, 4000.0, 250.0, 6000.0, 1.75)] {
        let e = file().engine(id).expect("an engine of his").clone();
        let curve: Vec<_> = (2..=13).map(|i| 500.0 * i as f64).chain([5800.0]).map(|rpm| (rpm, full_load(&e, rpm))).collect();
        for (rpm, (t, bar)) in &curve {
            println!("{id}: {rpm:5.0} rpm {t:6.1} Nm {:6.1} kW {bar:.3} bar", t * rpm * RPM / 1e3);
        }
        let at = |rpm: f64| full_load(&e, rpm);
        if id == "220" {
            // The maker's sales brochure prints a full-load curve twice, as torque and as power, and the two differ: read off both [Nm].
            // He agrees with them at 1000, 1500 and 3000 rpm; at 2000 he is too strong, a miss.
            for (rpm, one, other) in [(1000.0, 156.0, 167.0), (1500.0, 192.0, 232.0), (2000.0, 271.0, 272.0), (2500.0, 300.0, 307.0), (3000.0, 311.0, 330.0)] {
                println!("{id}: {rpm:.0} rpm {:.0} Nm, the brochure's curves {one:.0} and {other:.0}", at(rpm).0);
            }
            held("NM_220_1500", at(1500.0).0);
            held("NM_220_2000", at(2000.0).0);
        }
        assert!((at(nm_at).0 / nm - 1.0).abs() < 0.025, "{id}: {}", at(nm_at).0);
        let kw = at(ps_at).0 * ps_at * RPM / 1e3;
        assert!((kw / (ps * 0.735_499) - 1.0).abs() < 0.025, "{id}: {kw}");
        assert!(curve.iter().all(|(rpm, (t, _))| t * rpm * RPM / 1e3 < 1.025 * ps * 0.735_499 && *t < 1.025 * nm));
        assert!((at(3000.0).1 - 1.75).abs() < 0.03 && (at(5800.0).1 - end).abs() <= 0.03, "{id}");
        // (the full-load curve of the file is the published one at these points)
        let w = |rpm: f64| e.wot.iter().find(|w| w.0 == rpm).expect("a point").1;
        assert!(w(nm_at) == nm && (w(ps_at) * ps_at * RPM / 1e3 / (ps * 0.735_499) - 1.0).abs() < 1e-3);
    }
}

/// The lag at one engine speed held: from a throttle just shut (a tenth) for ten seconds, to 90 % of the boost's rise [s]. Unproven:
/// no published time was found. A period road test has it in words alone: under 3000 rpm the wait is no worse than for an engine without
/// a turbocharger to reach its good revs.
#[test]
fn how_long_the_boost_takes_to_come() {
    for id in ["220", "250"] {
        let e = file().engine(id).expect("an engine of his").clone();
        let lags = [2000.0, 2500.0, 3000.0, 4000.0, 5000.0].map(|rpm| {
            let shut = blown(&e, [5000.0, 0.0], rpm, 0.1, 10.0, |_, _| ());
            let full = blown(&e, shut, rpm, 1.0, 40.0, |_, _| ());
            let mut at = f64::MAX;
            blown(&e, shut, rpm, 1.0, 40.0, |t, x| {
                if x[1] > shut[1] + 0.9 * (full[1] - shut[1]) {
                    at = at.min(t);
                }
            });
            println!("{id}: at {rpm:.0} rpm {at:.2} s, rotor from {:.0} to {:.0} rpm", shut[0] / RPM, full[0] / RPM);
            at
        });
        for (name, lag) in ["2000", "2500", "3000", "4000", "5000"].iter().zip(lags) {
            held(&format!("LAG_{id}_{name}"), lag);
        }
        assert!(lags.iter().rev().is_sorted());
    }
}

/// The same on the road, in fourth: flat out until the boost is there, three seconds off the throttle, then flat out again. The time to 1.5
/// bar, and how the car's push grows. (With the throttle shut the model's engine passes no air, so the rotor slows more than a real one.)
#[test]
fn the_boost_comes_late_on_the_road() {
    let mut car = car();
    for (rpm, band) in [(2500.0, "ROAD_LAG_2500"), (3500.0, "ROAD_LAG_3500")] {
        as_built(&mut car);
        for _ in 1..4 {
            car.step(DT, &Controls { shift_up: true, ..Default::default() });
            for _ in 0..600 {
                car.step(DT, &Controls::default());
            }
        }
        assert_eq!(car.gear(), 4);
        car.set_motion(Vector3::new((rpm - 900.0) * RPM / (1.0345 * 3.375) * 0.31, 0.0, 0.0), Vector3::zeros());
        // (lifting a little faster, so that three seconds off the throttle end about there)
        while car.telemetry().rpm < rpm + 250.0 {
            car.step(DT, &Controls { throttle: 1.0, ..Default::default() });
        }
        assert!(P0 + car.telemetry().boost > 1.65e5);
        for _ in 0..3000 {
            car.step(DT, &Controls::default());
        }
        let from = *car.telemetry();
        let (mut at, mut torque) = (f64::MAX, Vec::new());
        for i in 0..8000 {
            car.step(DT, &Controls { throttle: 1.0, ..Default::default() });
            let t = car.telemetry();
            if i % 250 == 249 && i < 3000 {
                torque.push(t.engine_torque);
            }
            if P0 + t.boost > 1.5e5 {
                at = at.min((i + 1) as f64 * DT);
            }
        }
        assert_eq!(car.fault(), None);
        println!("from {:.0} rpm, rotor {:.0} rpm: 1.5 bar after {at:.2} s; torque each quarter second {torque:.0?} Nm", from.rpm, from.turbo_rpm);
        assert!(torque[0] < 0.75 * torque[11], "no lag: {torque:?}");
        held(band, at);
    }
}

/// Flat out in one gear from a steady speed, the measure period tests give for the pull from low revs: it holds the revs at which the boost
/// comes, the time it takes and the torque there. The driver alone, as in every other run; and with a passenger, since the tests do not say
/// what load they had.
#[test]
fn pulls_in_one_gear() {
    let file = file();
    for (engine, gear, from, to, published, name) in [
        ("220", 4, 40.0, 100.0, 11.9, "IN_4TH_40_100_220"),
        ("220", 5, 60.0, 120.0, 15.1, "IN_5TH_60_120_220"),
        ("250", 4, 60.0, 100.0, 8.5, "IN_4TH_60_100_250"),
        ("250", 5, 80.0, 120.0, 10.3, "IN_5TH_80_120_250"),
    ] {
        let pull = |occupants: Occupants| {
            let mut p = file.params_for(occupants).unwrap();
            p.engine = file.engine(engine).unwrap().clone();
            let mut car = Car::new(p);
            for _ in 1..gear {
                car.step(DT, &Controls { shift_up: true, ..Default::default() });
                for _ in 0..600 {
                    car.step(DT, &Controls::default());
                }
            }
            assert_eq!(car.gear(), gear);
            car.set_motion(Vector3::new(from / 3.6, 0.0, 0.0), Vector3::zeros());
            // (the speed held, until the rotor's is steady too)
            let mut held = 0.0;
            for _ in 0..20_000 {
                let short = from / 3.6 - car.telemetry().speed;
                held = f64::clamp(held + 0.3 * DT * short, -0.5, 0.5);
                car.step(DT, &Controls { throttle: (0.08 + 0.4 * short + held).clamp(0.0, 1.0), ..Default::default() });
            }
            assert!((car.telemetry().speed * 3.6 - from).abs() < 0.3, "{} km/h", car.telemetry().speed * 3.6);
            let mut t = 0.0;
            while car.telemetry().speed < to / 3.6 {
                car.step(DT, &Controls { throttle: 1.0, ..Default::default() });
                t += DT;
                assert!(t < 60.0);
            }
            t
        };
        let alone = pull(file.default_occupants());
        let two = pull(file.default_occupants().with_passenger());
        println!("{engine}: {from:.0} to {to:.0} km/h in gear {gear}: {alone:.1} s, with a passenger {two:.1} s (published {published})");
        held(name, alone);
    }
}

/// Full lock, and the circle driven at walking pace both ways.
#[test]
fn lock_and_turning_circle() {
    let mut car = car();
    println!("lock {:.1} deg; toe {:.3?} and camber {:.2?} deg at -30, 0 and +30 mm", car.info().full_lock_deg, car.info().front_toe_deg, car.info().front_camber_deg);
    // By hand, both front wheels rolling on that circle: 28 deg at the outer one, 39 at the inner one, 33.5 between them.
    assert!((30.0..38.0).contains(&car.info().full_lock_deg.abs()));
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

/// Time to 100 km/h [s] as a tester starts (assumed: none of the tests says how): the revs held with the clutch pedal down, the pedal
/// let up over a moment, flat out but for the tyres' slip. The best of several tries at revs and moment, as testers do.
fn tested_sprint(p: &CarParams, up: f64) -> f64 {
    let mut best = (f64::MAX, 0.0, 0.0);
    let mut car = Car::new(p.clone());
    for revs in [2500.0f64, 3500.0] {
        for moment in [0.3, 1.1] {
            as_built(&mut car);
            for _ in 0..1500 {
                let throttle = (1.0 - 0.004 * (car.telemetry().rpm - revs)).clamp(0.0, 1.0);
                car.step(DT, &Controls { throttle, clutch: 1.0, brake: 1.0, ..Default::default() });
            }
            let (mut t, mut last, mut hold) = (0.0, -1.0, 1.0f64);
            while car.telemetry().speed < 100.0 / 3.6 && t < best.0 {
                let l = *car.telemetry();
                // (a slip says little below walking pace)
                let slip = (l.wheels[2].kappa.max(l.wheels[3].kappa) * l.speed / l.speed.max(3.0)).min(1.0);
                // (the foot lifts as the tyres pass the slip of their peak, and is back at once)
                hold = (hold + 0.002 * (0.14 - slip)).clamp(0.2, 1.0);
                let throttle = (hold + 6.0 * (0.14 - slip).min(0.0)).clamp(0.0, 1.0);
                let shift_up = l.rpm > up && (1..5).contains(&car.gear()) && t - last > 1.2;
                if shift_up {
                    last = t;
                }
                car.step(DT, &Controls { throttle, shift_up, clutch: (1.0 - t / moment).max(0.0), ..Default::default() });
                t += DT;
            }
            assert_eq!(car.fault(), None);
            if t < best.0 {
                best = (t, revs, moment);
            }
        }
    }
    println!("  the best start: {:.2} s, from {:.0} rpm with the clutch let in over {:.1} s", best.0, best.1, best.2);
    best.0
}

/// Each engine: top speed, and the sprints with a driver's changes (`sprint::CHANGE`). Changes a little past the power's peak.
///
/// The sprint is a miss, to 100 km/h on the maker's claim and to 60 mph on the named tests; the design note has the causes.
#[test]
fn performance_with_each_engine() {
    let mut to_100 = Vec::new();
    for (id, up) in [("220", 6200.0), ("250", 6400.0)] {
        let p = fitted("55", id);
        let mut car = Car::new(p.clone());
        flat_out(&mut car, up, 5, 120.0, |_, _| false);
        let t = car.telemetry();
        println!("{id}: {:.1} km/h in gear {} at {:.0} rpm (with the 220: 245 claimed, 255 in a named test of a car whose engine is not said)", 3.6 * t.speed, car.gear(), t.rpm);
        assert_eq!(car.gear(), 5);
        held(&format!("TOP_{id}"), 3.6 * t.speed);
        println!("{id}, the game's changes: 0-100 km/h from idle {:.1} s", from_rest(&p, up, 5, 100.0 / 3.6, 0.0).0);
        let p = with_change(&p, sprint::CHANGE);
        let (idle, km, _) = from_rest(&p, up, 5, 100.0 / 3.6, 1000.0);
        let (mile, quarter, there) = from_rest(&p, up, 5, 60.0 * 0.44704, 402.336);
        let slow = tested_sprint(&p, up);
        println!("{id}, a driver's changes: 0-100 km/h from idle {idle:.1} s, a tester's start {slow:.1} s (with the 220, named tests: 6.3 and 5.9); kilometre from idle {km:.1} s");
        println!("{id}: 0-60 mph from idle {mile:.1} s, a quarter mile {quarter:.1} s at {:.1} mph (with the 220, named tests: 6.30 s and 14.60 s at 95.0 mph; 5.9 s to 60 mph); {}", there / 0.44704, sprint::range(&fitted("55", id), up, 5, 100.0 / 3.6));
        held(&format!("TO_100_{id}"), slow);
        held(&format!("TO_100_FROM_IDLE_{id}"), idle);
        held(&format!("KILOMETRE_{id}"), km);
        to_100.push(idle);
    }
    assert!(to_100[1] < to_100[0], "the stronger engine is the quicker: {to_100:?}");
}

/// Shortest stop from 100 km/h over several pedals, in neutral, on either tyre set.
#[test]
fn braking_from_100() {
    for (tyres, band) in [("55", "STOP_55"), ("50", "STOP_50")] {
        let mut car = Car::new(fitted(tyres, "220"));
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

/// The axle that locks first over the grip a road can have, and the deceleration at which the first wheel locks on dry tarmac with the
/// steering wheel straight ahead.
#[test]
fn which_axle_locks_first() {
    assert_eq!(brakes::first_axles(&params()), "FFFFFF");
    brakes::a_light_pedal_is_let_through(&params());
    println!("on dry tarmac, the steering wheel straight ahead:");
    let (_, g) = brakes::first_to_lock(params(), false);
    held("FIRST_LOCK", g);
}

/// The shortest stop from 100 km/h with no wheel locked, his heading held and the steering wheel still, beside the same with one fixed
/// split, the valve's own in a stop of 0.85 g: 38.6 bar behind for 62.7 in front.
#[test]
fn stops_with_no_wheel_locked() {
    let [heading_held, wheel_still] = brakes::stops_beside_one_split(&params(), 38.6 / 62.7);
    held("STOP_UNLOCKED", heading_held);
    held("STOP_UNLOCKED_STILL", wheel_still);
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
    let [limit, understeer, lean] = on_40m(fitted("55", "220"));
    held("LIMIT_55", limit);
    held("UNDERSTEER", understeer);
    held("ROLL", lean);
    // He leans out of the bend and does not oversteer at small slip.
    assert!(lean > 0.0 && understeer > 0.0, "{lean} {understeer}");
    let [limit, ..] = on_40m(fitted("50", "220"));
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

/// The rear anti-roll bar works on the semi-trailing arms: with it he rolls less.
#[test]
fn the_rear_bar_holds_him_up() {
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
        // (per g of his own: without the bar he also corners less at the same lock)
        roll(&car).to_degrees().abs() / centripetal_g(&car)
    };
    let (a, b) = (run(with), run(without));
    println!("roll with the bar {a:.2} deg/g, without {b:.2}");
    assert!(a < 0.96 * b, "the rear bar does too little: {a} {b}");
}

/// In the air with nothing damped, the springs' and the car's energy stays what it was while the wheels work on the springs and on both
/// anti-roll bars. The run takes quarter steps: what changes at a whole one is the integration's error, which goes with the step.
#[test]
fn energy_is_conserved() {
    let mut p = params();
    p.n_flex = 0;
    p.modal_damping = 0.0;
    if let m7_physics::axle::Suspension::MacPherson(s) = &mut p.front.suspension {
        s.friction.mu = 0.0;
    }
    for c in [&mut p.front_coilover, &mut p.rear_coilover] {
        c.bump_damping = 0.0;
        c.rebound_damping = 0.0;
    }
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
    let (mut lo, mut hi, mut swing, mut apart) = (e0, e0, 0.0f64, [0.0f64; 2]);
    for _ in 0..8000 {
        car.step(0.25 * DT, &Controls::default());
        (lo, hi, swing) = (lo.min(e(&car)), hi.max(e(&car)), swing.max(car.stored_energy()));
        let w = &car.telemetry().wheels;
        for (axle, most) in apart.iter_mut().enumerate() {
            *most = most.max((w[2 * axle + 1].travel - w[2 * axle].travel).abs());
        }
    }
    assert_eq!(car.fault(), None);
    println!("{e0:.1} J, range {:.4} J, stored up to {swing:.1} J; the wheels of an axle up to {:.1} and {:.1} mm apart", hi - lo, 1e3 * apart[0], 1e3 * apart[1]);
    assert!(apart.iter().all(|a| *a > 0.005), "a bar never worked: {apart:?}");
    assert!(hi - lo < 2e-4 * swing, "energy gained {} or lost {}", hi - e0, e0 - lo);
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
    println!("step cost: la Scheggia {roadster:.1} us, il Soffione {out:.1} us; 1 kHz real time needs < 1000 us");
    // (A timing: asserted only with M7_PERF_ASSERT set, on an idle machine. The bound is la Gipippa's.)
    assert!(std::env::var_os("M7_PERF_ASSERT").is_none() || out < 200.0);
}

#[test]
fn rough_driving_stays_finite() {
    for tyres in ["55", "50"] {
        let mut car = Car::new(fitted(tyres, "220"));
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
