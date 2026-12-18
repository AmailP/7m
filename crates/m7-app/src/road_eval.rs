//! Headless evaluation of a setup on the real road `tusa-cefalu` (the baked
//! `assets/scenes/tusa-cefalu.m7scene`; without it every check here prints a note and
//! passes). Deterministic: fixed stretches of road 0, fixed manoeuvres, the game's own
//! simulation loop (`Sim::tick`, with the keyboard input shaping where a manoeuvre is a
//! keyboard one) at 1 kHz.
//!
//! Stretches (road 0 station [m], picked from the scene by curvature and gradient):
//! - straight 14030-14530 (500 m, plan radius > 10 km, +1.3 %): ride at 100/140/170 km/h;
//! - crest 11250-11480 (vertical radius ~340 m on a straight): ride at 140 km/h;
//! - viaduct 27930-28330 (straight onto and across a 137 m bridge deck): ride at 140 km/h;
//! - the owner's stretch 26530-25600 westbound (bends R 25-150 m, crossfall changing
//!   between -6.9 and +6.1 %): the fast follower, ride and margins;
//! - braking zone 3470-3600 eastbound (6.5 % downhill, straight) into a valley and a 23 m
//!   right-hander: braking 150 -> 60 km/h;
//! - medium S-bend 17560-17800 (R 61-125 m, left-right-left, 1.5-3.5 % downhill) and fast
//!   sweeper 20130-20340 (R ~216 m): cornering limit, lift-off and brake-and-turn;
//! - the 23 m right-hander at 3665: full throttle from the apex in 2nd.
//!
//! Wobble (body-mode settling and yaw response, at 80/120/160 km/h): heave and pitch kicks
//! on level asphalt (overshoot, damping ratio); a steering-wheel pulse, step and lane
//! change on level asphalt (yaw overshoot, settling, damping ratio, roll overshoot); a
//! gamepad-stick pulse, a keyboard tap and 8 s held straight on a wide rough pad through
//! the game's input shaping; and a stick pulse on the real road (westbound at 130 km/h,
//! station 14420), the case that reproduces the owner's 1.5 Hz weave.
//!
//! Report, search and the knife-edge check (ignored, long):
//!
//!     cargo test --release -p m7-app road_eval_report -- --ignored --nocapture
//!     cargo test --release -p m7-app road_setup_search -- --ignored --nocapture
//!     cargo test --release -p m7-app road_setup_knife_edge -- --ignored --nocapture

use crate::layout::Layout;
use crate::scene::{self, RoadScene, SceneId};
use crate::shaping::{RawInput, KEY_BRAKE};
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarParams, Terrain};
use std::f64::consts::PI;
use std::fmt::Write as _;
use std::sync::Arc;

const KMH: f64 = 1.0 / 3.6;

fn wrap(a: f64) -> f64 {
    (a + PI).rem_euclid(2.0 * PI) - PI
}

/// The road and its derived data, shared by all runs (and threads).
pub struct Env {
    road: Arc<RoadScene>,
    /// Signed plan curvature per metre of road 0 [1/m] (heading change over 3 m).
    kap: Vec<f64>,
    rails: Layout,
}

impl Env {
    pub fn load() -> Option<Env> {
        let road = match scene::road(SceneId::TusaCefalu) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("{e}: road evaluation skipped");
                return None;
            }
        };
        let t = &road.terrain;
        let kap = t
            .samples(0)
            .iter()
            .map(|q| {
                let (_, y0, _) = t.road_point(0, q.s - 1.5, 0.0);
                let (_, y1, _) = t.road_point(0, q.s + 1.5, 0.0);
                wrap(y1 - y0) / 3.0
            })
            .collect();
        let rails = Layout::road(&road.scene);
        Some(Env { road, kap, rails })
    }

    fn idx(&self, s: f64) -> usize {
        (s.round().max(0.0) as usize).min(self.kap.len() - 1)
    }

    /// Right-hand lane centre for travel direction `dir` (+1 along s), as a signed offset.
    fn lane(&self, s: f64, dir: f64) -> f64 {
        dir * scene::lane_offset(&self.road.terrain.samples(0)[self.idx(s)]).max(1.5)
    }

    /// A simulation on the road scene (one per thread; the car is replaced per run).
    pub fn sim(&self) -> Sim {
        let mut sim = Sim::new();
        sim.set_scene(SceneId::TusaCefalu).expect("road scene");
        sim
    }

    /// Asphalt margin of a point [m]: distance inside the nearer asphalt edge (negative
    /// beyond it).
    fn margin(&self, x: f64, z: f64) -> f64 {
        let t = &self.road.terrain;
        match t.locate(0, x, z) {
            Some(h) => {
                let q = &t.samples(0)[self.idx(h.s)];
                (if h.d < 0.0 { q.hw[0] } else { q.hw[1] }) - h.d.abs()
            }
            None => -10.0,
        }
    }
}

/// Lowest gear that keeps the engine under 6500 rpm at `v` [m/s].
fn pick_gear(p: &CarParams, v: f64) -> i32 {
    let d = &p.driveline;
    for (i, r) in d.ratios.iter().enumerate() {
        let rpm = v / p.tyre_rear.radius * r * d.final_drive * 60.0 / (2.0 * PI);
        if rpm < 6500.0 {
            return i as i32 + 1;
        }
    }
    d.ratios.len() as i32
}

/// The path follower (pure pursuit on the right-hand lane centre plus `extra` to the right
/// of travel, PI speed control, automatic shifts) as in the scene tests' fast drive.
struct Drv {
    dir: f64,
    s: f64,
    ie: f64,
    last_shift: f64,
    auto_shift: bool,
    gain: f64,
    wb: f64,
}

impl Drv {
    fn locate(&mut self, env: &Env, sim: &Sim) {
        let cg = sim.car.cg_position();
        self.s = env
            .road
            .terrain
            .nearest_on(0, cg.x, cg.z)
            .map_or(self.s, |o| o.0);
    }

    fn steer(&self, env: &Env, sim: &Sim, extra: f64) -> f64 {
        let t = &env.road.terrain;
        let car = &sim.car;
        let cg = car.cg_position();
        let v = car.telemetry().speed;
        let look = (0.5 * v).clamp(7.0, 35.0);
        let sa = self.s + self.dir * look;
        let (tp, _, _) = t.road_point(0, sa, env.lane(sa, self.dir) + self.dir * extra);
        let f = car.chassis_pose().rotation * Vector3::x();
        let h = f.x.hypot(f.z).max(1e-9);
        let f = [f.x / h, f.z / h];
        let rel = [tp[0] - cg.x, tp[1] - cg.z];
        let right = [-f[1], f[0]];
        let alpha = (rel[0] * right[0] + rel[1] * right[1]).atan2(rel[0] * f[0] + rel[1] * f[1]);
        let delta = (2.0 * self.wb * alpha.sin() / look).atan();
        (delta / self.gain).clamp(-1.0, 1.0)
    }

    fn pedals(&mut self, sim: &Sim, v_set: f64) -> (f64, f64) {
        let e = v_set - sim.car.telemetry().speed;
        self.ie = (self.ie + e * DT).clamp(-5.0, 5.0);
        let u = 0.4 * e + 0.08 * self.ie;
        ((0.15 + u).clamp(0.0, 1.0), (-u - 0.2).clamp(0.0, 1.0))
    }

    fn shift(&mut self, sim: &mut Sim) {
        if !self.auto_shift {
            return;
        }
        let tm = sim.car.time();
        let rpm = sim.car.telemetry().rpm;
        let g = sim.car.gear();
        if tm - self.last_shift > 0.6 {
            if rpm > 7000.0 && (1..5).contains(&g) {
                sim.queue_shift(true);
                self.last_shift = tm;
            } else if rpm < 3500.0 && g > 1 {
                sim.queue_shift(false);
                self.last_shift = tm;
            }
        }
    }

    /// Wheel-and-pedals driver input (no shaping) for this tick.
    fn follow(&mut self, env: &Env, sim: &mut Sim, v_set: f64, extra: f64) -> RawInput {
        self.locate(env, sim);
        let steer = self.steer(env, sim, extra);
        let (throttle, brake) = self.pedals(sim, v_set);
        self.shift(sim);
        RawInput {
            steer,
            throttle,
            brake,
            direct_steer: true,
            direct_pedals: true,
            ..Default::default()
        }
    }
}

/// Put a car with setup `p` on road 0 at `s0`, right-hand lane facing `dir`, rolling at
/// `kmh` in `gear` (default: the lowest gear under 6500 rpm). Rails only when asked.
fn start(
    env: &Env,
    sim: &mut Sim,
    p: &CarParams,
    s0: f64,
    dir: f64,
    kmh: f64,
    gear: Option<i32>,
    rails: bool,
) -> Drv {
    let v = kmh * KMH;
    let mut q = p.clone();
    q.start_gear = gear.unwrap_or_else(|| pick_gear(p, v));
    sim.car = Car::new(q);
    sim.terrain = env.road.terrain.clone();
    sim.car.set_terrain(sim.terrain.clone());
    sim.layout = if rails {
        env.rails.clone()
    } else {
        Layout::default()
    };
    let t = &env.road.terrain;
    let (pt, yaw, level) = t.road_point(0, s0, env.lane(s0, dir));
    let yaw = if dir > 0.0 { yaw } else { yaw + PI };
    sim.teleport_level(pt, yaw, level);
    let hold = RawInput {
        brake: 1.0,
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    };
    for _ in 0..400 {
        sim.tick(&hold);
    }
    if v > 0.0 {
        sim.car
            .set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
    }
    let p = sim.car.params();
    Drv {
        dir,
        s: s0,
        ie: 0.0,
        last_shift: -1.0,
        auto_shift: gear.is_none(),
        gain: (24.7 * p.steering.rack_travel / 0.050).to_radians(),
        wb: p.wheelbase,
    }
}

/// One tick's observation.
#[derive(Clone, Copy, Debug, Default)]
struct Obs {
    t: f64,
    v: f64,
    /// Body slip [deg], positive: velocity to the right of the heading.
    beta: f64,
    /// Yaw rate [deg/s] (positive left), pitch rate [deg/s].
    r: f64,
    pitch: f64,
    lat_g: f64,
    long_g: f64,
    vert_g: f64,
    fz: [f64; 4],
    coil: [f64; 4],
    kappa: [f64; 4],
    /// Smallest asphalt margin of the four contact patches [m] (negative: off).
    margin: f64,
    /// CG offset from the lane target, positive right of travel [m].
    dev: f64,
    /// Rail / obstacle contact force [N], underbody force [N].
    rail: f64,
    under: f64,
    /// Mean front road-wheel angle [deg], positive left.
    rwa: f64,
}

fn observe(env: &Env, sim: &Sim, drv: &Drv, extra: f64) -> Obs {
    let car = &sim.car;
    let t = car.telemetry();
    let pose = car.chassis_pose();
    let vb = pose.rotation.inverse() * car.velocity();
    let sp = vb.x.hypot(vb.z);
    let beta = if sp > 1.0 {
        vb.z.atan2(vb.x.abs()).to_degrees()
    } else {
        0.0
    };
    let w = car.angular_velocity();
    let cg = car.cg_position();
    let mut margin = f64::INFINITY;
    for wt in &t.wheels {
        margin = margin.min(env.margin(wt.contact.x, wt.contact.z));
    }
    let dev = env
        .road
        .terrain
        .nearest_on(0, cg.x, cg.z)
        .map_or(0.0, |(s, d, _)| {
            drv.dir * (d - env.lane(s, drv.dir)) - extra
        });
    Obs {
        t: car.time(),
        v: t.speed,
        beta,
        r: t.yaw_rate.to_degrees(),
        pitch: w.z.to_degrees(),
        lat_g: t.lat_g,
        long_g: t.long_g,
        vert_g: t.vert_g,
        fz: t.wheels.map(|x| x.fz),
        coil: t.coil_defl,
        kappa: t.wheels.map(|x| x.kappa),
        margin,
        dev,
        rail: sim.stats.force,
        under: t.underbody_force,
        rwa: t.road_wheel_angle.to_degrees(),
    }
}

// ---------------------------------------------------------------------------------------
// Ride

/// Ride statistics over a stretch.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ride {
    n: f64,
    fz: [(f64, f64); 4],
    pub fz_min: f64,
    /// Time fraction with any bump rubber / droop stop touching.
    pub bump: f64,
    pub droop: f64,
    vg: (f64, f64),
    pitch2: f64,
    pub min_margin: f64,
}

impl Ride {
    fn new() -> Ride {
        Ride {
            fz_min: f64::INFINITY,
            min_margin: f64::INFINITY,
            ..Default::default()
        }
    }
    fn add(&mut self, o: &Obs, p: &CarParams) {
        self.n += 1.0;
        for k in 0..4 {
            self.fz[k].0 += o.fz[k];
            self.fz[k].1 += o.fz[k] * o.fz[k];
            self.fz_min = self.fz_min.min(o.fz[k]);
        }
        let co = |k: usize| {
            if k < 2 {
                &p.front_coilover
            } else {
                &p.rear_coilover
            }
        };
        if (0..4).any(|k| o.coil[k] > co(k).bump_gap) {
            self.bump += 1.0;
        }
        if (0..4).any(|k| -o.coil[k] > co(k).droop_gap) {
            self.droop += 1.0;
        }
        self.vg.0 += o.vert_g;
        self.vg.1 += o.vert_g * o.vert_g;
        self.pitch2 += o.pitch * o.pitch;
        self.min_margin = self.min_margin.min(o.margin);
    }
    fn wheel_cv(&self, k: usize) -> f64 {
        let n = self.n.max(1.0);
        let m = self.fz[k].0 / n;
        (self.fz[k].1 / n - m * m).max(0.0).sqrt() / m.max(1.0)
    }
    /// Wheel-load coefficient of variation (std / mean), mean of the axle's two wheels.
    pub fn cv(&self, axle: usize) -> f64 {
        0.5 * (self.wheel_cv(2 * axle) + self.wheel_cv(2 * axle + 1))
    }
    /// Mean axle load [N].
    pub fn mean(&self, axle: usize) -> f64 {
        (self.fz[2 * axle].0 + self.fz[2 * axle + 1].0) / self.n.max(1.0)
    }
    /// Vertical acceleration RMS about its mean [m/s^2].
    pub fn heave(&self) -> f64 {
        let n = self.n.max(1.0);
        9.81 * (self.vg.1 / n - (self.vg.0 / n).powi(2)).max(0.0).sqrt()
    }
    pub fn pitch(&self) -> f64 {
        (self.pitch2 / self.n.max(1.0)).sqrt()
    }
    fn finish(mut self) -> Ride {
        let n = self.n.max(1.0);
        self.bump /= n;
        self.droop /= n;
        self
    }
}

/// Follow road 0 from `s0` to `s1` at a constant `kmh` (flying start); ride statistics
/// from 60 m after the start.
fn ride_run(env: &Env, sim: &mut Sim, p: &CarParams, s0: f64, s1: f64, kmh: f64) -> Ride {
    let dir = (s1 - s0).signum();
    let mut d = start(env, sim, p, s0, dir, kmh, None, false);
    let mut ride = Ride::new();
    let t_end = sim.car.time() + 3.0 * (s1 - s0).abs() / (kmh * KMH);
    while (s1 - d.s) * dir > 0.0 && sim.car.time() < t_end {
        let raw = d.follow(env, sim, kmh * KMH, 0.0);
        sim.tick(&raw);
        if (d.s - s0) * dir > 60.0 {
            ride.add(&observe(env, sim, &d, 0.0), p);
        }
    }
    ride.finish()
}

/// Ride frequency [Hz] (spring only, and with the tyre in series) and damping ratios
/// (bump, rebound) per axle, from the linear corner model.
#[derive(Clone, Copy, Debug, Default)]
pub struct RideModel {
    pub f: [f64; 2],
    pub f_tyre: [f64; 2],
    pub zeta_bump: [f64; 2],
    pub zeta_reb: [f64; 2],
}

pub fn ride_model(p: &CarParams) -> RideModel {
    let car = Car::new(p.clone());
    let i = car.info();
    let mut m = RideModel::default();
    for a in 0..2 {
        let (co, mr, kt) = if a == 0 {
            (&p.front_coilover, i.motion_ratio[0], p.tyre_front.k_radial)
        } else {
            (&p.rear_coilover, i.motion_ratio[2], p.tyre_rear.k_radial)
        };
        let kw = i.wheel_rate[a];
        let mass = kw / (2.0 * PI * i.ride_freq_hz[a]).powi(2);
        let kr = kw * kt / (kw + kt);
        m.f[a] = i.ride_freq_hz[a];
        m.f_tyre[a] = (kr / mass).sqrt() / (2.0 * PI);
        let crit = 2.0 * (kw * mass).sqrt();
        m.zeta_bump[a] = co.bump_damping * mr * mr / crit;
        m.zeta_reb[a] = co.rebound_damping * mr * mr / crit;
    }
    m
}

// ---------------------------------------------------------------------------------------
// Braking

#[derive(Clone, Copy, Debug, Default)]
pub struct Brake {
    /// 150 -> 60 km/h distance [m] and peak body slip [deg], peak yaw rate [deg/s].
    pub dist: f64,
    pub beta: f64,
    pub r: f64,
    /// Which axle locked first (0 none, 1 front, 2 rear) and the locked time fraction of
    /// the rears.
    pub first_lock: u8,
    pub rear_locked: f64,
    /// Rear wheel-load coefficient of variation while decelerating harder than 0.8 g.
    pub rear_cv: f64,
}

/// Brake from 150 km/h at `s_brake` with `pedal` (keyboard key with the game's ramp when
/// `key`) until 60 km/h, the follower steering.
fn brake_run(env: &Env, sim: &mut Sim, p: &CarParams, pedal: f64, key: bool) -> Brake {
    let (s0, s_brake) = (3470.0, 3495.0);
    let mut d = start(env, sim, p, s0, 1.0, 150.0, None, false);
    let mut out = Brake::default();
    let mut started = None;
    let mut lock_t = [0.0f64; 4];
    let (mut n, mut nr) = (0.0f64, 0.0f64);
    let mut fzr = [(0.0f64, 0.0f64); 2];
    let mut dist = 0.0;
    loop {
        let mut raw = d.follow(env, sim, 150.0 * KMH, 0.0);
        if d.s >= s_brake {
            started.get_or_insert(sim.car.time());
            raw.throttle = 0.0;
            raw.brake = pedal;
            if key {
                raw.direct_pedals = false;
            }
        }
        sim.tick(&raw);
        let o = observe(env, sim, &d, 0.0);
        if started.is_some() {
            dist += o.v * DT;
            n += 1.0;
            out.beta = out.beta.max(o.beta.abs());
            out.r = out.r.max(o.r.abs());
            for k in 0..4 {
                if o.kappa[k] < -0.25 {
                    lock_t[k] += DT;
                } else {
                    lock_t[k] = 0.0;
                }
                if lock_t[k] > 0.03 && out.first_lock == 0 {
                    out.first_lock = if k < 2 { 1 } else { 2 };
                }
            }
            if o.kappa[2] < -0.25 || o.kappa[3] < -0.25 {
                nr += 1.0;
            }
            if o.long_g < -0.8 {
                for (j, k) in [2, 3].into_iter().enumerate() {
                    fzr[j].0 += o.fz[k];
                    fzr[j].1 += o.fz[k] * o.fz[k];
                }
                out.rear_cv += 1.0;
            }
            if o.v <= 60.0 * KMH || sim.car.time() - started.unwrap() > 8.0 {
                break;
            }
        }
        if sim.car.time() > 30.0 {
            break;
        }
    }
    out.dist = dist;
    out.rear_locked = nr / n.max(1.0);
    let m = out.rear_cv.max(1.0);
    out.rear_cv = if out.rear_cv > 10.0 {
        0.5 * fzr
            .iter()
            .map(|&(a, b)| ((b / m - (a / m).powi(2)).max(0.0).sqrt()) / (a / m))
            .sum::<f64>()
    } else {
        f64::NAN
    };
    out
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Braking {
    /// Shortest distance over the pedal sweep and its pedal.
    pub best: Brake,
    pub best_pedal: f64,
    /// Keyboard key (0.7 with the game's ramp) and a full pedal.
    pub key: Brake,
    pub full: Brake,
    /// Lowest pedal that locks a front / a rear wheel (2 = none up to full pedal).
    pub p_front: f64,
    pub p_rear: f64,
}

fn braking(env: &Env, sim: &mut Sim, p: &CarParams) -> Braking {
    let mut b = Braking {
        p_front: 2.0,
        p_rear: 2.0,
        best: Brake {
            dist: f64::INFINITY,
            ..Default::default()
        },
        ..Default::default()
    };
    for i in 0..=10 {
        let pedal = 0.5 + 0.05 * i as f64;
        let r = brake_run(env, sim, p, pedal, false);
        // Each run reports the first axle to lock; a pedal that locks the other axle later
        // in the stop counts as well through the run at the next pedal.
        if r.first_lock == 1 {
            b.p_front = b.p_front.min(pedal);
        }
        if r.first_lock == 2 || r.rear_locked > 0.05 {
            b.p_rear = b.p_rear.min(pedal);
        }
        if r.dist < b.best.dist {
            b.best = r;
            b.best_pedal = pedal;
        }
        if i == 10 {
            b.full = r;
        }
    }
    b.key = brake_run(env, sim, p, KEY_BRAKE, true);
    b
}

// ---------------------------------------------------------------------------------------
// Cornering limit

#[derive(Clone, Copy, Debug, Default)]
pub struct Corner {
    /// Highest speed that holds the lane [km/h].
    pub vmax: f64,
    /// At vmax: peak body slip [deg], smallest wheel load [N], peak lateral g.
    pub beta: f64,
    pub fz_min: f64,
    pub lat_g: f64,
    /// Just past the limit (vmax + 2 km/h): peak body slip [deg], fastest body-slip growth
    /// [deg/s], spun (|beta| > 25 deg), peak lateral deviation [m].
    pub over_beta: f64,
    pub over_rate: f64,
    pub over_spin: bool,
    pub over_dev: f64,
}

struct Bend {
    s0: f64,
    s1: f64,
    lo: f64,
    step: f64,
}

const S_BEND: Bend = Bend {
    s0: 17540.0,
    s1: 17800.0,
    lo: 70.0,
    step: 4.0,
};
const SWEEPER: Bend = Bend {
    s0: 15020.0,
    s1: 15330.0,
    lo: 96.0,
    step: 6.0,
};

/// One constant-speed pass; returns (held the lane, peak beta, min Fz, peak lat g, peak
/// beta rate, peak |dev|) and appends steady samples (|rwa| - L r / v [deg], lat g).
fn corner_run(
    env: &Env,
    sim: &mut Sim,
    p: &CarParams,
    b: &Bend,
    kmh: f64,
    us: Option<&mut Vec<(f64, f64)>>,
) -> (bool, f64, f64, f64, f64, f64) {
    let mut d = start(env, sim, p, b.s0, 1.0, kmh, None, false);
    let (mut ok, mut beta, mut fz_min, mut lat, mut rate, mut dev) =
        (true, 0.0f64, f64::INFINITY, 0.0f64, 0.0f64, 0.0f64);
    let mut prev_beta = 0.0;
    let mut sm_rate = 0.0;
    let mut us = us;
    let wb = p.wheelbase;
    let t_end = sim.car.time() + 3.0 * (b.s1 - b.s0) / (kmh * KMH);
    while d.s < b.s1 && sim.car.time() < t_end {
        let raw = d.follow(env, sim, kmh * KMH, 0.0);
        sim.tick(&raw);
        let o = observe(env, sim, &d, 0.0);
        if d.s < b.s0 + 40.0 {
            prev_beta = o.beta;
            continue;
        }
        if o.margin < 0.0 || o.dev.abs() > 1.5 {
            ok = false;
        }
        if o.margin < -1.0 {
            break;
        }
        beta = beta.max(o.beta.abs());
        fz_min = fz_min.min(o.fz.iter().cloned().fold(f64::INFINITY, f64::min));
        lat = lat.max(o.lat_g.abs());
        dev = dev.max(o.dev.abs());
        let k = 1.0 - (-2.0 * PI * 10.0 * DT).exp();
        sm_rate += ((o.beta - prev_beta) / DT - sm_rate) * k;
        prev_beta = o.beta;
        rate = rate.max(sm_rate.abs());
        if let Some(v) = us.as_deref_mut() {
            if o.v > 5.0 && o.r.abs() > 2.0 {
                v.push((
                    o.rwa.abs() - (wb * o.r.abs().to_radians() / o.v).to_degrees(),
                    o.lat_g.abs(),
                ));
            }
        }
        if o.beta.abs() > 60.0 || o.margin < -1.0 {
            break;
        }
    }
    (ok, beta, fz_min, lat, rate, dev)
}

fn corner(
    env: &Env,
    sim: &mut Sim,
    p: &CarParams,
    b: &Bend,
    us: Option<&mut Vec<(f64, f64)>>,
) -> Corner {
    let mut c = Corner::default();
    let mut v = b.lo;
    let mut us = us;
    let mut last = None;
    // Coarse steps up to the first failure, then 1 km/h steps from the last pass.
    loop {
        let r = corner_run(env, sim, p, b, v, us.as_deref_mut());
        if !r.0 {
            break;
        }
        last = Some((v, r));
        v += b.step;
        if v > 230.0 {
            break;
        }
    }
    let Some((mut vp, mut rp)) = last else {
        return c;
    };
    for k in 1..b.step as i32 {
        let vv = vp + 1.0;
        let r = corner_run(env, sim, p, b, vv, None);
        if !r.0 {
            break;
        }
        let _ = k;
        (vp, rp) = (vv, r);
    }
    c.vmax = vp;
    c.beta = rp.1;
    c.fz_min = rp.2;
    c.lat_g = rp.3;
    let r = corner_run(env, sim, p, b, vp + 2.0, None);
    c.over_beta = r.1;
    c.over_rate = r.4;
    c.over_spin = r.1 > 25.0;
    c.over_dev = r.5;
    c
}

/// Understeer gradient [deg/g]: slope of (road-wheel angle - kinematic angle) on lateral g
/// over steady samples between 0.3 and 0.8 g.
fn us_gradient(v: &[(f64, f64)]) -> f64 {
    let pts: Vec<_> = v.iter().filter(|(_, g)| *g > 0.3 && *g < 0.8).collect();
    let n = pts.len() as f64;
    if n < 100.0 {
        return f64::NAN;
    }
    let (sx, sy) = pts.iter().fold((0.0, 0.0), |a, (y, x)| (a.0 + x, a.1 + y));
    let (mx, my) = (sx / n, sy / n);
    let (sxx, sxy) = pts.iter().fold((0.0, 0.0), |a, (y, x)| {
        (a.0 + (x - mx).powi(2), a.1 + (x - mx) * (y - my))
    });
    sxy / sxx
}

// ---------------------------------------------------------------------------------------
// Keyboard abuse

#[derive(Clone, Copy, Debug, Default)]
pub struct Abuse {
    /// Peak body slip [deg], spun (|beta| > 25 deg), recovery time after the input ends
    /// [s] (|beta| < 2 deg and |r| < 4 deg/s for 0.3 s; NaN: not within the run), and
    /// whether a wheel left the asphalt.
    pub beta: f64,
    pub spin: bool,
    pub recover: f64,
    pub off: bool,
    /// Peak change of body slip towards oversteer after the event [deg].
    pub dbeta: f64,
}

struct Rec {
    a: Abuse,
    calm: f64,
    t_end_input: Option<f64>,
    gone: bool,
}

impl Rec {
    fn new() -> Rec {
        Rec {
            a: Abuse {
                recover: f64::NAN,
                ..Default::default()
            },
            calm: 0.0,
            t_end_input: None,
            gone: false,
        }
    }
    fn add(&mut self, o: &Obs) {
        // Past the verge (1 m of gravel beyond the asphalt) the ground is whatever the
        // map has there (ditch, wall, drop): the car is off the road and what follows is
        // not the setup's handling. Record until then.
        self.a.off |= o.margin < 0.0;
        if self.gone || o.margin < -1.0 {
            self.gone = true;
            return;
        }
        self.a.beta = self.a.beta.max(o.beta.abs());
        self.a.spin |= o.beta.abs() > 25.0;
        if let Some(t0) = self.t_end_input {
            if o.beta.abs() < 2.0 && o.r.abs() < 4.0 {
                self.calm += DT;
                if self.calm >= 0.3 && self.a.recover.is_nan() {
                    self.a.recover = o.t - 0.3 - t0;
                }
            } else {
                self.calm = 0.0;
            }
        }
    }
}

/// A wide, level test pad with road 0's surface: the roughness of road 0 from station
/// `s0` along +x (the long-wave wheel-track profiles held across, the short-wave texture
/// and repair patches as on the road), full asphalt grip everywhere. For the open-space
/// manoeuvres that would leave a 7-8 m road.
struct Pad {
    t: Arc<m7_scene::SceneTerrain>,
    s0: f64,
}

impl Terrain for Pad {
    fn height(&self, x: f64, z: f64) -> f64 {
        self.t.roughness().at(0, self.s0 + x, z, x, z)
    }
}

/// Keyboard step steer on the pad (road 0's surface from the straight at 14030): full left
/// key for `hold` s at `kmh`, throttle key held or lifted, then keys released for 4 s (the
/// game's keyboard shaping throughout).
fn step_steer(
    env: &Env,
    sim: &mut Sim,
    p: &CarParams,
    kmh: f64,
    throttle: bool,
    hold: f64,
) -> Abuse {
    let v = kmh * KMH;
    let mut q = p.clone();
    q.start_gear = pick_gear(p, v);
    sim.car = Car::new(q);
    sim.terrain = Arc::new(Pad {
        t: env.road.terrain.clone(),
        s0: 14030.0,
    });
    sim.car.set_terrain(sim.terrain.clone());
    sim.layout = Layout::default();
    sim.teleport_level([0.0, 0.0], 0.0, 0.0);
    let hold_brake = RawInput {
        brake: 1.0,
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    };
    for _ in 0..400 {
        sim.tick(&hold_brake);
    }
    sim.car
        .set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
    let d = Drv {
        dir: 1.0,
        s: 0.0,
        ie: 0.0,
        last_shift: -1.0,
        auto_shift: false,
        gain: 1.0,
        wb: p.wheelbase,
    };
    let mut d = d;
    let t0 = sim.car.time();
    let mut rec = Rec::new();
    loop {
        let t = sim.car.time() - t0;
        let (thr, brk) = d.pedals(sim, v);
        let mut raw = RawInput {
            steer: 0.0,
            throttle: thr,
            brake: brk,
            direct_steer: true,
            direct_pedals: true,
            ..Default::default()
        };
        if t > 1.0 {
            raw = RawInput {
                steer: if t < 1.0 + hold { -1.0 } else { 0.0 },
                throttle: if throttle { 1.0 } else { 0.0 },
                ..Default::default()
            };
        }
        sim.tick(&raw);
        if t > 1.0 {
            if t >= 1.0 + hold {
                rec.t_end_input.get_or_insert(sim.car.time());
            }
            let car = &sim.car;
            let tl = car.telemetry();
            let vb = car.chassis_pose().rotation.inverse() * car.velocity();
            let beta = if vb.x.hypot(vb.z) > 1.0 {
                vb.z.atan2(vb.x.abs()).to_degrees()
            } else {
                0.0
            };
            let o = Obs {
                t: car.time(),
                v: tl.speed,
                beta,
                r: tl.yaw_rate.to_degrees(),
                margin: f64::INFINITY,
                ..Default::default()
            };
            rec.add(&o);
        }
        if t > 1.0 + hold + 4.0 {
            break;
        }
    }
    sim.terrain = env.road.terrain.clone();
    rec.a
}

/// Lift-off at mid-bend: the follower holds `kmh` with the pedals up to `s_lift`, then
/// the steering stays where it is and the throttle key is released (keyboard ramp).
fn lift_off(env: &Env, sim: &mut Sim, p: &CarParams, b: &Bend, s_lift: f64, kmh: f64) -> Abuse {
    let mut d = start(env, sim, p, b.s0, 1.0, kmh, None, false);
    let mut rec = Rec::new();
    let mut held = None;
    let mut beta0 = 0.0;
    let turn = env.kap[env.idx(s_lift)].signum();
    loop {
        let mut raw = d.follow(env, sim, kmh * KMH, 0.0);
        if d.s >= s_lift {
            let st = *held.get_or_insert(raw.steer);
            raw.steer = st;
            raw.direct_pedals = false;
            raw.throttle = 0.0;
            raw.brake = 0.0;
        }
        sim.tick(&raw);
        let o = observe(env, sim, &d, 0.0);
        if held.is_none() {
            beta0 = o.beta;
            if sim.car.time() > 60.0 || o.margin < -1.0 {
                rec.a.off = true;
                break;
            }
            continue;
        }
        rec.t_end_input.get_or_insert(sim.car.time());
        rec.add(&o);
        if rec.gone {
            break;
        }
        // Oversteer: the body slips more towards the outside of the turn. Left turn (k > 0)
        // = slip to the right = positive beta.
        rec.a.dbeta = rec.a.dbeta.max(turn * (o.beta - beta0));
        if sim.car.time() - rec.t_end_input.unwrap() > 2.0 {
            break;
        }
    }
    rec.a
}

/// Full throttle key from the apex in a fixed gear, the follower steering.
fn apex_throttle(
    env: &Env,
    sim: &mut Sim,
    p: &CarParams,
    s0: f64,
    s_apex: f64,
    kmh: f64,
    gear: i32,
) -> Abuse {
    let mut d = start(env, sim, p, s0, 1.0, kmh, Some(gear), false);
    let mut rec = Rec::new();
    let mut t_apex = None;
    loop {
        let mut raw = d.follow(env, sim, kmh * KMH, 0.0);
        if d.s >= s_apex {
            t_apex.get_or_insert(sim.car.time());
            raw.direct_pedals = false;
            raw.throttle = 1.0;
            raw.brake = 0.0;
        }
        sim.tick(&raw);
        if let Some(ta) = t_apex {
            rec.t_end_input.get_or_insert(ta);
            rec.add(&observe(env, sim, &d, 0.0));
            if sim.car.time() - ta > 2.5 {
                break;
            }
        }
        if sim.car.time() > 40.0 {
            break;
        }
    }
    rec.a
}

/// Too fast into the S-bend: brake key held for 1.2 s from the turn-in, follower steering.
fn brake_and_turn(env: &Env, sim: &mut Sim, p: &CarParams, kmh: f64) -> Abuse {
    let mut d = start(env, sim, p, 17520.0, 1.0, kmh, None, false);
    let mut rec = Rec::new();
    let mut t_in = None;
    loop {
        let mut raw = d.follow(env, sim, kmh * KMH, 0.0);
        if d.s >= 17590.0 {
            let ti = *t_in.get_or_insert(sim.car.time());
            raw.direct_pedals = false;
            raw.throttle = 0.0;
            raw.brake = if sim.car.time() - ti < 1.2 {
                KEY_BRAKE
            } else {
                0.0
            };
        }
        sim.tick(&raw);
        if let Some(ti) = t_in {
            if sim.car.time() - ti >= 1.2 {
                rec.t_end_input.get_or_insert(sim.car.time());
            }
            rec.add(&observe(env, sim, &d, 0.0));
            if sim.car.time() - ti > 3.5 {
                break;
            }
        }
        if sim.car.time() > 60.0 {
            break;
        }
    }
    rec.a
}

// ---------------------------------------------------------------------------------------
// Verge excursion

#[derive(Clone, Copy, Debug, Default)]
pub struct Verge {
    /// From the start of the way back: peak yaw rate [deg/s], peak body slip [deg],
    /// overshoot to the left of the lane centre [m].
    pub r: f64,
    pub beta: f64,
    pub overshoot: f64,
    /// How far the right wheels went beyond the asphalt edge [m].
    pub depth: f64,
}

/// At 100 km/h on the straight, the follower moves over until the right wheels run 0.6 m
/// beyond the asphalt edge (on the verge, 4 cm down), holds it for 60 m, and comes back
/// over 25 m.
fn verge(env: &Env, sim: &mut Sim, p: &CarParams) -> Verge {
    let kmh = 100.0;
    let mut d = start(env, sim, p, 14030.0, 1.0, kmh, None, false);
    let ss = env.road.terrain.samples(0);
    let edge = ss[env.idx(14200.0)].hw[1];
    let lane = env.lane(14200.0, 1.0);
    let e_max = edge + 0.6 - p.track_rear / 2.0 - lane;
    let (a, b, c, e) = (14090.0, 14130.0, 14190.0, 14215.0);
    let extra = |s: f64| {
        if s < a || s > e {
            0.0
        } else if s < b {
            e_max * (s - a) / (b - a)
        } else if s < c {
            e_max
        } else {
            e_max * (e - s) / (e - c)
        }
    };
    let mut out = Verge::default();
    loop {
        let x = extra(d.s);
        let raw = d.follow(env, sim, kmh * KMH, x);
        sim.tick(&raw);
        let o = observe(env, sim, &d, x);
        out.depth = out.depth.max(-o.margin);
        if d.s >= c {
            out.r = out.r.max(o.r.abs());
            out.beta = out.beta.max(o.beta.abs());
            if d.s > e {
                out.overshoot = out.overshoot.max(-o.dev);
            }
        }
        if d.s > e + 120.0 || sim.car.time() > 60.0 {
            break;
        }
    }
    out
}

// ---------------------------------------------------------------------------------------
// Wobble: body-mode settling and yaw response
//
// What a driver feels as "wobble" is a lightly damped oscillation he cannot stop with his
// hands: the body bouncing / pitching / rolling on after a bump, or the nose weaving on
// after a correction. Measured here as free decays after a standard disturbance:
// - body: heave, pitch and roll kicks (downwards / nose-down / to the right, so the return
//   stroke is the rebound one) at 100 km/h on level ground;
// - yaw: on the pad with road 0's surface (straight at 14030) at 80 / 120 / 160 km/h, a
//   steering pulse then the wheel held straight (fixed hands), the same with a gamepad stick
//   pulse then the stick centred (the game's stick shaping: the stick sets the front slip
//   angle, centred = wheel free to trail), a steering step, a lane change, and the yaw-rate
//   RMS with the wheel held straight.

/// A free decay: first excursion, then the extrema that follow.
#[derive(Clone, Copy, Debug, Default)]
pub struct Decay {
    /// Oscillation frequency [Hz] (NaN: fewer than two extrema above the noise).
    pub f: f64,
    /// First overshoot / first peak (0: none above the noise), damping ratio from it
    /// (1: no overshoot), time to stay within 10 % of the first peak [s], extrema above 10 %.
    pub overshoot: f64,
    pub zeta: f64,
    pub settle: f64,
    pub n_over: u32,
}

/// Damping ratio from a half-cycle amplitude ratio.
fn zeta_of(ratio: f64) -> f64 {
    if ratio <= 1e-6 {
        return 1.0;
    }
    let d = -ratio.ln();
    d / (PI * PI + d * d).sqrt()
}

/// Decay of `x` (samples every `dt` from the end of the disturbance, about `x_ref`):
/// extrema are sign changes of the slope with an alternating sign about the reference;
/// `floor` is the noise level below which an extremum does not count.
fn decay(x: &[f64], dt: f64, floor: f64) -> Decay {
    let mut ext: Vec<(f64, f64)> = Vec::new();
    for i in 1..x.len().saturating_sub(1) {
        let peak = (x[i] >= x[i - 1] && x[i] > x[i + 1]) || (x[i] <= x[i - 1] && x[i] < x[i + 1]);
        if !peak {
            continue;
        }
        let e = (i as f64 * dt, x[i]);
        match ext.last_mut() {
            Some(l) if (l.1 > 0.0) == (e.1 > 0.0) => {
                if e.1.abs() > l.1.abs() {
                    *l = e;
                }
            }
            _ => ext.push(e),
        }
    }
    // The first excursion is the largest early extremum.
    let Some(k0) = (0..ext.len().min(3)).max_by(|&a, &b| ext[a].1.abs().total_cmp(&ext[b].1.abs()))
    else {
        return Decay::default();
    };
    let ext = &ext[k0..];
    let a0 = ext[0].1;
    let lim = (0.1 * a0.abs()).max(floor);
    let sig: Vec<_> = ext.iter().take_while(|e| e.1.abs() > floor).collect();
    let overshoot = if sig.len() > 1 {
        (sig[1].1 / a0).abs()
    } else {
        0.0
    };
    let f = if sig.len() > 2 {
        0.5 * (sig.len() - 1) as f64 / (sig[sig.len() - 1].0 - sig[0].0)
    } else if sig.len() == 2 {
        0.5 / (sig[1].0 - sig[0].0)
    } else {
        f64::NAN
    };
    let n_over = ext[1..].iter().filter(|e| e.1.abs() > lim).count() as u32;
    let t0 = ext[0].0;
    let last = x
        .iter()
        .enumerate()
        .rev()
        .find(|(_, v)| v.abs() > lim)
        .map_or(0.0, |(i, _)| i as f64 * dt);
    Decay {
        f,
        overshoot,
        zeta: zeta_of(overshoot),
        settle: (last - t0).max(0.0),
        n_over,
    }
}

/// Body attitude: (CG height [m], pitch [rad] nose up, roll [rad] right side down).
fn attitude(car: &Car) -> (f64, f64, f64) {
    let q = car.chassis_pose().rotation;
    let f = q * Vector3::x();
    let r = q * Vector3::z();
    (car.cg_position().y, f.y.asin(), (-r.y).asin())
}

/// A car with setup `p` rolling straight at `kmh` on level ground, settled.
fn flat_car(p: &CarParams, kmh: f64) -> Car {
    let v = kmh * KMH;
    let mut q = p.clone();
    q.start_gear = pick_gear(p, v);
    let mut car = Car::new(q);
    car.set_terrain(Arc::new(m7_physics::Flat::default()));
    let c0 = m7_physics::Controls {
        brake: 1.0,
        ..Default::default()
    };
    for _ in 0..1500 {
        car.step(DT, &c0);
    }
    car.set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
    car
}

/// Body free decays after a heave kick (0.3 m/s down) and a pitch kick (0.4 rad/s nose
/// down) at 100 km/h on level ground, hands fixed straight: decays of CG height and pitch.
pub fn body_kicks(p: &CarParams) -> [Decay; 2] {
    let mut out = [Decay::default(); 2];
    for (k, w) in out.iter_mut().enumerate() {
        let mut car = flat_car(p, 100.0);
        let c = m7_physics::Controls {
            throttle: 0.25,
            ..Default::default()
        };
        for _ in 0..1000 {
            car.step(DT, &c);
        }
        let mut refv = (0.0, 0.0);
        for _ in 0..300 {
            car.step(DT, &c);
            let a = attitude(&car);
            refv = (refv.0 + a.0 / 300.0, refv.1 + a.1 / 300.0);
        }
        let vb = car.chassis_pose().rotation.inverse() * car.velocity();
        if k == 0 {
            car.set_motion(Vector3::new(vb.x, vb.y - 0.3, vb.z), Vector3::zeros());
        } else {
            car.set_motion(vb, Vector3::new(0.0, 0.0, -0.4));
        }
        let mut xs = Vec::new();
        for _ in 0..2500 {
            car.step(DT, &c);
            let a = attitude(&car);
            xs.push(if k == 0 { a.0 - refv.0 } else { a.1 - refv.1 });
        }
        *w = decay(&xs, DT, [0.0005, 0.0003][k]);
    }
    out
}

/// Steering for the yaw tests.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Yaw {
    /// Road-wheel half-sine pulse (0.3 s, peak for 0.45 g kinematic) then held straight.
    Pulse,
    /// Road-wheel step (ramp 0.1 s) to the angle for 0.4 g kinematic, held.
    Step,
    /// One sine period of road-wheel angle (1.5 s, 0.3 g kinematic), then held straight.
    Lane,
    /// Gamepad stick half-sine pulse (0.3 s, 60 % stick) then centred, the game's stick
    /// shaping (with its default aid on: the stick sets the front slip angle).
    Stick,
    /// Keyboard: left key 0.3 s, released (the game's keyboard shaping).
    Key,
    /// Wheel held straight throughout (yaw-rate RMS from the surface).
    Hold,
    /// `Stick` on level ground.
    StickFlat,
    /// Stick centred throughout on the rough pad (yaw-rate RMS, compare `Hold`).
    StickHold,
    /// Stick step (left; full below 100 km/h, 30 % from 100), held: time to 90 % of the
    /// steady yaw rate [s] in `step_settle`.
    StickStep,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct YawResp {
    /// Yaw-rate decay after the input (pulse, lane change, stick, key).
    pub decay: Decay,
    /// Step: steady yaw rate [deg/s] and lateral g, yaw-rate overshoot [%], settling time
    /// to +-10 % [s]; roll angle overshoot [%] and settling time to +-10 % [s].
    pub ss: f64,
    pub ss_g: f64,
    pub step_over: f64,
    pub step_settle: f64,
    pub roll_over: f64,
    pub roll_settle: f64,
    /// Lane change: largest |yaw rate| after the input / during it.
    pub residual: f64,
    /// Hold: yaw-rate RMS [deg/s].
    pub rms: f64,
    /// Largest |yaw rate| from the input on [deg/s]; spun: past 90 deg/s, or speed below
    /// 70 % of the set speed.
    pub peak: f64,
    pub spun: bool,
}

/// Overshoot [%] of `x` over its final value (mean of the last second) and the time after
/// which it stays within 10 % of it [s].
fn step_stats(x: &[f64]) -> (f64, f64, f64) {
    let k = x.len();
    let ss = x[k - 1000..].iter().sum::<f64>() / 1000.0;
    let pk = x.iter().fold(0.0f64, |a, b| a.max(b * ss.signum()));
    let last = x
        .iter()
        .enumerate()
        .rev()
        .find(|(_, r)| (*r - ss).abs() > 0.1 * ss.abs())
        .map_or(0, |(i, _)| i);
    (ss, 100.0 * (pk / ss.abs() - 1.0).max(0.0), last as f64 * DT)
}

/// One yaw test at `kmh`: on level ground for the wheel inputs (clean numbers), on the pad
/// with road 0's surface for the stick, the keyboard and the held wheel. Speed held with
/// the pedals throughout.
fn yaw_test(env: &Env, sim: &mut Sim, p: &CarParams, kmh: f64, mode: Yaw) -> YawResp {
    let v = kmh * KMH;
    let rough = matches!(mode, Yaw::Stick | Yaw::Key | Yaw::Hold | Yaw::StickHold);
    let mut q = p.clone();
    q.start_gear = pick_gear(p, v);
    sim.car = Car::new(q);
    sim.shaper.reset();
    sim.terrain = if rough {
        Arc::new(Pad {
            t: env.road.terrain.clone(),
            s0: 14030.0,
        })
    } else {
        Arc::new(m7_physics::Flat::default())
    };
    sim.car.set_terrain(sim.terrain.clone());
    sim.layout = Layout::default();
    // (The lot's cones go with the lot: left in place they stood in the car's way.)
    sim.cones.clear();
    sim.teleport_level([0.0, 0.0], 0.0, 0.0);
    let hold_brake = RawInput {
        brake: 1.0,
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    };
    for _ in 0..400 {
        sim.tick(&hold_brake);
    }
    sim.car
        .set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
    let mut d = Drv {
        dir: 1.0,
        s: 0.0,
        ie: 0.0,
        last_shift: -1.0,
        auto_shift: false,
        gain: 1.0,
        wb: p.wheelbase,
    };
    let fl = sim.car.info().full_lock_deg.abs().to_radians();
    // Road-wheel angle (as a lock fraction) for a kinematic lateral acceleration `g`.
    let kin = |g: f64| (p.wheelbase * g * 9.81 / (v * v)).atan() / fl;
    let t_on = 2.0;
    let (len, total) = match mode {
        Yaw::Pulse | Yaw::Stick | Yaw::Key | Yaw::StickFlat => (0.3, 5.0),
        Yaw::Step | Yaw::StickStep => (4.0, 4.0),
        Yaw::Lane => (1.5, 5.0),
        Yaw::Hold | Yaw::StickHold => (0.0, 8.0),
    };
    let t0 = sim.car.time();
    let mut out = YawResp::default();
    let (mut after, mut peak_in, mut peak_after, mut n, mut s2) =
        (Vec::new(), 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut step_r, mut step_roll, mut step_g) = (Vec::new(), Vec::new(), Vec::new());
    let mut roll0 = 0.0;
    let mut v_min = v;
    loop {
        let t = sim.car.time() - t0;
        if t > t_on + total {
            break;
        }
        let (thr, brk) = d.pedals(sim, v);
        let u = t - t_on;
        let mut raw = RawInput {
            steer: 0.0,
            throttle: thr,
            brake: brk,
            direct_steer: true,
            direct_pedals: true,
            ..Default::default()
        };
        let on = (0.0..len).contains(&u);
        match mode {
            Yaw::Pulse if on => raw.steer = -kin(0.45) * (PI * u / len).sin(),
            Yaw::Step if u >= 0.0 => raw.steer = -kin(0.4) * (u / 0.1).min(1.0),
            Yaw::Lane if on => raw.steer = -kin(0.3) * (2.0 * PI * u / len).sin(),
            Yaw::Stick | Yaw::StickFlat if u >= 0.0 => {
                raw.direct_steer = false;
                raw.analog_steer = true;
                raw.steer = if on { -0.6 * (PI * u / len).sin() } else { 0.0 };
            }
            Yaw::StickHold => {
                raw.direct_steer = false;
                raw.analog_steer = true;
            }
            Yaw::StickStep if u >= 0.0 => {
                raw.direct_steer = false;
                raw.analog_steer = true;
                raw.steer = if kmh < 100.0 { -1.0 } else { -0.3 };
            }
            Yaw::Key if u >= 0.0 => {
                raw.direct_steer = false;
                raw.steer = if on { -1.0 } else { 0.0 };
            }
            _ => {}
        }
        sim.tick(&raw);
        let tl = sim.car.telemetry();
        let r = tl.yaw_rate.to_degrees();
        let roll = attitude(&sim.car).2.to_degrees();
        if u < 0.0 {
            roll0 = roll;
        }
        if matches!(mode, Yaw::Hold | Yaw::StickHold) && t > 1.0 {
            n += 1.0;
            s2 += r * r;
        }
        if on {
            peak_in = peak_in.max(r.abs());
        }
        if u >= 0.0 {
            out.peak = out.peak.max(r.abs());
            v_min = v_min.min(tl.speed);
        }
        // The stick's response peaks within the pulse (the law turns the wheel at once), so
        // its decay counts from the pulse on: the first extremum is the response itself.
        let from = if matches!(mode, Yaw::Stick | Yaw::StickFlat) {
            0.0
        } else {
            len
        };
        if u >= from && !matches!(mode, Yaw::Step | Yaw::StickStep) {
            after.push(r);
            peak_after = peak_after.max(r.abs());
        }
        if matches!(mode, Yaw::Step | Yaw::StickStep) && u >= 0.0 {
            step_r.push(r);
            step_roll.push(roll - roll0);
            step_g.push(tl.lat_g);
        }
    }
    sim.terrain = env.road.terrain.clone();
    out.spun = out.peak > 90.0 || v_min < 0.7 * v;
    match mode {
        Yaw::Pulse | Yaw::Stick | Yaw::Key | Yaw::Lane | Yaw::StickFlat => {
            out.decay = decay(&after, DT, if rough { 0.4 } else { 0.05 });
            out.residual = peak_after / peak_in.max(1e-9);
            if matches!(mode, Yaw::Stick | Yaw::StickFlat) {
                // From the pulse on, "after" includes the pulse: the residual is not defined.
                out.residual = f64::NAN;
            }
        }
        Yaw::Step => {
            (out.ss, out.step_over, out.step_settle) = step_stats(&step_r);
            (_, out.roll_over, out.roll_settle) = step_stats(&step_roll);
            let k = step_g.len();
            out.ss_g = step_g[k - 1000..].iter().sum::<f64>() / 1000.0;
        }
        Yaw::Hold | Yaw::StickHold => out.rms = (s2 / n.max(1.0)).sqrt(),
        Yaw::StickStep => {
            (out.ss, out.step_over, _) = step_stats(&step_r);
            out.step_settle = step_r
                .iter()
                .position(|r| r.abs() >= 0.9 * out.ss.abs())
                .map_or(f64::NAN, |i| i as f64 * DT);
        }
    }
    out
}

/// Stick and keyboard response of `p` at the speeds the stick law has to cover.
#[derive(Clone, Copy, Debug, Default)]
pub struct StickResp {
    /// Stick pulse on level ground at STICK_KMH: decay, peak yaw rate [deg/s], spun.
    pub pulse: [Decay; 5],
    pub pulse_peak: [f64; 5],
    pub pulse_spun: [bool; 5],
    /// Stick centred / wheel held straight on the rough pad at 80/120/160: yaw-rate RMS.
    pub hold_stick: [f64; 3],
    pub hold_wheel: [f64; 3],
    /// Stick step at 30/45/60 km/h (full) and 120/160 km/h (30 %): time to 90 % [s],
    /// overshoot [%].
    pub step_t90: [f64; 5],
    pub step_over: [f64; 5],
    /// Key tap at 50/80 km/h and stick pulse at 50/80 on the rough pad.
    pub key: [Decay; 2],
    /// On the real road at 130 km/h.
    pub road: Decay,
    pub road_spun: bool,
}

pub const STICK_KMH: [f64; 5] = [40.0, 80.0, 120.0, 160.0, 200.0];
pub const STEP_KMH: [f64; 5] = [30.0, 45.0, 60.0, 120.0, 160.0];

pub fn stick_resp(env: &Env, p: &CarParams) -> StickResp {
    let mut sim = Sim::new();
    let mut o = StickResp::default();
    for (i, k) in STICK_KMH.into_iter().enumerate() {
        let r = yaw_test(env, &mut sim, p, k, Yaw::StickFlat);
        (o.pulse[i], o.pulse_peak[i], o.pulse_spun[i]) = (r.decay, r.peak, r.spun);
    }
    for (i, k) in [80.0, 120.0, 160.0].into_iter().enumerate() {
        o.hold_stick[i] = yaw_test(env, &mut sim, p, k, Yaw::StickHold).rms;
        o.hold_wheel[i] = yaw_test(env, &mut sim, p, k, Yaw::Hold).rms;
    }
    for (i, k) in STEP_KMH.into_iter().enumerate() {
        let r = yaw_test(env, &mut sim, p, k, Yaw::StickStep);
        (o.step_t90[i], o.step_over[i]) = (r.step_settle, r.step_over);
    }
    for (i, k) in [50.0, 80.0].into_iter().enumerate() {
        o.key[i] = yaw_test(env, &mut sim, p, k, Yaw::Key).decay;
    }
    (o.road, o.road_spun) = stick_on_road(env, &mut sim, p);
    o
}

pub fn stick_table(names: &[&str], rs: &[StickResp]) -> String {
    let mut o = format!("{:<52}", "stick / keyboard metric");
    for n in names {
        let _ = write!(o, " {:>16}", n);
    }
    o.push('\n');
    let mut row = |label: String, f: &dyn Fn(&StickResp) -> String| {
        let _ = write!(o, "{label:<52}");
        for r in rs {
            let _ = write!(o, " {:>16}", f(r));
        }
        o.push('\n');
    };
    for (i, k) in STICK_KMH.into_iter().enumerate() {
        row(
            format!("stick pulse flat {k:.0}: overshoot / zeta / f"),
            &|r| {
                format!(
                    "{:.2}/{:.2}/{:.2}",
                    r.pulse[i].overshoot, r.pulse[i].zeta, r.pulse[i].f
                )
            },
        );
        row(format!("  peak yaw rate [deg/s], spun"), &|r| {
            format!(
                "{:.1}{}",
                r.pulse_peak[i],
                if r.pulse_spun[i] { " SPUN" } else { "" }
            )
        });
    }
    row(
        "stick pulse road 130 W 14420: overshoot / zeta / f".into(),
        &|r| {
            format!(
                "{:.2}/{:.2}/{:.2}{}",
                r.road.overshoot,
                r.road.zeta,
                r.road.f,
                if r.road_spun { " SPUN" } else { "" }
            )
        },
    );
    for (i, k) in [80, 120, 160].into_iter().enumerate() {
        row(
            format!("held straight {k}: yaw RMS stick / wheel [deg/s]"),
            &|r| format!("{:.2} / {:.2}", r.hold_stick[i], r.hold_wheel[i]),
        );
    }
    for (i, k) in STEP_KMH.into_iter().enumerate() {
        row(
            format!(
                "stick step {k:.0} ({}): t90 [s] / overshoot [%]",
                if k < 100.0 { "full" } else { "30 %" }
            ),
            &|r| format!("{:.3} / {:.0}", r.step_t90[i], r.step_over[i]),
        );
    }
    for (i, k) in [50, 80].into_iter().enumerate() {
        row(format!("key tap {k}: overshoot / zeta / f"), &|r| {
            format!(
                "{:.2}/{:.2}/{:.2}",
                r.key[i].overshoot, r.key[i].zeta, r.key[i].f
            )
        });
    }
    o
}

/// The gamepad stick law (`InputShaper::update`, the owner's "pendulum" on the real road
/// with the `road` setup): for `road` and `drift`, a full-stick pulse at 30/80/120/170 km/h
/// on the straight at 14450 and on level asphalt, full throttle in 1st after a stick tap,
/// a 15 deg slide at 35 and 80 km/h with the stick centred and the half-stick steps all
/// meet `pend_failures` (the full sweep to 200 km/h: `stick_pendulum_report`); the stick
/// centred on the rough pad is within 20 % of a wheel held straight (yaw-rate RMS); the
/// keyboard tap stays at a damping ratio of 0.45 or more at 50 and 80.
#[test]
fn stick_law_damped() {
    let Some(env) = Env::load() else { return };
    let drift =
        crate::control::setup_from_json("drift", crate::control::builtin_setup("drift").unwrap())
            .unwrap()
            .0;
    let kmh = [30.0, 80.0, 120.0, 170.0];
    let ps = [("road", road_setup()), ("drift", drift)];
    let (rs, holds): (Vec<PendReport>, Vec<[(f64, f64, f64); 3]>) = std::thread::scope(|sc| {
        let env = &env;
        let hs: Vec<_> = ps
            .iter()
            .map(|(_, p)| sc.spawn(move || pend_report(env, p, &kmh, &[PEND_ROAD[0], Ground::Lot])))
            .collect();
        let hh: Vec<_> = ps
            .iter()
            .map(|(_, p)| {
                sc.spawn(move || {
                    let mut sim = Sim::new();
                    [80.0, 120.0, 160.0].map(|k| {
                        (
                            yaw_test(env, &mut sim, p, k, Yaw::StickHold).rms,
                            yaw_test(env, &mut sim, p, k, Yaw::Hold).rms,
                            yaw_test(env, &mut sim, p, k * 0.5, Yaw::Key).decay.zeta,
                        )
                    })
                })
            })
            .collect();
        (
            hs.into_iter().map(|h| h.join().unwrap()).collect(),
            hh.into_iter().map(|h| h.join().unwrap()).collect(),
        )
    });
    let mut fail = Vec::new();
    for (((n, _), r), h) in ps.iter().zip(&rs).zip(&holds) {
        println!("{}", pend_table(n, r, &kmh));
        fail.extend(pend_failures(n, r, &kmh));
        for (k, (stick, wheel, key)) in h.iter().enumerate() {
            println!("{n}: held straight {}: stick {stick:.2} / wheel {wheel:.2} deg/s; key tap {} km/h zeta {key:.2}", [80, 120, 160][k], [40, 60, 80][k]);
            if *stick > 1.2 * wheel {
                fail.push(format!("{n}: stick centred {stick:.2} vs wheel {wheel:.2}"));
            }
            if *key < 0.45 {
                fail.push(format!("{n}: key tap zeta {key:.2}"));
            }
        }
    }
    assert!(fail.is_empty(), "{fail:#?}");
}

/// Stick and keyboard response, default and `drift` setups (ignored: the table only).
#[test]
#[ignore]
fn stick_probe() {
    let Some(env) = Env::load() else { return };
    let def = CarParams::roadster();
    let drift =
        crate::control::setup_from_json("drift", crate::control::builtin_setup("drift").unwrap())
            .unwrap()
            .0;
    let ps = [def, drift];
    let rs: Vec<StickResp> = std::thread::scope(|sc| {
        let hs: Vec<_> = ps
            .iter()
            .map(|p| {
                let env = &env;
                sc.spawn(move || stick_resp(env, p))
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    println!("{}", stick_table(&["default", "drift"], &rs));
}

/// The owner's case on the real road: westbound at 130 km/h on the straight (from 14560),
/// the follower driving; at 14420 a stick pulse as in `Yaw::Stick`, then the stick
/// centred: yaw-rate decay over the next 1.9 s (the car is still on the road), and whether it spun (past 90 deg/s or below 70 % speed).
fn stick_on_road(env: &Env, sim: &mut Sim, p: &CarParams) -> (Decay, bool) {
    let kmh = 130.0;
    let mut d = start(env, sim, p, 14560.0, -1.0, kmh, None, false);
    sim.shaper.reset();
    let mut t_in = None;
    let mut after = Vec::new();
    let mut spun = false;
    loop {
        let mut raw = d.follow(env, sim, kmh * KMH, 0.0);
        if d.s <= 14420.0 {
            let ti = *t_in.get_or_insert(sim.car.time());
            let u = sim.car.time() - ti;
            raw.direct_steer = false;
            raw.analog_steer = true;
            raw.steer = if u < 0.3 {
                -0.6 * (PI * u / 0.3).sin()
            } else {
                0.0
            };
            if u >= 0.3 {
                after.push(sim.car.telemetry().yaw_rate.to_degrees());
            }
            let tl = sim.car.telemetry();
            spun |= tl.yaw_rate.to_degrees().abs() > 90.0 || tl.speed < 0.7 * kmh * KMH;
            // With the stick centred nobody steers: by 2.3 s the car is off the road.
            if u > 2.2 {
                break;
            }
        }
        sim.tick(&raw);
        if sim.car.time() > 40.0 {
            break;
        }
    }
    (decay(&after, DT, 0.4), spun)
}

pub const WOBBLE_KMH: [f64; 3] = [80.0, 120.0, 160.0];

#[derive(Clone, Copy, Debug, Default)]
pub struct Wobble {
    /// Heave and pitch kicks at 100 km/h.
    pub body: [Decay; 2],
    /// Per speed of WOBBLE_KMH.
    pub pulse: [YawResp; 3],
    pub step: [YawResp; 3],
    pub lane: [YawResp; 3],
    pub stick: [YawResp; 3],
    pub key: [YawResp; 3],
    pub hold: [YawResp; 3],
    /// Stick pulse on the real road at 130 km/h.
    pub road_stick: Decay,
}

pub fn wobble(env: &Env, sim: &mut Sim, p: &CarParams) -> Wobble {
    let mut w = Wobble {
        body: body_kicks(p),
        ..Default::default()
    };
    for (i, kmh) in WOBBLE_KMH.into_iter().enumerate() {
        w.pulse[i] = yaw_test(env, sim, p, kmh, Yaw::Pulse);
        w.step[i] = yaw_test(env, sim, p, kmh, Yaw::Step);
        w.lane[i] = yaw_test(env, sim, p, kmh, Yaw::Lane);
        w.stick[i] = yaw_test(env, sim, p, kmh, Yaw::Stick);
        w.key[i] = yaw_test(env, sim, p, kmh, Yaw::Key);
        w.hold[i] = yaw_test(env, sim, p, kmh, Yaw::Hold);
    }
    w.road_stick = stick_on_road(env, sim, p).0;
    w
}

pub fn wobble_table(names: &[&str], ws: &[Wobble]) -> String {
    let mut o = format!("{:<58}", "wobble metric");
    for n in names {
        let _ = write!(o, " {:>16}", n);
    }
    o.push('\n');
    let mut row = |label: &str, f: &dyn Fn(&Wobble) -> String| {
        let _ = write!(o, "{label:<58}");
        for w in ws {
            let _ = write!(o, " {:>16}", f(w));
        }
        o.push('\n');
    };
    let dz = |d: &Decay| format!("{:.2}/{:.2}/{:.2}", d.overshoot, d.zeta, d.f);
    for (k, name) in ["heave", "pitch"].into_iter().enumerate() {
        row(
            &format!("(w) {name} kick 100: overshoot / zeta / f [Hz]"),
            &|w| dz(&w.body[k]),
        );
        row(
            &format!("(w) {name} kick 100: settle [s] / extrema >10 %"),
            &|w| format!("{:.2} / {}", w.body[k].settle, w.body[k].n_over),
        );
    }
    for (i, kmh) in WOBBLE_KMH.into_iter().enumerate() {
        row(
            &format!("(y) {kmh:.0}: wheel step: yaw overshoot [%] / settle [s]"),
            &|w| format!("{:.1} / {:.2}", w.step[i].step_over, w.step[i].step_settle),
        );
        row(
            &format!("(y) {kmh:.0}: wheel step: roll overshoot [%] / settle [s]"),
            &|w| format!("{:.1} / {:.2}", w.step[i].roll_over, w.step[i].roll_settle),
        );
        row(
            &format!("(y) {kmh:.0}: wheel step: steady r [deg/s] / lat g"),
            &|w| format!("{:.1} / {:.2}", w.step[i].ss, w.step[i].ss_g),
        );
        row(
            &format!("(y) {kmh:.0}: wheel pulse: overshoot / zeta / f"),
            &|w| dz(&w.pulse[i].decay),
        );
        row(
            &format!("(y) {kmh:.0}: lane change: residual / zeta"),
            &|w| format!("{:.2} / {:.2}", w.lane[i].residual, w.lane[i].decay.zeta),
        );
        row(
            &format!("(y) {kmh:.0}: stick pulse: overshoot / zeta / f"),
            &|w| dz(&w.stick[i].decay),
        );
        row(
            &format!("(y) {kmh:.0}: stick pulse: settle [s] / extrema >10 %"),
            &|w| {
                format!(
                    "{:.2} / {}",
                    w.stick[i].decay.settle, w.stick[i].decay.n_over
                )
            },
        );
        row(
            &format!("(y) {kmh:.0}: key tap: overshoot / zeta / f"),
            &|w| dz(&w.key[i].decay),
        );
        row(
            &format!("(y) {kmh:.0}: held straight: yaw-rate RMS [deg/s]"),
            &|w| format!("{:.2}", w.hold[i].rms),
        );
    }
    row(
        "(y) road 130 W at 14420: stick pulse: overshoot / zeta / f",
        &|w| dz(&w.road_stick),
    );
    row(
        "(y) road 130 W: stick pulse: settle [s] / extrema >10 %",
        &|w| format!("{:.2} / {}", w.road_stick.settle, w.road_stick.n_over),
    );
    o
}

pub fn wobble_all(env: &Env, ps: &[CarParams]) -> Vec<Wobble> {
    std::thread::scope(|sc| {
        let hs: Vec<_> = ps
            .iter()
            .map(|p| {
                sc.spawn(move || {
                    let mut sim = env.sim();
                    wobble(env, &mut sim, p)
                })
            })
            .collect();
        hs.into_iter()
            .map(|h| h.join().expect("wobble thread"))
            .collect()
    })
}

/// `PROBE` setups (as in `road_setup_probe`) after the default and `road`: wobble table.
#[test]
#[ignore]
fn wobble_probe() {
    let Some(env) = Env::load() else { return };
    let def = CarParams::roadster();
    let spec = std::env::var("PROBE").unwrap_or_default();
    let mut ps = vec![def.clone(), road_setup()];
    let mut names = vec!["default".to_string(), "road".to_string()];
    for g in spec.split(';').filter(|g| !g.trim().is_empty()) {
        let ch: Vec<(String, f64)> = g
            .split_whitespace()
            .map(|kv| {
                let (k, v) = kv.split_once('=').unwrap();
                (k.to_string(), v.parse().unwrap())
            })
            .collect();
        ps.push(with(
            &def,
            &ch.iter().map(|(k, v)| (k.as_str(), *v)).collect::<Vec<_>>(),
        ));
        names.push(format!("#{}", names.len()));
        println!("#{}: {}", names.len() - 1, g.trim());
    }
    let ws = wobble_all(&env, &ps);
    println!(
        "{}",
        wobble_table(&names.iter().map(|s| s.as_str()).collect::<Vec<_>>(), &ws)
    );
}

// ---------------------------------------------------------------------------------------
// The whole route

#[derive(Clone, Copy, Debug, Default)]
pub struct Route {
    pub mean_kmh: f64,
    pub min_margin: f64,
    pub min_margin_s: f64,
    /// Separate episodes with a wheel off the asphalt / touching a rail.
    pub offs: u32,
    pub rail_hits: u32,
    pub under: f64,
    pub cv: [f64; 2],
    pub fz_min: f64,
    pub bump: f64,
}

/// The scene tests' fast drive (up to `vmax`, 0.7 g in the bends, braking at 0.8 g for
/// every bend in the next 300 m) from `s0` to `s1`, with the rails.
fn route(env: &Env, sim: &mut Sim, p: &CarParams, s0: f64, s1: f64, vmax: f64) -> Route {
    let dir = (s1 - s0).signum();
    let mut d = start(env, sim, p, s0, dir, 0.0, Some(1), true);
    d.auto_shift = true;
    let (a_lat, a_brk) = (0.7 * 9.81, 0.8 * 9.81);
    let mut out = Route {
        min_margin: f64::INFINITY,
        ..Default::default()
    };
    let mut ride = Ride::new();
    let (mut off, mut rail) = (false, false);
    let t0 = sim.car.time();
    let mut dist = 0.0;
    while (s1 - d.s) * dir > 0.0 {
        let mut v_set = vmax;
        let mut a = 0.0;
        while a < 300.0 {
            let k = env.kap[env.idx(d.s + dir * a)].abs().max(1e-4);
            let vc = (a_lat / k).sqrt();
            v_set = v_set.min((vc * vc + 2.0 * a_brk * (a - 5.0).max(0.0)).sqrt());
            a += 2.0;
        }
        let raw = d.follow(env, sim, v_set, 0.0);
        sim.tick(&raw);
        let o = observe(env, sim, &d, 0.0);
        dist += o.v * DT;
        if sim.car.time() - t0 > 3.0 {
            if o.margin < out.min_margin {
                out.min_margin = o.margin;
                out.min_margin_s = d.s;
            }
            if o.margin < 0.0 && !off {
                out.offs += 1;
            }
            off = o.margin < 0.0;
            if o.rail > 0.0 && !rail {
                out.rail_hits += 1;
            }
            rail = o.rail > 0.0;
            out.under = out.under.max(o.under);
            ride.add(&o, p);
        }
        if sim.car.time() - t0 > 3600.0 || sim.fault.is_some() {
            break;
        }
    }
    let ride = ride.finish();
    out.mean_kmh = 3.6 * dist / (sim.car.time() - t0);
    out.cv = [ride.cv(0), ride.cv(1)];
    out.fz_min = ride.fz_min;
    out.bump = ride.bump;
    out
}

// ---------------------------------------------------------------------------------------
// All metrics

#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub model: RideModel,
    /// Straight at 100 / 140 / 170 km/h, crest at 140, viaduct at 140, owner's stretch.
    pub straight: [Ride; 3],
    pub crest: Ride,
    pub bridge: Ride,
    pub owner: Route,
    pub braking: Braking,
    pub s_bend: Corner,
    pub sweeper: Corner,
    pub us_grad: f64,
    /// Step steer [100 lift, 100 throttle, 140 lift, 140 throttle].
    pub step: [Abuse; 4],
    /// Lift-off at mid-bend: sweeper, S-bend.
    pub lift: [Abuse; 2],
    /// Full throttle from the apex: 2nd in the 23 m hairpin, 3rd in the S-bend.
    pub apex: [Abuse; 2],
    pub brake_turn: Abuse,
    pub verge: Verge,
    pub route: [Route; 2],
}

/// Lift-off speeds: fixed (about 95 % of the default setup's limit), the same for every setup.
pub const LIFT_KMH: [f64; 2] = [114.0, 88.0];

/// Everything but the whole-route drive (`full` adds it).
pub fn evaluate(env: &Env, sim: &mut Sim, p: &CarParams, full: bool) -> Metrics {
    let t0 = std::time::Instant::now();
    let lap = |what: &str| {
        if std::env::var_os("EVAL_TRACE").is_some() {
            eprintln!("  {what} done at {:.1} s", t0.elapsed().as_secs_f64());
        }
    };
    let mut m = Metrics {
        model: ride_model(p),
        ..Default::default()
    };
    for (i, kmh) in [100.0, 140.0, 170.0].into_iter().enumerate() {
        m.straight[i] = ride_run(env, sim, p, 14030.0, 14530.0, kmh);
    }
    m.crest = ride_run(env, sim, p, 11200.0, 11480.0, 140.0);
    m.bridge = ride_run(env, sim, p, 27870.0, 28330.0, 140.0);
    m.owner = route(env, sim, p, 26530.0, 25600.0, 165.0 * KMH);
    lap("m.owner = route(env, sim, p, 2");
    m.braking = braking(env, sim, p);
    lap("m.braking = braking(env, sim, ");
    let mut us = Vec::new();
    m.sweeper = corner(env, sim, p, &SWEEPER, Some(&mut us));
    m.us_grad = us_gradient(&us);
    lap("m.us_grad = us_gradient(&us);");
    m.s_bend = corner(env, sim, p, &S_BEND, None);
    lap("m.s_bend = corner(env, sim, p,");
    for (i, (kmh, thr)) in [(100.0, false), (100.0, true), (140.0, false), (140.0, true)]
        .into_iter()
        .enumerate()
    {
        m.step[i] = step_steer(env, sim, p, kmh, thr, 0.8);
    }
    m.lift[0] = lift_off(env, sim, p, &SWEEPER, 15190.0, LIFT_KMH[0]);
    m.lift[1] = lift_off(env, sim, p, &S_BEND, 17650.0, LIFT_KMH[1]);
    lap("m.lift[1] = lift_off(env, sim,");
    m.apex[0] = apex_throttle(env, sim, p, 3600.0, 3668.0, 50.0, 2);
    m.apex[1] = apex_throttle(env, sim, p, 17600.0, 17662.0, 80.0, 3);
    m.brake_turn = brake_and_turn(env, sim, p, 100.0);
    lap("m.brake_turn = brake_and_turn(");
    m.verge = verge(env, sim, p);
    lap("m.verge = verge(env, sim, p);");
    if full {
        let ss = env.road.terrain.samples(0);
        let closed = m7_scene::format::flags::CLOSED;
        let lo = ss
            .iter()
            .find(|q| q.flags & closed == 0)
            .map_or(0.0, |q| q.s)
            + 30.0;
        let hi = ss
            .iter()
            .rev()
            .find(|q| q.flags & closed == 0)
            .map_or(0.0, |q| q.s)
            - 30.0;
        m.route[0] = route(env, sim, p, lo, hi, 200.0 * KMH);
        m.route[1] = route(env, sim, p, hi, lo, 200.0 * KMH);
    }
    m
}

/// Evaluate several setups in parallel (one simulation per thread).
pub fn evaluate_all(env: &Env, ps: &[CarParams], full: bool) -> Vec<Metrics> {
    std::thread::scope(|sc| {
        let hs: Vec<_> = ps
            .iter()
            .map(|p| {
                sc.spawn(move || {
                    let mut sim = env.sim();
                    evaluate(env, &mut sim, p, full)
                })
            })
            .collect();
        hs.into_iter()
            .map(|h| h.join().expect("evaluation thread"))
            .collect()
    })
}

// ---------------------------------------------------------------------------------------
// Report

fn yn(b: bool) -> &'static str {
    if b {
        "YES"
    } else {
        "no"
    }
}

/// Side-by-side table of metrics (columns: one per setup).
pub fn table(names: &[&str], ms: &[Metrics]) -> String {
    let mut o = format!("{:<58}", "metric");
    for n in names {
        let _ = write!(o, " {:>14}", n);
    }
    o.push('\n');
    let mut row = |label: &str, f: &dyn Fn(&Metrics) -> String| {
        let _ = write!(o, "{label:<58}");
        for m in ms {
            let _ = write!(o, " {:>14}", f(m));
        }
        o.push('\n');
    };
    row("ride frequency F / R, spring only [Hz]", &|m| {
        format!("{:.2} / {:.2}", m.model.f[0], m.model.f[1])
    });
    row("ride frequency F / R, with tyre [Hz]", &|m| {
        format!("{:.2} / {:.2}", m.model.f_tyre[0], m.model.f_tyre[1])
    });
    row("damping ratio F bump / rebound", &|m| {
        format!("{:.2} / {:.2}", m.model.zeta_bump[0], m.model.zeta_reb[0])
    });
    row("damping ratio R bump / rebound", &|m| {
        format!("{:.2} / {:.2}", m.model.zeta_bump[1], m.model.zeta_reb[1])
    });
    for (i, kmh) in [100, 140, 170].into_iter().enumerate() {
        row(
            &format!("(a) straight {kmh}: wheel-load CV front / rear"),
            &|m| format!("{:.3} / {:.3}", m.straight[i].cv(0), m.straight[i].cv(1)),
        );
        row(
            &format!("(a) straight {kmh}: heave RMS [m/s2] / pitch RMS [deg/s]"),
            &|m| {
                format!(
                    "{:.2} / {:.2}",
                    m.straight[i].heave(),
                    m.straight[i].pitch()
                )
            },
        );
        row(&format!("(a) straight {kmh}: min wheel load [N]"), &|m| {
            format!("{:.0}", m.straight[i].fz_min)
        });
        row(
            &format!("(a) straight {kmh}: bump / droop stop time [%]"),
            &|m| {
                format!(
                    "{:.1} / {:.1}",
                    100.0 * m.straight[i].bump,
                    100.0 * m.straight[i].droop
                )
            },
        );
        row(
            &format!("(a) straight {kmh}: mean front axle load [N]"),
            &|m| format!("{:.0}", m.straight[i].mean(0)),
        );
    }
    for (name, f) in [
        ("crest 140", (|m: &Metrics| m.crest) as fn(&Metrics) -> Ride),
        ("viaduct 140", |m: &Metrics| m.bridge),
    ] {
        row(&format!("(a) {name}: wheel-load CV front / rear"), &|m| {
            format!("{:.3} / {:.3}", f(m).cv(0), f(m).cv(1))
        });
        row(&format!("(a) {name}: min wheel load [N]"), &|m| {
            format!("{:.0}", f(m).fz_min)
        });
        row(&format!("(a) {name}: bump / droop stop time [%]"), &|m| {
            format!("{:.1} / {:.1}", 100.0 * f(m).bump, 100.0 * f(m).droop)
        });
    }
    row(
        "(a) owner's stretch W (fast follower): CV front / rear",
        &|m| format!("{:.3} / {:.3}", m.owner.cv[0], m.owner.cv[1]),
    );
    row(
        "(a) owner's stretch: min wheel load [N] / bump stop [%]",
        &|m| format!("{:.0} / {:.1}", m.owner.fz_min, 100.0 * m.owner.bump),
    );
    row("(a) owner's stretch: peak underbody force [N]", &|m| {
        format!("{:.0}", m.owner.under)
    });
    row(
        "(a) owner's stretch: mean speed [km/h] / min margin [m]",
        &|m| format!("{:.1} / {:.2}", m.owner.mean_kmh, m.owner.min_margin),
    );
    let b = |m: &Metrics| m.braking;
    row(
        "(b) 150-60 downhill, best pedal: distance [m] (pedal)",
        &|m| format!("{:.1} ({:.2})", b(m).best.dist, b(m).best_pedal),
    );
    row("(b) keyboard brake: distance [m] / peak beta [deg]", &|m| {
        format!("{:.1} / {:.2}", b(m).key.dist, b(m).key.beta)
    });
    row("(b) full pedal: distance [m] / first lock", &|m| {
        format!(
            "{:.1} / {}",
            b(m).full.dist,
            ["none", "front", "rear"][b(m).full.first_lock as usize]
        )
    });
    row("(b) lowest pedal locking front / rear (2 = never)", &|m| {
        format!("{:.2} / {:.2}", b(m).p_front, b(m).p_rear)
    });
    row(
        "(b) best pedal: peak beta [deg] / peak yaw rate [deg/s]",
        &|m| format!("{:.2} / {:.1}", b(m).best.beta, b(m).best.r),
    );
    row("(b) rear wheel-load CV under >0.8 g (best pedal)", &|m| {
        format!("{:.3}", b(m).best.rear_cv)
    });
    for (name, f) in [
        ("S-bend", (|m: &Metrics| m.s_bend) as fn(&Metrics) -> Corner),
        ("sweeper", |m: &Metrics| m.sweeper),
    ] {
        row(
            &format!("(c) {name}: max speed holding the lane [km/h]"),
            &|m| format!("{:.0}", f(m).vmax),
        );
        row(
            &format!("(c) {name}: at max: peak beta [deg] / peak lat g"),
            &|m| format!("{:.2} / {:.2}", f(m).beta, f(m).lat_g),
        );
        row(&format!("(c) {name}: at max: min wheel load [N]"), &|m| {
            format!("{:.0}", f(m).fz_min)
        });
        row(
            &format!("(c) {name}: +2 km/h: peak beta / beta rate [deg/s]"),
            &|m| format!("{:.1} / {:.0}", f(m).over_beta, f(m).over_rate),
        );
        row(
            &format!("(c) {name}: +2 km/h: spun / peak deviation [m]"),
            &|m| format!("{} / {:.2}", yn(f(m).over_spin), f(m).over_dev),
        );
    }
    row("(c) understeer gradient, sweeper 0.3-0.8 g [deg/g]", &|m| {
        format!("{:.2}", m.us_grad)
    });
    for (i, name) in ["100 lift", "100 throttle", "140 lift", "140 throttle"]
        .into_iter()
        .enumerate()
    {
        row(
            &format!("(d) key step steer {name}: peak beta [deg] / spun"),
            &|m| format!("{:.1} / {}", m.step[i].beta, yn(m.step[i].spin)),
        );
        row(
            &format!("(d) key step steer {name}: recovery [s] / off"),
            &|m| format!("{:.2} / {}", m.step[i].recover, yn(m.step[i].off)),
        );
    }
    for (i, name) in [
        format!("sweeper {:.0}", LIFT_KMH[0]),
        format!("S-bend {:.0}", LIFT_KMH[1]),
    ]
    .iter()
    .enumerate()
    {
        row(
            &format!("(d) lift-off {name}: d-beta to oversteer / peak [deg]"),
            &|m| format!("{:.2} / {:.1}", m.lift[i].dbeta, m.lift[i].beta),
        );
        row(&format!("(d) lift-off {name}: spun / off"), &|m| {
            format!("{} / {}", yn(m.lift[i].spin), yn(m.lift[i].off))
        });
    }
    for (i, name) in ["2nd, 23 m hairpin", "3rd, S-bend"].into_iter().enumerate() {
        row(
            &format!("(d) throttle key at apex, {name}: peak beta / spun"),
            &|m| format!("{:.1} / {}", m.apex[i].beta, yn(m.apex[i].spin)),
        );
        row(&format!("(d) throttle key at apex, {name}: off"), &|m| {
            yn(m.apex[i].off).to_string()
        });
    }
    row("(d) brake key into S-bend at 100: peak beta / spun", &|m| {
        format!("{:.1} / {}", m.brake_turn.beta, yn(m.brake_turn.spin))
    });
    row("(d) brake key into S-bend at 100: recovery / off", &|m| {
        format!("{:.2} / {}", m.brake_turn.recover, yn(m.brake_turn.off))
    });
    row("(e) verge 100 km/h: depth beyond edge [m]", &|m| {
        format!("{:.2}", m.verge.depth)
    });
    row(
        "(e) verge: peak yaw rate back on [deg/s] / peak beta",
        &|m| format!("{:.1} / {:.2}", m.verge.r, m.verge.beta),
    );
    row("(e) verge: overshoot past lane centre [m]", &|m| {
        format!("{:.2}", m.verge.overshoot)
    });
    for (i, name) in ["eastbound", "westbound"].into_iter().enumerate() {
        row(&format!("(f) route {name}: mean speed [km/h]"), &|m| {
            format!("{:.1}", m.route[i].mean_kmh)
        });
        row(
            &format!("(f) route {name}: min wheel margin [m] (at s)"),
            &|m| {
                format!(
                    "{:.2} ({:.0})",
                    m.route[i].min_margin, m.route[i].min_margin_s
                )
            },
        );
        row(
            &format!("(f) route {name}: off-asphalt episodes / rail hits"),
            &|m| format!("{} / {}", m.route[i].offs, m.route[i].rail_hits),
        );
        row(&format!("(f) route {name}: CV F / R, min load [N]"), &|m| {
            format!(
                "{:.3}/{:.3} {:.0}",
                m.route[i].cv[0], m.route[i].cv[1], m.route[i].fz_min
            )
        });
        row(
            &format!("(f) route {name}: bump stop [%] / underbody [N]"),
            &|m| format!("{:.2} / {:.0}", 100.0 * m.route[i].bump, m.route[i].under),
        );
    }
    o
}

#[test]
#[ignore]
fn road_eval_report() {
    let Some(env) = Env::load() else { return };
    let t0 = std::time::Instant::now();
    let ps = [CarParams::roadster(), road_setup()];
    let full = std::env::var("FULL").is_ok();
    let ms = evaluate_all(&env, &ps, full);
    println!("{}", table(&["default", "road"], &ms));
    println!(
        "{}",
        wobble_table(&["default", "road"], &wobble_all(&env, &ps))
    );
    println!("({:.0} s)", t0.elapsed().as_secs_f64());
}

/// The built-in `road` setup as full parameters.
pub fn road_setup() -> CarParams {
    crate::control::setup_from_json("road", crate::control::builtin_setup("road").unwrap())
        .unwrap()
        .0
}

/// The criteria `road` was chosen for, against the default (`d`, `wd`): the failures.
/// The tolerances leave room for small physics changes (see docs/manual.md, "Setups").
pub fn road_checks(d: &Metrics, r: &Metrics, wd: &Wobble, wr: &Wobble) -> Vec<String> {
    let mut fail = Vec::new();
    let mut check = |ok: bool, what: String| {
        if !ok {
            fail.push(what);
        }
    };
    // Braking: the default locks the rears first (lowest locking pedal); `road` the fronts.
    check(
        d.braking.p_rear < d.braking.p_front,
        format!(
            "default: rear lock first ({} / {})",
            d.braking.p_front, d.braking.p_rear
        ),
    );
    check(
        r.braking.p_front < r.braking.p_rear,
        format!(
            "road: front lock first ({} / {})",
            r.braking.p_front, r.braking.p_rear
        ),
    );
    // Keyboard brake on the downhill: about half the body slip (0.79 -> 0.41 deg).
    check(
        r.braking.key.beta < 0.7 * d.braking.key.beta,
        format!(
            "key-brake beta {} vs {}",
            r.braking.key.beta, d.braking.key.beta
        ),
    );
    // Stopping distance: allowed to be up to 1 m longer (measured +0.2 m).
    check(
        r.braking.best.dist < d.braking.best.dist + 1.0,
        format!(
            "brake distance {} vs {}",
            r.braking.best.dist, d.braking.best.dist
        ),
    );
    // Ride: wheel-load CV on the straight at 140 lower at the front (measured -3 %) and no
    // higher at the rear (measured -2 %; the rear rebound is kept at 0.66 of critical for
    // body control, which gives back part of the rear CV the softer rebound had bought).
    let (cr, cd) = (r.straight[1].cv(0), d.straight[1].cv(0));
    check(cr < 0.99 * cd, format!("front CV {cr} vs {cd}"));
    let (cr, cd) = (r.straight[1].cv(1), d.straight[1].cv(1));
    check(cr < cd, format!("rear CV {cr} vs {cd}"));
    // No new underbody strikes on the owner's stretch from the longer bump-stop gap.
    check(
        r.owner.under <= d.owner.under + 100.0,
        format!("owner underbody {} vs {}", r.owner.under, d.owner.under),
    );
    // Owner's stretch: front bump-stop time cut (2.1 -> 0.0 %); front CV may be a little
    // worse (measured +1 %).
    check(
        r.owner.bump < 0.25 * d.owner.bump,
        format!("bump-stop time {} vs {}", r.owner.bump, d.owner.bump),
    );
    check(
        r.owner.cv[0] < 1.03 * d.owner.cv[0],
        format!("owner front CV {} vs {}", r.owner.cv[0], d.owner.cv[0]),
    );
    // Cornering no worse beyond one refinement step; balance still mild understeer.
    check(
        r.s_bend.vmax >= d.s_bend.vmax - 1.0 && r.sweeper.vmax >= d.sweeper.vmax - 1.0,
        format!(
            "vmax S-bend {} vs {}, sweeper {} vs {}",
            r.s_bend.vmax, d.s_bend.vmax, r.sweeper.vmax, d.sweeper.vmax
        ),
    );
    check(
        (0.5..3.0).contains(&r.us_grad),
        format!("understeer gradient {}", r.us_grad),
    );
    // No spin in any abuse case.
    for a in r
        .step
        .iter()
        .chain(&r.lift)
        .chain(&r.apex)
        .chain([&r.brake_turn])
    {
        check(!a.spin, format!("road setup spun: {a:?}"));
    }
    // Wobble. Body: heave and pitch kicks settle with at most 10 % overshoot (damping ratio
    // 0.6 or more; measured none / 5 %).
    for (k, name) in ["heave", "pitch"].into_iter().enumerate() {
        check(
            wr.body[k].overshoot <= 0.10,
            format!("{name} kick overshoot {:.2}", wr.body[k].overshoot),
        );
    }
    for i in 0..WOBBLE_KMH.len() {
        let kmh = WOBBLE_KMH[i];
        // Hands fixed: step overshoot and settling, pulse decay, lane-change residual and the
        // yaw-rate RMS on the rough straight no worse than the default (measured equal), the
        // step at most 20 % overshoot (measured 14 % at 160) and roll overshoot under 5 %.
        let (s, sd) = (&wr.step[i], &wd.step[i]);
        check(
            s.step_over <= (sd.step_over + 3.0).min(20.0),
            format!(
                "{kmh}: yaw step overshoot {:.1} vs {:.1} %",
                s.step_over, sd.step_over
            ),
        );
        check(
            s.step_settle <= sd.step_settle + 0.1,
            format!(
                "{kmh}: yaw step settle {:.2} vs {:.2} s",
                s.step_settle, sd.step_settle
            ),
        );
        check(
            s.roll_over <= 5.0,
            format!("{kmh}: roll overshoot {:.1} %", s.roll_over),
        );
        check(
            wr.pulse[i].decay.zeta >= wd.pulse[i].decay.zeta - 0.05,
            format!(
                "{kmh}: wheel pulse zeta {:.2} vs {:.2}",
                wr.pulse[i].decay.zeta, wd.pulse[i].decay.zeta
            ),
        );
        check(
            wr.lane[i].residual <= wd.lane[i].residual + 0.05,
            format!(
                "{kmh}: lane-change residual {:.2} vs {:.2}",
                wr.lane[i].residual, wd.lane[i].residual
            ),
        );
        check(
            wr.hold[i].rms <= 1.1 * wd.hold[i].rms,
            format!(
                "{kmh}: held-straight yaw RMS {:.2} vs {:.2}",
                wr.hold[i].rms, wd.hold[i].rms
            ),
        );
        // Keyboard tap: the keys' own centring decays with at most ~20 % overshoot
        // (zeta >= 0.45; measured 0.56-0.66), no worse than the default.
        let (k, kd) = (wr.key[i].decay.zeta, wd.key[i].decay.zeta);
        check(
            k >= 0.45 && k >= kd - 0.05,
            format!("{kmh}: key tap zeta {k:.2} vs {kd:.2}"),
        );
        // Gamepad stick: no worse than the default. Its absolute damping is set by the
        // game's stick law (see `stick_law_damped`), not by the setup.
        let (st, sd) = (wr.stick[i].decay.zeta, wd.stick[i].decay.zeta);
        check(
            st >= sd - 0.05,
            format!("{kmh}: stick pulse zeta {st:.2} vs {sd:.2}"),
        );
    }
    fail
}

/// `road` against the default on the real road (skipped without the baked scene).
#[test]
fn road_setup_beats_default_on_the_road() {
    let Some(env) = Env::load() else { return };
    let ps = [CarParams::roadster(), road_setup()];
    let ms = evaluate_all(&env, &ps, false);
    let ws = wobble_all(&env, &ps);
    println!("{}", table(&["default", "road"], &ms));
    println!("{}", wobble_table(&["default", "road"], &ws));
    let fail = road_checks(&ms[0], &ms[1], &ws[0], &ws[1]);
    assert!(fail.is_empty(), "road setup: {fail:#?}");
}

/// Knife-edge check: each value `road` changes moved by -10 % and +10 % (brake bias:
/// +-0.02, see docs/manual.md), the checks re-run on every variant.
#[test]
#[ignore]
fn road_setup_knife_edge() {
    let Some(env) = Env::load() else { return };
    let road = road_setup();
    let doc: serde_json::Value =
        serde_json::from_str(crate::control::builtin_setup("road").unwrap()).unwrap();
    let mut ps = vec![CarParams::roadster(), road.clone()];
    let mut names = vec!["default".to_string(), "road".to_string()];
    for (k, v) in doc["values"].as_object().unwrap() {
        let x = v.as_f64().unwrap();
        let steps: [f64; 2] = if k == "brakes.bias" {
            [x - 0.02, x + 0.02]
        } else {
            [0.9 * x, 1.1 * x]
        };
        for y in steps {
            ps.push(with(&road, &[(k.as_str(), y)]));
            names.push(format!("{k}={}", crate::control::sig(y)));
        }
    }
    let ms = evaluate_all(&env, &ps, false);
    let ws = wobble_all(&env, &ps);
    let mut flips = 0;
    for k in 1..ps.len() {
        let fail = road_checks(&ms[0], &ms[k], &ws[0], &ws[k]);
        println!(
            "{:<32} {}",
            names[k],
            if fail.is_empty() {
                "pass".to_string()
            } else {
                format!("FAIL {fail:?}")
            }
        );
        flips += (!fail.is_empty()) as usize;
    }
    let short: Vec<String> = (0..names.len()).map(|k| format!("#{k}")).collect();
    println!(
        "{}",
        table(&short.iter().map(|s| s.as_str()).collect::<Vec<_>>(), &ms)
    );
    println!(
        "{}",
        wobble_table(&short.iter().map(|s| s.as_str()).collect::<Vec<_>>(), &ws)
    );
    assert_eq!(flips, 0, "knife edge");
}

// ---------------------------------------------------------------------------------------
// Search

/// Setup knobs searched: (tunable, step, lowest, highest). The bounds are what is sensible
/// on this car, narrower than the tunable ranges: tyre stiffness (the pressure proxy) at
/// most 15 % below nominal (about -0.3 bar), bump-stop gaps within the travel the
/// underbody clearance allows.
const KNOBS: &[(&str, f64, f64, f64)] = &[
    ("front.spring_rate", 3000.0, 14000.0, 30000.0),
    ("rear.spring_rate", 4000.0, 20000.0, 40000.0),
    ("front.bump_damping", 400.0, 800.0, 4000.0),
    ("front.rebound_damping", 600.0, 1500.0, 6000.0),
    ("rear.bump_damping", 400.0, 800.0, 4000.0),
    ("rear.rebound_damping", 600.0, 1500.0, 6000.0),
    ("front.arb_rate", 3000.0, 0.0, 20000.0),
    ("brakes.bias", 0.02, 0.55, 0.72),
    ("brakes.max_torque", 250.0, 2800.0, 4000.0),
    ("lsd.ramp_coast", 0.1, 0.0, 0.5),
    ("front.bump_gap", 10.0, 30.0, 60.0),
    ("rear.bump_gap", 10.0, 30.0, 60.0),
    ("tyre.front.radial_stiffness", 15000.0, 170000.0, 230000.0),
    ("tyre.rear.radial_stiffness", 15000.0, 170000.0, 230000.0),
];

fn with(p: &CarParams, changes: &[(&str, f64)]) -> CarParams {
    let mut q = p.clone();
    for &(n, x) in changes {
        let t = crate::tuning::find(n).expect(n);
        (t.set)(&mut q, x.clamp(t.min, t.max));
    }
    q
}

fn get(p: &CarParams, n: &str) -> f64 {
    (crate::tuning::find(n).expect(n).get)(p)
}

/// Lower is better; the default scores 15 (see the terms). `why` lists the terms.
pub fn cost(m: &Metrics, b: &Metrics, p: &CarParams) -> (f64, String) {
    let mut c = 0.0;
    let mut why = String::new();
    let mut add = |v: f64, tag: &str| {
        c += v;
        let _ = write!(why, "{tag} {v:.2}  ");
    };
    // Ride: wheel-load variation relative to the default (10 numbers, 3 at par).
    let cvs = |m: &Metrics| {
        let mut v = Vec::new();
        for r in [m.straight[1], m.straight[2], m.crest, m.bridge] {
            v.push(r.cv(0));
            v.push(r.cv(1));
        }
        v.push(m.owner.cv[0]);
        v.push(m.owner.cv[1]);
        v
    };
    let (cm, cb) = (cvs(m), cvs(b));
    add(
        8.0 * cm.iter().zip(&cb).map(|(x, y)| x / y).sum::<f64>() / cm.len() as f64,
        "cv",
    );
    // No bump-stop contact in normal driving (time fraction, 2 % = 0.4).
    add(
        20.0 * (m.owner.bump
            + m.straight.iter().map(|r| r.bump).sum::<f64>()
            + m.crest.bump
            + m.bridge.bump),
        "bumpstop",
    );
    // Braking: fronts lock before rears by 0.05 of pedal or more; rear load steadiness.
    let bk = &m.braking;
    add(
        10.0 * (0.05 - (bk.p_rear - bk.p_front)).max(0.0),
        "rearlock",
    );
    add(2.0 * bk.best.rear_cv / b.braking.best.rear_cv, "rearcv");
    add(
        0.5 * (bk.best.dist / b.braking.best.dist + bk.key.dist / b.braking.key.dist),
        "dist",
    );
    // Cornering speed: a few % at most.
    for (x, y) in [
        (m.s_bend.vmax, b.s_bend.vmax),
        (m.sweeper.vmax, b.sweeper.vmax),
    ] {
        let r = x / y.max(1.0);
        add(10.0 * (1.0 - r) + 40.0 * (0.97 - r).max(0.0), "vmax");
    }
    // Mild steady-state understeer.
    add(
        3.0 * (1.0 - m.us_grad).max(0.0)
            + (m.us_grad - 3.0).max(0.0)
            + if m.us_grad.is_nan() { 5.0 } else { 0.0 },
        "us",
    );
    // Abuse: no spin, small slip, quick recovery.
    let spins = m
        .step
        .iter()
        .chain(&m.lift)
        .chain(&m.apex)
        .chain([&m.brake_turn])
        .filter(|a| a.spin)
        .count();
    add(10.0 * spins as f64, "spin");
    let sb = |m: &Metrics| m.step.iter().map(|a| a.beta).sum::<f64>();
    add(sb(m) / sb(b), "stepbeta");
    let lb = |m: &Metrics| {
        m.lift.iter().map(|a| a.dbeta.max(0.0)).sum::<f64>()
            + m.apex.iter().map(|a| a.beta).sum::<f64>()
            + m.brake_turn.beta
    };
    add(lb(m) / lb(b), "abuse");
    add(0.5 * m.verge.r / b.verge.r, "verge");
    // Few, small changes.
    let def = CarParams::roadster();
    let mut reg = 0.0;
    for (n, ..) in KNOBS {
        let t = crate::tuning::find(n).unwrap();
        let (x, x0) = ((t.get)(p), (t.get)(&def));
        reg += ((x - x0) / (t.max - t.min)).powi(2) * 10.0
            + if (x - x0).abs() > 1e-9 { 0.1 } else { 0.0 };
    }
    add(reg, "reg");
    (c, why)
}

fn describe(p: &CarParams) -> String {
    let def = CarParams::roadster();
    KNOBS
        .iter()
        .filter(|(n, ..)| (get(p, n) - get(&def, n)).abs() > 1e-9)
        .map(|(n, ..)| format!("{n}={}", crate::control::sig(get(p, n))))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Coordinate search from the default (or `START="name=value ..."`): each sweep tries
/// +-step on every knob in parallel, moves along the best improving knobs, halves the
/// steps when nothing improves. Log to `SEARCH_LOG` (default: stdout only).
#[test]
#[ignore]
fn road_setup_search() {
    let Some(env) = Env::load() else { return };
    let def = CarParams::roadster();
    let base = evaluate_all(&env, std::slice::from_ref(&def), false).remove(0);
    let log = |line: &str| {
        println!("{line}");
        if let Ok(path) = std::env::var("SEARCH_LOG") {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(f, "{line}");
            }
        }
    };
    let mut cur = def.clone();
    if let Ok(sp) = std::env::var("START") {
        let ch: Vec<(String, f64)> = sp
            .split_whitespace()
            .map(|kv| {
                let (k, v) = kv.split_once('=').unwrap();
                (k.to_string(), v.parse().unwrap())
            })
            .collect();
        cur = with(
            &def,
            &ch.iter().map(|(k, v)| (k.as_str(), *v)).collect::<Vec<_>>(),
        );
    }
    let mut m_cur = evaluate_all(&env, std::slice::from_ref(&cur), false).remove(0);
    let (mut c_cur, why) = cost(&m_cur, &base, &cur);
    log(&format!("start {c_cur:.3} [{}] {why}", describe(&cur)));
    let mut steps: Vec<f64> = KNOBS.iter().map(|k| k.1).collect();
    let min_steps = steps.clone();
    let sweeps: usize = std::env::var("SWEEPS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(6);
    for sweep in 0..sweeps {
        let mut cands = Vec::new();
        let mut tags = Vec::new();
        for (i, (n, ..)) in KNOBS.iter().enumerate() {
            for sgn in [-1.0, 1.0] {
                let x = get(&cur, n) + sgn * steps[i];
                let (_, _, lo, hi) = KNOBS[i];
                if x < lo - 1e-9 || x > hi + 1e-9 {
                    continue;
                }
                cands.push(with(&cur, &[(n, x)]));
                tags.push((i, sgn));
            }
        }
        let ms = evaluate_all(&env, &cands, false);
        let mut scored: Vec<(f64, usize)> = ms
            .iter()
            .zip(&cands)
            .enumerate()
            .map(|(k, (m, p))| (cost(m, &base, p).0, k))
            .collect();
        scored.sort_by(|a, b| a.0.total_cmp(&b.0));
        for &(c, k) in scored.iter().take(6) {
            let (i, sgn) = tags[k];
            log(&format!(
                "  sweep {sweep}: {} {:+} -> {c:.3} ({})",
                KNOBS[i].0,
                sgn * steps[i],
                cost(&ms[k], &base, &cands[k]).1
            ));
        }
        // Combine the best improving move per knob (up to 3), keep the combination if it
        // beats the best single move.
        let mut best_single = scored[0];
        let mut moves = Vec::new();
        let mut used = Vec::new();
        for &(c, k) in &scored {
            let (i, _) = tags[k];
            if c < c_cur - 0.02 && !used.contains(&i) && moves.len() < 3 {
                used.push(i);
                moves.push(k);
            }
        }
        if moves.is_empty() {
            for (s, m) in steps.iter_mut().zip(&min_steps) {
                *s = (*s * 0.5).max(0.25 * m);
            }
            log(&format!("sweep {sweep}: no improvement, steps halved"));
            continue;
        }
        if moves.len() > 1 {
            let mut comb = cur.clone();
            for &k in &moves {
                let (i, sgn) = tags[k];
                let n = KNOBS[i].0;
                comb = with(&comb, &[(n, get(&comb, n) + sgn * steps[i])]);
            }
            let mc = evaluate_all(&env, std::slice::from_ref(&comb), false).remove(0);
            let cc = cost(&mc, &base, &comb).0;
            if cc < best_single.0 {
                cands.push(comb);
                best_single = (cc, cands.len() - 1);
                m_cur = mc;
                cur = cands[best_single.1].clone();
                c_cur = cc;
                log(&format!(
                    "sweep {sweep}: combined {} moves -> {c_cur:.3} [{}]",
                    moves.len(),
                    describe(&cur)
                ));
                continue;
            }
        }
        cur = cands[best_single.1].clone();
        m_cur = ms[best_single.1].clone();
        c_cur = best_single.0;
        log(&format!(
            "sweep {sweep}: single move -> {c_cur:.3} [{}]",
            describe(&cur)
        ));
    }
    log(&format!(
        "final {c_cur:.3} [{}] {}",
        describe(&cur),
        cost(&m_cur, &base, &cur).1
    ));
    log(&table(&["default", "search"], &[base, m_cur]));
}

/// Evaluate setups given as `PROBE="name=value name=value; name=value"` (each `;`-separated
/// group is one setup on top of the default) against the default, in parallel.
#[test]
#[ignore]
fn road_setup_probe() {
    let Some(env) = Env::load() else { return };
    let def = CarParams::roadster();
    let spec = std::env::var("PROBE").unwrap_or_default();
    let mut ps = vec![def.clone()];
    let mut names = vec!["default".to_string()];
    for g in spec.split(';').filter(|g| !g.trim().is_empty()) {
        let ch: Vec<(String, f64)> = g
            .split_whitespace()
            .map(|kv| {
                let (k, v) = kv.split_once('=').unwrap();
                (k.to_string(), v.parse().unwrap())
            })
            .collect();
        ps.push(with(
            &def,
            &ch.iter().map(|(k, v)| (k.as_str(), *v)).collect::<Vec<_>>(),
        ));
        names.push(format!("#{}", names.len()));
        println!("#{}: {}", names.len() - 1, g.trim());
    }
    let full = std::env::var("FULL").is_ok();
    let ms = evaluate_all(&env, &ps, full);
    for (k, m) in ms.iter().enumerate() {
        println!("{} cost {}", names[k], cost(m, &ms[0], &ps[k]).1);
    }
    println!(
        "{}",
        table(&names.iter().map(|s| s.as_str()).collect::<Vec<_>>(), &ms)
    );
}

#[test]
#[ignore]
fn road_eval_debug() {
    let Some(env) = Env::load() else { return };
    let mut sim = env.sim();
    let p = CarParams::roadster();
    for i in 0..=10 {
        let pedal = 0.5 + 0.05 * i as f64;
        let r = brake_run(&env, &mut sim, &p, pedal, false);
        println!("pedal {pedal:.2}: {r:?}");
    }
    println!("key: {:?}", brake_run(&env, &mut sim, &p, KEY_BRAKE, true));
}

// ---------------------------------------------------------------------------------------
// Stick pendulum: the owner's drive 21 (road setup, gamepad stick, "a lot of pendulum
// effect"). Hands-off stick pulses at 30-200 km/h on the real road and on level asphalt,
// full throttle in 1st with the stick centred, slide recovery with the stick centred, and
// the recording's inputs replayed from its recorded state.

/// Where a stick manoeuvre runs: road 0 at station `s` (right-hand lane, `dir` +1 along s;
/// the follower drives the lead-in), or level asphalt (the lot's surface, open space).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ground {
    Road(f64, f64),
    Lot,
}

/// Hands-off result: yaw-rate extrema after the input (deg/s, alternating sign, above the
/// noise), the decay, the largest ratio of successive extrema above 10 % of the first (> 1:
/// growing), spun; the
/// throttle run's yaw-rate peak-to-peak (and its largest |r| in `settle`); the recovery's swings (yaw-rate half cycles past
/// 0.05 rad/s after the first) and time until |r| stays under 0.05 rad/s.
#[derive(Clone, Debug, Default)]
pub struct Pend {
    pub ext: Vec<f64>,
    pub decay: Decay,
    pub growth: f64,
    pub spun: bool,
    pub pp: f64,
    pub swings: u32,
    pub settle: f64,
}

/// Extrema of `x` merged by sign, those above `floor` only.
fn extrema(x: &[f64], floor: f64) -> Vec<f64> {
    let mut ext: Vec<f64> = Vec::new();
    for i in 1..x.len().saturating_sub(1) {
        let peak = (x[i] >= x[i - 1] && x[i] > x[i + 1]) || (x[i] <= x[i - 1] && x[i] < x[i + 1]);
        if !peak || x[i].abs() < floor {
            continue;
        }
        match ext.last_mut() {
            Some(l) if (*l > 0.0) == (x[i] > 0.0) => {
                if x[i].abs() > l.abs() {
                    *l = x[i];
                }
            }
            _ => ext.push(x[i]),
        }
    }
    ext
}

fn pend_of(r: &[f64], floor: f64, spun: bool) -> Pend {
    let ext = extrema(r, floor);
    let a0 = ext.first().map_or(0.0, |a| a.abs());
    let big: Vec<f64> = ext
        .iter()
        .cloned()
        .take_while(|e| e.abs() > 0.1 * a0)
        .collect();
    let growth = big
        .windows(2)
        .map(|w| (w[1] / w[0]).abs())
        .fold(0.0, f64::max);
    Pend {
        decay: decay(r, DT, floor),
        growth,
        spun,
        ext,
        ..Default::default()
    }
}

/// The car on `g` rolling at `kmh` in `gear` (None: the lowest under 6500 rpm). On the road
/// the start is `lead` m before the station.
fn stick_start(
    env: &Env,
    sim: &mut Sim,
    p: &CarParams,
    g: Ground,
    kmh: f64,
    gear: Option<i32>,
    lead: f64,
) -> Drv {
    match g {
        Ground::Road(s, dir) => {
            let mut d = start(env, sim, p, s - dir * lead, dir, kmh, gear, false);
            d.auto_shift = false;
            d
        }
        Ground::Lot => {
            let v = kmh * KMH;
            let mut q = p.clone();
            q.start_gear = gear.unwrap_or_else(|| pick_gear(p, v));
            sim.car = Car::new(q);
            sim.terrain = Arc::new(m7_physics::Flat::default());
            sim.car.set_terrain(sim.terrain.clone());
            sim.layout = Layout::default();
            sim.teleport_level([0.0, 0.0], 0.0, 0.0);
            let hold = RawInput {
                brake: 1.0,
                direct_pedals: true,
                direct_steer: true,
                ..Default::default()
            };
            for _ in 0..400 {
                sim.tick(&hold);
            }
            if v > 0.0 {
                sim.car
                    .set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
            }
            Drv {
                dir: 1.0,
                s: 0.0,
                ie: 0.0,
                last_shift: -1.0,
                auto_shift: false,
                gain: 1.0,
                wb: p.wheelbase,
            }
        }
    }
}

/// (i) Stick half-sine pulse (0.3 s, `amp` of full stick, left) at `kmh` on `g`, then the
/// stick centred for 3 s, speed held with the pedals: the yaw rate from the pulse on (its
/// first extremum is the response to the pulse, the rest the swing back).
pub fn stick_pulse(env: &Env, sim: &mut Sim, p: &CarParams, g: Ground, kmh: f64, amp: f64) -> Pend {
    let v = kmh * KMH;
    let mut d = stick_start(env, sim, p, g, kmh, None, (2.0 * v).clamp(60.0, 95.0));
    let mut t_in = None;
    let (mut after, mut spun) = (Vec::new(), false);
    loop {
        let mut raw = match g {
            Ground::Road(..) => d.follow(env, sim, v, 0.0),
            Ground::Lot => {
                let (throttle, brake) = d.pedals(sim, v);
                RawInput {
                    throttle,
                    brake,
                    direct_steer: true,
                    direct_pedals: true,
                    ..Default::default()
                }
            }
        };
        let go = match g {
            Ground::Road(s, dir) => (d.s - s) * dir >= 0.0,
            Ground::Lot => sim.car.time() > 1.5,
        };
        if go || t_in.is_some() {
            let ti = *t_in.get_or_insert(sim.car.time());
            let u = sim.car.time() - ti;
            raw.direct_steer = false;
            raw.analog_steer = true;
            raw.steer = if u < 0.3 {
                -amp * (PI * u / 0.3).sin()
            } else {
                0.0
            };
            after.push(sim.car.telemetry().yaw_rate.to_degrees());
            let tl = sim.car.telemetry();
            spun |= tl.yaw_rate.to_degrees().abs() > 90.0 || tl.speed < 0.7 * v;
            let off = matches!(g, Ground::Road(..)) && observe(env, sim, &d, 0.0).margin < -1.0;
            if u > 3.3 || spun || off || sim.fault.is_some() {
                break;
            }
        }
        sim.tick(&raw);
        if sim.car.time() > 60.0 || sim.fault.is_some() {
            spun |= sim.fault.is_some();
            break;
        }
    }
    pend_of(&after, 0.4, spun)
}

/// (ii) Full throttle in 1st from 20 km/h, a full stick tap left (0.1 s, as in the
/// recording at 22.2 s) then the stick centred, for 3 s or to 7000 rpm: the yaw-rate
/// extrema and peak-to-peak from 0.5 s after the tap [deg/s].
pub fn stick_launch(env: &Env, sim: &mut Sim, p: &CarParams, g: Ground) -> Pend {
    let _ = stick_start(env, sim, p, g, 20.0, Some(1), 0.0);
    sim.shaper.reset();
    let t0 = sim.car.time();
    let mut r = Vec::new();
    let mut spun = false;
    while sim.car.time() - t0 < 3.0 && sim.fault.is_none() {
        let steer = if sim.car.time() - t0 < 0.1 { -1.0 } else { 0.0 };
        let raw = RawInput {
            steer,
            analog_steer: true,
            throttle: 1.0,
            analog_pedals: true,
            ..Default::default()
        };
        sim.tick(&raw);
        let tl = sim.car.telemetry();
        if sim.car.time() - t0 > 0.6 {
            r.push(tl.yaw_rate.to_degrees());
        }
        spun |= tl.yaw_rate.to_degrees().abs() > 90.0;
        if tl.rpm > 7000.0 || spun {
            break;
        }
    }
    let mut o = pend_of(&r, 0.4, spun);
    o.settle = r.iter().fold(0.0f64, |a, b| a.max(b.abs()));
    o.pp = r.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
        - r.iter().cloned().fold(f64::INFINITY, f64::min);
    o
}

/// (iii) Slide recovery on level asphalt: at `kmh` with the body slip at `beta` deg (tail
/// out to the right in a left turn: the rear slip angle about the same) and the yaw rate
/// of a 0.8 g turn still rotating into the slide, throttle at 0.2, the stick centred for
/// 5 s: swings until the yaw rate stays under 0.05 rad/s, spun.
pub fn stick_recover(env: &Env, sim: &mut Sim, p: &CarParams, kmh: f64, beta: f64) -> Pend {
    stick_recover_catch(env, sim, p, kmh, beta, 0.0)
}

/// `stick_recover` with the thumb catching the slide: full stick towards opposite lock for
/// the first `catch_s` seconds (a flick), then centred.
pub fn stick_recover_catch(
    env: &Env,
    sim: &mut Sim,
    p: &CarParams,
    kmh: f64,
    beta: f64,
    catch_s: f64,
) -> Pend {
    let v = kmh * KMH;
    let _ = stick_start(env, sim, p, Ground::Lot, 0.0, Some(pick_gear(p, v)), 0.0);
    let b = beta.to_radians();
    sim.car.set_motion(
        Vector3::new(v * b.cos(), 0.0, v * b.sin()),
        Vector3::new(0.0, 0.8 * 9.81 / v, 0.0),
    );
    sim.shaper.reset();
    let (mut r, mut spun) = (Vec::new(), false);
    let mut opposite = 0.0;
    for i in 0..5000 {
        if i == 1 {
            // Opposite lock: against the rear slip angle (it has the sign of the turn),
            // after one step so the telemetry is of the slide.
            let t = sim.car.telemetry();
            opposite = -(t.wheels[2].alpha + t.wheels[3].alpha).signum();
        }
        let raw = RawInput {
            steer: if (i as f64) * DT < catch_s {
                opposite
            } else {
                0.0
            },
            analog_steer: true,
            throttle: 0.2,
            analog_pedals: true,
            ..Default::default()
        };
        sim.tick(&raw);
        let car = &sim.car;
        let vb = car.chassis_pose().rotation.inverse() * car.velocity();
        let beta = vb.z.atan2(vb.x).to_degrees();
        spun |= beta.abs() > 90.0;
        r.push(car.telemetry().yaw_rate.to_degrees());
        if spun {
            break;
        }
    }
    let lim = 0.05f64.to_degrees();
    let mut o = pend_of(&r, lim, spun);
    o.swings = o.ext.len().saturating_sub(1) as u32;
    o.settle = r
        .iter()
        .rposition(|x| x.abs() > lim)
        .map_or(0.0, |i| (i + 1) as f64 * DT);
    o
}

/// Speeds of the hands-off pulses [km/h].
pub const PEND_KMH: [f64; 8] = [30.0, 60.0, 80.0, 100.0, 120.0, 140.0, 170.0, 200.0];
/// Road stations of the pulses: the two longest straights of road 0 (14030-14550, plan
/// radius over 850 m, westbound; 1850-2200, over 650 m, eastbound). The recording's own
/// stretches (25100, 26400) are bends of 61 and 82 m radius, which a car with the stick
/// centred leaves within a second whatever the law.
pub const PEND_ROAD: [Ground; 2] = [Ground::Road(14450.0, -1.0), Ground::Road(1950.0, 1.0)];

/// All stick pendulum cases for setup `p`.
#[derive(Clone, Debug, Default)]
pub struct PendReport {
    pub grounds: Vec<Ground>,
    /// Per ground and speed.
    pub pulse: Vec<Vec<Pend>>,
    /// Road 14450 and lot.
    pub launch: Vec<Pend>,
    /// 35 and 80 km/h.
    pub recover: Vec<Pend>,
    /// Half-stick step at 50 and 100 km/h on the lot: time to 90 % of the steady lateral g [s].
    pub t90: Vec<f64>,
}

/// (v) Half-stick step (left) at `kmh` on level asphalt, speed held: time to 90 % of the
/// steady lateral acceleration (mean over the last second of 4 s) [s].
pub fn stick_step_t90(env: &Env, sim: &mut Sim, p: &CarParams, kmh: f64) -> f64 {
    let v = kmh * KMH;
    let mut d = stick_start(env, sim, p, Ground::Lot, kmh, None, 0.0);
    let t0 = sim.car.time();
    let mut g = Vec::new();
    loop {
        let t = sim.car.time() - t0;
        if t > 5.0 || sim.fault.is_some() {
            break;
        }
        let (throttle, brake) = d.pedals(sim, v);
        let mut raw = RawInput {
            throttle,
            brake,
            direct_steer: true,
            direct_pedals: true,
            ..Default::default()
        };
        if t >= 1.0 {
            raw.direct_steer = false;
            raw.analog_steer = true;
            raw.steer = -0.5;
        }
        sim.tick(&raw);
        if t >= 1.0 {
            g.push(sim.car.telemetry().lat_g.abs());
        }
    }
    let k = g.len();
    if k < 2000 {
        return f64::NAN;
    }
    let ss = g[k - 1000..].iter().sum::<f64>() / 1000.0;
    g.iter()
        .position(|x| *x >= 0.9 * ss)
        .map_or(f64::NAN, |i| i as f64 * DT)
}

/// All stick pendulum cases for setup `p`: pulses at `kmh` on `grounds` (one thread each),
/// the launches, recoveries and steps on another.
pub fn pend_report(env: &Env, p: &CarParams, kmh: &[f64], grounds: &[Ground]) -> PendReport {
    pend_report_flick(env, p, kmh, grounds, true)
}

/// `pend_report` with flick steering on or off.
pub fn pend_report_flick(
    env: &Env,
    p: &CarParams,
    kmh: &[f64],
    grounds: &[Ground],
    flick: bool,
) -> PendReport {
    let amp: f64 = std::env::var("PEND_AMP")
        .ok()
        .and_then(|a| a.parse().ok())
        .unwrap_or(1.0);
    std::thread::scope(|sc| {
        let pulses: Vec<Vec<_>> = grounds
            .iter()
            .map(|&g| {
                sc.spawn(move || {
                    let mut sim = env.sim();
                    sim.shaper.flick = flick;
                    kmh.iter()
                        .map(|&k| stick_pulse(env, &mut sim, p, g, k, amp))
                        .collect::<Vec<_>>()
                })
            })
            .map(|h| vec![h])
            .collect();
        let rest = sc.spawn(move || {
            let mut sim = env.sim();
            sim.shaper.flick = flick;
            let launch = vec![
                stick_launch(env, &mut sim, p, PEND_ROAD[0]),
                stick_launch(env, &mut sim, p, Ground::Lot),
            ];
            let recover = vec![
                stick_recover(env, &mut sim, p, 35.0, 15.0),
                stick_recover(env, &mut sim, p, 80.0, 15.0),
            ];
            let t90 = vec![
                stick_step_t90(env, &mut sim, p, 50.0),
                stick_step_t90(env, &mut sim, p, 100.0),
            ];
            (launch, recover, t90)
        });
        let pulse = pulses
            .into_iter()
            .map(|mut v| v.pop().unwrap().join().unwrap())
            .collect();
        let (launch, recover, t90) = rest.join().unwrap();
        PendReport {
            grounds: grounds.to_vec(),
            pulse,
            launch,
            recover,
            t90,
        }
    })
}

pub fn pend_table(name: &str, r: &PendReport, kmh: &[f64]) -> String {
    let mut o = format!("--- {name}\n");
    for (gi, row) in r.pulse.iter().enumerate() {
        let gn = match r.grounds[gi] {
            Ground::Road(s, d) => format!("road {s:.0} {}", if d > 0.0 { "E" } else { "W" }),
            Ground::Lot => "lot".to_string(),
        };
        for (k, pd) in row.iter().enumerate() {
            let e: Vec<String> = pd.ext.iter().take(5).map(|x| format!("{x:+.1}")).collect();
            let _ = writeln!(
                o,
                "pulse {gn:<13} {:>4.0} km/h: zeta {:.2} over {:.2} growth {:.2}{} ext [{}]",
                kmh[k],
                pd.decay.zeta,
                pd.decay.overshoot,
                pd.growth,
                if pd.spun { " SPUN" } else { "" },
                e.join(" ")
            );
        }
    }
    for (i, n) in ["road 14450", "lot"].iter().enumerate() {
        let l = &r.launch[i];
        let _ = writeln!(
            o,
            "launch 1st full throttle {n:<10}: yaw p-p {:.1} deg/s, max |r| {:.1}{}",
            l.pp,
            l.settle,
            if l.spun { " SPUN" } else { "" }
        );
    }
    for (i, k) in [35, 80].iter().enumerate() {
        let c = &r.recover[i];
        let e: Vec<String> = c.ext.iter().take(6).map(|x| format!("{x:+.0}")).collect();
        let _ = writeln!(
            o,
            "recover 15 deg at {k} km/h: swings {} settle {:.2} s{} ext [{}]",
            c.swings,
            c.settle,
            if c.spun { " SPUN" } else { "" },
            e.join(" ")
        );
    }
    let _ = writeln!(
        o,
        "half-stick step t90 lat g: 50 km/h {:.3} s, 100 km/h {:.3} s",
        r.t90[0], r.t90[1]
    );
    o
}

/// What the stick law has to give (the failures): after a full-stick pulse the yaw rate
/// decays with a damping ratio of 0.6 or more, or at most one overshoot and that under 25 %
/// (road noise under 3 deg/s not counted), and never grows; no spin; full throttle in 1st
/// after a stick tap: |yaw rate| within 0.15 rad/s (8.6 deg/s) from 0.5 s after the tap;
/// a 15 deg slide caught with the stick centred in at most two swings, no spin; a
/// half-stick step reaches 90 % of its lateral g no more than 20 % later than the slip law
/// did (`T90_SLIP_LAW`).
pub fn pend_failures(name: &str, r: &PendReport, kmh: &[f64]) -> Vec<String> {
    let mut f = Vec::new();
    for (gi, row) in r.pulse.iter().enumerate() {
        for (k, pd) in row.iter().enumerate() {
            let a0 = pd.ext.first().map_or(0.0, |a| a.abs());
            let overs = pd
                .ext
                .iter()
                .skip(1)
                .filter(|e| e.abs() > (0.1 * a0).max(3.0))
                .count();
            let ok = !pd.spun
                && pd.growth < 1.0
                && (pd.decay.zeta >= 0.6 || (overs <= 1 && pd.decay.overshoot < 0.25));
            if !ok {
                f.push(format!("{name}: pulse {:?} {} km/h: zeta {:.2} overshoot {:.2} growth {:.2} spun {} ext {:?}", r.grounds[gi], kmh[k], pd.decay.zeta, pd.decay.overshoot, pd.growth, pd.spun, pd.ext));
            }
        }
    }
    for l in &r.launch {
        if l.spun || l.settle > 0.15f64.to_degrees() {
            f.push(format!("{name}: launch max |r| {:.1} deg/s", l.settle));
        }
    }
    for c in &r.recover {
        if c.spun || c.swings > 2 {
            f.push(format!(
                "{name}: recovery swings {} spun {}",
                c.swings, c.spun
            ));
        }
    }
    for (i, t) in r.t90.iter().enumerate() {
        if !(*t <= 1.2 * T90_SLIP_LAW[i]) {
            f.push(format!(
                "{name}: half-stick t90 {t:.3} s vs {:.3}",
                T90_SLIP_LAW[i]
            ));
        }
    }
    f
}

/// Half-stick step at 50 and 100 km/h on the `road` setup with the slip law the stick had
/// before (stick centred = zero front slip angle): time to 90 % lateral g [s].
pub const T90_SLIP_LAW: [f64; 2] = [0.353, 0.417];

/// The stick pendulum report for the `road`, default and `drift` setups at every speed
/// 30-200 km/h, both road straights and level asphalt, with the checks of `pend_failures`
/// (ignored, about 20 s). `SETUP=road` runs one; `PEND_AMP=0.5` changes the pulse;
/// `FLICK=0` turns flick steering off (the plain stick).
#[test]
#[ignore]
fn stick_pendulum_report() {
    let Some(env) = Env::load() else { return };
    let drift =
        crate::control::setup_from_json("drift", crate::control::builtin_setup("drift").unwrap())
            .unwrap()
            .0;
    let only = std::env::var("SETUP").unwrap_or_default();
    let mut fail = Vec::new();
    for (n, p) in [
        ("road", road_setup()),
        ("default", CarParams::roadster()),
        ("drift", drift),
    ] {
        if !only.is_empty() && only != n {
            continue;
        }
        let r = pend_report_flick(
            &env,
            &p,
            &PEND_KMH,
            &[PEND_ROAD[0], PEND_ROAD[1], Ground::Lot],
            std::env::var("FLICK").map_or(true, |f| f != "0"),
        );
        println!("{}", pend_table(n, &r, &PEND_KMH));
        fail.extend(pend_failures(n, &r, &PEND_KMH));
    }
    assert!(fail.is_empty(), "{fail:#?}");
}

/// How the thumb's input reaches the car in the flick evaluations: the stick with flick
/// steering off (the plain proportional stick) or on, or the arrow keys.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Thumb {
    Off,
    On,
    Key,
}

impl Thumb {
    pub const ALL: [Thumb; 3] = [Thumb::Off, Thumb::On, Thumb::Key];
    pub fn name(self) -> &'static str {
        match self {
            Thumb::Off => "flick off",
            Thumb::On => "flick on",
            Thumb::Key => "keyboard",
        }
    }
}

/// On level asphalt at `kmh`, speed held with the pedals: the stick at raw travel
/// `travel(t)` (−1..1, before the response curve; through the default curve to `steer`) or,
/// for `Thumb::Key`, the arrow key held while |travel| ≥ 0.5, for `secs` from t = 0 (after
/// 0.5 s rolling straight with the stick centred). Rows (t [s], road-wheel angle [deg,
/// positive right], lateral g), one per millisecond.
pub fn thumb_run(
    env: &Env,
    sim: &mut Sim,
    p: &CarParams,
    kmh: f64,
    mode: Thumb,
    secs: f64,
    travel: &dyn Fn(f64) -> f64,
) -> Vec<[f64; 3]> {
    let v = kmh * KMH;
    let mut d = stick_start(env, sim, p, Ground::Lot, kmh, None, 0.0);
    sim.shaper.reset();
    sim.shaper.flick = mode == Thumb::On;
    let t0 = sim.car.time() + 0.5;
    let mut rows = Vec::new();
    loop {
        let t = sim.car.time() - t0;
        if t > secs || sim.fault.is_some() {
            break;
        }
        let (throttle, brake) = d.pedals(sim, v);
        let x = if t >= 0.0 { travel(t) } else { 0.0 };
        let raw = match mode {
            Thumb::Key => RawInput {
                steer: if x.abs() >= 0.5 { x.signum() } else { 0.0 },
                throttle,
                brake,
                direct_pedals: true,
                ..Default::default()
            },
            _ => RawInput {
                steer: crate::response::Curve::PAD.apply_signed(x),
                stick_travel: Some(x),
                analog_steer: true,
                throttle,
                brake,
                direct_pedals: true,
                ..Default::default()
            },
        };
        sim.tick(&raw);
        if t >= 0.0 {
            rows.push([
                t,
                sim.shaper.steer * sim.shaper.full_lock_deg,
                sim.car.telemetry().lat_g,
            ]);
        }
    }
    rows
}

/// Flick taps: `n` full flicks left of `on` s every `period` s.
pub fn flicks(n: usize, on: f64, period: f64) -> impl Fn(f64) -> f64 {
    move |t: f64| {
        let k = (t / period).floor();
        if k < n as f64 && t - k * period < on {
            -1.0
        } else {
            0.0
        }
    }
}

/// Three 100 ms flicks 150 ms apart at `kmh`: per flick the largest |road-wheel angle| from
/// its start to the next one's and the angle just before the next [deg]; the peak |lateral
/// g| over 2 s.
#[derive(Clone, Copy, Debug, Default)]
pub struct Taps {
    pub peak: [f64; 3],
    pub before_next: [f64; 3],
    pub peak_g: f64,
}

pub fn flick_taps(env: &Env, sim: &mut Sim, p: &CarParams, kmh: f64, mode: Thumb) -> Taps {
    flick_taps_every(env, sim, p, kmh, mode, 0.25)
}

/// `flick_taps` with the flicks `period` s apart (start to start).
pub fn flick_taps_every(
    env: &Env,
    sim: &mut Sim,
    p: &CarParams,
    kmh: f64,
    mode: Thumb,
    period: f64,
) -> Taps {
    let on = 0.1;
    let rows = thumb_run(env, sim, p, kmh, mode, 2.0, &flicks(3, on, period));
    let mut o = Taps::default();
    for k in 0..3 {
        let (a, b) = (k as f64 * period, (k + 1) as f64 * period);
        let w: Vec<&[f64; 3]> = rows.iter().filter(|r| r[0] >= a && r[0] < b).collect();
        o.peak[k] = w.iter().fold(0.0f64, |m, r| m.max(r[1].abs()));
        o.before_next[k] = w.last().map_or(f64::NAN, |r| r[1].abs());
    }
    o.peak_g = rows.iter().fold(0.0f64, |m, r| m.max(r[2].abs()));
    o
}

/// Everything the flick evaluations report, for setup `p`.
#[derive(Clone, Debug, Default)]
pub struct FlickReport {
    /// [speed 60, 100][Thumb::ALL].
    pub taps: [[Taps; 3]; 2],
    /// The same with 40 ms between the flicks.
    pub taps_close: [[Taps; 3]; 2],
    /// Slow ramp to 50 % travel over 1 s at 60 and 100 km/h: largest |on − off| road-wheel
    /// angle over 1.5 s [deg], and the angle reached (off) [deg].
    pub ramp_diff: [f64; 2],
    pub ramp_angle: [f64; 2],
    /// Full stick held 3 s at 30 and 50 km/h (a hairpin): final angle (mean of the last
    /// 0.5 s; at 50 the tail is out by then and the slide mode sets it) off / on [deg] and
    /// time to 90 % of it off / on [s].
    pub hairpin: [[f64; 4]; 2],
    /// `stick_recover` (stick centred) and `stick_recover_catch` (0.15 s full opposite
    /// lock), 15 deg at 35 and 80 km/h, off / on.
    pub recover: [[Pend; 2]; 2],
    pub catch: [[Pend; 2]; 2],
}

pub const FLICK_TAP_KMH: [f64; 2] = [60.0, 100.0];
pub const FLICK_HAIRPIN_KMH: [f64; 2] = [30.0, 50.0];

pub fn flick_report(env: &Env, p: &CarParams) -> FlickReport {
    let mut o = FlickReport::default();
    let mut sim = env.sim();
    for (i, k) in FLICK_TAP_KMH.into_iter().enumerate() {
        for (j, m) in Thumb::ALL.into_iter().enumerate() {
            o.taps[i][j] = flick_taps(env, &mut sim, p, k, m);
            o.taps_close[i][j] = flick_taps_every(env, &mut sim, p, k, m, 0.14);
        }
        let ramp = |t: f64| -0.5 * t.min(1.0);
        let off = thumb_run(env, &mut sim, p, k, Thumb::Off, 1.5, &ramp);
        let on = thumb_run(env, &mut sim, p, k, Thumb::On, 1.5, &ramp);
        o.ramp_diff[i] = off
            .iter()
            .zip(&on)
            .fold(0.0f64, |m, (a, b)| m.max((a[1] - b[1]).abs()));
        o.ramp_angle[i] = off.last().map_or(f64::NAN, |r| r[1].abs());
    }
    for (i, k) in FLICK_HAIRPIN_KMH.into_iter().enumerate() {
        for (j, m) in [Thumb::Off, Thumb::On].into_iter().enumerate() {
            let rows = thumb_run(env, &mut sim, p, k, m, 3.0, &|_| -1.0);
            let last = &rows[rows.len() - 500..];
            let fin = last.iter().map(|r| r[1].abs()).sum::<f64>() / last.len() as f64;
            o.hairpin[i][j] = fin;
            o.hairpin[i][2 + j] = rows
                .iter()
                .find(|r| r[1].abs() >= 0.9 * fin)
                .map_or(f64::NAN, |r| r[0]);
        }
    }
    for (i, k) in [35.0, 80.0].into_iter().enumerate() {
        for (j, f) in [false, true].into_iter().enumerate() {
            sim.shaper.flick = f;
            o.recover[i][j] = stick_recover(env, &mut sim, p, k, 15.0);
            o.catch[i][j] = stick_recover_catch(env, &mut sim, p, k, 15.0, 0.15);
        }
    }
    o
}

/// Time for the keyboard's turn rate at `kmh` to turn the road wheels to 90 % of `deg` [s].
fn key_t90(p: &CarParams, kmh: f64, deg: f64) -> f64 {
    let lock = Car::new(p.clone()).info().full_lock_deg.abs();
    let (_, turn, _) = crate::shaping::InputShaper::key_rates(kmh * KMH, lock);
    0.9 * deg / lock / turn
}

pub fn flick_table(name: &str, r: &FlickReport) -> String {
    let mut o = format!("--- {name}: flick steering evaluations\n");
    for (i, k) in FLICK_TAP_KMH.into_iter().enumerate() {
        for (gap, taps) in [(150, &r.taps[i]), (40, &r.taps_close[i])] {
            let _ = writeln!(
            o,
            "three 100 ms full flicks {gap} ms apart at {k:.0} km/h: peak road-wheel angle per flick / angle before the next [deg], peak lateral g"
        );
            for (j, m) in Thumb::ALL.into_iter().enumerate() {
                let t = &taps[j];
                let _ = writeln!(
                    o,
                    "  {:<10} {:5.2} / {:5.2}   {:5.2} / {:5.2}   {:5.2} / {:5.2}   {:.3} g",
                    m.name(),
                    t.peak[0],
                    t.before_next[0],
                    t.peak[1],
                    t.before_next[1],
                    t.peak[2],
                    t.before_next[2],
                    t.peak_g
                );
            }
        }
        let _ = writeln!(
            o,
            "slow ramp to 50 % travel over 1 s at {k:.0} km/h: angle {:.3} deg, largest |on - off| {:.2e} deg",
            r.ramp_angle[i], r.ramp_diff[i]
        );
    }
    for (i, k) in FLICK_HAIRPIN_KMH.into_iter().enumerate() {
        let h = r.hairpin[i];
        let _ = writeln!(
            o,
            "full stick held 3 s at {k:.0} km/h: final angle off {:.3} / on {:.3} deg, 90 % at {:.3} / {:.3} s (on {:+.0} ms)",
            h[0],
            h[1],
            h[2],
            h[3],
            1000.0 * (h[3] - h[2])
        );
    }
    for (i, k) in [35, 80].into_iter().enumerate() {
        for (n, c) in [("centred", &r.recover[i]), ("0.15 s catch", &r.catch[i])] {
            let f = |p: &Pend| {
                format!(
                    "swings {} settle {:.2} s{}",
                    p.swings,
                    p.settle,
                    if p.spun { " SPUN" } else { "" }
                )
            };
            let _ = writeln!(
                o,
                "recover 15 deg at {k} km/h, stick {n:<12}: off {}; on {}",
                f(&c[0]),
                f(&c[1])
            );
        }
    }
    o
}

/// Flick steering against the plain stick and the keyboard (`flick_report`), `road` setup:
/// flicks are small steps where the plain stick jabs; a slow ramp is the same angle history
/// to 1e-9 deg; full stick held reaches the same angle (within 1 %), as quickly as the
/// keyboard's turn rate allows (later than the plain stick: that is the point); a slide is
/// recovered exactly as with the plain stick (the stick centred, and a flicked catch).
#[test]
fn flick_steering_evaluated() {
    let Some(env) = Env::load() else { return };
    let r = flick_report(&env, &road_setup());
    println!("{}", flick_table("road", &r));
    let mut fail = Vec::new();
    for (i, k) in FLICK_TAP_KMH.into_iter().enumerate() {
        let [off, on, key] = r.taps[i];
        for f in 0..3 {
            if !(on.peak[f] < 0.5 * off.peak[f]) {
                fail.push(format!(
                    "{k}: flick {f} {:.2} vs plain {:.2} deg",
                    on.peak[f], off.peak[f]
                ));
            }
            if !(on.peak[f] < 1.5 * key.peak[f]) {
                fail.push(format!(
                    "{k}: flick {f} {:.2} vs key {:.2} deg",
                    on.peak[f], key.peak[f]
                ));
            }
        }
        if !(on.peak_g < off.peak_g) {
            fail.push(format!(
                "{k}: peak g {:.3} vs plain {:.3}",
                on.peak_g, off.peak_g
            ));
        }
        if !(r.ramp_diff[i] < 1e-9) {
            fail.push(format!("{k}: ramp differs by {:.2e} deg", r.ramp_diff[i]));
        }
    }
    for (i, k) in FLICK_HAIRPIN_KMH.into_iter().enumerate() {
        let h = r.hairpin[i];
        if !((h[1] - h[0]).abs() < 1e-2 * h[0] && h[3] < key_t90(&road_setup(), k, h[1]) + 0.01) {
            fail.push(format!("hairpin {k}: {h:?}"));
        }
    }
    for i in 0..2 {
        let [off, on] = &r.recover[i];
        if on.swings != off.swings || on.spun || (on.settle - off.settle).abs() > 1e-9 {
            fail.push(format!(
                "recover {i}: {} {:.2} vs {} {:.2}",
                on.swings, on.settle, off.swings, off.settle
            ));
        }
        let [off, on] = &r.catch[i];
        if on.swings != off.swings || on.spun || (on.settle - off.settle).abs() > 1e-9 {
            fail.push(format!(
                "catch {i}: {} {} vs {} {}",
                on.swings, on.spun, off.swings, off.spun
            ));
        }
    }
    assert!(fail.is_empty(), "{fail:#?}");
}

/// (iv) The owner's drive 21 (`target/drive21_pendulum.csv`, a copy of the recording) from
/// its recorded state at `t0`: position, heading (the velocity's direction), body velocity,
/// yaw rate, gear and road-wheel angle; then its stick, triggers and gear changes replayed
/// open loop to `t1` with the game's shaping and setup `p`. Rows (t, yaw rate [rad/s], rear
/// slip angle [deg], steer) replayed and recorded; None without the file.
pub fn replay_drive21(p: &CarParams, t0: f64, t1: f64) -> Option<Vec<[f64; 7]>> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/drive21_pendulum.csv"
    );
    let text = std::fs::read_to_string(path).ok()?;
    let mut lines = text.lines();
    let head: Vec<&str> = lines.next()?.split(',').collect();
    let col = |n: &str| head.iter().position(|h| *h == n).unwrap();
    let rows: Vec<Vec<f64>> = lines
        .map(|l| {
            l.split(',')
                .map(|x| x.trim().parse().unwrap_or(f64::NAN))
                .collect()
        })
        .collect();
    let k0 = rows.iter().position(|r| r[0] >= t0)?;
    let (r0, rp, rn) = (&rows[k0], &rows[k0 - 1], &rows[k0 + 1]);
    let (cx, cz) = (col("x"), col("z"));
    let (dx, dz) = (rn[cx] - rp[cx], rn[cz] - rp[cz]);
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu).ok()?;
    let mut q = p.clone();
    q.start_gear = r0[col("gear")] as i32;
    sim.car = Car::new(q);
    sim.car.set_terrain(sim.terrain.clone());
    sim.layout = Layout::default();
    // The heading: whichever sense of the teleport yaw puts the nose along the velocity.
    let mut yaw = (-dz).atan2(dx);
    for cand in [(-dz).atan2(dx), dz.atan2(dx)] {
        sim.teleport([r0[cx], r0[cz]], cand);
        let f = sim.car.chassis_pose().rotation * Vector3::x();
        if (f.x * dx + f.z * dz) / dx.hypot(dz) > 0.99 {
            yaw = cand;
            break;
        }
    }
    sim.teleport([r0[cx], r0[cz]], yaw);
    let hold = RawInput {
        brake: 1.0,
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    };
    for _ in 0..300 {
        sim.tick(&hold);
    }
    sim.car.set_motion(
        Vector3::new(r0[col("vx")], 0.0, r0[col("vz")]),
        Vector3::new(0.0, r0[col("yaw_rate")], 0.0),
    );
    sim.shaper.reset();
    sim.shaper.steer = r0[col("steer")];
    let mut gear = sim.car.gear();
    let mut t_sim = t0;
    let mut out = Vec::new();
    let deg = |a: f64, b: f64| (0.5 * (a + b)).to_degrees();
    for r in &rows[k0..] {
        if r[0] > t1 {
            break;
        }
        let analog = r[col("analog")] > 0.5;
        let raw = RawInput {
            steer: r[1],
            throttle: r[2],
            brake: r[3],
            handbrake: r[4],
            analog_steer: analog,
            analog_pedals: analog,
            ..Default::default()
        };
        let g = r[col("gear")] as i32;
        if g > 0 {
            while gear < g {
                sim.queue_shift(true);
                gear += 1;
            }
            while gear > g {
                sim.queue_shift(false);
                gear -= 1;
            }
        }
        while t_sim < r[0] {
            sim.tick(&raw);
            t_sim += DT;
        }
        let tl = sim.car.telemetry();
        let rec_ar = 0.5 * (r[col("a_rl")] + r[col("a_rr")]);
        out.push([
            r[0],
            tl.yaw_rate,
            deg(tl.wheels[2].alpha, tl.wheels[3].alpha),
            sim.shaper.steer,
            r[col("yaw_rate")],
            rec_ar.to_degrees(),
            r[col("steer")],
        ]);
    }
    Some(out)
}

/// Summary of a replay window: yaw-rate extrema (rad/s, merged by sign, above 0.1), the
/// largest |rear slip angle| [deg] and |steer|, replayed and recorded.
pub fn replay_summary(rows: &[[f64; 7]], a: f64, b: f64) -> String {
    let w: Vec<&[f64; 7]> = rows.iter().filter(|r| (a..=b).contains(&r[0])).collect();
    let mut o = String::new();
    for (name, (ri, ai, si)) in [("replayed", (1, 2, 3)), ("recorded", (4, 5, 6))] {
        let r: Vec<f64> = w.iter().map(|x| x[ri]).collect();
        let e: Vec<String> = extrema(&r, 0.1)
            .iter()
            .map(|x| format!("{x:+.2}"))
            .collect();
        let ar = w.iter().fold(0.0f64, |m, x| m.max(x[ai].abs()));
        let st = w.iter().fold(0.0f64, |m, x| m.max(x[si].abs()));
        let _ = writeln!(
            o,
            "  {name}: yaw extrema [{}] rad/s, max |rear slip| {ar:.1} deg, max |steer| {st:.2}",
            e.join(" ")
        );
    }
    o
}

/// The recording replayed (ignored: needs the local copy of the recording).
#[test]
#[ignore]
fn drive21_replay() {
    if Env::load().is_none() {
        return;
    }
    let p = road_setup();
    for (t0, t1) in [
        (225.0, 230.0),
        (229.5, 237.0),
        (20.5, 25.0),
        (28.5, 33.6),
        (183.5, 186.0),
    ] {
        let Some(rows) = replay_drive21(&p, t0, t1) else {
            println!("no recording");
            return;
        };
        println!(
            "drive 21 replayed {t0}-{t1} s:\n{}",
            replay_summary(&rows, t0 + 0.5, t1)
        );
    }
}
