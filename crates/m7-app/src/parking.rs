//! Parked vehicles in the real-road scenes: the period city cars, vans, saloons,
//! hatchbacks and sports saloons of `vehicles` left at the kerb in the villages and towns, on a few squares and quays, and one at a
//! time in lay-bys along the open road; and a few hatchback 4x4s at the kerb of village
//! streets.
//!
//! Placement is a pure function of the baked scene (no scene format change, no rebake):
//! `place` walks every street and the main road's town stretches (between a place's town
//! signs) kerbside, each side on its own, with steps drawn from a hash of the scene's name
//! and the position (so the same scene always gets the same vehicles, whatever the order
//! chunks are built in); it tries the paved ground cover (`Cover::Paved`: squares, quays,
//! car parks) along building and wall edges; and it leaves single vehicles in lay-bys of
//! the open main road. Every candidate must pass the same checks (`Ctx::fits`): clear of
//! every driven lane and of every other road's formation, of junctions, bridges, tunnels,
//! rail bridges, level crossings, side-road mouths, walls, buildings, trees, posts and the
//! vehicles already placed, on ground no steeper than `MAX_GRADE`, with enough carriageway
//! left beside it.
//!
//! The result is computed once per scene (`for_road`, cached). The chunk builder draws the
//! vehicles whose centre lies in its chunk (`draw`: merged into the chunk's vehicle body and
//! glass meshes, or as two boxes each on `low`), and `Layout::road_scene` adds their
//! colliders (`vehicles::obstacle`) to the scene's obstacle set with the rest of its
//! static obstacles.

use crate::road_view::{hash, Tiles};
use crate::scene::RoadScene;
use crate::vehicles::{self, VehicleKind, PALETTE};
use bevy::prelude::*;
use m7_scene::format::{prop, roof, Cover, RoadKind};
use m7_scene::terrain::{shoulder, Surface};
use m7_scene::bake::feature_file::{self, ParkingRows};
use m7_scene::{Scene, SceneTerrain};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::{Arc, Mutex};

/// Mesh layer of the vehicles' painted bodies (its own draw group and material).
pub(crate) const LAYER_VEHICLES: u8 = 15;
/// Mesh layer of the vehicles' glass.
pub(crate) const LAYER_VEHICLE_GLASS: u8 = 16;

/// How often each kind is tried first (shares of a draw in 0..1, in this order). A long
/// kind fits fewer spots than a short one and gives way to the next shorter in its
/// `fallbacks`, so the tries lean to the long kinds; what ends up parked is about 35 %
/// city cars, 20 % saloons, 20 % hatchbacks, 10 % sports saloons and 15 % vans.
const KIND_TRY: [(VehicleKind, f64); 5] = [
    (VehicleKind::Van, 0.24),
    (VehicleKind::Saloon, 0.26),
    (VehicleKind::SportSaloon, 0.17),
    (VehicleKind::Hatchback, 0.21),
    (VehicleKind::CityCar, 0.12),
];

/// The kinds tried in turn where `kind` was drawn: itself, then shorter ones.
fn fallbacks(kind: VehicleKind) -> &'static [VehicleKind] {
    match kind {
        VehicleKind::Van => &[VehicleKind::Van, VehicleKind::CityCar],
        VehicleKind::Saloon => &[
            VehicleKind::Saloon,
            VehicleKind::Hatchback,
            VehicleKind::CityCar,
        ],
        VehicleKind::SportSaloon => &[
            VehicleKind::SportSaloon,
            VehicleKind::Hatchback,
            VehicleKind::CityCar,
        ],
        VehicleKind::Hatchback => &[VehicleKind::Hatchback, VehicleKind::CityCar],
        VehicleKind::Hatchback4x4 => &[VehicleKind::Hatchback4x4],
        VehicleKind::CupHatchback => &[VehicleKind::CupHatchback],
        VehicleKind::CityCar => &[VehicleKind::CityCar],
    }
}

/// Length of the shortest kind (the city car) [m]: kerbside slots are given by where a
/// city car's centre would be; a longer vehicle keeps its rear end there and reaches on.
const SHORTEST: f64 = 2.97;
/// The parking rows of a scene (marked rows: vehicles along the centreline nose to tail,
/// step 3b of `place`; nose-in rows: square to the line of their centres, step 3c): the
/// ones its baker wrote beside the scene file (`m7_scene::bake::feature_file::sidecar`,
/// registered by `for_road`), else those of the scene's feature file built into `m7-scene`
/// (`crates/m7-scene/features/<scene>.ron`). Tusa - Cefalu's: the land side of the seafront
/// street east of the station at Castel di Tusa, and the foot of the retaining wall of the
/// station forecourt.
fn rows(scene: &Scene) -> ParkingRows {
    if let Some((_, r)) = ROWS.lock().unwrap().iter().find(|(n, _)| *n == scene.name) {
        return r.clone();
    }
    feature_file::built_in_parking(&scene.name)
}
/// The parking rows read from beside the scene files, by scene name.
static ROWS: Mutex<Vec<(String, ParkingRows)>> = Mutex::new(Vec::new());
/// `fits`' host for a vehicle in a marked parking row (not a road index).
const ROW: usize = usize::MAX - 1;
/// Most hatchback 4x4s added to a scene (step 5 of `place`).
const FOUR_BY_FOUR_MOST: usize = 6;
/// Nearest two of those 4x4s stand to each other [m].
const FOUR_BY_FOUR_APART: f64 = 150.0;
/// Most vehicles on squares and quays within 300 m of each other.
const SQUARE_MAX: usize = 4;
/// Steepest ground a vehicle is left on (grade along and across combined).
pub const MAX_GRADE: f64 = 0.12;
/// Most a vehicle's body pitches or rolls against the carriageway beside it (on a square:
/// against the level) [rad]: no car leaning off a grass verge or with two wheels up a kerb.
pub const MAX_TILT: f64 = 5.0 * PI / 180.0;
/// Nearest a vehicle's footprint comes to a junction node [m].
pub const JUNCTION_CLEAR: f64 = 12.0;
/// Carriageway left clear beside a vehicle on a one-way / two-way road [m].
pub const CLEAR_ONEWAY: f64 = 3.0;
pub const CLEAR_TWOWAY: f64 = 5.0;
/// Gap between a vehicle's side and the formation edge (kerb, verge edge) [m].
pub const KERB_GAP: f64 = 0.3;
/// Half width of the band a car driving a street occupies beyond its path, with margin
/// (the roadster's half width 0.85 m and 0.4 m to spare) [m].
const STREET_BODY: f64 = 1.25;

/// Where a vehicle was left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Area {
    /// At the kerb of a village street.
    Street,
    /// At the kerb of the main road through a town.
    TownRoad,
    /// On a square, quay or car park (paved ground cover), along a wall.
    Square,
    /// Alone in a lay-by of the open road.
    LayBy,
}

/// A parked vehicle.
#[derive(Clone, Copy, Debug)]
pub struct Parked {
    pub kind: VehicleKind,
    pub colour: usize,
    /// Footprint centre [x, z] and nose heading (radians about Y, 0 = +X).
    pub c: [f64; 2],
    pub yaw: f64,
    /// World position of the vehicle's local origin (on the plane of its four wheel
    /// contacts) and its rotation (local X forward, Y up, Z right).
    pub pos: [f64; 3],
    pub rot: Quat,
    pub area: Area,
    /// The road it stands beside (`usize::MAX` on a square).
    pub road: usize,
}

impl Parked {
    /// Footprint corners [x, z] (front left, front right, rear right, rear left), grown
    /// by `m` [m].
    pub fn corners(&self, m: f64) -> [[f64; 2]; 4] {
        footprint(self.kind, self.c, self.yaw, m)
    }
}

fn footprint(kind: VehicleKind, c: [f64; 2], yaw: f64, m: f64) -> [[f64; 2]; 4] {
    let d = kind.dims();
    let (hl, hw) = (0.5 * d.x as f64 + m, 0.5 * d.z as f64 + m);
    let (f, r) = ([yaw.cos(), -yaw.sin()], [yaw.sin(), yaw.cos()]);
    let p = |a: f64, b: f64| [c[0] + a * f[0] + b * r[0], c[1] + a * f[1] + b * r[1]];
    [p(hl, -hw), p(hl, hw), p(-hl, hw), p(-hl, -hw)]
}

/// Points over a footprint (corners, edges and inside, about every 0.7 m), grown by `m`.
fn footprint_points(kind: VehicleKind, c: [f64; 2], yaw: f64, m: f64) -> Vec<[f64; 2]> {
    let d = kind.dims();
    let (hl, hw) = (0.5 * d.x as f64 + m, 0.5 * d.z as f64 + m);
    let (f, r) = ([yaw.cos(), -yaw.sin()], [yaw.sin(), yaw.cos()]);
    let nl = ((2.0 * hl) / 0.7).ceil() as usize;
    let mut out = Vec::new();
    for i in 0..=nl {
        let a = -hl + 2.0 * hl * i as f64 / nl as f64;
        for b in [-hw, -0.5 * hw, 0.0, 0.5 * hw, hw] {
            out.push([c[0] + a * f[0] + b * r[0], c[1] + a * f[1] + b * r[1]]);
        }
    }
    out
}

/// Whether two rectangles (corner lists) overlap (separating axes).
pub fn rects_overlap(a: &[[f64; 2]; 4], b: &[[f64; 2]; 4]) -> bool {
    for poly in [a, b] {
        for i in 0..4 {
            let (p, q) = (poly[i], poly[(i + 1) % 4]);
            let n = [q[1] - p[1], p[0] - q[0]];
            let proj = |r: &[[f64; 2]; 4]| {
                r.iter()
                    .map(|v| v[0] * n[0] + v[1] * n[1])
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                        (lo.min(x), hi.max(x))
                    })
            };
            let (a0, a1) = proj(a);
            let (b0, b1) = proj(b);
            if a1 < b0 || b1 < a0 {
                return false;
            }
        }
    }
    true
}

/// Whether point `p` lies inside the rectangle `r` (corners in order).
pub fn in_rect(r: &[[f64; 2]; 4], p: [f64; 2]) -> bool {
    let mut sign = 0.0;
    for i in 0..4 {
        let (a, b) = (r[i], r[(i + 1) % 4]);
        let c = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        if sign == 0.0 {
            sign = c.signum();
        } else if c * sign < 0.0 {
            return false;
        }
    }
    true
}

fn seg_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
    let u = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
    (p[0] - a[0] - u * d[0]).hypot(p[1] - a[1] - u * d[1])
}

fn poly_dist(p: [f64; 2], pts: &[[f64; 2]]) -> f64 {
    if pts.len() == 1 {
        return (p[0] - pts[0][0]).hypot(p[1] - pts[0][1]);
    }
    pts.windows(2)
        .map(|w| seg_dist(p, w[0], w[1]))
        .fold(f64::INFINITY, f64::min)
}

fn inside_poly(pts: &[[f64; 2]], p: [f64; 2]) -> bool {
    let n = pts.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            inside = !inside;
        }
    }
    inside
}

/// Deterministic numbers for a position: a hash of the scene's seed, a stream tag and the
/// position on a 0.25 m grid.
#[derive(Clone, Copy)]
struct Rng {
    seed: i64,
}

impl Rng {
    fn at(&self, tag: i64, x: f64, z: f64) -> impl FnMut() -> f64 {
        let (qx, qz) = ((x * 4.0).round() as i64, (z * 4.0).round() as i64);
        let mut k = 0i64;
        let seed = self.seed;
        move || {
            k += 1;
            hash(
                seed ^ tag.wrapping_mul(0x632B_E59B_D9B4_E019) ^ qx.wrapping_mul(31),
                qz.wrapping_mul(0x1000_0001) ^ k.wrapping_mul(0x9E37),
            ) as f64
        }
    }
}

/// A blocker for the footprint test: a segment (a == b for a point) of radius `r`.
#[derive(Clone, Copy)]
struct Blocker {
    a: [f64; 2],
    b: [f64; 2],
    r: f64,
}

const CELL: f64 = 8.0;

fn cell(x: f64, z: f64) -> (i32, i32) {
    ((x / CELL).floor() as i32, (z / CELL).floor() as i32)
}

struct Ctx<'a> {
    scene: &'a Scene,
    t: &'a SceneTerrain,
    rng: Rng,
    blockers: HashMap<(i32, i32), Vec<Blocker>>,
    /// Buildings (index) by cell, for the inside test.
    buildings: HashMap<(i32, i32), Vec<usize>>,
    junctions: Vec<[f64; 2]>,
    placed: Vec<Parked>,
    placed_cells: HashMap<(i32, i32), Vec<usize>>,
}

impl<'a> Ctx<'a> {
    fn new(scene: &'a Scene, t: &'a SceneTerrain) -> Ctx<'a> {
        let mut seed: i64 = 0x7A11_5EED;
        for b in scene.name.bytes() {
            seed = seed.wrapping_mul(1_000_003) ^ b as i64;
        }
        let mut cx = Ctx {
            scene,
            t,
            rng: Rng { seed },
            blockers: HashMap::new(),
            buildings: HashMap::new(),
            junctions: Vec::new(),
            placed: Vec::new(),
            placed_cells: HashMap::new(),
        };
        let add = |cx: &mut Ctx, a: [f64; 2], b: [f64; 2], r: f64| {
            let (c0, c1) = (
                cell(a[0].min(b[0]) - r, a[1].min(b[1]) - r),
                cell(a[0].max(b[0]) + r, a[1].max(b[1]) + r),
            );
            for i in c0.0..=c1.0 {
                for k in c0.1..=c1.1 {
                    cx.blockers
                        .entry((i, k))
                        .or_default()
                        .push(Blocker { a, b, r });
                }
            }
        };
        // Walls of every kind (kerbed pavements and terraces too: drawn slabs and faces).
        for w in &scene.walls {
            for p in w.pts.windows(2) {
                add(&mut cx, p[0], p[1], 0.5 * w.thick);
            }
        }
        for (k, bd) in scene.buildings.iter().enumerate() {
            if bd.roof == roof::SHELTER {
                for p in m7_scene::bake::features::shelter_posts(bd) {
                    add(&mut cx, p, p, 0.2);
                }
            }
            let n = bd.pts.len();
            for i in 0..n {
                add(&mut cx, bd.pts[i], bd.pts[(i + 1) % n], 0.15);
            }
            let bb = crate::road_view::bbox2(bd.pts.iter().copied());
            let (c0, c1) = (cell(bb[0], bb[2]), cell(bb[1], bb[3]));
            for i in c0.0..=c1.0 {
                for kk in c0.1..=c1.1 {
                    cx.buildings.entry((i, kk)).or_default().push(k);
                }
            }
        }
        for line in scene.rails.iter().chain(scene.barriers.iter()) {
            for w in line.pts.windows(2) {
                add(&mut cx, [w[0][0], w[0][2]], [w[1][0], w[1][2]], 0.4);
            }
        }
        // Trees (crowns of bushes and reeds reach the body; trunks of the rest).
        for tr in &scene.trees {
            let p = [tr.p[0] as f64, tr.p[2] as f64];
            let r = match tr.kind {
                3 | 5 => 1.2,
                _ => 0.8,
            };
            add(&mut cx, p, p, r);
        }
        // Signs, milestones, boats.
        for pr in &scene.props {
            let p = [pr.p[0], pr.p[2]];
            add(&mut cx, p, p, if pr.kind == prop::BOAT { 3.5 } else { 0.5 });
        }
        cx.junctions = junction_nodes(scene, t);
        cx
    }

    fn rng(&self, tag: i64, x: f64, z: f64) -> impl FnMut() -> f64 {
        self.rng.at(tag, x, z)
    }

    /// Whether a vehicle of `kind` at `c` heading `yaw` may stand there; its pose if so.
    /// `host`: the road it parks beside (its own lanes are checked by the caller); on a
    /// square (None) it keeps clear of every road.
    fn fits(
        &self,
        kind: VehicleKind,
        c: [f64; 2],
        yaw: f64,
        host: Option<usize>,
    ) -> Option<([f64; 3], Quat)> {
        let t = self.t;
        let d = kind.dims();
        let half_len = 0.5 * d.x as f64;
        // Junctions.
        if self
            .junctions
            .iter()
            .any(|j| (j[0] - c[0]).hypot(j[1] - c[1]) < JUNCTION_CLEAR + half_len)
        {
            return None;
        }
        // Railway bridges, viaducts, portals, the railway, level crossings, minor roads
        // (field and house entrances).
        for sc in &self.scene.scenery {
            let pts: Vec<[f64; 2]> = sc.pts.iter().map(|p| [p[0], p[2]]).collect();
            if !pts.is_empty() && poly_dist(c, &pts) < sc.half + 6.0 {
                return None;
            }
        }
        for l in &self.scene.railway {
            let pts: Vec<[f64; 2]> = l.pts.iter().map(|p| [p[0], p[2]]).collect();
            let bb = crate::road_view::bbox2(pts.iter().copied());
            if c[0] > bb[0] - 10.0
                && c[0] < bb[1] + 10.0
                && c[1] > bb[2] - 10.0
                && c[1] < bb[3] + 10.0
                && poly_dist(c, &pts) < 7.0
            {
                return None;
            }
        }
        for x in t.crossings() {
            if c[0] > x.bb[0] - 15.0
                && c[0] < x.bb[1] + 15.0
                && c[1] > x.bb[2] - 15.0
                && c[1] < x.bb[3] + 15.0
            {
                return None;
            }
        }
        for l in &self.scene.minor {
            let pts: Vec<[f64; 2]> = l.pts.iter().map(|p| [p[0], p[2]]).collect();
            if pts.is_empty() {
                continue;
            }
            let bb = crate::road_view::bbox2(pts.iter().copied());
            if c[0] < bb[0] - 12.0
                || c[0] > bb[1] + 12.0
                || c[1] < bb[2] - 12.0
                || c[1] > bb[3] + 12.0
            {
                continue;
            }
            let ends = [pts[0], pts[pts.len() - 1]];
            if poly_dist(c, &pts) < 4.0
                || ends.iter().any(|e| (e[0] - c[0]).hypot(e[1] - c[1]) < 10.0)
            {
                return None;
            }
        }
        // Footprint: no structure level (deck, tunnel floor) under it, not on another road
        // (nor near one, from a square), the ground cover paved on a square.
        let pts = footprint_points(kind, c, yaw, 0.0);
        for p in &pts {
            if t.level_at(p[0], p[1]).is_some() {
                return None;
            }
            for h in t.hits(p[0], p[1]).into_iter().flatten() {
                if h.beyond > 0.5 {
                    continue;
                }
                let reach = h.lat.formation(h.d);
                match host {
                    Some(r) if r == h.road => {
                        // Beside its own road: never past the formation.
                        if h.d.abs() > reach + 0.05 {
                            return None;
                        }
                    }
                    // A marked row beside a street: clear of the carriageway only.
                    Some(ROW) => {
                        if h.d.abs() < reach {
                            return None;
                        }
                    }
                    Some(_) => {
                        if h.d.abs() < reach + 1.0 {
                            return None;
                        }
                    }
                    None => {
                        if h.d.abs() < reach + 4.0 {
                            return None;
                        }
                    }
                }
            }
            // (a row on paved ground: the paving of a square counts, whatever the
            // orthophoto's colour under it)
            if host.is_none_or(|h| h == ROW)
                && t.cover_at(p[0], p[1]) != Cover::Paved
                && !(host == Some(ROW) && matches!(t.surface(p[0], p[1]).0, Surface::Asphalt | Surface::Stone | Surface::Paint))
            {
                return None;
            }
        }
        // Walls, buildings, trees, posts (0.25 m clear of the footprint).
        let near = cell(c[0], c[1]);
        let mut seen: Vec<*const Blocker> = Vec::new();
        for i in near.0 - 1..=near.0 + 1 {
            for k in near.1 - 1..=near.1 + 1 {
                let Some(v) = self.blockers.get(&(i, k)) else {
                    continue;
                };
                for b in v {
                    let key = b as *const Blocker;
                    if seen.contains(&key) {
                        continue;
                    }
                    seen.push(key);
                    if self.blocks(b, c, yaw, kind) {
                        return None;
                    }
                }
                if let Some(bs) = self.buildings.get(&(i, k)) {
                    if bs
                        .iter()
                        .any(|&bi| inside_poly(&self.scene.buildings[bi].pts, c))
                    {
                        return None;
                    }
                }
            }
        }
        // Other vehicles (0.5 m between them).
        let grown = footprint(kind, c, yaw, 0.25);
        for i in near.0 - 1..=near.0 + 1 {
            for k in near.1 - 1..=near.1 + 1 {
                if let Some(v) = self.placed_cells.get(&(i, k)) {
                    if v.iter()
                        .any(|&j| rects_overlap(&grown, &self.placed[j].corners(0.25)))
                    {
                        return None;
                    }
                }
            }
        }
        // Ground: the four wheel contacts, the plane through them, the grade, the ground
        // under the body.
        let pose = wheel_pose(t, kind, c, yaw)?;
        let (grade, cross) = pose.2;
        if grade.hypot(cross) > MAX_GRADE {
            return None;
        }
        // (body square to the carriageway it stands beside)
        let (pitch, roll) =
            tilt_against((grade, cross), carriageway_grades(t, kind, c, yaw, host.filter(|h| *h != ROW))?);
        if pitch.abs() > MAX_TILT || roll.abs() > MAX_TILT {
            return None;
        }
        if pose.3 < crate::road_view::water_level(t, c[0], c[1]) + 0.4 {
            return None;
        }
        let plane = pose.4;
        // (all four wheels on the ground: a long wheelbase over a dip or a crown rocks;
        // each wheel where the tilted body puts it, as it is drawn: up to about a
        // centimetre in from its flat position on the steepest slope allowed, enough to
        // cross a kerb's edge. 0.025 m: a chosen margin, an estimate, under the 3 cm the
        // parked-vehicles test allows)
        let (xf, xr, track) = kind.axles();
        let origin = Vec3::new(pose.0[0] as f32, pose.0[1] as f32, pose.0[2] as f32);
        for (a, b) in [
            (xf, -0.5 * track),
            (xf, 0.5 * track),
            (xr, -0.5 * track),
            (xr, 0.5 * track),
        ] {
            let w = pose.1 * Vec3::new(a, 0.0, b) + origin;
            if (t.height_at(w.x as f64, w.z as f64) - w.y as f64).abs() > 0.025 {
                return None;
            }
        }
        for p in &pts {
            let g = t.height_at(p[0], p[1]);
            let y = plane(p[0], p[1]);
            // (no bump under the body, no drop under a corner)
            if g - y > 0.14 || y - g > 0.35 {
                return None;
            }
        }
        Some((pose.0, pose.1))
    }

    /// Whether blocker `b` comes within its radius of the footprint rectangle `fp`.
    fn blocks(&self, b: &Blocker, c: [f64; 2], yaw: f64, kind: VehicleKind) -> bool {
        let len = (b.b[0] - b.a[0]).hypot(b.b[1] - b.a[1]);
        let n = (len / 0.2).ceil().max(1.0) as usize;
        let d = kind.dims();
        let reach = 0.5 * (d.x as f64).hypot(d.z as f64) + 0.25 + b.r;
        if seg_dist(c, b.a, b.b) > reach {
            return false;
        }
        let grown = footprint(kind, c, yaw, 0.25 + b.r);
        (0..=n).any(|i| {
            let u = i as f64 / n as f64;
            in_rect(
                &grown,
                [
                    b.a[0] + u * (b.b[0] - b.a[0]),
                    b.a[1] + u * (b.b[1] - b.a[1]),
                ],
            )
        })
    }

    fn push(&mut self, p: Parked) {
        let k = cell(p.c[0], p.c[1]);
        self.placed_cells
            .entry(k)
            .or_default()
            .push(self.placed.len());
        self.placed.push(p);
    }

    /// The kind first tried and the colour of a vehicle from a random stream (`KIND_TRY`;
    /// the city car and the van in the classic colours, the later cars in any).
    fn pick(r: &mut impl FnMut() -> f64) -> (VehicleKind, usize) {
        let u = r();
        let mut acc = 0.0;
        let kind = KIND_TRY
            .iter()
            .find(|(_, share)| {
                acc += share;
                u < acc
            })
            .map_or(VehicleKind::CityCar, |k| k.0);
        let n = match kind {
            VehicleKind::CityCar | VehicleKind::Van => vehicles::CLASSIC_COLOURS,
            _ => PALETTE.len(),
        };
        (kind, ((r() * n as f64) as usize).min(n - 1))
    }

    /// Try to park beside road `ri` on `side` (+1 right of increasing s, -1 left) where a
    /// city car's footprint centre would be at station `s` (a longer vehicle reaching on
    /// from the same rear end). Returns the vehicle's length when parked.
    fn try_kerb(
        &mut self,
        ri: usize,
        s: f64,
        side: f64,
        area: Area,
        r: &mut impl FnMut() -> f64,
    ) -> Option<f64> {
        let (kind0, colour) = Self::pick(r);
        self.try_kerb_as(ri, s, side, area, fallbacks(kind0), colour, r)
    }

    /// `try_kerb` for a vehicle of the first of `kinds` that fits, in palette colour
    /// `colour`.
    #[allow(clippy::too_many_arguments)]
    fn try_kerb_as(
        &mut self,
        ri: usize,
        s: f64,
        side: f64,
        area: Area,
        kinds: &[VehicleKind],
        colour: usize,
        r: &mut impl FnMut() -> f64,
    ) -> Option<f64> {
        let s0 = s;
        let gap = KERB_GAP + (r() - 0.5) * 0.1;
        let flip = r();
        let jitter = (r() - 0.5) * 2.0 * 3f64.to_radians();
        for &kind in kinds {
            let d = kind.dims();
            let (len, w) = (d.x as f64, d.z as f64);
            let s = s0 + 0.5 * (len - SHORTEST);
            let Some((lo, hi)) = self.kerb_offset(ri, s, side, len, w, gap) else {
                continue;
            };
            // Offsets from the formation edge in towards the driven band (the kerb or
            // verge first; then in off a pavement or a grass verge onto the carriageway's
            // edge where it leaves room); every wheel on made ground (carriageway,
            // shoulder, pavement, paving) before any on grass or earth.
            let n = (((hi - lo) / 0.3).ceil() as usize).min(8);
            let offs: Vec<f64> = (0..=n)
                .map(|i| {
                    if n == 0 {
                        hi
                    } else {
                        hi - (hi - lo) * i as f64 / n as f64
                    }
                })
                .collect();
            let road = &self.scene.roads[ri];
            // Nose with the traffic on that side (right-hand traffic; a one-way street's
            // direction on both sides), now and then the other way.
            let with = if road.oneway { 1.0 } else { side };
            let against = if road.oneway { 0.1 } else { 0.15 };
            let (xf, xr, track) = kind.axles();
            for made_only in [true, false] {
                for &off in &offs {
                    let (c, h, _) = self.t.road_point(ri, s, side * off);
                    let yaw = if (with > 0.0) != (flip < against) {
                        h
                    } else {
                        h + PI
                    } + jitter;
                    let on_made = [
                        (xf, -0.5 * track),
                        (xf, 0.5 * track),
                        (xr, -0.5 * track),
                        (xr, 0.5 * track),
                    ]
                    .iter()
                    .all(|&(a, b)| {
                        let (a, b) = (a as f64, b as f64);
                        let p = [
                            c[0] + a * yaw.cos() + b * yaw.sin(),
                            c[1] - a * yaw.sin() + b * yaw.cos(),
                        ];
                        made_ground(self.t.surface(p[0], p[1]).0)
                    });
                    if on_made != made_only {
                        continue;
                    }
                    if let Some((pos, rot)) = self.fits(kind, c, yaw, Some(ri)) {
                        self.push(Parked {
                            kind,
                            colour,
                            c,
                            yaw,
                            pos,
                            rot,
                            area,
                            road: ri,
                        });
                        return Some(len);
                    }
                }
            }
        }
        None
    }

    /// Range (inner, outer) of lateral offsets (positive, on `side`) of a kerbside
    /// footprint centre of length `len` and width `w` at station `s` of road `ri`: outer
    /// `gap` off the formation edge, inner just clear of the driven band, both leaving
    /// enough carriageway clear over its length.
    fn kerb_offset(
        &self,
        ri: usize,
        s: f64,
        side: f64,
        len: f64,
        w: f64,
        gap: f64,
    ) -> Option<(f64, f64)> {
        let t = self.t;
        let ss = t.samples(ri);
        let road = &self.scene.roads[ri];
        let street = road.kind == RoadKind::Street;
        let total_len = t.road_length(ri);
        if s - 0.5 * len < 8.0 || s + 0.5 * len > total_len - 8.0 {
            return None;
        }
        let k = if side > 0.0 { 1 } else { 0 };
        let mut outer = f64::INFINITY;
        let mut need = f64::NEG_INFINITY;
        let mut steps = Vec::new();
        let n = (len.ceil() as usize).max(2);
        for i in 0..=n {
            steps.push(s - 0.5 * len - 0.5 + (len + 1.0) * i as f64 / n as f64);
        }
        for &sv in &steps {
            let q = &ss[(sv.round().max(0.0) as usize).min(ss.len() - 1)];
            if q.flags & m7_scene::format::flags::CLOSED != 0 {
                return None;
            }
            if t.gaps(ri)
                .iter()
                .any(|g| sv > g.s[0] - 15.0 && sv < g.s[1] + 15.0)
            {
                return None;
            }
            let hw = q.hw[k];
            outer = outer.min(hw + q.verge.max(q.kerb[k]) - gap);
            // The driven band on this side (distance from the centre line).
            let lane_edge = if street {
                let total = q.hw[0] + q.hw[1];
                let mid = 0.5 * (q.hw[1] - q.hw[0]) * side;
                let lane = if total < 5.2 {
                    0.0
                } else {
                    (0.25 * total).min(1.3)
                };
                mid + lane + STREET_BODY
            } else {
                hw - shoulder(hw) + 0.15
            };
            need = need.max(lane_edge);
            // Carriageway left clear beside the vehicle (its inner side at `off - w / 2`
            // clear of the centre line): the whole carriageway at least, and the inner
            // side far enough out.
            let min_clear = if road.oneway {
                CLEAR_ONEWAY
            } else {
                CLEAR_TWOWAY
            };
            if q.hw[1 - k] + hw < min_clear {
                return None;
            }
            need = need.max(min_clear - q.hw[1 - k]);
        }
        // (bends: none in a street's tight bend, where the driver swings wide)
        let h0 = t.road_point(ri, s - 0.5 * len - 6.0, 0.0).1;
        let h1 = t.road_point(ri, s + 0.5 * len + 6.0, 0.0).1;
        let turn = ((h1 - h0 + PI).rem_euclid(2.0 * PI) - PI).abs();
        if turn > if street { 0.2 } else { 0.3 } {
            return None;
        }
        (outer - w >= need).then_some((need + 0.5 * w, outer - 0.5 * w))
    }
}

/// The four wheel contacts of a vehicle at `c` heading `yaw`: (origin on the wheel plane,
/// rotation, (grade along, grade across), lowest contact height, the plane's height at
/// (x, z)).
#[allow(clippy::type_complexity)]
fn wheel_pose(
    t: &SceneTerrain,
    kind: VehicleKind,
    c: [f64; 2],
    yaw: f64,
) -> Option<([f64; 3], Quat, (f64, f64), f64, impl Fn(f64, f64) -> f64)> {
    let (xf, xr, track) = kind.axles();
    let (xf, xr, ht) = (xf as f64, xr as f64, 0.5 * track as f64);
    let (f, r) = ([yaw.cos(), -yaw.sin()], [yaw.sin(), yaw.cos()]);
    let at = |a: f64, b: f64| [c[0] + a * f[0] + b * r[0], c[1] + a * f[1] + b * r[1]];
    let h = |p: [f64; 2]| t.height_at(p[0], p[1]);
    let (fl, fr, rl, rr) = (h(at(xf, -ht)), h(at(xf, ht)), h(at(xr, -ht)), h(at(xr, ht)));
    if ![fl, fr, rl, rr].iter().all(|v| v.is_finite()) {
        return None;
    }
    let grade = (0.5 * (fl + fr) - 0.5 * (rl + rr)) / (xf - xr);
    let cross = (0.5 * (fr + rr) - 0.5 * (fl + rl)) / (2.0 * ht);
    // Plane through the contacts (least squares: the mean height at the axles' middle,
    // the two grades), evaluated at the footprint's centre (the local origin).
    let mid = 0.5 * (xf + xr);
    let y_mid = 0.25 * (fl + fr + rl + rr);
    let y0 = y_mid - grade * mid;
    let fwd = Vec3::new(f[0] as f32, grade as f32, f[1] as f32).normalize();
    let right = Vec3::new(r[0] as f32, cross as f32, r[1] as f32).normalize();
    let up = right.cross(fwd).normalize();
    let right = fwd.cross(up).normalize();
    let rot = Quat::from_mat3(&Mat3::from_cols(fwd, up, right));
    let lowest = fl.min(fr).min(rl).min(rr);
    let plane = move |x: f64, z: f64| {
        let (dx, dz) = (x - c[0], z - c[1]);
        y0 + grade * (dx * f[0] + dz * f[1]) + cross * (dx * r[0] + dz * r[1])
    };
    Some(([c[0], y0, c[1]], rot, (grade, cross), lowest, plane))
}

/// Made ground for a parked wheel: carriageway, shoulder strip, kerb, pavement, paving (not
/// grass, earth, sand, rock).
fn made_ground(s: Surface) -> bool {
    !matches!(s, Surface::Ground(c) if c != Cover::Paved)
}

/// Grade along and across (rise per metre) of the carriageway beside a vehicle at `c`
/// heading `yaw` parked by road `host`: the plane of the same four wheel contacts moved
/// half way in towards the centre line (onto that side's lane); level on a square (None).
fn carriageway_grades(
    t: &SceneTerrain,
    kind: VehicleKind,
    c: [f64; 2],
    yaw: f64,
    host: Option<usize>,
) -> Option<(f64, f64)> {
    let Some(ri) = host else {
        return Some((0.0, 0.0));
    };
    let (s, d, _) = t.nearest_on(ri, c[0], c[1])?;
    let (q, _, _) = t.road_point(ri, s, 0.5 * d);
    wheel_pose(t, kind, q, yaw).map(|p| p.2)
}

/// Pitch and roll [rad] of a vehicle standing with grades (along, across) relative to the
/// carriageway beside it (`carriageway_grades`).
fn tilt_against(grades: (f64, f64), road: (f64, f64)) -> (f64, f64) {
    (
        grades.0.atan() - road.0.atan(),
        grades.1.atan() - road.1.atan(),
    )
}

/// A parked vehicle's pitch and roll [rad] relative to the carriageway beside it (level
/// ground on a square).
#[cfg(test)]
fn relative_tilt(t: &SceneTerrain, p: &Parked) -> Option<(f64, f64)> {
    let host = (p.road != usize::MAX).then_some(p.road);
    let own = wheel_pose(t, p.kind, p.c, p.yaw)?.2;
    Some(tilt_against(
        own,
        carriageway_grades(t, p.kind, p.c, p.yaw, host)?,
    ))
}

/// Junction nodes: the ends of every road that end on another road's formation.
fn junction_nodes(scene: &Scene, t: &SceneTerrain) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for ri in 0..t.road_count() {
        let ss = t.samples(ri);
        if ss.is_empty()
            || scene
                .roads
                .get(ri)
                .is_some_and(|r| r.kind == RoadKind::Main)
        {
            continue;
        }
        for q in [&ss[0], &ss[ss.len() - 1]] {
            let on_other =
                t.hits(q.p[0], q.p[1]).into_iter().flatten().any(|h| {
                    h.road != ri && h.beyond < 0.5 && h.d.abs() < h.lat.formation(h.d) + 2.0
                });
            if on_other {
                out.push(q.p);
            }
        }
    }
    out
}

/// Town stretches of the main road: per place with town signs, the station range between
/// its outermost signs.
fn town_ranges(scene: &Scene, t: &SceneTerrain) -> Vec<(usize, [f64; 2])> {
    let mut m: HashMap<usize, [f64; 2]> = HashMap::new();
    for p in scene
        .props
        .iter()
        .filter(|p| matches!(p.kind, prop::TOWN_IN | prop::TOWN_OUT) && p.value >= 0.0)
    {
        let Some((s, _, _)) = t.nearest_on(0, p.p[0], p.p[2]) else {
            continue;
        };
        let e = m
            .entry(p.value as usize)
            .or_insert([f64::INFINITY, f64::NEG_INFINITY]);
        e[0] = e[0].min(s);
        e[1] = e[1].max(s);
    }
    let mut v: Vec<(usize, [f64; 2])> = m.into_iter().filter(|(_, r)| r[1] - r[0] > 50.0).collect();
    v.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    v
}

/// How many vehicles a place gets on its main road and its streets: the chance per step
/// that a vehicle stands there (villages with streets and the big town the most).
fn density(scene: &Scene, place: usize) -> f64 {
    match scene.places.get(place).map(|p| p.kind.as_str()) {
        Some("town") => 0.5,
        Some("village") => 0.4,
        _ => 0.2,
    }
}

/// Every parked vehicle of a scene (deterministic).
pub fn place(scene: &Scene, t: &SceneTerrain) -> Vec<Parked> {
    let mut cx = Ctx::new(scene, t);
    let towns = town_ranges(scene, t);
    // A building within `r` of (x, z).
    let mut bcells: HashMap<(i32, i32), Vec<[f64; 2]>> = HashMap::new();
    for bd in &scene.buildings {
        if bd.pts.len() >= 3 && !matches!(bd.roof, roof::ROCK | roof::NONE) {
            let c = crate::structures_view::centre(&bd.pts);
            bcells.entry(cell(c[0], c[1])).or_default().push(c);
        }
    }
    let built_up = |c: [f64; 2], r: f64| {
        let k = cell(c[0], c[1]);
        let n = (r / CELL).ceil() as i32;
        let mut count = 0;
        for i in k.0 - n..=k.0 + n {
            for j in k.1 - n..=k.1 + n {
                if let Some(v) = bcells.get(&(i, j)) {
                    count += v
                        .iter()
                        .filter(|p| (p[0] - c[0]).hypot(p[1] - c[1]) < r)
                        .count();
                }
            }
        }
        count
    };

    // 1. Village streets, kerbside both sides.
    for (ri, road) in scene.roads.iter().enumerate() {
        if road.kind != RoadKind::Street {
            continue;
        }
        let len = t.road_length(ri);
        for side in [-1.0, 1.0] {
            let p0 = t.road_point(ri, 0.0, 0.0).0;
            let mut r = cx.rng(ri as i64 * 2 + (side > 0.0) as i64, p0[0], p0[1]);
            let mut s = 8.0 + r() * 12.0;
            while s < len - 8.0 {
                let p = t.road_point(ri, s, 0.0).0;
                let mut rr = cx.rng(1000 + (side > 0.0) as i64, p[0], p[1]);
                if rr() < 0.45 {
                    if let Some(l) = cx.try_kerb(ri, s + 1.6, side, Area::Street, &mut rr) {
                        s += l + 0.8 + rr() * 1.5;
                        continue;
                    }
                }
                s += 2.0 + rr() * 9.0;
            }
        }
    }
    // 2. The main road through the towns, kerbside where the shoulder and verge leave room.
    for &(place, range) in &towns {
        let dens = density(scene, place);
        for side in [-1.0, 1.0] {
            let mut s = range[0] + 10.0;
            while s < range[1] - 10.0 {
                let p = t.road_point(0, s, 0.0).0;
                let mut rr = cx.rng(2000 + (side > 0.0) as i64, p[0], p[1]);
                let pc = t.road_point(0, s, side * 8.0).0;
                if rr() < dens && built_up(pc, 35.0) >= 2 {
                    if let Some(l) = cx.try_kerb(0, s + 2.0, side, Area::TownRoad, &mut rr) {
                        s += l + 0.8 + rr() * 2.0;
                        continue;
                    }
                }
                s += 6.0 + rr() * 26.0;
            }
        }
    }
    // 3. Squares, quays and car parks: along a wall or a building on paved ground, a few.
    {
        let cg = &scene.cover;
        let mut cands: Vec<(f64, [f64; 2])> = Vec::new();
        for k in 0..cg.nz {
            for i in 0..cg.nx {
                if cg.class(i, k) != Some(Cover::Paved) {
                    continue;
                }
                let p = [
                    cg.x0 + (i as f64 + 0.5) * cg.cell,
                    cg.z0 + (k as f64 + 0.5) * cg.cell,
                ];
                let mut rr = cx.rng(3000, p[0], p[1]);
                let u = rr();
                if u < 0.05 && built_up(p, 60.0) >= 3 {
                    cands.push((u, p));
                }
            }
        }
        cands.sort_by(|a, b| a.0.total_cmp(&b.0));
        // (at most `SQUARE_MAX` within 300 m of each other: a few per square or quay)
        let mut done: Vec<[f64; 2]> = Vec::new();
        for (_, p) in cands {
            if done
                .iter()
                .filter(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 300.0)
                .count()
                >= SQUARE_MAX
            {
                continue;
            }
            // The nearest wall or building edge within 6 m: park along it.
            let mut best: Option<(f64, [f64; 2], [f64; 2], f64)> = None;
            let k = cell(p[0], p[1]);
            for i in k.0 - 1..=k.0 + 1 {
                for j in k.1 - 1..=k.1 + 1 {
                    for b in cx.blockers.get(&(i, j)).into_iter().flatten() {
                        let l = (b.b[0] - b.a[0]).hypot(b.b[1] - b.a[1]);
                        if l < 7.0 {
                            continue;
                        }
                        let dd = seg_dist(p, b.a, b.b);
                        if dd < 6.0 && best.is_none_or(|x| dd < x.0) {
                            best = Some((dd, b.a, b.b, b.r));
                        }
                    }
                }
            }
            let Some((_, a, b, br)) = best else { continue };
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let along = ((p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1]).clamp(3.0, l - 3.0);
            let foot = [a[0] + along * u[0], a[1] + along * u[1]];
            let mut nrm = [-u[1], u[0]];
            if (p[0] - foot[0]) * nrm[0] + (p[1] - foot[1]) * nrm[1] < 0.0 {
                nrm = [-nrm[0], -nrm[1]];
            }
            let mut rr = cx.rng(3100, p[0], p[1]);
            let (kind0, colour) = Ctx::pick(&mut rr);
            let flip = rr() < 0.5;
            let jitter = (rr() - 0.5) * 2.0 * 3f64.to_radians();
            for &kind in fallbacks(kind0) {
                let w = kind.dims().z as f64;
                let off = br + 0.55 + 0.5 * w;
                let c = [foot[0] + nrm[0] * off, foot[1] + nrm[1] * off];
                let yaw = -(u[1]).atan2(u[0]) + if flip { PI } else { 0.0 } + jitter;
                if let Some((pos, rot)) = cx.fits(kind, c, yaw, None) {
                    cx.push(Parked {
                        kind,
                        colour,
                        c,
                        yaw,
                        pos,
                        rot,
                        area: Area::Square,
                        road: usize::MAX,
                    });
                    done.push(p);
                    break;
                }
            }
        }
    }
    // 3b. Marked parking rows (`rows`): parallel, nose to tail, about three spots in four
    // taken.
    let rows = rows(scene);
    for row in &rows.parallel {
        let mut rr = cx.rng(3500, row[0][0], row[0][1]);
        for w in row.windows(2) {
            let (a, b) = (w[0], w[1]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let mut s = 0.5;
            while s < l - 2.0 {
                let (kind0, colour) = Ctx::pick(&mut rr);
                let empty = rr() < 0.25;
                let jitter = (rr() - 0.5) * 2.0 * 2f64.to_radians();
                let gap = 0.7 + rr() * 0.8;
                let mut step = SHORTEST + 2.0;
                for &kind in fallbacks(kind0) {
                    let len = kind.dims().x as f64;
                    if empty || s + len > l {
                        continue;
                    }
                    let c = [a[0] + (s + 0.5 * len) * u[0], a[1] + (s + 0.5 * len) * u[1]];
                    let yaw = -(u[1]).atan2(u[0]) + jitter;
                    if let Some((pos, rot)) = cx.fits(kind, c, yaw, Some(ROW)) {
                        cx.push(Parked {
                            kind,
                            colour,
                            c,
                            yaw,
                            pos,
                            rot,
                            area: Area::Square,
                            road: usize::MAX,
                        });
                        step = len + gap;
                        break;
                    }
                }
                s += step;
            }
        }
    }
    // 3c. Nose-in rows (`rows`): bays 2.5 m wide, square to the line.
    for row in &rows.nose_in {
        let mut rr = cx.rng(3600, row[0][0], row[0][1]);
        let mut carry = 1.25;
        for w in row.windows(2) {
            let (a, b) = (w[0], w[1]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let mut s = carry;
            while s < l {
                let (kind0, colour) = Ctx::pick(&mut rr);
                let empty = rr() < 0.25;
                let jitter = (rr() - 0.5) * 2.0 * 2f64.to_radians();
                let c = [a[0] + s * u[0], a[1] + s * u[1]];
                let yaw = -(u[1]).atan2(u[0]) + std::f64::consts::FRAC_PI_2 + jitter;
                if !empty {
                    for &kind in fallbacks(kind0) {
                        if kind.dims().x as f64 > 4.6 {
                            continue;
                        }
                        if let Some((pos, rot)) = cx.fits(kind, c, yaw, Some(ROW)) {
                            cx.push(Parked {
                                kind,
                                colour,
                                c,
                                yaw,
                                pos,
                                rot,
                                area: Area::Square,
                                road: usize::MAX,
                            });
                            break;
                        }
                    }
                }
                s += 2.5;
            }
            carry = s - l;
        }
    }
    // 4. Lay-bys of the open main road: single vehicles far apart where the shoulder and
    // verge leave room.
    {
        let len = t.road_length(0);
        let in_town = |s: f64| {
            towns
                .iter()
                .any(|(_, r)| s > r[0] - 150.0 && s < r[1] + 150.0)
        };
        let p0 = t.road_point(0, 0.0, 0.0).0;
        let mut r = cx.rng(4000, p0[0], p0[1]);
        let mut s = 100.0 + r() * 400.0;
        while s < len - 50.0 {
            let mut parked = false;
            if !in_town(s) {
                let p = t.road_point(0, s, 0.0).0;
                let mut rr = cx.rng(4100, p[0], p[1]);
                let side = if rr() < 0.5 { -1.0 } else { 1.0 };
                // (the first spot with room within 150 m)
                let mut sv = s;
                while sv < s + 150.0 && !parked {
                    if !in_town(sv) {
                        parked = cx.try_kerb(0, sv, side, Area::LayBy, &mut rr).is_some();
                    }
                    sv += 3.0;
                }
            }
            s += if parked { 600.0 } else { 150.0 } + r() * 700.0;
        }
    }
    // 5. A few hatchback 4x4s, the country's own car: added after everything else, each
    // with a random stream of its own, so no vehicle placed above moves or goes. In the
    // room the others left: at the kerb of the village streets, then of the main road
    // through the towns, `FOUR_BY_FOUR_APART` from each other.
    {
        let mut done: Vec<[f64; 2]> = Vec::new();
        let mut runs: Vec<(usize, [f64; 2], Area)> = Vec::new();
        for (ri, road) in scene.roads.iter().enumerate() {
            if road.kind == RoadKind::Street {
                runs.push((ri, [8.0, t.road_length(ri) - 8.0], Area::Street));
            }
        }
        for &(_, range) in &towns {
            runs.push((0, [range[0] + 10.0, range[1] - 10.0], Area::TownRoad));
        }
        for (ri, range, area) in runs {
            if done.len() >= FOUR_BY_FOUR_MOST {
                break;
            }
            if range[1] - range[0] < 14.0 {
                continue;
            }
            let p0 = t.road_point(ri, range[0], 0.0).0;
            let mut r = cx.rng(5000, p0[0], p0[1]);
            let first = if r() < 0.5 { -1.0 } else { 1.0 };
            let colour = ((r() * PALETTE.len() as f64) as usize).min(PALETTE.len() - 1);
            let mut s = range[0] + r() * 0.5 * (range[1] - range[0]);
            'run: while s < range[1] {
                let p = t.road_point(ri, s, 0.0).0;
                let near = |q: &[f64; 2]| (q[0] - p[0]).hypot(q[1] - p[1]) < FOUR_BY_FOUR_APART;
                if !done.iter().any(near) {
                    for side in [first, -first] {
                        let kinds = [VehicleKind::Hatchback4x4];
                        if cx
                            .try_kerb_as(ri, s, side, area, &kinds, colour, &mut r)
                            .is_some()
                        {
                            done.push(p);
                            break 'run;
                        }
                    }
                }
                s += 2.0;
            }
        }
    }
    cx.placed
}

/// The parked vehicles of a road scene (computed once per loaded scene: a scene read
/// again, `--watch-scene`, is placed again).
pub fn for_road(road: &RoadScene) -> Arc<Vec<Parked>> {
    // (keyed on the scene's physics surface: the `Weak` keeps its address from being
    // reused while the entry is there; entries of dropped scenes go)
    type Entry = (std::sync::Weak<m7_scene::SceneTerrain>, Arc<Vec<Parked>>);
    static CACHE: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
    let mine = |k: &std::sync::Weak<m7_scene::SceneTerrain>| std::ptr::eq(k.as_ptr(), Arc::as_ptr(&road.terrain));
    {
        let mut c = CACHE.lock().unwrap();
        c.retain(|(k, _)| k.strong_count() > 0);
        if let Some((_, v)) = c.iter().find(|(k, _)| mine(k)) {
            return v.clone();
        }
    }
    let t0 = bevy::platform::time::Instant::now();
    {
        // (the rows of the file beside the scene replace an earlier read's; with no such
        // file, `rows` falls back to the rows built into the binary)
        let mut rows = ROWS.lock().unwrap();
        rows.retain(|(n, _)| *n != road.scene.name);
        if let Some(r) = feature_file::read_sidecar(&road.path) {
            rows.push((road.scene.name.clone(), r));
        }
    }
    let v = Arc::new(place(&road.scene, &road.terrain));
    let counts: Vec<String> = summary(&road.scene, &road.terrain, &v)
        .iter()
        .map(|(p, a, n)| format!("{p} {a:?} {n}"))
        .collect();
    info!(
        "parked vehicles in {}: {} placed in {:.0} ms ({})",
        road.scene.name,
        v.len(),
        t0.elapsed().as_secs_f64() * 1e3,
        counts.join(", ")
    );
    let mut c = CACHE.lock().unwrap();
    if let Some((_, v)) = c.iter().find(|(k, _)| mine(k)) {
        return v.clone();
    }
    c.push((Arc::downgrade(&road.terrain), v.clone()));
    v
}

/// The vehicles' meshes in their local frames, per kind and colour (built once).
fn meshes() -> &'static Vec<vehicles::VehicleMesh> {
    static M: std::sync::OnceLock<Vec<vehicles::VehicleMesh>> = std::sync::OnceLock::new();
    M.get_or_init(|| {
        VehicleKind::ALL
            .iter()
            .flat_map(|&k| (0..PALETTE.len()).map(move |c| vehicles::build(k, c)))
            .collect()
    })
}

/// The built mesh of a vehicle of `kind` in palette colour `colour` (`meshes`).
pub(crate) fn mesh(kind: VehicleKind, colour: usize) -> &'static vehicles::VehicleMesh {
    let k = VehicleKind::ALL
        .iter()
        .position(|&k| k == kind)
        .unwrap_or(0);
    &meshes()[k * PALETTE.len() + colour % PALETTE.len()]
}

/// `src` turned by `rot` and moved to `pos`, appended to `dst`.
pub(crate) fn append(
    dst: &mut crate::meshes::MeshBuilder,
    src: &crate::meshes::MeshBuilder,
    pos: Vec3,
    rot: Quat,
) {
    dst.pos.extend(
        src.pos
            .iter()
            .map(|p| (rot * Vec3::from(*p) + pos).to_array()),
    );
    dst.nor
        .extend(src.nor.iter().map(|n| (rot * Vec3::from(*n)).to_array()));
    dst.col.extend(src.col.iter().copied());
}

/// Draw the parked vehicles standing in the chunk `tiles` keeps: their bodies and glass
/// merged into the chunk's two vehicle layers; on `low` (`road_view::low_geometry`) two
/// boxes each (body and cabin) in the buildings' layer instead (no draw call of their own).
pub(crate) fn draw(tiles: &mut Tiles, road: &RoadScene) {
    let list = for_road(road);
    let low = crate::road_view::low_geometry();
    for p in list.iter() {
        if !tiles.near(p.c[0], p.c[1], 0.0) {
            continue;
        }
        let pos = Vec3::new(p.pos[0] as f32, p.pos[1] as f32, p.pos[2] as f32);
        if low {
            let b = tiles.at(p.c[0], p.c[1], crate::scenery_view::LAYER_BUILDINGS);
            let boxes = vehicles::low_boxes(p.kind, p.colour);
            for (c, h, col) in boxes {
                b.colour = col;
                b.cuboid(pos + p.rot * c, h, p.rot);
            }
            continue;
        }
        let vm = mesh(p.kind, p.colour);
        append(
            tiles.at(p.c[0], p.c[1], LAYER_VEHICLES),
            &vm.body,
            pos,
            p.rot,
        );
        append(
            tiles.at(p.c[0], p.c[1], LAYER_VEHICLE_GLASS),
            &vm.glass,
            pos,
            p.rot,
        );
    }
}

/// Counts by area and named place (for logs and tests): on the main road the town whose
/// signs it stands between, elsewhere the nearest town, village or hamlet within 1.5 km.
pub fn summary(scene: &Scene, t: &SceneTerrain, list: &[Parked]) -> Vec<(String, Area, usize)> {
    let towns = town_ranges(scene, t);
    let mut m: std::collections::BTreeMap<(String, Area), usize> = Default::default();
    for p in list {
        let s0 = if p.road == 0 {
            t.nearest_on(0, p.c[0], p.c[1]).map(|o| o.0)
        } else {
            None
        };
        if let Some((pl, _)) = s0.and_then(|s| towns.iter().find(|(_, r)| s >= r[0] && s <= r[1])) {
            if let Some(name) = scene.places.get(*pl) {
                *m.entry((name.name.clone(), p.area)).or_default() += 1;
                continue;
            }
        }
        let place = scene
            .places
            .iter()
            .filter(|pl| matches!(pl.kind.as_str(), "town" | "village" | "hamlet"))
            .map(|pl| ((pl.p[0] - p.c[0]).hypot(pl.p[1] - p.c[1]), pl.name.clone()))
            .filter(|(d, _)| *d < 1500.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or("open road".to_string(), |x| x.1);
        *m.entry((place, p.area)).or_default() += 1;
    }
    m.into_iter().map(|((a, b), n)| (a, b, n)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Layout, ObstacleKind, Shape};
    use crate::scene::{self, SceneId};

    /// The whole scene: the count in range, and no parked vehicle on a driven lane (inside
    /// a road's edge lines; on a street, within the test driver's path and the car's half
    /// width), on another road's formation, on a bridge or in a tunnel, in a wall or a
    /// building, or overlapping another vehicle; every one standing on its wheels.
    #[test]
    fn parked_vehicles_clear_of_lanes_walls_and_each_other() {
        // (A regression band: 152 in the released pack, scenes-3, counted 2026-12-18; with
        // Cefalù's streets, 280-282 in the full bakes of 2026-12-17: Castel di Tusa 96,
        // Cefalù 131, the rest along the route.)
        for (id, range) in [(SceneId::TusaCefalu, 140..=300usize)] {
            let Ok(road) = scene::road(id) else {
                eprintln!("{} not baked: parked vehicle check skipped", id.key());
                continue;
            };
            let (sc, t) = (&road.scene, road.terrain.as_ref());
            let list = for_road(&road);
            let vans = list.iter().filter(|p| p.kind == VehicleKind::Van).count();
            let per_kind: Vec<String> = VehicleKind::ALL
                .iter()
                .map(|&k| {
                    format!(
                        "{} {}",
                        k.name(),
                        list.iter().filter(|p| p.kind == k).count()
                    )
                })
                .collect();
            println!(
                "{}: {} parked ({}): {:?}",
                sc.name,
                list.len(),
                per_kind.join(", "),
                summary(sc, t, &list)
            );
            if list.len() >= 60 {
                // Every kind among them, city cars the most.
                for k in VehicleKind::ALL {
                    // (the cup hatchback is a racing car: not parked at the roadside)
                    if k == VehicleKind::CupHatchback {
                        continue;
                    }
                    let n = list.iter().filter(|p| p.kind == k).count();
                    assert!(n > 0, "{}: no {}", sc.name, k.name());
                    assert!(
                        n <= list
                            .iter()
                            .filter(|p| p.kind == VehicleKind::CityCar)
                            .count(),
                        "{}: more {} than city cars",
                        sc.name,
                        k.name()
                    );
                }
            }
            assert!(
                range.contains(&list.len()),
                "{}: {} parked vehicles, want {range:?}",
                sc.name,
                list.len()
            );
            assert!(
                vans * 3 <= list.len(),
                "{}: {vans} vans of {}",
                sc.name,
                list.len()
            );
            // Deterministic.
            let again = place(sc, t);
            assert_eq!(again.len(), list.len());
            assert!(again.iter().zip(list.iter()).all(|(a, b)| a.c == b.c
                && a.yaw == b.yaw
                && a.kind == b.kind
                && a.colour == b.colour));
            let layout = Layout::road(sc);
            for (i, p) in list.iter().enumerate() {
                let what = format!(
                    "{} {:?} {:?} at {:.1},{:.1}",
                    sc.name, p.area, p.kind, p.c[0], p.c[1]
                );
                let pts = footprint_points(p.kind, p.c, p.yaw, 0.0);
                for q in &pts {
                    assert!(
                        t.level_at(q[0], q[1]).is_none(),
                        "{what}: on a bridge or in a tunnel"
                    );
                    for h in t.hits(q[0], q[1]).into_iter().flatten() {
                        if h.beyond > 0.5 {
                            continue;
                        }
                        if h.road != p.road {
                            assert!(
                                h.d.abs() > h.lat.formation(h.d),
                                "{what}: on road {}'s formation",
                                h.road
                            );
                            continue;
                        }
                        let k = if h.d < 0.0 { 0 } else { 1 };
                        let hw = h.lat.hw[k];
                        if t.is_street(h.road) {
                            let total = h.lat.hw[0] + h.lat.hw[1];
                            let lane = if total < 5.2 {
                                0.0
                            } else {
                                (0.25 * total).min(1.3)
                            };
                            let mid = 0.5 * (h.lat.hw[1] - h.lat.hw[0]) * h.d.signum();
                            assert!(
                                h.d.abs() >= mid + lane + 0.85,
                                "{what}: in the street's driven path (d {:.2})",
                                h.d
                            );
                        } else {
                            assert!(
                                h.d.abs() >= hw - shoulder(hw),
                                "{what}: inside the edge line (d {:.2}, hw {hw:.2})",
                                h.d
                            );
                        }
                    }
                }
                // Walls and buildings of the game's layout.
                let fp = p.corners(0.0);
                for ob in &layout.obstacles {
                    let Shape::Segment { a, b, r, .. } = ob.shape else {
                        continue;
                    };
                    if ob.kind != ObstacleKind::Wall
                        && ob.kind != ObstacleKind::Rail
                        && ob.kind != ObstacleKind::Barrier
                    {
                        continue;
                    }
                    if seg_dist(p.c, a, b) > 6.0 {
                        continue;
                    }
                    let grown = p.corners(r);
                    let n = ((a[0] - b[0]).hypot(a[1] - b[1]) / 0.1).ceil().max(1.0) as usize;
                    let hit = (0..=n).any(|j| {
                        let u = j as f64 / n as f64;
                        in_rect(&grown, [a[0] + u * (b[0] - a[0]), a[1] + u * (b[1] - a[1])])
                    });
                    assert!(!hit, "{what}: in a {:?}", ob.kind);
                }
                for bd in &sc.buildings {
                    assert!(
                        !(bd.pts.len() >= 3 && fp.iter().any(|c| inside_poly(&bd.pts, *c))),
                        "{what}: inside a building"
                    );
                }
                for (j, o) in list.iter().enumerate().skip(i + 1) {
                    assert!(
                        !rects_overlap(&fp, &o.corners(0.0)),
                        "{what}: overlaps vehicle {j}"
                    );
                }
                // On its wheels: each contact within 3 cm of the vehicle's plane.
                let (xf, xr, track) = p.kind.axles();
                for (x, z) in [
                    (xf, -0.5 * track),
                    (xf, 0.5 * track),
                    (xr, -0.5 * track),
                    (xr, 0.5 * track),
                ] {
                    let w = p.rot * Vec3::new(x, 0.0, z)
                        + Vec3::new(p.pos[0] as f32, p.pos[1] as f32, p.pos[2] as f32);
                    let g = t.height_at(w.x as f64, w.z as f64);
                    assert!(
                        (w.y as f64 - g).abs() < 0.03,
                        "{what}: wheel {:.3} m off the ground",
                        w.y as f64 - g
                    );
                }
                // Square to the carriageway beside it (or level on a square).
                let (pitch, roll) = relative_tilt(t, p).expect("tilt");
                assert!(
                    pitch.abs() <= MAX_TILT + 1e-9 && roll.abs() <= MAX_TILT + 1e-9,
                    "{what}: pitch {:.1} roll {:.1} deg against the carriageway",
                    pitch.to_degrees(),
                    roll.to_degrees()
                );
            }
        }
    }

    /// The tilt limit: a car leaning off a carriageway's crown onto a grass verge (2.5 %
    /// against 12 % across) or with two wheels up a 0.12 m kerb is out; one following the
    /// road's own grade and crossfall is in.
    #[test]
    fn tilt_limit_against_the_carriageway() {
        let ok = |own: (f64, f64), road: (f64, f64)| {
            let (p, r) = tilt_against(own, road);
            p.abs() <= MAX_TILT && r.abs() <= MAX_TILT
        };
        assert!(
            !ok((0.0, 0.12), (0.0, -0.025)),
            "verge falling away against the crown"
        );
        assert!(
            !ok((0.0, 0.12 / 1.12), (0.0, 0.0)),
            "two wheels up a kerb (city car track)"
        );
        assert!(
            ok((0.10, 0.06), (0.09, 0.05)),
            "following a steep street's grade and crossfall"
        );
        assert!(ok((0.0, 0.08), (0.0, 0.0)), "4.6 deg");
        assert!(!ok((0.0, 0.09), (0.0, 0.0)), "5.1 deg");
        assert!(!ok((0.0, 0.0), (0.12, 0.0)), "level body on a 12 % road");
    }

    /// Tilt of every parked vehicle (absolute, and against the carriageway beside it) and
    /// what its wheels stand on: `cargo test --release -p m7-app tilt_report -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn tilt_report() {
        for id in [SceneId::TusaCefalu] {
            let Ok(road) = scene::road(id) else { continue };
            let (sc, t) = (&road.scene, road.terrain.as_ref());
            let v = place(sc, t);
            let mut worst: Vec<(f64, String)> = Vec::new();
            for p in &v {
                let up = p.rot * Vec3::Y;
                let abs = (up.y as f64).clamp(-1.0, 1.0).acos().to_degrees();
                let rel = relative_tilt(t, p)
                    .map(|(pitch, roll)| pitch.abs().max(roll.abs()).to_degrees());
                let (xf, xr, track) = p.kind.axles();
                let mut on = Vec::new();
                for (x, z) in [
                    (xf, -0.5 * track),
                    (xf, 0.5 * track),
                    (xr, -0.5 * track),
                    (xr, 0.5 * track),
                ] {
                    let w = p.rot * Vec3::new(x, 0.0, z)
                        + Vec3::new(p.pos[0] as f32, p.pos[1] as f32, p.pos[2] as f32);
                    on.push(format!("{:?}", t.surface(w.x as f64, w.z as f64).0));
                }
                worst.push((
                    rel.unwrap_or(abs),
                    format!(
                        "{:?} {:?} at {:.1},{:.1} yaw {:.0}: abs {abs:.1} rel {:?} on {}",
                        p.area,
                        p.kind,
                        p.c[0],
                        p.c[1],
                        p.yaw.to_degrees(),
                        rel.map(|r| (r * 10.0).round() / 10.0),
                        on.join("/")
                    ),
                ));
            }
            worst.sort_by(|a, b| b.0.total_cmp(&a.0));
            println!("{}: {} vehicles", sc.name, v.len());
            for (_, s) in worst.iter().take(15) {
                println!("  {s}");
            }
        }
    }

    #[test]
    #[ignore]
    fn explore_parking() {
        for id in [SceneId::TusaCefalu] {
            let Ok(road) = scene::road(id) else { continue };
            let t0 = std::time::Instant::now();
            let v = place(&road.scene, &road.terrain);
            println!(
                "{}: {} vehicles in {:.0} ms",
                road.scene.name,
                v.len(),
                t0.elapsed().as_secs_f64() * 1e3
            );
            for (p, a, n) in summary(&road.scene, &road.terrain, &v) {
                println!("  {p:24} {a:?}: {n}");
            }
            for p in &v {
                let name = road
                    .scene
                    .roads
                    .get(p.road)
                    .map_or("-", |r| r.name.as_str());
                println!(
                    "    {:?} {:?} at {:.1},{:.1} yaw {:.0} road {} {name}",
                    p.area,
                    p.kind,
                    p.c[0],
                    p.c[1],
                    p.yaw.to_degrees(),
                    p.road
                );
            }
        }
    }
}
