//! La Scatoletta, the box-shaped small hatchback (`assets/cars/scatoletta/car.ron`): masses and rest state, the file's worked-out
//! figures, steering, performance beside its published figures, engines and tyres, braking, handling, energy, step cost.
//! Every test prints its numbers (`-- --nocapture`). The sources are at the head of the car's file.
//!
//! What only a run can tell is held to a band of the list below. A band is a regression band around what the model gives, with the
//! published figure beside it: a miss stays a miss, and neither the band nor the car's file is moved to hide it.

use m7_physics::driveline::handbrake_hw;
use m7_physics::nalgebra::Vector3;
use m7_physics::params::{CarParams, LeafAxle, Suspension};
use m7_physics::{springs, Car, CarFile, Controls};
use std::f64::consts::PI;

mod brakes;
mod built;
use built::as_built;
mod sprint;
use sprint::{flat_out, from_rest, with_change};

const DT: f64 = 0.001;
const WB: f64 = 2.16;
const G: f64 = 9.81;

/// Lowest and highest value of a result: what she did when she was made, not a fit to the period figure beside it.
type Band = (f64, f64);

/// Body's torsional stiffness [Nm/deg]. No figure found; il Camoscio, on the same sections, has about 5500.
const TORSION: Band = (5500.0, 5900.0);
/// Ride frequencies with the driver alone, on the springs without the tyres [Hz]. No figure found; by hand 1.48 and 1.95.
const RIDE_FRONT: Band = (1.44, 1.53);
const RIDE_REAR: Band = (1.89, 2.00);
/// Circle to the outer front tyre's outside [m]. Brochure and database: 9.2, from which the rack's travel is set.
const TURNING_CIRCLE: Band = (9.17, 9.45);
/// Top speed [km/h]. The maker's brochure: 140 with the 0.9 (databases: 138 to 140). With the 0.85 the sister version, on her own gearing
/// and weight, is given 125 (database): a miss.
const TOP_09: Band = (138.6, 142.9);
const TOP_085: Band = (127.6, 131.4);
/// 0-100 km/h with a driver's changes [s]. Databases: 17.3 to 19.1 (19.1 for the car of 1980 to 1982), a period review 18.3, with the 0.9;
/// 23.2 to 24.2 for the sister version with the 0.85: a miss.
const TO_100_09: Band = (17.71, 18.80);
const TO_100_085: Band = (22.15, 23.51);
/// Standing kilometre with a driver's changes [s]. No figure found.
const KILOMETRE_09: Band = (37.6, 40.0);
/// Shortest stop from 100 km/h [m]. No figure found; plausible for period radials: 43 to 60.
const STOP_135: Band = (42.7, 46.3);
const STOP_145: Band = (42.5, 46.0);
/// Deceleration at which the first wheel locks on dry tarmac, the pedal pressed slowly [g]. No figure found.
const FIRST_LOCK: Band = (0.78, 0.84);
/// On a radius of 40 m: highest lateral acceleration [g], understeer [deg/g] and roll [deg/g] from 0.1 to 0.4 g. No figures
/// found; plausible for the kind: 0.65 to 0.85 g, 1 to 5 deg/g, 5 to 10 deg/g.
const LIMIT_135: Band = (0.77, 0.84);
const LIMIT_145: Band = (0.78, 0.84);
const UNDERSTEER: Band = (0.90, 1.09);
const ROLL: Band = (7.11, 7.71);
/// Largest body slip after lifting off, and after lifting off with a light brake, at 0.5 g and 79 km/h [deg]. No figure found.
const LIFT_OFF: Band = (1.75, 2.91);
const LIFT_OFF_BRAKING: Band = (2.89, 4.81);

const BANDS: [(&str, Band); 18] = [
    ("TORSION", TORSION),
    ("RIDE_FRONT", RIDE_FRONT),
    ("RIDE_REAR", RIDE_REAR),
    ("TURNING_CIRCLE", TURNING_CIRCLE),
    ("TOP_09", TOP_09),
    ("TOP_085", TOP_085),
    ("TO_100_09", TO_100_09),
    ("TO_100_085", TO_100_085),
    ("KILOMETRE_09", KILOMETRE_09),
    ("STOP_135", STOP_135),
    ("STOP_145", STOP_145),
    ("FIRST_LOCK", FIRST_LOCK),
    ("LIMIT_135", LIMIT_135),
    ("LIMIT_145", LIMIT_145),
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
    CarFile::of_the_repository("scatoletta")
}

fn params() -> CarParams {
    file().params()
}

fn car() -> Car {
    Car::new(params())
}

fn rear_leaves(p: &CarParams) -> &LeafAxle {
    p.rear.leaf_axle().expect("an axle on leaves")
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

/// Form: 640 kg, read as with water, oil and spare wheel, without fuel and tools. With 35 l of fuel (0.74 kg/l) and a driver
/// of 75 kg: 740.9. The front's share, 61.5 %, is what the list of masses gives (worked out by hand); no figure was found.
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
    assert!((i.total_mass - (640.0 + 35.0 * 0.74 + 75.0)).abs() < 0.5, "{}", i.total_mass);
    assert!((i.unsprung_mass - (2.0 * 27.37 + 47.34)).abs() < 0.01);
    assert!((front - 0.6153).abs() < 0.005, "{front}");
    for (f, d) in fz.iter().zip(i.design_loads) {
        assert!((f / d - 1.0).abs() < 0.02, "{f} {d}");
    }
}

/// Heights at rest. The form's 310 mm to the door's lower edge is of the laden car and no node stands for that edge. The sump's
/// point is at 172 mm in the file: il Camoscio's, less the smaller tyres' 8 mm; no clearance was found for her.
#[test]
fn ride_height_clearance_and_ride_frequencies() {
    let car = car();
    let p = car.params();
    let i = car.info();
    let origin = car.chassis_pose().translation.y;
    assert!(origin.abs() < 0.005, "{origin}");
    for (w, y) in [(0, 0.2532), (2, 0.2619)] {
        // (each side carries its own load: the driver sits on the left)
        let mean = 0.5 * (car.wheel_pose(w).translation.y + car.wheel_pose(w + 1).translation.y);
        println!("axle of wheel {w}: centres {:.1} mm up (file {:.1})", 1e3 * mean, 1e3 * y);
        assert!((mean - y).abs() < 0.003, "{mean}");
    }
    let def = &car.frame_model().def;
    let (_, dy) = p.body.contact.points.iter().find(|(n, _)| n.as_str() == "AF").expect("the sump's point");
    let sump = car.frame_nodes()[def.index("AF_r")].y + dy + origin;
    println!("sump {:.0} mm up (file 172)", 1e3 * sump);
    assert!((sump - 0.172).abs() < 0.006, "{sump}");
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
    let line = 500.0 * 4.0 / area(0.019_05);
    close("front brake", p.brakes.front_max, 2.0 * 0.38 * line * area(0.048) * (0.227 / 2.0 - 0.037 / 2.0));
    let rear = 2.0 * line * area(0.015_875) * 0.185 / 2.0;
    close("rear brake at the full line pressure", p.brakes.rear_max, rear);
    let valve = p.brakes.rear_valve.as_ref().unwrap();
    close("line pressure", valve.line, line);
    close("hand brake", p.brakes.handbrake_max, handbrake_hw::drum_torque(2.0, 0.185 / 2.0));
    close("rack [m/rad]", -p.steering.rack_per_rad, 2.0 * p.steering.rack_travel / (3.4 * 2.0 * PI));
    close("drag area", p.aero.cda, 0.41 * 1.70);
    close("clutch", p.driveline.clutch_capacity, 2.0 * 0.35 * 2600.0 * (0.170 + 0.120) / 4.0);
    for (got, (a, b)) in p.driveline.ratios.iter().zip([(43.0, 11.0), (37.0, 18.0), (51.0, 38.0), (26.0, 27.0)]) {
        close("gear", *got, a / b);
    }
    close("reverse", p.driveline.reverse, 47.0 / 13.0);
    close("final drive", p.driveline.final_drive, 58.0 / 13.0);

    let car = Car::new(p.clone());
    let i = car.info();
    // The motion ratio the front dampers' comment uses is the geometry's.
    close("front motion ratio", i.motion_ratio[1].abs(), 0.931);
    close("front coil", p.front_coilover.rate, springs::coil_rate(0.0098, 0.101, 6.0));
    // The leaf from its sizes, and the stress its thickness was chosen for, under the load it carries at rest.
    let leaf = rear_leaves(&p);
    let (length, width, count, thickness, clamp) = (0.715, 0.070, 2.0, 0.0041, 0.070);
    close("leaf", leaf.leaf_rate, springs::leaf_rate(length, width, count, thickness, clamp));
    let load = 0.5 * (i.spring_preload[2] + i.spring_preload[3]);
    let stress = 3.0 * load * (length - 2.0 / 3.0 * clamp) / (2.0 * count * width * thickness * thickness);
    println!("leaf: {load:.0} N at rest (by hand 1166), {:.0} MPa (497)", stress / 1e6);
    assert!((stress / 497e6 - 1.0).abs() < 0.03, "{stress}");
    // No anti-roll bar at either end.
    assert!(p.front_arb == 0.0 && p.rear_arb == 0.0);

    // Tyres: the size gives the diameter, the pressure the radial rate.
    for (key, width, aspect) in [("135", 0.135, 0.80), ("145", 0.145, 0.70)] {
        let set = file.tyre_set(key).expect("her tyres");
        let radius = 13.0 * 0.0254 / 2.0 + aspect * width;
        let size = (width * 2.0 * radius / (0.145 * 0.5622f64)).sqrt();
        for (t, bar) in [(&set.front, 1.8), (&set.rear, 2.0)] {
            close("tyre radius", t.radius, radius);
            close("radial rate", t.k_radial, 118_324.607 * bar / 1.8 * size);
            close("reference load", t.fz0, 2400.0 * size);
            close("pressure", t.pressure().expect("an inflation law"), bar);
        }
    }
    // The leaves' roll stiffness, at the 0.46 m read off the form's photograph, their hangers in line with their seats.
    close("leaves in roll [Nm/rad]", 2.0 * leaf.leaf_rate * leaf.seat.z.powi(2), 7514.0);
    for hanger in ["LE_r", "LS_r"] {
        close("hanger's place across the car", car.frame_nodes()[car.frame_model().def.index(hanger)].z, leaf.seat.z);
    }
    brakes::the_valve_follows_from_its_assumption(&car, false);
    // Wheel-centre heights: the radius less the sag under the corner's load.
    for (axle, t, y) in [(0, &p.tyre_front, 0.2532), (2, &p.tyre_rear, 0.2619)] {
        let sag = 0.5 * (i.design_loads[axle] + i.design_loads[axle + 1]) / t.k_radial;
        close("wheel centre", y, t.radius - sag);
    }
}

/// Each engine's two published points: largest torque and largest power, and that nothing on the curve exceeds them.
#[test]
fn engines_have_their_published_points() {
    // id, Nm at rpm, PS at rpm
    for (id, nm, torque_at, ps, at) in [("0.9", 64.0, 3000.0, 45.0, 5600.0), ("0.85", 59.0, 2800.0, 34.0, 5800.0)] {
        let e = file().engine(id).expect("an engine of hers").clone();
        let peak = e.wot.iter().max_by(|a, b| a.1.total_cmp(&b.1)).expect("a curve");
        let kw = |w: &(f64, f64)| w.0 * PI / 30.0 * w.1 / 1e3;
        let best = e.wot.iter().max_by(|a, b| kw(*a).total_cmp(&kw(*b))).expect("a curve");
        println!("{id}: {:.1} Nm ({nm}) at {:.0} rpm ({torque_at}), {:.2} kW ({:.2}) at {:.0} rpm ({at})", peak.1, peak.0, kw(best), ps * 0.735_499, best.0);
        assert!((peak.1 / nm - 1.0).abs() < 2e-3 && peak.0 == torque_at);
        assert!((kw(best) / (ps * 0.735_499) - 1.0).abs() < 2e-3 && best.0 == at);
    }
}

/// Full lock, and the circle driven at walking pace both ways. The travel is set from the published circle.
#[test]
fn lock_and_turning_circle() {
    let mut car = car();
    println!("lock {:.1} deg; toe {:.3?} and camber {:.2?} deg at -30, 0 and +30 mm", car.info().full_lock_deg, car.info().front_toe_deg, car.info().front_camber_deg);
    assert!((car.info().full_lock_deg.abs() - 34.5).abs() < 1.5);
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
        println!("way {way:+}: {:.2} m to the outer tyre's outside", x + 0.108);
        widest = widest.max(x + 0.108);
    }
    held("TURNING_CIRCLE", widest);
}

/// Each engine on the 135s: top speed, and the sprints with the game's quick changes and with a driver's
/// (`sprint::CHANGE`), which is the fair comparison. Changes at the power's peak and a little.
#[test]
fn performance_with_each_engine() {
    let mut to_100 = Vec::new();
    for (id, up, top_band, sprint_band) in [("0.9", 5800.0, "TOP_09", "TO_100_09"), ("0.85", 6000.0, "TOP_085", "TO_100_085")] {
        let p = fitted("135", id);
        let mut car = Car::new(p.clone());
        flat_out(&mut car, up, 4, 120.0, |_, _| false);
        let t = car.telemetry();
        println!("{id}: {:.1} km/h in gear {} at {:.0} rpm", 3.6 * t.speed, car.gear(), t.rpm);
        assert_eq!(car.gear(), 4);
        held(top_band, 3.6 * t.speed);
        let (quick, km, _) = from_rest(&p, up, 4, 100.0 / 3.6, 1000.0);
        println!("{id}, the game's changes: 0-100 km/h {quick:.1} s, kilometre {km:.1} s");
        let (slow, km, _) = from_rest(&with_change(&p, sprint::CHANGE), up, 4, 100.0 / 3.6, 1000.0);
        println!("{id}, a driver's changes: 0-100 km/h {slow:.1} s, kilometre {km:.1} s (databases, 0-100 km/h: 17.3 to 19.1 with the 0.9, 23.2 to 24.2 with the 0.85); {}", sprint::range(&p, up, 4, 100.0 / 3.6));
        held(sprint_band, slow);
        if id == "0.9" {
            held("KILOMETRE_09", km);
        }
        to_100.push(slow);
    }
    assert!(to_100[0] < to_100[1], "the stronger engine is the quicker: {to_100:?}");
}

/// Shortest stop from 100 km/h over several pedals, in neutral, on either tyre set.
#[test]
fn braking_from_100() {
    for (tyres, band) in [("135", "STOP_135"), ("145", "STOP_145")] {
        let mut car = Car::new(fitted(tyres, "0.9"));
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

/// The valve is set for both axles at the grip together at 0.85 g (`the_files_figures_follow_from_their_workings`): the axle that locks
/// first below and above it, and the deceleration at which the first wheel locks on dry tarmac with the steering wheel straight ahead.
#[test]
fn which_axle_locks_first() {
    assert_eq!(brakes::first_axles(&params()), "FFFFFR");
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
    assert!((heading_held - 46.3).abs() < 0.5 && (wheel_still - 64.2).abs() < 1.0, "{heading_held} {wheel_still}");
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
    let [limit, understeer, lean] = on_40m(fitted("135", "0.9"));
    held("LIMIT_135", limit);
    held("UNDERSTEER", understeer);
    held("ROLL", lean);
    // She leans out of the bend and does not oversteer at small slip.
    assert!(lean > 0.0 && understeer > 0.0, "{lean} {understeer}");
    // (By their file the wider tyres hold hardly more, 2 % on the load they tire at: held, not compared.)
    let [wider, ..] = on_40m(fitted("145", "0.9"));
    held("LIMIT_145", wider);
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

/// In the air with nothing damped, the springs' and the car's energy stays what it was while the wheels work on the struts'
/// coils and the leaves. The bound is il Camoscio's: 0.25 % of the energy that swings back and forth, for the stiff stops.
#[test]
fn energy_is_conserved() {
    let mut p = params();
    p.n_flex = 0;
    p.modal_damping = 0.0;
    for c in [&mut p.front_coilover, &mut p.rear_coilover] {
        c.bump_damping = 0.0;
        c.rebound_damping = 0.0;
    }
    match &mut p.front.suspension {
        Suspension::MacPherson(m) => m.friction.mu = 0.0,
        _ => panic!("struts in front"),
    }
    match &mut p.rear.suspension {
        Suspension::LeafAxle(a) => a.interleaf_friction = 0.0,
        _ => panic!("an axle on leaves behind"),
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
    for _ in 0..2000 {
        car.step(DT, &Controls::default());
        (lo, hi, swing) = (lo.min(e(&car)), hi.max(e(&car)), swing.max(car.stored_energy()));
        let w = &car.telemetry().wheels;
        apart = apart.max((w[3].travel - w[2].travel).abs());
    }
    assert_eq!(car.fault(), None);
    println!("{e0:.1} J, range {:.4} J, stored up to {swing:.1} J; rear wheels up to {:.1} mm apart", hi - lo, 1e3 * apart);
    assert!(apart > 0.005, "the axle never tilted: {apart}");
    assert!(hi - e0 < 2.5e-3 * swing.max(1.0), "energy gained: {}", hi - e0);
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
    println!("step cost: la Scheggia {roadster:.1} us, la Scatoletta {out:.1} us; 1 kHz real time needs < 1000 us");
    // (A timing: asserted only with M7_PERF_ASSERT set, on an idle machine. The bound is la Gipippa's.)
    assert!(std::env::var_os("M7_PERF_ASSERT").is_none() || out < 200.0);
}

#[test]
fn rough_driving_stays_finite() {
    for tyres in ["135", "145"] {
        let mut car = Car::new(fitted(tyres, "0.9"));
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
