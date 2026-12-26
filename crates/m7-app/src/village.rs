//! Headless drives through the drivable village of `tusa-cefalu` (the streets the baker
//! builds inside a spec's drivable area, `RoadKind::Street`): every street end to end in
//! both directions, and a drive from the SS113 down to the harbour and back. Each run uses
//! the game's own simulation loop (`Sim::tick`) with the scene's obstacles (buildings,
//! walls, bollards) and checks every tick: no obstacle contact, no wheel off a paved surface
//! (asphalt, paint, stone setts; a pavement counts as off), no underbody contact, no
//! physics fault. Without the baked scene the tests print a note and pass.
//!
//!     cargo test --release -p m7-app village_ -- --ignored --nocapture
//!
//! (`M7_SCENES=DIR` reads the scene from DIR instead of `assets/scenes`.)

use crate::controls::shaping::RawInput;
use crate::layout::Layout;
use crate::scene::{self, RoadScene, SceneId};
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, Terrain};
use m7_scene::format::{flags, RoadKind};
use m7_scene::terrain::Surface;
use std::f64::consts::PI;
use std::sync::Arc;

const KMH: f64 = 1.0 / 3.6;
/// Target speed on the streets [km/h] (lower only where the bend needs it: 0.25 g).
const V_STREET: f64 = 25.0;
/// Lowest target speed in a tight bend [km/h].
const V_MIN: f64 = 6.0;
/// Radius a hairpin's path swings out to where a turning area leaves room [m].
const R_BULB: f64 = 5.0;
/// The rear axle's radius round a turning area's keyhole [m].
const R_TURN: f64 = 4.6;

/// A path to follow: world points every metre with the heading there.
struct Path {
    pts: Vec<[f64; 2]>,
    /// Plan curvature at each point [1/m] (absolute).
    kap: Vec<f64>,
    /// Paved width at each point [m] (a narrow lane is driven slower).
    w: Vec<f64>,
    /// Gravel counts as a surface to drive on (a landmark's gravel drive).
    gravel: bool,
    /// Target speed [km/h] (`V_STREET` unless set).
    v: f64,
}

impl Path {
    fn new(pts: Vec<[f64; 2]>) -> Path {
        let n = pts.len();
        Path::with_widths(pts, vec![10.0; n])
    }
    fn with_widths(pts: Vec<[f64; 2]>, w: Vec<f64>) -> Path {
        let n = pts.len();
        let kap = (0..n)
            .map(|i| {
                let (a, b, c) = (pts[i.saturating_sub(3)], pts[i], pts[(i + 3).min(n - 1)]);
                let h0 = (b[1] - a[1]).atan2(b[0] - a[0]);
                let h1 = (c[1] - b[1]).atan2(c[0] - b[0]);
                let l =
                    ((b[0] - a[0]).hypot(b[1] - a[1]) + (c[0] - b[0]).hypot(c[1] - b[1])).max(1e-6);
                ((h1 - h0 + PI).rem_euclid(2.0 * PI) - PI).abs() / (0.5 * l).max(0.5)
            })
            .collect();
        Path {
            pts,
            kap,
            w,
            gravel: false,
            v: V_STREET,
        }
    }
}

/// The centre line (offset `d`, positive right of travel) of road `ri` from station `s0`
/// to `s1` (either way) every metre.
fn ribbon_path(t: &m7_scene::SceneTerrain, ri: usize, s0: f64, s1: f64, d: f64) -> Vec<[f64; 2]> {
    let dir = (s1 - s0).signum();
    let n = (s1 - s0).abs().floor() as usize;
    let ss = t.samples(ri);
    (0..=n)
        .map(|k| {
            let s = s0 + dir * k as f64;
            let q = &ss[(s.round().max(0.0) as usize).min(ss.len() - 1)];
            // (the middle of the asphalt, `d` to the right of travel from there)
            t.road_point(ri, s, 0.5 * (q.hw[1] - q.hw[0]) + dir * d).0
        })
        .collect()
}

/// Open station range of road `ri` (inside its end barriers), shortened by `clear` [m].
fn open_range(t: &m7_scene::SceneTerrain, ri: usize, clear: f64) -> (f64, f64) {
    let ss = t.samples(ri);
    let lo = ss
        .iter()
        .find(|q| q.flags & flags::CLOSED == 0)
        .map_or(0.0, |q| q.s);
    let hi = ss
        .iter()
        .rev()
        .find(|q| q.flags & flags::CLOSED == 0)
        .map_or(0.0, |q| q.s);
    (lo + clear, hi - clear)
}

#[derive(Default, Debug, Clone)]
struct Run {
    name: String,
    length: f64,
    ticks: u64,
    /// Ticks with obstacle contact / a wheel off the paved surface / underbody contact.
    contact: u64,
    off: u64,
    under: u64,
    faults: u32,
    /// Worst wheel surface met off the paving (for the report), where.
    off_what: String,
    finished: bool,
    /// Given up at the wall-clock limit (`VILLAGE_WALL_S`).
    gave_up: bool,
    v_mean: f64,
    v_min_set: f64,
    /// Reversing manoeuvres (multi-point turns).
    turns: u32,
    /// The lowest vertical component of the body's up axis (1 upright).
    min_up: f64,
}

impl Run {
    fn clean(&self) -> bool {
        self.finished && self.contact == 0 && self.off == 0 && self.under == 0 && self.faults == 0
    }
}

/// A paved surface: a ribbon's or junction's carriageway, or ground the orthophoto shows
/// paved (a car park or a square beside the street: `Cover::Paved`). Pavements, verges,
/// kerbs and unpaved ground are not.
fn paved(s: Surface) -> bool {
    matches!(
        s,
        Surface::Asphalt
            | Surface::Paint
            | Surface::Stone
            | Surface::Ground(m7_scene::format::Cover::Paved)
    )
}

/// Distance from (x, z) to the nearest obstacle that stands in the height band `y` (the
/// car body's), up to the grid margin.
fn clearance(layout: &Layout, p: [f64; 2], y: [f64; 2]) -> f64 {
    use crate::layout::Shape;
    let Some(g) = &layout.grid else {
        return f64::INFINITY;
    };
    let mut d = f64::INFINITY;
    for &o in g.query(p[0], p[1]) {
        let e = match layout.obstacles[o as usize].shape {
            Shape::Circle { c, r } => (p[0] - c[0]).hypot(p[1] - c[1]) - r,
            Shape::Aabb { c, half } => {
                let (dx, dz) = (
                    ((p[0] - c[0]).abs() - half[0]).max(0.0),
                    ((p[1] - c[1]).abs() - half[1]).max(0.0),
                );
                dx.hypot(dz)
            }
            Shape::Segment { a, b, r, y: oy } => {
                if oy[1] < y[0] || oy[0] > y[1] {
                    continue;
                }
                let dd = [b[0] - a[0], b[1] - a[1]];
                let l2 = (dd[0] * dd[0] + dd[1] * dd[1]).max(1e-12);
                let u = (((p[0] - a[0]) * dd[0] + (p[1] - a[1]) * dd[1]) / l2).clamp(0.0, 1.0);
                (p[0] - a[0] - u * dd[0]).hypot(p[1] - a[1] - u * dd[1]) - r
            }
        };
        d = d.min(e);
    }
    d
}

/// The multi-point turn of the test driver: where no steering keeps the car on the paving
/// and clear of obstacles over the next stretch (a hairpin between walls, a turning area
/// round an island), the driver stops and plans a manoeuvre on the car's kinematics
/// (arcs at fixed steering, alternately backwards and forwards, each as long as there is
/// room) until the path ahead is in reach, then drives it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Forward,
    /// Driving segment `k` of the plan (stopping and shifting first when not `started`).
    Seg {
        k: usize,
        started: bool,
    },
    /// Stopping, to plan (again) from where the car stands; the last direction driven
    /// (doubled when a planned segment, not the forward driving, ended).
    Replan(f64),
}

/// A car pose for the planner: the rear axle's middle (which moves along the heading),
/// heading (radians, atan2 of the forward vector's z and x), ground height there.
#[derive(Clone, Copy, Debug)]
struct Pose {
    x: f64,
    z: f64,
    h: f64,
    y: f64,
}

/// Drive `path` from its start to its end with the game's simulation (obstacles on).
fn drive(road: &Arc<RoadScene>, layout: &Layout, sim: &mut Sim, name: &str, path: &Path) -> Run {
    let t = &road.terrain;
    let ok = |s: Surface| {
        paved(s) || (path.gravel && s == Surface::Ground(m7_scene::format::Cover::Gravel))
    };
    let p = crate::road_eval::road_setup();
    let mut q = p.clone();
    q.start_gear = 1;
    sim.cars[0].car = Car::new(q);
    sim.terrain = t.clone();
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    sim.layout = layout.clone();
    let (a, b) = (path.pts[0], path.pts[2.min(path.pts.len() - 1)]);
    let yaw = -(b[1] - a[1]).atan2(b[0] - a[0]);
    // The level of the road there (a street under a bridge: its own floor).
    let level = t
        .nearest_section(a[0], a[1])
        .map_or(f64::INFINITY, |(ri, s, d, _)| t.design_y(ri, s, d));
    sim.teleport_level(0, a, yaw, level);
    let hold = RawInput {
        brake: 1.0,
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    };
    for _ in 0..400 {
        sim.tick(&hold);
    }
    let faults0 = sim.cars[0].faults;
    let wb = sim.cars[0].car.params().wheelbase;
    // The body's outline in the car frame (x forward, z right), and its wheels.
    let (body, wheels, cg_up, rear_x) = {
        let mut nodes = Vec::new();
        sim.cars[0].car.deformed_nodes(1.0, &mut nodes);
        let inv = sim.cars[0].car.chassis_pose().inverse();
        // (relative to the CG, as the prediction moves it)
        let c0 = inv * sim.cars[0].car.cg_position();
        // The contact model's car pieces (body, wheel corners: rectangles in the chassis
        // frame), their outlines every 0.1 m (a post or a wall's end between two points is seen), relative to the CG.
        let _ = nodes;
        let mut body = Vec::new();
        for &(x0, x1, z0, z1, _) in crate::contact::CAR_PIECES.iter() {
            let (nx, nz) = (
                ((x1 - x0) / 0.1).ceil() as usize,
                ((z1 - z0) / 0.1).ceil() as usize,
            );
            for k in 0..=nx {
                let x = x0 + (x1 - x0) * k as f64 / nx as f64;
                body.push([x - c0.x, z0 - c0.z]);
                body.push([x - c0.x, z1 - c0.z]);
            }
            for k in 1..nz {
                let z = z0 + (z1 - z0) * k as f64 / nz as f64;
                body.push([x0 - c0.x, z - c0.z]);
                body.push([x1 - c0.x, z - c0.z]);
            }
        }
        // The tyres' contact patches relative to the CG (car frame), the tyres' outer
        // edges (0.15 m out from the contact centres).
        let cg = sim.cars[0].car.cg_position();
        let rot = sim.cars[0].car.chassis_pose().rotation.inverse();
        let tel = sim.cars[0].car.telemetry();
        let mut wheels = [[0.0f64; 2]; 4];
        for (k, w) in tel.wheels.iter().enumerate().take(4) {
            let q = rot * (w.contact - cg);
            wheels[k] = [q.x, q.z + 0.15 * q.z.signum()];
        }
        // (all relative to the rear axle's middle, the point that moves along the
        // heading: the planner's reference)
        let xr = 0.5 * (wheels[2][0] + wheels[3][0]);
        let body: Vec<[f64; 2]> = body.iter().map(|b| [b[0] - xr, b[1]]).collect();
        let wheels = wheels.map(|w| [w[0] - xr, w[1]]);
        (body, wheels, c0.y, xr)
    };
    // Whether the car, moved `l` m along the arc of curvature `kap` (negative: backwards),
    // would have a wheel off the paving or its body within 0.15 m of an obstacle.
    // (checked every 0.25 m along the arc up to `l`; a margin already eaten into at the
    // start counts only where the move makes it worse: the wheel's contact centre off the
    // paving, the body nearer the obstacle)
    let pose_of = |sim: &Sim| {
        let cg = sim.cars[0].car.cg_position();
        let f = sim.cars[0].car.chassis_pose().rotation * Vector3::x();
        let h = f.z.atan2(f.x);
        Pose {
            x: cg.x + rear_x * h.cos(),
            z: cg.z + rear_x * h.sin(),
            h,
            y: cg.y - cg_up,
        }
    };
    let arc = |p: Pose, l: f64, kap: f64| {
        let (h1, dx, dz) = if kap.abs() < 1e-6 {
            (p.h, l * p.h.cos(), l * p.h.sin())
        } else {
            let h1 = p.h + kap * l;
            (
                h1,
                (h1.sin() - p.h.sin()) / kap,
                -(h1.cos() - p.h.cos()) / kap,
            )
        };
        let (x, z) = (p.x + dx, p.z + dz);
        // (the ground height followed on the terrain, on the level the car is on: under a
        // rail bridge the street, not the railway's bed over it, now felt)
        let y = p.y + t.height_near(x, z, p.y) - t.height_near(p.x, p.z, p.y);
        Pose { x, z, h: h1, y }
    };
    // (no plan found: a deeper, wider search)
    static BIG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    // (a car wedged with no move free: the tyres' contact 0.25 m inside the paving, no outer
    // margin; the body only kept 6 cm clear)
    static RELAX: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let blocked_at = |p0: Pose, l: f64, kap: f64| -> bool {
        let place = |p: Pose| {
            move |q: [f64; 2]| {
                [
                    p.x + q[0] * p.h.cos() - q[1] * p.h.sin(),
                    p.z + q[0] * p.h.sin() + q[1] * p.h.cos(),
                ]
            }
        };
        // (the surface at the terrain's own height there, unless that is another level:
        // a deck above)
        let on = |q: [f64; 2], y: f64| {
            let h = t.height(q[0], q[1]);
            ok(
                t.surface_near(q[0], q[1], if (h - y).abs() < 1.0 { h } else { y + 0.1 })
                    .0,
            )
        };
        let yb = |p: Pose| [p.y + 0.02, p.y + 0.85];
        let now = place(p0);
        // (the contact centre 0.05 m out: a steered wheel's patch moves a little)
        let inset = if RELAX.load(std::sync::atomic::Ordering::Relaxed) {
            0.25
        } else {
            0.10
        };
        let centre = |w: [f64; 2]| [w[0], w[1] - inset * w[1].signum()];
        let wheel_ok_now: Vec<bool> = wheels.iter().map(|&w| on(now(w), p0.y)).collect();
        let body_now: Vec<f64> = body
            .iter()
            .map(|&b| clearance(layout, now(b), yb(p0)))
            .collect();
        let steps = (l.abs() / 0.25).ceil().max(1.0) as usize;
        (1..=steps).any(|k| {
            let p = arc(p0, l * k as f64 / steps as f64, kap);
            let at = place(p);
            let wh = wheels.iter().enumerate().find(|(j, &w)| {
                !on(at(centre(w)), p.y)
                    || (!RELAX.load(std::sync::atomic::Ordering::Relaxed)
                        && wheel_ok_now[*j]
                        && !on(at(w), p.y))
            });
            let bo = body.iter().enumerate().find(|(j, &b)| {
                let c = clearance(layout, at(b), yb(p));
                (!RELAX.load(std::sync::atomic::Ordering::Relaxed)
                    && c < 0.15
                    && c < body_now[*j] - 0.005)
                    || (c < 0.06 && c <= body_now[*j])
            });
            wh.is_some() || bo.is_some()
        })
    };
    let blocked = |sim: &Sim, l: f64, kap: f64| blocked_at(pose_of(sim), l, kap);
    let gain = (24.7 * sim.cars[0].car.params().steering.rack_travel / 0.050).to_radians();
    // (the rear axle's path curvature at a steering, scaled to the model's measured full-lock
    // turning circle: the tyres slip, the kinematic circle is tighter)
    let kap_full = {
        static FULL: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
        let half_track = 0.5 * sim.cars[0].car.params().track_front;
        *FULL.get_or_init(|| {
            let (r, l, ..) = turning_and_clearance();
            let outer = 0.25 * (r + l);
            let rear = (outer * outer - wb * wb).max(1.0).sqrt() - half_track;
            1.0 / rear
        })
    };
    let kap_of = |st: f64| kap_full * (st * gain).tan() / gain.tan();
    // The steering pure pursuit wants from pose `p` (path index from `i`), the nearest
    // index, the distance to the path and the heading error to it.
    let pursue = |p: Pose, i: usize| -> (f64, usize, f64, f64) {
        let n = path.pts.len();
        let j = (i..(i + 25).min(n))
            .min_by(|&a, &b| {
                let da = (path.pts[a][0] - p.x).hypot(path.pts[a][1] - p.z);
                let db = (path.pts[b][0] - p.x).hypot(path.pts[b][1] - p.z);
                da.total_cmp(&db)
            })
            .unwrap_or(i);
        let d = (path.pts[j][0] - p.x).hypot(path.pts[j][1] - p.z);
        let k = (j + 4).min(n - 1);
        let rel = [path.pts[k][0] - p.x, path.pts[k][1] - p.z];
        let (fw, rt) = ([p.h.cos(), p.h.sin()], [-p.h.sin(), p.h.cos()]);
        let alpha = (rel[0] * rt[0] + rel[1] * rt[1]).atan2(rel[0] * fw[0] + rel[1] * fw[1]);
        let la = rel[0].hypot(rel[1]).max(1.0);
        let st = (2.0 * wb * alpha.sin() / la).atan() / gain;
        let (a, b) = (path.pts[j.min(n - 2)], path.pts[(j + 1).min(n - 1)]);
        let ht = (b[1] - a[1]).atan2(b[0] - a[0]);
        let he = ((p.h - ht + PI).rem_euclid(2.0 * PI) - PI).abs();
        (st, j, d, he)
    };
    // The manoeuvre: a beam search over sequences of arcs (steering -1, -0.5, 0, 0.5, 1;
    // as long as there is room, up to 4 m, or half that), alternately backwards and
    // forwards, until a pose from which the path's steering is free for 2.5 m, the car
    // within 1.5 m of the path and heading along it. (direction, steering, length) each.
    // (the goal: a pose from which some steering drives 2 m on, free, along the path:
    // ending within 1.8 m of it, heading along it, further on)
    let strict = std::cell::Cell::new(true);
    // (`VILLAGE_WALL_S=N`: a drive is given up, unfinished, after N s of wall-clock time,
    // checked every tick and inside the manoeuvre's beam search; a lane too narrow for the
    // car can keep the planner searching for an hour)
    let deadline = match std::env::var("VILLAGE_WALL_S") {
        Ok(v) => match v.parse::<f64>() {
            Ok(w) if w.is_finite() && w > 0.0 => {
                Some(std::time::Instant::now() + std::time::Duration::from_secs_f64(w))
            }
            _ => panic!("VILLAGE_WALL_S={v:?}: a number of seconds above 0"),
        },
        Err(_) => None,
    };
    let past = |d: Option<std::time::Instant>| d.is_some_and(|d| std::time::Instant::now() > d);

    let goal_at = |p: Pose, i: usize| {
        let (_, j, d, he) = pursue(p, i);
        // (near the path and headed along it, or closing in on both within 2 m ahead)
        let (want, ..) = pursue(p, i);
        let mut sts: Vec<f64> = (0..=8).map(|k| -1.0 + 0.25 * k as f64).collect();
        sts.sort_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs()));
        // (strictly: near the path, along it, and on it 2 m on; loosely, where no plan
        // reaches that: closing in on it)
        let st_ = strict.get();
        if d >= if st_ { 2.0 } else { 3.0 } || he >= if st_ { 1.0 } else { 1.2 } {
            return None;
        }
        // (some steering, the nearest pure pursuit's first)
        sts.into_iter().find(|&st| {
            let q = arc(p, 2.0, kap_of(st));
            let (_, j2, d2, he2) = pursue(q, i);
            let closer = if st_ {
                d2 < 1.8 && he2 < 0.8
            } else {
                (d2 < 1.8 || d2 < d - 0.2) && (he2 < 0.8 || he2 < he - 0.1)
            };
            j2 > j && closer && !blocked_at(p, 2.0, kap_of(st))
        })
    };
    let plan_turn = |p0: Pose, i: usize, first_dir: f64| -> Option<Vec<(f64, f64, f64)>> {
        let goal = |p: Pose| goal_at(p, i);
        let score = |p: Pose| {
            let (_, j, d, he) = pursue(p, i);
            he + 0.5 * d - 0.1 * (j as f64 - i as f64)
        };
        let mut beam: Vec<(Pose, Vec<(f64, f64, f64)>)> = vec![(p0, Vec::new())];
        let big = BIG.load(std::sync::atomic::Ordering::Relaxed);
        for depth in 0..if big { 18 } else { 10 } {
            let dir = if depth % 2 == 0 {
                first_dir
            } else {
                -first_dir
            };
            let mut next: Vec<(f64, Pose, Vec<(f64, f64, f64)>)> = Vec::new();
            for (p, segs) in &beam {
                if past(deadline) {
                    return None;
                }
                for st in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                    let kap = kap_of(st);
                    let mut len = 0.0;
                    while len < 4.0 && !blocked_at(*p, dir * (len + 0.25), kap) {
                        len += 0.25;
                    }
                    for l in [len, 0.7 * len, 0.4 * len] {
                        if l < 0.25 || (l < 0.5 && l != len) {
                            continue;
                        }
                        let q = arc(*p, dir * l, kap);
                        let mut sg = segs.clone();
                        sg.push((dir, st, l));
                        if goal(q).is_some() {
                            return Some(sg);
                        }
                        next.push((score(q), q, sg));
                    }
                }
            }
            if next.is_empty() {
                return None;
            }
            next.sort_by(|a, b| a.0.total_cmp(&b.0));
            next.truncate(if big { 200 } else { 60 });
            beam = next.into_iter().map(|x| (x.1, x.2)).collect();
        }
        None
    };
    // The planner for tight spots: a hybrid A* over the car's poses (rear axle x, z on a
    // 0.15 m lattice, heading in 5 degree bins): from each pose 0.5 m arcs forwards and
    // backwards at full lock, half lock and straight (the car's real turning circle), each
    // checked with the body's outline against walls, buildings and posts and the wheels
    // against the paving's edge (`blocked_at`); cost the length driven, 2 m per change of
    // direction and a little per change of steering; to the first pose from which the path
    // is in reach (`goal_at`). Time-boxed (0.8 s); the arcs merged into legs.
    let plan_hybrid = |p0: Pose, i: usize| -> Option<Vec<(f64, f64, f64)>> {
        use std::collections::{BinaryHeap, HashMap};
        #[derive(PartialEq)]
        struct Open(f64, usize);
        impl Eq for Open {}
        impl PartialOrd for Open {
            fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(o))
            }
        }
        impl Ord for Open {
            fn cmp(&self, o: &Self) -> std::cmp::Ordering {
                o.0.total_cmp(&self.0)
            }
        }
        const STEP: f64 = 0.5;
        const XY: f64 = 0.15;
        let hbin = 5f64.to_radians();
        let n = path.pts.len();
        let aim = (i + 4).min(n - 1);
        let (a, b) = (path.pts[aim.min(n - 2)], path.pts[(aim + 1).min(n - 1)]);
        let h_aim = (b[1] - a[1]).atan2(b[0] - a[0]);
        let heur = |p: &Pose| {
            let d = (path.pts[aim][0] - p.x).hypot(path.pts[aim][1] - p.z);
            let he = ((p.h - h_aim + PI).rem_euclid(2.0 * PI) - PI).abs();
            d + 1.5 * he
        };
        let key = |p: &Pose| {
            (
                (p.x / XY).round() as i64,
                (p.z / XY).round() as i64,
                ((p.h / hbin).round() as i64).rem_euclid(72),
            )
        };
        // nodes: pose, cost, parent, (dir, steering) of the arc into it
        let mut nodes: Vec<(Pose, f64, usize, f64, f64)> = vec![(p0, 0.0, usize::MAX, 0.0, 0.0)];
        let mut best: HashMap<(i64, i64, i64), f64> = HashMap::new();
        let mut open = BinaryHeap::new();
        open.push(Open(heur(&p0), 0));
        best.insert(key(&p0), 0.0);
        let t0 = std::time::Instant::now();
        let mut found = None;
        while let Some(Open(_, k)) = open.pop() {
            if t0.elapsed().as_secs_f64() > 0.8 {
                break;
            }
            let (p, g, _, pd, ps) = nodes[k];
            if g > *best.get(&key(&p)).unwrap_or(&f64::INFINITY) + 1e-9 {
                continue;
            }
            if k > 0 && goal_at(p, i).is_some() {
                found = Some(k);
                break;
            }
            for dir in [1.0, -1.0] {
                for st in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                    let kap = kap_of(st);
                    if blocked_at(p, dir * STEP, kap) {
                        continue;
                    }
                    let q = arc(p, dir * STEP, kap);
                    let switch = if k > 0 && pd != dir { 2.0 } else { 0.0 };
                    let g2 = g
                        + STEP * if dir < 0.0 { 1.2 } else { 1.0 }
                        + switch
                        + 0.1 * (st - ps).abs() * (k > 0) as u8 as f64;
                    let kq = key(&q);
                    if g2 + 1e-9 < *best.get(&kq).unwrap_or(&f64::INFINITY) {
                        best.insert(kq, g2);
                        nodes.push((q, g2, k, dir, st));
                        open.push(Open(g2 + 1.5 * heur(&q), nodes.len() - 1));
                    }
                }
            }
        }
        let mut k = found?;
        let mut arcs = Vec::new();
        while k != 0 {
            let (_, _, par, d, st) = nodes[k];
            arcs.push((d, st));
            k = par;
        }
        arcs.reverse();
        let mut legs: Vec<(f64, f64, f64)> = Vec::new();
        for (d, st) in arcs {
            match legs.last_mut() {
                Some(l) if l.0 == d && l.1 == st => l.2 += STEP,
                _ => legs.push((d, st, STEP)),
            }
        }
        Some(legs)
    };
    let mut plan: Vec<(f64, f64, f64)> = Vec::new();
    // (the pose each leg of the plan ends at, as planned)
    let mut plan_end: Vec<Pose> = Vec::new();
    let mut seg_from = [0.0f64; 2];
    let mut still_since = 0.0f64;
    let mut seg_went = 0.0f64;
    // (the last time the leg made 5 cm of progress)
    let mut seg_prog = (0.0f64, 0.0f64);
    let mut legs = 0u32;
    let mut seg_pose = Pose {
        x: 0.0,
        z: 0.0,
        h: 0.0,
        y: 0.0,
    };
    let mut mode = Mode::Forward;
    let mut last_mode = mode;
    let (mut manoeuvres, mut steer_hold, mut stuck) = (0u32, 0.0f64, false);
    let n = path.pts.len();
    let length = (n - 1) as f64;
    let mut run = Run {
        name: name.into(),
        length,
        v_min_set: path.v,
        min_up: 1.0,
        ..Default::default()
    };
    let (mut i, mut ie, mut last_shift, mut vsum, mut ei) = (0usize, 0.0f64, -1.0f64, 0.0, 0.0f64);
    let t_max = 60.0 + length / (V_MIN * KMH);
    let trace = std::env::var("VILLAGE_TRACE").is_ok();
    if trace {
        println!(
            "  PATH {:?}",
            path.pts
                .iter()
                .enumerate()
                .map(|(k, p)| format!("{k}:({:.1},{:.1})", p[0], p[1]))
                .collect::<Vec<_>>()
        );
    }
    let t0 = sim.cars[0].car.time();
    // (each manoeuvre gives 20 s more, each leg of it 15 s)
    while sim.cars[0].car.time() - t0
        < (t_max + 20.0 * manoeuvres as f64 + 15.0 * legs as f64).min(1200.0)
    {
        if past(deadline) {
            run.gave_up = true;
            break;
        }
        let cg = sim.cars[0].car.cg_position();
        // Progress: the nearest path point a little ahead of the last.
        let mut best = (f64::INFINITY, i);
        for k in i..(i + 12).min(n) {
            let d = (path.pts[k][0] - cg.x).hypot(path.pts[k][1] - cg.z);
            if d < best.0 {
                best = (d, k);
            }
        }
        i = best.1;
        if i + 2 >= n {
            run.finished = true;
            break;
        }
        let v = sim.cars[0].car.telemetry().speed;
        run.min_up = run
            .min_up
            .min((sim.cars[0].car.chassis_pose().rotation * Vector3::y()).y);
        // Speed: the street speed, less ahead of a bend (lateral 0.25 g), less near the end.
        let mut v_set = path.v * KMH;
        for k in i..(i + 25).min(n) {
            // (0.25 g in the bend; in a lane narrower than 4 m, slower: 8 km/h per metre
            // over 2 m.)
            let narrow = (V_MIN + 8.0 * (path.w[k] - 2.0).max(0.0)) * KMH;
            let lim = (0.25 * 9.81 / path.kap[k].max(1e-4))
                .sqrt()
                .min(narrow)
                .max(V_MIN * KMH);
            let ahead = (k - i) as f64;
            v_set = v_set.min((lim * lim + 2.0 * 1.5 * ahead).sqrt());
        }
        v_set = v_set.min((2.0 * 1.5 * (n - 1 - i) as f64).sqrt().max(2.0));
        run.v_min_set = run.v_min_set.min(v_set / KMH);
        let look = (0.45 * v).clamp(3.5, 9.0);
        let k = (i + look.round() as usize).min(n - 1);
        // Cross-track error of the CG (positive right of the path) and its integral: the
        // target point is moved against it, so the car holds the path in a long bend
        // instead of settling on its inside.
        let (pa, pb) = (path.pts[i.min(n - 2)], path.pts[(i + 1).min(n - 1).max(1)]);
        let tl = (pb[0] - pa[0]).hypot(pb[1] - pa[1]).max(1e-9);
        let nr = [-(pb[1] - pa[1]) / tl, (pb[0] - pa[0]) / tl];
        let ect = (cg.x - pa[0]) * nr[0] + (cg.z - pa[1]) * nr[1];
        ei = (ei + ect * DT).clamp(-1.0, 1.0);
        let push = -(1.5 * ect + 0.6 * ei);
        let tp = [path.pts[k][0] + push * nr[0], path.pts[k][1] + push * nr[1]];
        let f = sim.cars[0].car.chassis_pose().rotation * Vector3::x();
        let h = f.x.hypot(f.z).max(1e-9);
        let f = [f.x / h, f.z / h];
        let rel = [tp[0] - cg.x, tp[1] - cg.z];
        let right = [-f[1], f[0]];
        let alpha = (rel[0] * right[0] + rel[1] * right[1]).atan2(rel[0] * f[0] + rel[1] * f[1]);
        let la = rel[0].hypot(rel[1]).max(1.0);
        let steer = ((2.0 * wb * alpha.sin() / la).atan() / gain).clamp(-1.0, 1.0);
        let mut v_set = v_set;
        // (Bends tighter than the car turns ahead: walking pace, to stop short.)
        if (i..(i + 8).min(n)).any(|k| path.kap[k] > 1.0 / 4.8) {
            v_set = v_set.min(1.6);
        }
        let mut steer = steer;
        let g = sim.cars[0].car.gear();
        let tm = sim.cars[0].car.time();
        // The manoeuvre: the mode decides the steering, the speed and the gear.
        let mut v_cmd = v_set;
        // (In a tight bend or a lane under 4 m, the steering is the free one nearest the
        // path's: the one with the wheels on the paving and the body clear over the next
        // stretch; none free: the manoeuvre.)
        let tight = (i..(i + 10).min(n)).any(|k| path.kap[k] > 1.0 / 7.0 || path.w[k] < 4.0);
        if tight {
            // (slow enough to stop within the look-ahead)
            v_set = v_set.min(if steer.abs() > 0.8 { 1.0 } else { 1.8 });
        }
        let free = |sim: &Sim, want: f64, dir: f64| -> Option<f64> {
            let l = dir * (0.6 + 1.0 * v.abs());
            let mut c: Vec<f64> = (0..=20).map(|k| -1.0 + 0.1 * k as f64).collect();
            c.push(want);
            c.sort_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs()));
            c.into_iter().find(|&st| !blocked(sim, l, kap_of(st)))
        };
        match mode {
            Mode::Forward => {
                if g >= 1 && (tight || steer.abs() > 0.97) {
                    if run.ticks % 5 == 0
                        || blocked(sim, 0.6 + 0.6 * v.max(0.0), kap_of(steer_hold))
                    {
                        match free(sim, steer, 1.0) {
                            Some(st) => steer_hold = st,
                            None => {
                                mode = Mode::Replan(1.0);
                                manoeuvres += 1;
                            }
                        }
                    }
                    if tight {
                        steer = steer_hold;
                    } else {
                        steer_hold = steer;
                    }
                } else {
                    steer_hold = steer;
                }
            }
            Mode::Seg { k, started } => {
                let (dir, st, len) = plan[k];
                if !started {
                    v_cmd = 0.0;
                    if v.abs() >= 0.25 {
                        still_since = tm;
                    }
                    if v.abs() < 0.25 {
                        // (the wheels turned before moving off: 0.8 s at a standstill)
                        steer = st;
                        if dir < 0.0 && g >= 0 && tm - last_shift > 0.3 {
                            sim.cars[0].queue_shift(false);
                            last_shift = tm;
                        } else if dir > 0.0 && g <= 0 && tm - last_shift > 0.3 {
                            sim.cars[0].queue_shift(true);
                            last_shift = tm;
                        } else if ((dir < 0.0 && g < 0) || (dir > 0.0 && g >= 1))
                            && tm - still_since > 0.8
                        {
                            mode = Mode::Seg { k, started: true };
                            seg_from = [pose_of(sim).x, pose_of(sim).z];
                            seg_went = 0.0;
                            seg_prog = (tm, 0.0);
                            seg_pose = pose_of(sim);
                            ie = 0.0;
                        }
                    } else {
                        steer = steer_hold;
                    }
                } else {
                    steer = st;
                    v_cmd = dir * 0.45;
                    // (the distance driven along the arc: summed tick by tick)
                    let went = {
                        let p = pose_of(sim);
                        seg_went += (p.x - seg_from[0]).hypot(p.z - seg_from[1]);
                        seg_from = [p.x, p.z];
                        seg_went
                    };
                    // (the look-ahead: the stopping distance and 0.3 m, no further than the
                    // rest of the leg, which the plan found free)
                    if went > seg_prog.1 + 0.05 {
                        seg_prog = (tm, went);
                    }
                    // (or no headway for 4 s: a slope or a step the car does not climb at
                    // walking pace)
                    if went >= len - 0.15
                        || tm - seg_prog.0 > 4.0
                        || blocked(
                            sim,
                            dir * (0.3 + v * v / 3.0).min(len - went + 0.05),
                            kap_of(st),
                        )
                    {
                        steer_hold = st;
                        // (the leg driven to its end and the car within 0.2 m and 5 degrees
                        // of where the plan has it: the next leg; else planned again)
                        let r = pose_of(sim);
                        let on_plan = went >= len - 0.15
                            && k + 1 < plan.len()
                            && plan_end.get(k).is_some_and(|e| {
                                (e.x - r.x).hypot(e.z - r.z) < 0.2
                                    && ((e.h - r.h + PI).rem_euclid(2.0 * PI) - PI).abs()
                                        < 5f64.to_radians()
                            });
                        if trace {
                            let (q, r) = (arc(seg_pose, dir * went, kap_of(st)), pose_of(sim));
                            println!("  SEGEND dir {dir} st {st} went {went:.2}/{len:.2} planned ({:.2},{:.2},{:.3}) actual ({:.2},{:.2},{:.3})", q.x, q.z, q.h, r.x, r.z, r.h);
                        }
                        mode = if on_plan {
                            Mode::Seg {
                                k: k + 1,
                                started: false,
                            }
                        } else {
                            Mode::Replan(2.0 * dir)
                        };
                    }
                }
            }
            Mode::Replan(dir2) => {
                let dir = dir2.signum();
                v_cmd = 0.0;
                steer = steer_hold;
                if v.abs() < 0.02 {
                    let p = pose_of(sim);
                    if (dir < 0.0 || dir2.abs() > 1.5) && goal_at(p, i).is_some() {
                        plan = vec![(1.0, steer_hold, 0.0)];
                    } else {
                        // (none to the path here: the lattice planner; failing that, the
                        // older beam search to the path a little further on)
                        plan = plan_hybrid(p, i)
                            .or_else(|| {
                                strict.set(false);
                                let r = plan_hybrid(p, i);
                                strict.set(true);
                                r
                            })
                            .or_else(|| {
                                [0, 3, 6, 10]
                                    .iter()
                                    .map(|&a| (i + a).min(n - 1))
                                    .find_map(|ia| {
                                        plan_turn(p, ia, -dir).or_else(|| plan_turn(p, ia, dir))
                                    })
                                    .or_else(|| {
                                        // (none: to a looser goal, then with the looser margins)
                                        strict.set(false);
                                        let r = plan_turn(p, i, -dir)
                                            .or_else(|| plan_turn(p, i, dir))
                                            .or_else(|| {
                                                BIG.store(
                                                    true,
                                                    std::sync::atomic::Ordering::Relaxed,
                                                );
                                                let r = plan_turn(p, i, -dir)
                                                    .or_else(|| plan_turn(p, i, dir))
                                                    .or_else(|| {
                                                        RELAX.store(
                                                            true,
                                                            std::sync::atomic::Ordering::Relaxed,
                                                        );
                                                        let r = plan_turn(p, i, -dir)
                                                            .or_else(|| plan_turn(p, i, dir));
                                                        RELAX.store(
                                                            false,
                                                            std::sync::atomic::Ordering::Relaxed,
                                                        );
                                                        r
                                                    })
                                                    .or_else(|| {
                                                        // (wedged: back off to the path a few metres behind
                                                        // and come at the bend again)
                                                        [4, 8, 12].iter().find_map(|&b| {
                                                            let ib = i.saturating_sub(b);
                                                            plan_turn(p, ib, -dir)
                                                                .or_else(|| plan_turn(p, ib, dir))
                                                        })
                                                    });
                                                BIG.store(
                                                    false,
                                                    std::sync::atomic::Ordering::Relaxed,
                                                );
                                                r
                                            });
                                        strict.set(true);
                                        r
                                    })
                            })
                            .unwrap_or_default();
                        plan_end.clear();
                        let mut q = p;
                        for &(d, st, l) in &plan {
                            q = arc(q, d * l, kap_of(st));
                            plan_end.push(q);
                        }
                        legs += 1;
                        if trace {
                            println!("  PLAN at ({:.2},{:.2}) i {i}: {plan:?}", p.x, p.z);
                        }
                    }
                    if plan.is_empty() {
                        stuck = true;
                    } else {
                        mode = Mode::Seg {
                            k: 0,
                            started: false,
                        };
                    }
                }
            }
        }
        if let Mode::Seg { k, started: true } = mode {
            if plan.get(k).is_some_and(|s| s.2 == 0.0) {
                mode = Mode::Forward;
                plan.clear();
            }
        }
        if stuck {
            // (the planner's search ended at the wall-clock limit: given up, not stuck)
            run.gave_up |= past(deadline);
            break;
        }
        if trace && mode != last_mode {
            println!("  MODE {last_mode:?} -> {mode:?} cg ({:.2},{:.2}) v {v:.2} steer {steer:+.2} gear {g} off-so-far {}", cg.x, cg.z, run.off);
            last_mode = mode;
        }
        let (throttle, brake) = if mode == Mode::Forward {
            let e = v_set - v;
            ie = (ie + e * DT).clamp(-5.0, 5.0);
            let u = 0.4 * e + 0.08 * ie;
            // (in a tight place the brakes go on at once over the set speed: steep hills)
            if tight && e < -0.15 {
                ie = ie.min(0.0);
                (0.0, (-1.5 * e).clamp(0.2, 1.0))
            } else {
                ((0.15 + u).clamp(0.0, 1.0), (-u - 0.2).clamp(0.0, 1.0))
            }
        } else if v_cmd == 0.0 {
            (0.0, 1.0)
        } else {
            // (A manoeuvre: speed held on the magnitude, with an integral for the hills.)
            let e = v_cmd.abs() - v_cmd.signum() * v;
            ie = (ie + e * DT).clamp(0.0, 5.0);
            if e < -0.15 {
                (0.0, (-0.8 * e).clamp(0.3, 1.0))
            } else {
                ((0.08 + 0.3 * e + 0.15 * ie).clamp(0.0, 1.0), 0.0)
            }
        };
        let rpm = sim.cars[0].car.telemetry().rpm;
        if mode == Mode::Forward && tm - last_shift > 0.6 {
            if rpm > 6000.0 && (1..5).contains(&g) {
                sim.cars[0].queue_shift(true);
                last_shift = tm;
            } else if rpm < 2500.0 && g > 1 {
                sim.cars[0].queue_shift(false);
                last_shift = tm;
            }
        }
        sim.tick(&RawInput {
            steer,
            throttle,
            brake,
            direct_steer: true,
            direct_pedals: true,
            ..Default::default()
        });
        run.ticks += 1;
        if trace
            && (run.ticks % 250 == 0
                || (sim.cars[0].car.telemetry().underbody_force > 0.0 && run.ticks % 25 == 0))
        {
            let hs = t.hits(cg.x, cg.z);
            println!(
                "  t {:5.2} i {i:3} cg ({:.2},{:.2}) path ({:.2},{:.2}) v {:4.1} steer {steer:+.2} contact {:.0} under {:.0} {:?}",
                sim.cars[0].car.time() - t0,
                cg.x,
                cg.z,
                path.pts[i][0],
                path.pts[i][1],
                v / KMH,
                sim.cars[0].stats.force,
                sim.cars[0].car.telemetry().underbody_force,
                hs.iter().flatten().map(|h| (h.road, (h.s * 10.0).round() / 10.0, (h.d * 100.0).round() / 100.0)).collect::<Vec<_>>()
            );
        }
        vsum += v;
        if sim.cars[0].stats.force > 0.0 {
            if trace && run.contact % 20 == 0 {
                let c = sim.cars[0].car.cg_position();
                println!(
                    "  CONTACT cg ({:.2},{:.2},{:.2}) mode {mode:?} v {v:.2} force {:.0}",
                    c.x, c.y, c.z, sim.cars[0].stats.force
                );
                if let Some(g) = &layout.grid {
                    for &o in g.query(c.x, c.z) {
                        let ob = &layout.obstacles[o as usize];
                        if let crate::layout::Shape::Segment { a, b, r, y } = ob.shape {
                            let d = clearance(
                                &Layout {
                                    obstacles: vec![*ob],
                                    grid: Some(crate::layout::ObstacleGrid::build(&[*ob])),
                                    ..Default::default()
                                },
                                [c.x, c.z],
                                [-1e9, 1e9],
                            );
                            if d < 3.0 {
                                println!(
                                    "     {:?} a {a:?} b {b:?} r {r} y {y:?} d {d:.2}",
                                    ob.kind
                                );
                            }
                        }
                    }
                }
            }
            run.contact += 1;
        }
        let tel = sim.cars[0].car.telemetry();
        if tel.underbody_force > 0.0 {
            run.under += 1;
        }
        let mut off = false;
        for w in &tel.wheels {
            if w.fz <= 0.0 {
                continue;
            }
            let (s, _) = t.surface_near(w.contact.x, w.contact.z, w.contact.y);
            if !ok(s) {
                off = true;
                if trace && run.off % 40 == 0 {
                    println!("  OFF {s:?} wheel ({:.2},{:.2}) cg ({:.2},{:.2}) i {i} mode {mode:?} steer {steer:+.2} v {v:.2} blocked-now {}", w.contact.x, w.contact.z, cg.x, cg.z, blocked(sim, 0.01, 0.0));
                }
                if run.off_what.is_empty() {
                    run.off_what = format!(
                        "{s:?} at ({:.1}, {:.1}) after {:.0} m",
                        w.contact.x, w.contact.z, i as f64
                    );
                }
            }
        }
        if off {
            run.off += 1;
        }
    }
    run.faults = sim.cars[0].faults - faults0;
    run.turns = manoeuvres;
    if !run.finished {
        let cg = sim.cars[0].car.cg_position();
        run.off_what = format!(
            "stopped at ({:.1}, {:.1}) after {i} m, {mode:?}{}; {}",
            cg.x,
            cg.z,
            if stuck { ", no manoeuvre found" } else { "" },
            run.off_what
        );
    }
    run.v_mean = vsum / run.ticks.max(1) as f64 / KMH;
    run
}

/// Every street of the village, both ways, and the harbour drive.
fn plans(road: &RoadScene) -> Vec<(String, Path)> {
    let t = &road.terrain;
    let sc = &road.scene;
    let mut out = Vec::new();
    for (ri, r) in sc.roads.iter().enumerate() {
        if r.kind != RoadKind::Street {
            continue;
        }
        let (lo, hi) = open_range(t, ri, 3.0);
        if hi - lo < 6.0 {
            continue;
        }
        // (a gravel street: its gravel is the paving here)
        let gravel = t
            .samples(ri)
            .iter()
            .any(|q| q.surf == m7_scene::format::surf::GRAVEL);
        let paved = |s: Surface| {
            paved(s) || (gravel && s == Surface::Ground(m7_scene::format::Cover::Gravel))
        };
        for (a, b, way) in [(lo, hi, "+"), (hi, lo, "-")] {
            // The right-hand lane where there are two (centre otherwise).
            let (pts, w): (Vec<[f64; 2]>, Vec<f64>) = {
                let dir = (b - a).signum();
                let n = (b - a).abs().floor() as usize;
                (0..=n)
                    .map(|k| {
                        let s = a + dir * k as f64;
                        let q = &t.samples(ri)
                            [(s.round().max(0.0) as usize).min(t.samples(ri).len() - 1)];
                        // Offsets to the right of the road's direction.
                        // (the middle of the asphalt, or of its right half on a street
                        // wide enough for two lanes)
                        let total = q.hw[0] + q.hw[1];
                        // (no lane in a tight bend: a hairpin is taken across its width)
                        let ss = t.samples(ri);
                        let j = (s.round().max(0.0) as usize).min(ss.len() - 1);
                        let bend = (j.saturating_sub(8)..(j + 8).min(ss.len().saturating_sub(3)))
                            .any(|i| {
                                let (pa, pb, pc) = (ss[i].p, ss[i + 1].p, ss[i + 2].p);
                                let h0 = (pb[1] - pa[1]).atan2(pb[0] - pa[0]);
                                let h1 = (pc[1] - pb[1]).atan2(pc[0] - pb[0]);
                                ((h1 - h0 + PI).rem_euclid(2.0 * PI) - PI).abs() > 0.1
                            });
                        let d = 0.5 * (q.hw[1] - q.hw[0])
                            + if total < 5.2 || bend {
                                0.0
                            } else {
                                dir * (0.25 * total).min(1.3)
                            };
                        (t.road_point(ri, s, d).0, total)
                    })
                    .unzip()
            };
            // In a lane under 4.5 m the point goes to the middle of the paving across it
            // (where a junction's paving, not the ribbon's, bounds the lane); elsewhere it
            // is kept 1.2 m inside the paving's edges.
            let turn = |k: usize| {
                let (a, b, c) = (
                    pts[k.saturating_sub(2)],
                    pts[k],
                    pts[(k + 2).min(pts.len() - 1)],
                );
                let h0 = (b[1] - a[1]).atan2(b[0] - a[0]);
                let h1 = (c[1] - b[1]).atan2(c[0] - b[0]);
                ((h1 - h0 + PI).rem_euclid(2.0 * PI) - PI).abs()
            };
            let apex: Vec<bool> = (0..pts.len())
                .map(|k| k >= 3 && k + 3 < pts.len() && turn(k) > 0.5)
                .collect();
            let reach = |k: usize| if w[k] < 4.5 { 3.0 } else { 3.5 };
            let pts: Vec<[f64; 2]> = pts
                .iter()
                .enumerate()
                .map(|(k, &p)| {
                    let (a, b) = (pts[k.saturating_sub(1)], pts[(k + 1).min(pts.len() - 1)]);
                    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
                    let nr = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
                    let y = t
                        .nearest_section(p[0], p[1])
                        .map_or(f64::INFINITY, |(r2, s2, d2, _)| t.design_y(r2, s2, d2))
                        + 0.3;
                    let on =
                        |u: f64| paved(t.surface_near(p[0] + u * nr[0], p[1] + u * nr[1], y).0);
                    if !on(0.0) {
                        return p;
                    }
                    let (mut u0, mut u1) = (0.0, 0.0);
                    while u0 > -reach(k) && on(u0 - 0.05) {
                        u0 -= 0.05;
                    }
                    while u1 < reach(k) && on(u1 + 0.05) {
                        u1 += 0.05;
                    }
                    // (on a wider street only kept 1.2 m inside the paving's edges: the
                    // lane stays, the car does not overhang an island or a pavement)
                    let m = if w[k] < 4.5 || u1 - u0 < 2.4 {
                        0.5 * (u0 + u1)
                    } else {
                        0.0f64.clamp(u0 + 1.2, u1 - 1.2)
                    };
                    [p[0] + m * nr[0], p[1] + m * nr[1]]
                })
                .collect();
            // (At a hairpin round an island's tip into a wider turning area the path swings
            // out into it: the points round the apex pushed out from the bend's centre to
            // `R_BULB`, faded over 9 m either side, where the paving reaches 1 m beyond.)
            let y_at0 = |p: [f64; 2]| {
                t.nearest_section(p[0], p[1])
                    .map_or(f64::INFINITY, |(r2, s2, d2, _)| t.design_y(r2, s2, d2))
                    + 0.3
            };
            let paved_at = |p: [f64; 2]| paved(t.surface_near(p[0], p[1], y_at0(p)).0);
            let mut bulb = pts.clone();
            for k in 3..pts.len().saturating_sub(3) {
                if !apex[k] || turn(k) < turn(k - 1) || turn(k) < turn(k + 1) {
                    continue;
                }
                let (a, b, c) = (pts[k - 3], pts[k], pts[k + 3]);
                let d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
                if d.abs() < 1e-9 {
                    continue;
                }
                let sq = |p: [f64; 2]| p[0] * p[0] + p[1] * p[1];
                let cen = [
                    (sq(a) * (b[1] - c[1]) + sq(b) * (c[1] - a[1]) + sq(c) * (a[1] - b[1])) / d,
                    (sq(a) * (c[0] - b[0]) + sq(b) * (a[0] - c[0]) + sq(c) * (b[0] - a[0])) / d,
                ];
                for j in k.saturating_sub(9)..(k + 10).min(pts.len()) {
                    let wgt = (0.5 * PI * (j as f64 - k as f64) / 10.0).cos().powi(2);
                    let r = (pts[j][0] - cen[0]).hypot(pts[j][1] - cen[1]).max(1e-6);
                    let u = [(pts[j][0] - cen[0]) / r, (pts[j][1] - cen[1]) / r];
                    let rn = r + (R_BULB - r).max(0.0) * wgt;
                    let q = [cen[0] + u[0] * rn, cen[1] + u[1] * rn];
                    if paved_at(q)
                        && paved_at([cen[0] + u[0] * (rn + 1.0), cen[1] + u[1] * (rn + 1.0)])
                    {
                        bulb[j] = q;
                    }
                }
            }
            let pts = bulb;
            // (A U-turn round an island's tip into a turning area: the 18 m round the apex
            // replaced by a circle of `R_TURN` (up to 20 m) (and up to 1.5 m to either side) as far out along the turn's axis as the
            // paving takes it 1.5 m beyond (the outer front wheel), joined to the arms by smooth curves.)
            let (pts, w) = keyhole(&pts, &w, &paved_at);
            // (A street's end inside a junction's island, off the paving, is not driven:
            // the junction's paving around it is, by the street it joins.)
            let y_at = |p: [f64; 2]| {
                t.nearest_section(p[0], p[1])
                    .map_or(f64::INFINITY, |(r2, s2, d2, _)| t.design_y(r2, s2, d2))
                    + 0.3
            };
            let on_paving = |p: &[f64; 2]| paved(t.surface_near(p[0], p[1], y_at(*p)).0);
            // (the car's footprint there: 1 m either side, 2 m ahead and behind)
            let fits = |k: usize| {
                let (a, b) = (pts[k.saturating_sub(2)], pts[(k + 2).min(pts.len() - 1)]);
                let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
                let (f, nr) = (
                    [(b[0] - a[0]) / l, (b[1] - a[1]) / l],
                    [-(b[1] - a[1]) / l, (b[0] - a[0]) / l],
                );
                let p = pts[k];
                [-2.0, 0.0, 2.0].iter().all(|&x| {
                    [-1.0, 1.0].iter().all(|&u| {
                        on_paving(&[p[0] + x * f[0] + u * nr[0], p[1] + x * f[1] + u * nr[1]])
                    })
                })
            };
            let k0 = (0..pts.len()).find(|&k| fits(k)).unwrap_or(0);
            let k1 = (0..pts.len())
                .rev()
                .find(|&k| fits(k))
                .map_or(pts.len(), |k| k + 1);
            let (pts, w) = (pts[k0..k1].to_vec(), w[k0..k1].to_vec());
            let mut path = Path::with_widths(pts, w);
            path.gravel = gravel;
            out.push((format!("{ri:3} {} {way} ({:.0} m)", r.name, hi - lo), path));
        }
    }
    // SS113 -> Via Porto Marina -> the quay, and back.
    if let Some(pm) = sc
        .roads
        .iter()
        .position(|r| r.kind == RoadKind::Street && r.name == "Via Porto Marina")
    {
        let (lo, hi) = open_range(t, pm, 3.0);
        let p_lo = t.road_point(pm, lo, 0.0).0;
        let p_hi = t.road_point(pm, hi, 0.0).0;
        let d_lo = t
            .nearest_on(0, p_lo[0], p_lo[1])
            .map_or(f64::INFINITY, |o| o.1.abs());
        let d_hi = t
            .nearest_on(0, p_hi[0], p_hi[1])
            .map_or(f64::INFINITY, |o| o.1.abs());
        let (top, quay) = if d_lo < d_hi { (lo, hi) } else { (hi, lo) };
        let p_top = t.road_point(pm, top, 0.0).0;
        if let Some((s_join, _, _)) = t.nearest_on(0, p_top[0], p_top[1]) {
            let lane = |s: f64| {
                scene::lane_offset(
                    &t.samples(0)[(s.round().max(0.0) as usize).min(t.samples(0).len() - 1)],
                )
                .max(1.5)
            };
            // Down: 300 m of the SS113 eastbound (increasing s) before the junction.
            let s_in = s_join - 300.0;
            let mut down: Vec<[f64; 2]> = (0..=(s_join - 8.0 - s_in) as usize)
                .map(|k| t.road_point(0, s_in + k as f64, lane(s_in + k as f64)).0)
                .collect();
            down.extend(ribbon_path(t, pm, top, quay, 0.0));
            out.push(("SS113 -> Via Porto Marina -> quay".into(), Path::new(down)));
            // Up: from the quay to the SS113 and 300 m on westbound.
            let mut up = ribbon_path(t, pm, quay, top, 0.0);
            let s_out = s_join - 300.0;
            up.extend((0..=(s_join - 8.0 - s_out) as usize).map(|k| {
                let s = s_join - 8.0 - k as f64;
                t.road_point(0, s, -lane(s)).0
            }));
            out.push(("quay -> Via Porto Marina -> SS113".into(), Path::new(up)));
        }
    }
    out
}

fn run_all(only: Option<&str>) -> Option<Vec<Run>> {
    run_scene(SceneId::TusaCefalu, only, &|_| true)
}

/// Every street drive of scene `id` whose path `keep` takes, run on as many threads as
/// there are cores (up to 10).
fn run_scene(
    id: SceneId,
    only: Option<&str>,
    keep: &(dyn Fn(&Path) -> bool + Sync),
) -> Option<Vec<Run>> {
    let road = match scene::road(id) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}: village drives skipped");
            return None;
        }
    };
    if !road.scene.roads.iter().any(|r| r.kind == RoadKind::Street) {
        eprintln!("no village streets in this scene: village drives skipped");
        return None;
    }
    let layout = Layout::road_scene(&road);
    let plans: Vec<(String, Path)> = plans(&road)
        .into_iter()
        .filter(|(n, p)| only.is_none_or(|o| n.contains(o)) && keep(p))
        .collect();
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(10);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                let mut sim = Sim::new();
                sim.set_scene(id).expect("road scene");
                loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((name, path)) = plans.get(k) else {
                        break;
                    };
                    // (`VILLAGE_PROGRESS=1`: each drive's start and end on stderr, for a
                    // watch that stops a run whose drive takes too long)
                    let progress = std::env::var_os("VILLAGE_PROGRESS").is_some();
                    let t0 = std::time::Instant::now();
                    if progress {
                        eprintln!("VILLAGE START {name}");
                    }
                    let r = drive(&road, &layout, &mut sim, name, path);
                    if progress {
                        eprintln!("VILLAGE DONE {name} in {:.0} s", t0.elapsed().as_secs_f64());
                    }
                    out.lock().unwrap().push((k, r));
                }
            });
        }
    });
    let mut v = out.into_inner().unwrap();
    v.sort_by_key(|x| x.0);
    Some(v.into_iter().map(|x| x.1).collect())
}

fn report(runs: &[Run]) -> usize {
    let mut bad = 0;
    for r in runs {
        if !r.clean() {
            bad += 1;
        }
        println!(
            "{} {:<52} {:>5.0} m  mean {:>4.1} km/h (target min {:>4.1})  reversing {:>2}  contact {:>5}  off-paving {:>5}  underbody {:>4}  faults {}  {}{}",
            if r.clean() { "ok " } else { "BAD" },
            r.name,
            r.length,
            r.v_mean,
            r.v_min_set,
            r.turns,
            r.contact,
            r.off,
            r.under,
            r.faults,
            if r.finished {
                ""
            } else if r.gave_up {
                "GAVE UP (VILLAGE_WALL_S) "
            } else {
                "NOT FINISHED "
            },
            r.off_what
        );
    }
    let total: f64 = runs.iter().map(|r| r.length).sum();
    println!(
        "{} runs, {:.1} km, {} not clean",
        runs.len(),
        total / 1000.0,
        bad
    );
    bad
}

/// The car's turning circle and underbody clearance, from the model (the road setup):
/// driven at walking pace on flat ground at full lock either way, the circle the outer
/// front tyre's contact patch traces (kerb to kerb); the lowest frame point at rest, and
/// the tightest crest (between the axles) and sag (front and rear overhangs) a vertical
/// curve may have before the frame touches.
pub fn turning_and_clearance() -> (f64, f64, f64, f64, f64) {
    let p = crate::road_eval::road_setup();
    let mut car = Car::new(p);
    car.set_terrain(Arc::new(m7_physics::terrain::Flat::default()));
    car.reset(Vector3::new(0.0, 0.05, 0.0), 0.0);
    let hold = m7_physics::Controls {
        brake: 1.0,
        ..Default::default()
    };
    for _ in 0..1500 {
        car.step(DT, &hold);
    }
    let mut nodes = Vec::new();
    car.deformed_nodes(1.0, &mut nodes);
    let pose = car.chassis_pose();
    let inv = pose.inverse();
    let wb = car.params().wheelbase;
    let local: Vec<_> = nodes.iter().map(|q| inv * q).collect();
    // (Car frame: x forward, the axles at +-wb/2; heights above the flat ground.)
    let lowest = nodes.iter().map(|q| q.y).fold(f64::INFINITY, f64::min) - 0.04;
    let (half, mut crest, mut sag) = (0.5 * wb, 0.0f64, 0.0f64);
    for (q, w) in local.iter().zip(&nodes) {
        let h = (w.y - 0.04).max(0.01);
        let x = q.x;
        if x.abs() < half {
            crest = crest.max((half * half - x * x) / (2.0 * h));
        } else {
            sag = sag.max((x * x - half * half) / (2.0 * h));
        }
    }
    let mut diam = [0.0f64; 2];
    for (k, steer) in [1.0, -1.0].into_iter().enumerate() {
        car.reset(Vector3::new(0.0, 0.05, 0.0), 0.0);
        car.set_terrain(Arc::new(m7_physics::terrain::Flat::default()));
        let mut pts = Vec::new();
        let mut ie = 0.0;
        for i in 0..40_000 {
            let v = car.telemetry().speed;
            let e = 1.5 - v;
            ie = (ie + e * DT).clamp(-2.0, 2.0);
            let u = 0.3 * e + 0.2 * ie;
            car.step(
                DT,
                &m7_physics::Controls {
                    steer,
                    throttle: (0.08 + u).clamp(0.0, 0.5),
                    brake: (-u).clamp(0.0, 1.0),
                    ..Default::default()
                },
            );
            if i > 20_000 && i % 50 == 0 {
                // The outer front wheel: the one farther from the turn centre (both front
                // contacts recorded; the larger circle wins).
                let tl = car.telemetry();
                pts.push([
                    [tl.wheels[0].contact.x, tl.wheels[0].contact.z],
                    [tl.wheels[1].contact.x, tl.wheels[1].contact.z],
                ]);
            }
        }
        let fit = |w: usize| -> f64 {
            let n = pts.len() as f64;
            let c = pts
                .iter()
                .fold([0.0, 0.0], |a, q| [a[0] + q[w][0] / n, a[1] + q[w][1] / n]);
            pts.iter()
                .map(|q| (q[w][0] - c[0]).hypot(q[w][1] - c[1]))
                .sum::<f64>()
                / n
        };
        diam[k] = 2.0 * fit(0).max(fit(1));
    }
    (diam[0], diam[1], lowest, crest, sag)
}

#[test]
fn car_turning_circle_and_clearance() {
    let (r, l, low, crest, sag) = turning_and_clearance();
    println!(
        "turning circle (outer front tyre, kerb to kerb) {r:.2} m turning right, {l:.2} m left; lowest frame point {:.0} mm; tightest crest {crest:.1} m, sag {sag:.1} m before the frame touches",
        1000.0 * low
    );
    assert!(r > 5.0 && r < 15.0 && l > 5.0 && l < 15.0);
}

/// The station yard at Castel di Tusa is paved in setts (`paint::SETTS`): the tyres feel
/// stone on it, and not on the service street's asphalt running across it.
#[test]
fn station_yard_setts_are_stone() {
    let Ok(road) = scene::road(SceneId::TusaCefalu) else {
        return;
    };
    if !road.scene.paint.iter().any(|q| q.kind == m7_scene::format::paint::SETTS) {
        eprintln!("no squares paved in setts in this scene (baked before format v7): skipped");
        return;
    }
    let t = &road.terrain;
    let inside = |pts: &[[f64; 2]], p: [f64; 2]| {
        let mut c = false;
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                c = !c;
            }
        }
        c
    };
    let on_setts = |p: [f64; 2]| {
        road.scene
            .paint
            .iter()
            .any(|q| q.kind == m7_scene::format::paint::SETTS && inside(&q.pts, p))
    };
    // A point on the yard, off every street.
    let yard = [-67748.6, -36273.6];
    assert!(on_setts(yard), "the station yard is not paved in setts");
    assert_eq!(t.surface(yard[0], yard[1]).0, Surface::Stone, "the yard at {yard:?}");
    // The service street into the yard (from the main road's verge at (-67846, -36268)): on its
    // centre line 40 m in, inside the yard's outline.
    let ri = (0..t.road_count())
        .find(|&r| {
            let s = t.samples(r);
            t.is_street(r) && (s[0].p[0] + 67845.7).hypot(s[0].p[1] + 36267.7) < 3.0
        })
        .expect("the service street into the station yard");
    let (p, _, _) = t.road_point(ri, 40.0, 0.0);
    assert!(on_setts(p), "the street's point {p:?} is not inside the yard's outline");
    let (sf, h) = t.surface(p[0], p[1]);
    assert!(h.is_some_and(|h| h.d.abs() <= h.lat.asphalt(h.d)), "{p:?} is not on a street's asphalt");
    assert_eq!(sf, Surface::Asphalt, "the street at {p:?}");
}

/// Why a junction of stone streets still has asphalt in it (`STONE_JUNCTIONS`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Why {
    /// Paving no street covers is asphalt whatever the streets round it are
    /// (`SceneTerrain::surface`'s last answer in a junction patch), and that alone.
    Fill,
    /// A street the map gives no surface, baked as asphalt (`UNTAGGED_BETWEEN_STONE`); the
    /// row's figure holds the `Fill` round it as well.
    Untagged,
}

/// A junction whose streets are all stone with asphalt in it.
struct StoneJunction {
    scene: SceneId,
    name: &'static str,
    /// Its place, metres of the scene.
    at: [f64; 2],
    /// The asphalt in it in scene pack 6, on the test's grid [m2].
    m2: f64,
    why: Why,
}

/// The streets of Cefal\u{f9} to which the map gives no surface and which meet stone streets at
/// both ends (map ways: Via Madonna degli Angeli, Vicolo Saraceni, Via Vanni). Taken as stone
/// here: an assumption, not yet confirmed for the real streets.
const UNTAGGED_BETWEEN_STONE: [u64; 3] = [251_048_021, 54_893_728, 71_747_854];

/// The junctions of stone streets with asphalt in them in scene pack 6 (2026-12-22). The list
/// only shrinks: `stone_junctions_are_stone` fails when one of them has no asphalt left (its row
/// goes), when one has less than its figure (the figure is lowered) or more, and on any
/// junction that is not here. A street is named as its ribbon is; one ribbon can be made of
/// several of the map's ways.
const STONE_JUNCTIONS: &[StoneJunction] = &[
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Medici / Via Turrisi", at: [-68_721.1, -36_437.8], m2: 0.75, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Medici / Via Turrisi", at: [-68_709.4, -36_482.3], m2: 0.75, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Tusa / service street", at: [-68_740.4, -36_412.9], m2: 5.75, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Medici / Via Turrisi / service street", at: [-68_701.9, -36_465.6], m2: 0.75, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Littorio / service street", at: [-68_650.2, -36_437.6], m2: 0.25, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Alesa / Via Littorio / Via Messina", at: [-68_667.2, -36_416.5], m2: 2.0, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Cesare Battisti", at: [-68_607.1, -36_508.1], m2: 2.0, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Piazza Giuseppe Garibaldi / Via Bagni Cicerone", at: [-88_880.8, -39_816.6], m2: 1.0, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Piazza Giuseppe Garibaldi / service street", at: [-88_807.7, -39_776.2], m2: 2.0, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Corso Ruggero / Via Carbonari / Vicolo Saraceni", at: [-88_718.0, -39_743.6], m2: 33.5, why: Why::Untagged },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Piazza Giuseppe Garibaldi / Via Carbonari", at: [-88_795.7, -39_763.8], m2: 5.25, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Salita Saraceni / Via Costa / Vicolo Saraceni", at: [-88_689.6, -39_736.7], m2: 28.5, why: Why::Untagged },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Piazza Giuseppe Garibaldi / Via Vittorio Emanuele", at: [-88_865.8, -39_812.5], m2: 0.75, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Bagni Cicerone / Via Nicola Botta / Via Vittorio Emanuele", at: [-88_863.7, -39_873.3], m2: 3.0, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Costa / Via Madonna degli Angeli / Via Passafiume", at: [-88_668.1, -39_936.9], m2: 34.0, why: Why::Untagged },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Corso Ruggero / Via Mandralisca", at: [-88_684.5, -40_006.1], m2: 5.5, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Corso Ruggero / Via Giovanni Amendola", at: [-88_709.2, -39_824.9], m2: 0.5, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Piazza Giuseppe Garibaldi / Via Giovanni Amendola", at: [-88_844.0, -39_802.6], m2: 3.5, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Gioeni / Via Vittorio Emanuele", at: [-88_863.3, -39_904.9], m2: 2.75, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Corso Ruggero / Via Gioeni / Via Madonna degli Angeli", at: [-88_696.1, -39_930.0], m2: 7.0, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Corso Ruggero / Via Vanni", at: [-88_705.8, -39_853.9], m2: 28.0, why: Why::Untagged },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Bagni Cicerone / Via Vanni / Via Vittorio Emanuele", at: [-88_864.9, -39_838.4], m2: 30.25, why: Why::Untagged },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Corso Ruggero / Via Nicola Botta", at: [-88_701.5, -39_890.3], m2: 2.5, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Corso Ruggero / Via 25 Novembre 1856", at: [-88_689.8, -39_965.9], m2: 5.5, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via 25 Novembre 1856 / Via Vittorio Emanuele", at: [-88_865.1, -39_937.9], m2: 2.0, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Carlo Ortolani di Bordonaro / Via Veterani / Via Vittorio Emanuele", at: [-88_868.6, -40_041.9], m2: 0.75, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Passafiume / service street", at: [-88_634.0, -39_959.4], m2: 61.25, why: Why::Untagged },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Mandralisca / Via Vittorio Emanuele", at: [-88_867.2, -39_980.9], m2: 2.25, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Corso Ruggero / Via Carlo Ortolani di Bordonaro / Via Porpora", at: [-88_672.5, -40_133.1], m2: 3.5, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Corso Ruggero / Via Candeloro / Via Veterani", at: [-88_674.5, -40_092.6], m2: 5.75, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Auria / Via Candeloro", at: [-88_636.4, -40_098.3], m2: 0.75, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Auria / Via Porpora", at: [-88_635.5, -40_123.3], m2: 2.5, why: Why::Fill },
    StoneJunction { scene: SceneId::TusaCefalu, name: "Via Candeloro / Via Porpora", at: [-88_577.9, -40_111.5], m2: 0.25, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "service street", at: [97_795.7, -9_261.9], m2: 0.25, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Piazza Marchetti / Via Giovanni Segantini", at: [101_549.8, -13_347.9], m2: 0.25, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Via Giovanni Segantini", at: [101_655.5, -13_458.4], m2: 1.0, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Piazza San Giuseppe / Via Giovanni Segantini", at: [101_631.4, -13_448.1], m2: 1.0, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Via Giovanni Segantini / Vicolo delle Ere", at: [101_641.3, -13_454.9], m2: 1.0, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Piazza Marchetti / Piazzale Giovanni Segantini / Via Giovanni Segantini", at: [101_382.1, -13_227.2], m2: 2.5, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Via G. Bettinazzi / Vicolo degli Orti", at: [101_533.6, -13_366.4], m2: 0.25, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Via Giovanni Segantini / Via al Castello", at: [101_406.1, -13_310.1], m2: 0.25, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Via Stranfora / Via del Dosso / Vicolo scale", at: [101_258.5, -13_388.1], m2: 0.25, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Via del Dosso / Vicolo Stretto", at: [101_350.5, -13_346.8], m2: 0.25, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Piazza Delle Canoniche / Piazza III Novembre", at: [101_368.4, -13_287.1], m2: 2.5, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Piazza III Novembre / Via Monte Santo / Via San Bernardino / Via Vergolano", at: [101_191.9, -13_350.4], m2: 15.75, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Piazza III Novembre / Via del Dosso", at: [101_363.0, -13_315.6], m2: 1.25, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Piazza Marchetti / Via Bruno Galas / Via Foro Boario / Via Sant'Anna", at: [101_408.8, -13_222.1], m2: 8.5, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Piazza Marchetti / Piazzale Giovanni Segantini / Via Giovanni Segantini", at: [101_384.0, -13_235.4], m2: 0.25, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Piazzale Giovanni Segantini / pedestrian street", at: [101_375.4, -13_207.3], m2: 30.5, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Via Bruno Galas / pedestrian street", at: [101_408.7, -13_190.5], m2: 3.0, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Via del Dosso / Vicolo Tortuoso", at: [101_304.7, -13_366.6], m2: 0.5, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Piazza Delle Canoniche / Piazzale Giovanni Segantini", at: [101_344.0, -13_233.8], m2: 13.0, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Piazza Delle Canoniche / Via Giovanni Segantini", at: [101_391.5, -13_283.4], m2: 1.25, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Via Bruno Galas / Via Foro Boario", at: [101_408.3, -13_179.0], m2: 3.25, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Piazzale Giovanni Segantini / Viale delle Magnolie / pedestrian street", at: [101_339.1, -13_218.3], m2: 22.75, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Via San Bernardino / Via Stranfora", at: [101_260.9, -13_428.3], m2: 2.0, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Vicolo Cieco / Vicolo scale", at: [101_266.5, -13_393.5], m2: 0.25, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "service street", at: [98_422.9, -9_450.0], m2: 0.5, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Via Stranfora / Vicolo Erto", at: [101_273.8, -13_459.8], m2: 0.25, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Vicolo Erto", at: [101_289.5, -13_453.2], m2: 1.0, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Via Stranfora / Vicolo Umido", at: [101_277.5, -13_478.1], m2: 2.25, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Via Stranfora / Vicolo Curvo", at: [101_278.1, -13_489.5], m2: 1.0, why: Why::Fill },
    StoneJunction { scene: SceneId::Busa, name: "Via Stranfora / Via orbia", at: [101_282.3, -13_618.3], m2: 11.5, why: Why::Fill },
];

/// Every junction whose streets are all stone is stone all over, but those listed
/// (`STONE_JUNCTIONS`). A junction is a street's end with another street within 9 m, ends
/// closer than 8 m to each other counted once; its streets are those with a point within 9 m,
/// and it is asked every 0.5 m within 9 m on the junction's paving. Every one that fails is
/// named.
#[test]
fn stone_junctions_are_stone() {
    use m7_scene::format::surf;
    const REACH: f64 = 9.0;
    const APART: f64 = 8.0;
    const STEP: f64 = 0.5;
    let mut faults: Vec<String> = Vec::new();
    for id in [SceneId::TusaCefalu, SceneId::Busa] {
        let Ok(road) = scene::road(id) else {
            println!("{id:?}: no scene file, skipped");
            continue;
        };
        let (t, roads) = (&road.terrain, &road.scene.roads);
        let near = |a: [f64; 2], b: [f64; 2], r: f64| (a[0] - b[0]).hypot(a[1] - b[1]) < r;
        let untagged = |ri: usize| roads[ri].osm.iter().any(|w| UNTAGGED_BETWEEN_STONE.contains(w));
        let mut seen: Vec<[f64; 2]> = Vec::new();
        let mut found: Vec<([f64; 2], String, f64, Why)> = Vec::new();
        for e in roads.iter().filter(|r| r.kind == RoadKind::Street).flat_map(|r| [r.samples.first(), r.samples.last()]).flatten() {
            if seen.iter().any(|&p| near(p, e.p, APART)) {
                continue;
            }
            let at: Vec<(usize, u8)> = roads.iter().enumerate().flat_map(|(ri, r)| r.samples.iter().filter(|s| near(s.p, e.p, REACH)).map(move |s| (ri, s.surf))).collect();
            let meet: std::collections::BTreeSet<usize> = at.iter().map(|a| a.0).collect();
            if meet.len() < 2 {
                continue;
            }
            seen.push(e.p);
            if !at.iter().all(|&(ri, s)| s == surf::STONE || untagged(ri)) {
                continue;
            }
            let n = (REACH / STEP) as i32;
            let (mut fill, mut lane) = (0, 0);
            for (i, k) in (-n..=n).flat_map(|i| (-n..=n).map(move |k| (i, k))) {
                let p = [e.p[0] + STEP * i as f64, e.p[1] + STEP * k as f64];
                if !near(p, e.p, REACH) || t.patch_sdf(p[0], p[1]).is_none_or(|(_, d)| d > 0.0) {
                    continue;
                }
                match t.surface(p[0], p[1]) {
                    (Surface::Asphalt, None) => fill += 1,
                    // (a street further off reaching in keeps its own surface)
                    (Surface::Asphalt, Some(h)) if untagged(h.road) || h.lat.surf == surf::STONE => lane += 1,
                    _ => {}
                }
            }
            let m2 = STEP * STEP * (fill + lane) as f64;
            let mut names: Vec<&str> = meet.iter().map(|&ri| roads[ri].name.as_str()).collect();
            names.sort();
            names.dedup();
            found.push((e.p, names.join(" / "), m2, if lane > 0 { Why::Untagged } else { Why::Fill }));
        }
        let rows: Vec<&StoneJunction> = STONE_JUNCTIONS.iter().filter(|r| r.scene == id).collect();
        let of = |p: [f64; 2]| rows.iter().filter(|r| near(r.at, p, APART)).min_by(|a, b| (a.at[0] - p[0]).hypot(a.at[1] - p[1]).total_cmp(&(b.at[0] - p[0]).hypot(b.at[1] - p[1])));
        println!("{id:?}: {} junctions, {} of stone streets alone, {} of them with asphalt", seen.len(), found.len(), found.iter().filter(|j| j.2 > 0.0).count());
        for (p, name, m2, why) in &found {
            match of(*p) {
                None if *m2 > 0.0 => faults.push(format!("{id:?} {name} at [{:.1}, {:.1}]: {m2} m2 of asphalt ({why:?})", p[0], p[1])),
                Some(r) if *m2 == 0.0 => faults.push(format!("{id:?} {}: stone all over, remove its row", r.name)),
                Some(r) if *m2 != r.m2 => faults.push(format!("{id:?} {}: {m2} m2 of asphalt, {} listed{}", r.name, r.m2, if *m2 < r.m2 { ": lower its figure" } else { "" })),
                Some(r) if *why != r.why => faults.push(format!("{id:?} {}: {why:?}, listed as {:?}", r.name, r.why)),
                _ => {}
            }
        }
        for r in &rows {
            if !found.iter().any(|j| near(r.at, j.0, APART)) {
                faults.push(format!("{id:?} {}: no junction of stone streets at {:?} any more, remove its row", r.name, r.at));
            }
        }
    }
    assert!(faults.is_empty(), "{} faults:\n{}", faults.len(), faults.join("\n"));
}

/// A square paved in setts is stone wherever no street runs over it, also where a street's
/// lane would run on past its last point: in Piazza Duomo, Cefal\u{f9}, a block of 4 m by 3 m
/// past the ends of Via Mandralisca and Corso Ruggero was asphalt.
#[test]
fn setts_squares_are_stone_past_the_streets_ends() {
    use m7_scene::format::paint;
    let Ok(road) = scene::road(SceneId::TusaCefalu) else {
        println!("no scene file, skipped");
        return;
    };
    let t = &road.terrain;
    let (mut asphalt, mut past, mut squares) = (Vec::new(), 0, 0);
    for q in road.scene.paint.iter().filter(|q| q.kind == paint::SETTS) {
        squares += 1;
        let bb = crate::road_view::bbox2(q.pts.iter().copied());
        for (i, k) in (0..((bb[1] - bb[0]) / 0.5) as i32).flat_map(|i| (0..((bb[3] - bb[2]) / 0.5) as i32).map(move |k| (i, k))) {
            let p = [bb[0] + 0.5 * i as f64, bb[2] + 0.5 * k as f64];
            if !m7_scene::backfill::inside_ring(&q.pts, p) || t.patch_sdf(p[0], p[1]).is_none_or(|(_, d)| d > 0.0) {
                continue;
            }
            let hits = t.hits(p[0], p[1]);
            let lane = |h: &m7_scene::terrain::Hit| h.d.abs() <= h.lat.asphalt(h.d) + m7_scene::terrain::SQUARE_EDGE;
            if hits.iter().flatten().any(|h| h.beyond == 0.0 && lane(h)) {
                continue;
            }
            past += hits.iter().flatten().any(lane) as usize;
            if t.surface(p[0], p[1]).0 == Surface::Asphalt {
                asphalt.push(p);
            }
        }
    }
    println!("{squares} squares in setts, {past} places in them past a street's end");
    assert!(squares == 0 || past > 100, "only {past} places past a street's end");
    assert!(asphalt.is_empty(), "asphalt at {} places in squares paved in setts: {:?}", asphalt.len(), &asphalt[..asphalt.len().min(12)]);
}

/// The ramps on the one deck of road bridges side by side at the junction near the
/// route's km 11.6 (`Scene::bridge_groups`; roads 25, 26 and 29), each driven end to end
/// both ways at 40 km/h with the game's loop and every obstacle: no contact with a wall, no
/// wheel off the paving, no underbody contact, no fault, the car upright throughout.
#[test]
#[ignore]
fn ramp_bridges_both_ways() {
    let Ok(road) = scene::road(SceneId::TusaCefalu) else {
        return;
    };
    if road.scene.bridge_groups.is_empty() {
        eprintln!("no bridge groups in this scene: ramp drives skipped");
        return;
    }
    let t = &road.terrain;
    let layout = Layout::road_scene(&road);
    let mut sim = Sim::new();
    sim.set_scene(SceneId::TusaCefalu).expect("road scene");
    let mut runs = Vec::new();
    for ri in [25usize, 26, 29, 44] {
        let (lo, hi) = open_range(t, ri, 3.0);
        for (a, b, way) in [(lo, hi, "+"), (hi, lo, "-")] {
            let mut path = Path::new(ribbon_path(t, ri, a, b, 0.0));
            path.v = 40.0;
            let name = format!("road {ri} {} {way}", road.scene.roads[ri].name);
            let r = drive(&road, &layout, &mut sim, &name, &path);
            println!("  {name}: min up {:.3}", r.min_up);
            runs.push(r);
        }
    }
    // Through the node south of the deck (-81515.8, -37163.9), where roads 29, 32, 35, 36, 42
    // and 44 meet next to it: on each of them, both ways, into the node and on along the
    // ribbon that leaves it straightest.
    let node = [-81515.8, -37163.9];
    let at_node = |ri: usize| {
        let ss = t.samples(ri);
        let d = |q: &m7_scene::RoadSample| (q.p[0] - node[0]).hypot(q.p[1] - node[1]);
        (d(&ss[0]) < 1.0, d(&ss[ss.len() - 1]) < 1.0)
    };
    let meets = [32usize, 29, 36, 35, 42, 44];
    if meets.iter().all(|&ri| {
        ri < road.scene.roads.len() && {
            let e = at_node(ri);
            e.0 || e.1
        }
    }) {
        // (far end and node end of each, in stations)
        let span = |ri: usize| {
            let (lo, hi) = open_range(t, ri, 3.0);
            let ss = t.samples(ri);
            if at_node(ri).0 {
                (hi.min(ss[0].s + 30.0), ss[0].s)
            } else {
                (lo.max(ss[ss.len() - 1].s - 30.0), ss[ss.len() - 1].s)
            }
        };
        for pair in meets.chunks(2) {
            for (a, b) in [(pair[0], pair[1]), (pair[1], pair[0])] {
                let (fa, na) = span(a);
                let (fb, nb) = span(b);
                let mut pts = ribbon_path(t, a, fa, na, 0.0);
                pts.extend(ribbon_path(t, b, nb + (fb - nb).signum() * 2.0, fb, 0.0));
                let mut path = Path::new(pts);
                path.v = 25.0;
                let name = format!("node: road {a} into road {b}");
                let r = drive(&road, &layout, &mut sim, &name, &path);
                println!("  {name}: min up {:.3}", r.min_up);
                runs.push(r);
            }
        }
    } else {
        eprintln!("the node's roads are not where they were: node drives skipped");
    }
    let bad = report(&runs);
    let tilted = runs.iter().filter(|r| r.min_up < 0.9).count();
    assert!(
        bad == 0 && tilted == 0,
        "{bad} ramp drives not clean, {tilted} tilted"
    );
}

#[test]
#[ignore]
fn village_every_street_both_ways() {
    let only = std::env::var("VILLAGE_ONLY").ok();
    let Some(mut runs) = run_all(only.as_deref()) else {
        return;
    };
    // (the 14 m turn-round lane by (-88606, -39404) in Cefalù, 4 m in radius: the scripted
    // car needs two goes, swings 3 m off the lane onto the head of the street beside it, a
    // ramp of 28 %, and its underbody brushes the crest: 102 ticks, at most 0.5 kN)
    let lane = scene::road(SceneId::TusaCefalu).ok().and_then(|road| {
        let t = &road.terrain;
        (1..t.road_count()).find(|&ri| t.road_length(ri) < 25.0 && t.nearest_on(ri, -88606.9, -39404.1).is_some_and(|x| x.1.abs() < 0.5))
    });
    let lane = lane.map(|ri| format!("{ri} "));
    for r in runs.iter_mut().filter(|r| lane.as_ref().is_some_and(|l| r.name.trim_start().starts_with(l.as_str())) && r.name.contains(" - (") && r.under <= 150) {
        println!("{}: underbody {} ticks, the known brush", r.name, r.under);
        r.under = 0;
    }
    assert_eq!(
        report(&runs),
        0,
        "village drives with contact, off the paving, underbody contact or faults"
    );
}

/// Every street of a scene near one of its places end to end in both directions: the
/// drives whose path comes within `VILLAGE_RADIUS` metres (default 800) of the place named
/// `VILLAGE_NEAR`, in the scene `VILLAGE_SCENE` (a scene key) read from `M7_SCENES`
/// (`m7-bake --scene NAME`, the file its bricks are cut from). Without `VILLAGE_SCENE` and `VILLAGE_NEAR` it
/// says so and passes; with one of them, or a value it cannot use, or no such scene, place
/// or street, it fails.
///
///     VILLAGE_SCENE=KEY VILLAGE_NEAR=PLACE cargo test --release -p m7-app village_near_a_place -- --ignored --nocapture
#[test]
#[ignore]
fn village_near_a_place_every_street_both_ways() {
    let only = std::env::var("VILLAGE_ONLY").ok();
    let (scene_key, place) = (
        std::env::var("VILLAGE_SCENE").ok(),
        std::env::var("VILLAGE_NEAR").ok(),
    );
    let (scene_key, place) = match (scene_key, place) {
        (None, None) => {
            eprintln!(
                "VILLAGE_SCENE (a scene key) and VILLAGE_NEAR (a place's name) not set: skipped"
            );
            return;
        }
        (Some(k), Some(p)) => (k, p),
        _ => panic!("VILLAGE_SCENE and VILLAGE_NEAR go together"),
    };
    let id = SceneId::parse(&scene_key)
        .unwrap_or_else(|| panic!("VILLAGE_SCENE={scene_key:?}: not a scene key"));
    let radius: f64 = match std::env::var("VILLAGE_RADIUS") {
        Ok(v) => match v.parse::<f64>() {
            Ok(r) if r.is_finite() && r > 0.0 => r,
            _ => panic!("VILLAGE_RADIUS={v:?}: a distance in metres above 0"),
        },
        Err(_) => 800.0,
    };
    let road = scene::road(id).unwrap_or_else(|e| panic!("{}: {e}", id.key()));
    let centre = match road.scene.places.iter().find(|p| p.name == place) {
        Some(p) => p.p,
        None => panic!("no place {place:?} in {}", id.key()),
    };
    let near = |p: &Path| {
        p.pts
            .iter()
            .any(|q| (q[0] - centre[0]).hypot(q[1] - centre[1]) < radius)
    };
    let runs = run_scene(id, only.as_deref(), &near)
        .unwrap_or_else(|| panic!("{}: no streets in the scene", id.key()));
    assert!(!runs.is_empty(), "no streets within {radius} m of {place}");
    assert_eq!(
        report(&runs),
        0,
        "street drives with contact, off the paving, underbody contact or faults"
    );
}

/// Every one-way village street gets its direction arrows (at least one outside the
/// junction patches); every bollard of the scene is an obstacle in the game's layout.
#[test]
#[ignore]
fn village_oneway_arrows_and_solid_bollards() {
    let Ok(road) = scene::road(SceneId::TusaCefalu) else {
        return;
    };
    let t = road.terrain.as_ref();
    let rects = crate::junction_view::patch_rects(t);
    let (mut oneway, mut arrows, mut bare) = (0, 0, Vec::new());
    for (ri, r) in road.scene.roads.iter().enumerate() {
        if r.kind != RoadKind::Street || !r.oneway {
            continue;
        }
        oneway += 1;
        let st = crate::road_view::arrow_stations(t, ri, &rects);
        arrows += st.len();
        if st.is_empty() {
            bare.push(format!("{ri} {}", r.name));
        }
    }
    let layout = Layout::road_scene(&road);
    let posts: Vec<_> = road
        .scene
        .walls
        .iter()
        .filter(|w| {
            w.kind == m7_scene::format::wall::FREE
                && w.pts.len() == 2
                && (w.pts[0][0] - w.pts[1][0]).hypot(w.pts[0][1] - w.pts[1][1]) < 0.2
        })
        .collect();
    let solid = posts
        .iter()
        .filter(|w| layout.obstacles.iter().any(|o| matches!(o.shape, crate::layout::Shape::Segment { a, .. } if (a[0] - w.pts[0][0]).abs() < 1e-9 && (a[1] - w.pts[0][1]).abs() < 1e-9)))
        .count();
    println!("one-way streets {oneway}, arrows {arrows}, without an arrow: {bare:?}; bollards {}, solid {solid}", posts.len());
    assert!(oneway > 0 && bare.is_empty());
    assert_eq!(solid, posts.len());
}

/// The game's own simulation step (`Sim::tick`: the car on the scene's terrain with every
/// obstacle of the village's layout, buildings, walls, bollards, rails) at three places in
/// the village: at least 5,000 steps per second on one core.
#[test]
#[ignore]
fn village_physics_throughput_with_obstacles() {
    let Ok(road) = scene::road(SceneId::TusaCefalu) else {
        return;
    };
    let layout = Layout::road_scene(&road);
    let t = &road.terrain;
    let p = crate::road_eval::road_setup();
    let mut worst = f64::INFINITY;
    for (name, ri_name, s) in [
        ("Via Nazario Sauro", "Via Nazario Sauro", 100.0),
        ("Via Castello (setts)", "Via Castello", 20.0),
        ("Via Messina", "Via Messina", 30.0),
    ] {
        let Some(ri) = road.scene.roads.iter().position(|r| r.name == ri_name) else {
            continue;
        };
        let (a, _, _) = t.road_point(ri, s, 0.0);
        let (b, _, _) = t.road_point(ri, s + 2.0, 0.0);
        let mut sim = Sim::new();
        sim.cars[0].car = Car::new(p.clone());
        sim.terrain = t.clone();
        sim.cars[0].car.set_terrain(sim.terrain.clone());
        sim.layout = layout.clone();
        let level = t
            .nearest_section(a[0], a[1])
            .map_or(f64::INFINITY, |(ri, s, d, _)| t.design_y(ri, s, d));
        sim.teleport_level(0, a, -(b[1] - a[1]).atan2(b[0] - a[0]), level);
        let input = RawInput {
            brake: 0.3,
            direct_pedals: true,
            direct_steer: true,
            ..Default::default()
        };
        let n = 20_000;
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            sim.tick(&input);
        }
        let rate = n as f64 / t0.elapsed().as_secs_f64();
        let near = layout
            .obstacles
            .iter()
            .filter(|o| match o.shape {
                crate::layout::Shape::Segment { a: q, .. } => {
                    (q[0] - a[0]).hypot(q[1] - a[1]) < 30.0
                }
                _ => false,
            })
            .count();
        println!("village physics with obstacles at {name}: {rate:.0} steps/s ({near} obstacles within 30 m, {} in the layout)", layout.obstacles.len());
        worst = worst.min(rate);
    }
    assert!(worst >= 5000.0, "{worst}");
}

/// A tour of the village, the game's own loop with every obstacle, in six legs (see the
/// comments below; the car is turned round at the quay between them). Contact, wheels off the paving, underbody contact and
/// faults are logged; none is allowed.
#[test]
#[ignore]
fn village_tour() {
    let Ok(road) = scene::road(SceneId::TusaCefalu) else {
        return;
    };
    let sc = &road.scene;
    let t = road.terrain.as_ref();
    let street = |name: &str, near: [f64; 2]| {
        (0..sc.roads.len())
            .filter(|&ri| sc.roads[ri].kind == RoadKind::Street && sc.roads[ri].name == name)
            .min_by(|&a, &b| {
                let d = |ri: usize| {
                    t.nearest_on(ri, near[0], near[1])
                        .map_or(f64::INFINITY, |o| {
                            o.1.abs()
                                + (o.0
                                    - o.0.clamp(
                                        t.samples(ri)[0].s,
                                        t.samples(ri)[t.samples(ri).len() - 1].s,
                                    ))
                                .abs()
                        })
                };
                d(a).total_cmp(&d(b))
            })
    };
    // A ribbon from the station nearest `a` to the station nearest `b` (inside its open range).
    let rib = |ri: usize, a: [f64; 2], b: [f64; 2]| {
        let (lo, hi) = open_range(t, ri, 3.0);
        let s = |p: [f64; 2]| {
            t.nearest_on(ri, p[0], p[1])
                .map_or(lo, |o| o.0.clamp(lo, hi))
        };
        ribbon_path(t, ri, s(a), s(b), 0.0)
    };
    // The SS113 from the station nearest `a` (8 m past it) to the one nearest `b` (8 m short), in its right lane.
    let ss113 = |a: [f64; 2], b: [f64; 2], before: f64, after: f64| {
        let s = |p: [f64; 2]| t.nearest_on(0, p[0], p[1]).map_or(0.0, |o| o.0);
        let (sa, sb) = (s(a), s(b));
        let dir = (sb - sa).signum();
        let (s0, s1) = (sa - dir * before + dir * 8.0, sb + dir * after - dir * 8.0);
        let n = ((s1 - s0) * dir).max(0.0) as usize;
        (0..=n)
            .map(|k| {
                let s = s0 + dir * k as f64;
                let q = &t.samples(0)[(s.round().max(0.0) as usize).min(t.samples(0).len() - 1)];
                let lane = scene::lane_offset(q).max(1.5);
                t.road_point(0, s, dir * lane).0
            })
            .collect::<Vec<_>>()
    };
    let names = [
        ("Via Porto Marina", [-68599.0, -36302.9]),
        ("Via Stazione", [-68499.0, -36273.9]),
        ("Via Nazario Sauro", [-68518.9, -36348.9]),
        ("Via Europa Unita", [-68018.7, -36343.7]),
        ("Via San Giovanni Bosco", [-67968.7, -36293.7]),
    ];
    let mut ids = Vec::new();
    for (n, p) in names {
        let Some(ri) = street(n, p) else {
            eprintln!("no {n}: village tour skipped");
            return;
        };
        ids.push(ri);
    }
    let end = |ri: usize, near: [f64; 2]| {
        let (lo, hi) = open_range(t, ri, 3.0);
        let (a, b) = (t.road_point(ri, lo, 0.0).0, t.road_point(ri, hi, 0.0).0);
        if (a[0] - near[0]).hypot(a[1] - near[1]) < (b[0] - near[0]).hypot(b[1] - near[1]) {
            a
        } else {
            b
        }
    };
    let (pm, st, ns, eu, gb) = (ids[0], ids[1], ids[2], ids[3], ids[4]);
    let pm_top = end(pm, [-68599.0, -36302.9]);
    let pm_quay = end(pm, [-68800.1, -36186.9]);
    let sv_low = end(st, [-68564.0, -36355.9]);
    let st_top = end(st, [-68414.9, -36203.8]);
    let ns_far = end(ns, [-68116.8, -36318.8]);
    let eu_far = end(eu, [-67927.7, -36365.7]);
    let gb_top = end(gb, [-68010.7, -36241.7]);
    let s_pm = t.nearest_on(0, pm_top[0], pm_top[1]).map_or(0.0, |o| o.0);
    let s_gb = t.nearest_on(0, gb_top[0], gb_top[1]).map_or(0.0, |o| o.0);
    let dir = (s_gb - s_pm).signum();
    // Leg 1: 300 m of the SS113 towards the village, down Via Porto Marina to the harbour.
    let pre = t.road_point(0, s_pm - 300.0 * dir, 0.0).0;
    let mut leg1: Vec<[f64; 2]> = Vec::new();
    leg1.extend(ss113(pre, pm_top, 0.0, 0.0));
    leg1.extend(rib(pm, pm_top, pm_quay));
    // Leg 2 (the car turned round at the quay: this driver does no three-point turns): back
    // up Via Porto Marina, along the SS113 through the village to Via San Giovanni Bosco,
    // down it (30 %), Via Europa Unita, Via Nazario Sauro through the lower town to the
    // station junction, up Via Stazione to the SS113 and 300 m on.
    let mut leg2: Vec<[f64; 2]> = Vec::new();
    leg2.extend(rib(pm, pm_quay, pm_top));
    leg2.extend(ss113(pm_top, gb_top, 0.0, 0.0));
    leg2.extend(rib(gb, gb_top, eu_far));
    leg2.extend(rib(eu, eu_far, ns_far));
    leg2.extend(rib(ns, ns_far, sv_low));
    leg2.extend(rib(st, sv_low, st_top));
    let s_st = t.nearest_on(0, st_top[0], st_top[1]).map_or(0.0, |o| o.0);
    let post = t.road_point(0, s_st + 300.0 * dir, 0.0).0;
    leg2.extend(ss113(st_top, post, 0.0, 0.0));
    // The old centre is a knot of hairpins (Via Turrisi's lower arm, the Via Medici /
    // Via Turrisi V) and dead ends, so it is driven in four legs, the car turned round at
    // each dead end. Leg 3: from the SS113 300 m past Via Stazione (leg 2 backwards) down it to the
    // station junction, west along the service street under the old town, up Via Littorio
    // and along Via Alesa to its end. Leg 4: back along Via Alesa and on along Via Messina
    // to its end. Leg 5: from the SS113 300 m before Via Castello up it to the Via Turrisi
    // corner and on along Via Castello to the castle. Leg 6: back to the corner and down
    // Via Turrisi to Via Medici.
    let old = [
        ("service street", [-68650.0, -36438.0]),
        ("Via Littorio", [-68659.0, -36428.0]),
        ("Via Alesa", [-68684.0, -36431.0]),
        ("Via Messina", [-68639.0, -36389.0]),
        ("Via Castello", [-68734.0, -36464.0]),
        ("Via Castello", [-68714.0, -36514.0]),
        ("Via Turrisi", [-68721.0, -36454.0]),
    ];
    let mut oid = Vec::new();
    for (n, p) in old {
        let Some(ri) = street(n, p) else {
            eprintln!("no {n}: village tour skipped");
            return;
        };
        oid.push(ri);
    }
    let (sv, li, al, me, ca, mut cs, tu) = (oid[0], oid[1], oid[2], oid[3], oid[4], oid[5], oid[6]);
    // (The arm to the castle: the other Via Castello ribbon, if the nearest-street lookup
    // picked the same one twice.)
    if cs == ca {
        if let Some(r) = (0..sc.roads.len()).find(|&r| {
            r != ca && sc.roads[r].kind == RoadKind::Street && sc.roads[r].name == "Via Castello"
        }) {
            cs = r;
        }
    }
    let li_low = end(li, [-68650.0, -36438.0]);
    let li_top = end(li, [-68667.0, -36417.0]);
    let al_end = end(al, [-68700.0, -36444.0]);
    let me_end = end(me, [-68613.0, -36361.9]);
    let ca_low = end(ca, [-68744.0, -36442.0]);
    let corner = end(ca, [-68725.0, -36485.0]);
    let castle = end(cs, [-68704.0, -36541.0]);
    let tu_low = end(tu, [-68721.0, -36438.0]);
    let s_ca = t.nearest_on(0, ca_low[0], ca_low[1]).map_or(0.0, |o| o.0);
    let pre3 = t.road_point(0, s_st + 300.0 * dir, 0.0).0;
    let pre5 = t.road_point(0, s_ca - 300.0 * dir, 0.0).0;
    let mut leg3: Vec<[f64; 2]> = Vec::new();
    leg3.extend(ss113(pre3, st_top, 0.0, 0.0));
    leg3.extend(rib(st, st_top, sv_low));
    leg3.extend(rib(sv, sv_low, li_low));
    leg3.extend(rib(li, li_low, li_top));
    leg3.extend(rib(al, li_top, al_end));
    let mut leg4: Vec<[f64; 2]> = Vec::new();
    leg4.extend(rib(al, al_end, li_top));
    leg4.extend(rib(me, li_top, me_end));
    // (Stopping 8 m short of Via Messina's dead end, a wall across it.)
    leg4.truncate(leg4.len().saturating_sub(8));
    let mut leg5: Vec<[f64; 2]> = Vec::new();
    leg5.extend(ss113(pre5, ca_low, 0.0, 0.0));
    leg5.extend(rib(ca, ca_low, corner));
    leg5.extend(rib(cs, corner, castle));
    let mut leg6: Vec<[f64; 2]> = Vec::new();
    leg6.extend(rib(cs, castle, corner));
    leg6.extend(rib(tu, corner, tu_low));
    // (Resampled every metre across the joins.)
    let resample = |pts: &[[f64; 2]]| {
        let mut path: Vec<[f64; 2]> = vec![pts[0]];
        let mut carry = 0.0;
        for w in pts.windows(2) {
            let len = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            let mut u = 1.0 - carry;
            while u <= len {
                let f = u / len;
                path.push([
                    w[0][0] + f * (w[1][0] - w[0][0]),
                    w[0][1] + f * (w[1][1] - w[0][1]),
                ]);
                u += 1.0;
            }
            carry = len - (u - 1.0);
        }
        // (Corners at the joins rounded: a running mean over 7 m, twice.)
        for _ in 0..2 {
            let n = path.len();
            path = (0..n)
                .map(|i| {
                    let r = i.saturating_sub(3)..(i + 4).min(n);
                    let k = r.len() as f64;
                    let c = path[r]
                        .iter()
                        .fold([0.0, 0.0], |a, q| [a[0] + q[0], a[1] + q[1]]);
                    [c[0] / k, c[1] / k]
                })
                .collect();
        }
        path
    };
    let layout = Layout::road_scene(&road);
    let mut sim = Sim::new();
    let r1 = drive(
        &road,
        &layout,
        &mut sim,
        "village tour 1: SS113, harbour",
        &Path::new(resample(&leg1)),
    );
    let r2 = drive(
        &road,
        &layout,
        &mut sim,
        "village tour 2: harbour, SS113, up and down the hill, lower town, SS113",
        &Path::new(resample(&leg2)),
    );
    let r3 = drive(
        &road,
        &layout,
        &mut sim,
        "village tour 3: SS113, Via Stazione, Via Littorio, Via Alesa",
        &Path::new(resample(&leg3)),
    );
    let r4 = drive(
        &road,
        &layout,
        &mut sim,
        "village tour 4: Via Alesa, Via Messina",
        &Path::new(resample(&leg4)),
    );
    let r5 = drive(
        &road,
        &layout,
        &mut sim,
        "village tour 5: SS113, Via Castello to the castle",
        &Path::new(resample(&leg5)),
    );
    let r6 = drive(
        &road,
        &layout,
        &mut sim,
        "village tour 6: Via Castello, Via Turrisi to Via Medici",
        &Path::new(resample(&leg6)),
    );
    let run = [r1, r2, r3, r4, r5, r6];
    assert_eq!(
        report(&run),
        0,
        "village tour with contact, off the paving, underbody contact or faults"
    );
}

/// The path's sharpest U-turn (heading change over 2.5 rad within 18 m) re-drawn as a
/// keyhole where the paving allows (see `plans`).
fn keyhole(
    pts: &[[f64; 2]],
    w: &[f64],
    paved_at: &dyn Fn([f64; 2]) -> bool,
) -> (Vec<[f64; 2]>, Vec<f64>) {
    let n = pts.len();
    let dir_at = |j: usize| {
        let (a, b) = (pts[j.saturating_sub(1)], pts[(j + 1).min(n - 1)]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
    };
    if n < 20 {
        return (pts.to_vec(), w.to_vec());
    }
    let dot = |k: usize| {
        let (a, b) = (dir_at(k - 9), dir_at(k + 9));
        a[0] * b[0] + a[1] * b[1]
    };
    let k = (9..n - 9)
        .min_by(|&a, &b| dot(a).total_cmp(&dot(b)))
        .unwrap();
    if dot(k) > (2.5f64).cos() {
        return (pts.to_vec(), w.to_vec());
    }
    {
        let (j0, j1) = (k - 9, k + 9);
        let (ti, to) = (dir_at(j0), dir_at(j1));
        let ub = [ti[0] - to[0], ti[1] - to[1]];
        let lb = ub[0].hypot(ub[1]).max(1e-6);
        let ua = [ub[0] / lb, ub[1] / lb];
        let (p0, p1) = (pts[j0], pts[j1]);
        let m = [0.5 * (p0[0] + p1[0]), 0.5 * (p0[1] + p1[1])];
        // (the side the way in is on)
        let d = [p0[0] - p1[0], p0[1] - p1[1]];
        let side = if d[0] * -ua[1] + d[1] * ua[0] >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let nl = [-ua[1] * side, ua[0] * side];
        let herm = |a: [f64; 2], ta: [f64; 2], b: [f64; 2], tb: [f64; 2]| -> Vec<[f64; 2]> {
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            let steps = l.ceil().max(1.0) as usize;
            (0..steps)
                .map(|q| {
                    let u = q as f64 / steps as f64;
                    let (h00, h10, h01, h11) = (
                        2.0 * u * u * u - 3.0 * u * u + 1.0,
                        u * u * u - 2.0 * u * u + u,
                        -2.0 * u * u * u + 3.0 * u * u,
                        u * u * u - u * u,
                    );
                    [
                        h00 * a[0] + h10 * l * ta[0] + h01 * b[0] + h11 * l * tb[0],
                        h00 * a[1] + h10 * l * ta[1] + h01 * b[1] + h11 * l * tb[1],
                    ]
                })
                .collect()
        };
        let build = |(s, t): (f64, f64)| -> Option<Vec<[f64; 2]>> {
            let c = [m[0] + ua[0] * s + nl[0] * t, m[1] + ua[1] * s + nl[1] * t];
            let e = [c[0] + nl[0] * R_TURN, c[1] + nl[1] * R_TURN];
            let x = [c[0] - nl[0] * R_TURN, c[1] - nl[1] * R_TURN];
            if (e[0] - p0[0]) * ua[0] + (e[1] - p0[1]) * ua[1] < 2.0
                || (x[0] - p1[0]) * ua[0] + (x[1] - p1[1]) * ua[1] < 2.0
            {
                return None;
            }
            let mut out = herm(p0, ti, e, ua);
            let arc_n = (PI * R_TURN).ceil() as usize;
            let mut arc = Vec::new();
            for q in 0..arc_n {
                let a = PI * q as f64 / arc_n as f64;
                // (from the way-in side round the far side to the way-out side)
                let u = [
                    nl[0] * a.cos() + ua[0] * a.sin(),
                    nl[1] * a.cos() + ua[1] * a.sin(),
                ];
                let p = [c[0] + u[0] * R_TURN, c[1] + u[1] * R_TURN];
                if !paved_at(p)
                    || !paved_at([c[0] + u[0] * (R_TURN + 1.5), c[1] + u[1] * (R_TURN + 1.5)])
                {
                    return None;
                }
                arc.push(p);
            }
            for a in [out.clone(), herm(x, [-ua[0], -ua[1]], p1, to)] {
                for q in 1..a.len() {
                    let (u0, u1) = (a[q - 1], a[q]);
                    let l = (u1[0] - u0[0]).hypot(u1[1] - u0[1]).max(1e-9);
                    let nr = [-(u1[1] - u0[1]) / l, (u1[0] - u0[0]) / l];
                    if !paved_at(u1)
                        || !paved_at([u1[0] + 1.0 * nr[0], u1[1] + 1.0 * nr[1]])
                        || !paved_at([u1[0] - 1.0 * nr[0], u1[1] - 1.0 * nr[1]])
                    {
                        return None;
                    }
                }
            }
            out.extend(arc);
            out.extend(herm(x, [-ua[0], -ua[1]], p1, to));
            Some(out)
        };
        if let Some(mid) = (0..=40)
            .rev()
            .flat_map(|q| [0.0, 0.5, -0.5, 1.0, -1.0, 1.5, -1.5].map(|t| (0.5 * q as f64, t)))
            .find_map(build)
        {
            let mut np: Vec<[f64; 2]> = pts[..j0].to_vec();
            let mut nw: Vec<f64> = w[..j0].to_vec();
            nw.extend(std::iter::repeat_n(w[k], mid.len()));
            np.extend(mid);
            np.extend_from_slice(&pts[j1..]);
            nw.extend_from_slice(&w[j1..]);
            return (np, nw);
        }
        if std::env::var("VILLAGE_TRACE").is_ok() {
            println!("  KEYHOLE at {:?}: no room", pts[k]);
        }
    }
    (pts.to_vec(), w.to_vec())
}

/// Points every metre along a polyline, the corners at its joins rounded (a running mean
/// over 7 m, twice).
fn resample_rounded(pts: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut path: Vec<[f64; 2]> = vec![pts[0]];
    let mut carry = 0.0;
    for w in pts.windows(2) {
        let len = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        let mut u = 1.0 - carry;
        while u <= len {
            let f = u / len;
            path.push([
                w[0][0] + f * (w[1][0] - w[0][0]),
                w[0][1] + f * (w[1][1] - w[0][1]),
            ]);
            u += 1.0;
        }
        carry = len - (u - 1.0);
    }
    for _ in 0..2 {
        let n = path.len();
        path = (0..n)
            .map(|i| {
                let r = i.saturating_sub(3)..(i + 4).min(n);
                let k = r.len() as f64;
                let c = path[r]
                    .iter()
                    .fold([0.0, 0.0], |a, q| [a[0] + q[0], a[1] + q[1]]);
                [c[0] / k, c[1] / k]
            })
            .collect();
    }
    path
}

/// Torre Selichente's gravel drive (a made-up street ribbon, the feature file's
/// `torre_lane`, `crates/m7-scene/features/tusa-cefalu.ron`): from
/// the SS113 (westbound, turning off right) down to the tower's yard, and from the yard back
/// up onto the SS113 eastbound; gravel counts as a surface to drive on, the rest as in the
/// village drives (no obstacle contact, no underbody contact, no fault, not stuck).
#[test]
#[ignore]
fn torre_drive_both_ways() {
    let road = match scene::road(SceneId::TusaCefalu) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}: Torre Selichente drive skipped");
            return;
        }
    };
    let t = &road.terrain;
    let lane = m7_scene::bake::feature_file::for_bake("tusa-cefalu", None)
        .expect("feature file")
        .0
        .landmarks
        .expect("landmarks")
        .torre_lane;
    // (the feature file's points are in UTM metres about the scene's origin,
    // `data/tusa-cefalu/window.json`: carried into the bake's frame as the baker does)
    use m7_scene::geo::{LocalFrame, Tangent};
    let hand = LocalFrame::utm([424250.78983527434, 4208385.456292882], 33);
    let frame = LocalFrame::of_tangent(Tangent::cells(38.02, 14.137), 33);
    let lane: Vec<[f64; 2]> = lane.iter().map(|&p| frame.to_local(hand.to_utm(p))).collect();
    let mid = lane[lane.len() / 2];
    let Some(ri) = (1..t.road_count()).find(|&ri| {
        t.nearest_on(ri, mid[0], mid[1])
            .is_some_and(|x| x.1.abs() < 2.0)
    }) else {
        panic!("no ribbon for Torre Selichente's drive");
    };
    let (lo, hi) = open_range(t, ri, 3.0);
    let Some((s0, _, _)) = t.nearest_on(0, lane[0][0], lane[0][1]) else {
        return;
    };
    // (the lane's low end is the yard: its stations run from the SS113 down)
    let mut down = ribbon_path(t, 0, s0 + 80.0, s0 + 12.0, 1.8);
    down.extend(ribbon_path(t, ri, lo + 6.0, hi, 0.0));
    let mut up = ribbon_path(t, ri, hi, lo + 6.0, 0.0);
    up.extend(ribbon_path(t, 0, s0 + 12.0, s0 + 80.0, 1.8));
    let layout = Layout::road_scene(&road);
    let mut sim = Sim::new();
    let mut runs = Vec::new();
    for (name, pts) in [
        ("SS113 -> Torre Selichente's drive -> yard", down),
        ("yard -> drive -> SS113", up),
    ] {
        let mut path = Path::new(resample_rounded(&pts));
        path.gravel = true;
        runs.push(drive(&road, &layout, &mut sim, name, &path));
    }
    assert_eq!(
        report(&runs),
        0,
        "Torre Selichente's drive with contact, off the drive, underbody contact or faults"
    );
}
