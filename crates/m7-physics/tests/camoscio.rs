//! The hatchback 4x4 (`assets/cars/camoscio/car.ron`): rest state, engine against the factory
//! chart, performance against period figures, handling, suspension kinematics, energy,
//! the part-time transfer (wind-up, low-grip climb) and step cost. Every test prints its
//! numbers (`-- --nocapture`); the tolerances are stated at each check.
//!
//! Period figures (see the head of the car's file for their sources): top speed 134-135
//! km/h, 0-100 km/h 18.1 s. Where no period figure was found, a check is a plausibility
//! band and says so.

use m7_physics::engine::RPM_TO_RADS;
use m7_physics::nalgebra::{Point3, UnitQuaternion, Vector3};
use m7_physics::tyre::TyreParams;
use m7_physics::{springs, Car, CarFile, CarParams, Controls, Terrain};
use std::sync::Arc;

mod built;
use built::as_built;

const DT: f64 = 0.001;

/// The car's tyre sets, by their keys in its file: the factory's M+S fitment, which it comes
/// on, and the road-pattern set.
const FITTED_TYRES: &str = "mud-and-snow";
const ROAD_TYRES: &str = "road";

fn file() -> CarFile {
    CarFile::of_the_repository("camoscio")
}

fn params() -> CarParams {
    file().params()
}

/// The car as built (on its fitted M+S tyres).
fn car() -> Car {
    Car::new(params())
}

fn car_on(set: &str) -> Car {
    Car::new(file().params_on(set).expect("a tyre set of the car"))
}

/// A tyre set's name.
fn name(set: &str) -> String {
    file().tyre_set(set).expect("a tyre set of the car").name.clone()
}

/// Front and rear tyres of a set.
fn tyres(set: &str) -> (TyreParams, TyreParams) {
    let t = file().tyre_set(set).expect("a tyre set of the car").clone();
    (t.front, t.rear)
}

/// Roll (positive right side down) and pitch (positive nose up) of the body [rad].
fn roll_pitch(car: &Car) -> (f64, f64) {
    let r = car.chassis_pose().rotation;
    let z = r * Vector3::z();
    let x = r * Vector3::x();
    ((-z.y).asin(), x.y.asin())
}

/// Shift up near the fuel cut; throttle held so that the driven wheels' slip stays near
/// 0.08 (a driver feeling for grip). Returns the speeds at the shifts [km/h].
fn drive_flat_out(car: &mut Car, t_end: f64, top: i32, mut each: impl FnMut(&Car, f64) -> bool) -> Vec<(i32, f64, f64)> {
    let mut shifts = Vec::new();
    let mut thr: f64 = 1.0;
    let mut last = -1.0;
    let mut t = 0.0;
    let driven: Vec<usize> = if car.transfer_engaged() { vec![0, 1, 2, 3] } else { vec![0, 1] };
    while t < t_end {
        let tl = *car.telemetry();
        let k = driven.iter().map(|&w| tl.wheels[w].kappa).fold(f64::MIN, f64::max);
        thr = (thr + 0.04 * (0.08 - k)).clamp(0.05, 1.0);
        let mut c = Controls { throttle: thr, ..Default::default() };
        if tl.rpm > 5800.0 && car.gear() >= 1 && car.gear() < top && t - last > 0.5 {
            c.shift_up = true;
            shifts.push((car.gear(), tl.rpm, tl.speed * 3.6));
            last = t;
        }
        car.step(DT, &c);
        t += DT;
        if each(car, t) {
            break;
        }
    }
    shifts
}

#[test]
fn rest_corner_weights_ride_height_and_clearance() {
    let car = car();
    assert_eq!(car.fault(), None);
    let i = car.info();
    let t = car.telemetry();
    let total: f64 = t.wheels.iter().map(|w| w.fz).sum();
    let front = (t.wheels[0].fz + t.wheels[1].fz) / total;
    println!("mass: total {:.1} kg (kerb 740 + driver 75), sprung {:.1}, unsprung {:.1}", i.total_mass, i.sprung_mass, i.unsprung_mass);
    let left = (t.wheels[0].fz + t.wheels[2].fz) / total;
    println!(
        "CG (whole car): x {:.3} y {:.3} z {:.3} m; sprung CG height {:.3} m; front share {:.1} %, left share {:.1} %",
        i.cg.x,
        i.cg.y,
        i.cg.z,
        i.sprung_cg.y,
        100.0 * front,
        100.0 * left
    );
    // Kerb mass is the catalogue's 740 kg (a secondary source's "about 800 kg, 58/42" is
    // not used); the front share follows from the masses: 54-58 %.
    assert!((0.54..0.58).contains(&front), "{front}");
    for (w, name) in ["FL", "FR", "RL", "RR"].iter().enumerate() {
        println!("  {name}: {:.0} N at rest, design {:.0} N, travel {:+.2} mm", t.wheels[w].fz, i.design_loads[w], 1e3 * t.wheels[w].travel);
        // Settles onto the design loads within 1 %.
        assert!((t.wheels[w].fz / i.design_loads[w] - 1.0).abs() < 0.01);
    }
    // Mass: the kerb mass plus the driver within 1 %.
    assert!((i.total_mass - 815.0).abs() < 8.0, "{}", i.total_mass);
    // Tyres: the front wheel centres at rest at the loaded static radius, 262 mm, within
    // 2 mm (the front tyre's radial rate is derived from it; this checks the loads).
    for w in 0..4 {
        let y = car.wheel_pose(w).translation.vector.y;
        println!("  wheel {w}: centre {:.1} mm off the ground, tyre deflection {:.1} mm", 1e3 * y, 1e3 * (workings::TYRE_RADIUS - y));
    }
    let yf = 0.5 * (car.wheel_pose(0).translation.vector.y + car.wheel_pose(1).translation.vector.y);
    assert!((yf - workings::LOADED_RADIUS).abs() < 0.002, "{yf}");
    // Ride height: the chassis origin within 5 mm of design (the perches set it).
    let oy = car.chassis_pose().translation.vector.y;
    println!("ride height: chassis origin {:+.1} mm from design", 1e3 * oy);
    assert!(oy.abs() < 0.005);
    // Ground clearance: lowest body contact point (sump) and the differential housing
    // (axle centre less an 85 mm housing radius, estimate). Owner: about 180 mm.
    let pose = car.chassis_pose();
    let def = &car.frame_model().def;
    let mut low = f64::INFINITY;
    for (n, dy) in &car.params().body.contact.points {
        for s in ["_r", "_l"] {
            let p = car.frame_nodes()[def.index(&format!("{n}{s}"))] + Vector3::new(0.0, *dy, 0.0);
            low = low.min((pose * p).y);
        }
    }
    let diff = 0.5 * (car.wheel_pose(2).translation.vector.y + car.wheel_pose(3).translation.vector.y) - 0.085;
    println!("ground clearance: body {:.0} mm, differential {:.0} mm (owner: about 180)", 1e3 * low, 1e3 * diff);
    assert!((low - 0.18).abs() < 0.015 && (diff - 0.18).abs() < 0.015);
    println!(
        "body: torsional stiffness {:.0} Nm/deg, first elastic modes {:.1?} Hz",
        i.torsional_stiffness,
        &i.elastic_freqs_hz[..4]
    );
    // Yaw dynamic index k²/(ab): about 0.8-1.1 for passenger cars (rule of thumb).
    let a = WB / 2.0 + i.cg.x;
    let b = WB - a;
    let di = i.sprung_inertia[(1, 1)] / i.sprung_mass / (a * b);
    println!("inertia: Ixx {:.0}, Iyy (yaw) {:.0}, Izz (pitch) {:.0} kg m², yaw dynamic index {:.2}", i.sprung_inertia[(0, 0)], i.sprung_inertia[(1, 1)], i.sprung_inertia[(2, 2)], di);
    // Sprung CG height: 0.50-0.58 m (estimate for a small tall hatchback with a driver).
    assert!((0.50..0.58).contains(&i.sprung_cg.y), "{}", i.sprung_cg.y);
    assert!((0.75..1.15).contains(&di));
}

const WB: f64 = workings::WHEELBASE;

#[test]
fn springs_dampers_and_brakes_from_hardware() {
    let car = car();
    let i = car.info().clone();
    let p = car.params().clone();
    let g = 9.81;
    // Front coil from its wire, diameter and active coils; the implied free length from
    // the static force at design and the installed length (spring seat to top mount).
    let k_coil = p.front_coilover.rate;
    let m7_physics::params::Suspension::MacPherson(mp) = &p.front.suspension else { panic!() };
    let top = car.frame_nodes()[car.frame_model().def.index("ST_r")].coords;
    let installed = (mp.spring_seat - top).norm();
    let free = installed + i.spring_preload[1] / k_coil;
    println!(
        "front coil: {:.1} kN/m (secondary source 18.5-21); static force {:.0} N, installed {:.0} mm, free length implied {:.0} mm (secondary source 350 mm)",
        k_coil / 1e3,
        i.spring_preload[1],
        1e3 * installed,
        1e3 * free
    );
    assert!((18.5e3..21.0e3).contains(&k_coil));
    // The ride height the 350 mm spring would give: within 20 mm of design (the model
    // sets its perch to the design ride height; this is a consistency check of the data).
    let off = (workings::COIL_FREE_LENGTH - free) * i.motion_ratio[1];
    println!("  a 350 mm spring would sit the front {:+.0} mm from design ride height (wheel travel)", -1e3 * off);
    assert!(off.abs() < 0.020);
    // Rear leaf from its dimensions and the assumed pack; static bending stress.
    let m7_physics::params::Suspension::LeafAxle(la) = &p.rear.suspension else { panic!() };
    let w_leaf = i.spring_preload[3];
    let l_eff = workings::LEAF_LENGTH - 2.0 / 3.0 * workings::LEAF_CLAMP;
    let stress = 3.0 * w_leaf * l_eff / (2.0 * workings::LEAF_COUNT * workings::LEAF_WIDTH * workings::LEAF_THICKNESS.powi(2));
    println!("rear leaf: {:.1} kN/m (secondary source 22-26), static load {:.0} N, static stress {:.0} MPa", la.leaf_rate / 1e3, w_leaf, stress / 1e6);
    assert!((22.0e3..26.0e3).contains(&la.leaf_rate));
    assert!((400e6..600e6).contains(&stress));
    // Ride frequencies with the tyre in series, and damping ratios (bump / rebound) at
    // the wheel: c MR² / (2 m ω). Rear damper motion ratio from the axle's kinematics.
    let unsprung = [mp.mass, la.mass / 2.0];
    let kt = [p.tyre_front.k_radial, p.tyre_rear.k_radial];
    let base = car.wheel_poses_at([0.0; 4], 0.0).unwrap();
    let up = car.wheel_poses_at([0.0, 0.0, 0.001, 0.001], 0.0).unwrap();
    let dt = car.frame_nodes()[car.frame_model().def.index("DT_r")].coords;
    let moved = |b: &m7_physics::nalgebra::Isometry3<f64>, n: &m7_physics::nalgebra::Isometry3<f64>, x: Vector3<f64>| {
        n.transform_point(&b.inverse_transform_point(&x.into())).coords
    };
    let mr_damper_rear = ((moved(&base[3], &up[3], la.damper_body) - dt).norm() - (la.damper_body - dt).norm()).abs() / 0.001;
    let mr = [i.motion_ratio[1], mr_damper_rear];
    for (axle, name) in ["front", "rear"].iter().enumerate() {
        let co = if axle == 0 { &p.front_coilover } else { &p.rear_coilover };
        let kw = i.wheel_rate[axle];
        let k = kw * kt[axle] / (kw + kt[axle]);
        let m = 0.5 * (i.design_loads[2 * axle] + i.design_loads[2 * axle + 1]) / g - unsprung[axle];
        let w = (k / m).sqrt();
        let zb = co.bump_damping * mr[axle].powi(2) / (2.0 * m * w);
        let zr = co.rebound_damping * mr[axle].powi(2) / (2.0 * m * w);
        println!(
            "{name}: wheel rate {:.1} kN/m, with tyre {:.1} kN/m, corner sprung mass {:.0} kg, ride {:.2} Hz; damper motion ratio {:.3}, damping ratio bump {:.2} rebound {:.2} (mean {:.2})",
            kw / 1e3,
            k / 1e3,
            m,
            w / std::f64::consts::TAU,
            mr[axle],
            zb,
            zr,
            0.5 * (zb + zr)
        );
        // The dampers are the secondary source's estimates; its "0.25-0.30 of critical"
        // matches the bump ratios (rebound is twice that), checked as 0.18-0.35.
        assert!((0.18..0.35).contains(&zb));
    }
    // Strut friction: the bush loads over the side load at the top mount, over travel
    // (stroke from the kinematics: the strut's length change).
    let st = &mp.friction;
    let lower = mp.strut_lower;
    println!("strut friction multiplier (guide + piston bush load over top-mount side load):");
    for k in -4..=3 {
        let s = 0.02 * k as f64;
        let w = car.wheel_poses_at([s, s, 0.0, 0.0], 0.0).unwrap();
        let stroke = (lower - top).norm() - (moved(&base[1], &w[1], lower) - top).norm();
        let a = st.top_to_guide - stroke;
        let b = st.guide_to_piston + stroke;
        let mult = (a + b) / b + a / b;
        println!("  travel {:+4.0} mm: stroke {:+5.1} mm, guide-piston {:.0} mm, multiplier {:.2}", 1e3 * s, 1e3 * stroke, 1e3 * b, mult);
        assert!(mult < 7.0);
    }
    // Brakes from the hardware: line pressure, torques at full pedal, the rear share.
    let (pf, pr) = (p.brakes.front_max, p.brakes.rear_max);
    let share = pr / (pf + pr);
    println!(
        "brakes at {:.0} N pedal: {:.0} bar, front {:.0} Nm, rear {:.0} Nm per wheel, rear share {:.1} % (fixed proportion)",
        workings::brakes::PEDAL_FORCE,
        workings::brakes::line_pressure() / 1e5,
        pf,
        pr,
        100.0 * share
    );
    // Cross-check against the secondary source's estimate at about 0.85 g (front 650-750,
    // rear 300-350 Nm): the torques the tyres can take at 0.85 g with this load transfer.
    let m = i.total_mass;
    let h_cg = i.cg.y;
    let a = 0.85 * g;
    let fz_front = m * g * (WB / 2.0 + i.cg.x) / WB + m * a * h_cg / WB;
    let fz_rear = m * g - fz_front;
    let r = workings::LOADED_RADIUS;
    println!(
        "  at 0.85 g: front {:.0} Nm, rear {:.0} Nm per wheel needed (with the brakes' fixed share: front {:.0}, rear {:.0})",
        0.5 * fz_front * 0.85 * r,
        0.5 * fz_rear * 0.85 * r,
        0.5 * m * a * r * (1.0 - share),
        0.5 * m * a * r * share
    );
    assert!((800.0..1000.0).contains(&pf) && (250.0..380.0).contains(&pr));
}

/// The rear stops are on the leaf's own line over the seats (`UnitLaw::Stops`): the bump
/// rubbers on the body and the droop limit (the dampers' full extension), not on the
/// model's dampers. Their gaps are set so that they are met at the wheel travel where they
/// were met when they sat on the dampers (70 mm of damper compression, 90 mm of extension,
/// assumed figures), so that first contact is unchanged; their laws are unchanged. Rigid
/// frame, both wheels together.
#[test]
fn rear_stops_on_the_leaf_line_met_where_the_damper_stops_were() {
    const OLD_DAMPER_BUMP_GAP: f64 = 0.070;
    const OLD_DAMPER_DROOP_GAP: f64 = 0.090;
    let p = params();
    let car = Car::new(p.clone());
    let m7_physics::params::Suspension::LeafAxle(la) = &p.rear.suspension else { panic!() };
    let nodes = car.frame_nodes();
    let node = |n: &str| nodes[car.frame_model().def.index(n)].coords;
    let (dt, le, ls) = (node("DT_r"), node("LE_r"), node("LS_r"));
    // The stops' top: over the seat on the line between the eye and the shackle hangers
    // (lever ratio along X), 1 m above it (`axle::LEAF_LEVER`).
    let w = (la.seat.x - le.x) / (ls.x - le.x);
    let top = le * (1.0 - w) + ls * w + Vector3::new(0.0, 1.0, 0.0);
    let base = car.wheel_poses_at([0.0; 4], 0.0).unwrap();
    let moved = |s: f64, x: Vector3<f64>| {
        let n = car.wheel_poses_at([0.0, 0.0, s, s], 0.0).unwrap();
        n[3].transform_point(&base[3].inverse_transform_point(&x.into())).coords
    };
    // Compression (positive) of the damper and of the stops' unit at wheel travel `s`.
    let damper = |s: f64| (la.damper_body - dt).norm() - (moved(s, la.damper_body) - dt).norm();
    let stops = |s: f64| (la.seat - top).norm() - (moved(s, la.seat) - top).norm();
    let co = &p.rear_coilover;
    for (dir, gap, now, name) in [(1.0, OLD_DAMPER_BUMP_GAP, co.bump_gap, "bump rubber"), (-1.0, OLD_DAMPER_DROOP_GAP, co.droop_gap, "droop stop")] {
        let (mut lo, mut hi) = (0.0, 0.2);
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            if dir * damper(dir * mid) < gap {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let travel = 0.5 * (lo + hi);
        let seat = dir * stops(dir * travel);
        println!(
            "{name}: met at {:.1} mm of wheel travel when on the damper; the seat has moved {:.1} mm there (gap now {:.1} mm)",
            travel * 1e3,
            seat * 1e3,
            now * 1e3
        );
        assert!((now - seat).abs() < 0.0005, "{name}");
    }
}

#[test]
fn engine_table_matches_the_factory_chart() {
    let e = params().engine;
    println!("rpm   chart daNm  table daNm");
    for (rpm, danm) in workings::CHART_TORQUE_DANM {
        let t = e.wot_torque(rpm) / 10.0;
        println!("{rpm:5.0}  {danm:9.2}  {t:10.2}");
        // Within 0.15 daNm (the chart's reading uncertainty plus the two curves' small
        // disagreement).
        assert!((t - danm).abs() < 0.15);
    }
    println!("rpm   chart kW  table torque × speed kW");
    for (rpm, kw) in workings::CHART_POWER_KW {
        let p = e.wot_torque(rpm) * rpm * RPM_TO_RADS / 1e3;
        println!("{rpm:5.0}  {kw:8.1}  {p:8.2}");
        // Power = torque × speed within 0.6 kW of the power curve.
        assert!((p - kw).abs() < 0.6);
    }
    let (mut pk, mut at) = (0.0, 0.0);
    let mut rpm = 1000.0;
    while rpm <= 6000.0 {
        let p = e.wot_torque(rpm) * rpm * RPM_TO_RADS / 1e3;
        if p > pk {
            (pk, at) = (p, rpm);
        }
        rpm += 10.0;
    }
    println!("peak power {pk:.2} kW ({:.1} CV) at {at:.0} rpm (chart: about 35.5 kW at 5500-5600)", pk / 0.7355);
    assert!((pk - 35.5).abs() < 0.5 && (5400.0..=5700.0).contains(&at));
}

/// 0-100 km/h [s] and top speed [km/h] on a tyre set, printing the gear speeds, and the
/// drag and rolling-resistance forces and powers at the top speed.
fn performance(set: &str) -> (f64, f64) {
    let mut car = car_on(set);
    let mut t100 = None;
    let shifts = drive_flat_out(&mut car, 40.0, 5, |c, t| {
        if t100.is_none() && c.telemetry().speed >= 100.0 / 3.6 {
            t100 = Some(t);
        }
        t100.is_some()
    });
    let t100 = t100.expect("never reached 100 km/h");
    let p = car.params().clone();
    let r = workings::TYRE_RADIUS - 0.010;
    println!("{}: gear  ratio  speed at 6000 rpm (kinematic, r = {r:.3} m)  shift: rpm, km/h", name(set));
    for g in 1..=5 {
        let v = 6000.0 * RPM_TO_RADS / p.driveline.overall_ratio(g).unwrap() * r * 3.6;
        let s = shifts.iter().find(|s| s.0 == g);
        println!("{g}     {:.3}  {v:6.1} km/h  {:?}", p.driveline.ratios[g as usize - 1], s.map(|s| (s.1.round(), (s.2 * 10.0).round() / 10.0)));
        if let Some(&(_, rpm, kmh)) = s {
            // Simulated speed at the shift within 10 % below the kinematic speed at that
            // rpm (the driver holds up to 8 % wheel slip in the low gears).
            let vk = rpm * RPM_TO_RADS / p.driveline.overall_ratio(g).unwrap() * r * 3.6;
            assert!((-0.10..0.02).contains(&(kmh / vk - 1.0)), "gear {g}: {kmh} vs {vk}");
        }
    }
    // Top speed: flat out in 4th and in 5th until steady.
    let mut best: (f64, f64) = (0.0, 0.0);
    for top in [4, 5] {
        let mut c = car_rolling(set, top);
        drive_flat_out(&mut c, 90.0, top, |_, _| false);
        let v = c.telemetry().speed * 3.6;
        println!("  top speed in {top}th: {v:.1} km/h at {:.0} rpm", c.telemetry().rpm);
        if v > best.0 {
            best = (v, c.telemetry().rpm);
        }
    }
    // Resistances at the top speed: aerodynamic drag 0.5 rho CdA v² and rolling
    // resistance f Fz summed over the wheels (lift taken off the weight).
    let v = best.0 / 3.6;
    let q = 0.5 * p.aero.rho * v * v;
    let drag = q * p.aero.cda;
    let fz = car.info().total_mass * p.gravity - q * (p.aero.cla_front + p.aero.cla_rear);
    let rr = 0.5 * fz * (p.tyre_front.rolling_resistance + p.tyre_rear.rolling_resistance);
    println!(
        "  at {:.1} km/h ({:.0} rpm): drag {:.0} N ({:.1} kW), rolling resistance {:.0} N ({:.1} kW, coefficient {:.3}), total {:.1} kW at the wheels",
        best.0,
        best.1,
        drag,
        drag * v / 1e3,
        rr,
        rr * v / 1e3,
        p.tyre_front.rolling_resistance,
        (drag + rr) * v / 1e3
    );
    println!("  0-100 km/h {t100:.1} s, top speed {:.1} km/h (period: 18.1 s, 134-135 km/h)", best.0);
    (t100, best.0)
}

#[test]
fn acceleration_top_speed_and_gears() {
    let (t100, top) = performance(FITTED_TYRES);
    // Period figures (factory M+S tyres): 0-100 km/h ± 12 % (driver, shift timing, test
    // conditions); top speed ± 5 %.
    assert!((t100 / 18.1 - 1.0).abs() < 0.12);
    assert!((top / 134.5 - 1.0).abs() < 0.05);
}

/// The car at 90 km/h in `gear`.
fn car_rolling(set: &str, gear: i32) -> Car {
    let mut car = car_on(set);
    for _ in 1..gear {
        car.step(DT, &Controls { shift_up: true, ..Default::default() });
        for _ in 0..600 {
            car.step(DT, &Controls::default());
        }
    }
    car.set_motion(Vector3::new(25.0, 0.0, 0.0), Vector3::zeros());
    car
}

/// Shortest stop from 100 km/h over constant pedals [m], and its pedal.
fn braking(set: &str) -> (f64, f64) {
    let mut best = (f64::INFINITY, 0.0);
    let mut car = car_on(set);
    for pedal in [0.5, 0.6, 0.7, 0.8, 0.9, 1.0] {
        as_built(&mut car);
        car.shift_neutral();
        car.set_motion(Vector3::new(100.0 / 3.6, 0.0, 0.0), Vector3::zeros());
        let x0 = car.cg_position();
        let mut t = 0.0;
        let mut locked = false;
        while car.telemetry().speed > 0.05 && t < 15.0 {
            car.step(DT, &Controls { brake: pedal, ..Default::default() });
            locked |= car.telemetry().wheels.iter().any(|w| w.spin_speed.abs() < 0.5 && car.telemetry().speed > 3.0);
            t += DT;
        }
        let d = (car.cg_position() - x0).norm();
        println!("{} pedal {pedal:.1}: {d:.1} m in {t:.2} s{}", name(set), if locked { ", wheels locked" } else { "" });
        if d < best.0 {
            best = (d, pedal);
        }
    }
    println!("{}: best stop from 100 km/h {:.1} m at pedal {:.1}", name(set), best.0, best.1);
    best
}

#[test]
fn braking_from_100() {
    // No period figure found: plausibility band 38-55 m (about 0.7-1.0 g mean, no ABS).
    let (d, _) = braking(FITTED_TYRES);
    assert!((38.0..55.0).contains(&d));
}

/// Constant-steer circle with slowly rising speed: (lat g, steer minus Ackermann [rad],
/// roll [rad]) samples, and the highest steady lateral g.
fn constant_steer(set: &str, steer: f64) -> (Vec<(f64, f64, f64)>, f64) {
    constant_steer_with(car_on(set), steer)
}

fn constant_steer_with(mut car: Car, steer: f64) -> (Vec<(f64, f64, f64)>, f64) {
    car.set_motion(Vector3::new(5.0, 0.0, 0.0), Vector3::zeros());
    let mut ie = 0.0;
    let mut out = Vec::new();
    let mut ay_max: f64 = 0.0;
    let mut ay_avg = 0.0;
    let mut t = 0.0;
    let mut last = -1.0;
    while t < 110.0 {
        let tl = *car.telemetry();
        let target = 5.0 + 0.12 * t;
        let e = target - tl.speed;
        ie = (ie + e * DT).clamp(-2.0, 2.0);
        let mut c = Controls { steer, throttle: (0.2 + 0.5 * e + 0.3 * ie).clamp(0.0, 1.0), ..Default::default() };
        if tl.rpm > 5000.0 && car.gear() < 4 && t - last > 1.0 {
            c.shift_up = true;
            last = t;
        }
        car.step(DT, &c);
        t += DT;
        let tl = car.telemetry();
        let r = tl.yaw_rate;
        if t > 3.0 && r.abs() > 1e-3 && (t * 1000.0).round() as i64 % 50 == 0 {
            // Signs taken in the direction of the turn: understeer and roll outwards
            // positive.
            let turn = r.signum();
            let radius = tl.speed / r;
            let ack = WB / radius;
            out.push((tl.lat_g.abs(), turn * (tl.road_wheel_angle - ack), turn * roll_pitch(&car).0));
        }
        ay_avg += (tl.lat_g.abs() - ay_avg) * DT / 1.0;
        ay_max = ay_max.max(ay_avg);
        if car.fault().is_some() {
            break;
        }
    }
    (out, ay_max)
}

fn slope(pts: &[(f64, f64)]) -> f64 {
    let n = pts.len() as f64;
    let (sx, sy) = pts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    let (mx, my) = (sx / n, sy / n);
    let num: f64 = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let den: f64 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
    num / den
}

/// Steering sign: steer +1 (right on the pad) must turn the car right, i.e. a negative
/// yaw rate (Y up) and a path curving to +Z, for both cars.
#[test]
fn steer_right_turns_right() {
    for (name, p) in [("il Camoscio", params()), ("la Scheggia", CarFile::of_the_repository("scheggia").params())] {
        let mut car = Car::new(p);
        car.set_motion(Vector3::new(8.0, 0.0, 0.0), Vector3::zeros());
        let z0 = car.cg_position().z;
        for _ in 0..2000 {
            car.step(DT, &Controls { steer: 0.3, throttle: 0.2, ..Default::default() });
        }
        let dz = car.cg_position().z - z0;
        let r = car.telemetry().yaw_rate;
        println!("{name}: steer +0.3 for 2 s at 8 m/s: yaw rate {r:+.3} rad/s, lateral displacement {dz:+.2} m (+Z is right)");
        assert!(r < -0.05 && dz > 1.0, "{name}");
    }
}

/// Understeer gradient [deg/g], roll [deg/g] and limit lateral acceleration [g] on a
/// tyre set.
fn cornering(set: &str) -> (f64, f64, f64) {
    // Left turn, 0.15 of lock: a radius of about 25 m at low speed.
    let (pts, ay_max) = constant_steer(set, -0.15);
    println!("{}: lat g, steer less Ackermann deg, roll deg:", name(set));
    for p in pts.iter().step_by(200) {
        println!("  {:.3}  {:+.3}  {:+.3}", p.0, p.1.to_degrees(), p.2.to_degrees());
    }
    let lin: Vec<_> = pts.iter().filter(|p| (0.1..0.4).contains(&p.0)).copied().collect();
    let k = slope(&lin.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>()).to_degrees();
    let roll = slope(&lin.iter().map(|p| (p.0, p.2)).collect::<Vec<_>>()).to_degrees();
    println!("{}: understeer gradient {k:.2} deg/g (road wheel, 0.1-0.4 g); roll {roll:.2} deg/g; limit lateral {ay_max:.2} g", name(set));
    (k, roll, ay_max)
}

#[test]
fn steady_state_cornering() {
    let (k, roll, ay_max) = cornering(FITTED_TYRES);
    // No period figures found. These bands are a regression guard around the values the
    // model gives now on the fitted M+S tyres (understeer 0.77, roll 6.1 deg/g, limit 0.74 g),
    // not a validation: a change of the parameters that moves them should be deliberate.
    // No compliance steer is modelled (see docs/design.md), which would add understeer.
    assert!((0.65..0.9).contains(&k), "understeer {k}");
    assert!((5.6..6.6).contains(&roll), "roll {roll}");
    assert!((0.70..0.78).contains(&ay_max), "limit {ay_max}");
}

/// Undamped natural frequency of the body motion excited by a short force pair (front,
/// rear) [Hz], from the zero crossings of its free motion over 4 s.
fn body_frequency(front: f64, rear: f64, pitch: bool) -> f64 {
    let mut p = params();
    for co in [&mut p.front_coilover, &mut p.rear_coilover] {
        co.bump_damping = 0.0;
        co.rebound_damping = 0.0;
    }
    if let m7_physics::params::Suspension::MacPherson(m) = &mut p.front.suspension {
        m.friction.mu = 0.0;
    }
    if let m7_physics::params::Suspension::LeafAxle(l) = &mut p.rear.suspension {
        l.interleaf_friction = 0.0;
    }
    p.tyre_front.c_radial = 0.0;
    p.tyre_rear.c_radial = 0.0;
    let mut car = Car::new(p);
    let rest = car.cg_position().y;
    let mut sig = Vec::new();
    for i in 0..4500 {
        if i < 100 {
            let cg = car.cg_position();
            car.add_external_force(Vector3::new(0.0, front, 0.0), Point3::new(cg.x + 1.0, cg.y, cg.z));
            car.add_external_force(Vector3::new(0.0, rear, 0.0), Point3::new(cg.x - 1.0, cg.y, cg.z));
        }
        car.step(DT, &Controls { brake: 1.0, ..Default::default() });
        if i > 300 {
            sig.push(if pitch { roll_pitch(&car).1 } else { car.cg_position().y - rest });
        }
    }
    let mean = sig.iter().sum::<f64>() / sig.len() as f64;
    let cross: Vec<usize> = (1..sig.len()).filter(|&i| (sig[i - 1] - mean) * (sig[i] - mean) < 0.0).collect();
    let span = (cross[cross.len() - 1] - cross[0]) as f64 * DT;
    (cross.len() - 1) as f64 / (2.0 * span)
}

#[test]
fn bounce_and_pitch_frequencies() {
    let bounce = body_frequency(-2000.0, -2000.0, false);
    let pitch = body_frequency(-2500.0, 2500.0, true);
    let i = car().info().clone();
    println!(
        "bounce {bounce:.2} Hz, pitch {pitch:.2} Hz (undamped); corner ride frequencies front {:.2} rear {:.2} Hz",
        i.ride_freq_hz[0], i.ride_freq_hz[1]
    );
    // No period figures found. Bounce and pitch follow from the derived coil and leaf
    // rates: the leaf, sized for a usual static stress, is stiff for its short length
    // (its static deflection is set by stress and thickness alone, about 60 mm, which is
    // 2.0 Hz), so the rear is higher than the secondary source's "1.3-1.4 Hz". Band
    // 1.2-2.2 Hz.
    assert!((1.2..2.2).contains(&bounce) && (1.0..2.2).contains(&pitch));
}

/// Contact point (chassis frame) of a wheel pose: wheel centre less the radius along the
/// in-plane downward direction.
fn contact(p: &m7_physics::nalgebra::Isometry3<f64>, r: f64) -> Vector3<f64> {
    let axis = p.rotation * Vector3::z();
    let down = -Vector3::y() + axis * axis.y;
    p.translation.vector + down.normalize() * r
}

fn camber_toe(p: &m7_physics::nalgebra::Isometry3<f64>, right: bool) -> (f64, f64) {
    let axis = p.rotation * Vector3::z();
    let fwd = p.rotation * Vector3::x();
    let s = if right { 1.0 } else { -1.0 };
    // Camber negative top in; toe positive in.
    ((s * axis.y).asin().to_degrees() * -1.0, (-s * fwd.z.atan2(fwd.x)).to_degrees())
}

#[test]
fn suspension_kinematic_curves() {
    let car = car();
    let r = workings::TYRE_RADIUS - 0.015;
    let at = |s: [f64; 4]| car.wheel_poses_at(s, 0.0).expect("pose");
    let base = at([0.0; 4]);
    let c0 = contact(&base[1], r);
    println!("front strut (right wheel): travel mm, camber deg, toe-in deg, track change mm, roll centre height mm");
    let mut rc_design = 0.0;
    for k in -3..=3 {
        let s = 0.02 * k as f64;
        let w = at([s, s, 0.0, 0.0])[1];
        let (cam, toe) = camber_toe(&w, true);
        let p = contact(&w, r);
        let h = 1e-4;
        let dp = (contact(&at([s + h, s + h, 0.0, 0.0])[1], r) - contact(&at([s - h, s - h, 0.0, 0.0])[1], r)) / (2.0 * h);
        let rc = p.y + p.z * dp.z / dp.y;
        if k == 0 {
            rc_design = rc;
        }
        println!("  {:+4.0}  {cam:+6.2}  {toe:+6.3}  {:+6.1}  {:6.0}", 1e3 * s, 2e3 * (p.z - c0.z), 1e3 * rc);
    }
    // Strut (estimated geometry): camber change over ±60 mm 2-6 deg, bump steer below
    // 0.5 deg either way, roll centre 0-250 mm at ride height.
    let (c_b, t_b) = camber_toe(&at([0.06, 0.06, 0.0, 0.0])[1], true);
    let (c_d, t_d) = camber_toe(&at([-0.06, -0.06, 0.0, 0.0])[1], true);
    assert!((2.0..6.0).contains(&(c_d - c_b)) && (t_b - 0.05).abs() < 0.5 && (t_d - 0.05).abs() < 0.5, "{c_b} {c_d} {t_b} {t_d}");
    assert!((0.0..0.25).contains(&rc_design), "front roll centre {rc_design}");
    println!("leaf axle: heave mm, camber RL/RR deg, toe-in RL/RR deg, axle fore-aft mm, pinion angle deg; then roll");
    for k in -3..=3 {
        let s = 0.02 * k as f64;
        let w = at([0.0, 0.0, s, s]);
        let (cl, tl) = camber_toe(&w[2], false);
        let (cr, tr) = camber_toe(&w[3], true);
        let dx = w[2].translation.vector.x - base[2].translation.vector.x;
        let fwd = w[2].rotation * Vector3::x();
        println!("  {:+4.0}  {cl:+5.2}/{cr:+5.2}  {tl:+6.3}/{tr:+6.3}  {:+5.1}  {:+5.2}", 1e3 * s, 1e3 * dx, fwd.y.asin().to_degrees());
        // Rigid axle in heave: no camber or toe change.
        assert!(cl.abs() < 1e-6 && cr.abs() < 1e-6 && tl.abs() < 1e-6 && tr.abs() < 1e-6);
    }
    let mut rc0 = 0.0;
    for k in [-2, -1, 1, 2] {
        let d = 0.01 * k as f64;
        let w = at([0.0, 0.0, d, -d]);
        // Rigid axle transform from the left wheel's pose change; roll centre: the point
        // on the centreline with no lateral motion.
        let (b, n) = (base[2], w[2]);
        let rot = n.rotation * b.rotation.inverse();
        let t = n.translation.vector - rot * b.translation.vector;
        let x = b.translation.vector.x;
        let lat = |y: f64| (rot * Vector3::new(x, y, 0.0) + t).z;
        let y_rc = -lat(0.0) / (lat(1.0) - lat(0.0));
        let fwd = rot * Vector3::x();
        let steer = fwd.z.atan2(fwd.x).to_degrees();
        println!("  roll {:+4.0}: axle steer {steer:+6.3} deg, roll centre {:.0} mm", 2e3 * d, 1e3 * y_rc);
        if k == 1 {
            rc0 = y_rc;
        }
    }
    // Full lock: road-wheel angles and the kerb-to-kerb turning circle (outer front
    // wheel's path plus half the tread, 0.115 m wide) against the period 9.7 m. A
    // consistency check only: the rack travel was set from this figure.
    let p = car.params();
    let rack = p.steering.rack_travel * p.steering.rack_per_rad.signum();
    let lock = car.wheel_poses_at([0.0; 4], rack).expect("full lock pose");
    let steer = |w: &m7_physics::nalgebra::Isometry3<f64>| {
        let f = w.rotation * Vector3::x();
        (-f.z.atan2(f.x)).to_degrees()
    };
    let (sl, sr) = (steer(&lock[0]), steer(&lock[1]));
    let outer = sl.abs().min(sr.abs()).to_radians();
    let circle = 2.0 * (WB / outer.sin() + 0.5 * 0.115);
    println!("full lock: road wheels {sl:+.1} / {sr:+.1} deg, turning circle {circle:.2} m (period: 9.7 m)");
    // Within 10 % (rack travel is an estimate; the period figure's definition, kerb or
    // wall, is not stated).
    assert!((circle / 9.7 - 1.0).abs() < 0.10);
    // Leaf axle: roll centre at the eyes' height (360 mm) within 30 mm.
    assert!((rc0 - 0.36).abs() < 0.03, "rear roll centre {rc0}");
}

/// A car with no damping and no friction anywhere it can be switched off (dampers, strut
/// and leaf friction, frame modal damping, aero), in free fall, rigid body: the modal
/// frame leaves out the inertial coupling of elastic and rigid motion (see
/// docs/design.md), so with flex the body's rotation exchanges energy with the modes that
/// is not accounted for (the roadster shows the same).
fn conservative(leaf_friction: f64, strut_mu: f64) -> Car {
    conservative_with(leaf_friction, strut_mu, 0, Vector3::new(0.8, 0.0, 0.5))
}

fn conservative_with(leaf_friction: f64, strut_mu: f64, n_flex: usize, spin: Vector3<f64>) -> Car {
    let mut p = params();
    for co in [&mut p.front_coilover, &mut p.rear_coilover] {
        co.bump_damping = 0.0;
        co.rebound_damping = 0.0;
    }
    if let m7_physics::params::Suspension::MacPherson(m) = &mut p.front.suspension {
        m.friction.mu = strut_mu;
    }
    if let m7_physics::params::Suspension::LeafAxle(l) = &mut p.rear.suspension {
        l.interleaf_friction = leaf_friction;
    }
    p.modal_damping = 0.0;
    p.n_flex = n_flex;
    p.aero.cda = 0.0;
    p.aero.cla_front = 0.0;
    p.aero.cla_rear = 0.0;
    p.start_gear = 0;
    let mut car = Car::new(p);
    // Lift it clear of the ground and give the body a roll and pitch rate so every
    // suspension coordinate moves.
    let pose = car.chassis_pose();
    car.set_pose(pose.translation.vector + Vector3::new(0.0, 30.0, 0.0), pose.rotation);
    car.set_motion(Vector3::zeros(), spin);
    car
}

#[test]
fn energy_is_conserved_without_damping_and_friction_only_dissipates() {
    let e = |c: &Car| c.energy() + c.stored_energy();
    let mut car = conservative(0.0, 0.0);
    let e0 = e(&car);
    let (mut lo, mut hi) = (e0, e0);
    for _ in 0..1500 {
        car.step(DT, &Controls::default());
        let v = e(&car);
        lo = lo.min(v);
        hi = hi.max(v);
    }
    let swing = car.stored_energy();
    println!("no damping: energy {e0:.3} J -> {:.3} J over 1.5 s (range {:.4} J; stored {:.1} J)", e(&car), hi - lo, swing);
    assert_eq!(car.fault(), None);
    // No gain over the closed travel cycles: within 0.25 % of the suspension energy
    // swinging back and forth (RK4 error, mostly from the stiff progressive droop stops
    // the wheels hang on).
    assert!(hi - e0 < 2.5e-3 * swing.max(1.0), "energy gain {}", hi - e0);
    // Leaf and strut friction on: energy never rises (round-off allowance 1 mJ per step)
    // and ends below the conservative run.
    let mut car = conservative(0.08, 0.06);
    let mut prev = e(&car);
    let start = prev;
    for _ in 0..1500 {
        car.step(DT, &Controls::default());
        let v = e(&car);
        assert!(v <= prev + 1e-3, "friction added energy: {prev} -> {v}");
        prev = v;
    }
    println!("with leaf and strut friction: {start:.3} J -> {prev:.3} J");
    assert!(prev < start - 1.0);
    // Flexing body, no damping: printed only. The energy including the modes' is not an
    // invariant of this model: the floating-frame body leaves out the inertial coupling
    // of elastic and rigid motion, and the unsprung assemblies see the pickups' modal
    // positions and velocities but not their modal accelerations, so a conservation
    // check would test those documented simplifications, not the code.
    for spin in [Vector3::zeros(), Vector3::new(0.8, 0.0, 0.5)] {
        let mut car = conservative_with(0.0, 0.0, 6, spin);
        // Release from a frame deflected by the suspension's static loads in free fall.
        let e0 = e(&car);
        let (mut lo, mut hi) = (e0, e0);
        for _ in 0..1500 {
            car.step(DT, &Controls::default());
            let v = e(&car);
            lo = lo.min(v);
            hi = hi.max(v);
        }
        let swing = car.stored_energy();
        println!(
            "flexing body, spin {:.1?} rad/s: energy change {:+.3} J (range {:.3} J; stored {:.1} J)",
            spin.as_slice(),
            e(&car) - e0,
            hi - lo,
            swing
        );
    }
}

/// Full lock, walking pace on dry tarmac in 1st: (mean clutch torque, mean |transfer
/// torque|, mean of the driven axle's tyre spin torque sum) over the last 4 s.
fn tight_circle(lever: bool) -> (f64, f64) {
    let mut car = car();
    car.set_transfer(lever);
    let mut ie = 0.0;
    let (mut clutch, mut wind, mut n) = (0.0, 0.0, 0.0);
    for i in 0..10_000 {
        let tl = *car.telemetry();
        let e = 1.5 - tl.speed;
        ie = (ie + e * DT).clamp(-1.0, 1.0);
        let c = Controls { steer: -1.0, throttle: (0.1 + 0.4 * e + 0.4 * ie).clamp(0.0, 1.0), ..Default::default() };
        car.step(DT, &c);
        if i >= 6000 {
            let tl = car.telemetry();
            clutch += tl.clutch_torque;
            wind += tl.transfer_torque.abs();
            n += 1.0;
        }
    }
    let tl = car.telemetry();
    println!(
        "  lever {}: speed {:.2} m/s, clutch torque {:.1} Nm, |transfer torque| {:.0} Nm, wheel spin FL {:.2} FR {:.2} RL {:.2} RR {:.2} rad/s",
        if lever { "in " } else { "out" },
        tl.speed,
        clutch / n,
        wind / n,
        tl.wheels[0].spin_speed,
        tl.wheels[1].spin_speed,
        tl.wheels[2].spin_speed,
        tl.wheels[3].spin_speed
    );
    (clutch / n, wind / n)
}

#[test]
fn lever_in_on_a_tight_dry_circle_winds_up() {
    println!("full lock at 1.5 m/s on dry tarmac, 1st gear:");
    let (out_c, out_w) = tight_circle(false);
    let (in_c, in_w) = tight_circle(true);
    // Lever in: the front wheels run a larger circle than the rears but the coupling
    // makes the carriers turn together: the transfer winds up and the tyres scrub, so
    // holding the same speed takes more engine torque.
    println!("tractive resistance: clutch torque {out_c:.1} Nm lever out, {in_c:.1} Nm lever in; wind-up {in_w:.0} Nm");
    assert_eq!(out_w, 0.0);
    assert!(in_w > 100.0, "wind-up {in_w}");
    assert!(in_c > 1.3 * out_c, "{in_c} vs {out_c}");
}

/// Plane rising at `grade` along +X, friction scale `mu`.
struct Slope {
    grade: f64,
    mu: f64,
}

impl Terrain for Slope {
    fn height(&self, x: f64, _z: f64) -> f64 {
        self.grade * x
    }
    fn mu_scale(&self, _x: f64, _z: f64) -> f64 {
        self.mu
    }
}

/// From rest on a 20 % slope with friction scale 0.3 (wet grass, packed snow), brakes
/// released and the throttle eased to half over 1.5 s in 1st: distance climbed in 8 s
/// [m] (negative: rolled back) and the wheel spin speeds at the end [rad/s].
fn climb(set: &str, lever: bool) -> (f64, [f64; 4]) {
    let mut car = car_on(set);
    car.set_terrain(Arc::new(Slope { grade: 0.2, mu: 0.3 }));
    car.set_transfer(lever);
    let pose = car.chassis_pose();
    let pitch = UnitQuaternion::from_axis_angle(&Vector3::z_axis(), 0.2f64.atan());
    car.set_pose(pose.translation.vector + Vector3::new(0.0, 0.01, 0.0), pitch * pose.rotation);
    for _ in 0..2000 {
        car.step(DT, &Controls { brake: 1.0, handbrake: 1.0, ..Default::default() });
    }
    let x0 = car.cg_position().x;
    for i in 0..8000 {
        let t = i as f64 * DT;
        car.step(DT, &Controls { throttle: (t / 1.5).min(0.5), ..Default::default() });
    }
    assert_eq!(car.fault(), None);
    let w = car.telemetry().wheels.map(|w| w.spin_speed);
    ((car.cg_position().x - x0) * (1.0 + 0.04f64).sqrt(), w)
}

#[test]
fn low_grip_climb_needs_the_lever_in() {
    let (d_out, w_out) = climb(FITTED_TYRES, false);
    let (d_in, w_in) = climb(FITTED_TYRES, true);
    println!("{}: 20 % slope, friction 0.3, from rest, 8 s, half throttle in 1st:", name(FITTED_TYRES));
    println!("  lever out: {d_out:+.2} m, wheel spin {w_out:.1?} rad/s");
    println!("  lever in:  {d_in:+.2} m, wheel spin {w_in:.1?} rad/s");
    // Lever out: front drive alone cannot hold the car (about 1.6 kN needed up the slope,
    // the open front differential gives twice the lighter front wheel's grip, under
    // 1.2 kN): one front wheel spins and the car rolls back. Lever in: both open
    // differentials each give twice their lighter wheel's grip, enough to climb.
    // The surface scales the tarmac friction law, so the M+S tyres (peak 0.92 against the
    // road set's 1.05 longitudinally) have less grip here than road tyres: with the lever
    // in, the car climbs, slowly, with one rear wheel spinning at half throttle. On real
    // mud or snow the block tread would do better than a road tread; that needs a
    // loose-surface tyre model (see docs/design.md).
    assert!(d_out < -1.0, "lever out");
    assert!(d_in > 1.0, "lever in");
}

/// The alternative road-pattern set, for comparison: the same manoeuvres, with
/// regression-guard bands around its current values (0-100 km/h 17.3 s, top speed
/// 140.8 km/h, 44.2 m from 100 km/h, understeer 0.49 deg/g, limit 0.83 g), not a
/// validation.
#[test]
fn road_tyre_set_for_comparison() {
    let set = ROAD_TYRES;
    let (t100, top) = performance(set);
    let (d, _) = braking(set);
    let (k, roll, ay) = cornering(set);
    let (d_out, _) = climb(set, false);
    let (d_in, _) = climb(set, true);
    println!(
        "{}: 0-100 {t100:.1} s, top {top:.1} km/h, stop {d:.1} m, understeer {k:.2} deg/g, roll {roll:.2} deg/g, limit {ay:.2} g, climb lever out {d_out:+.2} m, in {d_in:+.2} m",
        name(set)
    );
    assert!((136.0..145.0).contains(&top), "top {top}");
    assert!((16.3..18.3).contains(&t100), "0-100 {t100}");
    assert!((40.0..48.0).contains(&d), "stop {d}");
    assert!((0.4..0.6).contains(&k), "understeer {k}");
    assert!((0.79..0.87).contains(&ay), "limit {ay}");
    assert!(d_out < -1.0 && d_in > 3.0, "climb {d_out} {d_in}");
}

/// The shape of both sets' force curves on tarmac, at the car's static loads and at half,
/// nominal and twice the nominal load: the lateral peak where period radials have it
/// (8-12 degrees at the nominal load) and the M+S set's later, the longitudinal peak at
/// 10-15 % slip on the road set, both moving sensibly with load.
#[test]
fn tyre_curves_peak_where_period_radials_do() {
    let loads = car().info().design_loads.clone();
    let (front, rear) = (loads[0], loads[2]);
    let mut peaks = Vec::new();
    for set in [FITTED_TYRES, ROAD_TYRES] {
        let (tf, tr) = tyres(set);
        println!("{}:", name(set));
        println!(
            "  cornering stiffness {:.0} N/deg at the static front load {front:.0} N ({:.3}/deg), {:.0} N/deg at the static rear load {rear:.0} N ({:.3}/deg)",
            tf.cornering_stiffness(front).to_radians(),
            tf.cornering_stiffness(front).to_radians() / front,
            tr.cornering_stiffness(rear).to_radians(),
            tr.cornering_stiffness(rear).to_radians() / rear
        );
        let mut row = Vec::new();
        for r in [0.5, 1.0, 2.0] {
            let fz = r * tf.fz0;
            let (k, a) = tf.peak_slips(fz);
            let peak = tf.steady(fz, 0.0, a, 0.0).fy;
            let side = tf.steady(fz, 0.0, std::f64::consts::FRAC_PI_2, 0.0).fy / peak;
            let peak_x = tf.steady(fz, k, 0.0, 0.0).fx;
            let lock = tf.steady(fz, 1.0, 0.0, 0.0).fx / peak_x;
            println!(
                "  {:.1} x nominal ({fz:.0} N): lateral peak {:.1} deg, mu {:.3}, at 90 deg {:.2} of peak; longitudinal peak {:.1} % slip, mu {:.3}, locked {:.2} of peak",
                r,
                a.to_degrees(),
                peak / fz,
                side,
                100.0 * k,
                peak_x / fz,
                lock
            );
            row.push((a.to_degrees(), k, side, lock));
        }
        // Peak slip angle grows with load (cornering stiffness levels off faster than the
        // peak force); the longitudinal peak stays within a few per cent of slip.
        assert!(row[0].0 < row[1].0 && row[1].0 < row[2].0, "{row:?}");
        assert!(row[2].0 < 1.8 * row[1].0, "{row:?}");
        assert!((row[0].1 - row[2].1).abs() < 0.03, "{row:?}");
        peaks.push(row[1]);
    }
    let (m, r) = (peaks[0], peaks[1]);
    // Road set: lateral peak 8-12 degrees and longitudinal 10-15 % at the nominal load.
    assert!((8.0..12.0).contains(&r.0), "road lateral peak {}", r.0);
    assert!((0.10..0.15).contains(&r.1), "road longitudinal peak {}", r.1);
    // M+S set: later (1.1-1.35 times) and with a gentler fall-off.
    assert!((1.1..1.35).contains(&(m.0 / r.0)), "M+S lateral peak {} vs {}", m.0, r.0);
    assert!((1.1..1.35).contains(&(m.1 / r.1)), "M+S longitudinal peak {} vs {}", m.1, r.1);
    assert!(m.2 > r.2 && m.3 > r.3);
}

/// The M+S set against the road set on tarmac, as its parameters state: lower peak
/// friction, lower slip stiffnesses, a later peak and a gentler fall-off, longer
/// relaxation, more rolling resistance, the same vertical rate.
#[test]
fn mud_and_snow_tyres_differ_from_road_tyres_as_stated() {
    let (m, _) = tyres(FITTED_TYRES);
    let (r, _) = tyres(ROAD_TYRES);
    let fz = m.fz0;
    let (km, am) = m.peak_slips(fz);
    let (kr, ar) = r.peak_slips(fz);
    // Fully sliding against the peak: the lateral force at 90 degrees of slip.
    let slide = |t: &m7_physics::tyre::TyreParams| t.steady(fz, 0.0, 1.5707, 0.0).fy / t.steady(fz, 0.0, t.peak_slips(fz).1, 0.0).fy;
    let sigma = |t: &m7_physics::tyre::TyreParams| (t.cornering_stiffness(fz) / t.carcass_ky, t.slip_stiffness(fz) / t.carcass_kx);
    println!("at {fz:.0} N:            M+S      road");
    println!("  peak mu x / y      {:.2}/{:.2}  {:.2}/{:.2}", m.mu_x(fz), m.mu_y(fz, 0.0), r.mu_x(fz), r.mu_y(fz, 0.0));
    println!("  C_alpha [/rad Fz]  {:.2}     {:.2}", m.cornering_stiffness(fz) / fz, r.cornering_stiffness(fz) / fz);
    println!("  C_kappa [Fz]       {:.2}    {:.2}", m.slip_stiffness(fz) / fz, r.slip_stiffness(fz) / fz);
    println!("  peak slip / angle  {:.3}/{:.1}  {:.3}/{:.1} deg", km, am.to_degrees(), kr, ar.to_degrees());
    println!("  Fy slide / peak    {:.2}     {:.2}", slide(&m), slide(&r));
    println!("  relaxation y/x [m] {:.2}/{:.2}  {:.2}/{:.2}", sigma(&m).0, sigma(&m).1, sigma(&r).0, sigma(&r).1);
    println!("  rolling resistance {:.3}    {:.3}", m.rolling_resistance, r.rolling_resistance);
    assert!(m.mu_y(fz, 0.0) < r.mu_y(fz, 0.0) && m.mu_x(fz) < r.mu_x(fz));
    assert!(m.cornering_stiffness(fz) < r.cornering_stiffness(fz) && m.slip_stiffness(fz) < r.slip_stiffness(fz));
    assert!(am > ar && km > kr);
    assert!(slide(&m) > slide(&r));
    assert!(sigma(&m).0 > sigma(&r).0 && sigma(&m).1 > sigma(&r).1);
    assert!(m.rolling_resistance > r.rolling_resistance);
    assert_eq!(m.k_radial, r.k_radial);
}

#[test]
fn step_cost_against_scheggia() {
    let run = |mut car: Car| {
        let c = Controls { throttle: 0.6, steer: 0.2, ..Default::default() };
        // (20 s timed, and checked for faults, when the cost is asserted; 2 s otherwise.)
        let n = if std::env::var_os("M7_PERF_ASSERT").is_some() { 20_000 } else { 2_000 };
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            car.step(DT, &c);
        }
        assert_eq!(car.fault(), None);
        t0.elapsed().as_secs_f64() / n as f64 * 1e6
    };
    let road = run(Car::new(CarFile::of_the_repository("scheggia").params()));
    let out = run(car());
    let mut c = car();
    c.set_transfer(true);
    let lever_in = run(c);
    let mut p = params();
    p.n_flex = 0;
    let rigid = run(Car::new(p));
    println!("step cost: la Scheggia {road:.1} µs, il Camoscio {out:.1} µs (lever in {lever_in:.1} µs, rigid body {rigid:.1} µs); 1 kHz real time needs < 1000 µs");
    // (A timing: asserted only with M7_PERF_ASSERT set, on an idle machine.)
    assert!(std::env::var_os("M7_PERF_ASSERT").is_none() || out < 200.0);
}

#[test]
fn rough_driving_stays_finite() {
    // 30 s of abusive inputs with the lever in and out: no fault, no NaN.
    let mut car = car();
    for i in 0..30_000 {
        let t = i as f64 * DT;
        if i == 10_000 {
            car.set_transfer(true);
        }
        if i == 20_000 {
            car.set_transfer(false);
        }
        let c = Controls {
            steer: (t * 1.3).sin(),
            throttle: if (t * 0.7).sin() > 0.0 { 1.0 } else { 0.0 },
            brake: if (t * 0.7).sin() < -0.6 { 1.0 } else { 0.0 },
            handbrake: if (t * 0.31).sin() > 0.95 { 1.0 } else { 0.0 },
            shift_up: i % 4000 == 1000 && car.gear() < 3,
            shift_down: i % 4000 == 3000,
            ..Default::default()
        };
        car.step(DT, &c);
    }
    assert_eq!(car.fault(), None);
    assert!(car.state().iter().all(|v| v.is_finite()));
}

/// The file's figures that were worked out from others, worked out again, and the figures of
/// the sheet the tests go by: the file gives the same.
#[test]
fn the_files_figures_follow_from_their_workings() {
    use workings::*;
    let file = file();
    let p = file.params();
    let same = |what: &str, given: f64, worked: f64| {
        println!("{what}: {given} in the file, {worked} worked out");
        assert!((given - worked).abs() <= 1e-12 * worked.abs(), "{what}: {given} in the file, {worked} worked out");
    };
    same("wheelbase", p.wheelbase, WHEELBASE);
    let m7_physics::params::Suspension::MacPherson(mp) = &p.front.suspension else { panic!() };
    let m7_physics::params::Suspension::LeafAxle(la) = &p.rear.suspension else { panic!() };
    same("front wheel centre's height", mp.wheel_centre.y, LOADED_RADIUS);
    // The spring seat on the strut's axis, the coil's installed length below the top mount.
    let (_, (x, y, z)) = file.physics.chassis.nodes.iter().find(|(n, _)| *n == mp.top_node).expect("the top mount");
    let top = Vector3::new(*x, *y, *z);
    let seat = top + (mp.strut_lower - top).normalize() * COIL_INSTALLED;
    for i in 0..3 {
        same("spring seat", mp.spring_seat[i], seat[i]);
    }
    same("front coil", p.front_coilover.rate, springs::coil_rate(COIL_WIRE, COIL_OUTSIDE, COIL_ACTIVE));
    same("rear leaf", la.leaf_rate, springs::leaf_rate(LEAF_LENGTH, LEAF_WIDTH, LEAF_COUNT, LEAF_THICKNESS, LEAF_CLAMP));
    // The car comes on the M+S set. Both sets: one size, one radial rate by the load that
    // deflects the front tyre to its loaded radius, the rear's by the pressures.
    assert_eq!(file.physics.tyres[0].key, FITTED_TYRES);
    assert_eq!(file.physics.tyres.len(), 2);
    let k_front = FRONT_CORNER_LOAD / (TYRE_RADIUS - LOADED_RADIUS);
    for (set, per_degree) in [(FITTED_TYRES, 0.16f64), (ROAD_TYRES, 0.20)] {
        let (front, rear) = tyres(set);
        same("front radial rate", front.k_radial, k_front);
        same("rear radial rate", rear.k_radial, k_front * PRESSURE_REAR / PRESSURE_FRONT);
        for t in [front, rear] {
            same("tyre radius", t.radius, TYRE_RADIUS);
            // ky1 fz0 sin(2 atan(fz / (ky2 fz0))) is `per_degree` of the load at fz0.
            same("ky1", t.ky1, per_degree.to_degrees() / (2.0 * (1.0 / t.ky2).atan()).sin());
        }
    }
    same("front brakes", p.brakes.front_max, brakes::front_torque());
    same("rear brakes", p.brakes.rear_max, brakes::rear_torque());
    same("drag area", p.aero.cda, 0.42 * 1.80);
    // 3.5 turns lock to lock (assumed); arms behind the axle, so negative.
    same("rack per radian", p.steering.rack_per_rad, -2.0 * p.steering.rack_travel / (3.5 * std::f64::consts::TAU));
}

/// What the car's figures were worked out from and the tests need, with where each comes
/// from (the kinds of source are at the head of the car's file).
mod workings {
    /// Wheelbase [m] (sheet).
    pub const WHEELBASE: f64 = 2.170;

    /// Unloaded tyre radius [m], 145/80 R13: (13 x 25.4 + 2 x 0.80 x 145) / 2 mm.
    pub const TYRE_RADIUS: f64 = 0.2811;
    /// Loaded static radius [m] and inflation pressures [bar] (secondary, unverified).
    pub const LOADED_RADIUS: f64 = 0.262;
    pub const PRESSURE_FRONT: f64 = 1.8;
    pub const PRESSURE_REAR: f64 = 2.0;
    /// Mean static front corner load with the driver [N], from the car's masses (the rest
    /// test prints it).
    pub const FRONT_CORNER_LOAD: f64 = 2260.0;

    /// Front coil spring [m] (secondary, unverified): wire, outside diameter, free length,
    /// about 6 active coils.
    pub const COIL_WIRE: f64 = 0.0098;
    pub const COIL_OUTSIDE: f64 = 0.101;
    pub const COIL_FREE_LENGTH: f64 = 0.350;
    pub const COIL_ACTIVE: f64 = 6.0;
    /// Its installed length [m]: the free length less about 98 mm under its static load.
    pub const COIL_INSTALLED: f64 = 0.252;

    /// Rear leaf [m]: 715 mm eye to eye, 70 mm wide (secondary, unverified); two leaves of
    /// 4.5 mm and a 70 mm centre clamp (assumed).
    pub const LEAF_LENGTH: f64 = 0.715;
    pub const LEAF_WIDTH: f64 = 0.070;
    pub const LEAF_COUNT: f64 = 2.0;
    pub const LEAF_THICKNESS: f64 = 0.0045;
    pub const LEAF_CLAMP: f64 = 0.070;

    /// Engine chart points as read off the factory chart (rpm, kW from the power curve, daNm
    /// from the torque curve). Read at the curves' centre lines; the reading uncertainty is
    /// about ±0.3 kW and ±0.1 daNm.
    pub const CHART_POWER_KW: [(f64, f64); 7] =
        [(2200.0, 14.7), (3000.0, 21.2), (4000.0, 29.0), (4500.0, 31.9), (5000.0, 34.2), (5500.0, 35.5), (5700.0, 35.2)];
    pub const CHART_TORQUE_DANM: [(f64, f64); 6] = [(2000.0, 6.3), (3000.0, 6.9), (3500.0, 6.95), (4000.0, 6.9), (5000.0, 6.4), (5700.0, 5.8)];

    /// Brake hardware (secondary, unverified): front solid discs 227 x 10.8 mm with
    /// single-piston floating calipers, 48 mm piston; rear drums 185 x 35 mm. The rest is
    /// assumed and flagged.
    pub mod brakes {
        /// Pedal force at full pedal [N]: a hard stop, unassisted (assumed).
        pub const PEDAL_FORCE: f64 = 500.0;
        /// Pedal lever ratio (assumed).
        const PEDAL_RATIO: f64 = 4.0;
        /// Master cylinder bore [m]: 3/4 in (assumed).
        const MASTER_BORE: f64 = 0.01905;
        /// Front caliper piston [m] (secondary).
        const FRONT_PISTON: f64 = 0.048;
        /// Disc outer radius [m] (227 mm disc) and pad radial height (assumed, 40 mm): the
        /// pad's centre radius is the effective radius.
        const DISC_RADIUS: f64 = 0.1135;
        const PAD_HEIGHT: f64 = 0.040;
        /// Pad and lining friction coefficient (assumed, a usual organic lining).
        const MU_LINING: f64 = 0.38;
        /// Rear wheel cylinder bore [m]: 11/16 in (assumed).
        const WHEEL_CYLINDER: f64 = 0.01746;
        /// Drum radius [m] (185 mm drum).
        const DRUM_RADIUS: f64 = 0.0925;
        /// Brake factor of a leading-trailing shoe drum at mu 0.38 (drum torque over shoe
        /// actuating force times drum radius), about 2.0 (assumed; textbook value).
        const SHOE_FACTOR: f64 = 2.0;

        fn area(d: f64) -> f64 {
            std::f64::consts::PI / 4.0 * d * d
        }
        /// Line pressure at full pedal [Pa] (no booster, one pressure front and rear).
        pub fn line_pressure() -> f64 {
            PEDAL_FORCE * PEDAL_RATIO / area(MASTER_BORE)
        }
        /// Front brake torque per wheel at full pedal [Nm]: two pad faces of a floating
        /// caliper, 2 mu p A r.
        pub fn front_torque() -> f64 {
            2.0 * MU_LINING * line_pressure() * area(FRONT_PISTON) * (DISC_RADIUS - PAD_HEIGHT / 2.0)
        }
        /// Rear brake torque per wheel at full pedal [Nm]: shoe factor x p A x drum radius.
        pub fn rear_torque() -> f64 {
            SHOE_FACTOR * line_pressure() * area(WHEEL_CYLINDER) * DRUM_RADIUS
        }
    }
}
