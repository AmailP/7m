//! The city car (`CarParams::city_car`): rest state, hardware, engine, performance against
//! period figures, the gearbox without synchromesh, handling, suspension kinematics,
//! energy and step cost. Every test prints its numbers (`-- --nocapture`); the
//! tolerances are stated at each check.
//!
//! Period figures (see the car's module header for their sources and how reliable they
//! are): kerb mass 470-520 kg, top speed 95 km/h, 0-80 km/h 28.6 s, turning circle 8.6 m.
//! Where no period figure was found, a check is a plausibility band and says so.

use m7_physics::cars::city_car as cc;
use m7_physics::cars::city_car::TyreSet;
use m7_physics::driveline::ShiftPhase;
use m7_physics::engine::RPM_TO_RADS;
use m7_physics::nalgebra::{Isometry3, Point3, Vector3};
use m7_physics::params::Suspension;
use m7_physics::{Car, CarParams, Controls};

const DT: f64 = 0.001;
const WB: f64 = cc::WHEELBASE;

/// The car as built (radials, the gearbox's shift assist on).
fn car() -> Car {
    Car::new(CarParams::city_car())
}

fn car_on(set: TyreSet) -> Car {
    Car::new(cc::params_with_tyres(set))
}

/// The car with the shift assist off: the lever does exactly what the driver does.
fn car_unassisted() -> Car {
    let mut p = CarParams::city_car();
    p.driveline.crash_box.as_mut().unwrap().assist = false;
    Car::new(p)
}

/// Roll (positive right side down) and pitch (positive nose up) of the body [rad].
fn roll_pitch(car: &Car) -> (f64, f64) {
    let r = car.chassis_pose().rotation;
    let z = r * Vector3::z();
    let x = r * Vector3::x();
    ((-z.y).asin(), x.y.asin())
}

fn idle(car: &Car) -> bool {
    matches!(car.gearbox().phase, ShiftPhase::Engaged)
}

#[test]
fn rest_corner_weights_ride_height_and_clearance() {
    let car = car();
    assert_eq!(car.fault(), None);
    let i = car.info();
    let t = car.telemetry();
    let total: f64 = t.wheels.iter().map(|w| w.fz).sum();
    let front = (t.wheels[0].fz + t.wheels[1].fz) / total;
    let left = (t.wheels[0].fz + t.wheels[2].fz) / total;
    println!("mass: total {:.1} kg (kerb 500 + driver 75), sprung {:.1}, unsprung {:.1}", i.total_mass, i.sprung_mass, i.unsprung_mass);
    // Without the driver (75 kg at x = -0.20 m, z = -0.27 m, see the frame): the kerb
    // distribution.
    let m_k = i.total_mass - cc::DRIVER_MASS;
    let x_k = (i.cg.x * i.total_mass - cc::DRIVER_MASS * -0.20) / m_k;
    let front_kerb = (WB / 2.0 + x_k) / WB;
    println!(
        "CG (whole car): x {:.3} y {:.3} z {:.3} m; sprung CG height {:.3} m; front share {:.1} % with the driver, {:.1} % at kerb; left share {:.1} %",
        i.cg.x,
        i.cg.y,
        i.cg.z,
        i.sprung_cg.y,
        100.0 * front,
        100.0 * front_kerb,
        100.0 * left
    );
    // Mass: kerb plus driver within 1 %.
    assert!((i.total_mass / (cc::KERB_MASS + cc::DRIVER_MASS) - 1.0).abs() < 0.01, "{}", i.total_mass);
    // No published distribution found; it follows from the component masses. Band for
    // a rear-engined car of this layout: 35-42 % front.
    assert!((0.35..0.42).contains(&front) && (0.35..0.42).contains(&front_kerb), "{front} {front_kerb}");
    for (w, name) in ["FL", "FR", "RL", "RR"].iter().enumerate() {
        println!("  {name}: {:.0} N at rest, design {:.0} N, travel {:+.2} mm", t.wheels[w].fz, i.design_loads[w], 1e3 * t.wheels[w].travel);
        // Settles onto the design loads within 1.5 %.
        assert!((t.wheels[w].fz / i.design_loads[w] - 1.0).abs() < 0.015);
    }
    for w in 0..4 {
        let y = car.wheel_pose(w).translation.vector.y;
        println!("  wheel {w}: centre {:.1} mm off the ground, tyre deflection {:.1} mm", 1e3 * y, 1e3 * (cc::TYRE_RADIUS - y));
    }
    let oy = car.chassis_pose().translation.vector.y;
    println!("ride height: chassis origin {:+.1} mm from design", 1e3 * oy);
    assert!(oy.abs() < 0.005);
    // Ground clearance: lowest body contact point against the period 130 mm, ± 20 mm
    // (the geometry is an estimate).
    let pose = car.chassis_pose();
    let def = &car.frame_model().def;
    let mut low = (f64::INFINITY, String::new());
    for (n, dy) in &car.params().body.contact.points {
        for s in ["_r", "_l"] {
            let p = car.frame_nodes()[def.index(&format!("{n}{s}"))] + Vector3::new(0.0, *dy, 0.0);
            if (pose * p).y < low.0 {
                low = ((pose * p).y, n.clone());
            }
        }
    }
    println!("ground clearance: {:.0} mm at {} (period: 130 mm)", 1e3 * low.0, low.1);
    assert!((low.0 - 0.13).abs() < 0.02);
    println!("body: torsional stiffness {:.0} Nm/deg (assumed about 3500), first elastic modes {:.1?} Hz", i.torsional_stiffness, &i.elastic_freqs_hz[..4]);
    assert!((i.torsional_stiffness / 3500.0 - 1.0).abs() < 0.15);
    let a = WB / 2.0 + i.cg.x;
    let b = WB - a;
    let di = i.sprung_inertia[(1, 1)] / i.sprung_mass / (a * b);
    println!(
        "inertia: Ixx {:.0}, Iyy (yaw) {:.0}, Izz (pitch) {:.0} kg m², yaw dynamic index {:.2}",
        i.sprung_inertia[(0, 0)],
        i.sprung_inertia[(1, 1)],
        i.sprung_inertia[(2, 2)],
        di
    );
    // Sprung CG height 0.42-0.52 m (estimate for a small car with a driver, engine low at
    // the back); yaw dynamic index 0.8-1.2 (masses at both ends of a short car).
    assert!((0.42..0.52).contains(&i.sprung_cg.y), "{}", i.sprung_cg.y);
    assert!((0.8..1.2).contains(&di), "{di}");
}

#[test]
fn springs_dampers_and_brakes_from_hardware() {
    let p = CarParams::city_car();
    let i = car().info().clone();
    let Suspension::TransverseLeaf(tl) = &p.front.suspension else { panic!() };
    let a = cc::LOWER_JOINT.z - cc::LEAF_MOUNT;
    // Static stress at the mounts: the eye's static load times the overhang over the
    // pack's section modulus.
    let f_eye = 0.5 * (i.design_loads[0] + i.design_loads[1]) - tl.mass * p.gravity;
    let z_pack = cc::LEAF_COUNT * cc::LEAF_WIDTH * cc::LEAF_THICKNESS.powi(2) / 6.0;
    let stress = f_eye * a / z_pack;
    let roll = tl.leaf_rate + 2.0 * tl.leaf_coupling;
    println!(
        "front leaf: {} x {:.0} x {:.1} mm, overhang {:.0} mm, mounts ±{:.0} mm: heave rate {:.1} kN/m per eye, roll rate {:.1} kN/m ({:.2} x heave), coupling {:.1} kN/m; equivalent pivot {:.1} % of the way out",
        cc::LEAF_COUNT,
        1e3 * cc::LEAF_WIDTH,
        1e3 * cc::LEAF_THICKNESS,
        1e3 * a,
        1e3 * cc::LEAF_MOUNT,
        tl.leaf_rate / 1e3,
        roll / 1e3,
        roll / tl.leaf_rate,
        tl.leaf_coupling / 1e3,
        100.0 * tl.pivot_fraction
    );
    println!("  static load at the eye {f_eye:.0} N: stress at the mounts {:.0} MPa, static deflection {:.0} mm", stress / 1e6, 1e3 * f_eye / tl.leaf_rate);
    // Sized for about 500 MPa static (the module says so): 430-570.
    assert!((430e6..570e6).contains(&stress), "{stress}");
    // Two-point mounting: roll rate between 1 and 3 times the heave rate (pure cantilever
    // 1, a long centre span far more).
    assert!(roll > tl.leaf_rate && roll < 3.0 * tl.leaf_rate);
    let k_coil = p.rear_coilover.rate;
    println!("rear coil: {:.0} mm wire, {:.0} mm outside, {} active coils: {:.1} kN/m", 1e3 * cc::COIL_WIRE, 1e3 * cc::COIL_OUTSIDE, cc::COIL_ACTIVE, k_coil / 1e3);
    assert!((k_coil - cc::coil_rate(cc::COIL_WIRE, cc::COIL_OUTSIDE, cc::COIL_ACTIVE)).abs() < 1e-9);
    println!(
        "motion ratios {:.3?}; wheel rates front {:.1} rear {:.1} kN/m; ride frequencies front {:.2} rear {:.2} Hz",
        i.motion_ratio,
        i.wheel_rate[0] / 1e3,
        i.wheel_rate[1] / 1e3,
        i.ride_freq_hz[0],
        i.ride_freq_hz[1]
    );
    // Ride frequencies: no figure found; 1.2-1.8 Hz (usual for small cars of the
    // period). They follow from the leaf stress and the assumed coil.
    assert!((1.2..1.8).contains(&i.ride_freq_hz[0]) && (1.2..1.8).contains(&i.ride_freq_hz[1]));
    use cc::brake_hw as b;
    println!(
        "brakes: line pressure {:.1} bar at {:.0} N pedal; torque per wheel front {:.0} rear {:.0} Nm (front share {:.1} %)",
        b::line_pressure() / 1e5,
        b::PEDAL_FORCE,
        p.brakes.front_max,
        p.brakes.rear_max,
        100.0 * p.brakes.front_max / (p.brakes.front_max + p.brakes.rear_max)
    );
    // Ideal front share in a 0.8 g stop: static front load plus the transfer.
    let m = i.total_mass;
    let ideal = (i.design_loads[0] + i.design_loads[1] + 0.8 * m * p.gravity * i.cg.y / WB) / (m * p.gravity);
    println!("  ideal front share at 0.8 g {:.1} %", 100.0 * ideal);
    // Line pressure 60-120 bar: the usual range for unassisted drums at a hard stop.
    assert!((60e5..120e5).contains(&b::line_pressure()));
}

#[test]
fn engine_from_published_figures() {
    let e = cc::engine();
    // Net torque at the crank at wide-open throttle (the table's brake torque).
    let wot = |rpm: f64| e.torque(rpm * RPM_TO_RADS, 1.0, 1.0);
    let mut best = (0.0, 0.0);
    let mut tq = (0.0, 0.0);
    println!("rpm  torque Nm  power kW");
    for rpm in (1000..=5500).step_by(250) {
        let t = wot(rpm as f64);
        let pw = t * rpm as f64 * RPM_TO_RADS / 1e3;
        if rpm % 500 == 0 {
            println!("{rpm}  {t:5.1}  {pw:5.2}");
        }
        if pw > best.0 {
            best = (pw, rpm as f64);
        }
        if t > tq.0 {
            tq = (t, rpm as f64);
        }
    }
    println!("peak power {:.2} kW at {:.0} rpm (published 13.24 kW at 4600), peak torque {:.1} Nm at {:.0} (published 31 Nm)", best.0, best.1, tq.0, tq.1);
    println!("cylinders {}, firing every {:?} deg over the cycle", e.cylinders, e.firing_deg);
    // Published peaks within 2 % (power) and 3 % (torque); power peak 4400-4800 rpm.
    assert!((best.0 / cc::PEAK_POWER_KW - 1.0).abs() < 0.02, "{best:?}");
    assert!((4400.0..4800.0).contains(&best.1));
    assert!((tq.0 / cc::PEAK_TORQUE_NM - 1.0).abs() < 0.03, "{tq:?}");
    assert_eq!(e.cylinders, 2);
    assert_eq!(e.firing_deg.len(), 2);
    // Closed throttle at 4600 rpm: the friction and pumping torque as a motoring mean
    // effective pressure, 4 π T / V_d [bar].
    let fric = -e.torque(4600.0 * RPM_TO_RADS, 0.0, 0.0);
    let fmep = 4.0 * std::f64::consts::PI * fric / 499.5e-6 / 1e5;
    println!("closed throttle at 4600 rpm: {fric:.1} Nm, {fmep:.2} bar");
    assert!((1.2..2.5).contains(&fmep));
}

/// Flat out from rest, shifting near 5000 rpm (the assist double-declutches each change).
/// Returns (time to 80 km/h, shift records (gear, rpm, km/h, duration of the change)).
fn drive_flat_out(car: &mut Car, t_end: f64, mut each: impl FnMut(&Car, f64) -> bool) -> Vec<(i32, f64, f64, f64)> {
    let mut shifts = Vec::new();
    let mut thr: f64 = 1.0;
    let mut t = 0.0;
    let mut pending: Option<(i32, f64, f64, f64)> = None;
    while t < t_end {
        let tl = *car.telemetry();
        let k = [2, 3].iter().map(|&w| tl.wheels[w].kappa).fold(f64::MIN, f64::max);
        thr = (thr + 0.04 * (0.08 - k)).clamp(0.05, 1.0);
        let mut c = Controls { throttle: thr, ..Default::default() };
        if tl.rpm > 5000.0 && car.gear() >= 1 && car.gear() < 4 && idle(car) && pending.is_none() {
            c.shift_up = true;
            pending = Some((car.gear(), tl.rpm, tl.speed * 3.6, t));
        }
        car.step(DT, &c);
        t += DT;
        if let Some(s) = pending {
            if car.gear() == s.0 + 1 {
                shifts.push((s.0, s.1, s.2, t - s.3));
                pending = None;
            }
        }
        if each(car, t) {
            break;
        }
    }
    shifts
}

fn performance(set: TyreSet) -> (f64, f64) {
    let mut car = car_on(set);
    let mut t80 = None;
    let mut t50 = None;
    let shifts = drive_flat_out(&mut car, 60.0, |c, t| {
        let v = c.telemetry().speed * 3.6;
        if t50.is_none() && v >= 80.47 {
            t50 = Some(t);
        }
        if t80.is_none() && v >= 80.0 {
            t80 = Some(t);
        }
        t80.is_some() && t50.is_some()
    });
    let t80 = t80.expect("never reached 80 km/h");
    let p = car.params().clone();
    let r = cc::TYRE_RADIUS - 0.012;
    println!("{}: gear  ratio  km/h at 5000 rpm (kinematic, r = {r:.3} m)  change: rpm, km/h, time to engage", set.name());
    for g in 1..=4 {
        let v = 5000.0 * RPM_TO_RADS / p.driveline.overall_ratio(g).unwrap() * r * 3.6;
        let s = shifts.iter().find(|s| s.0 == g);
        println!("{g}     {:.3}  {v:6.1}  {:?}", p.driveline.ratios[g as usize - 1], s.map(|s| (s.1.round(), (s.2 * 10.0).round() / 10.0, (s.3 * 100.0).round() / 100.0)));
    }
    // Top speed: flat out in 3rd and 4th until steady.
    let mut best: (f64, f64, i32) = (0.0, 0.0, 0);
    for top in [3, 4] {
        let mut c = car_on(set);
        for _ in 1..top {
            // Up through the gears at standstill (dogs match with the car at rest).
            c.step(DT, &Controls { clutch: 1.0, shift_up: true, ..Default::default() });
            for _ in 0..3000 {
                c.step(DT, &Controls { clutch: 1.0, ..Default::default() });
            }
        }
        assert_eq!(c.gear(), top);
        c.set_motion(Vector3::new(20.0, 0.0, 0.0), Vector3::zeros());
        for _ in 0..150_000 {
            c.step(DT, &Controls { throttle: 1.0, ..Default::default() });
        }
        let v = c.telemetry().speed * 3.6;
        println!("  top speed in {top}: {v:.1} km/h at {:.0} rpm", c.telemetry().rpm);
        if v > best.0 {
            best = (v, c.telemetry().rpm, top);
        }
    }
    let v = best.0 / 3.6;
    let q = 0.5 * p.aero.rho * v * v;
    let drag = q * p.aero.cda;
    let fz = car.info().total_mass * p.gravity - q * (p.aero.cla_front + p.aero.cla_rear);
    let rr = 0.5 * fz * (p.tyre_front.rolling_resistance + p.tyre_rear.rolling_resistance);
    println!(
        "  at {:.1} km/h ({:.0} rpm): drag {:.0} N ({:.2} kW), rolling resistance {:.0} N ({:.2} kW), total {:.2} kW at the wheels",
        best.0,
        best.1,
        drag,
        drag * v / 1e3,
        rr,
        rr * v / 1e3,
        (drag + rr) * v / 1e3
    );
    println!(
        "  0-80 km/h {t80:.1} s, 0-50 mph {:.1} s, top speed {:.1} km/h (period: 28.6 s, 31 s, 95 km/h)",
        t50.unwrap_or(f64::NAN),
        best.0
    );
    for s in &shifts {
        // An assisted change takes 0.6-2.5 s from the lever to the dogs in mesh.
        assert!((0.6..2.5).contains(&s.3), "{s:?}");
    }
    (t80, best.0)
}

#[test]
fn acceleration_top_speed_and_gears() {
    let (t80, top) = performance(cc::FITTED_TYRES);
    // 0-80 km/h: the period figure is of unclear origin; within 15 % (driver, the slow
    // changes of a box without synchromesh, test conditions).
    assert!((t80 / 28.6 - 1.0).abs() < 0.15, "{t80}");
    // Top speed: NOT matched. The model reaches about 110 km/h against the period 95.
    // The gearing puts 95 km/h at the power peak (4650 rpm in 4th), which says the real
    // car needed about 450 N to go at 95 km/h (13.2 kW × 0.90 / 26.4 m/s); the model's
    // drag (published Cd 0.38 × estimated 1.30 m²) and rolling resistance come to about
    // 280 N there. The missing ~170 N is not supplied by a fudge factor; candidates are a
    // higher real Cd (the published figure is a secondary one, for the earlier car),
    // cooling-air drag through the engine bay (not modelled), higher rolling resistance
    // at speed and higher transmission losses. Regression band 100-115 km/h, not a
    // validation; the printout gives the force balance.
    assert!((100.0..115.0).contains(&top), "{top}");
}

/// Shortest stop from 80 km/h over constant pedals [m], and its pedal.
fn braking(set: TyreSet) -> (f64, f64) {
    let mut best = (f64::INFINITY, 0.0);
    for pedal in [0.5, 0.6, 0.7, 0.8, 0.9, 1.0] {
        let mut car = car_on(set);
        car.shift_neutral();
        car.set_motion(Vector3::new(80.0 / 3.6, 0.0, 0.0), Vector3::zeros());
        let x0 = car.cg_position();
        let mut t = 0.0;
        let mut locked = Vec::new();
        while car.telemetry().speed > 0.05 && t < 15.0 {
            car.step(DT, &Controls { brake: pedal, ..Default::default() });
            for (w, wt) in car.telemetry().wheels.iter().enumerate() {
                if wt.spin_speed.abs() < 0.5 && car.telemetry().speed > 3.0 && !locked.contains(&w) {
                    locked.push(w);
                }
            }
            t += DT;
        }
        let d = (car.cg_position() - x0).norm();
        println!("{} pedal {pedal:.1}: {d:.1} m in {t:.2} s{}", set.name(), if locked.is_empty() { String::new() } else { format!(", locked {locked:?}") });
        if d < best.0 {
            best = (d, pedal);
        }
    }
    println!("{}: best stop from 80 km/h {:.1} m at pedal {:.1} (mean {:.2} g)", set.name(), best.0, best.1, (80.0f64 / 3.6).powi(2) / (2.0 * best.0 * 9.81));
    best
}

#[test]
fn braking_from_80() {
    // No period figure found: plausibility band 25-42 m (about 0.6-1.0 g mean, drums,
    // no servo, no ABS).
    let (d, _) = braking(cc::FITTED_TYRES);
    assert!((25.0..42.0).contains(&d), "{d}");
}

/// Constant-steer circle with slowly rising speed: (lat g, steer minus Ackermann [rad],
/// roll [rad], rear body height change [m]) samples, and the highest steady lateral g.
fn constant_steer(mut car: Car, steer: f64) -> (Vec<(f64, f64, f64, f64)>, f64) {
    car.set_motion(Vector3::new(4.0, 0.0, 0.0), Vector3::zeros());
    let rear0 = rear_height(&car);
    let mut ie = 0.0;
    let mut out = Vec::new();
    let mut ay_max: f64 = 0.0;
    let mut ay_avg = 0.0;
    let mut t = 0.0;
    while t < 140.0 {
        let tl = *car.telemetry();
        let target = 4.0 + 0.10 * t;
        let e = target - tl.speed;
        ie = (ie + e * DT).clamp(-2.0, 2.0);
        let mut c = Controls { steer, throttle: (0.2 + 0.5 * e + 0.3 * ie).clamp(0.0, 1.0), ..Default::default() };
        if tl.rpm > 4600.0 && car.gear() < 3 && idle(&car) {
            c.shift_up = true;
        }
        car.step(DT, &c);
        t += DT;
        let tl = car.telemetry();
        let r = tl.yaw_rate;
        if t > 3.0 && r.abs() > 1e-3 && idle(&car) && (t * 1000.0).round() as i64 % 50 == 0 {
            let turn = r.signum();
            let radius = tl.speed / r;
            let ack = WB / radius;
            out.push((tl.lat_g.abs(), turn * (tl.road_wheel_angle - ack), turn * roll_pitch(&car).0, rear_height(&car) - rear0));
        }
        ay_avg += (tl.lat_g.abs() - ay_avg) * DT / 1.0;
        ay_max = ay_max.max(ay_avg);
        if car.fault().is_some() {
            break;
        }
    }
    (out, ay_max)
}

/// Height of the body above the ground at the rear axle (mean of both sides) [m].
fn rear_height(car: &Car) -> f64 {
    let pose = car.chassis_pose();
    let l = pose * Point3::new(-WB / 2.0, 0.3, -0.5);
    let r = pose * Point3::new(-WB / 2.0, 0.3, 0.5);
    0.5 * (l.y + r.y)
}

fn slope(pts: &[(f64, f64)]) -> f64 {
    let n = pts.len() as f64;
    let (sx, sy) = pts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    let (mx, my) = (sx / n, sy / n);
    let num: f64 = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let den: f64 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
    num / den
}

/// Understeer gradient [deg/g], roll [deg/g], limit lateral acceleration [g] and the
/// rear body's rise per g [mm/g] on a tyre set.
fn cornering(set: TyreSet) -> (f64, f64, f64, f64) {
    // Left turn, 0.2 of lock: a radius of about 20 m at low speed.
    let (pts, ay_max) = constant_steer(car_on(set), -0.2);
    println!("{}: lat g, steer less Ackermann deg, roll deg, rear body height mm:", set.name());
    for p in pts.iter().step_by(150) {
        println!("  {:.3}  {:+.3}  {:+.3}  {:+.1}", p.0, p.1.to_degrees(), p.2.to_degrees(), 1e3 * p.3);
    }
    let lin: Vec<_> = pts.iter().filter(|p| (0.1..0.4).contains(&p.0)).copied().collect();
    let k = slope(&lin.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>()).to_degrees();
    let roll = slope(&lin.iter().map(|p| (p.0, p.2)).collect::<Vec<_>>()).to_degrees();
    let jack = 1e3 * slope(&lin.iter().map(|p| (p.0, p.3)).collect::<Vec<_>>());
    println!(
        "{}: understeer gradient {k:.2} deg/g (road wheel, 0.1-0.4 g); roll {roll:.2} deg/g; rear body rise {jack:+.1} mm/g; limit lateral {ay_max:.2} g",
        set.name()
    );
    (k, roll, ay_max, jack)
}

#[test]
fn steady_state_cornering() {
    let (k, roll, ay_max, jack) = cornering(cc::FITTED_TYRES);
    // No period figures found. Regression bands around what the model gives now
    // (understeer -0.16 deg/g: nearly neutral, slightly oversteering below 0.4 g, the
    // front saturating first at the limit; roll 8.3 deg/g; limit 0.94 g; rear body
    // rising 9 mm/g), not a validation. The limit is probably high: the radial's peak
    // friction is the hatchback's period radial's, which at this car's light wheel loads
    // gives 1.0-1.1 through the load sensitivity, and no skidpad figure was found.
    assert!((-0.5..0.2).contains(&k), "understeer {k}");
    assert!((7.5..9.0).contains(&roll), "roll {roll}");
    assert!((0.88..0.98).contains(&ay_max), "limit {ay_max}");
    assert!(jack > 3.0, "the rear should rise in a corner (jacking), {jack}");
}

#[test]
fn cross_ply_tyres_for_comparison() {
    let (k, roll, ay, jack) = cornering(TyreSet::CrossPly);
    let (d, _) = braking(TyreSet::CrossPly);
    println!("{}: understeer {k:.2} deg/g, roll {roll:.2} deg/g, limit {ay:.2} g, rear rise {jack:+.1} mm/g, stop from 80 {d:.1} m", TyreSet::CrossPly.name());
    let (_, _, ay_r, _) = cornering(TyreSet::Radial);
    // Lower grip on the cross-plies (they say so).
    assert!(ay < ay_r);
}

/// Lift-off in a steady corner: at about 0.5 g on a 25 m circle, the throttle is shut
/// for 2 s with the steering held. Prints the yaw rate and path against the steady
/// state.
#[test]
fn lift_off_in_a_corner() {
    let mut car = car();
    car.set_motion(Vector3::new(6.0, 0.0, 0.0), Vector3::zeros());
    let steer = -0.16;
    let mut ie = 0.0;
    let mut t = 0.0;
    // Hold 11 m/s (about 0.5 g on this circle) in 3rd or 2nd.
    while t < 40.0 {
        let tl = *car.telemetry();
        let e = 11.0 - tl.speed;
        ie = (ie + e * DT).clamp(-2.0, 2.0);
        let mut c = Controls { steer, throttle: (0.2 + 0.5 * e + 0.3 * ie).clamp(0.0, 1.0), ..Default::default() };
        if tl.rpm > 4000.0 && car.gear() < 3 && idle(&car) {
            c.shift_up = true;
        }
        car.step(DT, &c);
        t += DT;
    }
    let tl = *car.telemetry();
    let (r0, ay0, v0) = (tl.yaw_rate, tl.lat_g, tl.speed);
    let (thr0, gear) = ((0.2 + 0.5 * (11.0 - v0) + 0.3 * ie).clamp(0.0, 1.0), car.gear());
    println!("steady: {:.2} m/s in {gear}, lateral {:.3} g, yaw rate {:+.3} rad/s, radius {:.1} m, throttle {thr0:.2}", v0, ay0, r0, v0 / r0.abs());
    let mut peak: f64 = 0.0;
    let mut out = Vec::new();
    for i in 0..2000 {
        car.step(DT, &Controls { steer, ..Default::default() });
        let tl = car.telemetry();
        // Path curvature against the steady circle's.
        let ratio = (tl.yaw_rate / tl.speed) / (r0 / v0);
        peak = peak.max(ratio);
        if i % 250 == 249 {
            out.push(((i + 1) as f64 * DT, tl.speed, tl.lat_g, tl.yaw_rate, ratio));
        }
    }
    println!("after lift-off: t s, speed m/s, lat g, yaw rate rad/s, curvature / steady curvature");
    for o in &out {
        println!("  {:.2}  {:.2}  {:.3}  {:+.3}  {:.3}", o.0, o.1, o.2, o.3, o.4);
    }
    println!("peak curvature ratio {peak:.3} (above 1: the car tightens its line)");
    assert_eq!(car.fault(), None);
    // The car must stay on a sane path (not spin) in this mild case: curvature within
    // a factor 2 of the steady circle's.
    assert!(peak < 2.0);
}

/// Steering sign: steer +1 (right on the pad) must turn the car right, i.e. a negative
/// yaw rate (Y up) and a path curving to +Z.
#[test]
fn steer_right_turns_right() {
    let mut car = car();
    car.set_motion(Vector3::new(8.0, 0.0, 0.0), Vector3::zeros());
    let z0 = car.cg_position().z;
    for _ in 0..2000 {
        car.step(DT, &Controls { steer: 0.3, throttle: 0.3, ..Default::default() });
    }
    let dz = car.cg_position().z - z0;
    let r = car.telemetry().yaw_rate;
    println!("city car: steer +0.3 for 2 s at 8 m/s: yaw rate {r:+.3} rad/s, lateral displacement {dz:+.2} m (+Z is right)");
    assert!(r < -0.05 && dz > 1.0);
}

/// Undamped natural frequency of the body motion excited by a short force pair (front,
/// rear) [Hz], from the zero crossings of its free motion over 4 s.
fn body_frequency(front: f64, rear: f64, pitch: bool) -> f64 {
    let mut p = CarParams::city_car();
    for co in [&mut p.front_coilover, &mut p.rear_coilover] {
        co.bump_damping = 0.0;
        co.rebound_damping = 0.0;
    }
    if let Suspension::TransverseLeaf(l) = &mut p.front.suspension {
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
            car.add_external_force(Vector3::new(0.0, front, 0.0), Point3::new(cg.x + 0.9, cg.y, cg.z));
            car.add_external_force(Vector3::new(0.0, rear, 0.0), Point3::new(cg.x - 0.9, cg.y, cg.z));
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
    let bounce = body_frequency(-1500.0, -1500.0, false);
    let pitch = body_frequency(-1500.0, 1500.0, true);
    let i = car().info().clone();
    println!("bounce {bounce:.2} Hz, pitch {pitch:.2} Hz (undamped); corner ride frequencies front {:.2} rear {:.2} Hz", i.ride_freq_hz[0], i.ride_freq_hz[1]);
    // No period figures found: 1.0-2.0 Hz.
    assert!((1.0..2.0).contains(&bounce) && (1.0..2.0).contains(&pitch));
}

fn contact(p: &Isometry3<f64>, r: f64) -> Vector3<f64> {
    let axis = p.rotation * Vector3::z();
    let down = -Vector3::y() + axis * axis.y;
    p.translation.vector + down.normalize() * r
}

fn camber_toe(p: &Isometry3<f64>, right: bool) -> (f64, f64) {
    let axis = p.rotation * Vector3::z();
    let fwd = p.rotation * Vector3::x();
    let s = if right { 1.0 } else { -1.0 };
    // Camber negative top in; toe positive in.
    ((s * axis.y).asin().to_degrees() * -1.0, (-s * fwd.z.atan2(fwd.x)).to_degrees())
}

/// Camber, toe, track change and roll centre of the right wheel of an axle over heave
/// travel (both wheels together): rows (travel, camber, toe, half-track change, roll
/// centre height, jacking coefficient dz/dy of the contact point).
fn heave_curve(car: &Car, axle: usize) -> Vec<(f64, f64, f64, f64, f64, f64)> {
    let r = cc::TYRE_RADIUS - 0.016;
    let w = 2 * axle + 1;
    let at = |s: f64| {
        let mut v = [0.0; 4];
        v[2 * axle] = s;
        v[w] = s;
        car.wheel_poses_at(v, 0.0).expect("pose")[w]
    };
    let c0 = contact(&at(0.0), r);
    let mut rows = Vec::new();
    for k in -4..=4 {
        let s = 0.015 * k as f64;
        let p = at(s);
        let (cam, toe) = camber_toe(&p, true);
        let c = contact(&p, r);
        let h = 1e-4;
        let dp = (contact(&at(s + h), r) - contact(&at(s - h), r)) / (2.0 * h);
        // Roll centre: where the line through the contact point square to its path meets
        // the centreline.
        let rc = c.y + c.z * dp.z / dp.y;
        rows.push((s, cam, toe, c.z - c0.z, rc, dp.z / dp.y));
    }
    rows
}

#[test]
fn suspension_kinematic_curves() {
    let car = car();
    for (axle, name) in [(0, "front transverse leaf"), (1, "rear semi-trailing arm")] {
        println!("{name} (right wheel, both wheels together): travel mm, camber deg, toe-in deg, half-track change mm, roll centre mm, contact dz/dy");
        let rows = heave_curve(&car, axle);
        for r in &rows {
            println!("  {:+4.0}  {:+6.2}  {:+6.3}  {:+6.1}  {:6.0}  {:+.3}", 1e3 * r.0, r.1, r.2, 1e3 * r.3, 1e3 * r.4, r.5);
        }
        let mid = rows[4];
        let (b, d) = (rows[8], rows[0]);
        let gain = (b.1 - d.1) / (1e3 * (b.0 - d.0));
        println!("  camber gain {gain:+.4} deg/mm, toe change over ±60 mm {:+.3} / {:+.3} deg, roll centre at ride height {:.0} mm", b.2 - mid.2, d.2 - mid.2, 1e3 * mid.4);
        if axle == 0 {
            // Short upper wishbone over a long leaf: negative camber in bump (gain 0.01-0.06
            // deg/mm); bump steer below 0.5 deg over ±60 mm; roll centre 0-150 mm.
            assert!((-0.06..-0.01).contains(&gain), "front gain {gain}");
            assert!((b.2 - mid.2).abs() < 0.5 && (d.2 - mid.2).abs() < 0.5);
            assert!((0.0..0.15).contains(&mid.4), "front roll centre {}", mid.4);
        } else {
            // Semi-trailing arm swept 25 deg, its axis level: the wheel turns about the
            // axis, so camber changes with travel by the axis' transverse component over
            // the wheel's distance from it (0.03-0.10 deg/mm, negative in bump) and toe
            // by its fore-aft component, to second order: towards toe-out both ways, below
            // 0.6 deg over ±60 mm. Roll centre 80-250 mm.
            assert!((-0.10..-0.03).contains(&gain), "rear gain {gain}");
            assert!((b.2 - mid.2).abs() < 0.6 && (d.2 - mid.2).abs() < 0.6);
            assert!((0.08..0.25).contains(&mid.4), "rear roll centre {}", mid.4);
        }
    }
    // Rear jacking from geometry: a side force F towards the car's centre at a contact
    // patch pushes the body up by F dz/dy (the slope of the contact point's path, the
    // swing arm's angle); the inner wheel's (pointing outwards) pulls it down by its
    // own. Net lift in a turn: outer minus inner. Equal side forces at ride height
    // cancel; the lift grows with the load transfer and with the slopes' change in
    // roll (outer wheel in bump, inner in droop). Upper bound: all of the axle's side
    // force on the outer wheel.
    let rows = heave_curve(&car, 1);
    let jc = rows[4].5;
    let i = car.info();
    let rear = i.design_loads[2] + i.design_loads[3];
    println!(
        "rear jacking: contact dz/dy {jc:+.3} at ride height ({:+.3} at 30 mm bump, {:+.3} at 30 mm droop); at 1 g on the rear axle's load, all on the outer wheel: {:.0} N of lift",
        rows[6].5,
        rows[2].5,
        jc * rear
    );
    assert!((0.15..0.45).contains(&jc));

    // Full lock: road-wheel angles and the kerb-to-kerb turning circle (outer front
    // wheel's path plus half the tread, 0.10 m) against the period 8.6 m. A consistency
    // check: the steering travel was set from this figure.
    let p = car.params();
    let rack = p.steering.rack_travel * p.steering.rack_per_rad.signum();
    let lock = car.wheel_poses_at([0.0; 4], rack).expect("full lock pose");
    let steer = |w: &Isometry3<f64>| {
        let f = w.rotation * Vector3::x();
        (-f.z.atan2(f.x)).to_degrees()
    };
    let (sl, sr) = (steer(&lock[0]), steer(&lock[1]));
    let outer = sl.abs().min(sr.abs()).to_radians();
    let circle = 2.0 * (WB / outer.sin() + 0.5 * 0.10);
    let turns = 2.0 * p.steering.rack_travel / p.steering.rack_per_rad.abs() / std::f64::consts::TAU;
    println!("full lock (right): road wheels {sl:+.1} / {sr:+.1} deg, turning circle {circle:.2} m (period: 8.6 m), {turns:.2} turns lock to lock");
    // Within 5 %.
    assert!((circle / cc::TURNING_CIRCLE - 1.0).abs() < 0.05);
}

/// A car with no damping and no friction anywhere it can be switched off, in free fall,
/// rigid body (see the hatchback's test for why the flexing body is not checked).
fn conservative(friction: f64) -> Car {
    let mut p = CarParams::city_car();
    for co in [&mut p.front_coilover, &mut p.rear_coilover] {
        co.bump_damping = 0.0;
        co.rebound_damping = 0.0;
    }
    if let Suspension::TransverseLeaf(l) = &mut p.front.suspension {
        l.interleaf_friction = friction;
    }
    p.modal_damping = 0.0;
    p.n_flex = 0;
    p.aero.cda = 0.0;
    p.aero.cla_front = 0.0;
    p.aero.cla_rear = 0.0;
    p.start_gear = 0;
    let mut car = Car::new(p);
    let pose = car.chassis_pose();
    car.set_pose(pose.translation.vector + Vector3::new(0.0, 30.0, 0.0), pose.rotation);
    car.set_motion(Vector3::zeros(), Vector3::new(0.8, 0.0, 0.5));
    car
}

#[test]
fn energy_is_conserved_without_damping_and_friction_only_dissipates() {
    let e = |c: &Car| c.energy() + c.stored_energy();
    let mut car = conservative(0.0);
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
    // No gain within 0.25 % of the suspension energy swinging back and forth.
    assert!(hi - e0 < 2.5e-3 * swing.max(1.0), "energy gain {}", hi - e0);
    // Inter-leaf friction on: the energy never rises above the start by more than the
    // conservative run's integration error did, and ends well below it. (A step-by-step
    // check as in the hatchback's test is finer than this car's RK4 error, which the
    // front leaf's friction alone does not outweigh at every step.)
    let err = hi - e0;
    let mut car = conservative(0.06);
    let start = e(&car);
    let mut top = start;
    for _ in 0..1500 {
        car.step(DT, &Controls::default());
        top = top.max(e(&car));
    }
    let end = e(&car);
    println!("with inter-leaf friction: {start:.3} J -> {end:.3} J (highest {:+.4} J above the start; conservative run's error {err:.4} J)", top - start);
    assert!(top - start <= err + 1e-3);
    assert!(end < start - 0.5);
}

// ---- Gearbox without synchromesh ---------------------------------------------------

/// Unassisted, matched: at a standstill with the clutch pressed (the input shaft has
/// stopped), first gear goes straight in.
#[test]
fn crash_box_engages_when_the_dogs_match() {
    let mut car = car_unassisted();
    // Neutral, clutch pressed, wait for the input side to stop.
    car.step(DT, &Controls { clutch: 1.0, shift_down: true, ..Default::default() });
    assert_eq!(car.gear(), 0);
    let mut t = 0.0;
    while car.gearbox().input_omega > 0.1 && t < 10.0 {
        car.step(DT, &Controls { clutch: 1.0, brake: 1.0, ..Default::default() });
        t += DT;
    }
    println!("clutch pressed in neutral: input shaft stopped after {t:.2} s");
    car.step(DT, &Controls { clutch: 1.0, brake: 1.0, shift_up: true, ..Default::default() });
    let mut n = 0;
    while car.gear() != 1 && n < 1000 {
        car.step(DT, &Controls { clutch: 1.0, brake: 1.0, ..Default::default() });
        n += 1;
    }
    println!("first selected at rest: in mesh after {} ms, grind {:.2} Nm", n + 1, car.telemetry().grind_torque);
    assert_eq!(car.gear(), 1);
    assert!(n < 5);
    assert_eq!(car.gearbox().refusals, 0);
}

/// The car at speed `v` in `gear`, unassisted (got there at rest, clutch pressed).
fn rolling_unassisted(gear: i32, v: f64) -> Car {
    let mut car = car_unassisted();
    for _ in 1..gear {
        car.step(DT, &Controls { clutch: 1.0, shift_up: true, ..Default::default() });
        for _ in 0..1500 {
            car.step(DT, &Controls { clutch: 1.0, ..Default::default() });
        }
    }
    assert_eq!(car.gear(), gear);
    car.set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
    for _ in 0..200 {
        car.step(DT, &Controls { throttle: 0.3, ..Default::default() });
    }
    car
}

/// Unassisted, mismatched: a downshift 3 -> 2 at 50 km/h without a blip (clutch pressed,
/// throttle shut): the dogs clash and grind, and the lever comes back to neutral.
/// Then the same driver double-declutches (neutral, clutch out, blip to the new gear's
/// input speed, clutch in, push): it goes in.
#[test]
fn crash_box_refuses_mismatched_dogs_and_takes_a_double_declutch() {
    let mut car = rolling_unassisted(3, 50.0 / 3.6);
    let rpm3 = car.telemetry().rpm;
    car.step(DT, &Controls { clutch: 1.0, shift_down: true, ..Default::default() });
    let mut grind: f64 = 0.0;
    let mut rel: f64 = 0.0;
    for _ in 0..600 {
        car.step(DT, &Controls { clutch: 1.0, ..Default::default() });
        grind = grind.max(car.telemetry().grind_torque);
        rel = rel.max(car.telemetry().grind_rpm);
    }
    let g = car.gearbox();
    println!(
        "3 -> 2 at 50 km/h, clutch pressed, no blip (engine {rpm3:.0} rpm in 3rd): gear {} after 0.6 s, refusals {}, grind torque {grind:.2} Nm at up to {rel:.0} rpm across the dogs, phase {:?}",
        car.gear(),
        g.refusals,
        g.phase
    );
    assert_eq!(car.gear(), 0);
    assert_eq!(g.refusals, 1);
    assert!(grind > 0.0 && rel > 100.0);
    // Double declutch by hand: clutch out in neutral, blip to the new gear's input
    // speed, clutch in, push.
    let r2 = car.params().driveline.overall_ratio(2).unwrap();
    let mut t = 0.0;
    loop {
        let carrier = 0.5 * (car.telemetry().wheels[2].spin_speed + car.telemetry().wheels[3].spin_speed);
        let target = r2 * carrier / RPM_TO_RADS;
        let rpm = car.telemetry().rpm;
        let thr = ((target + 150.0 - rpm) * 0.01).clamp(0.0, 1.0);
        car.step(DT, &Controls { throttle: thr, ..Default::default() });
        t += DT;
        if (car.gearbox().input_omega / RPM_TO_RADS - target).abs() < 50.0 && t > 0.3 {
            break;
        }
        assert!(t < 5.0, "could not match");
    }
    car.step(DT, &Controls { clutch: 1.0, shift_down: true, ..Default::default() });
    let mut n = 0;
    while car.gear() != 2 && n < 600 {
        car.step(DT, &Controls { clutch: 1.0, ..Default::default() });
        n += 1;
    }
    println!("double declutch by hand: matched after {t:.2} s, second in mesh {} ms after the push", n + 1);
    assert_eq!(car.gear(), 2);
    assert_eq!(car.gearbox().refusals, 1);
}

/// Unassisted upshift with the clutch not used at all (the lever pulled through with
/// the engine still driving the input): the dogs cannot match in one push.
#[test]
fn crash_box_refuses_a_clutchless_upshift() {
    let mut car = rolling_unassisted(1, 25.0 / 3.6);
    car.step(DT, &Controls { shift_up: true, ..Default::default() });
    let mut grind: f64 = 0.0;
    for _ in 0..600 {
        car.step(DT, &Controls::default());
        grind = grind.max(car.telemetry().grind_torque);
    }
    println!("1 -> 2 at 25 km/h without the clutch: gear {}, refusals {}, grind {grind:.2} Nm", car.gear(), car.gearbox().refusals);
    assert_eq!(car.gear(), 0);
    assert_eq!(car.gearbox().refusals, 1);
}

/// Assisted changes up and down while driving: each completes, in a time a competent
/// driver double-declutching would need, with no grinding.
#[test]
fn crash_box_assisted_changes_complete() {
    let mut car = car();
    car.set_motion(Vector3::new(6.0, 0.0, 0.0), Vector3::zeros());
    let mut log = Vec::new();
    // Up: 1 -> 2 -> 3 -> 4 at 4800 rpm, throttle held; then down 4 -> 3 -> 2 at about
    // 40 km/h with the throttle shut.
    let mut t = 0.0;
    let mut req: Option<(i32, f64, f64, bool)> = None;
    let mut grind: f64 = 0.0;
    let mut phase_up = true;
    while t < 80.0 {
        let tl = *car.telemetry();
        let mut c = Controls { throttle: if phase_up { 1.0 } else { 0.0 }, ..Default::default() };
        if req.is_none() && idle(&car) {
            if phase_up && tl.rpm > 4800.0 && car.gear() < 4 {
                c.shift_up = true;
                req = Some((car.gear(), t, tl.rpm, true));
            } else if phase_up && car.gear() == 4 && tl.speed > 65.0 / 3.6 {
                phase_up = false;
            } else if !phase_up && car.gear() > 2 && tl.speed < 45.0 / 3.6 {
                c.shift_down = true;
                c.brake = 0.0;
                req = Some((car.gear(), t, tl.rpm, false));
            }
        }
        if !phase_up && req.is_none() && car.gear() > 2 {
            c.brake = 0.3;
        }
        car.step(DT, &c);
        t += DT;
        grind = grind.max(car.telemetry().grind_torque);
        if let Some((g, t0, rpm, up)) = req {
            let want = if up { g + 1 } else { g - 1 };
            if car.gear() == want && log.last().map(|l: &(i32, i32, f64, f64, f64, f64)| (l.0, l.1)) != Some((g, want)) {
                log.push((g, want, t - t0, rpm, car.telemetry().rpm, car.telemetry().speed * 3.6));
            }
            if car.gear() == want && idle(&car) {
                req = None;
            }
        }
        if !phase_up && car.gear() == 2 && req.is_none() {
            break;
        }
    }
    println!("assisted changes: from -> to, lever to dogs in mesh s, engine rpm before -> at engagement, km/h");
    for l in &log {
        println!("  {} -> {}  {:.2} s  {:.0} -> {:.0}  {:.1}", l.0, l.1, l.2, l.3, l.4, l.5);
    }
    let g = car.gearbox();
    println!("engagements {}, refusals {}, highest grind torque {grind:.2} Nm", g.engagements, g.refusals);
    assert_eq!(log.len(), 5, "{log:?}");
    assert_eq!(g.refusals, 0);
    assert_eq!(grind, 0.0);
    for l in &log {
        // A competent double declutch: 0.6-2.5 s from the lever to the dogs in mesh.
        assert!((0.6..2.5).contains(&l.2), "{l:?}");
    }
}

#[test]
fn step_cost_against_the_other_cars() {
    let run = |mut car: Car| {
        let c = Controls { throttle: 0.6, steer: 0.2, ..Default::default() };
        let n = 20_000;
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            car.step(DT, &c);
        }
        assert_eq!(car.fault(), None);
        t0.elapsed().as_secs_f64() / n as f64 * 1e6
    };
    let road = run(Car::new(CarParams::roadster()));
    let hatch = run(Car::new(CarParams::hatchback_4x4()));
    let city = run(car());
    let mut p = CarParams::city_car();
    p.n_flex = 0;
    let rigid = run(Car::new(p));
    println!("step cost: roadster {road:.1} µs, hatchback 4x4 {hatch:.1} µs, city car {city:.1} µs (rigid body {rigid:.1} µs); 1 kHz real time needs < 1000 µs");
    assert!(std::env::var_os("M7_PERF_ASSERT").is_none() || city < 200.0);
}

#[test]
fn rough_driving_stays_finite() {
    let mut car = car();
    for i in 0..30_000 {
        let t = i as f64 * DT;
        let c = Controls {
            steer: (t * 1.3).sin(),
            throttle: if (t * 0.7).sin() > 0.0 { 1.0 } else { 0.0 },
            brake: if (t * 0.7).sin() < -0.6 { 1.0 } else { 0.0 },
            handbrake: if (t * 0.31).sin() > 0.95 { 1.0 } else { 0.0 },
            clutch: if (t * 0.53).sin() > 0.9 { 1.0 } else { 0.0 },
            shift_up: i % 4000 == 1000 && car.gear() < 3,
            shift_down: i % 4000 == 3000,
        };
        car.step(DT, &c);
    }
    assert_eq!(car.fault(), None);
    assert!(car.state().iter().all(|v| v.is_finite()));
}

/// Both tyre sets' force curves at half, nominal and twice the nominal load: the radial's
/// lateral peak where period radials have it (8-12 degrees at the nominal load), its
/// longitudinal peak at 10-15 % slip; the cross-ply's later and gentler.
#[test]
fn tyre_curves_peak_where_period_tyres_do() {
    let loads = car().info().design_loads;
    let mut peaks = Vec::new();
    for set in TyreSet::ALL {
        let (tf, tr) = set.tyres();
        println!("{}:", set.name());
        println!(
            "  cornering stiffness {:.0} N/deg at the static front load {:.0} N ({:.3}/deg), {:.0} N/deg at the static rear load {:.0} N ({:.3}/deg); radial rate front {:.0} rear {:.0} kN/m",
            tf.cornering_stiffness(loads[0]).to_radians(),
            loads[0],
            tf.cornering_stiffness(loads[0]).to_radians() / loads[0],
            tr.cornering_stiffness(loads[2]).to_radians(),
            loads[2],
            tr.cornering_stiffness(loads[2]).to_radians() / loads[2],
            tf.k_radial / 1e3,
            tr.k_radial / 1e3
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
                "  {r:.1} x nominal ({fz:.0} N): lateral peak {:.1} deg, mu {:.3}, at 90 deg {:.2} of peak; longitudinal peak {:.1} % slip, mu {:.3}, locked {:.2} of peak",
                a.to_degrees(),
                peak / fz,
                side,
                100.0 * k,
                peak_x / fz,
                lock
            );
            row.push((a.to_degrees(), k, side, lock));
        }
        assert!(row[0].0 < row[1].0 && row[1].0 < row[2].0, "{row:?}");
        assert!((row[0].1 - row[2].1).abs() < 0.03, "{row:?}");
        peaks.push(row[1]);
    }
    let (r, x) = (peaks[0], peaks[1]);
    assert!((8.0..12.0).contains(&r.0), "radial lateral peak {}", r.0);
    assert!((0.10..0.15).contains(&r.1), "radial longitudinal peak {}", r.1);
    // Cross-ply: later peaks (1.1-1.6 times) and a gentler fall-off.
    assert!((1.1..1.6).contains(&(x.0 / r.0)), "cross-ply lateral peak {} vs {}", x.0, r.0);
    assert!((1.1..1.6).contains(&(x.1 / r.1)), "cross-ply longitudinal peak {} vs {}", x.1, r.1);
    assert!(x.2 > r.2 && x.3 > r.3);
}
