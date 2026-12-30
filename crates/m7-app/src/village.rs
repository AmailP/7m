//! Headless drives through a place's streets (`RoadKind::Street`), every one end to end in both
//! directions: on the made-up town, and near any place of a folder of bricks. Each run uses
//! the game's own simulation loop (`Sim::tick`) with the scene's obstacles (buildings,
//! walls, bollards) and checks every tick: no obstacle contact, no wheel off a paved surface
//! (asphalt, paint, stone setts; a pavement counts as off), no underbody contact, no
//! physics fault.
//!
//!     M7_WORLD=DIR VILLAGE_NEAR=PLACE cargo test --release -p m7-app village_near -- --ignored --nocapture

use crate::controls::shaping::RawInput;
use crate::layout::Layout;
use crate::scene::RoadScene;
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

/// The driver's search for a way on is limited in what it tries, never in time: the same drive ends the same
/// whatever else the machine does. A pose tried is the car's outline and its wheels held against the walls and the paving at one
/// place. (Both are choices, from the 329 drives round Cefalù on 30 December 2026.)
///
/// One search of the planner for tight spots. (With twice as many, twelve of the hard drives ended as with these: the same
/// nine got through.)
const LATTICE_POSES: u64 = 200_000;
/// All searches since the car last came a metre further. The drives that got through took up to 17,300,000; as many as
/// this are some minutes.
const STUCK_POSES: u64 = 20_000_000;

/// A path to follow: world points every metre with the heading there.
struct Path {
    pts: Vec<[f64; 2]>,
    /// Plan curvature at each point [1/m] (absolute).
    kap: Vec<f64>,
    /// Paved width at each point [m] (a narrow lane is driven slower).
    w: Vec<f64>,
    /// Gravel counts as a surface to drive on (a gravel street).
    gravel: bool,
}

impl Path {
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
        }
    }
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
    /// What was wrong, each thing where it was first met, and where a drive that did not end stopped.
    wrong: Vec<String>,
    finished: bool,
    /// The most poses the driver tried without coming a metre further (`STUCK_POSES`).
    tried: u64,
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
            Shape::Turned { c, half, turn } => { let d = crate::layout::turned_own(c, turn, p); (d[0].abs() - half[0]).max(0.0).hypot((d[1].abs() - half[1]).max(0.0)) },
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

/// How a place of the scene is written in the results.
type Where<'a> = dyn Fn([f64; 2]) -> String + Sync + 'a;

/// Drive `path` from its start to its end with the game's simulation (obstacles on).
fn drive(road: &Arc<RoadScene>, layout: &Layout, name: &str, path: &Path, place: &Where) -> Run {
    // (a simulation of its own: nothing of another drive's is left in it)
    let sim = &mut Sim::new();
    sim.cones.clear();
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
    let wb = sim.cars[0].car.params().wheelbase;
    // The body's outline in the car frame (x forward, z right), and its wheels.
    let (body, wheels, cg_up, rear_x) = {
        let inv = sim.cars[0].car.chassis_pose().inverse();
        // (relative to the CG, as the prediction moves it)
        let c0 = inv * sim.cars[0].car.cg_position();
        // The boxes of the car's contact outline (rectangles in the chassis frame), points on
        // their edges every 0.1 m (a post or a wall's end between two points is seen), relative
        // to the CG.
        let mut body = Vec::new();
        for &(x0, x1, z0, z1, _) in sim.cars[0].outline().pieces.iter() {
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
    let big = std::cell::Cell::new(false);
    // (a car wedged with no move free: the tyres' contact 0.25 m inside the paving, no outer
    // margin; the body only kept 6 cm clear)
    let relax = std::cell::Cell::new(false);
    // (the poses tried so far, and how many the search under way may come to)
    let (tried, limit) = (std::cell::Cell::new(0u64), std::cell::Cell::new(u64::MAX));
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
        let inset = if relax.get() {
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
            tried.set(tried.get() + 1);
            let p = arc(p0, l * k as f64 / steps as f64, kap);
            let at = place(p);
            let wh = wheels.iter().enumerate().find(|(j, &w)| {
                !on(at(centre(w)), p.y)
                    || (!relax.get()
                        && wheel_ok_now[*j]
                        && !on(at(w), p.y))
            });
            let bo = body.iter().enumerate().find(|(j, &b)| {
                let c = clearance(layout, at(b), yb(p));
                (!relax.get()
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
        for depth in 0..if big.get() { 18 } else { 10 } {
            let dir = if depth % 2 == 0 {
                first_dir
            } else {
                -first_dir
            };
            let mut next: Vec<(f64, Pose, Vec<(f64, f64, f64)>)> = Vec::new();
            for (p, segs) in &beam {
                if tried.get() > limit.get() {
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
            next.truncate(if big.get() { 200 } else { 60 });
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
    // is in reach (`goal_at`), or none within `LATTICE_POSES`; the arcs merged into legs.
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
        let most = limit.get().min(tried.get() + LATTICE_POSES);
        let mut found = None;
        while let Some(Open(_, k)) = open.pop() {
            if tried.get() > most {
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
        v_min_set: V_STREET,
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
    // (the poses tried since the car last came a metre further)
    let mut since = 0u64;
    // (each manoeuvre gives 20 s more, each leg of it 15 s)
    while sim.cars[0].car.time() - t0
        < (t_max + 20.0 * manoeuvres as f64 + 15.0 * legs as f64).min(1200.0)
    {
        let cg = sim.cars[0].car.cg_position();
        // (a fault stops the car and its clock)
        if let Some(why) = &sim.cars[0].fault {
            run.wrong.push(format!("{why} at {} after {i} m", place([cg.x, cg.z])));
            break;
        }
        // Progress: the nearest path point a little ahead of the last.
        let mut best = (f64::INFINITY, i);
        for k in i..(i + 12).min(n) {
            let d = (path.pts[k][0] - cg.x).hypot(path.pts[k][1] - cg.z);
            if d < best.0 {
                best = (d, k);
            }
        }
        if best.1 > i {
            since = 0;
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
        let mut v_set = V_STREET * KMH;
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
                    let before = tried.get();
                    limit.set(before + (STUCK_POSES - since));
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
                                                big.set(true);
                                                let r = plan_turn(p, i, -dir)
                                                    .or_else(|| plan_turn(p, i, dir))
                                                    .or_else(|| {
                                                        relax.set(true);
                                                        let r = plan_turn(p, i, -dir)
                                                            .or_else(|| plan_turn(p, i, dir));
                                                        relax.set(false);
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
                                                big.set(false);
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
                    since = (since + tried.get() - before).min(STUCK_POSES);
                    run.tried = run.tried.max(since);
                    limit.set(u64::MAX);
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
            if run.contact == 0 {
                run.wrong.push(format!("touches something solid at {} after {i} m", place([cg.x, cg.z])));
            }
            run.contact += 1;
        }
        let tel = sim.cars[0].car.telemetry();
        if tel.underbody_force > 0.0 {
            if run.under == 0 {
                run.wrong.push(format!("its underside touches the ground at {} after {i} m", place([cg.x, cg.z])));
            }
            run.under += 1;
        }
        let (mut off, mut first) = (false, false);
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
                if run.off == 0 && !first {
                    first = true;
                    run.wrong.push(format!("a wheel on {s:?} at {} after {i} m", place([w.contact.x, w.contact.z])));
                }
            }
        }
        if off {
            run.off += 1;
        }
    }
    run.faults = sim.cars[0].faults;
    run.turns = manoeuvres;
    if !run.finished {
        let cg = sim.cars[0].car.cg_position();
        let why = match (stuck, since >= STUCK_POSES) {
            _ if run.faults > 0 => "the physics stopped it",
            (true, true) => "no way on in as much as it may try",
            (true, false) => "no manoeuvre found",
            _ => "still under way at the end of its time",
        };
        run.wrong.push(format!("stops at {} after {i} m of {length:.0}: {why}", place([cg.x, cg.z])));
    }
    run.v_mean = vsum / run.ticks.max(1) as f64 / KMH;
    run
}

/// Every street of a scene, both ways.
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
    out
}

/// Every street drive of `road` whose path `keep` takes, run on as many threads as there are
/// cores (up to 10). `VILLAGE_ONLY=NAME`: only those whose name contains NAME.
fn run_all(road: &Arc<RoadScene>, keep: &(dyn Fn(&Path) -> bool + Sync), place: &Where) -> Vec<Run> {
    let only = std::env::var("VILLAGE_ONLY").ok();
    let layout = Layout::road_scene(road);
    let plans: Vec<(String, Path)> = plans(road)
        .into_iter()
        .filter(|(n, p)| only.as_ref().is_none_or(|o| n.contains(o)) && keep(p))
        .collect();
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(10);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((name, path)) = plans.get(k) else {
                        break;
                    };
                    // (`VILLAGE_PROGRESS=1`: each drive's start and end on stderr)
                    let progress = std::env::var_os("VILLAGE_PROGRESS").is_some();
                    let t0 = std::time::Instant::now();
                    if progress {
                        eprintln!("VILLAGE START {name}");
                    }
                    let r = drive(road, &layout, name, path, place);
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
    v.into_iter().map(|x| x.1).collect()
}

/// Every drive printed, then each that is not clean with what was wrong and where; those fail the test.
fn report(runs: &[Run]) {
    for r in runs {
        println!(
            "{} {:<52} {:>5.0} m  mean {:>4.1} km/h (target min {:>4.1})  reversing {:>2}  contact {:>5}  off-paving {:>5}  underbody {:>4}  faults {}  at most {} poses tried on one metre",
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
            r.tried,
        );
    }
    let bad: Vec<String> = runs.iter().filter(|r| !r.clean()).map(|r| format!("{}: {}", r.name, r.wrong.join("; "))).collect();
    let total: f64 = runs.iter().map(|r| r.length).sum();
    println!("{} runs, {:.1} km, {} not clean", runs.len(), total / 1000.0, bad.len());
    assert!(bad.is_empty(), "{} of {} street drives are not clean:\n{}", bad.len(), runs.len(), bad.join("\n"));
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

/// Every street of the made-up town, end to end in both directions.
#[test]
fn village_made_up_every_street_both_ways() {
    let road = Arc::new(RoadScene::made(crate::made::town()));
    let runs = run_all(&road, &|_| true, &|p| format!("({:.1}, {:.1})", p[0], p[1]));
    assert!(std::env::var_os("VILLAGE_ONLY").is_some() || runs.len() >= 14, "{} drives", runs.len());
    report(&runs);
}

/// The game's own simulation step (`Sim::tick`: the car on the town's ground among its obstacles) with the brakes on, on
/// an asphalt street, on setts and in a junction of streets in setts: printed; at least 5,000 steps a second on one core
/// when timings are asserted.
#[test]
fn village_steps_a_second() {
    let road = RoadScene::made(crate::made::town());
    let m = crate::made::middle(crate::made::cell());
    let timed = std::env::var_os("M7_PERF_ASSERT").is_some();
    let n = if timed { 20_000 } else { 2_000 };
    for (name, at) in [("asphalt", [30.0, 280.0]), ("setts", [30.0, 160.0]), ("a junction in setts", [60.0, 160.0])] {
        let p = [m[0] + at[0], m[1] + at[1]];
        let mut sim = Sim::on(&road);
        sim.cars[0].car = Car::new(crate::road_eval::road_setup());
        sim.cars[0].car.set_terrain(sim.terrain.clone());
        let level = road.terrain.nearest_section(p[0], p[1]).map(|(ri, s, d, _)| road.terrain.design_y(ri, s, d)).expect("a street there");
        sim.teleport_level(0, p, 0.0, level);
        let input = RawInput { brake: 0.3, direct_pedals: true, direct_steer: true, ..Default::default() };
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            sim.tick(&input);
        }
        let rate = n as f64 / t0.elapsed().as_secs_f64();
        println!("{name}: {rate:.0} steps/s, {} obstacles in the town", sim.layout.obstacles.len());
        // (A timing: asserted only with M7_PERF_ASSERT set, on an idle machine.)
        assert!(!timed || rate >= 5000.0, "{name}: only {rate:.0} steps/s");
    }
}

/// Every street near a place of a folder of bricks, end to end in both directions: the drives, in
/// the brick that holds the place, whose path comes within `VILLAGE_RADIUS` metres (default 800) of
/// it. `M7_WORLD`: the folder; `VILLAGE_NEAR`: the place's name, as the bricks have it.
#[test]
#[ignore = "needs a folder of bricks in $M7_WORLD and a place of it in $VILLAGE_NEAR; minutes"]
fn village_near_a_place_every_street_both_ways() {
    use crate::world_bricks::Bricks;
    let root = crate::world_store::folder().expect("a folder of bricks (M7_WORLD)");
    let name = std::env::var("VILLAGE_NEAR").expect("a place's name (VILLAGE_NEAR)");
    let radius: f64 = std::env::var("VILLAGE_RADIUS").map_or(800.0, |v| v.parse().expect("VILLAGE_RADIUS: metres"));
    let place = crate::scene::listed(&root).unwrap_or_default().into_iter().find(|p| p.name == name);
    let place = place.unwrap_or_else(|| panic!("no place {name:?} in {}", root.display()));
    let regions = Bricks::regions_uncached(&root).unwrap();
    let b = regions.iter().find(|b| b.brick_cells().contains(&place.brick.id())).expect("the place's brick");
    let full = b.full(place.brick).unwrap();
    let road = Arc::new(RoadScene {
        scene: full.scene.clone(),
        terrain: Arc::new(m7_scene::SceneTerrain::new(&full.scene)),
        parked: full.parked.clone(),
    });
    let c = b.frame.local_of(m7_scene::s2cell::xyz_of_latlon(place.at[0], place.at[1]));
    let near = |p: &Path| p.pts.iter().any(|q| (q[0] - c[0]).hypot(q[1] - c[1]) < radius);
    let place = |p: [f64; 2]| {
        let [lat, lon] = m7_scene::s2cell::latlon_of_xyz(b.frame.xyz(p[0], p[1]));
        format!("{lat:.6}, {lon:.6}")
    };
    let runs = run_all(&road, &near, &place);
    assert!(!runs.is_empty(), "no streets within {radius} m of {name}");
    report(&runs);
}
