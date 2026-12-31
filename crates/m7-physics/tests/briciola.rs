//! La Briciola, the smallest car (`assets/cars/briciola/car.ron`): masses and rest state, the rubber cones against their published
//! loads, the arms' curves, the file's worked-out figures, steering, performance beside its published figures, engines and tyres,
//! braking, handling, energy, step cost. Every test prints its numbers (`-- --nocapture`). The sources are at the head of the car's
//! file.
//!
//! What only a run can tell is held to a band of the list below. A band is a regression band around what the model gives, with the
//! published figure beside it: a miss stays a miss, and neither the band nor the car's file is moved to hide it.

use m7_physics::car_file::notation;
use m7_physics::driveline::handbrake_hw;
use m7_physics::nalgebra::{Isometry3, Point3, Vector3};
use m7_physics::params::CarParams;
use m7_physics::{Car, CarFile, Controls};
use std::f64::consts::PI;

mod brakes;
mod built;
use built::as_built;
mod sprint;
use sprint::{flat_out, from_rest, with_change};

const DT: f64 = 0.001;
const WB: f64 = 2.036;
const G: f64 = 9.81;
const LB_IN: f64 = 175.1268; // N/m
const LBF: f64 = 4.448_222; // N

/// Lowest and highest value of a result: what she did when she was made, not a fit to the period figure beside it.
type Band = (f64, f64);

/// Shell's torsional stiffness [Nm/deg]. No figure found.
const TORSION: Band = (12_600.0, 13_400.0);
/// Ride frequencies with the driver alone, on the cones [Hz]. By the cones' published rates 1.57 and 1.64, whatever the load.
const RIDE_FRONT: Band = (1.54, 1.61);
const RIDE_REAR: Band = (1.62, 1.7);
/// Circle to the outer front tyre's outside [m], driven at walking pace, the wider of the two ways. The rack's travel was set from
/// the form's figure, about 9.45, so this holds the setting.
const TURNING_CIRCLE: Band = (9.40, 9.50);
/// Top speed [km/h]. 1275: road test 156 (97 mph, quoted, its magazine not named), claims 154 to 159. 1071: road tests 149, the mean of
/// seven magazines'; claims 140 and 145. 970: claims 153 and 155, a table without a source 145; no road test found.
const TOP_1275: Band = (161.0, 167.0);
const TOP_1071: Band = (160.0, 165.0);
const TOP_970: Band = (152.0, 157.0);
/// 0-60 mph with a driver's changes [s]. 1275: road test 11.2 (a weekly's of 1964, quoted); a table without a source 10.5; worked out by a
/// database 9.7. 1071: road tests 13.1 to 100 km/h, the mean of six; a table without a source 13.5. 970: a table without a source 13.0;
/// claim about 12 to 100 km/h; no road test found. With the 1275 she is 0.7 s quicker than the road test, with the 1071 0.5 s to
/// 100 km/h (12.6): misses. The bands moved on 30 December 2026 with the shared driver of `sprint`, whose changes take 0.84 s in all; the car is as before.
const TO_60_1275: Band = (10.21, 10.85);
const TO_60_1071: Band = (11.55, 12.27);
const TO_60_970: Band = (12.6, 13.38);
/// Standing quarter of a mile with a driver's changes [s]. A table without a source: 18.3; worked out by a database: 17.3.
const QUARTER_1275: Band = (17.51, 18.6);
/// Shortest stop from 100 km/h [m]. No figure found; plausible for period radials: 43 to 60.
const STOP_145: Band = (42.0, 44.6);
const STOP_165: Band = (42.0, 44.6);
/// Deceleration at which the first wheel locks, the pedal pressed slowly [g]. No figure found.
const FIRST_LOCK: Band = (0.84, 0.91);
/// On a radius of 40 m: highest lateral acceleration [g], understeer [deg/g] and roll [deg/g] from 0.1 to 0.4 g. No figures found; plausible for
/// the kind: 0.7 to 0.85 g, 1 to 5 deg/g. The roll by hand from the wheel rates, no
/// bar and a roll axis on the ground behind: 7.2 on the springs and 1.1 on the tyres.
const LIMIT_145: Band = (0.72, 0.76);
const LIMIT_165: Band = (0.73, 0.77);
const UNDERSTEER: Band = (1.0, 1.5);
const ROLL: Band = (9.0, 9.8);
/// Largest body slip after lifting off, and after lifting off with a light brake, at 0.5 g and 79 km/h [deg]. No figure found.
const LIFT_OFF: Band = (1.8, 3.0);
const LIFT_OFF_BRAKING: Band = (2.6, 4.0);

const BANDS: [(&str, Band); 20] = [
    ("TORSION", TORSION),
    ("RIDE_FRONT", RIDE_FRONT),
    ("RIDE_REAR", RIDE_REAR),
    ("TURNING_CIRCLE", TURNING_CIRCLE),
    ("TOP_1275", TOP_1275),
    ("TOP_1071", TOP_1071),
    ("TOP_970", TOP_970),
    ("TO_60_1275", TO_60_1275),
    ("TO_60_1071", TO_60_1071),
    ("TO_60_970", TO_60_970),
    ("QUARTER_1275", QUARTER_1275),
    ("STOP_145", STOP_145),
    ("STOP_165", STOP_165),
    ("FIRST_LOCK", FIRST_LOCK),
    ("LIMIT_145", LIMIT_145),
    ("LIMIT_165", LIMIT_165),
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
    CarFile::of_the_repository("briciola")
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

/// 620 kg without fuel (form), 25 l of petrol and a driver of 75. The front's share is what the list of masses gives (by hand 59.9 %, and
/// 62.1 % without the driver); no figure was found.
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
    assert!((i.total_mass - (638.5 + 75.0)).abs() < 0.5, "{}", i.total_mass);
    assert!((i.unsprung_mass - 2.0 * (25.3 + 22.7)).abs() < 0.01);
    assert!((front - 0.599).abs() < 0.005, "{front}");
    for (f, d) in fz.iter().zip(i.design_loads) {
        assert!((f / d - 1.0).abs() < 0.02, "{f} {d}");
    }
}

/// Clearance: about 6 in is published, the car's load not said.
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
    let lowest = p.body.contact.points.iter().map(|(n, dy)| car.frame_nodes()[def.index(&format!("{n}_r"))].y + dy + origin).fold(f64::MAX, f64::min);
    println!("clearance {:.0} mm (published: about 152)", 1e3 * lowest);
    assert!((lowest - 0.155).abs() < 0.005, "{lowest}");
    println!("wheel rates {:.0?} N/m, motion ratios {:.4?}", i.wheel_rate, i.motion_ratio);
    held("RIDE_FRONT", i.ride_freq_hz[0]);
    held("RIDE_REAR", i.ride_freq_hz[1]);
    held("TORSION", i.torsional_stiffness);
}

/// The cones at the wheel against their published loads and rates: under the published load the wheel has the published rate, and
/// it meets its stops at the loads given for full bump and for the rebound check. Quasi-static, by the arms' real curves: the force at
/// the wheel is the cone's times what the cone gives for the wheel's travel there.
#[test]
fn the_cones_carry_their_published_loads() {
    let car = car();
    let p = car.params();
    let def = &car.frame_model().def;
    let node = |n: &str| def.nodes[def.index(&format!("{n}_r"))];
    let i = car.info();
    let f = p.front.double_wishbone().expect("double wishbones in front");
    // (the arm's lever on the seat: where the unit's line ends, over the seat and past it)
    let (seat, shaft) = (node(&f.coilover_node), node(f.coilover_second.as_ref().expect("a seat on the arm")));
    let share = (seat.z - f.upper_ball_joint.z) / (seat.z - shaft.z);
    let front_top = seat * (1.0 - share) + shaft * share;
    println!("front lever {:.3} to 1 (published: 3)", 1.0 - share);
    assert!((1.0 - share - 3.0).abs() < 0.01);
    let m7_physics::params::Suspension::SemiTrailing(r) = &p.rear.suspension else { panic!("trailing arms behind") };
    // wheel, its cone's foot and top, the damper's, the published rate and loads at rest, full bump and rebound check
    let ends = [
        (1, f.upper_ball_joint, front_top, f.damper.as_ref().expect("a damper of its own").body, node(&f.damper.as_ref().unwrap().node), [118.0, 468.0, 1050.0, 240.0]),
        (3, r.spring_body, node(&r.spring_node), r.damper_body, node(&r.damper_node), [98.0, 355.0, 670.0, 100.0]),
    ];
    for (w, foot, top, damper, bracket, [rate, load, bump, rebound]) in ends {
        let spring = if w == 1 { &p.front_coilover } else { &p.rear_coilover };
        let at = |s: f64| {
            let mut v = [0.0; 4];
            v[w] = s;
            car.wheel_poses_at(v, 0.0).expect("a pose")[w]
        };
        let rest = at(0.0).inverse();
        let length = |s: f64, from: &Vector3<f64>, to: &Vector3<f64>| ((at(s) * rest * Point3::from(*from)).coords - to).norm();
        // (the mean of the two sides: the driver sits on the left)
        let rest_load = 0.5 * (i.spring_preload[w - 1] + i.spring_preload[w]);
        let free = spring.length_under(rest_load, length(0.0, &foot, &top));
        let (h, gap) = (1e-4, |s: f64| length(0.0, &damper, &bracket) - length(s, &damper, &bracket));
        let force = |s: f64| spring.spring_force(free, length(s, &foot, &top)) * (length(s - h, &foot, &top) - length(s + h, &foot, &top)) / (2.0 * h);
        let find = |what: &dyn Fn(f64) -> f64| {
            let (mut lo, mut hi) = (-0.13, 0.13);
            for _ in 0..50 {
                let mid = 0.5 * (lo + hi);
                if what(mid) < 0.0 { lo = mid } else { hi = mid }
            }
            0.5 * (lo + hi)
        };
        let laden = find(&|s| force(s) - load * LBF);
        let k = (force(laden + h) - force(laden - h)) / (2.0 * h);
        let (up, down) = (find(&|s| gap(s) - spring.bump_gap), find(&|s| gap(s) + spring.droop_gap));
        println!(
            "wheel {w}: {:.0} lb with the driver; {load} lb {:.0} mm further up, at {:.1} lb/in (published {rate}); stops at {:.0} mm, {:.0} lb ({bump}), and {:.0} mm, {:.0} lb ({rebound})",
            force(0.0) / LBF, 1e3 * laden, k / LB_IN, 1e3 * up, force(up) / LBF, 1e3 * down, force(down) / LBF
        );
        // (The laws are set at the laden load by one ratio; what the arms' turning does to it is what these bands leave room for.)
        assert!((k / LB_IN / rate - 1.0).abs() < 0.15, "{k}");
        assert!((force(up) / LBF / bump - 1.0).abs() < 0.10 && (force(down) / LBF / rebound - 1.0).abs() < 0.10);
    }
}

/// Camber [deg], toe-in [deg] and the tyre's lowest point, of a right-hand wheel.
fn attitude(w: &Isometry3<f64>, r: f64) -> (f64, f64, Vector3<f64>) {
    let axis = w.rotation * Vector3::z();
    let ahead = Vector3::y().cross(&axis);
    let down = (axis * axis.y - Vector3::y()).normalize();
    (-axis.y.asin().to_degrees(), -(ahead.z.atan2(ahead.x)).to_degrees(), w.translation.vector + down * r)
}

/// The front's curves against what they were laid out for (forum: a roll centre about 130 mm up, a degree of camber an inch or less),
/// and the rear's: an arm on a shaft across the car keeps camber, track and toe, and swings the wheel on a 300 mm arc.
#[test]
fn the_arms_curves() {
    let car = car();
    let r = car.params().tyre_front.radius;
    let at = |w: usize, s: f64| {
        let mut v = [0.0; 4];
        v[w] = s;
        attitude(&car.wheel_poses_at(v, 0.0).expect("a pose")[w], r)
    };
    for s in [-0.05, -0.03, 0.0, 0.03, 0.05, 0.08] {
        let ((c, t, p), (rc, rt, rp)) = (at(1, s), at(3, s));
        println!("{:+.0} mm: front camber {c:+.2}, toe-in {t:+.3} deg, half track {:.1} mm; rear {rc:+.2}, {rt:+.3}, {:.1}", 1e3 * s, 1e3 * p.z, 1e3 * rp.z);
    }
    let h = 0.0127;
    let gain = at(1, -h).0 - at(1, h).0;
    let path = at(1, 1e-4).2 - at(1, -1e-4).2;
    let contact = at(1, 0.0).2;
    let roll_centre = contact.z * path.z / path.y;
    println!("front: {gain:.2} deg an inch, roll centre {:.0} mm up", 1e3 * roll_centre.abs());
    assert!((gain - 0.90).abs() < 0.05, "{gain}");
    assert!((roll_centre.abs() - 0.130).abs() < 0.012, "{roll_centre}");
    assert!((at(1, 0.03).1 - at(1, 0.0).1).abs() < 0.25 && (at(1, -0.03).1 - at(1, 0.0).1).abs() < 0.25);
    let ((c0, t0, p0), (c1, t1, p1)) = (at(3, 0.0), at(3, 0.06));
    // (Turning about a line square to the car, a wheel set at a small toe and camber trades one for the other: 0.2 rad of 1 deg.)
    assert!((c1 - c0).abs() < 0.25 && (t1 - t0).abs() < 0.25 && (p1.z - p0.z).abs() < 0.002, "{c0} {c1} {t0} {t1}");
    // On the arc, 60 mm of rise moves the wheel's centre along the car by 300 (1 - cos) and the shaft's 7 mm of height.
    let x = |s: f64| {
        let mut v = [0.0; 4];
        v[3] = s;
        car.wheel_poses_at(v, 0.0).expect("a pose")[3].translation.vector
    };
    let shaft = Vector3::new(-0.718, 0.240, x(0.0).z);
    for s in [-0.05, 0.03, 0.08] {
        assert!(((x(s) - shaft).norm() - (x(0.0) - shaft).norm()).abs() < 1e-4, "off its arc at {s}");
    }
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
    close("front brake", p.brakes.front_max, 2.0 * 0.38 * line * area(1.75 * 0.0254) * 0.0725);
    close("rear brake at the full line pressure", p.brakes.rear_max, 2.0 * line * area(0.625 * 0.0254) * 3.5 * 0.0254);
    close("line pressure", p.brakes.rear_valve.as_ref().unwrap().line, line);
    close("hand brake", p.brakes.handbrake_max, handbrake_hw::drum_torque(2.0, 3.5 * 0.0254));
    close("rack [m/rad]", -p.steering.rack_per_rad, 2.0 * p.steering.rack_travel / (7.0 / 3.0 * 2.0 * PI));
    close("drag area", p.aero.cda, 0.5 * (0.485 + 0.53) * 0.81 * 1.41 * 1.346);
    for (got, want) in p.driveline.ratios.iter().zip([3.2, 1.916, 1.357, 1.0]) {
        close("gear", *got, want);
    }
    close("final drive", p.driveline.final_drive, 62.0 / 18.0);
    close("efficiency, 4th", p.driveline.efficiency_direct, 0.98f64.powi(4));
    close("efficiency, others", p.driveline.efficiency_indirect, 0.98f64.powi(6));

    // The cones: the published rate and load at the wheel, brought to the unit by the arms' own ratios.
    let car = Car::new(p.clone());
    let ratio = car.info().motion_ratio.map(f64::abs);
    for (end, c, w, rate, load) in [("front", &p.front_coilover, 1, 118.0, 468.0), ("rear", &p.rear_coilover, 3, 98.0, 355.0)] {
        close(&format!("{end} cone's rate"), c.rate, rate * LB_IN / ratio[w].powi(2));
        close(&format!("{end} cone's load"), c.rubber.expect("rubber").load, load * LBF / ratio[w]);
    }
    close("rear lever", ratio[3], 1.0 / 5.0);
    close("front cone by itself [lb/in]", p.front_coilover.spring_rate() / LB_IN, 118.0 * 9.0 / ratio[1].powi(2));

    // Tyres: the size gives the reference load, the pressure the radial rate.
    for (key, width) in [("145", 0.145), ("165", 0.165)] {
        let set = file.tyre_set(key).expect("her tyres");
        let size = ((width * 0.492) / (0.145 * 0.5622f64)).sqrt();
        for (t, bar) in [(&set.front, 1.93), (&set.rear, 1.79)] {
            close("tyre radius", t.radius, 0.246);
            close("radial rate", t.k_radial, 118_324.607 * bar / 1.8 * size);
            close("pressure", t.pressure().expect("an inflation law"), bar);
            close("reference load", t.fz0, 2400.0 * size);
            // The relaxation lengths go with the diameter: the four carcass figures are the 13 in tyre's by one ratio.
            let carcass = size * 0.5622 / 0.492;
            for (what, got, of_13) in [("kx", t.carcass_kx, 200_000.0), ("ky", t.carcass_ky, 50_000.0), ("dx", t.carcass_dx, 1000.0), ("dy", t.carcass_dy, 450.0)] {
                close(&format!("carcass {what}"), got, of_13 * carcass);
            }
        }
    }
    brakes::the_valve_follows_from_its_assumption(&car, false);
    // Wheel-centre heights: the radius less the sag under the corner's load.
    let loads = car.info().design_loads;
    for (axle, t, y) in [(0, &p.tyre_front, p.front.suspension.wheel_centre().y), (2, &p.tyre_rear, p.rear.suspension.wheel_centre().y)] {
        let sag = 0.5 * (loads[axle] + loads[axle + 1]) / t.k_radial;
        close("wheel centre", y, t.radius - sag);
    }
}

/// The tyre at 10 inches: at the loads this car puts on it (a third of the reference load to twice it) its grip, its cornering
/// stiffness and its sink stay in the range a period radial has. Nothing in the law has a wheel size built in.
#[test]
fn the_tyre_law_holds_at_ten_inches() {
    for key in ["145", "165"] {
        let t = file().tyre_set(key).expect("her tyres").front.clone();
        let mut last = f64::MAX;
        for load in [700.0, 1400.0, 2100.0, 3000.0, 4200.0] {
            let dfz = load / t.fz0 - 1.0;
            let mu = t.muy * (1.0 + t.muy_load * dfz);
            let stiffness = t.ky1 * t.fz0 * (2.0 * (load / (t.ky2 * t.fz0)).atan()).sin() / load * PI / 180.0;
            let sink = load / t.k_radial;
            println!("{key} at {load:.0} N: friction {mu:.2}, {stiffness:.3} of the load a degree, {:.1} mm down", 1e3 * sink);
            assert!((0.8..1.15).contains(&mu) && (0.10..0.28).contains(&stiffness) && stiffness < last);
            assert!(sink < 0.4 * 0.119, "on its rim at {load} N");
            last = stiffness;
        }
    }
}

/// Each engine's two published points: largest torque and largest power, and that nothing on the curve exceeds them.
#[test]
fn engines_have_their_published_points() {
    // id, lb ft, kW, at rpm
    for (id, lbft, power, at) in [("1275", 79.0, 76.0 * 0.745_7, 5800.0), ("1071", 62.0, 70.0 * 0.745_7, 6200.0), ("970", 55.0, 65.0 * 0.745_7, 6500.0)] {
        let e = file().engine(id).expect("an engine of hers").clone();
        let torque = e.wot.iter().map(|w| w.1).fold(0.0, f64::max);
        let kw = |w: &(f64, f64)| w.0 * PI / 30.0 * w.1 / 1e3;
        let best = e.wot.iter().max_by(|a, b| kw(*a).total_cmp(&kw(*b))).expect("a curve");
        println!("{id}: {torque:.1} Nm ({:.1}), {:.2} kW ({:.2}) at {:.0} rpm ({at})", lbft * 1.355_818, kw(best), power, best.0);
        assert!((torque / (lbft * 1.355_818) - 1.0).abs() < 2e-3);
        assert!((kw(best) / (power) - 1.0).abs() < 2e-3 && best.0 == at);
    }
}

/// Her file written out and read again is the same car: she is the first with rubber, a spring on the upper arm and a damper by itself.
#[test]
fn her_file_written_again_keeps_every_figure() {
    let car = file();
    let again = notation().to_string_pretty(&car, ron::ser::PrettyConfig::new()).unwrap();
    assert!(again.contains("rubber") && again.contains("spring_at"), "{again}");
    let again = CarFile::read("briciola", &again).unwrap();
    assert_eq!(format!("{car:?}"), format!("{again:?}"));
}

/// Full lock, and the circle driven at walking pace both ways.
#[test]
fn lock_and_turning_circle() {
    let mut car = car();
    println!("lock {:.1} deg; toe {:.3?} and camber {:.2?} deg at -30, 0 and +30 mm", car.info().full_lock_deg, car.info().front_toe_deg, car.info().front_camber_deg);
    let rack = car.params().steering.rack_travel;
    let outer = car.wheel_poses_at([0.0; 4], rack).expect("full lock")[1];
    let outer = attitude(&outer, 0.246).1 - attitude(&car.wheel_poses_at([0.0; 4], 0.0).expect("a pose")[1], 0.246).1;
    println!("outer wheel {outer:.2} deg");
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
        println!("way {way:+}: {:.2} m to the outer tyre's outside", x + 0.145);
        widest = widest.max(x + 0.145);
    }
    held("TURNING_CIRCLE", widest);
}

/// Each engine on the 145s: top speed, and the sprints with the game's quick changes and with a driver's
/// (`sprint::CHANGE`), which is the fair comparison. Changes at the power's peak and a little.
/// The databases have the 1071 half a second behind the 970; by the two power figures she is ahead of it, and so she is here: a miss.
#[test]
fn performance_with_each_engine() {
    let mut to_60 = Vec::new();
    for (id, up, top_band, sprint_band) in [("1275", 6100.0, "TOP_1275", "TO_60_1275"), ("1071", 6500.0, "TOP_1071", "TO_60_1071"), ("970", 6800.0, "TOP_970", "TO_60_970")] {
        let p = fitted("145", id);
        let mut car = Car::new(p.clone());
        flat_out(&mut car, up, 4, 120.0, |_, _| false);
        let t = car.telemetry();
        println!("{id}: {:.1} km/h in gear {} at {:.0} rpm", 3.6 * t.speed, car.gear(), t.rpm);
        assert_eq!(car.gear(), 4);
        held(top_band, 3.6 * t.speed);
        let run = |p: &CarParams| from_rest(p, up, 4, 60.0 * 0.447_04, 402.336);
        let (quick, quarter, _) = run(&p);
        println!("{id}, the game's changes: 0-60 mph {quick:.1} s, quarter of a mile {quarter:.1} s");
        let (slow, quarter, _) = run(&with_change(&p, sprint::CHANGE));
        println!("{id}, a driver's changes: 0-60 mph {slow:.1} s, quarter of a mile {quarter:.1} s; {}", sprint::range(&p, up, 4, 60.0 * 0.447_04));
        held(sprint_band, slow);
        if id == "1275" {
            held("QUARTER_1275", quarter);
        }
        to_60.push(slow);
    }
    assert!(to_60[0] < to_60[1] && to_60[1] < to_60[2], "the stronger engine is the quicker: {to_60:?}");
}

/// Shortest stop from 100 km/h over several pedals, in neutral, on either tyre set.
#[test]
fn braking_from_100() {
    for (tyres, band) in [("145", "STOP_145"), ("165", "STOP_165")] {
        let mut car = Car::new(fitted(tyres, "1275"));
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

/// The front axle locks first at every pedal and grip `brakes::first_axles` tries, and below its cut-in the valve lets the line through.
#[test]
fn which_axle_locks_first() {
    assert_eq!(brakes::first_axles(&params()), "FFFFFF");
    brakes::a_light_pedal_is_let_through(&params());
    println!("on dry tarmac, the steering wheel straight ahead:");
    let (_, g) = brakes::first_to_lock(params(), false);
    held("FIRST_LOCK", g);
}

/// The shortest stop from 100 km/h with no wheel locked, her heading held and the steering wheel still, beside the same with one fixed
/// split set by the same assumption: what the valve gives and costs.
#[test]
fn stops_with_no_wheel_locked() {
    let car = Car::new(params());
    let share = brakes::the_valve_follows_from_its_assumption(&car, false);
    let [heading_held, wheel_still] = brakes::stops_beside_one_split(car.params(), share);
    assert!((heading_held - 44.4).abs() < 0.5 && (wheel_still - 53.7).abs() < 1.0, "{heading_held} {wheel_still}");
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
        let shift_up = tl.rpm > 5000.0 && (1..4).contains(&car.gear()) && t - last > 1.2;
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
    let [limit, understeer, lean] = on_40m(fitted("145", "1275"));
    held("LIMIT_145", limit);
    held("UNDERSTEER", understeer);
    held("ROLL", lean);
    // She leans out of the bend and does not oversteer at small slip.
    assert!(lean > 0.0 && understeer > 0.0, "{lean} {understeer}");
    let [wider, ..] = on_40m(fitted("165", "1275"));
    held("LIMIT_165", wider);
    assert!(wider > limit, "the wider tyre holds more: {wider} {limit}");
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

/// In the air with nothing damped, the springs' and the car's energy stays what it was while the wheels work on the
/// cones over their levers. The run takes quarter steps: what is gained at a whole one is the integration's error, which goes with the step.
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
    println!("step cost: la Scheggia {roadster:.1} us, la Briciola {out:.1} us; 1 kHz real time needs < 1000 us");
    // (A timing: asserted only with M7_PERF_ASSERT set, on an idle machine. The bound is la Gipippa's.)
    assert!(std::env::var_os("M7_PERF_ASSERT").is_none() || out < 200.0);
}

#[test]
fn rough_driving_stays_finite() {
    for tyres in ["145", "165"] {
        let mut car = Car::new(fitted(tyres, "1275"));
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
                shift_up: i % 4000 == 1000 && car.gear() < 4,
                shift_down: i % 4000 == 3000 && car.gear() > 1,
                ..Default::default()
            };
            car.step(DT, &c);
        }
        assert_eq!(car.fault(), None);
        assert!(car.state().iter().all(|v| v.is_finite()));
    }
}
