//! Headless drift evaluation of a setup on level asphalt (the parking lot's surface, open
//! space), with a human-like steering-wheel driver acting only through `Controls`:
//! 0.25 s reaction to a slide he did not start, 0.15 s delay in his continuous control of
//! a drift he is driving on purpose (the figure the physics handling tests use for a
//! planned drift), hand wheel at most 700 deg/s (2.3 lock/s). Deterministic, the physics
//! stepped directly at 1 kHz.
//!
//! The driver drives a drift the way it is taught: hands relaxed so the castor turns the
//! front wheels along the front axle's direction of travel (opposite lock), plus his own
//! small correction towards the circle and against too much body slip; the throttle sets
//! the slip (a delayed PI on body slip with some slip-rate anticipation, or held fixed for
//! the throttle-band test). Target body slip 37.5 deg.
//!
//! Manoeuvres (2.0 engine; left turns unless noted, body slip positive tail out):
//! - power-over: steady corner (1st 30 km/h R 10, 2nd 50 km/h R 20), throttle to full in
//!   0.3 s, hands fixed: time from 5 to 30 deg of body slip (progressivity); and with the
//!   driver taking over 0.25 s after the slip cue: does it become a drift that lasts;
//! - handbrake entry: straight in 3rd, turn in to 30 % lock and pull the handbrake for
//!   0.35 s, then the driver: do the rears lock, does the car rotate without a spin;
//! - flick entry: at 65 km/h in 2nd, a feint right, then left with the throttle closed,
//!   then power;
//! - hold: a drift set up directly at 20 deg on the circle (2nd 50 km/h R 20, 3rd 70 km/h
//!   R 35; the entries above are the initiation tests), the driver for 3 + 2.5 s, then 8 s
//!   with his PI pedal, or with the pedal held fixed (band: which positions keep a
//!   30-45 deg drift, never below 25 or above 50);
//! - figure of eight: the left drift switched to a right one (lift through the swing);
//! - recovery: from the drift the throttle eased off over 1 s, hands following the
//!   front axle's travel: straight (< 5 deg) within 3 s, no spin, no snap the other way.
//!
//! Report (ignored):
//!
//!     cargo test --release -p m7-app drift_eval_report -- --ignored --nocapture
//!
//! `PROBE="name=value ...; ..."` adds setups to the report.

use crate::cars::CarKind;
use crate::controls::settings::Settings;
use crate::controls::shaping::{self, stick_for, Aids, RawInput};
use crate::controls::{slip_rate_of, CarSide};
use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarParams, Controls};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::Arc;

const DT: f64 = 0.001;
const KMH: f64 = 1.0 / 3.6;
/// Hand-wheel lock each side [deg] and hand speed [deg/s].
const HAND_LOCK_DEG: f64 = 306.0;
const HAND_RATE_DEG_S: f64 = 700.0;
/// Perception-reaction delay to a slide he did not start [s].
const DELAY: f64 = 0.25;
/// Delay of his continuous control while he drives a drift he expects (the project's
/// handling tests use the same figure for a planned drift) [s].
const TRACK: f64 = 0.15;

/// The car as the driver perceives it, in the frame of the current turn (`dir` +1 left,
/// -1 right): body slip [deg] (tail out positive), front-axle velocity direction relative
/// to the nose towards the turn [rad], yaw rate towards the turn [rad/s], speed [m/s],
/// body-slip rate [deg/s].
#[derive(Clone, Copy, Debug, Default)]
struct Cue {
    beta: f64,
    front_dir: f64,
    r: f64,
    v: f64,
    beta_rate: f64,
}

/// Body slip [deg], positive: velocity to the right of the nose.
fn beta_deg(car: &Car) -> f64 {
    let v = car.chassis_pose().rotation.inverse() * car.velocity();
    v.z.atan2(v.x.abs().max(0.5)).to_degrees()
}

fn cue(car: &Car, dir: f64) -> Cue {
    let rot = car.chassis_pose().rotation;
    let v = rot.inverse() * car.velocity();
    let w = car.angular_velocity();
    let xf = car.params().wheelbase / 2.0 - car.info().sprung_cg.x;
    let vfz = v.z - w.y * xf;
    Cue {
        beta: dir * beta_deg(car),
        front_dir: dir * (-vfz).atan2(v.x.max(0.5)),
        r: dir * w.y,
        v: car.telemetry().speed,
        beta_rate: 0.0,
    }
}

/// The aids of the driver on the stick: both on, the game's defaults.
const AIDS: Aids = Aids {
    traction: true,
    flick: true,
};

/// Hands and feet with the delayed view of the car. With `law` the steering goes
/// through the game's gamepad-stick law (the stick sets the front slip angle; the thumb is
/// quick, so no hand-speed limit) and `steer` is the shaped result.
struct Hands {
    steer: f64,
    throttle: f64,
    handbrake: f64,
    stick: f64,
    law: Option<shaping::Hands>,
    /// Scripted entry phase: `steer` is used as is (the stick law takes over from it).
    direct: bool,
    /// Cues (frame of a left turn), newest last.
    q: VecDeque<Cue>,
}

impl Hands {
    fn new(steer: f64, throttle: f64, stick: bool) -> Hands {
        // (The pedals go straight through it, so only the wheel has a position to take over.)
        let law = stick.then(|| {
            let base = crate::controls::shaping::BASE_LOCK_DEG;
            let mut law = shaping::Hands::new(base, Settings::fixture());
            law.take_wheel_at(steer);
            law
        });
        Hands {
            steer,
            throttle,
            handbrake: 0.0,
            stick: 0.0,
            law,
            direct: false,
            q: VecDeque::new(),
        }
    }
    /// On the stick, hold it where it keeps the front slip angle the car has now (the
    /// stick position for a steady corner).
    fn settle(&mut self, car: &Car) {
        let steer = self.steer;
        if let Some(law) = self.law.as_mut() {
            let side = Self::sense(car);
            law.take_wheel_at(steer);
            let c = Settings::fixture().controller;
            self.stick = stick_for(steer, side.front_alpha.to_degrees(), AIDS, &side, &c);
        }
    }
    /// Drive the front wheels to front slip `slip` [rad] towards the turn `dir`: on a wheel,
    /// the road-wheel angle along the front axle's travel now plus `slip`; on the stick,
    /// the stick at that slip angle.
    fn aim(&mut self, car: &Car, dir: f64, slip: f64) {
        if self.law.is_some() {
            let fl = car.info().full_lock_deg.abs().to_radians();
            let target = -dir * (cue(car, dir).front_dir + slip) / fl;
            let (side, c) = (Self::sense(car), Settings::fixture().controller);
            self.stick = stick_for(target, -dir * slip.to_degrees(), AIDS, &side, &c);
        } else {
            self.steer_to(car, dir, cue(car, dir).front_dir + slip);
        }
    }
    /// The car as the stick law reads it (what `SimCar::car_side` gives in the game). The
    /// setups evaluated are the roadster's: its steering wheel and its wheelbase.
    fn sense(car: &Car) -> CarSide {
        let t = car.telemetry();
        CarSide {
            wheel_turn_deg: CarKind::Scheggia.wheel_turn_deg(car.params()),
            full_lock_deg: car.info().full_lock_deg.abs(),
            wheelbase_m: shaping::STICK_WHEELBASE,
            speed: t.speed,
            front_alpha: 0.5 * (t.wheels[0].alpha + t.wheels[1].alpha),
            rear_alpha: 0.5 * (t.wheels[2].alpha + t.wheels[3].alpha),
            rear_slip: t.wheels[2].kappa.max(t.wheels[3].kappa),
            slip_rate: slip_rate_of(t.yaw_rate, t.lat_g, t.speed),
        }
    }
    /// Record the car and return the cue `TRACK` ago in the frame of `dir`, its body-slip
    /// rate over the 50 ms before.
    fn perceive(&mut self, car: &Car, dir: f64) -> Cue {
        self.q.push_back(cue(car, 1.0));
        let n = (TRACK / DT).round() as usize + 1;
        let lag = 50;
        while self.q.len() > n + lag {
            self.q.pop_front();
        }
        let k = self.q.len().saturating_sub(n);
        let mut c = self.q[k];
        if k >= lag {
            c.beta_rate = (c.beta - self.q[k - lag].beta) / (lag as f64 * DT);
        }
        Cue {
            beta: dir * c.beta,
            front_dir: dir * c.front_dir,
            r: dir * c.r,
            v: c.v,
            beta_rate: dir * c.beta_rate,
        }
    }
    /// Move the hand wheel towards a road-wheel angle towards the turn `dir` [rad].
    fn steer_to(&mut self, car: &Car, dir: f64, wheel: f64) {
        let fl = car.info().full_lock_deg.abs().to_radians();
        let target = (-dir * wheel / fl).clamp(-1.0, 1.0);
        let rate = HAND_RATE_DEG_S / HAND_LOCK_DEG;
        self.steer += (target - self.steer).clamp(-rate * DT, rate * DT);
    }
    fn pedal_to(&mut self, target: f64, rate: f64) {
        self.throttle += (target - self.throttle).clamp(-rate * DT, rate * DT);
    }
    fn controls(&mut self, car: &Car) -> Controls {
        if let Some(law) = self.law.as_mut().filter(|_| !self.direct) {
            let raw = RawInput {
                steer: self.stick,
                analog_steer: true,
                throttle: self.throttle,
                handbrake: self.handbrake,
                direct_pedals: true,
                ..Default::default()
            };
            let c = law.step(&raw, AIDS, &Self::sense(car), DT);
            self.steer = c.steer;
            return Controls {
                steer: c.steer,
                throttle: self.throttle,
                handbrake: self.handbrake,
                ..Default::default()
            };
        }
        if let Some(law) = self.law.as_mut() {
            law.take_wheel_at(self.steer);
        }
        Controls {
            steer: self.steer,
            throttle: self.throttle,
            handbrake: self.handbrake,
            ..Default::default()
        }
    }
}

/// A car with setup `p` in `gear` on level asphalt.
fn new_car(p: &CarParams, gear: i32) -> Car {
    let mut q = p.clone();
    q.start_gear = gear;
    let mut car = crate::sim_car::built(q);
    car.set_terrain(Arc::new(m7_physics::Flat::default()));
    car
}

/// Drive onto a left circle of `radius` at `kmh` in `gear` and hold it (6 s): the car
/// and the steering / throttle that hold it. None if it cannot.
fn steady(p: &CarParams, gear: i32, kmh: f64, radius: f64) -> Option<(Car, f64, f64)> {
    let mut car = new_car(p, gear);
    let v = kmh * KMH;
    car.set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
    let fl = car.info().full_lock_deg.abs().to_radians();
    let l = car.params().wheelbase;
    let (mut ir, mut iv, mut steer, mut thr) = (0.0, 0.0, 0.0, 0.2);
    for i in 0..6000 {
        let t = i as f64 * DT;
        let r_set = v / radius * (t / 1.5).min(1.0);
        let q = cue(&car, 1.0);
        let er = r_set - q.r;
        ir += er * DT;
        let wheel = (l * r_set / v.max(1.0)).atan() + 0.06 * er + 0.25 * ir;
        steer = (-wheel / fl).clamp(-1.0, 1.0);
        let ev = v - q.v;
        iv += ev * DT;
        thr = (0.15 + 0.4 * ev + 0.4 * iv).clamp(0.0, 1.0);
        car.step(
            DT,
            &Controls {
                steer,
                throttle: thr,
                ..Default::default()
            },
        );
        if !car.state().iter().all(|x| x.is_finite()) || q.beta.abs() > 40.0 {
            return None;
        }
    }
    Some((car, steer, thr))
}

/// The drift driver (frame of the turn), on the cue `TRACK` old. Steering: hands relaxed
/// so the front wheels follow the front axle's travel, plus his correction (a front slip
/// towards the turn, less when the body slip is above `beta_set` or growing, more when the
/// yaw rate falls short of the circle `radius`). Throttle: base plus proportional and
/// integral on the body-slip error, less for a slip growing fast. `beta_set` moves to
/// `target` at `rate` (the figure-of-eight switch).
struct DriftCtl {
    beta_set: f64,
    target: f64,
    radius: f64,
    ib: f64,
    started: bool,
    /// How fast the slip he aims for moves to the target [deg/s].
    rate: f64,
}

impl DriftCtl {
    fn new(beta_set: f64, radius: f64) -> DriftCtl {
        DriftCtl {
            beta_set,
            target: beta_set,
            radius,
            ib: 0.0,
            started: false,
            rate: 1000.0,
        }
    }
    /// Front slip towards the turn [rad] the driver aims for from the delayed cue `c`; on a
    /// wheel it is added to the front axle's direction of travel now (the castor turns the
    /// wheel there under relaxed hands: mechanical, no delay).
    fn slip(&mut self, c: &Cue) -> f64 {
        let g = GAINS;
        // The slip he aims for moves towards the target at a rate he can follow.
        if !self.started {
            self.started = true;
            self.beta_set = c.beta.min(self.target);
        }
        self.beta_set += (self.target - self.beta_set).clamp(-self.rate * DT, self.rate * DT);
        let r_set = c.v / self.radius;
        let a_f =
            g[0] - g[1] * (c.beta - self.beta_set).to_radians() - g[2] * c.beta_rate.to_radians()
                + g[3] * (r_set - c.r);
        a_f.clamp(-0.15, 0.15)
    }
    fn pedal(&mut self, c: &Cue) -> f64 {
        let g = GAINS;
        let eb = (self.beta_set - c.beta) / 10.0;
        self.ib = (self.ib + eb * DT).clamp(-0.5, 0.5);
        (g[4] + g[5] * eb + g[6] * self.ib - g[7] * c.beta_rate / 30.0).clamp(0.0, 1.0)
    }
}

/// Driver gains: steering front-slip bias [rad], body-slip, slip-rate and yaw-rate terms;
/// pedal base, body-slip, integral and slip-rate terms.
const GAINS: [f64; 8] = [0.04, 0.3, 0.15, 0.2, 0.55, 0.4, 0.3, 0.35];
/// Target body slip [deg].
const TARGET: f64 = 37.5;

/// What happened during a run.
#[derive(Clone, Copy, Debug, Default)]
pub struct Run {
    /// The manoeuvre's own pass (see each function): for the entries, a drift (body slip
    /// past 20 deg) still one at the end (15-60 deg) and never spun.
    pub drift: bool,
    /// |beta| > 90 deg or the car going backwards.
    pub spun: bool,
    pub peak_beta: f64,
    /// Time from 5 to 30 deg (infinite: 30 never reached).
    pub prog: f64,
    /// Both rears locked during the handbrake pull.
    pub rear_lock: bool,
    /// Steady part: mean and range of body slip, largest |steer| (lock fraction), mean
    /// path radius [m], mean speed [km/h].
    pub mean_beta: f64,
    pub min_beta: f64,
    pub max_beta: f64,
    pub max_steer: f64,
    pub radius: f64,
    pub kmh: f64,
    /// Recovery: time to |beta| < 5 deg after the lift starts [s] (NaN: not within 4 s).
    pub straight_t: f64,
}

#[derive(Default)]
struct Track {
    t5: Option<f64>,
    t30: Option<f64>,
    peak: f64,
    spun: bool,
    n: f64,
    sum_b: f64,
    min_b: f64,
    max_b: f64,
    max_steer: f64,
    sum_rad: f64,
    sum_v: f64,
}

impl Track {
    fn new() -> Track {
        Track {
            min_b: f64::INFINITY,
            max_b: f64::NEG_INFINITY,
            ..Default::default()
        }
    }
    /// Every tick: `b` body slip in the turn's frame [deg].
    fn tick(&mut self, car: &Car, t: f64, b: f64) {
        self.peak = self.peak.max(b);
        if self.t5.is_none() && b > 5.0 {
            self.t5 = Some(t);
        }
        if self.t30.is_none() && b > 30.0 {
            self.t30 = Some(t);
        }
        let vx = (car.chassis_pose().rotation.inverse() * car.velocity()).x;
        if b.abs() > 90.0 || vx < -0.5 || !b.is_finite() {
            self.spun = true;
        }
    }
    /// Steady-part sample.
    fn sample(&mut self, car: &Car, b: f64, steer: f64) {
        let tl = car.telemetry();
        self.n += 1.0;
        self.sum_b += b;
        self.min_b = self.min_b.min(b);
        self.max_b = self.max_b.max(b);
        self.max_steer = self.max_steer.max(steer.abs());
        self.sum_rad += tl.speed / tl.yaw_rate.abs().max(1e-3);
        self.sum_v += tl.speed;
    }
    fn run(&self) -> Run {
        let n = self.n.max(1.0);
        Run {
            spun: self.spun,
            peak_beta: self.peak,
            prog: match (self.t5, self.t30) {
                (Some(a), Some(b)) => b - a,
                _ => f64::INFINITY,
            },
            mean_beta: self.sum_b / n,
            min_beta: self.min_b,
            max_beta: self.max_b,
            max_steer: self.max_steer,
            radius: self.sum_rad / n,
            kmh: 3.6 * self.sum_v / n,
            straight_t: f64::NAN,
            ..Default::default()
        }
    }
}

/// Power-over from the steady corner: throttle to full at 3.5/s. `driver`: false = hands
/// fixed for 3.5 s (progressivity); true = the drift driver takes over 0.25 s after the cue
/// (body slip 3 deg above the steady value) and drives a 35 deg drift (5 s in all).
pub fn power_over(
    p: &CarParams,
    stick: bool,
    gear: i32,
    kmh: f64,
    radius: f64,
    driver: bool,
) -> Run {
    let Some((mut car, steer0, thr0)) = steady(p, gear, kmh, radius) else {
        return Run::default();
    };
    let b0 = beta_deg(&car);
    let mut h = Hands::new(steer0, thr0, stick);
    h.settle(&car);
    let mut ctl = DriftCtl::new(35.0, radius);
    let mut tr = Track::new();
    let mut onset: Option<f64> = None;
    let dur = if driver { 5.0 } else { 3.5 };
    let n = (dur / DT) as usize;
    for i in 0..n {
        let t = i as f64 * DT;
        let c = h.perceive(&car, 1.0);
        if driver && onset.is_none() && c.beta > b0 + 3.0 {
            onset = Some(t);
        }
        match onset {
            Some(t0) if t >= t0 + DELAY - TRACK => {
                h.aim(&car, 1.0, ctl.slip(&c));
                let u = ctl.pedal(&c);
                h.pedal_to(u, 4.0);
            }
            _ => h.pedal_to(1.0, 3.5),
        }
        car.step(DT, &h.controls(&car));
        let b = beta_deg(&car);
        tr.tick(&car, t, b);
        if tr.spun {
            break;
        }
        if t > dur - 1.5 {
            tr.sample(&car, b, h.steer);
        }
    }
    let mut r = tr.run();
    r.drift = driver && !r.spun && r.peak_beta > 20.0 && r.min_beta > 15.0 && r.max_beta < 60.0;
    r
}

/// Handbrake pull [s].
const HB_PULL: f64 = 0.35;

/// Handbrake entry: straight at `kmh` in 3rd, turn in to 30 % lock in 0.2 s and pull the
/// handbrake (0.1 s to full) for `HB_PULL`, throttle closed; the drift driver takes over
/// when the lever is released and drives a 35 deg drift on a 20 m circle (4 s in all).
/// Rears lock: both rear slip ratios below -0.5 for 50 ms of the pull.
pub fn handbrake_entry(p: &CarParams, stick: bool, kmh: f64) -> Run {
    let mut car = new_car(p, 3);
    car.set_motion(Vector3::new(kmh * KMH, 0.0, 0.0), Vector3::zeros());
    let c0 = Controls {
        throttle: 0.3,
        ..Default::default()
    };
    for _ in 0..500 {
        car.step(DT, &c0);
    }
    let mut h = Hands::new(0.0, 0.3, stick);
    let mut ctl = DriftCtl::new(35.0, 20.0);
    let mut tr = Track::new();
    let mut locked = 0.0;
    let dur = 4.0;
    for i in 0..(dur / DT) as usize {
        let t = i as f64 * DT;
        let c = h.perceive(&car, 1.0);
        if t < HB_PULL {
            h.direct = true;
            h.steer = -(t / 0.2).min(1.0) * 0.3;
            h.handbrake = (t / 0.1).min(1.0);
            h.throttle = 0.0;
        } else {
            h.handbrake = 0.0;
            h.direct = false;
            h.aim(&car, 1.0, ctl.slip(&c));
            let u = ctl.pedal(&c);
            h.pedal_to(u, 4.0);
        }
        car.step(DT, &h.controls(&car));
        let tl = car.telemetry();
        if t < HB_PULL && tl.wheels[2].kappa < -0.5 && tl.wheels[3].kappa < -0.5 {
            locked += DT;
        }
        let b = beta_deg(&car);
        tr.tick(&car, t, b);
        if tr.spun {
            break;
        }
        if t > dur - 1.5 {
            tr.sample(&car, b, h.steer);
        }
    }
    let mut r = tr.run();
    r.rear_lock = locked > 0.05;
    r.drift = !r.spun && r.peak_beta > 20.0 && r.min_beta > 15.0 && r.max_beta < 60.0;
    r
}

/// Flick (feint) entry at `kmh` in 2nd: 0.4 s right at 20 % lock, then 0.4 s left at 35 %
/// lock with the throttle closed, then full throttle; the drift driver takes over at the
/// slip cue and drives a 35 deg drift on a 20 m circle.
pub fn flick_entry(p: &CarParams, stick: bool, kmh: f64) -> Run {
    let mut car = new_car(p, 2);
    car.set_motion(Vector3::new(kmh * KMH, 0.0, 0.0), Vector3::zeros());
    let c0 = Controls {
        throttle: 0.4,
        ..Default::default()
    };
    for _ in 0..500 {
        car.step(DT, &c0);
    }
    let mut h = Hands::new(0.0, 0.4, stick);
    let mut ctl = DriftCtl::new(35.0, 20.0);
    let mut tr = Track::new();
    let mut onset = None;
    let dur = 5.0;
    let rate = HAND_RATE_DEG_S / HAND_LOCK_DEG;
    for i in 0..(dur / DT) as usize {
        let t = i as f64 * DT;
        let c = h.perceive(&car, 1.0);
        if onset.is_none() && t > 0.8 && c.beta > 8.0 {
            onset = Some(t);
        }
        h.direct = !onset.is_some_and(|t0| t >= t0 + DELAY - TRACK);
        if !h.direct {
            h.aim(&car, 1.0, ctl.slip(&c));
            let u = ctl.pedal(&c);
            h.pedal_to(u, 4.0);
        } else {
            let target = if t < 0.4 {
                0.2
            } else if t < 0.8 {
                -0.35
            } else {
                -0.35
            };
            h.steer += (target - h.steer).clamp(-rate * DT, rate * DT);
            if t < 0.8 {
                h.pedal_to(0.0, 8.0);
            } else {
                h.pedal_to(1.0, 3.5);
            }
        }
        car.step(DT, &h.controls(&car));
        let b = beta_deg(&car);
        tr.tick(&car, t, b);
        if tr.spun {
            break;
        }
        if t > dur - 1.5 {
            tr.sample(&car, b, h.steer);
        }
    }
    let mut r = tr.run();
    r.drift = !r.spun && r.peak_beta > 20.0 && r.min_beta > 15.0 && r.max_beta < 60.0;
    r
}

/// A drift set up directly: body slip 20 deg, the circle's yaw rate, wheels rolling
/// freely, the front wheels along the front axle's travel, throttle 0.6; then the drift
/// driver for 3 s.
fn est_drift(
    p: &CarParams,
    stick: bool,
    gear: i32,
    kmh: f64,
    radius: f64,
) -> Option<(Car, Hands, DriftCtl)> {
    let mut car = new_car(p, gear);
    let v = kmh * KMH;
    let b0 = 20f64.to_radians();
    car.set_motion(
        Vector3::new(v * b0.cos(), 0.0, v * b0.sin()),
        Vector3::new(0.0, v / radius, 0.0),
    );
    let fl = car.info().full_lock_deg.abs().to_radians();
    let steer0 = (-(cue(&car, 1.0).front_dir + 0.03) / fl).clamp(-1.0, 1.0);
    let mut h = Hands::new(steer0, 0.6, stick);
    h.settle(&car);
    let mut ctl = DriftCtl::new(TARGET, radius);
    for _ in 0..(3.0 / DT) as usize {
        let c = h.perceive(&car, 1.0);
        h.aim(&car, 1.0, ctl.slip(&c));
        let u = ctl.pedal(&c);
        h.pedal_to(u, 4.0);
        car.step(DT, &h.controls(&car));
        let b = beta_deg(&car);
        if !b.is_finite() || b.abs() > 90.0 {
            return None;
        }
    }
    let b = beta_deg(&car);
    (15.0..60.0).contains(&b).then_some((car, h, ctl))
}

/// Hold: the drift set up directly, the driver on the throttle (PI) for 2.5 s, then the
/// pedal held at `pedal` (None: PI throughout) for `hold` s; the steady part is the held
/// time. Held: no spin, body slip 25-50 deg throughout, mean 30-45, under 95 % lock.
pub fn hold(
    p: &CarParams,
    stick: bool,
    gear: i32,
    kmh: f64,
    radius: f64,
    pedal: Option<f64>,
    hold: f64,
) -> Run {
    let Some((mut car, mut h, mut ctl)) = est_drift(p, stick, gear, kmh, radius) else {
        return Run {
            spun: true,
            ..Default::default()
        };
    };
    let mut tr = Track::new();
    let dur = 2.5 + hold;
    for i in 0..(dur / DT) as usize {
        let t = i as f64 * DT;
        let c = h.perceive(&car, 1.0);
        h.aim(&car, 1.0, ctl.slip(&c));
        let u = match pedal {
            Some(u) if t > 2.5 => u,
            _ => ctl.pedal(&c),
        };
        h.pedal_to(u, 4.0);
        car.step(DT, &h.controls(&car));
        let b = beta_deg(&car);
        tr.tick(&car, t, b);
        if tr.spun || car.telemetry().speed < 3.0 {
            tr.spun |= car.telemetry().speed < 3.0;
            break;
        }
        if t > 2.5 {
            tr.sample(&car, b, h.steer);
        }
    }
    let mut r = tr.run();
    r.drift = !r.spun
        && r.min_beta >= 25.0
        && r.max_beta <= 50.0
        && (30.0..=45.0).contains(&r.mean_beta)
        && r.max_steer < 0.95;
    r
}

/// Fixed-pedal holds over 0.30..1.00 (steps of 0.05): the pedals that held, and the width
/// of the widest contiguous band of them.
pub fn band(p: &CarParams, stick: bool, gear: i32, kmh: f64, radius: f64) -> (Vec<f64>, f64) {
    let us: Vec<f64> = (0..15).map(|k| 0.3 + 0.05 * k as f64).collect();
    let ok: Vec<bool> = std::thread::scope(|sc| {
        let hs: Vec<_> = us
            .iter()
            .map(|&u| sc.spawn(move || hold(p, stick, gear, kmh, radius, Some(u), 8.0).drift))
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let (mut best, mut run) = (0, 0);
    let mut held = Vec::new();
    for (k, &o) in ok.iter().enumerate() {
        if o {
            held.push(us[k]);
            run += 1;
            best = best.max(run);
        } else {
            run = 0;
        }
    }
    (held, best as f64 * 0.05)
}

/// Figure of eight: through the swing he lifts to this pedal until he sees the slip past
/// this value on the new side [deg].
const SWING_PEDAL: f64 = 0.2;
const LIFT_TO: f64 = 0.0;

/// Figure of eight: the left drift driven 2 s, then the driver switches to a right drift
/// on a circle of the same radius: is a right drift established (> 20 deg) and held to the
/// end (5 s) without a spin. The steady part is the last 1.5 s.
pub fn figure_eight(p: &CarParams, stick: bool, gear: i32, kmh: f64, radius: f64) -> Run {
    let Some((mut car, mut h, mut ctl)) = est_drift(p, stick, gear, kmh, radius) else {
        return Run {
            spun: true,
            ..Default::default()
        };
    };
    let mut tr = Track::new();
    let t_sw = 2.0;
    let dur = t_sw + 5.0;
    let mut dir = 1.0;
    let mut reached = false;
    let mut swing = false;
    for i in 0..(dur / DT) as usize {
        let t = i as f64 * DT;
        if t >= t_sw && dir > 0.0 {
            // The switch: the slip he aims for swings from this side's to the other's at
            // a pace he can follow.
            dir = -1.0;
            ctl.ib = 0.0;
            ctl.started = false;
            ctl.rate = 40.0;
            swing = true;
        }
        let c = h.perceive(&car, dir);
        h.aim(&car, dir, ctl.slip(&c));
        let u = ctl.pedal(&c);
        // Through the swing he lifts and lets the car roll over; back on the throttle
        // once he sees the slip through zero.
        swing &= c.beta < LIFT_TO;
        h.pedal_to(if swing { SWING_PEDAL } else { u }, 4.0);
        car.step(DT, &h.controls(&car));
        let b = dir * beta_deg(&car);
        if t >= t_sw {
            reached |= b > 20.0;
            // The flick through zero slip is part of the manoeuvre; a spin is the car
            // going round (|beta| > 90 deg) or backwards.
            tr.tick(&car, t - t_sw, b.abs().min(89.0) * b.signum());
            let vx = (car.chassis_pose().rotation.inverse() * car.velocity()).x;
            if beta_deg(&car).abs() > 90.0 || vx < -0.5 {
                tr.spun = true;
                break;
            }
            if t > dur - 1.5 {
                tr.sample(&car, b, h.steer);
            }
        } else if beta_deg(&car).abs() > 90.0 {
            tr.spun = true;
            break;
        }
    }
    let mut r = tr.run();
    r.drift = reached && !r.spun && r.min_beta > 15.0 && r.max_beta < 60.0;
    r
}

/// Recovery: the drift driven 2 s, then the throttle eased to zero over 1 s and
/// the driver steering along the path (front wheels along the front axle's travel, no
/// slip term): time to |beta| < 5 deg, no spin within 4 s, the slip never more than
/// 10 deg the other way (no snap back).
pub fn recover(p: &CarParams, stick: bool, gear: i32, kmh: f64, radius: f64) -> Run {
    let Some((mut car, mut h, mut ctl)) = est_drift(p, stick, gear, kmh, radius) else {
        return Run {
            spun: true,
            ..Default::default()
        };
    };
    let mut tr = Track::new();
    let t_lift = 2.0;
    let mut straight = f64::NAN;
    let mut snap = false;
    for i in 0..((t_lift + 4.0) / DT) as usize {
        let t = i as f64 * DT;
        let c = h.perceive(&car, 1.0);
        if t < t_lift {
            h.aim(&car, 1.0, ctl.slip(&c));
            let u = ctl.pedal(&c);
            h.pedal_to(u, 4.0);
        } else {
            h.aim(&car, 1.0, 0.0);
            h.pedal_to(0.0, 1.0);
        }
        car.step(DT, &h.controls(&car));
        let b = beta_deg(&car);
        tr.tick(&car, t, b);
        if tr.spun {
            break;
        }
        if t >= t_lift {
            snap |= b < -10.0;
            if straight.is_nan() && b.abs() < 5.0 {
                straight = t - t_lift;
            }
        }
    }
    let mut r = tr.run();
    r.straight_t = straight;
    r.drift = !r.spun && !snap && straight <= 3.0;
    r
}

/// Gears and circles for the hold, figure-of-eight and recovery tests.
pub const HOLD_CASES: [(i32, f64, f64); 2] = [(2, 50.0, 20.0), (3, 70.0, 35.0)];

#[derive(Clone, Debug, Default)]
pub struct DriftMetrics {
    /// Power-over, hands fixed (progressivity) and with the driver: 1st R 10, 2nd R 20.
    pub power_fixed: [Run; 2],
    pub power_driver: [Run; 2],
    /// Handbrake entry at 60 / 80 km/h, flick entry at 65 km/h.
    pub handbrake: [Run; 2],
    pub flick: Run,
    /// Per HOLD_CASES: PI-pedal hold (8 s), fixed-pedal band, figure of eight, recovery.
    pub hold: [Run; 2],
    pub band: [(Vec<f64>, f64); 2],
    pub eight: [Run; 2],
    pub recover: [Run; 2],
}

pub const POWER_CASES: [(i32, f64, f64); 2] = [(1, 30.0, 10.0), (2, 50.0, 20.0)];

pub fn metrics(p: &CarParams, stick: bool) -> DriftMetrics {
    let mut m = DriftMetrics::default();
    std::thread::scope(|sc| {
        let pf: Vec<_> = POWER_CASES
            .iter()
            .map(|&(g, v, r)| sc.spawn(move || power_over(p, stick, g, v, r, false)))
            .collect();
        let pd: Vec<_> = POWER_CASES
            .iter()
            .map(|&(g, v, r)| sc.spawn(move || power_over(p, stick, g, v, r, true)))
            .collect();
        let hb: Vec<_> = [60.0, 80.0]
            .iter()
            .map(|&v| sc.spawn(move || handbrake_entry(p, stick, v)))
            .collect();
        let fl = sc.spawn(move || flick_entry(p, stick, 65.0));
        let ho: Vec<_> = HOLD_CASES
            .iter()
            .map(|&(g, v, r)| sc.spawn(move || hold(p, stick, g, v, r, None, 8.0)))
            .collect();
        let ei: Vec<_> = HOLD_CASES
            .iter()
            .map(|&(g, v, r)| sc.spawn(move || figure_eight(p, stick, g, v, r)))
            .collect();
        let re: Vec<_> = HOLD_CASES
            .iter()
            .map(|&(g, v, r)| sc.spawn(move || recover(p, stick, g, v, r)))
            .collect();
        for (k, h) in pf.into_iter().enumerate() {
            m.power_fixed[k] = h.join().unwrap();
        }
        for (k, h) in pd.into_iter().enumerate() {
            m.power_driver[k] = h.join().unwrap();
        }
        for (k, h) in hb.into_iter().enumerate() {
            m.handbrake[k] = h.join().unwrap();
        }
        m.flick = fl.join().unwrap();
        for (k, h) in ho.into_iter().enumerate() {
            m.hold[k] = h.join().unwrap();
        }
        for (k, h) in ei.into_iter().enumerate() {
            m.eight[k] = h.join().unwrap();
        }
        for (k, h) in re.into_iter().enumerate() {
            m.recover[k] = h.join().unwrap();
        }
    });
    for (k, &(g, v, r)) in HOLD_CASES.iter().enumerate() {
        m.band[k] = band(p, stick, g, v, r);
    }
    m
}

fn yn(b: bool) -> &'static str {
    if b {
        "yes"
    } else {
        "NO"
    }
}

pub fn table(names: &[&str], ms: &[DriftMetrics]) -> String {
    let mut o = format!("{:<56}", "drift metric");
    for n in names {
        let _ = write!(o, " {:>18}", n);
    }
    o.push('\n');
    let mut row = |label: &str, f: &dyn Fn(&DriftMetrics) -> String| {
        let _ = write!(o, "{label:<56}");
        for m in ms {
            let _ = write!(o, " {:>18}", f(m));
        }
        o.push('\n');
    };
    for (k, (g, v, r)) in POWER_CASES.iter().enumerate() {
        row(
            &format!("power-over {g}: {v:.0} km/h R{r:.0}, fixed: peak beta / 5-30 [s]"),
            &|m| {
                format!(
                    "{:.0} / {:.2}",
                    m.power_fixed[k].peak_beta, m.power_fixed[k].prog
                )
            },
        );
        row(
            &format!("power-over {g}, driver: drift / mean beta / no spin"),
            &|m| {
                format!(
                    "{} / {:.0} / {}",
                    yn(m.power_driver[k].drift),
                    m.power_driver[k].mean_beta,
                    yn(!m.power_driver[k].spun)
                )
            },
        );
    }
    for (k, v) in [60, 80].into_iter().enumerate() {
        row(
            &format!("handbrake entry {v} km/h: rears lock / drift / peak beta"),
            &|m| {
                format!(
                    "{} / {} / {:.0}",
                    yn(m.handbrake[k].rear_lock),
                    yn(m.handbrake[k].drift),
                    m.handbrake[k].peak_beta
                )
            },
        );
    }
    row("flick entry 65 km/h 2nd: drift / peak beta / mean", &|m| {
        format!(
            "{} / {:.0} / {:.0}",
            yn(m.flick.drift),
            m.flick.peak_beta,
            m.flick.mean_beta
        )
    });
    for (k, (g, v, r)) in HOLD_CASES.iter().enumerate() {
        row(
            &format!("hold {g}: {v:.0} km/h R{r:.0}, PI 8 s: held / beta min-max"),
            &|m| {
                format!(
                    "{} / {:.0}-{:.0}",
                    yn(m.hold[k].drift),
                    m.hold[k].min_beta,
                    m.hold[k].max_beta
                )
            },
        );
        row(
            &format!("hold {g}: lock used [frac] / radius [m] / km/h"),
            &|m| {
                format!(
                    "{:.2} / {:.0} / {:.0}",
                    m.hold[k].max_steer, m.hold[k].radius, m.hold[k].kmh
                )
            },
        );
        row(&format!("hold {g}: fixed-pedal band (width)"), &|m| {
            let (h, w) = &m.band[k];
            if h.is_empty() {
                "none".to_string()
            } else {
                format!("{:.2}-{:.2} ({:.2})", h[0], h[h.len() - 1], w)
            }
        });
        row(
            &format!("figure of eight {g}: caught / beta min-max after"),
            &|m| {
                format!(
                    "{} / {:.0}-{:.0}",
                    yn(m.eight[k].drift),
                    m.eight[k].min_beta,
                    m.eight[k].max_beta
                )
            },
        );
        row(
            &format!("recovery {g}: gentle lift straightens / time [s]"),
            &|m| {
                format!(
                    "{} / {:.2}",
                    yn(m.recover[k].drift),
                    m.recover[k].straight_t
                )
            },
        );
    }
    o
}

/// The built-in `drift` setup as full parameters.
pub fn drift_setup() -> CarParams {
    crate::control::setup_from_json(
        "drift",
        crate::control::builtin_setup("drift").expect("drift built-in"),
    )
    .unwrap()
    .0
}

/// `name=value ...` changes on the default (the 2.0 engine kept).
fn with(spec: &str) -> CarParams {
    let mut p = crate::cars::CarKind::Scheggia.params();
    for kv in spec.split_whitespace() {
        let (k, v) = kv.split_once('=').expect("name=value");
        let t = crate::tuning::find(k).unwrap_or_else(|| panic!("unknown tunable {k}"));
        (t.set)(&mut p, v.parse().expect("number"));
    }
    p
}

/// Default against `drift` and the `PROBE="name=value ...; ..."` setups.
#[test]
#[ignore]
fn drift_eval_report() {
    let mut ps = vec![crate::cars::CarKind::Scheggia.params()];
    let mut names = vec!["default".to_string()];
    if crate::control::builtin_setup("drift").is_some() {
        ps.push(drift_setup());
        names.push("drift".into());
    }
    for g in std::env::var("PROBE")
        .unwrap_or_default()
        .split(';')
        .filter(|g| !g.trim().is_empty())
    {
        ps.push(with(g));
        names.push(format!("#{}", names.len()));
        println!("#{}: {}", names.len() - 1, g.trim());
    }
    let ms: Vec<DriftMetrics> = std::thread::scope(|sc| {
        let hs: Vec<_> = ps
            .iter()
            .map(|p| sc.spawn(move || metrics(p, false)))
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    println!(
        "{}",
        table(&names.iter().map(|s| s.as_str()).collect::<Vec<_>>(), &ms)
    );
}

/// The built-in `drift` setup drifts where the default does not (headless, the driver
/// model above): a power-over in 2nd that builds slowly (5 to 30 deg in more than 1 s with
/// the hands fixed) and that the driver turns into a drift without a spin; a handbrake
/// entry at 60 and 80 km/h that rotates the car past 30 deg without a spin; a 30-45 deg
/// drift held 8 s on the 20 m circle in 2nd with the driver's pedal and over a fixed-pedal
/// band at least 0.3 wide; a gentle lift that straightens it without a spin or a snap.
#[test]
fn drift_setup_drifts() {
    let p = drift_setup();
    let def = crate::cars::CarKind::Scheggia.params();
    let (g, v, r) = HOLD_CASES[0];
    let (pg, pv, pr) = POWER_CASES[1];
    let (fixed, driver, hb60, hb80, held, held_def, (pedals, width), rec) =
        std::thread::scope(|sc| {
            let fixed = sc.spawn(|| power_over(&p, false, pg, pv, pr, false));
            let driver = sc.spawn(|| power_over(&p, false, pg, pv, pr, true));
            let hb60 = sc.spawn(|| handbrake_entry(&p, false, 60.0));
            let hb80 = sc.spawn(|| handbrake_entry(&p, false, 80.0));
            let held = sc.spawn(|| hold(&p, false, g, v, r, None, 8.0));
            let held_def = sc.spawn(|| hold(&def, false, g, v, r, None, 8.0));
            let rec = sc.spawn(|| recover(&p, false, g, v, r));
            let band = band(&p, false, g, v, r);
            (
                fixed.join().unwrap(),
                driver.join().unwrap(),
                hb60.join().unwrap(),
                hb80.join().unwrap(),
                held.join().unwrap(),
                held_def.join().unwrap(),
                band,
                rec.join().unwrap(),
            )
        });
    println!("power-over fixed {fixed:?}\npower-over driver {driver:?}\nhandbrake 60 {hb60:?}\nhandbrake 80 {hb80:?}");
    println!("hold {held:?}\nhold (default) {held_def:?}\nband {pedals:?} ({width:.2})\nrecovery {rec:?}");
    assert!(
        fixed.prog > 1.0 && fixed.peak_beta > 30.0,
        "power-over: progressive and reaching 30 deg"
    );
    assert!(
        !driver.spun && driver.peak_beta > 25.0,
        "power-over with the driver: a slide, no spin"
    );
    for hb in [hb60, hb80] {
        assert!(
            !hb.spun && hb.peak_beta > 30.0,
            "handbrake entry rotates the car without a spin"
        );
    }
    assert!(held.drift, "drift held 8 s on the circle");
    assert!(
        !held_def.drift,
        "the default does not hold it (not enough lock)"
    );
    assert!(width >= 0.3, "fixed-pedal band {width:.2}");
    assert!(rec.drift, "a gentle lift straightens it");
}

/// `drift_setup_drifts` with the same driver on a gamepad stick through the game's stick
/// law (the stick sets the front slip angle) instead of a wheel. Report only (ignored, no
/// assertions): this driver model was tuned on a wheel, where the castor puts the wheel
/// along the front axle's path with no lag; through the stick law that happens at the
/// servo's 12 /s, and with that lag the driver does not hold the slide, with the stick law
/// as it was before the speed schedule as well as now (the two are the same below 59 km/h
/// forward speed). The power-over does not start at all on the stick: holding the stick
/// keeps the front slip angle, so the front wheels follow the tail out by themselves.
#[test]
#[ignore]
fn drift_stick_report() {
    let p = drift_setup();
    let (g, v, r) = HOLD_CASES[0];
    let (pg, pv, pr) = POWER_CASES[1];
    let (driver, hb60, hb80, held, rec) = std::thread::scope(|sc| {
        let driver = sc.spawn(|| power_over(&p, true, pg, pv, pr, true));
        let hb60 = sc.spawn(|| handbrake_entry(&p, true, 60.0));
        let hb80 = sc.spawn(|| handbrake_entry(&p, true, 80.0));
        let held = sc.spawn(|| hold(&p, true, g, v, r, None, 8.0));
        let rec = recover(&p, true, g, v, r);
        (
            driver.join().unwrap(),
            hb60.join().unwrap(),
            hb80.join().unwrap(),
            held.join().unwrap(),
            rec,
        )
    });
    println!("stick: power-over driver {driver:?}\nhandbrake 60 {hb60:?}\nhandbrake 80 {hb80:?}\nhold {held:?}\nrecovery {rec:?}");
}

/// Knife-edge: each `drift` value 10 % either side (within its range) keeps the
/// `drift_setup_drifts` results (ignored: about a minute).
#[test]
#[ignore]
fn drift_setup_knife_edge() {
    let doc: serde_json::Value =
        serde_json::from_str(crate::control::builtin_setup("drift").unwrap()).unwrap();
    let mut flips = Vec::new();
    for (k, x) in doc["values"].as_object().unwrap() {
        let t = crate::tuning::find(k).unwrap();
        for f in [0.9, 1.1] {
            let y = (x.as_f64().unwrap() * f).clamp(t.min, t.max);
            if (y - x.as_f64().unwrap()).abs() < 1e-9 {
                println!("{k}: {y} is the range limit, skipped");
                continue;
            }
            let mut p = drift_setup();
            (t.set)(&mut p, y);
            let (g, v, r) = HOLD_CASES[0];
            let (pg, pv, pr) = POWER_CASES[1];
            let fixed = power_over(&p, false, pg, pv, pr, false);
            let driver = power_over(&p, false, pg, pv, pr, true);
            let hb: Vec<Run> = [60.0, 80.0]
                .iter()
                .map(|&s| handbrake_entry(&p, false, s))
                .collect();
            let held = hold(&p, false, g, v, r, None, 8.0);
            let (_, width) = band(&p, false, g, v, r);
            let rec = recover(&p, false, g, v, r);
            let ok = [
                fixed.prog > 1.0 && fixed.peak_beta > 30.0,
                !driver.spun && driver.peak_beta > 25.0,
                hb.iter().all(|h| !h.spun && h.peak_beta > 30.0),
                held.drift,
                width >= 0.3,
                rec.drift,
            ];
            println!(
                "{k} = {y}: {ok:?} (hold {:.0}-{:.0}, band {width:.2}, lock {:?})",
                held.min_beta,
                held.max_beta,
                hb.iter().map(|h| h.rear_lock).collect::<Vec<_>>()
            );
            if ok.iter().any(|o| !o) {
                flips.push(format!("{k} = {y}: {ok:?}"));
            }
        }
    }
    assert!(flips.is_empty(), "{flips:?}");
}
