//! La Tozza, the short, wide hatchback with her engine behind the seats (`assets/cars/tozza/car.ron`): masses and rest state, the
//! file's worked-out figures, steering, performance beside its published figures, engines and tyres, braking, handling, energy,
//! step cost. Every test prints its numbers (`-- --nocapture`). The sources are at the head of the car's file.
//!
//! What only a run can tell is held to a band of the list below. A band is a regression band around what the model gives, with the
//! published figure beside it: a miss stays a miss, and neither the band nor the car's file is moved to hide it.

use m7_physics::engine::EngineParams;
use m7_physics::nalgebra::Vector3;
use m7_physics::params::CarParams;
use m7_physics::turbo::P0;
use m7_physics::{springs, Car, CarFile, Controls};
use std::f64::consts::PI;

mod bend;
mod brakes;
mod built;
mod sprint;
use built::as_built;
use sprint::{flat_out, from_rest, with_change};

const DT: f64 = 0.001;
const WB: f64 = 2.43;
const G: f64 = 9.81;

/// Lowest and highest value of a result: what she did when she was made, not a fit to the period figure beside it.
type Band = (f64, f64);

/// Body's torsional stiffness [Nm/deg]. No figure found; la Peperina's road car, on the same sections, has about 9000.
const TORSION: Band = (8600.0, 9020.0);
/// Ride frequencies with the driver alone, on the springs (the tyres left out) [Hz]. No figure found; by hand from the sheet's
/// rates 1.35 and 1.31.
const RIDE_FRONT: Band = (1.32, 1.38);
const RIDE_REAR: Band = (1.28, 1.34);
/// Circle to the outer front tyre's outside [m]. Published: 10.4 between kerbs (sheet, handbook, club page), a miss.
const TURNING_CIRCLE: Band = (9.52, 9.8);
/// Top speed [km/h]. With the 160: 195 and 204 in magazines' road tests; 200, the maker's claim; 210 (sheet), 209 and 202 in tables
/// without a source. Power and the rev limiter meet there. With
/// the 185: no figure found; the limiter holds her, not the power.
const TOP_160: Band = (209.2, 215.6);
const TOP_185: Band = (209.7, 216.1);
/// 0-100 km/h with a driver's changes [s]. With the 160: no road test to 100 km/h found; 6.90, the maker's claim, and 6.4 (sheet) and
/// 6.9 in tables without a source: a miss. With the 185: no figure found.
const TO_100_160: Band = (8.05, 8.55);
const TO_100_185: Band = (7.55, 8.02);
/// Standing 400 m and kilometre with a driver's changes, with the 160 [s]. No road test found. 15, the maker's claim for the 400 m,
/// and 15.0 and 27.8 (sheet, a table without a source): a miss.
const FOUR_HUNDRED: Band = (15.52, 16.48);
const KILOMETRE: Band = (27.78, 29.49);
/// 0-60 mph with a driver's changes, with the 160 [s]: 7.7 and 7.1 in magazines' road tests.
const TO_60_MPH: Band = (7.72, 8.19);
/// From 100 km/h with no wheel locked, the heading held and the steering wheel still [m]: no figure found.
const STOP_UNLOCKED: Band = (39.9, 42.4);
const STOP_UNLOCKED_STILL: Band = (40.2, 42.7);
/// Shortest stop from 100 km/h [m]. No figure found; plausible for the kind: 40 to 48.
const STOP_ROAD: Band = (39.1, 42.3);
const STOP_SEMI: Band = (35.7, 38.6);
/// Deceleration at which the first wheel locks, the pedal pressed slowly [g]. No figure found.
const FIRST_LOCK: Band = (0.97, 1.05);
/// On a radius of 40 m: highest lateral acceleration [g], understeer [deg/g] and roll [deg/g] from 0.1 to 0.4 g. Grip on the road
/// tyres: 0.94 in a magazine's road test, a miss. The others: no figures found.
const LIMIT_ROAD: Band = (0.84, 0.91);
const LIMIT_SEMI: Band = (0.95, 1.03);
const UNDERSTEER: Band = (0.34, 0.4);
const ROLL: Band = (3.43, 3.72);
/// From a fifth of the throttle to 90 % of the boost's rise at 3000 rpm [s]: no figure found. The lowest speed with 95 % of the boost, in
/// steps of 250 rpm: road tests feel the push begin at about 3000 rpm and strong from 3500 to 4000; earlier in steady running, a miss. The
/// largest torque [Nm]. Sheet: 210.
const LAG_3000: Band = (1.96, 2.25);
const FULL_BOOST_FROM: Band = (2200.0, 2300.0);
const TORQUE: Band = (207.2, 211.4);
/// Largest body slip after lifting off, and after lifting off with a light brake, at 0.5 g [deg]. No figure found.
const LIFT_OFF: Band = (1.46, 2.44);
const LIFT_OFF_BRAKING: Band = (1.94, 3.24);

const BANDS: [(&str, Band); 25] = [
    ("TO_60_MPH", TO_60_MPH),
    ("STOP_UNLOCKED", STOP_UNLOCKED),
    ("STOP_UNLOCKED_STILL", STOP_UNLOCKED_STILL),
    ("TORSION", TORSION),
    ("RIDE_FRONT", RIDE_FRONT),
    ("RIDE_REAR", RIDE_REAR),
    ("TURNING_CIRCLE", TURNING_CIRCLE),
    ("TOP_160", TOP_160),
    ("TOP_185", TOP_185),
    ("TO_100_160", TO_100_160),
    ("TO_100_185", TO_100_185),
    ("FOUR_HUNDRED", FOUR_HUNDRED),
    ("KILOMETRE", KILOMETRE),
    ("STOP_ROAD", STOP_ROAD),
    ("STOP_SEMI", STOP_SEMI),
    ("FIRST_LOCK", FIRST_LOCK),
    ("LIMIT_ROAD", LIMIT_ROAD),
    ("LIMIT_SEMI", LIMIT_SEMI),
    ("UNDERSTEER", UNDERSTEER),
    ("ROLL", ROLL),
    ("LAG_3000", LAG_3000),
    ("FULL_BOOST_FROM", FULL_BOOST_FROM),
    ("TORQUE", TORQUE),
    ("LIFT_OFF", LIFT_OFF),
    ("LIFT_OFF_BRAKING", LIFT_OFF_BRAKING),
];

/// Print a result beside its band and hold it to the band.
fn held(name: &str, value: f64) {
    let (_, (lo, hi)) = BANDS
        .iter()
        .find(|(n, _)| *n == name)
        .expect("a band of the list");
    println!("HELD {name}: {value:.3} ({lo} to {hi})");
    assert!((*lo..*hi).contains(&value), "{name}: {value}");
}

fn file() -> CarFile {
    CarFile::of_the_repository("tozza")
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

/// Sheet: 970 kg in running order, 386 of it in front; with a driver of 75 kg, 1045. Without the 70 kg of fuel: 900, 360 in front, as the
/// later version's handbook.
#[test]
fn mass_and_corner_weights() {
    let car = car();
    assert_eq!(car.fault(), None);
    let i = car.info();
    let fz = car.telemetry().wheels.map(|w| w.fz);
    let total: f64 = fz.iter().sum();
    let front = (fz[0] + fz[1]) / total;
    println!(
        "total {:.2} kg, sprung {:.2}, unsprung {:.2}; frame {:.2} + {:.2}",
        i.total_mass, i.sprung_mass, i.unsprung_mass, i.frame_tube_mass, i.frame_panel_mass
    );
    println!(
        "mass centre {:.3?}; loads {fz:.0?} N, design {:.0?}; front {:.1} %, left {:.1} %",
        i.cg,
        i.design_loads,
        100.0 * front,
        100.0 * (fz[0] + fz[2]) / total
    );
    assert!(
        (i.total_mass - (970.0 + 75.0)).abs() < 0.5,
        "{}",
        i.total_mass
    );
    assert!((i.unsprung_mass - 2.0 * (31.8 + 43.8)).abs() < 0.01);
    // The driver's 75 kg taken off again, at the shares the file gives him: the sheet's 386 in front of 970.
    let driver_x = 0.44 * -0.47 + 0.10 * 0.68 + 0.18 * 0.66 + 0.28 * -0.10;
    let kerb_front = (i.total_mass * (i.cg.x + WB / 2.0) - 75.0 * (driver_x + WB / 2.0)) / WB;
    println!("without the driver {kerb_front:.1} kg in front (sheet 386)");
    assert!((kerb_front - 386.0).abs() < 1.0, "{kerb_front}");
    let fuel_x = 0.574 * -0.10 + 0.426 * -0.60;
    let empty_front = kerb_front - 70.0 * (fuel_x + WB / 2.0) / WB;
    println!("without the fuel too {empty_front:.1} kg (handbook 360)");
    assert!((empty_front - 360.0).abs() < 1.0, "{empty_front}");
    for (f, d) in fz.iter().zip(i.design_loads) {
        assert!((f / d - 1.0).abs() < 0.02, "{f} {d}");
    }
}

/// The sill covers' height, 174 mm measured on two drawings less the 12 the driver sinks her: 162 with the driver and a full tank.
#[test]
fn ride_height_clearance_and_ride_frequencies() {
    let car = car();
    let p = car.params();
    let i = car.info();
    let origin = car.chassis_pose().translation.y;
    assert!(origin.abs() < 0.005, "{origin}");
    for (w, y) in [(0, 0.2559), (2, 0.2853)] {
        // (each side carries its own load: the driver sits on the left)
        let mean = 0.5 * (car.wheel_pose(w).translation.y + car.wheel_pose(w + 1).translation.y);
        println!(
            "wheels {w} and {}: centres {:.4?} and {:.4?} m",
            w + 1,
            car.wheel_pose(w).translation,
            car.wheel_pose(w + 1).translation
        );
        println!(
            "axle of wheel {w}: centres {:.1} mm up (file {:.1})",
            1e3 * mean,
            1e3 * y
        );
        assert!((mean - y).abs() < 0.003, "{mean}");
    }
    let def = &car.frame_model().def;
    let height = |name: &str| {
        let (_, dy) = p
            .body
            .contact
            .points
            .iter()
            .find(|(n, _)| n.as_str() == name)
            .expect("a contact point");
        car.frame_nodes()[def.index(&format!("{name}_r"))].y + dy + origin
    };
    let (front, rear) = (height("BB"), height("SR"));
    println!(
        "sill {:.0} mm up in front (file 162), {:.0} behind",
        1e3 * front,
        1e3 * rear
    );
    assert!(
        [front, rear].iter().all(|h| (h - 0.162).abs() < 0.006),
        "{front} {rear}"
    );
    println!(
        "wheel rates {:.0?} N/m, motion ratios {:.3?}",
        i.wheel_rate, i.motion_ratio
    );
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
    let area = PI / 4.0 * 0.054 * 0.054;
    let front = 2.0 * 0.38 * 100e5 * area * 0.104;
    close("front brake", p.brakes.front_max, front);
    close("rear brake", p.brakes.rear_max, front);
    close("line pressure", p.brakes.rear_valve.as_ref().expect("a valve").line, 100e5);
    brakes::the_valve_follows_from_its_assumption(&car(), false);
    close(
        "hand brake",
        p.brakes.handbrake_max,
        400.0 * 7.0 * 0.7 / 2.0 * 12.0 * 2.0 * 0.38 * 0.104,
    );
    close("drag area", p.aero.cda, 0.44 * 1.81);
    for (got, (a, b)) in p.driveline.ratios.iter().zip([
        (37.0, 11.0),
        (35.0, 17.0),
        (29.0, 21.0),
        (37.0, 35.0),
        (33.0, 38.0),
    ]) {
        close("gear", *got, a / b);
    }
    close("reverse", p.driveline.reverse, 35.0 / 11.0);
    close("final drive", p.driveline.final_drive, 35.0 / 9.0);
    close(
        "clutch",
        p.driveline.clutch_capacity,
        4.0 * 0.35 * 3500.0 * 0.081,
    );
    // Sheet: 3.2 turns of the steering wheel from lock to lock, 32.87 km/h per 1000 rpm in fifth.
    close(
        "rack's travel",
        p.steering.rack_travel,
        3.2 * PI * p.steering.rack_per_rad,
    );
    let fifth = 1.85 * 60.0 / (p.driveline.ratios[4] * p.driveline.final_drive);
    close(
        "fifth, on the sheet's 1850 mm round the tyre [km/h per 1000 rpm]",
        fifth,
        32.87,
    );
    // Form: crankshaft 10.8 kg, a rod 0.595, flywheel 3.785, with its ring 4.185, with the clutch 10.33.
    let engine = 10.8 * 0.035f64.powi(2)
        + 4.0 * 0.595 * 2.0 / 3.0 * 0.0385f64.powi(2)
        + 0.5 * 3.785 * 0.125f64.powi(2)
        + (4.185 - 3.785) * 0.130f64.powi(2)
        + 0.5 * (10.33 - 4.185) * 0.095f64.powi(2);
    assert!((p.engine.inertia - engine).abs() < 1e-3, "{engine}");

    // The turning parts: thin rings at a mean radius, discs between two radii [kg m2].
    let ring = |kg: f64, at: f64| kg * at * at;
    let disc = 0.5 * 5.2 * (0.070f64.powi(2) + 0.130f64.powi(2));
    close(
        "front wheel's inertia",
        p.driveline.wheel_inertia_front,
        ring(5.26, 0.135) + ring(7.5, 0.235) + disc + 0.01,
    );
    let final_drive = (0.02 + 0.002 * 3.8889f64.powi(2)) / 2.0;
    close(
        "rear wheel's inertia",
        p.driveline.wheel_inertia_rear,
        ring(6.3, 0.145) + ring(10.5, 0.260) + disc + final_drive + 0.01,
    );

    // The motion ratios the workings below use are the geometry's.
    let car = Car::new(p.clone());
    let ratio = car.info().motion_ratio.map(f64::abs);
    let ball = 0.9731;
    close("front motion ratio", ratio[1], ball);
    let ball_rear = 0.9616;
    close("rear motion ratio", ratio[3], ball_rear);
    // Sheet: the axle sinks so many millimetres for 100 kg.
    let at_the_wheel = |mm: f64| 100.0 * 9.80665 / (mm / 1e3) / 2.0;
    close(
        "front spring, at the ball joint",
        p.front_coilover.rate,
        at_the_wheel(38.0) / (ball * ball),
    );
    close(
        "rear spring, at the ball joint",
        p.rear_coilover.rate,
        at_the_wheel(27.0) / (ball_rear * ball_rear),
    );
    // The front torsion bar's length for that rate, 18.5 mm thick on an arm of 0.318 m: it must fit under the floor.
    let length = springs::bar_rate(0.0185, 1.0) / (p.front_coilover.rate * 0.318f64.powi(2));
    println!("torsion bar's length: {length:.2} m");
    assert!((0.5..0.8).contains(&length), "{length}");
    // Dampers: 0.2 and 0.4 of critical at the wheel, for the load each corner carries on its spring.
    let loads = car.info().design_loads;
    for (c, load, unsprung, mm, up) in [
        (
            &p.front_coilover,
            0.5 * (loads[0] + loads[1]),
            31.8,
            38.0,
            ball,
        ),
        (
            &p.rear_coilover,
            0.5 * (loads[2] + loads[3]),
            43.8,
            27.0,
            ball_rear,
        ),
    ] {
        let critical = 2.0 * (at_the_wheel(mm) * (load / G - unsprung)).sqrt() / (up * up);
        close("bump damping", c.bump_damping, 0.2 * critical);
        close("rebound damping", c.rebound_damping, 0.4 * critical);
    }
    // An anti-roll bar at its ends [N/m]: its torsion over the lever, the two arms' bending as cantilevers, and the straight's own
    // where the arms run outward.
    let bar = |d: f64, straight: f64, lever: f64, outward: f64| {
        let ei = 206e9 * PI * d.powi(4) / 64.0;
        let arms = 2.0 * lever.hypot(outward).powi(3) / (3.0 * ei);
        1.0 / (lever * lever / springs::bar_rate(d, straight)
            + arms
            + 2.0 * outward * outward * straight / (6.0 * ei))
    };
    let (on_arm, on_arm_rear) = (0.13 / 0.318 * ball, 0.22 / 0.365 * ball_rear);
    close(
        "front bar",
        p.front_arb,
        bar(0.021, 0.470, 0.140, 0.195) * on_arm * on_arm,
    );
    close(
        "rear bar",
        p.rear_arb,
        bar(0.023, 0.640, 0.250, 0.0) * on_arm_rear * on_arm_rear,
    );

    // Lean, in at the top: what is published for the car without driver and what the driver's weight adds by sinking her.
    let driver_front = 75.0 * (WB / 2.0 - 0.048) / WB / 2.0;
    let driver_rear = 75.0 / 2.0 - driver_front;
    let info = car.info();
    let front_sink = driver_front * G / at_the_wheel(38.0) * 1e3;
    // (the lean against the travel is a curve: a parabola through -30, 0 and +30 mm, from the sink back to rest)
    let [low, rest, high] = info.front_camber_deg;
    let (slope, bend) = ((high - low) / 60.0, (high + low - 2.0 * rest) / 1800.0);
    let leaned = bend * front_sink * front_sink - slope * front_sink;
    println!("driver: {driver_front:.1} kg on a front wheel, {driver_rear:.1} on a rear one; the front sinks {front_sink:.1} mm and leans {leaned:.2} deg more");
    assert!((p.front.static_camber_deg + 0.25 + leaned).abs() < 0.03);
    // (0.030 deg/mm behind: by hand from the arms)
    let rear_sink = driver_rear * G / at_the_wheel(27.0) * 1e3;
    println!("the rear sinks {rear_sink:.1} mm");
    assert!((p.rear.static_camber_deg + 2.0 + 25.0 / 60.0 + rear_sink * 0.030).abs() < 0.03);
    // 2.75 mm of toe-in between the rims' edges, 0.385 m apart, shared by the two wheels.
    close(
        "rear toe-in",
        p.rear.static_toe_in_deg,
        (0.00275f64 / 0.385).to_degrees() / 2.0,
    );

    // Tyres: the size gives the diameter, the pressure the radial rate.
    let road = file.tyre_set("road").expect("her tyres");
    close(
        "front tyre's radius",
        road.front.radius,
        0.340 / 2.0 + 0.55 * 0.190,
    );
    close(
        "rear tyre's radius",
        road.rear.radius,
        0.365 / 2.0 + 0.55 * 0.220,
    );
    for (key, widths) in [("road", [0.190, 0.220]), ("semi", [0.180, 0.230])] {
        let set = file.tyre_set(key).expect("her tyres");
        for (t, width, bar) in [(&set.front, widths[0], 1.5), (&set.rear, widths[1], 2.0)] {
            let size = (width * 2.0 * t.radius / (0.145 * 0.5622f64)).sqrt();
            close("radial rate", t.k_radial, 118_324.607 * bar / 1.8 * size);
            close("pressure", t.pressure().expect("an inflation law"), bar);
        }
    }
    // Wheel-centre heights: the radius less the sag under the corner's load.
    let loads = car.info().design_loads;
    for (axle, t, y) in [
        (0, &p.tyre_front, p.front.suspension.wheel_centre().y),
        (2, &p.tyre_rear, p.rear.suspension.wheel_centre().y),
    ] {
        let sag = 0.5 * (loads[axle] + loads[axle + 1]) / t.k_radial;
        close("wheel centre", y, t.radius - sag);
    }
}

/// Each engine's published points, largest torque and largest power, and that nothing on the curve exceeds them. (The stronger one's
/// torque is not published: her own by the powers' ratio.)
#[test]
fn engines_have_their_published_points() {
    // id, Nm, PS, at rpm
    for (id, nm, ps, at) in [
        ("160", 210.0, 160.0, 6000.0),
        ("185", 210.0 * 185.0 / 160.0, 185.0, 6000.0),
    ] {
        let e = file().engine(id).expect("an engine of hers").clone();
        let torque = e.wot.iter().map(|w| w.1).fold(0.0, f64::max);
        let kw = |w: &(f64, f64)| w.0 * PI / 30.0 * w.1 / 1e3;
        let best = e
            .wot
            .iter()
            .max_by(|a, b| kw(*a).total_cmp(&kw(*b)))
            .expect("a curve");
        println!(
            "{id}: {torque:.1} Nm ({nm:.1}), {:.2} kW ({:.2}) at {:.0} rpm ({at})",
            kw(best),
            ps * 0.735_499,
            best.0
        );
        assert!((torque / nm - 1.0).abs() < 2e-3);
        assert!((kw(best) / (ps * 0.735_499) - 1.0).abs() < 2e-3 && best.0 == at);
    }
}

/// Rotor speed [rad/s] and pressure over the ambient [Pa] after `time` seconds at one engine speed and throttle state; `each` sees every
/// step.
fn blown(
    e: &EngineParams,
    from: [f64; 2],
    rpm: f64,
    m: f64,
    time: f64,
    mut each: impl FnMut(f64, [f64; 2]),
) -> [f64; 2] {
    let slope = |x: [f64; 2]| {
        let f = e
            .blow(rpm * PI / 30.0, m, 1.0, x[0], x[1])
            .expect("a turbocharger");
        [f.rotor, f.pressure]
    };
    let mut x = from;
    let h = 2.5e-4;
    for i in 0..(time / h) as usize {
        // (midpoint rule)
        let a = slope(x);
        let b = slope([x[0] + 0.5 * h * a[0], x[1] + 0.5 * h * a[1]]);
        x = [x[0] + h * b[0], x[1] + h * b[1]];
        each((i + 1) as f64 * h, x);
    }
    x
}

/// The torque curves and the turbocharger's sizes, worked out again from what their comments give.
#[test]
fn the_engines_figures_follow_from_their_workings() {
    let file = file();
    let own = file.engine("160").expect("her engine");
    let kit = file.engine("185").expect("her kit");
    let close = |what: &str, a: f64, b: f64, within: f64| {
        println!("{what}: {a:.6} in the file, {b:.6} worked out");
        assert!((a - b).abs() <= within * b.abs(), "{what}: {a} {b}");
    };
    let at = |e: &EngineParams, rpm: f64| e.wot.iter().find(|w| w.0 == rpm).expect("a point").1;
    let friction = |rpm: f64| {
        let w = rpm * PI / 30.0;
        0.6985 * (12.0 + 0.025 * w + 2.0e-5 * w * w)
    };
    let held_160: f64 = P0 + 86_000.0;
    // Combustion torque goes with the pressure.
    let held_185 =
        held_160 * (at(kit, 6000.0) + friction(6000.0)) / (at(own, 6000.0) + friction(6000.0));
    for (e, held) in [(own, held_160), (kit, held_185)] {
        let t = e.turbo.as_ref().expect("a turbocharger");
        close("pressure held", t.held(6000.0), held, 1e-3);
        for (rpm, bare) in [(0.0, 55.0), (500.0, 72.0), (1000.0, 88.0), (1500.0, 103.0)] {
            let f = friction(rpm);
            close(
                "without boost, brought up",
                at(e, rpm),
                (bare + f) * held / P0 - f,
                2e-3,
            );
        }
        close(
            "at 1.1 times the peak's speed",
            at(e, 6600.0),
            at(e, 6000.0) * 0.93 / 1.1,
            2e-3,
        );
        close(
            "at 1.2 times",
            at(e, 7200.0),
            at(e, 6000.0) * 0.80 / 1.2,
            2e-3,
        );
        let rotor = 6.4e-6 * (60.17f64 / 52.0).powi(5) + 10.6e-6 * (58.93f64 / 43.0).powi(5);
        close("rotor's inertia", t.rotor_inertia, rotor, 3e-3);
        let inch = 0.0254;
        close("throat", t.turbine.throat, 0.42 * inch * 0.050, 0.01);
        close("valve", t.wastegate.valve, 0.5 * (0.0206 + 0.0254), 1e-3);
        let pipes = PI / 4.0 * (0.044f64.powi(2) * 2.2 + 4.0 * 0.040f64.powi(2) * 0.25);
        close(
            "intake volume",
            t.intake_volume,
            pipes + 0.0536 * 0.050 / 2.0 + 0.0007,
            0.01,
        );
        close(
            "displacement",
            t.displacement,
            PI / 4.0 * 0.076f64.powi(2) * 0.077 * 4.0,
            1e-3,
        );
    }
    for (a, b) in own.wot.iter().zip(&kit.wot).filter(|(a, _)| a.0 >= 2000.0) {
        close("the kit's torque", b.1, a.1 * 185.0 / 160.0, 1e-3);
    }
    // 117.7 kW at 310 g/kWh, 12 of air to one of fuel.
    let air = 117.68 * 0.310 / 3600.0 * 12.0;
    let t = own.turbo.as_ref().expect("a turbocharger");
    let full = t.held(6000.0) / (287.0 * t.charge_temp) * t.displacement * 50.0;
    close("filling", t.filling, air / full, 5e-3);
}

/// What the turbocharger makes of its sizes, the form's and the estimated ones: steady full-throttle torque at each speed, and the
/// time from a fifth of the throttle to 90 % of the boost's rise. That time is unproven: no published figure stands beside it.
/// Magazines' road tests say that the push begins at about 3000 rpm, is strong from 3500 to 4000, and one asks for more than 4000;
/// largest torque at 3250 (sheet).
#[test]
fn the_boost_comes_with_the_speed() {
    for id in ["160", "185"] {
        let file = file();
        let e = file.engine(id).expect("an engine of hers");
        let gate = e.turbo.as_ref().expect("a turbocharger").held(3000.0) - P0;
        let (mut full_from, mut best) = (None, (0.0f64, 0.0f64));
        for step in 6..=26 {
            let rpm = 250.0 * step as f64;
            let part = blown(e, [3000.0, 0.0], rpm, 0.2, 20.0, |_, _| ());
            let full = blown(e, part, rpm, 1.0, 20.0, |_, _| ());
            let mut lag = None;
            blown(e, part, rpm, 1.0, 20.0, |t, x| {
                if lag.is_none() && x[1] >= part[1] + 0.9 * (full[1] - part[1]) {
                    lag = Some(t);
                }
            });
            let torque = e.torque_blown(rpm * PI / 30.0, 1.0, 1.0, full[1]);
            let lag = lag.expect("it rises");
            println!("{id}, {rpm:.0} rpm: {:.2} bar over, rotor {:.0} rpm, {torque:.0} Nm, 90 % after {lag:.2} s", full[1] / 1e5, full[0] * 30.0 / PI);
            if full_from.is_none() && full[1] > 0.95 * gate {
                full_from = Some(rpm);
            }
            if torque > best.1 {
                best = (rpm, torque);
            }
            if id == "160" && rpm == 3000.0 {
                held("LAG_3000", lag);
            }
        }
        println!("{id}: largest torque {:.0} Nm at {:.0} rpm", best.1, best.0);
        if id == "160" {
            held("FULL_BOOST_FROM", full_from.expect("full boost"));
            held("TORQUE", best.1);
        }
    }
}

/// Full lock, and the circle driven at walking pace both ways. Published: 10.4 m between kerbs; the file's estimated steering arms with
/// the published ratio and turns lock further and turn in less, a miss (`steering` in the car's file).
#[test]
fn lock_and_turning_circle() {
    let mut car = car();
    println!(
        "lock {:.1} deg; toe {:.3?} and camber {:.2?} deg at -30, 0 and +30 mm",
        car.info().full_lock_deg,
        car.info().front_toe_deg,
        car.info().front_camber_deg
    );
    // By hand 38.9 on the inner wheel and 33.2 on the outer.
    assert!(
        (car.info().full_lock_deg.abs() - 38.9).abs() < 0.5,
        "{}",
        car.info().full_lock_deg
    );
    let mut widest = 0.0f64;
    for (way, outer) in [(1.0, 0), (-1.0, 1)] {
        as_built(&mut car);
        car.set_motion(Vector3::new(1.5, 0.0, 0.0), Vector3::zeros());
        let (mut lo, mut hi) = (Vector3::repeat(f64::MAX), Vector3::repeat(f64::MIN));
        for i in 0..40_000 {
            let v = car.telemetry().speed;
            car.step(
                DT,
                &Controls {
                    steer: way,
                    throttle: (0.3 * (1.5 - v)).clamp(0.0, 0.3),
                    ..Default::default()
                },
            );
            if i >= 10_000 {
                let at = car.wheel_pose(outer).translation.vector;
                (lo, hi) = (lo.inf(&at), hi.sup(&at));
            }
        }
        assert_eq!(car.fault(), None);
        let (x, z) = (hi.x - lo.x, hi.z - lo.z);
        assert!((x - z).abs() < 0.05, "not a whole circle: {x} {z}");
        println!(
            "way {way:+}: {:.2} m to the outer tyre's outside",
            x + 0.152
        );
        widest = widest.max(x + 0.152);
    }
    held("TURNING_CIRCLE", widest);
}

/// Each engine on the road tyres: top speed, and the sprints with a driver's changes (`sprint::CHANGE`), from idle and off the boost.
/// Changes a little past the power's peak.
#[test]
fn performance_with_each_engine() {
    let mut to_100 = Vec::new();
    for (id, up) in [("160", 6300.0), ("185", 6300.0)] {
        let p = fitted("road", id);
        let mut car = Car::new(p.clone());
        flat_out(&mut car, up, 5, 120.0, |_, _| false);
        let t = car.telemetry();
        println!("{id}: {:.1} km/h in gear {} at {:.0} rpm", 3.6 * t.speed, car.gear(), t.rpm);
        assert_eq!(car.gear(), 5);
        held(&format!("TOP_{id}"), 3.6 * t.speed);
        println!("{id}, the game's changes: 0-100 km/h {:.1} s", from_rest(&p, up, 5, 100.0 / 3.6, 0.0).0);
        let p = with_change(&p, sprint::CHANGE);
        let (hundred, metres, _) = from_rest(&p, up, 5, 100.0 / 3.6, 400.0);
        let (mile, quarter, there) = from_rest(&p, up, 5, 60.0 * 0.44704, 402.336);
        let kilometre = from_rest(&p, up, 5, 100.0 / 3.6, 1000.0).1;
        println!("{id}, a driver's changes: 0-60 mph {mile:.1} s, 0-100 km/h {hundred:.1}, 400 m {metres:.1}, a kilometre {kilometre:.1}, a quarter mile {quarter:.1} at {:.1} mph", there / 0.44704);
        println!("    (with the 160: 60 mph 7.7 and 7.1 in road tests; 100 km/h 6.90 and 400 m 15, the maker's claims; 6.4, 15.0 and 27.8 in a table without a source); to 60 mph {}", sprint::range(&fitted("road", id), up, 5, 60.0 * 0.44704));
        held(&format!("TO_100_{id}"), hundred);
        if id == "160" {
            held("TO_60_MPH", mile);
            held("FOUR_HUNDRED", metres);
            held("KILOMETRE", kilometre);
        }
        to_100.push(hundred);
    }
    assert!(to_100[0] > to_100[1], "the stronger engine is the quicker: {to_100:?}");
}

/// Shortest stop from 100 km/h over several pedals, in neutral, on either tyre set.
#[test]
fn braking_from_100() {
    for (tyres, band) in [("road", "STOP_ROAD"), ("semi", "STOP_SEMI")] {
        let mut car = Car::new(fitted(tyres, "160"));
        let mut best = f64::MAX;
        for pedal in [0.25, 0.3, 0.35, 0.4, 0.5, 0.6, 0.7, 0.8, 1.0] {
            as_built(&mut car);
            car.shift_neutral();
            car.set_motion(Vector3::new(100.0 / 3.6, 0.0, 0.0), Vector3::zeros());
            let x0 = car.cg_position();
            let mut locked = [false; 4];
            for _ in 0..15_000 {
                car.step(
                    DT,
                    &Controls {
                        brake: pedal,
                        ..Default::default()
                    },
                );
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
            println!("{tyres}, pedal {pedal:.2}: {d:.1} m, locked {locked:?}");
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

/// The shortest stop from 100 km/h with no wheel locked, her heading held and the steering wheel still, beside the same with one fixed
/// split, the valve's own in a stop of 0.85 g.
#[test]
fn stops_with_no_wheel_locked() {
    let share = brakes::the_valve_follows_from_its_assumption(&car(), false);
    let [heading_held, wheel_still] = brakes::stops_beside_one_split(&params(), share);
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
        car.step(
            DT,
            &Controls {
                steer,
                throttle: (0.2 + 0.5 * e + 0.3 * ie).clamp(0.0, 1.0),
                shift_up,
                ..Default::default()
            },
        );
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
            lin.push((
                g,
                tl.road_wheel_angle.abs() - WB / radius,
                roll(&car) * tl.yaw_rate.signum(),
            ));
        }
    }
    assert_eq!(car.fault(), None);
    assert!(lin.len() > 100, "too few samples: {}", lin.len());
    let slope = |f: fn(&(f64, f64, f64)) -> f64| {
        let n = lin.len() as f64;
        let (mx, my) = (
            lin.iter().map(|p| p.0).sum::<f64>() / n,
            lin.iter().map(f).sum::<f64>() / n,
        );
        (lin.iter().map(|p| (p.0 - mx) * (f(p) - my)).sum::<f64>()
            / lin.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>())
        .to_degrees()
    };
    let out = [limit, slope(|p| p.1), slope(|p| p.2)];
    println!(
        "40 m: limit {:.2} g, understeer {:.2} deg/g, roll {:.2} deg/g",
        out[0], out[1], out[2]
    );
    out
}

#[test]
fn steady_state_cornering() {
    let [limit, understeer, lean] = on_40m(fitted("road", "160"));
    held("LIMIT_ROAD", limit);
    held("UNDERSTEER", understeer);
    held("ROLL", lean);
    // She leans out of the bend and does not oversteer at small slip.
    assert!(lean > 0.0 && understeer > 0.0, "{lean} {understeer}");
    let [limit, ..] = on_40m(fitted("semi", "160"));
    held("LIMIT_SEMI", limit);
}

/// Lifting off, and lifting off with a light brake, in a steady bend of 0.5 g at 22 m/s in 3rd, the steering wheel held for
/// six seconds after.
#[test]
fn lift_off_in_a_bend() {
    let (v, gear) = (22.0, 3);
    for (brake, band) in [(0.0, "LIFT_OFF"), (0.15, "LIFT_OFF_BRAKING")] {
        let mut car = car();
        for _ in 1..gear {
            car.step(
                DT,
                &Controls {
                    shift_up: true,
                    ..Default::default()
                },
            );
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
                Controls {
                    steer,
                    throttle: (0.2 + 0.5 * e + 0.3 * ie).clamp(0.0, 1.0),
                    ..Default::default()
                }
            } else {
                Controls {
                    steer,
                    brake,
                    ..Default::default()
                }
            };
            car.step(DT, &c);
            if i >= 10_000 && car.telemetry().speed > 3.0 {
                after = after.max(body_slip(&car));
            }
        }
        assert_eq!(car.fault(), None);
        println!("{g:.2} g, brake {brake}: body slip {before:.1} deg, then up to {after:.1}");
        assert!(
            (g - 0.5).abs() < 0.03 && before < 6.0,
            "not steady: {g} {before}"
        );
        held(band, after);
    }
}

/// Both anti-roll bars work: without either she rolls more.
#[test]
fn the_bars_hold_her_up() {
    let with = params();
    let (mut no_front, mut no_rear) = (with.clone(), with.clone());
    no_front.front_arb = 0.0;
    no_rear.rear_arb = 0.0;
    let run = |p: CarParams| {
        let mut car = Car::new(p);
        car.set_motion(Vector3::new(15.0, 0.0, 0.0), Vector3::zeros());
        for _ in 0..2000 {
            car.step(
                DT,
                &Controls {
                    steer: 0.1,
                    ..Default::default()
                },
            );
        }
        assert_eq!(car.fault(), None);
        // (per g of her own)
        roll(&car).to_degrees().abs() / centripetal_g(&car)
    };
    let (both, front_off, rear_off) = (run(with), run(no_front), run(no_rear));
    println!("roll with both bars {both:.2} deg/g, without the front one {front_off:.2}, without the rear one {rear_off:.2}");
    assert!(
        both < 0.95 * front_off && both < 0.95 * rear_off,
        "{both} {front_off} {rear_off}"
    );
}

/// In the air with nothing damped, the springs' and the car's energy does not grow while the wheels work on the springs and the front bar.
/// The run takes quarter steps: what is gained at a whole one is the integration's error, which goes with the step.
#[test]
fn energy_is_conserved() {
    let mut p = params();
    p.n_flex = 0;
    p.modal_damping = 0.0;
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
    car.set_pose(
        pose.translation.vector + Vector3::new(0.0, 30.0, 0.0),
        pose.rotation,
    );
    car.set_motion(Vector3::zeros(), Vector3::new(1.2, 0.0, 0.5));
    let e = |c: &Car| c.energy() + c.stored_energy();
    let e0 = e(&car);
    let (mut lo, mut hi, mut swing, mut apart) = (e0, e0, 0.0f64, 0.0f64);
    for _ in 0..8000 {
        car.step(0.25 * DT, &Controls::default());
        (lo, hi, swing) = (
            lo.min(e(&car)),
            hi.max(e(&car)),
            swing.max(car.stored_energy()),
        );
        let w = &car.telemetry().wheels;
        apart = apart.max((w[1].travel - w[0].travel).abs());
    }
    assert_eq!(car.fault(), None);
    println!(
        "{e0:.1} J, range {:.4} J, stored up to {swing:.1} J; front wheels up to {:.1} mm apart",
        hi - lo,
        1e3 * apart
    );
    assert!(apart > 0.005, "the front bar never worked: {apart}");
    assert!(hi - e0 < 1e-4 * swing, "energy gained: {}", hi - e0);
}

#[test]
fn step_cost_against_scheggia() {
    let run = |mut car: Car| {
        let n = if std::env::var_os("M7_PERF_ASSERT").is_some() {
            20_000
        } else {
            2_000
        };
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            car.step(
                DT,
                &Controls {
                    throttle: 0.6,
                    steer: 0.2,
                    ..Default::default()
                },
            );
        }
        assert_eq!(car.fault(), None);
        t0.elapsed().as_secs_f64() / n as f64 * 1e6
    };
    let roadster = run(Car::new(CarFile::of_the_repository("scheggia").params()));
    let out = run(car());
    println!("step cost: la Scheggia {roadster:.1} us, la Tozza {out:.1} us; 1 kHz real time needs < 1000 us");
    // (A timing: asserted only with M7_PERF_ASSERT set, on an idle machine. The bound is la Gipippa's.)
    assert!(std::env::var_os("M7_PERF_ASSERT").is_none() || out < 200.0);
}

#[test]
fn rough_driving_stays_finite() {
    for tyres in ["road", "semi"] {
        let mut car = Car::new(fitted(tyres, "160"));
        for i in 0..30_000 {
            let t = i as f64 * DT;
            // (a push from the side now and then)
            if i % 5000 < 50 {
                let at = car.cg_position();
                car.add_external_force(
                    Vector3::new(0.0, 0.0, 5000.0),
                    at + Vector3::new(0.0, 0.4, 0.0),
                );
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

/// The steering held in a bend, a light pedal: at 0.65 g a tenth of the pedal brings the tail round, a twentieth does not at 0.7 g, nor
/// the closed throttle alone. What the model gives, not a published result.
#[test]
fn a_light_pedal_in_a_fast_bend() {
    for (g, brake, round) in [(0.7, 0.0, false), (0.7, 0.05, false), (0.6, 0.1, false), (0.65, 0.1, true)] {
        assert_eq!(bend::tail_on_the_brake(&params(), g, brake) > 20.0, round, "{g} g, pedal {brake}");
    }
}
