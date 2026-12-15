//! The hatchback 4x4 (`CarParams::hatchback_4x4`): rest state, engine against the factory
//! chart, performance against period figures, handling, suspension kinematics, energy,
//! the part-time transfer (wind-up, low-grip climb) and step cost. Every test prints its
//! numbers (`-- --nocapture`); the tolerances are stated at each check.
//!
//! Period figures (see the car's module header for their sources): top speed 134-135
//! km/h, 0-100 km/h 18.1 s. Where no period figure was found, a check is a plausibility
//! band and says so.

use m7_physics::cars::hatchback_4x4 as h;
use m7_physics::engine::RPM_TO_RADS;
use m7_physics::nalgebra::{Point3, UnitQuaternion, Vector3};
use m7_physics::{Car, CarParams, Controls, Terrain};
use std::sync::Arc;

const DT: f64 = 0.001;

fn car() -> Car {
    Car::new(CarParams::hatchback_4x4())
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
    println!("CG: x {:.3} y {:.3} z {:.3} m; front share {:.1} %", i.cg.x, i.cg.y, i.cg.z, 100.0 * front);
    for (w, name) in ["FL", "FR", "RL", "RR"].iter().enumerate() {
        println!("  {name}: {:.0} N at rest, design {:.0} N, travel {:+.2} mm", t.wheels[w].fz, i.design_loads[w], 1e3 * t.wheels[w].travel);
        // Settles onto the design loads within 1 %.
        assert!((t.wheels[w].fz / i.design_loads[w] - 1.0).abs() < 0.01);
    }
    // Mass: the kerb mass plus the driver within 1 %.
    assert!((i.total_mass - 815.0).abs() < 8.0, "{}", i.total_mass);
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
    assert!((0.75..1.15).contains(&di));
}

const WB: f64 = h::WHEELBASE;

#[test]
fn engine_table_matches_the_factory_chart() {
    let e = h::engine();
    println!("rpm   chart daNm  table daNm");
    for (rpm, danm) in h::CHART_TORQUE_DANM {
        let t = e.wot_torque(rpm) / 10.0;
        println!("{rpm:5.0}  {danm:9.2}  {t:10.2}");
        // Within 0.15 daNm (the chart's reading uncertainty plus the two curves' small
        // disagreement).
        assert!((t - danm).abs() < 0.15);
    }
    println!("rpm   chart kW  table torque × speed kW");
    for (rpm, kw) in h::CHART_POWER_KW {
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

#[test]
fn acceleration_top_speed_and_gears() {
    let mut car = car();
    let mut t100 = None;
    let shifts = drive_flat_out(&mut car, 40.0, 5, |c, t| {
        if t100.is_none() && c.telemetry().speed >= 100.0 / 3.6 {
            t100 = Some(t);
        }
        t100.is_some()
    });
    let t100 = t100.expect("never reached 100 km/h");
    let p = car.params();
    let r = h::TYRE_RADIUS - 0.010;
    println!("gear  ratio  speed at 6000 rpm (kinematic, r = {r:.3} m)  shift: rpm, km/h");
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
    println!("0-100 km/h: {t100:.1} s (period: 18.1 s)");
    // Period figure ± 12 % (driver, shift timing, test conditions).
    assert!((t100 / 18.1 - 1.0).abs() < 0.12);
    // Top speed: flat out in 4th and in 5th until steady.
    let mut best: f64 = 0.0;
    for top in [4, 5] {
        let mut c = car_rolling(top);
        drive_flat_out(&mut c, 90.0, top, |_, _| false);
        let v = c.telemetry().speed * 3.6;
        println!("top speed in {top}th: {v:.1} km/h at {:.0} rpm", c.telemetry().rpm);
        best = best.max(v);
    }
    println!("top speed {best:.1} km/h (period: 134-135)");
    // Period figure ± 5 %.
    assert!((best / 134.5 - 1.0).abs() < 0.05);
}

/// The car at 90 km/h in `gear`.
fn car_rolling(gear: i32) -> Car {
    let mut car = car();
    for _ in 1..gear {
        car.step(DT, &Controls { shift_up: true, ..Default::default() });
        for _ in 0..600 {
            car.step(DT, &Controls::default());
        }
    }
    car.set_motion(Vector3::new(25.0, 0.0, 0.0), Vector3::zeros());
    car
}

#[test]
fn braking_from_100() {
    // No period figure found: plausibility band 38-52 m (about 0.75-1.0 g mean on
    // period radials, no ABS). The driver's best constant pedal and full pedal.
    let mut best = (f64::INFINITY, 0.0);
    for pedal in [0.5, 0.6, 0.7, 0.8, 0.9, 1.0] {
        let mut car = car();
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
        println!("pedal {pedal:.1}: {d:.1} m in {t:.2} s{}", if locked { ", wheels locked" } else { "" });
        if d < best.0 {
            best = (d, pedal);
        }
    }
    println!("best: {:.1} m at pedal {:.1}", best.0, best.1);
    assert!((38.0..52.0).contains(&best.0));
}

/// Constant-steer circle with slowly rising speed: (lat g, steer minus Ackermann [rad],
/// roll [rad]) samples, and the highest steady lateral g.
fn constant_steer(steer: f64) -> (Vec<(f64, f64, f64)>, f64) {
    constant_steer_with(car(), steer)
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

#[test]
fn steady_state_cornering() {
    // Left turn, 0.15 of lock: a radius of about 25 m at low speed.
    let (pts, ay_max) = constant_steer(-0.15);
    println!("lat g, steer less Ackermann deg, roll deg:");
    for p in pts.iter().step_by(200) {
        println!("  {:.3}  {:+.3}  {:+.3}", p.0, p.1.to_degrees(), p.2.to_degrees());
    }
    let lin: Vec<_> = pts.iter().filter(|p| (0.1..0.4).contains(&p.0)).copied().collect();
    let k = slope(&lin.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>()).to_degrees();
    let roll = slope(&lin.iter().map(|p| (p.0, p.2)).collect::<Vec<_>>()).to_degrees();
    println!("understeer gradient {k:.2} deg/g (road wheel, 0.1-0.4 g); roll {roll:.2} deg/g; limit lateral {ay_max:.2} g");
    // No period figures found; plausibility bands for a small front-heavy car of the
    // time on narrow radials: understeer 0.3-8 deg/g (the linear range; the model's
    // tyres give a low value here, as they do for the roadster with the same procedure,
    // 0.5 deg/g; the gradient rises to about 4 deg/g towards the limit), roll 3-9 deg/g,
    // limit 0.70-0.95 g.
    assert!((0.3..8.0).contains(&k), "understeer {k}");
    assert!((3.0..9.0).contains(&roll), "roll {roll}");
    assert!((0.70..0.95).contains(&ay_max), "limit {ay_max}");
}

/// Undamped natural frequency of the body motion excited by a short force pair (front,
/// rear) [Hz], from the zero crossings of its free motion over 4 s.
fn body_frequency(front: f64, rear: f64, pitch: bool) -> f64 {
    let mut p = CarParams::hatchback_4x4();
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
    // No period figures found; plausibility for a soft small car of the time: 1.0-1.8 Hz.
    assert!((1.0..1.8).contains(&bounce) && (1.0..2.0).contains(&pitch));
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
    let r = h::TYRE_RADIUS - 0.015;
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
    // wheel's path plus half the tread, 0.115 m wide) against the period 9.7 m.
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
    let mut p = CarParams::hatchback_4x4();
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
    p.n_flex = 0;
    p.aero.cda = 0.0;
    p.aero.cla_front = 0.0;
    p.aero.cla_rear = 0.0;
    p.start_gear = 0;
    let mut car = Car::new(p);
    // Lift it clear of the ground and give the body a roll and pitch rate so every
    // suspension coordinate moves.
    let pose = car.chassis_pose();
    car.set_pose(pose.translation.vector + Vector3::new(0.0, 30.0, 0.0), pose.rotation);
    car.set_motion(Vector3::zeros(), Vector3::new(0.8, 0.0, 0.5));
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
fn climb(lever: bool) -> (f64, [f64; 4]) {
    let mut car = car();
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
    let (d_out, w_out) = climb(false);
    let (d_in, w_in) = climb(true);
    println!("20 % slope, friction 0.3, from rest, 8 s, half throttle in 1st:");
    println!("  lever out: {d_out:+.2} m, wheel spin {w_out:.1?} rad/s");
    println!("  lever in:  {d_in:+.2} m, wheel spin {w_in:.1?} rad/s");
    // Lever out: front drive alone cannot hold the car (about 1.6 kN needed up the slope,
    // the open front differential gives twice the lighter front wheel's grip, under
    // 1.2 kN): one front wheel spins and the car rolls back. Lever in: both open
    // differentials each give twice their lighter wheel's grip, enough to climb.
    assert!(d_out < -1.0, "lever out");
    assert!(d_in > 3.0, "lever in");
}

#[test]
fn step_cost_against_the_roadster() {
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
    let out = run(car());
    let mut c = car();
    c.set_transfer(true);
    let lever_in = run(c);
    let mut p = CarParams::hatchback_4x4();
    p.n_flex = 0;
    let rigid = run(Car::new(p));
    println!("step cost: roadster {road:.1} µs, hatchback 4x4 {out:.1} µs (lever in {lever_in:.1} µs, rigid body {rigid:.1} µs); 1 kHz real time needs < 1000 µs");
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
