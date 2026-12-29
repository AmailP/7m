//! Scripted test drivers. These model what a human driver does (modulating the throttle
//! to keep wheelspin in check, shifting at the red line, holding a speed); they act only
//! through `Controls`, never on the physics.
#![allow(dead_code)]

pub mod clumsy;
pub mod handling;
pub mod knobs;

use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarFile, CarParams, Controls};

pub const DT: f64 = 0.001;

pub fn car() -> Car {
    Car::new(CarFile::of_the_repository("scheggia").params())
}

/// The car an example runs, by the environment variable `CAR` (the name of its folder in
/// `assets/cars`): `CAR=<name> cargo run ... --example ...`.
pub fn the_car() -> CarParams {
    let key = std::env::var("CAR").expect("CAR=<name>: the car to run, a folder of assets/cars");
    CarFile::of_the_repository(&key).params()
}

/// Full-throttle acceleration with slip-limited throttle and red-line shifts.
/// Calls `stop(car, t)` every step; returns elapsed time when it returns true.
pub fn accelerate(car: &mut Car, max_t: f64, mut stop: impl FnMut(&Car, f64) -> bool) -> Option<f64> {
    let mut t = 0.0;
    let mut thr: f64 = 1.0;
    let mut last_shift = -1.0;
    while t < max_t {
        let tl = *car.telemetry();
        let k = 0.5 * (tl.wheels[2].kappa + tl.wheels[3].kappa);
        thr = (thr + 0.04 * (0.12 - k)).clamp(0.05, 1.0);
        let mut c = Controls { throttle: thr, ..Default::default() };
        if tl.rpm > 7300.0 && car.gear() >= 1 && car.gear() < 5 && t - last_shift > 0.4 {
            c.shift_up = true;
            last_shift = t;
        }
        car.step(DT, &c);
        t += DT;
        if stop(car, t) {
            return Some(t);
        }
    }
    None
}

pub fn drive_to(car: &mut Car, kmh: f64) {
    accelerate(car, 60.0, |c, _| c.telemetry().speed * 3.6 >= kmh).expect("could not reach speed");
}

/// Hold `speed` with a PI throttle while applying `steer(t)`; `each(car, t)` is called
/// after every step.
pub fn hold_speed(car: &mut Car, speed: f64, dur: f64, steer: impl Fn(f64) -> f64, mut each: impl FnMut(&Car, f64)) {
    let mut t = 0.0;
    let mut ie = 0.0;
    while t < dur {
        let e = speed - car.telemetry().speed;
        ie += e * DT;
        let thr = (0.3 + 0.3 * e + 0.2 * ie).clamp(0.0, 1.0);
        car.step(DT, &Controls { throttle: thr, steer: steer(t), ..Default::default() });
        t += DT;
        each(car, t);
    }
}

/// Horizontal acceleration perpendicular to the horizontal velocity [m/s²].
pub fn lateral_accel(v0: Vector3<f64>, v1: Vector3<f64>, dt: f64) -> f64 {
    let a = (v1 - v0) / dt;
    let vh = Vector3::new(v1.x, 0.0, v1.z);
    let ah = Vector3::new(a.x, 0.0, a.z);
    if vh.norm() < 1.0 {
        return 0.0;
    }
    (ah - vh * (ah.dot(&vh) / vh.norm_squared())).norm()
}

pub fn finite(car: &Car) -> bool {
    car.state().iter().all(|v| v.is_finite())
}

// ---- "Pad driver" scenarios ------------------------------------------------------------
// A gamepad player: stick slammed to the app's full-stick lock (road-wheel angle for a
// 1.05 g corner plus 5°, capped at full lock), trigger stabbed. No countersteer.

/// Body sideslip at the chassis origin [deg] (positive: velocity to the right of the nose).
pub fn sideslip_deg(car: &Car) -> f64 {
    let v = car.chassis_pose().rotation.inverse() * car.velocity();
    v.z.atan2(v.x.abs().max(0.5)).to_degrees()
}

/// The app's full-stick road-wheel lock [deg] at speed `v` [m/s].
pub fn pad_lock_deg(v: f64) -> f64 {
    ((2.225 * 1.05 * 9.81 / (v * v)).atan().to_degrees() + 5.0).min(24.7)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadEvent {
    /// 0.4 s full throttle, then lift.
    Stab,
    /// 1.0 s at 60 %, then back to the holding pedal.
    Sixty,
    /// 1.5 s at full throttle, then back to the holding pedal.
    Full,
    /// 0.5 s at 50 %, then an abrupt lift.
    Lift,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PadResult {
    pub peak_beta: f64,
    pub final_beta: f64,
    pub spin_at: Option<f64>,
    /// Times at which |body slip| first exceeded 10° and 20° [s after the event starts].
    pub t10: Option<f64>,
    pub t20: Option<f64>,
    pub steady_lat_g: f64,
    pub steady_beta: f64,
    pub hold_pedal: f64,
    pub rear_fz_in: f64,
    pub rear_fz_out: f64,
    pub front_fz_in: f64,
    pub front_fz_out: f64,
}

/// In 2nd at `kmh`, slam the stick to full lock (left) holding speed, then run `ev`.
pub fn pad_run(params: &CarParams, kmh: f64, ev: PadEvent) -> PadResult {
    pad_run_with(params, kmh, ev, 0.0)
}

/// As [`pad_run`], but during the event the driver adds opposite lock `gain` × body slip
/// (road-wheel angle, rate-limited to 5 rad/s) on top of the held lock.
pub fn pad_run_with(params: &CarParams, kmh: f64, ev: PadEvent, gain: f64) -> PadResult {
    let mut car = Car::new(params.clone());
    let v = kmh / 3.6;
    car.step(DT, &Controls { shift_up: true, ..Default::default() });
    for _ in 0..300 {
        car.step(DT, &Controls::default());
    }
    let mut iv = 0.0;
    let mut t = 0.0;
    while car.telemetry().speed < v && t < 20.0 {
        car.step(DT, &Controls { throttle: 0.5, ..Default::default() });
        t += DT;
    }
    let lock = -pad_lock_deg(v) / car.info().full_lock_deg;
    let mut thr = 0.0;
    let mut r = PadResult::default();
    for i in 0..3000 {
        let ev_ = v - car.telemetry().speed;
        iv += ev_ * DT;
        thr = (0.25 + 0.3 * ev_ + 0.3 * iv).clamp(0.0, 1.0);
        let steer = lock * (i as f64 / 100.0).min(1.0);
        car.step(DT, &Controls { steer, throttle: thr, ..Default::default() });
    }
    let tl = *car.telemetry();
    r.steady_lat_g = tl.yaw_rate * tl.speed / 9.81;
    r.steady_beta = sideslip_deg(&car);
    r.hold_pedal = thr;
    r.rear_fz_in = tl.wheels[2].fz;
    r.rear_fz_out = tl.wheels[3].fz;
    r.front_fz_in = tl.wheels[0].fz;
    r.front_fz_out = tl.wheels[1].fz;
    let hold = thr;
    let mut pedal = hold;
    let fl = car.info().full_lock_deg.to_radians();
    let mut delta = lock * fl;
    for i in 0..4000 {
        let t = i as f64 * DT;
        let target = match ev {
            PadEvent::Stab => if t < 0.4 { 1.0 } else { 0.0 },
            PadEvent::Sixty => if t < 1.0 { 0.6 } else { hold },
            PadEvent::Full => if t < 1.5 { 1.0 } else { hold },
            PadEvent::Lift => if t < 0.5 { 0.5 } else { 0.0 },
        };
        // The app's trigger shaping: about 0.15 s from 0 to 100 %.
        pedal += (target - pedal).clamp(-DT / 0.15, DT / 0.15);
        let want = (lock * fl + gain * sideslip_deg(&car).to_radians()).clamp(-fl, fl);
        delta += (want - delta).clamp(-5.0 * DT, 5.0 * DT);
        car.step(DT, &Controls { steer: delta / fl, throttle: pedal, ..Default::default() });
        let b = sideslip_deg(&car);
        r.peak_beta = r.peak_beta.max(b.abs());
        if r.spin_at.is_none() && b.abs() > 30.0 {
            r.spin_at = Some(t);
        }
        if r.t10.is_none() && b.abs() > 10.0 {
            r.t10 = Some(t);
        }
        if r.t20.is_none() && b.abs() > 20.0 {
            r.t20 = Some(t);
        }
        r.final_beta = b;
    }
    r
}

/// Start in 2nd at 45 km/h in a 20° body-slip slide (tail out to the right, yaw rate
/// [`SLIDE_YAW_RATE`] to the left), throttle closed. `gain`: opposite lock as road-wheel angle per
/// unit body slip (0 = hands off, steering straight), rate-limited to 5 rad/s at the road
/// wheels. Returns the time to |slip| < 5° (None if it spins past 60° or never recovers).
pub fn slide_recovery(params: &CarParams, gain: f64) -> (Option<f64>, f64) {
    slide_recovery_with(params, gain, SLIDE_YAW_RATE)
}

/// Yaw rate of the initial slide [rad/s]: v·r ≈ 1 g at 45 km/h, as in the recorded slides.
pub const SLIDE_YAW_RATE: f64 = 0.8;

pub fn slide_recovery_with(params: &CarParams, gain: f64, yaw_rate: f64) -> (Option<f64>, f64) {
    let mut car = Car::new(params.clone());
    car.step(DT, &Controls { shift_up: true, ..Default::default() });
    for _ in 0..300 {
        car.step(DT, &Controls::default());
    }
    let v = 45.0 / 3.6;
    let b0 = 20f64.to_radians();
    car.set_motion(Vector3::new(v * b0.cos(), 0.0, v * b0.sin()), Vector3::new(0.0, yaw_rate, 0.0));
    let fl = car.info().full_lock_deg.to_radians();
    let mut delta: f64 = 0.0;
    let mut peak: f64 = 20.0;
    for i in 0..4000 {
        let b = sideslip_deg(&car);
        peak = peak.max(b.abs());
        if b.abs() > 60.0 {
            return (None, peak);
        }
        if b.abs() < 5.0 {
            return (Some(i as f64 * DT), peak);
        }
        let target = (gain * b.to_radians()).clamp(-fl, fl);
        delta += (target - delta).clamp(-5.0 * DT, 5.0 * DT);
        car.step(DT, &Controls { steer: delta / fl, ..Default::default() });
    }
    (None, peak)
}
