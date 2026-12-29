//! Closed-loop handling harness: a parametrised human-like wheel driver and objective
//! drivability metrics (balance, power-on initiation, progressivity, catchability,
//! sustained drift, lift-off). The driver acts only through `Controls`.
//!
//! Conventions here: all manoeuvres are LEFT turns. Angles "left-positive" unless noted.
//! Body slip β is positive with the tail out (velocity to the right of the nose).
#![allow(dead_code)]

use super::{sideslip_deg, DT};
use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarFile, CarParams, Controls};
use std::collections::VecDeque;

/// Hand-wheel lock each side [deg] (612° lock to lock).
pub const HAND_LOCK_DEG: f64 = 306.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Driver {
    /// Perception–reaction delay on yaw / slip cues [s].
    pub delay: f64,
    /// Hand-wheel rate limit [deg/s].
    pub rate_deg_s: f64,
    /// Countersteer gain: road wheels aimed at `gain` × the front-axle velocity direction.
    pub cs_gain: f64,
    /// Throttle reaction delay after the cue [s] and the pedal it lifts to.
    pub thr_delay: f64,
    pub lift_to: f64,
    /// Keeps the throttle where it is for this long after the onset cue [s] (clumsy foot).
    pub clumsy: f64,
    /// Body slip [deg] above the steady value at which the slide is perceived.
    pub cue_deg: f64,
    /// Path term: extra road-wheel angle per unit yaw-rate shortfall against the circle
    /// [rad per rad/s] (the seat-of-the-pants yaw cue that stops a tank-slapper).
    pub yaw_gain: f64,
}

impl Driver {
    /// Seat-of-the-pants driver: 0.25 s reaction.
    pub fn normal() -> Driver {
        Driver { delay: 0.25, rate_deg_s: 700.0, cs_gain: 1.0, thr_delay: 0.25, lift_to: 0.3, clumsy: 0.0, cue_deg: 3.0, yaw_gain: 0.1 }
    }
    /// With force-feedback cues the reaction is quicker.
    pub fn ffb() -> Driver {
        Driver { delay: 0.15, thr_delay: 0.2, ..Driver::normal() }
    }
    /// Normal reactions but the throttle stays flat for 0.5 s after the onset.
    pub fn clumsy() -> Driver {
        Driver { clumsy: 0.5, ..Driver::normal() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Eng {
    L20,
    L16,
}

/// A steady-cornering starting point.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub eng: Eng,
    pub gear: i32,
    pub kmh: f64,
    pub radius: f64,
}

impl Case {
    pub fn label(&self) -> String {
        format!("{} g{} {:.0}km/h R{:.0}", if self.eng == Eng::L20 { "2.0" } else { "1.6" }, self.gear, self.kmh, self.radius)
    }
}

/// The standard power-on cases: ~0.95 g at ~4000–4500 rpm in each gear.
pub fn power_cases() -> Vec<Case> {
    let mut v = Vec::new();
    for eng in [Eng::L20, Eng::L16] {
        v.push(Case { eng, gear: 1, kmh: 35.0, radius: 10.0 });
        v.push(Case { eng, gear: 2, kmh: 55.0, radius: 25.0 });
        v.push(Case { eng, gear: 3, kmh: 78.0, radius: 50.0 });
    }
    v
}

pub fn params_for(base: &CarParams, c: &Case) -> CarParams {
    let mut p = base.clone();
    if c.eng == Eng::L16 {
        // (An example's car, or la Scheggia, whom the tests drive.)
        let key = std::env::var("CAR").unwrap_or("scheggia".into());
        let of = CarFile::of_the_repository(&key);
        p.engine = of.engine("1.6").unwrap_or_else(|| panic!("{key} has no engine \"1.6\"")).clone();
    }
    p.start_gear = c.gear;
    p
}

/// Car state as the driver perceives it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cue {
    pub beta: f64,
    /// Front-axle velocity direction relative to the nose, left-positive [rad].
    pub front_dir: f64,
    pub yaw_rate: f64,
    pub speed: f64,
    /// Body-slip rate [deg/s] (over the last 50 ms).
    pub beta_rate: f64,
}

pub fn cue(car: &Car) -> Cue {
    let rot = car.chassis_pose().rotation;
    let v = rot.inverse() * car.velocity();
    let w = car.angular_velocity();
    let xf = car.params().wheelbase / 2.0 - car.info().sprung_cg.x;
    let vfz = v.z - w.y * xf;
    Cue { beta: sideslip_deg(car), front_dir: (-vfz).atan2(v.x.max(0.5)), yaw_rate: w.y, speed: car.telemetry().speed, beta_rate: 0.0 }
}

/// Steering wheel + pedal actuator with hand-wheel rate limit and a fixed-delay view of
/// the car.
pub struct Hands {
    pub steer: f64,
    pub throttle: f64,
    buf: VecDeque<Cue>,
    rate: f64,
}

impl Hands {
    pub fn new(steer: f64, throttle: f64, d: &Driver) -> Hands {
        Hands { steer, throttle, buf: VecDeque::new(), rate: d.rate_deg_s / HAND_LOCK_DEG }
    }
    /// Record the current state and return the one `delay` ago.
    pub fn perceive(&mut self, car: &Car, delay: f64) -> Cue {
        self.buf.push_back(cue(car));
        let n = (delay / DT).round() as usize + 1;
        let lag = 50;
        while self.buf.len() > n + lag {
            self.buf.pop_front();
        }
        let k = self.buf.len().saturating_sub(n);
        let mut c = self.buf[k];
        if k >= lag {
            c.beta_rate = (c.beta - self.buf[k - lag].beta) / (lag as f64 * DT);
        }
        c
    }
    /// Move the hand wheel towards a road-wheel angle (left-positive, rad).
    pub fn steer_to(&mut self, car: &Car, wheel_left: f64) {
        let fl = car.info().full_lock_deg.to_radians();
        let target = (-wheel_left / fl).clamp(-1.0, 1.0);
        self.steer += (target - self.steer).clamp(-self.rate * DT, self.rate * DT);
    }
    pub fn pedal_to(&mut self, target: f64, rate: f64) {
        self.throttle += (target - self.throttle).clamp(-rate * DT, rate * DT);
    }
    pub fn controls(&self) -> Controls {
        Controls { steer: self.steer, throttle: self.throttle, ..Default::default() }
    }
}

/// Steady state on the case's circle.
pub struct Steady {
    pub car: Car,
    pub steer: f64,
    pub throttle: f64,
    pub beta: f64,
    pub lat_g: f64,
    pub alpha_f: f64,
    pub alpha_r: f64,
}

/// Drive onto the case's circle (left) and hold it at speed for `settle` s.
pub fn steady(base: &CarParams, c: &Case) -> Option<Steady> {
    let mut car = Car::new(params_for(base, c));
    let v = c.kmh / 3.6;
    car.set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
    let fl = car.info().full_lock_deg.to_radians();
    let l = car.params().wheelbase;
    let (mut ir, mut iv) = (0.0, 0.0);
    let mut steer = 0.0;
    let mut thr = 0.2;
    for i in 0..6000 {
        let t = i as f64 * DT;
        let r_set = v / c.radius * (t / 1.5).min(1.0);
        let q = cue(&car);
        let er = r_set - q.yaw_rate;
        ir += er * DT;
        let wheel = (l * r_set / v.max(1.0)).atan() + 0.06 * er + 0.25 * ir;
        steer = (-wheel / fl).clamp(-1.0, 1.0);
        let ev = v - q.speed;
        iv += ev * DT;
        thr = (0.15 + 0.4 * ev + 0.4 * iv).clamp(0.0, 1.0);
        car.step(DT, &Controls { steer, throttle: thr, ..Default::default() });
        if !car.state().iter().all(|x| x.is_finite()) || q.beta.abs() > 40.0 {
            return None;
        }
    }
    let tl = car.telemetry();
    let (af, ar) = axle_alpha_deg(&car);
    Some(Steady { steer, throttle: thr, beta: sideslip_deg(&car), lat_g: tl.yaw_rate * tl.speed / 9.81, alpha_f: af, alpha_r: ar, car })
}

/// Mean |slip angle| of the front and rear axle [deg].
pub fn axle_alpha_deg(car: &Car) -> (f64, f64) {
    let w = &car.telemetry().wheels;
    (
        0.5 * (w[0].alpha.abs() + w[1].alpha.abs()).to_degrees(),
        0.5 * (w[2].alpha.abs() + w[3].alpha.abs()).to_degrees(),
    )
}

// ---- (a) Balance -------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default)]
pub struct Balance {
    /// Front minus rear slip angle [deg] at 0.6 / 0.8 / 1.0 g (NaN if not reached).
    pub d06: f64,
    pub d08: f64,
    pub d10: f64,
    /// At the limit: lateral g and front-minus-rear slip.
    pub lim_g: f64,
    pub d_lim: f64,
}

/// Constant radius, speed ramped slowly (yaw-rate controller holds the radius) until the
/// radius can no longer be held.
pub fn balance(base: &CarParams, gear: i32, radius: f64) -> Balance {
    let c = Case { eng: Eng::L20, gear, kmh: (0.5 * 9.81 * radius).sqrt() * 3.6, radius };
    let Some(s) = steady(base, &c) else { return Balance { d06: f64::NAN, d08: f64::NAN, d10: f64::NAN, ..Default::default() } };
    let mut car = s.car;
    let fl = car.info().full_lock_deg.to_radians();
    let l = car.params().wheelbase;
    let mut v = c.kmh / 3.6;
    let (mut ir, mut iv) = (0.0, 0.0);
    let mut b = Balance { d06: f64::NAN, d08: f64::NAN, d10: f64::NAN, ..Default::default() };
    let (mut gf, mut df) = (0.0, 0.0);
    let mut miss = 0.0;
    for i in 0..60000 {
        // 0.04 g/s
        v = (v * v + 0.04 * 9.81 * radius * DT).sqrt();
        let q = cue(&car);
        let r_set = v / radius;
        let er = r_set - q.yaw_rate;
        ir += er * DT;
        let wheel = (l / radius).atan() + 0.06 * er + 0.25 * ir;
        let steer = (-wheel / fl).clamp(-1.0, 1.0);
        let ev = v - q.speed;
        iv += ev * DT;
        let thr = (s.throttle + 0.4 * ev + 0.4 * iv).clamp(0.0, 1.0);
        car.step(DT, &Controls { steer, throttle: thr, ..Default::default() });
        let tl = car.telemetry();
        let g = tl.yaw_rate * tl.speed / 9.81;
        let (af, ar) = axle_alpha_deg(&car);
        gf += (g - gf) * DT / 0.2;
        df += (af - ar - df) * DT / 0.2;
        if i > 500 {
            for (lvl, slot) in [(0.6, &mut b.d06), (0.8, &mut b.d08), (1.0, &mut b.d10)] {
                if slot.is_nan() && gf >= lvl {
                    *slot = df;
                }
            }
            if gf > b.lim_g {
                b.lim_g = gf;
                b.d_lim = df;
            }
        }
        // Radius lost: speed error or yaw-rate error persisting, or steering saturated.
        if er.abs() > 0.12 * r_set || ev.abs() > 1.0 || steer.abs() > 0.99 || q.beta.abs() > 15.0 {
            miss += DT;
        } else {
            miss = 0.0;
        }
        if miss > 1.0 {
            if std::env::var("HDEBUG").is_ok() {
                eprintln!("balance stop: g {gf:.3} er {er:.3} ev {ev:.2} steer {steer:.2} beta {:.1} v {v:.1}", q.beta);
            }
            break;
        }
    }
    b
}

// ---- (b, c, d, f) Power-on and lift-off events -------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hold {
    /// Hands fixed at the steady steering angle.
    Fixed,
    /// The driver reacts (countersteer + lift).
    Driver(Driver),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Event {
    pub ok: bool,
    pub steady_beta: f64,
    pub steady_g: f64,
    pub peak_beta: f64,
    /// Time from body slip 5° to 30° above... (absolute β thresholds) [s].
    pub t5: Option<f64>,
    pub t15: Option<f64>,
    pub t30: Option<f64>,
    /// Peak yaw acceleration while β < 30° [rad/s²] (20 ms filtered).
    pub peak_yaw_acc: f64,
    pub final_beta: f64,
    pub spun: bool,
}

impl Event {
    /// Time from 5° to 30° body slip (∞ if 30° is never reached).
    pub fn prog(&self) -> f64 {
        match (self.t5, self.t30) {
            (Some(a), Some(b)) => b - a,
            _ => f64::INFINITY,
        }
    }
}

/// From the steady circle, pedal to `target` (0.3 → 1.0 in ~0.2 s: 3.5/s) and hold.
pub fn throttle_event(base: &CarParams, c: &Case, target: f64, hold: Hold, dur: f64) -> Event {
    let Some(s) = steady(base, c) else { return Event::default() };
    let mut car = s.car;
    let mut e = Event { ok: true, steady_beta: s.beta, steady_g: s.lat_g, ..Default::default() };
    let d = match hold {
        Hold::Driver(d) => d,
        Hold::Fixed => Driver::normal(),
    };
    let mut h = Hands::new(s.steer, s.throttle, &d);
    let mut onset: Option<f64> = None;
    let mut yr0 = car.angular_velocity().y;
    let mut yacc = 0.0;
    let rate = if target > s.throttle { 3.5 } else { 7.0 };
    let n = (dur / DT) as usize;
    for i in 0..n {
        let t = i as f64 * DT;
        let p = h.perceive(&car, d.delay);
        match hold {
            Hold::Fixed => h.pedal_to(target, rate),
            Hold::Driver(d) => {
                if onset.is_none() && p.beta > s.beta + d.cue_deg {
                    onset = Some(t);
                }
                match onset {
                    None => h.pedal_to(target, rate),
                    Some(t0) => {
                        // Countersteer: aim the front wheels along the (perceived) front-axle
                        // velocity.
                        let r_path = p.speed / c.radius;
                        h.steer_to(&car, d.cs_gain * p.front_dir + d.yaw_gain * (r_path - p.yaw_rate));
                        if t - t0 > d.thr_delay.max(d.clumsy) {
                            h.pedal_to(d.lift_to, 6.0);
                        } else {
                            h.pedal_to(target, rate);
                        }
                    }
                }
            }
        }
        car.step(DT, &h.controls());
        if !car.state().iter().all(|x| x.is_finite()) {
            e.ok = false;
            e.spun = true;
            return e;
        }
        let b = sideslip_deg(&car);
        let yr = car.angular_velocity().y;
        yacc += ((yr - yr0) / DT - yacc) * DT / 0.02;
        yr0 = yr;
        if e.t30.is_none() {
            e.peak_yaw_acc = e.peak_yaw_acc.max(yacc.abs());
        }
        e.peak_beta = e.peak_beta.max(b);
        for (lvl, slot) in [(5.0, &mut e.t5), (15.0, &mut e.t15), (30.0, &mut e.t30)] {
            if slot.is_none() && b > lvl {
                *slot = Some(t);
            }
        }
        if b.abs() > 90.0 {
            e.spun = true;
        }
        e.final_beta = b;
    }
    e
}

// ---- (e) Sustained drift -------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Sustain {
    /// Fixed pedal values that held a 12–45° drift for the whole hold.
    pub held: Vec<f64>,
    /// Band width (pedal units, contiguous around the best value).
    pub band: f64,
    /// Whether the β-regulating driver (throttle + steering) held 20–35° for 5 s.
    pub driver_held: bool,
    pub driver_beta_range: (f64, f64),
}

/// Initiate a drift on power from the steady circle and then drive it: steering aims the
/// front wheels along the front-axle velocity plus a slip term towards the radius and
/// target body slip. `pedal`: Some(u) fixes the pedal after the initiation, None lets a
/// delayed PI on body slip drive the pedal.
pub fn drift(base: &CarParams, c: &Case, pedal: Option<f64>, beta_set: f64, hold_s: f64) -> (bool, f64, f64) {
    // Start already sliding (initiation is metric (b)): body slip 20°, yaw rate of the
    // circle, wheels spinning freely, opposite lock along the front-axle velocity.
    let mut car = Car::new(params_for(base, c));
    let v = c.kmh / 3.6;
    let b0 = 20f64.to_radians();
    car.set_motion(Vector3::new(v * b0.cos(), 0.0, v * b0.sin()), Vector3::new(0.0, v / c.radius, 0.0));
    // A planned drift: the driver expects the slide, so the quicker (FFB) reactions apply.
    let d = Driver::ffb();
    let fl = car.info().full_lock_deg.to_radians();
    let steer0 = (-(cue(&car).front_dir + 0.03) / fl).clamp(-1.0, 1.0);
    let mut h = Hands::new(steer0, 0.6, &d);
    let mut ib = 0.0;
    let mut est = true;
    let mut t_est = 0.0;
    let (mut bmin, mut bmax) = (f64::INFINITY, f64::NEG_INFINITY);
    let n = ((2.5 + hold_s + 0.1) / DT) as usize;
    for i in 0..n {
        let t = i as f64 * DT;
        let p = h.perceive(&car, d.delay);
        let r_set = p.speed / c.radius;
        if !est && p.beta > d.cue_deg {
            est = true;
            t_est = t;
        }
        if est {
            // Front slip towards the turn: more when yaw rate falls short of the circle,
            // less (countersteer) when β exceeds the target.
            let g = drift_gains();
            let br = p.beta_rate.to_radians();
            let a_f = (g[0] - g[1] * (p.beta - beta_set).to_radians() - g[2] * br + g[3] * (r_set - p.yaw_rate)).clamp(-0.15, 0.15);
            h.steer_to(&car, p.front_dir + a_f);
            let target = match pedal {
                Some(u) if t - t_est > 2.0 => u,
                _ => {
                    // Pedal on body slip, anticipating its rate.
                    let eb = (beta_set - p.beta) / 10.0;
                    ib = (ib + eb * DT).clamp(-0.5, 0.5);
                    (g[4] + g[5] * eb + g[6] * ib - g[7] * p.beta_rate / 30.0).clamp(0.0, 1.0)
                }
            };
            h.pedal_to(target, 4.0);
        } else {
            h.pedal_to(1.0, 3.5);
            if t > 2.0 {
                return (false, 0.0, 0.0);
            }
        }
        car.step(DT, &h.controls());
        let b = sideslip_deg(&car);
        if std::env::var("HDEBUG").is_ok() && i % 100 == 0 {
            eprintln!("drift t {t:.1} β {b:5.1} steer {:6.3} thr {:.2} r {:5.2} v {:5.1} est {est}", h.steer, h.throttle, p.yaw_rate, p.speed * 3.6);
        }
        if !b.is_finite() || b.abs() > 80.0 || car.telemetry().speed < 3.0 {
            return (false, bmin, bmax);
        }
        if est && t - t_est > 2.5 {
            bmin = bmin.min(b);
            bmax = bmax.max(b);
            if t - t_est > 2.5 + hold_s {
                break;
            }
        }
    }
    (est && bmin.is_finite(), bmin, bmax)
}

/// Drift driver gains: front slip bias, β, β-rate and yaw-rate terms on the steering;
/// pedal base, β, integral and β-rate terms.
fn drift_gains() -> [f64; 8] {
    let mut g = [0.04, 0.3, 0.15, 0.2, 0.55, 0.4, 0.3, 0.35];
    if let Ok(s) = std::env::var("DG") {
        for (i, v) in s.split(',').enumerate() {
            g[i] = v.parse().unwrap();
        }
    }
    g
}

pub fn sustain(base: &CarParams, c: &Case) -> Sustain {
    let mut s = Sustain::default();
    let (ok, lo, hi) = drift(base, c, None, 25.0, 5.0);
    s.driver_held = ok && lo > 15.0 && hi < 40.0;
    s.driver_beta_range = (lo, hi);
    let us: Vec<f64> = (0..15).map(|k| 0.3 + 0.05 * k as f64).collect();
    let res: Vec<bool> = std::thread::scope(|sc| {
        let hs: Vec<_> = us
            .iter()
            .map(|&u| {
                sc.spawn(move || {
                    let (ok, lo, hi) = drift(base, c, Some(u), 25.0, 4.0);
                    ok && lo > 12.0 && hi < 45.0
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut best = 0;
    let mut run = 0;
    for (k, &r) in res.iter().enumerate() {
        if r {
            s.held.push(us[k]);
            run += 1;
            best = best.max(run);
        } else {
            run = 0;
        }
    }
    s.band = best as f64 * 0.05;
    s
}

// ---- Full metric set -----------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub bal: Vec<(String, Balance)>,
    /// Hands-fixed full throttle per power case.
    pub power: Vec<(Case, Event)>,
    /// Driver recoveries per power case: normal, FFB, clumsy.
    pub catch_n: Vec<Event>,
    pub catch_f: Vec<Event>,
    pub catch_c: Vec<Event>,
    /// Lift-off per power case (hands fixed).
    pub lift: Vec<Event>,
    pub sustain: Sustain,
}

fn par<T: Send>(jobs: Vec<Box<dyn FnOnce() -> T + Send + '_>>) -> Vec<T> {
    std::thread::scope(|sc| {
        let hs: Vec<_> = jobs.into_iter().map(|j| sc.spawn(j)).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    })
}

pub fn metrics(p: &CarParams) -> Metrics {
    let cases = power_cases();
    let mut m = Metrics::default();
    let bal_jobs: Vec<Box<dyn FnOnce() -> Balance + Send>> =
        vec![Box::new(move || balance(p, 3, 30.0)), Box::new(move || balance(p, 2, 15.0))];
    let mut jobs: Vec<Box<dyn FnOnce() -> Event + Send>> = Vec::new();
    for c in &cases {
        let c = *c;
        jobs.push(Box::new(move || throttle_event(p, &c, 1.0, Hold::Fixed, 3.5)));
        jobs.push(Box::new(move || throttle_event(p, &c, 1.0, Hold::Driver(Driver::normal()), 4.0)));
        jobs.push(Box::new(move || throttle_event(p, &c, 1.0, Hold::Driver(Driver::ffb()), 4.0)));
        jobs.push(Box::new(move || throttle_event(p, &c, 1.0, Hold::Driver(Driver::clumsy()), 4.0)));
        jobs.push(Box::new(move || throttle_event(p, &c, 0.0, Hold::Fixed, 3.0)));
    }
    let sus = std::thread::spawn({
        let p = p.clone();
        move || sustain(&p, &Case { eng: Eng::L20, gear: 2, kmh: 55.0, radius: 27.0 })
    });
    let b = par(bal_jobs);
    m.bal = vec![("g3 R30".into(), b[0]), ("g2 R15".into(), b[1])];
    let r = par(jobs);
    for (k, c) in cases.iter().enumerate() {
        m.power.push((*c, r[5 * k]));
        m.catch_n.push(r[5 * k + 1]);
        m.catch_f.push(r[5 * k + 2]);
        m.catch_c.push(r[5 * k + 3]);
        m.lift.push(r[5 * k + 4]);
    }
    m.sustain = sus.join().unwrap();
    m
}

fn fo(x: Option<f64>) -> String {
    x.map(|v| format!("{v:.2}")).unwrap_or_else(|| "-".into())
}

pub fn print_metrics(m: &Metrics) {
    println!("balance (front − rear slip angle, deg):");
    for (l, b) in &m.bal {
        println!("  {l:8}: 0.6 g {:5.2}  0.8 g {:5.2}  1.0 g {:5.2}  limit {:.3} g → {:5.2}", b.d06, b.d08, b.d10, b.lim_g, b.d_lim);
    }
    println!("power on from ~0.95 g (pedal → 1.0 in 0.2 s):");
    println!("  {:24} {:>5} {:>5} | fixed: {:>5} {:>5} {:>5} {:>6} {:>6} | catch β n/ffb/clumsy        | lift Δβ fin", "case", "g", "β0", "pkβ", "t5", "5→30", "yacc", "");
    for (k, (c, e)) in m.power.iter().enumerate() {
        let cb = |e: &Event| if e.spun { "spin".to_string() } else { format!("{:.0}", e.peak_beta) };
        let l = &m.lift[k];
        println!(
            "  {:24} {:5.2} {:5.1} | {:>5.0} {:>5} {:>5.2} {:>6.1} | {:>5} {:>5} {:>5} | {:5.1} {:5.1}",
            c.label(),
            e.steady_g,
            e.steady_beta,
            e.peak_beta,
            fo(e.t5),
            e.prog(),
            e.peak_yaw_acc,
            cb(&m.catch_n[k]),
            cb(&m.catch_f[k]),
            cb(&m.catch_c[k]),
            l.peak_beta - l.steady_beta,
            l.final_beta
        );
    }
    let s = &m.sustain;
    println!(
        "sustain (2.0 2nd R27, β 25°): driver {} (β {:.0}..{:.0}), fixed-pedal band {:.2} {:?}",
        if s.driver_held { "held" } else { "lost" },
        s.driver_beta_range.0,
        s.driver_beta_range.1,
        s.band,
        s.held
    );
}
