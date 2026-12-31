//! Headless evaluation of a setup on a made-up road ([`plan`]). Deterministic: fixed stretches of the road,
//! fixed manoeuvres, the game's own simulation loop (`Sim::tick`, with the keyboard input shaping where a
//! manoeuvre is a keyboard one) at 1 kHz.
//!
//! Stretches:
//! - the straight (640 m, +1.3 %): ride at 100/140/170 km/h, the verge;
//! - the braking zone (6.5 % downhill, straight), braking 150 -> 60 km/h, and the 23 m right-hander after it:
//!   full throttle from the apex in 2nd;
//! - the S-bend (radii 100, 65 and 110 m, left-right-left, 2.5 % downhill) and the sweeper (radius 120 m):
//!   cornering limit, lift-off and brake-and-turn;
//! - all the bends westbound: the fast follower, ride and margins.
//!
//! Wobble (body-mode settling and yaw response, at 80/120/160 km/h): heave and pitch kicks
//! on level asphalt (overshoot, damping ratio); a steering-wheel pulse, step and lane
//! change on level asphalt (yaw overshoot, settling, damping ratio, roll overshoot); a
//! keyboard tap and 8 s held straight on a wide rough pad through the game's input shaping.
//!
//! Report, search and the knife-edge check (ignored, long):
//!
//!     cargo test --release -p m7-app road_eval_report -- --ignored --nocapture
//!     cargo test --release -p m7-app road_setup_search -- --ignored --nocapture
//!     cargo test --release -p m7-app road_setup_knife_edge -- --ignored --nocapture

use crate::controls::settings::Settings;
use crate::controls::shaping::RawInput;
use crate::controls::Controller;
use crate::layout::Layout;
use crate::scene::{self, RoadScene};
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

/// The straight's end, the hairpin's middle, the S-bend's first bend and the sweeper's: stations [m].
const DOWN: f64 = 640.0;
const HAIRPIN: f64 = 848.0;
const S_IN: f64 = 986.0;
const SWEEPER_IN: f64 = 1296.0;
const END: f64 = 1600.0;

/// The road's stretches: length [m], curvature (right positive) [1/m], gradient.
const PLAN: [(f64, f64, f64); 11] = [
    (DOWN, 0.0, 0.013),
    (150.0, 0.0, -0.065),
    (40.0, 0.0, 0.0),
    (36.0, 1.0 / 23.0, 0.0),
    (120.0, 0.0, 0.0),
    (60.0, -1.0 / 100.0, -0.025),
    (70.0, 1.0 / 65.0, -0.025),
    (60.0, -1.0 / 110.0, -0.025),
    (120.0, 0.0, 0.0),
    (150.0, -1.0 / 120.0, 0.0),
    (END - 1446.0, 0.0, 0.0),
];

/// The road's middle line, each metre of it: place [m] and height [m].
fn plan() -> Vec<([f64; 2], f64)> {
    let m = crate::made::middle(crate::made::cell());
    let (mut p, mut h, mut y) = ([m[0] - 700.0, m[1] - 300.0], 0.0f64, 50.0);
    let mut out = vec![(p, y)];
    for (long, turn, up) in PLAN {
        for _ in 0..long as usize {
            let way = h + 0.5 * turn;
            p = [p[0] + way.cos(), p[1] + way.sin()];
            h += turn;
            y += up;
            out.push((p, y));
        }
    }
    out
}

/// The made-up road joined as the game joins its bricks, the ground beside it level with it.
fn made_road() -> RoadScene {
    use m7_open_format::NODE;
    const REACH: i64 = 20; // nodes to each side
    let line = plan();
    let mut near = std::collections::HashMap::<(i64, i64), (f64, f64)>::new();
    for (p, y) in &line {
        let at = p.map(|v| (v / NODE).round() as i64);
        for i in at[0] - REACH..=at[0] + REACH {
            for k in at[1] - REACH..=at[1] + REACH {
                let d = (i as f64 * NODE - p[0]).hypot(k as f64 * NODE - p[1]);
                let n = near.entry((i, k)).or_insert((f64::INFINITY, 0.0));
                if d < n.0 {
                    *n = (d, *y);
                }
            }
        }
    }
    let height = |p: [f64; 2]| Some(near.get(&((p[0] / NODE).round() as i64, (p[1] / NODE).round() as i64)).map_or(50.0, |n| n.1));
    let mut road = crate::made::through(1, &line.iter().step_by(4).map(|q| q.0).collect::<Vec<_>>());
    road.ways[0].tags = crate::made::tags(&[(m7_osm_format::key::WIDTH, 750)]);
    let map = m7_osm_format::Brick { roads: vec![road], ..Default::default() };
    let mut s = crate::made::joined(&map, &crate::made::ground(crate::made::cell(), height, |_| 0.0, |_| None));
    assert_eq!(s.roads.len(), 1);
    let t = m7_scene::join::set_down(&mut s);
    RoadScene::made(Box::leak(Box::new((s, Arc::new(t)))))
}

impl Env {
    pub fn load() -> Env {
        static ROAD: std::sync::OnceLock<Arc<RoadScene>> = std::sync::OnceLock::new();
        let road = ROAD.get_or_init(|| Arc::new(made_road())).clone();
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
        Env { road, kap, rails }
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
        sim.terrain = self.road.terrain.clone();
        sim.cars[0].car.set_terrain(sim.terrain.clone());
        sim.layout = Layout::default();
        sim.cones.clear();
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
        let cg = sim.cars[0].car.cg_position();
        self.s = env
            .road
            .terrain
            .nearest_on(0, cg.x, cg.z)
            .map_or(self.s, |o| o.0);
    }

    fn steer(&self, env: &Env, sim: &Sim, extra: f64) -> f64 {
        let t = &env.road.terrain;
        let car = &sim.cars[0].car;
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
        let e = v_set - sim.cars[0].car.telemetry().speed;
        self.ie = (self.ie + e * DT).clamp(-5.0, 5.0);
        let u = 0.4 * e + 0.08 * self.ie;
        ((0.15 + u).clamp(0.0, 1.0), (-u - 0.2).clamp(0.0, 1.0))
    }

    fn shift(&mut self, sim: &mut Sim) {
        if !self.auto_shift {
            return;
        }
        let tm = sim.cars[0].car.time();
        let rpm = sim.cars[0].car.telemetry().rpm;
        let g = sim.cars[0].car.gear();
        if tm - self.last_shift > 0.6 {
            if rpm > 7000.0 && (1..5).contains(&g) {
                sim.cars[0].queue_shift(true);
                self.last_shift = tm;
            } else if rpm < 3500.0 && g > 1 {
                sim.cars[0].queue_shift(false);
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
    sim.cars[0].car = crate::sim_car::built(q);
    sim.terrain = env.road.terrain.clone();
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    sim.layout = if rails {
        env.rails.clone()
    } else {
        Layout::default()
    };
    let t = &env.road.terrain;
    let (pt, yaw, level) = t.road_point(0, s0, env.lane(s0, dir));
    let yaw = if dir > 0.0 { yaw } else { yaw + PI };
    sim.teleport_level(0, pt, yaw, level);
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
        sim.cars[0]
            .car
            .set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
    }
    let p = sim.cars[0].car.params();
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
    let car = &sim.cars[0].car;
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
        rail: sim.cars[0].stats.force,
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
    let t_end = sim.cars[0].car.time() + 3.0 * (s1 - s0).abs() / (kmh * KMH);
    while (s1 - d.s) * dir > 0.0 && sim.cars[0].car.time() < t_end {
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
    let car = crate::sim_car::built(p.clone());
    let i = car.info();
    let mut m = RideModel::default();
    for a in 0..2 {
        let (co, mr, kt) = if a == 0 {
            (&p.front_coilover, i.motion_ratio[0], p.tyre_front.k_radial)
        } else {
            (&p.rear_coilover, i.motion_ratio[2], p.tyre_rear.k_radial)
        };
        let kw = i.wheel_rate[a];
        // The ride frequency is the car's with its driver alone, so this is the corner's
        // mass without a passenger.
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
    let (s0, s_brake) = (DOWN + 5.0, DOWN + 30.0);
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
            started.get_or_insert(sim.cars[0].car.time());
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
            if o.v <= 60.0 * KMH || sim.cars[0].car.time() - started.unwrap() > 8.0 {
                break;
            }
        }
        if sim.cars[0].car.time() > 30.0 {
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
    /// Keyboard key (the keyboard's brake limit with its ramp) and a full pedal.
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
    b.key = brake_run(env, sim, p, Settings::fixture().keys.brake.full_press, true);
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
    s0: S_IN - 20.0,
    s1: S_IN + 200.0,
    lo: 70.0,
    step: 4.0,
};
const SWEEPER: Bend = Bend {
    s0: SWEEPER_IN - 60.0,
    s1: SWEEPER_IN + 150.0,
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
    let t_end = sim.cars[0].car.time() + 3.0 * (b.s1 - b.s0) / (kmh * KMH);
    while d.s < b.s1 && sim.cars[0].car.time() < t_end {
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

/// Keyboard step steer on the pad (the road's surface from `YAW_S`): full left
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
    sim.cars[0].car = crate::sim_car::built(q);
    sim.terrain = Arc::new(Pad {
        t: env.road.terrain.clone(),
        s0: YAW_S,
    });
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    sim.layout = Layout::default();
    sim.teleport_level(0, [0.0, 0.0], 0.0, 0.0);
    let hold_brake = RawInput {
        brake: 1.0,
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    };
    for _ in 0..400 {
        sim.tick(&hold_brake);
    }
    sim.cars[0]
        .car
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
    let t0 = sim.cars[0].car.time();
    let mut rec = Rec::new();
    loop {
        let t = sim.cars[0].car.time() - t0;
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
                rec.t_end_input.get_or_insert(sim.cars[0].car.time());
            }
            let car = &sim.cars[0].car;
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
            if sim.cars[0].car.time() > 60.0 || o.margin < -1.0 {
                rec.a.off = true;
                break;
            }
            continue;
        }
        rec.t_end_input.get_or_insert(sim.cars[0].car.time());
        rec.add(&o);
        if rec.gone {
            break;
        }
        // Oversteer: the body slips more towards the outside of the turn. Left turn (k > 0)
        // = slip to the right = positive beta.
        rec.a.dbeta = rec.a.dbeta.max(turn * (o.beta - beta0));
        if sim.cars[0].car.time() - rec.t_end_input.unwrap() > 2.0 {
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
            t_apex.get_or_insert(sim.cars[0].car.time());
            raw.direct_pedals = false;
            raw.throttle = 1.0;
            raw.brake = 0.0;
        }
        sim.tick(&raw);
        if let Some(ta) = t_apex {
            rec.t_end_input.get_or_insert(ta);
            rec.add(&observe(env, sim, &d, 0.0));
            if sim.cars[0].car.time() - ta > 2.5 {
                break;
            }
        }
        if sim.cars[0].car.time() > 40.0 {
            break;
        }
    }
    rec.a
}

/// Too fast into the S-bend: brake key held for 1.2 s from the turn-in, follower steering.
fn brake_and_turn(env: &Env, sim: &mut Sim, p: &CarParams, kmh: f64) -> Abuse {
    let mut d = start(env, sim, p, S_IN - 40.0, 1.0, kmh, None, false);
    let mut rec = Rec::new();
    let mut t_in = None;
    loop {
        let mut raw = d.follow(env, sim, kmh * KMH, 0.0);
        if d.s >= S_IN + 30.0 {
            let ti = *t_in.get_or_insert(sim.cars[0].car.time());
            raw.direct_pedals = false;
            raw.throttle = 0.0;
            raw.brake = if sim.cars[0].car.time() - ti < 1.2 {
                Settings::fixture().keys.brake.full_press
            } else {
                0.0
            };
        }
        sim.tick(&raw);
        if let Some(ti) = t_in {
            if sim.cars[0].car.time() - ti >= 1.2 {
                rec.t_end_input.get_or_insert(sim.cars[0].car.time());
            }
            rec.add(&observe(env, sim, &d, 0.0));
            if sim.cars[0].car.time() - ti > 3.5 {
                break;
            }
        }
        if sim.cars[0].car.time() > 60.0 {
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
    let mut d = start(env, sim, p, 50.0, 1.0, kmh, None, false);
    let ss = env.road.terrain.samples(0);
    let edge = ss[env.idx(220.0)].hw[1];
    let lane = env.lane(220.0, 1.0);
    let e_max = edge + 0.6 - p.track_rear / 2.0 - lane;
    let (a, b, c, e) = (110.0, 150.0, 210.0, 235.0);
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
        if d.s > e + 120.0 || sim.cars[0].car.time() > 60.0 {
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
// - yaw: on the pad with road 0's surface (from `YAW_S`) at 80 / 120 / 160 km/h, a
//   steering pulse then the wheel held straight (fixed hands), a steering step, a lane change, and the yaw-rate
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
pub fn flat_car(p: &CarParams, kmh: f64) -> Car {
    let v = kmh * KMH;
    let mut q = p.clone();
    q.start_gear = pick_gear(p, v);
    let mut car = crate::sim_car::built(q);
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
    /// Keyboard: left key 0.3 s, released (the game's keyboard shaping).
    Key,
    /// Wheel held straight throughout (yaw-rate RMS from the surface).
    Hold,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct YawResp {
    /// Yaw-rate decay after the input (pulse, lane change, key).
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
/// with road 0's surface for the keyboard and the held wheel. Speed held with
/// the pedals throughout.
fn yaw_test(env: &Env, sim: &mut Sim, p: &CarParams, kmh: f64, mode: Yaw) -> YawResp {
    yaw_test_from(env, sim, p, kmh, mode, YAW_S)
}

/// Station of road 0 whose surface the pad has under the car at the start [m].
const YAW_S: f64 = 50.0;

/// The keyboard tap from five places 14 m apart: the one with the middle damping. One place
/// says little: the damping changes with the bumps the car meets, alike for both setups.
fn key_taps(env: &Env, sim: &mut Sim, p: &CarParams, kmh: f64) -> YawResp {
    let mut r: Vec<YawResp> = [-28.0, -14.0, 0.0, 14.0, 28.0]
        .iter()
        .map(|&ds| yaw_test_from(env, sim, p, kmh, Yaw::Key, YAW_S + ds))
        .collect();
    r.sort_by(|a, b| a.decay.zeta.total_cmp(&b.decay.zeta));
    r.swap_remove(2)
}

/// `yaw_test` with the pad's surface from station `s0` of road 0.
fn yaw_test_from(env: &Env, sim: &mut Sim, p: &CarParams, kmh: f64, mode: Yaw, s0: f64) -> YawResp {
    let v = kmh * KMH;
    let rough = matches!(mode, Yaw::Key | Yaw::Hold);
    let mut q = p.clone();
    q.start_gear = pick_gear(p, v);
    sim.cars[0].car = crate::sim_car::built(q);
    sim.cars[0].controller.reset();
    sim.terrain = if rough {
        Arc::new(Pad {
            t: env.road.terrain.clone(),
            s0,
        })
    } else {
        Arc::new(m7_physics::Flat::default())
    };
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    sim.layout = Layout::default();
    // (The lot's cones go with the lot: left in place they stood in the car's way.)
    sim.cones.clear();
    sim.teleport_level(0, [0.0, 0.0], 0.0, 0.0);
    let hold_brake = RawInput {
        brake: 1.0,
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    };
    for _ in 0..400 {
        sim.tick(&hold_brake);
    }
    sim.cars[0]
        .car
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
    let fl = sim.cars[0].car.info().full_lock_deg.abs().to_radians();
    // Road-wheel angle (as a lock fraction) for a kinematic lateral acceleration `g`.
    let kin = |g: f64| (p.wheelbase * g * 9.81 / (v * v)).atan() / fl;
    let t_on = 2.0;
    let (len, total) = match mode {
        Yaw::Pulse | Yaw::Key => (0.3, 5.0),
        Yaw::Step => (4.0, 4.0),
        Yaw::Lane => (1.5, 5.0),
        Yaw::Hold => (0.0, 8.0),
    };
    let t0 = sim.cars[0].car.time();
    let mut out = YawResp::default();
    let (mut after, mut peak_in, mut peak_after, mut n, mut s2) =
        (Vec::new(), 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut step_r, mut step_roll, mut step_g) = (Vec::new(), Vec::new(), Vec::new());
    let mut roll0 = 0.0;
    let mut v_min = v;
    loop {
        let t = sim.cars[0].car.time() - t0;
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
            Yaw::Key if u >= 0.0 => {
                raw.direct_steer = false;
                raw.steer = if on { -1.0 } else { 0.0 };
            }
            _ => {}
        }
        sim.tick(&raw);
        let tl = sim.cars[0].car.telemetry();
        let r = tl.yaw_rate.to_degrees();
        let roll = attitude(&sim.cars[0].car).2.to_degrees();
        if u < 0.0 {
            roll0 = roll;
        }
        if mode == Yaw::Hold && t > 1.0 {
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
        if u >= len && mode != Yaw::Step {
            after.push(r);
            peak_after = peak_after.max(r.abs());
        }
        if mode == Yaw::Step && u >= 0.0 {
            step_r.push(r);
            step_roll.push(roll - roll0);
            step_g.push(tl.lat_g);
        }
    }
    sim.terrain = env.road.terrain.clone();
    out.spun = out.peak > 90.0 || v_min < 0.7 * v;
    match mode {
        Yaw::Pulse | Yaw::Key | Yaw::Lane => {
            out.decay = decay(&after, DT, if rough { 0.4 } else { 0.05 });
            out.residual = peak_after / peak_in.max(1e-9);
        }
        Yaw::Step => {
            (out.ss, out.step_over, out.step_settle) = step_stats(&step_r);
            (_, out.roll_over, out.roll_settle) = step_stats(&step_roll);
            let k = step_g.len();
            out.ss_g = step_g[k - 1000..].iter().sum::<f64>() / 1000.0;
        }
        Yaw::Hold => out.rms = (s2 / n.max(1.0)).sqrt(),
    }
    out
}

/// On `road` and `drift` a keyboard tap decays with a damping ratio of 0.45 or more at 40, 60 and
/// 80 km/h.
#[test]
fn a_key_tap_is_damped() {
    let env = Env::load();
    let drift =
        crate::control::setup_from_json("drift", crate::control::builtin_setup("drift").unwrap())
            .unwrap()
            .0;
    let mut sim = Sim::new();
    for (n, p) in [("road", road_setup()), ("drift", drift)] {
        for kmh in [40.0, 60.0, 80.0] {
            let zeta = yaw_test(&env, &mut sim, &p, kmh, Yaw::Key).decay.zeta;
            assert!(zeta >= 0.45, "{n}: key tap at {kmh} km/h: zeta {zeta:.2}");
        }
    }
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
    pub key: [YawResp; 3],
    pub hold: [YawResp; 3],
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
        w.key[i] = key_taps(env, sim, p, kmh);
        w.hold[i] = yaw_test(env, sim, p, kmh, Yaw::Hold);
    }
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
            &format!("(y) {kmh:.0}: key tap: overshoot / zeta / f"),
            &|w| dz(&w.key[i].decay),
        );
        row(
            &format!("(y) {kmh:.0}: held straight: yaw-rate RMS [deg/s]"),
            &|w| format!("{:.2}", w.hold[i].rms),
        );
    }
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
    let env = Env::load();
    let def = crate::cars::CarKind::Scheggia.params();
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
    let t0 = sim.cars[0].car.time();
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
        if sim.cars[0].car.time() - t0 > 3.0 {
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
        if sim.cars[0].car.time() - t0 > 3600.0 || sim.cars[0].fault.is_some() {
            break;
        }
    }
    let ride = ride.finish();
    out.mean_kmh = 3.6 * dist / (sim.cars[0].car.time() - t0);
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
    /// Straight at 100 / 140 / 170 km/h, the bends westbound.
    pub straight: [Ride; 3],
    pub bends: Route,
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
        m.straight[i] = ride_run(env, sim, p, 50.0, 550.0, kmh);
    }
    m.bends = route(env, sim, p, END - 20.0, DOWN + 30.0, 165.0 * KMH);
    lap("m.bends = route(env, sim, p, E");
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
    m.lift[0] = lift_off(env, sim, p, &SWEEPER, SWEEPER_IN + 85.0, LIFT_KMH[0]);
    m.lift[1] = lift_off(env, sim, p, &S_BEND, S_IN + 90.0, LIFT_KMH[1]);
    lap("m.lift[1] = lift_off(env, sim,");
    m.apex[0] = apex_throttle(env, sim, p, HAIRPIN - 68.0, HAIRPIN, 50.0, 2);
    m.apex[1] = apex_throttle(env, sim, p, S_IN + 35.0, S_IN + 97.0, 80.0, 3);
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
    row(
        "(a) bends W (fast follower): CV front / rear",
        &|m| format!("{:.3} / {:.3}", m.bends.cv[0], m.bends.cv[1]),
    );
    row(
        "(a) bends W: min wheel load [N] / bump stop [%]",
        &|m| format!("{:.0} / {:.1}", m.bends.fz_min, 100.0 * m.bends.bump),
    );
    row("(a) bends W: peak underbody force [N]", &|m| {
        format!("{:.0}", m.bends.under)
    });
    row(
        "(a) bends W: mean speed [km/h] / min margin [m]",
        &|m| format!("{:.1} / {:.2}", m.bends.mean_kmh, m.bends.min_margin),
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
    let env = Env::load();
    let t0 = std::time::Instant::now();
    let ps = [crate::cars::CarKind::Scheggia.params(), road_setup()];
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
    // Braking: the default locks the rears first or both at the same step of the pedal
    // (lowest locking pedal, steps of 0.05; over 25 starts within 60 m never the fronts
    // first); `road` the fronts.
    check(
        d.braking.p_rear <= d.braking.p_front,
        format!(
            "default: rears lock first, or with the fronts ({} / {})",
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
    // No new underbody strikes in the bends from the longer bump-stop gap.
    check(
        r.bends.under <= d.bends.under + 100.0,
        format!("bends: underbody {} vs {}", r.bends.under, d.bends.under),
    );
    // The bends: front bump-stop time cut (2.1 -> 0.0 %); front CV may be a little
    // worse (measured +1 %).
    check(
        r.bends.bump < 0.25 * d.bends.bump,
        format!("bump-stop time {} vs {}", r.bends.bump, d.bends.bump),
    );
    check(
        r.bends.cv[0] < 1.03 * d.bends.cv[0],
        format!("bends: front CV {} vs {}", r.bends.cv[0], d.bends.cv[0]),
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
    }
    fail
}

/// `road` against the default.
#[test]
fn road_setup_beats_default_on_the_road() {
    let env = Env::load();
    let ps = [crate::cars::CarKind::Scheggia.params(), road_setup()];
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
    let env = Env::load();
    let road = road_setup();
    let doc: serde_json::Value =
        serde_json::from_str(crate::control::builtin_setup("road").unwrap()).unwrap();
    let mut ps = vec![crate::cars::CarKind::Scheggia.params(), road.clone()];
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
            names.push(format!("{k}={}", crate::data_file::sig(y)));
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
    // Ride: wheel-load variation relative to the default (6 numbers).
    let cvs = |m: &Metrics| {
        let mut v = Vec::new();
        for r in [m.straight[1], m.straight[2]] {
            v.push(r.cv(0));
            v.push(r.cv(1));
        }
        v.push(m.bends.cv[0]);
        v.push(m.bends.cv[1]);
        v
    };
    let (cm, cb) = (cvs(m), cvs(b));
    add(
        8.0 * cm.iter().zip(&cb).map(|(x, y)| x / y).sum::<f64>() / cm.len() as f64,
        "cv",
    );
    // No bump-stop contact in normal driving (time fraction, 2 % = 0.4).
    add(
        20.0 * (m.bends.bump
            + m.straight.iter().map(|r| r.bump).sum::<f64>()),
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
    let def = crate::cars::CarKind::Scheggia.params();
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
    let def = crate::cars::CarKind::Scheggia.params();
    KNOBS
        .iter()
        .filter(|(n, ..)| (get(p, n) - get(&def, n)).abs() > 1e-9)
        .map(|(n, ..)| format!("{n}={}", crate::data_file::sig(get(p, n))))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Coordinate search from the default (or `START="name=value ..."`): each sweep tries
/// +-step on every knob in parallel, moves along the best improving knobs, halves the
/// steps when nothing improves. Log to `SEARCH_LOG` (default: stdout only).
#[test]
#[ignore]
fn road_setup_search() {
    let env = Env::load();
    let def = crate::cars::CarKind::Scheggia.params();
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
    let env = Env::load();
    let def = crate::cars::CarKind::Scheggia.params();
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
    let env = Env::load();
    let mut sim = env.sim();
    let p = crate::cars::CarKind::Scheggia.params();
    for i in 0..=10 {
        let pedal = 0.5 + 0.05 * i as f64;
        let r = brake_run(&env, &mut sim, &p, pedal, false);
        println!("pedal {pedal:.2}: {r:?}");
    }
    let key = Settings::fixture().keys.brake.full_press;
    println!("key: {:?}", brake_run(&env, &mut sim, &p, key, true));
}
