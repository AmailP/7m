//! La Grintosa, the hatchback with four driven wheels (`assets/cars/grintosa/car.ron`): masses and rest state, the file's worked-out
//! figures, steering, performance beside its published figures, engines and tyres, how the differentials share the torque, braking,
//! handling, energy, step cost. Every test prints its numbers (`-- --nocapture`). The sources are at the head of the car's file.
//!
//! What only a run can tell is held to a band of the list below. A band is a regression band around what the model gives, with the
//! published figure beside it: a miss stays a miss, and neither the band nor the car's file is moved to hide it.

use m7_physics::driveline::DiffKind;
use m7_physics::engine::EngineParams;
use m7_physics::integrate::rk4_step;
use m7_physics::nalgebra::Vector3;
use m7_physics::params::{CarParams, Suspension};
use m7_physics::terrain::Terrain;
use m7_physics::turbo::P0;
use m7_physics::{springs, Car, CarFile, Controls};
use std::f64::consts::PI;
use std::sync::Arc;

mod bend;
#[allow(dead_code)] // (her valve has a share of its own)
mod brakes;
mod built;
mod sprint;
use built::as_built;
use sprint::{flat_out, from_rest, with_change};

const DT: f64 = 0.001;
const WB: f64 = 2.479;
const G: f64 = 9.81;

/// Lowest and highest value of a result: what she did when she was made, not a fit to the period figure beside it.
type Band = (f64, f64);

/// Torsional stiffness of the frame [N m/deg]. No figure found.
const TORSION: Band = (11970.0, 12710.0);
/// Ride frequencies [Hz]. No figure found.
const RIDE_FRONT: Band = (1.097, 1.165);
const RIDE_REAR: Band = (1.497, 1.589);
/// At walking pace, to the outer tyre's outside [m]. Manual: 10.4, how measured not said. A miss: at the manual's own lock angles the two front wheels want different centres, and slip 8 and 4 degrees against each other.
const TURNING_CIRCLE: Band = (11.3, 12.0);
/// Top speed [km/h]. Road tests: 212 with the 210, 215 with the 210 or the 215 (which is not said), 208 with the 200 PS one. The maker's
/// claim with the 210 (manual): 220. A miss.
const TOP_210: Band = (223.8, 230.6);
const TOP_215: Band = (226.7, 233.6);
const TOP_185: Band = (212.1, 218.6);
/// 0-100 km/h with a driver's changes (`sprint::CHANGE`), from idle [s]. The maker's claim with the 210: 5.7, which a road test of
/// May 1992 did not match; no road test's own figure of the period found. Second gear ends at 97 km/h.
const TO_100_210: Band = (7.981, 8.475);
const TO_100_215: Band = (7.503, 7.967);
const TO_100_185: Band = (8.308, 8.822);
/// 0-60 mph likewise [s]. Road tests: under 6 with the 210, 6.0 with the 210 or the 215 (which is not said),
/// 6.3 with the 200 PS one.
const TO_60_MPH_210: Band = (6.903, 7.329);
/// A kilometre from rest, from idle [s]. A table without a source, with the 200 PS one: 26.1. A miss.
const KILOMETRE_210: Band = (27.36, 29.05);
/// Shortest stop from 100 km/h on each set of tyres [m]. No figure found.
const STOP_50: Band = (43.15, 45.81);
const STOP_45: Band = (43.82, 46.53);
const STOP_55: Band = (42.77, 45.42);
/// The same with no wheel locked, her heading held and the steering wheel still [m]. No figure found.
const STOP_UNLOCKED: Band = (42.31, 44.92);
const STOP_UNLOCKED_STILL: Band = (42.3, 44.92);
/// Deceleration at which a first wheel locks on dry tarmac, the steering wheel straight ahead [g]. No figure found.
const FIRST_LOCK: Band = (0.881, 0.973);
/// Largest steady cornering on a circle of 40 m, on each set of tyres [g]. No figure found.
const LIMIT_50: Band = (0.729, 0.775);
const LIMIT_45: Band = (0.71, 0.756);
const LIMIT_55: Band = (0.719, 0.765);
/// Steer against sideways acceleration there [deg/g]. No figure found.
const UNDERSTEER: Band = (2.546, 2.814);
/// Roll there [deg/g]. No figure found.
const ROLL: Band = (5.242, 5.794);
/// Largest body slip after lifting off in a bend, and with a light brake [deg]. No figure found.
const LIFT_OFF: Band = (1.151, 1.557);
const LIFT_OFF_BRAKING: Band = (1.463, 1.979);
/// Full-load torque of her own engine with the pressure she really has [Nm]. Manual's curve: 125, 183, 250 and 285.
const NM_1500: Band = (140.7, 149.4);
const NM_2000: Band = (271.6, 288.4);
const NM_2500: Band = (281.5, 298.9);
const NM_3000: Band = (286.8, 304.5);
/// To 90 % of the boost's rise from a throttle just shut, engine speed held at 2000, 3000 and 4500 rpm [s]. No figure
/// published: unproven.
const LAG_2000: Band = (8.545, 9.445);
const LAG_3000: Band = (1.384, 1.53);
const LAG_4500: Band = (0.6156, 0.6804);
/// To 1.75 bar in fourth from about 3000 rpm, after three seconds off the throttle [s]. No figure published: unproven.
const ROAD_LAG: Band = (1.289, 1.425);

const BANDS: [(&str, Band); 33] = [
    ("TORSION", TORSION),
    ("RIDE_FRONT", RIDE_FRONT),
    ("RIDE_REAR", RIDE_REAR),
    ("TURNING_CIRCLE", TURNING_CIRCLE),
    ("TOP_210", TOP_210),
    ("TOP_215", TOP_215),
    ("TOP_185", TOP_185),
    ("TO_100_210", TO_100_210),
    ("TO_100_215", TO_100_215),
    ("TO_100_185", TO_100_185),
    ("TO_60_MPH_210", TO_60_MPH_210),
    ("KILOMETRE_210", KILOMETRE_210),
    ("STOP_50", STOP_50),
    ("STOP_45", STOP_45),
    ("STOP_55", STOP_55),
    ("STOP_UNLOCKED", STOP_UNLOCKED),
    ("STOP_UNLOCKED_STILL", STOP_UNLOCKED_STILL),
    ("FIRST_LOCK", FIRST_LOCK),
    ("LIMIT_50", LIMIT_50),
    ("LIMIT_45", LIMIT_45),
    ("LIMIT_55", LIMIT_55),
    ("UNDERSTEER", UNDERSTEER),
    ("ROLL", ROLL),
    ("LIFT_OFF", LIFT_OFF),
    ("LIFT_OFF_BRAKING", LIFT_OFF_BRAKING),
    ("NM_1500", NM_1500),
    ("NM_2000", NM_2000),
    ("NM_2500", NM_2500),
    ("NM_3000", NM_3000),
    ("LAG_2000", LAG_2000),
    ("LAG_3000", LAG_3000),
    ("LAG_4500", LAG_4500),
    ("ROAD_LAG", ROAD_LAG),
];

/// Print a result beside its band and hold it to the band.
fn held(name: &str, value: f64) {
    let (_, (lo, hi)) = BANDS.iter().find(|(n, _)| *n == name).expect("a band of the list");
    println!("{name}: {value:.3} ({lo} to {hi})");
    assert!((*lo..*hi).contains(&value), "{name}: {value}");
}

fn file() -> CarFile {
    CarFile::of_the_repository("grintosa")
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

/// Manual: 1300 kg. With a driver of 75 kg: 1375. The front's share, 64.0 %, is what the list of masses gives (worked out by hand).
/// The manual's 1750 kg laden are 940 in front and 810 behind: her own 1300 and two people of 75 kg in front, three behind and 75 kg
/// of luggage, at places estimated from the drawing, are set beside it.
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
    assert!((i.total_mass - (1300.0 + 75.0)).abs() < 0.5, "{}", i.total_mass);
    assert!((i.unsprung_mass - 2.0 * (45.4 + 39.3)).abs() < 0.01);
    assert!((front - 0.640).abs() < 0.005, "{front}");
    for (f, d) in fz.iter().zip(i.design_loads) {
        assert!((f / d - 1.0).abs() < 0.02, "{f} {d}");
    }
    let on_front = |kg: f64, x: f64| kg * (x + WB / 2.0) / WB;
    let laden = i.total_mass * front + on_front(75.0, -0.15) + on_front(225.0, -0.95) + on_front(75.0, -1.55);
    println!("laden, by hand: {laden:.0} kg in front (manual 940 of 1750)");
    assert!((laden - 940.0).abs() < 20.0, "{laden}");
}

/// The wheels' centres where the file has them, and the ride frequencies.
#[test]
fn ride_height_and_ride_frequencies() {
    let car = car();
    let i = car.info();
    let origin = car.chassis_pose().translation.y;
    assert!(origin.abs() < 0.005, "{origin}");
    for (w, y) in [(0, 0.2685), (2, 0.279)] {
        // (each side carries its own load: the driver sits on the left)
        let mean = 0.5 * (car.wheel_pose(w).translation.y + car.wheel_pose(w + 1).translation.y);
        println!("axle of wheel {w}: centres {:.1} mm up (file {:.1})", 1e3 * mean, 1e3 * y);
        assert!((mean - y).abs() < 0.003, "{mean}");
    }
    println!("wheel rates {:.0?} N/m, motion ratios {:.3?}", i.wheel_rate, i.motion_ratio);
    held("RIDE_FRONT", i.ride_freq_hz[0]);
    held("RIDE_REAR", i.ride_freq_hz[1]);
    held("TORSION", i.torsional_stiffness);
}

/// An anti-roll bar's rate at its ends [N/m], its mounts at +-`mount` and its half beyond them along `path` (metres along and
/// across the car, straight between the points): a beam of diameter `d` that twists and bends under a force up at one end and
/// down at the other. Between the mounts the bending moment runs in a straight line through nothing in the middle.
fn bar_rate(d: f64, mount: f64, path: &[(f64, f64)]) -> f64 {
    let bending = 206e9 * PI * d.powi(4) / 64.0;
    let twisting = 79.3e9 * PI * d.powi(4) / 32.0;
    let end = path[path.len() - 1];
    let mut give = 2.0 * ((end.1 - mount).powi(2) * mount / 3.0 / bending + end.0 * end.0 * mount / twisting);
    let mut from = (0.0, mount);
    for &to in path {
        let (dx, dz) = (to.0 - from.0, to.1 - from.1);
        let length = f64::hypot(dx, dz);
        let steps = 400;
        for i in 0..steps {
            let s = (i as f64 + 0.5) / steps as f64;
            let arm = (end.0 - from.0 - s * dx, end.1 - from.1 - s * dz);
            let (along, across) = ((arm.0 * dx + arm.1 * dz) / length, (arm.0 * dz - arm.1 * dx) / length);
            give += 2.0 * length / steps as f64 * (along * along / bending + across * across / twisting);
        }
        from = to;
    }
    1.0 / give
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
    close("front brake", p.brakes.front_max, 2.0 * 0.38 * line * (area(0.038) + area(0.044)) * 0.1134);
    close("rear brake", p.brakes.rear_max, 2.0 * 0.38 * line * area(0.036) * 0.10375);
    close("line pressure", p.brakes.rear_valve.as_ref().expect("a valve").line, line);
    brakes::the_valve_follows_with_a_share_of(&car(), true, 0.36);
    close("hand brake", p.brakes.handbrake_max, 11_760.0 * 2.0 * 0.38 * 0.10375);
    close("rack [m/rad]", -p.steering.rack_per_rad, 0.134 / (2.835 * 2.0 * PI));
    close("rack travel", p.steering.rack_travel, 0.134 / 2.0);
    close("drag area", p.aero.cda, 0.415 * 0.81 * 1.767 * 1.365);
    close("final drive", p.driveline.final_drive, 56.0 / 18.0);
    close("clutch", p.driveline.clutch_capacity, 2.0 * 0.35 * 6500.0 * (0.118 + 0.077) / 2.0);
    let centre = p.drive.centre.as_ref().expect("a centre differential");
    close("rear bevels", centre.final_drive, 43.0 / 19.0);
    let coupling = centre.viscous.as_ref().expect("a viscous coupling");
    close("viscous coupling at 140 rpm", coupling.torque(140.0 * PI / 30.0), 126.0);

    // The motion ratios the workings below use are the geometry's.
    let car = Car::new(p.clone());
    let ratio = car.info().motion_ratio.map(f64::abs);
    close("front motion ratio", ratio[1], 1.0004);
    close("rear motion ratio", ratio[3], 0.9589);
    close("front coil", p.front_coilover.rate, 4120.0 / (0.387 - 0.180));
    close("rear coil", p.rear_coilover.rate, 2630.0 / (0.280 - 0.1565));
    // (The manual's wire and turns make those rates on these mean diameters: the coils it draws.)
    close("front coil from its wire", p.front_coilover.rate, springs::coil_rate(0.0133, 0.1425 + 0.0133, 5.39));
    close("rear coil from its wire", p.rear_coilover.rate, springs::coil_rate(0.0115, 0.1403 + 0.0115, 2.95));
    let front = bar_rate(0.024, 0.343, &[(0.0, 0.424), (0.165, 0.424), (0.255, 0.500), (0.275, 0.575)]);
    let rear = bar_rate(0.015, 0.482, &[(0.0, 0.519), (0.208, 0.592), (0.208, 0.660)]);
    let arm = file.physics.chassis.nodes.iter().find(|n| n.0 == "AR").expect("the arm's inner bush").1 .2;
    close("front bar", p.front_arb, front * ((0.575 - arm) / (0.69 - arm) * 1.0014f64).powi(2));
    close("rear bar", p.rear_arb, rear * ((0.660 - 0.1585) / (0.691 - 0.1585) * 0.9799f64).powi(2));

    // Tyres: the size gives the diameter, the pressure the radial rate.
    for (key, width, aspect, inches) in [("50", 0.205, 0.50, 15.0), ("45", 0.205, 0.45, 16.0), ("55", 0.195, 0.55, 15.0)] {
        let set = file.tyre_set(key).expect("her tyres");
        for t in [&set.front, &set.rear] {
            let radius = inches * 0.0254 / 2.0 + aspect * width;
            close("tyre radius", t.radius, radius);
            close("radial rate", t.k_radial, 118_324.607 * 2.2 / 1.8 * (width * 2.0 * radius / (0.145 * 0.5622)).sqrt());
            close("pressure", t.pressure().expect("an inflation law"), 2.2);
        }
    }
    // Wheel-centre heights: the radius less the sag under the corner's load.
    let loads = car.info().design_loads;
    for (axle, t, y) in [(0, &p.tyre_front, 0.2685), (2, &p.tyre_rear, 0.279)] {
        let sag = 0.5 * (loads[axle] + loads[axle + 1]) / t.k_radial;
        close("wheel centre", y, t.radius - sag);
    }
}

/// Written out and read again, the file keeps its differentials.
#[test]
fn the_differentials_survive_being_written() {
    let first = file();
    let text = m7_physics::car_file::notation().to_string_pretty(&first, ron::ser::PrettyConfig::new()).expect("written");
    let again = CarFile::read("grintosa/car.ron", &text).unwrap_or_else(|e| panic!("{e}"));
    assert!(first.physics.drive.centre.is_some() && first.physics.drive == again.physics.drive);
}

/// Rotor [rad/s] and pressure above the ambient [Pa] after `time` seconds at one engine speed and throttle.
fn blown(e: &EngineParams, from: [f64; 2], rpm: f64, throttle: f64, time: f64, mut each: impl FnMut(f64, [f64; 2])) -> [f64; 2] {
    let mut x = from;
    for i in 0..(time / DT) as usize {
        rk4_step(&mut x, DT, |s, d| {
            let f = e.turbo.as_ref().expect("a turbocharger").flow(rpm, throttle, 1.0, s[0], s[1]);
            (d[0], d[1]) = (f.rotor, f.pressure);
        });
        each((i + 1) as f64 * DT, x);
    }
    x
}

/// Full-load torque with the pressure the turbocharger really gives [Nm], and that pressure [bar].
fn full_load(e: &EngineParams, rpm: f64) -> (f64, f64) {
    let x = blown(e, [5000.0, 0.0], rpm, 1.0, 40.0, |_, _| ());
    (e.torque_blown(rpm * PI / 30.0, 1.0, 1.0, x[1]), (P0 + x[1]) / 1e5)
}

/// Each engine's two published points, with the turbocharger's own pressure: largest torque and largest power.
#[test]
fn engines_have_their_published_points() {
    // id, Nm at rpm, kW at rpm
    for (id, nm, nm_at, most, at) in
        [("210", 298.0, 3500.0, 151.0, 5750.0), ("215", 32.0 * 9.806_65, 2500.0, 215.0 * 0.735_499, 5750.0), ("185", 304.0, 3500.0, 185.0 * 0.735_499, 5300.0)]
    {
        let e = file().engine(id).expect("an engine of hers").clone();
        let kw = |rpm: f64, t: f64| rpm * PI / 30.0 * t / 1e3;
        for i in 2..=12 {
            let rpm = 500.0 * i as f64;
            let (t, bar) = full_load(&e, rpm);
            println!("{id}: {rpm:5.0} rpm {t:6.1} Nm {:6.1} kW {bar:.3} bar", kw(rpm, t));
            assert!(t < 1.03 * nm && kw(rpm, t) < 1.03 * most, "{id}: {rpm} {t}");
        }
        let (torque, power) = (full_load(&e, nm_at).0, kw(at, full_load(&e, at).0));
        println!("{id}: {torque:.1} Nm ({nm:.1}), {power:.2} kW ({most:.2})");
        assert!((torque / nm - 1.0).abs() < 0.025 && (power / most - 1.0).abs() < 0.025);
    }
}

/// Her own engine beside the manual's curve of torque below the speed of full boost, where the pressure and not the file sets it: too
/// much in steady running, by half at 2000 rpm. That boost takes nine seconds to come there; with the engine speed rising by 100 to 250 rpm a second the torque
/// at 2000 rpm is 194 to 164 Nm, about the manual's 183. How the manual's curve was measured is not said.
#[test]
fn the_torque_grows_with_the_boost() {
    let e = file().engine("210").expect("her own").clone();
    for (rpm, manual, name) in [(1500.0, 125.0, "NM_1500"), (2000.0, 183.0, "NM_2000"), (2500.0, 250.0, "NM_2500"), (3000.0, 285.0, "NM_3000")] {
        let (t, bar) = full_load(&e, rpm);
        println!("{rpm:.0} rpm: {t:.0} Nm at {bar:.2} bar (manual {manual:.0})");
        held(name, t);
    }
    // (Printed, held to nothing: the engine speed rising at full throttle from 1000 rpm, as a bench may measure a curve.)
    for rise in [100.0, 250.0] {
        let mut x = blown(&e, [1000.0, 0.0], 1000.0, 1.0, 5.0, |_, _| ());
        let mut at = Vec::new();
        for i in 0..(2000.0 / rise / 0.01) as usize {
            let rpm = 1000.0 + rise * 0.01 * (i + 1) as f64;
            x = blown(&e, x, rpm, 1.0, 0.0105, |_, _| ());
            if (rpm / 500.0).fract() < rise * 0.01 / 500.0 - 1e-9 && rpm > 1400.0 {
                at.push((rpm.round(), e.torque_blown(rpm * PI / 30.0, 1.0, 1.0, x[1]).round()));
            }
        }
        println!("rising by {rise:.0} rpm a second: rpm and Nm {at:?}");
    }
}

/// The lag at one engine speed held: from a throttle just shut (a tenth) for ten seconds, to 90 % of the boost's rise [s].
#[test]
fn how_long_the_boost_takes_to_come() {
    for id in ["215", "185", "210"] {
        let e = file().engine(id).expect("an engine of hers").clone();
        let lags = [2000.0, 3000.0, 4500.0].map(|rpm| {
            let shut = blown(&e, [5000.0, 0.0], rpm, 0.1, 10.0, |_, _| ());
            let full = blown(&e, shut, rpm, 1.0, 40.0, |_, _| ());
            let mut at = f64::MAX;
            blown(&e, shut, rpm, 1.0, 40.0, |t, x| {
                if x[1] > shut[1] + 0.9 * (full[1] - shut[1]) {
                    at = at.min(t);
                }
            });
            println!("{id}: at {rpm:.0} rpm {at:.2} s, rotor from {:.0} to {:.0} rpm", shut[0] * 30.0 / PI, full[0] * 30.0 / PI);
            at
        });
        assert!(lags.iter().rev().is_sorted());
        if id == "210" {
            held("LAG_2000", lags[0]);
            held("LAG_3000", lags[1]);
            held("LAG_4500", lags[2]);
        }
    }
}

/// The same on the road, in fourth at 3000 rpm: three seconds off the throttle, then flat out. The time to 1.75 bar.
#[test]
fn the_boost_comes_late_on_the_road() {
    let mut car = car();
    for _ in 1..4 {
        car.step(DT, &Controls { shift_up: true, ..Default::default() });
        for _ in 0..600 {
            car.step(DT, &Controls::default());
        }
    }
    assert_eq!(car.gear(), 4);
    // (rolling a little faster, so that three seconds off the throttle end about there)
    car.set_motion(Vector3::new(3300.0 * PI / 30.0 / (37.0 / 32.0 * 56.0 / 18.0) * 0.285, 0.0, 0.0), Vector3::zeros());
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
        if P0 + t.boost > 1.75e5 {
            at = at.min((i + 1) as f64 * DT);
        }
    }
    assert_eq!(car.fault(), None);
    println!("from {:.0} rpm: 1.75 bar after {at:.2} s; torque each quarter second {torque:.0?} Nm", from.rpm);
    assert!(torque[0] < 0.75 * torque[11], "no lag: {torque:?}");
    held("ROAD_LAG", at);
}

/// Full lock of either front wheel, and the circle driven at walking pace both ways. Manual: 35 deg 4' and 30 deg 46'; 10.4 m, of
/// the kerbs or the walls not said.
#[test]
fn lock_and_turning_circle() {
    let mut car = car();
    println!("lock {:.1} deg; toe {:.3?} and camber {:.2?} deg at -30, 0 and +30 mm", car.info().full_lock_deg, car.info().front_toe_deg, car.info().front_camber_deg);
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
        let body = car.chassis_pose().rotation.inverse();
        let angles = [0, 1].map(|w| {
            let axis = body * (car.wheel_pose(w).rotation * Vector3::z());
            axis.x.atan2(axis.z).to_degrees().abs()
        });
        println!("way {way:+}: the front wheels stand at {angles:.2?} deg");
        let (inner, outside) = (angles[0].max(angles[1]), angles[0].min(angles[1]));
        // (the file's toe and the weight on the joints turn each a little)
        assert!((inner - 35.07).abs() < 0.6 && (outside - 30.77).abs() < 0.6, "{angles:?}");
        let (x, z) = (hi.x - lo.x, hi.z - lo.z);
        assert!((x - z).abs() < 0.05, "not a whole circle: {x} {z}");
        println!("way {way:+}: {:.2} m to the outer tyre's outside", x + 0.205);
        widest = widest.max(x + 0.205);
    }
    held("TURNING_CIRCLE", widest);
}

/// Each engine on the 205/50s: top speed, and the sprints with a driver's changes (`sprint::CHANGE`), from idle and off the boost.
/// Changes a little past the power's peak.
#[test]
fn performance_with_each_engine() {
    let mut to_100 = Vec::new();
    for (id, up) in [("210", 6200.0), ("215", 6200.0), ("185", 5900.0)] {
        let p = fitted("50", id);
        let mut car = Car::new(p.clone());
        flat_out(&mut car, up, 5, 120.0, |_, _| false);
        let t = car.telemetry();
        println!("{id}: {:.1} km/h in gear {} at {:.0} rpm", 3.6 * t.speed, car.gear(), t.rpm);
        assert_eq!(car.gear(), 5);
        held(&format!("TOP_{id}"), 3.6 * t.speed);
        println!("{id}, the game's changes: 0-100 km/h {:.1} s", from_rest(&p, up, 5, 100.0 / 3.6, 0.0).0);
        let p = with_change(&p, sprint::CHANGE);
        let (hundred, kilometre, _) = from_rest(&p, up, 5, 100.0 / 3.6, 1000.0);
        println!("{id}, a driver's changes: 0-100 km/h {hundred:.2} s (the maker's claim with the 210: 5.7), a kilometre {kilometre:.2} (26.1 with a 200 PS one, no source)");
        held(&format!("TO_100_{id}"), hundred);
        if id == "210" {
            held("KILOMETRE_210", kilometre);
            // (second gear held to its end, which is just past 60 miles an hour)
            let mile = from_rest(&p, 6280.0, 5, 60.0 * 0.44704, 0.0).0;
            println!("{id}: 0-60 mph {mile:.2} s (road tests: under 6 with the 210, 6.0 with it or the 215, 6.3 with the 200 PS one); {}", sprint::range(&fitted("50", id), 6280.0, 5, 60.0 * 0.44704));
            held("TO_60_MPH_210", mile);
        }
        to_100.push(hundred);
    }
    assert!(to_100[1] < to_100[0] && to_100[0] < to_100[2], "the stronger engine is the quicker: {to_100:?}");
}

/// Flat ground whose grip depends on the place: one side of the line the car drives along, the other, and what lies ahead.
struct Patches {
    left: f64,
    right: f64,
    /// Grip ahead of x = 0, where the front wheels stand at the start; None: the sides alone.
    ahead: Option<f64>,
}

impl Terrain for Patches {
    fn height(&self, _x: f64, _z: f64) -> f64 {
        0.0
    }
    fn mu_scale(&self, x: f64, z: f64) -> f64 {
        match self.ahead {
            Some(mu) if x > 0.0 => mu,
            _ if z > 0.0 => self.right,
            _ => self.left,
        }
    }
    fn flat_region(&self, _x0: f64, _x1: f64, _z0: f64, _z1: f64) -> Option<f64> {
        Some(0.0)
    }
}

/// Setting off in first at `throttle` on a ground, the steering straight: the half shafts' torques averaged over the last half second,
/// the coupling's likewise, and how far the car came [m].
fn set_off(p: CarParams, ground: Patches, throttle: f64, seconds: f64) -> ([f64; 4], f64, f64) {
    let mut car = Car::new(p);
    car.set_terrain(Arc::new(ground));
    let x0 = car.cg_position().x;
    let steps = (seconds / DT) as usize;
    let (mut shafts, mut viscous, mut n) = ([0.0; 4], 0.0, 0.0);
    for i in 0..steps {
        car.step(DT, &Controls { throttle: throttle * (i as f64 * DT / 0.3).min(1.0), ..Default::default() });
        if i + 500 >= steps {
            let t = car.telemetry();
            for (s, h) in shafts.iter_mut().zip(t.halfshaft) {
                *s += h;
            }
            viscous += t.viscous_torque;
            n += 1.0;
        }
    }
    assert_eq!(car.fault(), None);
    let t = car.telemetry();
    println!("wheels {:.1?} rad/s, half shafts {:.0?} Nm, coupling {:.0} Nm, {:.1} km/h", t.wheels.map(|w| w.spin_speed), shafts.map(|s| s / n), viscous / n, 3.6 * t.speed);
    (shafts.map(|s| s / n), viscous / n, car.cg_position().x - x0)
}

/// With grip everywhere the gears' shares are what the axles get: 47 and 53 % (manual), the coupling idle.
#[test]
fn on_even_ground_the_axles_get_the_gears_shares() {
    let ([a, b, c, d], viscous, _) = set_off(params(), Patches { left: 1.0, right: 1.0, ahead: None }, 0.4, 2.0);
    let rear = (c + d) / (a + b + c + d);
    println!("rear {:.1} % of the torque, coupling {viscous:.1} Nm", 100.0 * rear);
    assert!((rear - 0.53).abs() < 0.02, "{rear}");
    assert!(viscous.abs() < 0.02 * (a + b + c + d), "the coupling is not idle: {viscous} Nm");
    assert!((a - b).abs() < 0.02 * a && (c - d).abs() < 0.1 * c, "{a} {b} {c} {d}");
}

/// The right-hand wheels on ice (a tenth of the grip), the left on tarmac. The open front differential gives both wheels the same, so
/// little; the rear one gives the left wheel up to five times the right's. She pulls away harder than with an open differential there.
#[test]
fn a_split_surface() {
    let ice = || Patches { left: 1.0, right: 0.1, ahead: None };
    let ([a, b, c, d], _, far) = set_off(params(), ice(), 0.6, 1.5);
    println!("front {a:.0} and {b:.0} Nm, rear {c:.0} and {d:.0}: {:.2} to 1", c / d);
    // (the left wheels have the grip)
    let (grip, slip) = (c, d);
    assert!((a - b).abs() < 0.03 * a.abs().max(b.abs()), "an open differential: {a} {b}");
    assert!(slip > 0.0 && (3.5..5.1).contains(&(grip / slip)), "{grip} {slip}");

    let mut open = params();
    open.drive.centre.as_mut().expect("a centre differential").drive.diff = DiffKind::Open;
    let (_, _, short) = set_off(open, ice(), 0.6, 1.5);
    println!("in 1.5 s: {far:.2} m, {short:.2} with an open rear differential");
    assert!(far > 1.15 * short, "{far} {short}");
}

/// The front wheels on ice, the rear on tarmac. With the gears alone the rear could have no more than 53/47 of the little the front
/// can put down; the coupling, slipping, takes torque from the front axle and gives it to the rear.
#[test]
fn front_wheels_on_ice() {
    let ice = || Patches { left: 1.0, right: 1.0, ahead: Some(0.1) };

    let ([a, b, c, d], viscous, far) = set_off(params(), ice(), 0.6, 1.0);
    let rear = (c + d) / (a + b + c + d);
    println!("rear {:.0} % of the torque, coupling {viscous:.0} Nm", 100.0 * rear);
    assert!(viscous < -50.0, "the coupling takes from the front: {viscous}");
    assert!(rear > 0.6, "{rear}");

    let mut bare = params();
    bare.drive.centre.as_mut().expect("a centre differential").viscous = None;
    let (_, _, short) = set_off(bare, ice(), 0.6, 1.0);
    println!("in 1 s: {far:.2} m, {short:.2} without the coupling");
    assert!(far > 1.15 * short, "{far} {short}");
}

/// Shortest stop from 100 km/h over several pedals, in neutral, on each tyre set.
#[test]
fn braking_from_100() {
    for (tyres, band) in [("50", "STOP_50"), ("45", "STOP_45"), ("55", "STOP_55")] {
        let mut car = Car::new(fitted(tyres, "210"));
        let mut best = f64::MAX;
        for pedal in [0.4, 0.5, 0.54, 0.56, 0.58, 0.6, 0.7, 0.8, 1.0] {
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
            println!("{tyres}, pedal {pedal:.2}: {d:.1} m, locked {locked:?}");
            best = best.min(d);
        }
        held(band, best);
    }
}

/// The valve is set for both axles at the grip together at 0.85 g (`the_files_figures_follow_from_their_workings`): the front axle locks
/// first on every grip. On a light pedal the valve lets everything through. And the deceleration at which the first wheel locks on dry tarmac, the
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
    let share = brakes::the_valve_follows_with_a_share_of(&car(), true, 0.36);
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
    let [limit, understeer, lean] = on_40m(fitted("50", "210"));
    held("LIMIT_50", limit);
    held("UNDERSTEER", understeer);
    held("ROLL", lean);
    // She leans out of the bend and does not oversteer at small slip.
    assert!(lean > 0.0 && understeer > 0.0, "{lean} {understeer}");
    for (tyres, band) in [("45", "LIMIT_45"), ("55", "LIMIT_55")] {
        let [limit, ..] = on_40m(fitted(tyres, "210"));
        held(band, limit);
    }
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

/// In the air with nothing damped, the springs' and the car's energy stays what it was while the wheels work on both struts'
/// springs and the bars. (The viscous coupling, which only takes energy, is out.) The run takes quarter steps: what is
/// gained at a whole one is the integration's error, which goes with the step.
#[test]
fn energy_is_conserved() {
    let mut p = params();
    p.n_flex = 0;
    p.modal_damping = 0.0;
    for c in [&mut p.front_coilover, &mut p.rear_coilover] {
        c.bump_damping = 0.0;
        c.rebound_damping = 0.0;
    }
    for s in [&mut p.front.suspension, &mut p.rear.suspension] {
        match s {
            Suspension::MacPherson(m) => m.friction.mu = 0.0,
            _ => panic!("struts all round"),
        }
    }
    p.driveline.spin_loss = 0.0;
    p.drive.centre.as_mut().expect("a centre differential").viscous = None;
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
        apart = apart.max((w[3].travel - w[2].travel).abs());
    }
    assert_eq!(car.fault(), None);
    println!("{e0:.1} J, range {:.4} J, stored up to {swing:.1} J; rear wheels up to {:.1} mm apart", hi - lo, 1e3 * apart);
    assert!(apart > 0.005, "the bars never worked: {apart}");
    assert!(hi - lo < 1e-4 * swing, "energy gained or lost: {}", hi - lo);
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
    println!("step cost: la Scheggia {roadster:.1} us, la Grintosa {out:.1} us; 1 kHz real time needs < 1000 us");
    // (A timing: asserted only with M7_PERF_ASSERT set, on an idle machine. The bound is la Gipippa's.)
    assert!(std::env::var_os("M7_PERF_ASSERT").is_none() || out < 200.0);
}

#[test]
fn rough_driving_stays_finite() {
    for tyres in ["50", "45", "55"] {
        let mut car = Car::new(fitted(tyres, "215"));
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

/// The steering held in a bend of 0.7 g: she keeps her line on the closed throttle and with up to a tenth of the pedal. What the model
/// gives, not a published result.
#[test]
fn a_light_pedal_in_a_fast_bend() {
    for brake in [0.0, 0.05, 0.1] {
        let tail = bend::tail_on_the_brake(&params(), 0.7, brake);
        assert!(tail < 10.0, "pedal {brake}: {tail} deg");
    }
}

/// The turbochargers' figures and the low end of each curve of torque, by the workings beside them in the car's file and in the design note.
#[test]
fn the_engines_figures_follow_from_their_workings() {
    let file = file();
    let close = |what: &str, a: f64, b: f64, within: f64| {
        println!("{what}: {a:.6} in the file, {b:.6} worked out");
        assert!((a / b - 1.0).abs() < within, "{what}: {a} {b}");
    };
    let friction = |rpm: f64| {
        let w = rpm * PI / 30.0;
        11.97 + 0.02494 * w + 1.995e-5 * w * w
    };
    // (Each engine's curve, and the speed below which it takes the shape: the 215 has her largest torque at 2500 rpm already.)
    for (id, from) in [("210", 3500.0), ("215", 2500.0), ("185", 3500.0)] {
        let e = file.engine(id).expect("her engine");
        let t = e.turbo.as_ref().expect("a turbocharger");
        let (inlet, outlet, wheel) = (t.compressor.inlet, t.compressor.outlet, t.turbine.wheel);
        assert!(inlet < outlet);
        close("rotor's inertia", t.rotor_inertia, 6.4e-6 * (outlet / 0.052).powi(5) + 10.6e-6 * (wheel / 0.043).powi(5), 0.02);
        if id != "215" {
            close("throat", t.turbine.throat, 0.48 * 0.0254 * 0.058, 0.01);
        }
        // Air for 151 kW at 330 g/kWh and 12 parts of air, at 5750 rpm, 180,000 Pa and 333 K.
        let air = 151.0 * 0.330 / 3600.0 * 12.0;
        close("filling", t.filling, air / (180_000.0 / (287.0 * 333.0) * 0.001995 * 5750.0 / 120.0), 5e-3);
        // Torque with the friction per bar held; the 215's value at 2500 rpm stands for 0.975 of a full one.
        let per_bar = |rpm: f64| (e.wot.iter().find(|w| w.0 == rpm).expect("a point").1 + friction(rpm)) / t.held(rpm);
        let full = per_bar(from) / if id == "215" { 0.975 } else { 1.0 };
        for (rpm, share) in [(0.0, 0.5), (1000.0, 0.83), (1500.0, 0.89), (2000.0, 0.94), (2500.0, 0.975)] {
            close(&format!("{id} at {rpm} rpm"), per_bar(rpm) / full, share, 5e-3);
        }
    }
}
