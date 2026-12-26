//! Parked vehicles in the real-road scenes: the period city cars, vans, saloons,
//! hatchbacks and sports saloons of `vehicles` left at the kerb in the villages and towns,
//! on a few squares and quays, and one at a time in lay-bys along the open road; and a few
//! hatchback 4x4s at the kerb of village streets.
//!
//! Placement is a pure function of the map round each vehicle (`place`): every choice is
//! seeded by its spot's place on the scene's frame and looks no further than a scene
//! brick's margin (`world_bricks::BRICK_MARGIN`), so a brick placed from its own cut of the
//! map and the whole scene put the same vehicles in the same places. (A vehicle also keeps
//! clear of those placed before it, so a row of close spots, each deciding the next, could
//! carry a difference in from beyond the margin; in the bakes for scene pack 6 none does,
//! `world_bricks`' test counts them.) It walks
//! every street and the other roads through built-up ground kerbside, tries the paved
//! ground cover (`Cover::Paved`: squares, quays, car parks) along building and wall edges,
//! fills the marked rows, and leaves single vehicles in lay-bys of the open main road.
//! Every candidate must pass the same checks (`Ctx::fits`): clear of
//! every driven lane and of every other road's formation, of junctions, bridges, tunnels,
//! rail bridges, level crossings, side-road mouths, walls, buildings, trees, posts and the
//! vehicles already placed, on ground no steeper than `MAX_GRADE`, with enough carriageway
//! left beside it.
//!
//! The result is computed once per scene (`for_road`, cached). The chunk builder draws the
//! vehicles whose centre lies in its chunk (`draw`: merged into the chunk's vehicle body and
//! glass meshes, or on `low` both in the buildings' mesh with the glass opaque), and
//! `Layout::road_scene` adds their colliders (`vehicles::obstacle`) to the scene's obstacle set with the rest of its
//! static obstacles.

use crate::road_view::{hash, Tiles};
use crate::scene::RoadScene;
use crate::vehicles::{self, VehicleKind, PALETTE};
use bevy::prelude::*;
use m7_scene::format::{prop, roof, Cover, RoadKind};
use m7_scene::terrain::{shoulder, Surface};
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
const KIND_TRY: [(VehicleKind, f64); 6] = [
    // (a few: about the 6 of 236 the coast road had when they were placed apart)
    (VehicleKind::Camoscio, 0.05),
    (VehicleKind::Berta, 0.24),
    (VehicleKind::Paciosa, 0.26),
    (VehicleKind::Lepre, 0.17),
    (VehicleKind::Codamozza, 0.16),
    (VehicleKind::Piera, 0.12),
];

/// The kinds tried in turn where `kind` was drawn: itself, then shorter ones.
fn fallbacks(kind: VehicleKind) -> &'static [VehicleKind] {
    match kind {
        VehicleKind::Berta => &[VehicleKind::Berta, VehicleKind::Piera],
        VehicleKind::Paciosa => &[
            VehicleKind::Paciosa,
            VehicleKind::Codamozza,
            VehicleKind::Piera,
        ],
        VehicleKind::Lepre => &[
            VehicleKind::Lepre,
            VehicleKind::Codamozza,
            VehicleKind::Piera,
        ],
        VehicleKind::Codamozza => &[VehicleKind::Codamozza, VehicleKind::Piera],
        VehicleKind::Camoscio => &[VehicleKind::Camoscio, VehicleKind::Piera],
        VehicleKind::Peperina => &[VehicleKind::Peperina],
        VehicleKind::Piera => &[VehicleKind::Piera],
    }
}

/// Length of the shortest kind (the city car) [m]: kerbside slots are given by where a
/// city car's centre would be; a longer vehicle keeps its rear end there and reaches on.
const SHORTEST: f64 = 2.97;
/// The parking rows of a scene file, as the file beside it gives them (`NAME.parking.json`,
/// of the scene pack the tests read; the bricks carry their parked vehicles themselves).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParkingRows {
    /// Marked rows: their centreline, vehicles along it nose to tail.
    pub parallel: Vec<Vec<[f64; 2]>>,
    /// Nose-in rows: the line of the vehicles' centres, vehicles square to it.
    pub nose_in: Vec<Vec<[f64; 2]>>,
}

/// The rows beside a scene file; none where there is no such file or it does not parse.
fn read_rows(scene_file: &std::path::Path) -> Option<ParkingRows> {
    let text = std::fs::read_to_string(scene_file.with_extension("parking.json")).ok()?;
    let all: serde_json::Value = serde_json::from_str(&text).ok()?;
    let point = |p: &serde_json::Value| Some([p[0].as_f64()?, p[1].as_f64()?]);
    let list = |name: &str| -> Option<Vec<Vec<[f64; 2]>>> {
        all[name].as_array()?.iter().map(|r| r.as_array()?.iter().map(point).collect()).collect()
    };
    let mut rows = ParkingRows { parallel: list("parallel")?, nose_in: list("nose_in")? };
    // (a row needs two distinct points or more)
    let good = |r: &Vec<[f64; 2]>| {
        r.len() >= 2 && r.windows(2).all(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) > 1e-6)
    };
    rows.parallel.retain(good);
    rows.nose_in.retain(good);
    Some(rows)
}

/// The parking rows of a scene (marked rows: vehicles along the centreline nose to tail,
/// nose-in rows: square to the line of their centres; `rows_pass`): those read from beside
/// its file (`for_road`), else none.
pub(crate) fn rows(scene: &Scene) -> ParkingRows {
    let all = ROWS.lock().unwrap();
    all.iter().find(|(n, _)| *n == scene.name).map(|(_, r)| r.clone()).unwrap_or_default()
}
/// The parking rows read from beside the scene files, by scene name.
static ROWS: Mutex<Vec<(String, ParkingRows)>> = Mutex::new(Vec::new());
/// `fits`' host for a vehicle in a marked parking row (not a road index).
const ROW: usize = usize::MAX - 1;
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

/// Deterministic numbers for a position: a hash of the seed, a stream tag and the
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
        let mut cx = Ctx {
            scene,
            t,
            rng: Rng { seed: SEED },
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
                for p in m7_scene::shapes::shelter_posts(bd) {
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
            .map_or(VehicleKind::Piera, |k| k.0);
        let n = match kind {
            VehicleKind::Piera | VehicleKind::Berta => vehicles::CLASSIC_COLOURS,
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
        let whole = t.piece(ri);
        if s - 0.5 * len < whole.s0 + 8.0 || s + 0.5 * len > whole.s1 - 8.0 {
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
            let (i, u) = t.seg_at(ri, sv);
            let q = &ss[(i + (u >= 0.5) as usize).min(ss.len() - 1)];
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

/// Steps 3b and 3c of `place`: the marked parking rows.
fn rows_pass(cx: &mut Ctx, rows: &ParkingRows) {
    // 3b. Marked parking rows (`rows`): parallel, nose to tail, about three spots in four
    // taken.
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
                // (the next one's place follows from this one's draws, not from what fitted: a
                // brick that sees only part of the row puts the rest where the scene does)
                let step = kind0.dims().x as f64 + gap;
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
}

/// A street's spots, each side on its own: one every this far [m], its city car's place and
/// about 4 m to spare.
const STREET_STEP: f64 = 7.0;
/// How many of a street's spots are taken.
const STREET_CHANCE: f64 = 0.5;
/// The same for the other roads where they run through built-up ground (`BUILT_UP`).
const TOWN_STEP: f64 = 9.0;
const TOWN_CHANCE: f64 = 0.35;
/// Built-up ground: this many buildings or more [count] within `NEAR` [m] of a place. `NEAR`
/// is less than a scene brick's margin (32 m), so a brick sees every one of them round a
/// vehicle on its own ground.
const NEAR: f64 = 28.0;
const BUILT_UP: usize = 2;
/// No spot within this of a road's ends [m]: the junction at a street's end kept clear.
const END_CLEAR: f64 = 8.0;
/// How far along from its spot a vehicle's kerb place is sought [m].
const KERB_AHEAD: f64 = 1.6;
/// How many of the 4 m cells of paved ground (squares, quays, car parks) in built-up ground
/// are tried for a vehicle along the nearest wall. (A choice, for about as many as the coast
/// road and the Busa had when they were counted out within 300 m: 32 and 26.)
const SQUARE_CHANCE: f64 = 0.06;
/// The open main road's spots for a vehicle in a lay-by, one every this far [m], each judged
/// where it lies, and how many of them are tried. (A choice, for about as many as before: 12
/// on the coast road, 8 in the Busa.)
const LAYBY_STEP: f64 = 12.0;
const LAYBY_CHANCE: f64 = 0.03;
/// The seed of every scene's choices (`Rng`): a fixed value, any other would do as well; the
/// choices then follow from each spot's place alone.
const SEED: i64 = 0x7A11_5EED;

/// The parked vehicles of a scene: at the kerbs of its
/// streets, on spots every `STREET_STEP` m of the whole street's stations
/// (`SceneTerrain::piece`); at the kerbs of the other roads where they run through built-up
/// ground; on squares and quays; in the marked rows `rows`; and in lay-bys of the open main
/// road.
pub fn place(scene: &Scene, t: &SceneTerrain, rows: &ParkingRows) -> Vec<Parked> {
    let mut cx = Ctx::new(scene, t);
    let mut bcells: HashMap<(i32, i32), Vec<[f64; 2]>> = HashMap::new();
    for bd in &scene.buildings {
        if bd.pts.len() >= 3 && !matches!(bd.roof, roof::ROCK | roof::NONE) {
            let c = crate::structures_view::centre(&bd.pts);
            bcells.entry(cell(c[0], c[1])).or_default().push(c);
        }
    }
    let built_up = |c: [f64; 2]| {
        let (k, n) = (cell(c[0], c[1]), (NEAR / CELL).ceil() as i32);
        (k.0 - n..=k.0 + n).flat_map(|i| (k.1 - n..=k.1 + n).map(move |j| (i, j))).filter_map(|q| bcells.get(&q)).flatten().filter(|p| (p[0] - c[0]).hypot(p[1] - c[1]) < NEAR).count() >= BUILT_UP
    };
    // Spot `k` of a road (whole stations from `a`), every `step` m, those on the piece here.
    let spots = |ri: usize, step: f64| -> Vec<f64> {
        let ss = t.samples(ri);
        let (Some(f), Some(l)) = (ss.first(), ss.last()) else { return Vec::new() };
        let (a, b) = (t.piece(ri).s0, t.piece(ri).s1);
        let k0 = ((f.s - a - END_CLEAR) / step).floor().max(0.0) as i64;
        let k1 = ((l.s - a - END_CLEAR) / step).ceil() as i64;
        (k0..=k1).map(|k| a + END_CLEAR + step * k as f64).filter(|&s| s >= f.s && s <= l.s && s <= b - END_CLEAR).collect()
    };
    // (in the order of the roads' own numbers: which of two places close together is taken
    // first does not turn on the scene's list)
    let mut order: Vec<usize> = (0..scene.roads.len()).collect();
    order.sort_by_key(|&ri| (t.piece(ri).id, ri));
    for &ri in &order {
        let road = &scene.roads[ri];
        let (step, area, chance) = match road.kind {
            RoadKind::Street => (STREET_STEP, Area::Street, STREET_CHANCE),
            RoadKind::Side | RoadKind::Main => (TOWN_STEP, Area::TownRoad, TOWN_CHANCE),
            RoadKind::Link => continue,
        };
        for side in [-1.0, 1.0] {
            for s in spots(ri, step) {
                let p = t.road_point(ri, s, 0.0).0;
                if area == Area::TownRoad && !built_up(p) {
                    continue;
                }
                let mut rr = cx.rng(6000 + (side > 0.0) as i64, p[0], p[1]);
                if rr() < chance {
                    cx.try_kerb(ri, s + KERB_AHEAD, side, area, &mut rr);
                }
            }
        }
    }
    squares_pass(&mut cx, &built_up);
    rows_pass(&mut cx, rows);
    for &ri in order.iter().filter(|&&ri| scene.roads[ri].kind == RoadKind::Main) {
        for s in spots(ri, LAYBY_STEP) {
            let p = t.road_point(ri, s, 0.0).0;
            let mut rr = cx.rng(4100, p[0], p[1]);
            if rr() >= LAYBY_CHANCE || built_up(p) {
                continue;
            }
            let side = if rr() < 0.5 { -1.0 } else { 1.0 };
            cx.try_kerb(ri, s, side, Area::LayBy, &mut rr);
        }
    }
    cx.placed
}

/// Vehicles on squares, quays and car parks: paved ground cover in built-up ground, along
/// the nearest wall or building edge.
fn squares_pass(cx: &mut Ctx, built_up: &dyn Fn([f64; 2]) -> bool) {
    let cg = &cx.scene.cover;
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
            if u < SQUARE_CHANCE && built_up(p) {
                cands.push((u, p));
            }
        }
    }
    cands.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, p) in cands {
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
                break;
            }
        }
    }
}

/// The parked vehicles of each scene placed so far, keyed on the scene's physics surface:
/// the `Weak` keeps its address from being reused while the entry is there; entries of
/// dropped scenes go. A placed scene's entry also holds the generation of the list of
/// challenges it kept clear of (`challenge_list::generation`), so a list read again
/// (`--watch-challenges`) places it again; a brick's given entry holds none.
type Entry = (std::sync::Weak<m7_scene::SceneTerrain>, Option<u64>, Arc<Vec<Parked>>);
static CACHE: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

/// The parked vehicles of `road` given, not placed: a scene brick's, placed by its area's
/// bake (`world_bricks`), which `for_road` then answers for it.
pub(crate) fn preset(road: &RoadScene, list: Vec<Parked>) {
    let mut c = CACHE.lock().unwrap();
    c.retain(|(k, _, _)| k.strong_count() > 0);
    c.push((Arc::downgrade(&road.terrain), None, Arc::new(list)));
}

/// Reads the parking rows of the file beside `road`'s scene file, replacing an earlier
/// read's; with no such file there are none.
pub fn load_rows(road: &RoadScene) {
    let mut rows = ROWS.lock().unwrap();
    rows.retain(|(n, _)| *n != road.scene.name);
    if let Some(r) = read_rows(&road.path) {
        rows.push((road.scene.name.clone(), r));
    }
}

/// The parked vehicles of a road scene (computed once per loaded scene, and
/// again when `--watch-challenges` has read the challenges again).
pub fn for_road(road: &RoadScene) -> Arc<Vec<Parked>> {
    let generation = crate::challenge_list::generation();
    let mine = |k: &std::sync::Weak<m7_scene::SceneTerrain>, g: &Option<u64>| {
        std::ptr::eq(k.as_ptr(), Arc::as_ptr(&road.terrain)) && g.is_none_or(|g| g == generation)
    };
    {
        let mut c = CACHE.lock().unwrap();
        c.retain(|(k, g, _)| k.strong_count() > 0 && g.is_none_or(|g| g == generation));
        if let Some((_, _, v)) = c.iter().find(|(k, g, _)| mine(k, g)) {
            return v.clone();
        }
    }
    let t0 = bevy::platform::time::Instant::now();
    load_rows(road);
    let v = Arc::new(clear_of_starts(road, place(&road.scene, &road.terrain, &rows(&road.scene))));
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
    if let Some((_, _, v)) = c.iter().find(|(k, g, _)| mine(k, g)) {
        return v.clone();
    }
    c.push((Arc::downgrade(&road.terrain), Some(generation), v.clone()));
    v
}

/// How far a parked vehicle keeps from a challenge's start box [m]: its footprint grown
/// by a car door's swing (a choice) stays off the box.
pub const START_CLEAR: f64 = 0.5;

/// `list` without the vehicles standing on a challenge's start: in its start box (the
/// footprint grown by `START_CLEAR`), or within `road_course::BOARD_CLEAR` of its flag's
/// pole or of the coast run's START board. The starts are those drawn (`course_view::
/// start_box`: a course built on the scene), placed from the list of challenges
/// (`challenge_list`) when the scene is loaded, so a challenge added later finds its start
/// clear with no rebake.
pub fn clear_of_starts(road: &RoadScene, list: Vec<Parked>) -> Vec<Parked> {
    use crate::road_course::{BOARD_CLEAR, BOX_SIDE};
    let mut boxes = Vec::new();
    let mut posts = Vec::new();
    if let Some(b) = crate::course_view::start_box(road) {
        let (sn, cs) = b.yaw.sin_cos();
        let (f, n) = ([cs, -sn], [sn, cs]);
        let h = 0.5 * BOX_SIDE;
        let p = |u: f64, v: f64| [b.mid[0] + u * f[0] + v * n[0], b.mid[2] + u * f[1] + v * n[1]];
        boxes.push([p(h, -h), p(h, h), p(-h, h), p(-h, -h)]);
        posts.push([b.flag.0[0], b.flag.0[2]]);
        posts.extend(b.board.map(|q| [q.0[0], q.0[2]]));
    }
    let n = list.len();
    let kept: Vec<Parked> = list
        .into_iter()
        .filter(|v| {
            !boxes.iter().any(|b| rects_overlap(&v.corners(START_CLEAR), b))
                && !posts.iter().any(|&q| in_rect(&v.corners(BOARD_CLEAR), q))
        })
        .collect();
    if kept.len() < n {
        info!("parked vehicles in {}: {} left off the challenges' starts", road.scene.name, n - kept.len());
    }
    kept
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

/// A vehicle as `low` draws it: its body and its glass, in `vehicles::LOW_GLASS`, both into
/// one opaque mesh.
pub(crate) fn append_low(
    dst: &mut crate::meshes::MeshBuilder,
    vm: &vehicles::VehicleMesh,
    pos: Vec3,
    rot: Quat,
) {
    append(dst, &vm.body, pos, rot);
    let n = dst.col.len();
    append(dst, &vm.glass, pos, rot);
    dst.col[n..].fill(vehicles::LOW_GLASS);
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
/// merged into the chunk's two vehicle layers; on `low` (`road_view::low_geometry`) the body
/// and its glass, opaque, in the buildings' layer instead (`append_low`: no draw call of
/// their own; `low` draws every opaque material flat, so the paint's and the glass's own
/// materials would add nothing there).
pub(crate) fn draw(tiles: &mut Tiles, road: &RoadScene) {
    let list = for_road(road);
    let low = crate::road_view::low_geometry();
    for p in list.iter() {
        if !tiles.near(p.c[0], p.c[1], 0.0) {
            continue;
        }
        // (from the thread's build origin, as the chunk's other meshes)
        let pos = crate::road_view::v3(p.pos[0], p.pos[1], p.pos[2]);
        if low {
            let b = tiles.at(p.c[0], p.c[1], crate::scenery_view::LAYER_BUILDINGS);
            append_low(b, mesh(p.kind, p.colour), pos, p.rot);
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
        for (id, range) in [(SceneId::TusaCefalu, 140..=300usize), (SceneId::Busa, 40..=160)] {
            let Ok(road) = scene::road(id) else {
                eprintln!("{} not baked: parked vehicle check skipped", id.key());
                continue;
            };
            let (sc, t) = (&road.scene, road.terrain.as_ref());
            let list = for_road(&road);
            let bertas = list.iter().filter(|p| p.kind == VehicleKind::Berta).count();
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
                    if k == VehicleKind::Peperina {
                        continue;
                    }
                    let n = list.iter().filter(|p| p.kind == k).count();
                    assert!(n > 0, "{}: no {}", sc.name, k.name());
                    assert!(
                        n <= list
                            .iter()
                            .filter(|p| p.kind == VehicleKind::Piera)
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
                bertas * 3 <= list.len(),
                "{}: {bertas} vans of {}",
                sc.name,
                list.len()
            );
            // Deterministic.
            let again = place(sc, t, &rows(sc));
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

    /// No parked vehicle stands in the coast road's start box, at its flag or at its START
    /// board (`clear_of_starts`): its
    /// footprint, grown by 0.5 m (a car door's swing, a choice), off the 6 m box (turned
    /// with the road) and `BOARD_CLEAR` (1.5 m) or more from the board.
    #[test]
    fn parked_vehicles_clear_of_the_start_box_and_board() {
        let Ok(road) = scene::road(SceneId::TusaCefalu) else {
            eprintln!("tusa-cefalu not baked: start box check skipped");
            return;
        };
        let b = crate::course_view::start_box(&road).expect("the coast run and its entry in the list");
        let half = 0.5 * crate::road_course::BOX_SIDE;
        let (f, rr) = ([b.yaw.cos(), -b.yaw.sin()], [b.yaw.sin(), b.yaw.cos()]);
        let p = |u: f64, v: f64| {
            [
                b.mid[0] + u * f[0] + v * rr[0],
                b.mid[2] + u * f[1] + v * rr[1],
            ]
        };
        let boxr = [
            p(half, -half),
            p(half, half),
            p(-half, half),
            p(-half, -half),
        ];
        let board = b.board.expect("the START board");
        let list = for_road(&road);
        let mut near = 0;
        for v in list.iter() {
            let c = v.corners(0.5);
            assert!(
                !rects_overlap(&c, &boxr),
                "{:?} at {:?} in the start box",
                v.kind,
                v.c
            );
            for (q, what) in [([board.0[0], board.0[2]], "START board"), ([b.flag.0[0], b.flag.0[2]], "flag")] {
                assert!(
                    !in_rect(&v.corners(crate::road_course::BOARD_CLEAR), q),
                    "{:?} at {:?} at the {what} {q:?}",
                    v.kind,
                    v.c
                );
            }
            near += ((v.c[0] - b.mid[0]).hypot(v.c[1] - b.mid[2]) < 100.0) as usize;
        }
        println!(
            "{} parked, {near} within 100 m of the start box, none in it or at its board",
            list.len()
        );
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
            "two wheels up a kerb (la Piera track)"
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
            let v = place(sc, t, &rows(sc));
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
        for id in [SceneId::TusaCefalu, SceneId::Busa] {
            let Ok(road) = scene::road(id) else { continue };
            let t0 = std::time::Instant::now();
            let v = place(&road.scene, &road.terrain, &rows(&road.scene));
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
