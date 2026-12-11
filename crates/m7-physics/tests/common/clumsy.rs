//! "Clumsy human" scenarios, modelled on a G29 drive log (direct steering, no aids):
//! the throttle is used as a switch and the steering corrections are slow and late.
//!
//! Driver: pedal 0 → 1 in 0.15 s, held, then lifted to 0 in 0.2 s. The hands hold the
//! steady steering until 0.35 s after |body slip| first passes 5°, then aim the road wheels
//! at the steady angle minus `gain` × body slip (opposite lock proportional to slip), with
//! the hand wheel limited to 0.5 of full lock per second. All turns are LEFT; body slip
//! β is positive with the tail out.
#![allow(dead_code)]

use super::handling::{params_for, steady, Case, Eng};
use super::{sideslip_deg, DT};
use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarParams, Controls};

#[derive(Clone, Copy, Debug)]
pub struct Clumsy {
    /// Pedal rise / fall times [s].
    pub up: f64,
    pub down: f64,
    /// Reaction after |β| first exceeds 5° [s].
    pub react: f64,
    /// Hand-wheel rate [fraction of full lock per s].
    pub rate: f64,
    /// Road-wheel opposite lock per unit body slip [rad/rad].
    pub gain: f64,
}

impl Default for Clumsy {
    fn default() -> Clumsy {
        // CL_RATE / CL_REACT / CL_GAIN override for studies (what driver would catch it).
        let env = |k: &str, d: f64| std::env::var(k).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
        Clumsy { up: 0.15, down: 0.2, react: env("CL_REACT", 0.35), rate: env("CL_RATE", 0.5), gain: env("CL_GAIN", 1.0) }
    }
}

/// Outcome of one scenario.
#[derive(Clone, Copy, Debug, Default)]
pub struct Out {
    pub ok: bool,
    pub steady_g: f64,
    pub steady_beta: f64,
    /// Times β first passes +5° and +30° (relative to the throttle step) [s].
    pub t5: Option<f64>,
    pub t30: Option<f64>,
    /// Extremes of β after the throttle step [deg].
    pub peak: f64,
    pub min: f64,
    pub final_beta: f64,
    pub final_yaw: f64,
    pub spun: bool,
}

impl Out {
    pub fn prog(&self) -> f64 {
        match (self.t5, self.t30) {
            (Some(a), Some(b)) => b - a,
            _ => f64::INFINITY,
        }
    }
    pub fn max_abs(&self) -> f64 {
        self.peak.max(-self.min)
    }
    /// Recovered: did not spin and ends below 10° body slip.
    pub fn recovered(&self) -> bool {
        self.ok && !self.spun && self.final_beta.abs() < 10.0
    }
    /// Caught: recovered without passing 35° either way.
    pub fn caught(&self) -> bool {
        self.recovered() && self.max_abs() < 35.0
    }
}

/// Pedal schedule: rises at `t0`, held `hold` s at 1.0, then lifted.
fn pedal(d: &Clumsy, t: f64, t0: f64, hold: f64, base: f64) -> f64 {
    if t < t0 {
        return base;
    }
    let s = t - t0;
    let rise = d.up * (1.0 - base);
    if s < rise {
        base + s / d.up
    } else if s < rise + hold {
        1.0
    } else {
        (1.0 - (s - rise - hold) / d.down).max(0.0)
    }
}

/// The clumsy driver's hands. `ref_left` is the road-wheel angle the corner needs (left
/// positive, rad); returns the new steering command.
struct Hands {
    steer: f64,
    cue_at: Option<f64>,
}

impl Hands {
    fn update(&mut self, d: &Clumsy, car: &Car, t: f64, beta: f64, ref_steer: f64, fixed: bool) -> f64 {
        if self.cue_at.is_none() && beta.abs() > 5.0 {
            self.cue_at = Some(t);
        }
        if fixed {
            return self.steer;
        }
        if let Some(tc) = self.cue_at {
            if t - tc >= d.react {
                let fl = car.info().full_lock_deg.to_radians();
                // Steering sign: steer > 0 turns right. Opposite lock to a positive β
                // (tail out right in a left turn) steers right.
                let target = (ref_steer + d.gain * beta.to_radians() / fl).clamp(-1.0, 1.0);
                self.steer += (target - self.steer).clamp(-d.rate * DT, d.rate * DT);
            }
        }
        self.steer
    }
}

fn record(o: &mut Out, car: &Car, t: f64) -> bool {
    if !car.state().iter().all(|x| x.is_finite()) {
        o.ok = false;
        o.spun = true;
        return false;
    }
    let b = sideslip_deg(car);
    o.peak = o.peak.max(b);
    o.min = o.min.min(b);
    for (lvl, slot) in [(5.0, &mut o.t5), (30.0, &mut o.t30)] {
        if slot.is_none() && b > lvl {
            *slot = Some(t);
        }
    }
    if b.abs() > 75.0 {
        o.spun = true;
    }
    o.final_beta = b;
    o.final_yaw = car.angular_velocity().y;
    true
}

/// Radius for a steady lateral acceleration `g` at `kmh`.
pub fn radius_for(kmh: f64, g: f64) -> f64 {
    (kmh / 3.6).powi(2) / (g * 9.81)
}

/// Steady corner, then the throttle step (held `hold` s); `fixed` keeps the hands still.
pub fn corner(base: &CarParams, eng: Eng, gear: i32, kmh: f64, g: f64, hold: f64, d: &Clumsy, fixed: bool, dur: f64) -> Out {
    let c = Case { eng, gear, kmh, radius: radius_for(kmh, g) };
    let Some(s) = steady(base, &c) else { return Out::default() };
    let mut car = s.car;
    let mut o = Out { ok: true, steady_g: s.lat_g, steady_beta: s.beta, ..Default::default() };
    let mut h = Hands { steer: s.steer, cue_at: None };
    let n = (dur / DT) as usize;
    for i in 0..n {
        let t = i as f64 * DT;
        let b = sideslip_deg(&car);
        let steer = h.update(d, &car, t, b, s.steer, fixed);
        // hold < 0: the foot stays flat until |hold| s after the 5° cue (at most 3 s).
        let hold_s = if hold >= 0.0 { hold } else { h.cue_at.map(|tc| tc - d.up + -hold).unwrap_or(3.0).min(3.0) };
        let thr = pedal(d, t, 0.0, hold_s, s.throttle);
        car.step(DT, &Controls { steer, throttle: thr, ..Default::default() });
        if std::env::var("TRACE").is_ok() && i % 50 == 0 {
            trace(&car, t, steer, thr);
        }
        if !record(&mut o, &car, t) {
            break;
        }
    }
    o
}

/// Case 1: 1st gear at ~1.15 g, floored until the engine is near the limiter with the
/// inside rear spinning, then an upshift to 2nd with the throttle still flat; held 1.0 s
/// after the shift, then lifted. The clumsy driver catches.
pub fn upshift(base: &CarParams, eng: Eng, d: &Clumsy) -> Out {
    let c = Case { eng, gear: 1, kmh: 38.0, radius: radius_for(38.0, 1.1) };
    let Some(s) = steady(base, &c) else { return Out::default() };
    let mut car = s.car;
    let mut o = Out { ok: true, steady_g: s.lat_g, steady_beta: s.beta, ..Default::default() };
    let mut h = Hands { steer: s.steer, cue_at: None };
    let limiter = car.params().engine.limiter_rpm;
    let mut shift_at: Option<f64> = None;
    let n = (6.0 / DT) as usize;
    for i in 0..n {
        let t = i as f64 * DT;
        let b = sideslip_deg(&car);
        let steer = h.update(d, &car, t, b, s.steer, false);
        let mut ctl = Controls { steer, ..Default::default() };
        let rpm = car.telemetry().rpm;
        if shift_at.is_none() && (rpm > limiter - 300.0 || t > 2.0) {
            shift_at = Some(t);
            ctl.shift_up = true;
        }
        ctl.throttle = match shift_at {
            None => pedal(d, t, 0.0, 10.0, s.throttle),
            Some(ts) => pedal(d, t, 0.0, ts + 1.0, s.throttle),
        };
        car.step(DT, &ctl);
        if std::env::var("TRACE").is_ok() && i % 25 == 0 && t > 0.0 {
            trace(&car, t, ctl.steer, ctl.throttle);
        }
        if !record(&mut o, &car, t) {
            break;
        }
    }
    o
}

/// Case 2: 2nd gear, 34 km/h, 1.0 g; throttle flat for 2.0 s while the clumsy driver
/// countersteers in proportion to the slip (the pendulum: does the reverse swing snap?).
pub fn pendulum(base: &CarParams, eng: Eng, d: &Clumsy) -> Out {
    corner(base, eng, 2, 34.0, 1.0, 2.0, d, false, 6.0)
}

/// Case 3: rolling at 7 km/h in 1st, floored: wheelspin to the limiter, upshift to 2nd
/// flat, accelerate straight with the rears spinning to 37 km/h, then turn in to 0.3 lock
/// (left) at 1 lock/s with the throttle still flat for 1.0 s, then lift. Clumsy catch.
pub fn launch(base: &CarParams, eng: Eng, d: &Clumsy) -> Out {
    let mut p = params_for(base, &Case { eng, gear: 1, kmh: 0.0, radius: 1.0 });
    p.start_gear = 1;
    let mut car = Car::new(p);
    let v0 = 7.0 / 3.6;
    car.set_motion(Vector3::new(v0, 0.0, 0.0), Vector3::zeros());
    let limiter = car.params().engine.limiter_rpm;
    let mut o = Out { ok: true, ..Default::default() };
    let mut h = Hands { steer: 0.0, cue_at: None };
    let mut shifted = false;
    let mut turn_at: Option<f64> = None;
    let n = (12.0 / DT) as usize;
    for i in 0..n {
        let t = i as f64 * DT;
        let mut ctl = Controls::default();
        if !shifted && car.telemetry().rpm > limiter - 200.0 {
            shifted = true;
            ctl.shift_up = true;
        }
        let spd = car.telemetry().speed * 3.6;
        if turn_at.is_none() && shifted && car.gear() == 2 && spd >= 37.0 {
            turn_at = Some(t);
        }
        let b = sideslip_deg(&car);
        match turn_at {
            None => {
                ctl.throttle = (t / d.up).min(1.0);
                ctl.steer = 0.0;
                if t > 8.0 {
                    o.ok = false;
                    return o;
                }
            }
            Some(ta) => {
                let s = t - ta;
                let r = (-0.3 * (s / 0.3).min(1.0)).max(-0.3);
                if h.cue_at.is_none() {
                    h.steer = r;
                }
                let steer = h.update(d, &car, s, b, r, false);
                ctl.steer = steer;
                ctl.throttle = if s < 1.0 { 1.0 } else { (1.0 - (s - 1.0) / d.down).max(0.0) };
                if s > 5.0 {
                    break;
                }
            }
        }
        car.step(DT, &ctl);
        if turn_at.is_some() {
            let s = t - turn_at.unwrap();
            if !record(&mut o, &car, s) {
                break;
            }
        }
    }
    o
}

pub const SPEEDS: [f64; 5] = [30.0, 35.0, 40.0, 45.0, 50.0];

/// The whole grid.
#[derive(Clone, Debug, Default)]
pub struct Grid {
    /// Per speed: clumsy driver in 2nd (1 s stab), clumsy with the foot flat until 0.5 s
    /// after the cue, hands-fixed 3 s flat in 2nd, clumsy in 1st.
    pub g2: Vec<Out>,
    pub late2: Vec<Out>,
    pub fixed2: Vec<Out>,
    pub g1: Vec<Out>,
    /// 1.15 g variant in 2nd (clumsy).
    pub g2hi: Vec<Out>,
    pub up: Out,
    pub pend: Out,
    pub launch: Out,
    /// 1.6 l engine, clumsy, 2nd.
    pub small_engine: Vec<Out>,
}

pub fn grid(p: &CarParams) -> Grid {
    let d = Clumsy::default();
    std::thread::scope(|sc| {
        let mut hs = Vec::new();
        for &v in &SPEEDS {
            hs.push(sc.spawn(move || corner(p, Eng::L20, 2, v, 1.0, 1.0, &d, false, 5.0)));
            hs.push(sc.spawn(move || corner(p, Eng::L20, 2, v, 1.0, 3.0, &d, true, 3.5)));
            hs.push(sc.spawn(move || corner(p, Eng::L20, 2, v, 1.0, -0.5, &d, false, 6.0)));
            hs.push(sc.spawn(move || corner(p, Eng::L20, 1, v, 1.0, 1.0, &d, false, 5.0)));
            hs.push(sc.spawn(move || corner(p, Eng::L20, 2, v, 1.15, 1.0, &d, false, 5.0)));
            hs.push(sc.spawn(move || corner(p, Eng::L16, 2, v, 1.0, 1.0, &d, false, 5.0)));
        }
        let a = sc.spawn(move || upshift(p, Eng::L20, &d));
        let b = sc.spawn(move || pendulum(p, Eng::L20, &d));
        let c = sc.spawn(move || launch(p, Eng::L20, &d));
        let r: Vec<Out> = hs.into_iter().map(|h| h.join().unwrap()).collect();
        let mut g = Grid::default();
        for k in 0..SPEEDS.len() {
            g.g2.push(r[6 * k]);
            g.fixed2.push(r[6 * k + 1]);
            g.late2.push(r[6 * k + 2]);
            g.g1.push(r[6 * k + 3]);
            g.g2hi.push(r[6 * k + 4]);
            g.small_engine.push(r[6 * k + 5]);
        }
        g.up = a.join().unwrap();
        g.pend = b.join().unwrap();
        g.launch = c.join().unwrap();
        g
    })
}

fn fp(x: f64) -> String {
    if x.is_finite() {
        format!("{x:.2}")
    } else {
        "  -".into()
    }
}

pub fn row(name: &str, o: &Out) -> String {
    format!(
        "{name:22} g {:4.2} β0 {:5.1} | 5→30 {:>5} | peak {:6.1} min {:6.1} fin {:6.1} | {}",
        o.steady_g,
        o.steady_beta,
        fp(o.prog()),
        o.peak,
        o.min,
        o.final_beta,
        if !o.ok && !o.spun {
            "no steady"
        } else if o.spun {
            "SPIN"
        } else if o.caught() {
            "caught"
        } else if o.recovered() {
            "recovered >35"
        } else {
            "not recovered"
        }
    )
}

pub fn print_grid(g: &Grid) {
    for (k, &v) in SPEEDS.iter().enumerate() {
        println!("{}", row(&format!("2.0 g2 {v:.0} clumsy"), &g.g2[k]));
    }
    for (k, &v) in SPEEDS.iter().enumerate() {
        println!("{}", row(&format!("2.0 g2 {v:.0} late lift"), &g.late2[k]));
    }
    for (k, &v) in SPEEDS.iter().enumerate() {
        println!("{}", row(&format!("2.0 g2 {v:.0} fixed 3s"), &g.fixed2[k]));
    }
    for (k, &v) in SPEEDS.iter().enumerate() {
        println!("{}", row(&format!("2.0 g2 {v:.0} 1.15g"), &g.g2hi[k]));
    }
    for (k, &v) in SPEEDS.iter().enumerate() {
        println!("{}", row(&format!("2.0 g1 {v:.0} clumsy"), &g.g1[k]));
    }
    for (k, &v) in SPEEDS.iter().enumerate() {
        println!("{}", row(&format!("1.6 g2 {v:.0} clumsy"), &g.small_engine[k]));
    }
    println!("{}", row("case1 upshift", &g.up));
    println!("{}", row("case2 pendulum", &g.pend));
    println!("{}", row("case3 launch", &g.launch));
    let all: Vec<&Out> = g.g2.iter().chain(g.late2.iter()).chain(g.g1.iter()).chain(g.g2hi.iter()).collect();
    let caught = all.iter().filter(|o| o.caught()).count();
    let minprog = g.fixed2.iter().map(|o| o.prog()).fold(f64::INFINITY, f64::min);
    println!("caught {}/{} (2.0 g2, g2 late, g2 1.15 g, g1); min 5→30 in 2nd flat, hands fixed {}", caught, all.len(), fp(minprog));
}

/// Trace line for debugging (every call prints one row).
pub fn trace(car: &Car, t: f64, steer: f64, thr: f64) {
    let tl = car.telemetry();
    let w = &tl.wheels;
    println!(
        "{t:5.2} β {:6.1} st {:5.2} thr {:4.2} rpm {:5.0} v {:4.1} r {:5.2} | Fz {:4.0} {:4.0} {:4.0} {:4.0} | κ {:5.2} {:5.2} α {:5.1} {:5.1} | Fx {:5.0} {:5.0} Fy {:5.0} {:5.0} | fy {:5.0} {:5.0} lsd {:5.0} cl {:4.0}",
        sideslip_deg(car), steer, thr, tl.rpm, tl.speed * 3.6, tl.yaw_rate,
        w[0].fz, w[1].fz, w[2].fz, w[3].fz, w[2].kappa, w[3].kappa, w[2].alpha.to_degrees(), w[3].alpha.to_degrees(),
        w[2].fx, w[3].fx, w[2].fy, w[3].fy, w[0].fy, w[1].fy, tl.lsd_torque, tl.clutch_torque
    );
}
