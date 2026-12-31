//! Parked vehicles in the real-road scenes: the period city cars, vans, saloons,
//! hatchbacks and sports saloons of `vehicles` left at the kerb in the villages and towns,
//! on a few squares and quays, and one at a time in lay-bys along the open road; and a few
//! hatchback 4x4s at the kerb of village streets.
//!
//! Placement is a pure function of the map round each vehicle (`place`): every choice is
//! seeded by its spot's place on the scene's frame and looks no further than a scene
//! brick's margin (`join`'s `MARGIN`), so a brick placed from its own cut of the
//! map and the whole scene put the same vehicles in the same places. (A vehicle also keeps
//! clear of those placed before it, so a row of close spots, each deciding the next, could
//! carry a difference in from beyond the margin: `no_two_vehicles_stand_in_each_other_across_a_border` holds a
//! set of bricks to it.) It walks
//! every street and the other roads through built-up ground kerbside, tries the paved
//! ground cover (`Cover::Paved`: squares, quays, car parks) along building and wall edges,
//! and leaves single vehicles in lay-bys of the open main road.
//! Every candidate must pass the same checks (`Ctx::fits`): clear of
//! every driven lane and of every other road's formation, of junctions, bridges, tunnels,
//! rail bridges, level crossings, side-road mouths, walls, buildings, trees, posts and the
//! vehicles already placed, on ground no steeper than `MAX_GRADE`, with enough carriageway
//! left beside it.
//!
//! The result is kept with the brick: for the pictures (`RoadScene::parked`) and, from the same list,
//! for the contact (`Parked::record`, in the scene's `world.parked`), so a car meets each vehicle where
//! it is drawn. The chunk builder draws the vehicles whose centre lies in its chunk (`draw`: merged into the chunk's vehicle body and
//! glass meshes, or on `low` both in the buildings' mesh with the glass opaque).

use crate::blend::hash;
use crate::road_view::Tiles;
use crate::scene::RoadScene;
use crate::vehicles::{self, VehicleKind, PALETTE};
use bevy::prelude::*;
use m7_scene::format::{prop, roof, Cover, RoadKind};
use m7_scene::terrain::{shoulder, Surface};
use m7_scene::{Scene, SceneTerrain};
use std::collections::HashMap;
use std::f64::consts::PI;

/// Mesh layer of the vehicles' painted bodies (its own draw group and material).
pub(crate) const LAYER_VEHICLES: u8 = 15;
/// Mesh layer of the vehicles' glass.
pub(crate) const LAYER_VEHICLE_GLASS: u8 = 16;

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
    /// The road it stands beside (`usize::MAX` on a square), for the tests.
    #[cfg_attr(not(test), allow(dead_code))]
    pub road: usize,
}

impl Parked {
    /// Footprint corners [x, z] (front left, front right, rear right, rear left), grown
    /// by `m` [m].
    pub fn corners(&self, m: f64) -> [[f64; 2]; 4] {
        footprint(self.kind, self.c, self.yaw, m)
    }

    /// What the contact needs of it (`world_store::tile_obstacles`).
    pub fn record(&self) -> m7_scene::format::ParkedRec {
        m7_scene::format::ParkedRec { kind: self.kind.index() as u16, c: self.c, yaw: self.yaw }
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

/// Kept clear of parked vehicles round a start box [m]: its START board stands beside it and the car drives out of
/// it (a choice: a car's width and a door's swing), and round the start flag's pole.
const START_CLEAR: f64 = 3.0;
const FLAG_CLEAR: f64 = 1.5;

/// Whether it stands clear of a challenge's start: its box and its flag.
pub fn clear_of_start(p: &Parked, start: &crate::challenge_list::Marks) -> bool {
    let (m, yaw) = (start.box_at, start.box_yaw);
    let h = 0.5 * crate::road_course::BOX_SIDE + START_CLEAR;
    let corner = |u: f64, v: f64| [m[0] + u * yaw.cos() + v * yaw.sin(), m[1] - u * yaw.sin() + v * yaw.cos()];
    !rects_overlap(&p.corners(0.0), &[corner(h, -h), corner(h, h), corner(-h, h), corner(-h, -h)]) && !in_rect(&p.corners(FLAG_CLEAR), start.flag_at)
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
    /// The kinds parked at the roadside and how often each is tried first.
    kinds: Vec<(VehicleKind, f64)>,
    /// Length of the shortest of them (the city car) [m]: kerbside slots are given by where its
    /// centre would be; a longer vehicle keeps its rear end there and reaches on.
    shortest: f64,
}

impl<'a> Ctx<'a> {
    fn new(scene: &'a Scene, t: &'a SceneTerrain) -> Ctx<'a> {
        let kinds = vehicles::at_the_roadside();
        let mut cx = Ctx {
            scene,
            t,
            rng: Rng { seed: SEED },
            blockers: HashMap::new(),
            buildings: HashMap::new(),
            junctions: Vec::new(),
            placed: Vec::new(),
            placed_cells: HashMap::new(),
            shortest: kinds.iter().map(|(k, _)| k.folder().figures.size.0).fold(f64::INFINITY, f64::min),
            kinds,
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
            // (a bay of vines all along, as far as its arms reach: 1.99 m at the most)
            if let Some(row) = tr.row {
                let end = |k: f64| [p[0] + k * row[0] as f64, p[1] + k * row[2] as f64];
                let half = 0.5 * m7_scene::format::BAYS[0][0];
                add(&mut cx, end(-half), end(half), 2.0);
                continue;
            }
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
            if host.is_none() && t.cover_at(p[0], p[1]) != Cover::Paved {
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
            tilt_against((grade, cross), carriageway_grades(t, kind, c, yaw, host)?);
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

    /// The kind first tried and the colour of a vehicle from a random stream. How often a kind is
    /// tried first is in its file (`cars::game::Roadside`): a long kind fits fewer spots than a short
    /// one and gives way to the next shorter (`VehicleKind::or_instead`), so the tries lean to the
    /// long kinds; with the game's own, what ends up parked is about 35 % city cars, 20 % saloons,
    /// 20 % hatchbacks, 10 % sports saloons and 15 % vans.
    fn pick(&self, r: &mut impl FnMut() -> f64) -> Option<(VehicleKind, usize)> {
        let kind = vehicles::drawn(&self.kinds, r())?;
        let n = kind.colours();
        Some((kind, ((r() * n as f64) as usize).min(n - 1)))
    }

    /// Try to park beside road `ri` on `side` (+1 right of increasing s, -1 left) where a
    /// city car's footprint centre would be at station `s` (a longer vehicle reaching on
    /// from the same rear end). Returns the vehicle's length when parked.
    fn try_kerb(
        &mut self,
        ri: usize,
        s: f64,
        side: f64,
        r: &mut impl FnMut() -> f64,
    ) -> Option<f64> {
        let (kind0, colour) = self.pick(r)?;
        self.try_kerb_as(ri, s, side, &kind0.or_instead(), colour, r)
    }

    /// `try_kerb` for a vehicle of the first of `kinds` that fits, in palette colour
    /// `colour`.
    #[allow(clippy::too_many_arguments)]
    fn try_kerb_as(
        &mut self,
        ri: usize,
        s: f64,
        side: f64,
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
            let s = s0 + 0.5 * (len - self.shortest);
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
/// ground; on squares and quays; and in lay-bys of the open main
/// road.
pub fn place(scene: &Scene, t: &SceneTerrain) -> Vec<Parked> {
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
        let (step, chance) = match road.kind {
            RoadKind::Street => (STREET_STEP, STREET_CHANCE),
            RoadKind::Side | RoadKind::Main => (TOWN_STEP, TOWN_CHANCE),
            RoadKind::Link => continue,
        };
        for side in [-1.0, 1.0] {
            for s in spots(ri, step) {
                let p = t.road_point(ri, s, 0.0).0;
                if road.kind != RoadKind::Street && !built_up(p) {
                    continue;
                }
                let mut rr = cx.rng(6000 + (side > 0.0) as i64, p[0], p[1]);
                if rr() < chance {
                    cx.try_kerb(ri, s + KERB_AHEAD, side, &mut rr);
                }
            }
        }
    }
    squares_pass(&mut cx, &built_up);
    for &ri in order.iter().filter(|&&ri| scene.roads[ri].kind == RoadKind::Main) {
        for s in spots(ri, LAYBY_STEP) {
            let p = t.road_point(ri, s, 0.0).0;
            let mut rr = cx.rng(4100, p[0], p[1]);
            if rr() >= LAYBY_CHANCE || built_up(p) {
                continue;
            }
            let side = if rr() < 0.5 { -1.0 } else { 1.0 };
            cx.try_kerb(ri, s, side, &mut rr);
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
        let Some((kind0, colour)) = cx.pick(&mut rr) else {
            return;
        };
        let flip = rr() < 0.5;
        let jitter = (rr() - 0.5) * 2.0 * 3f64.to_radians();
        for kind in kind0.or_instead() {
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
                    road: usize::MAX,
                });
                break;
            }
        }
    }
}

/// The mesh of a vehicle of `kind` in palette colour `colour`, in its local frame (every kind's in
/// every colour is built once).
pub(crate) fn mesh(kind: VehicleKind, colour: usize) -> &'static vehicles::VehicleMesh {
    static M: std::sync::OnceLock<Vec<vehicles::VehicleMesh>> = std::sync::OnceLock::new();
    let all = M.get_or_init(|| {
        VehicleKind::read()
            .flat_map(|k| (0..PALETTE.len()).map(move |c| vehicles::build(k, c)))
            .collect()
    });
    &all[kind.index() * PALETTE.len() + colour % PALETTE.len()]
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
    let low = crate::road_view::low_geometry();
    for p in &road.parked {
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::layout::{Layout, ObstacleKind, Shape};
    use crate::scene::RoadScene;
    use std::sync::Arc;

    /// A village on ground that falls 2 % to the west, in metres east and south of the brick's middle: a main road
    /// along z = -60 that crosses a gully on a bridge at x = -600, three streets south of it, two 9.5 m wide and one 8 m, two one-way
    /// streets across them, houses along all of them, a wall by the second street that holds 2 m of ground, and
    /// an asphalt square with a wall round it.
    pub(crate) fn village() -> (m7_osm_format::Brick, m7_open_format::Ground) {
        use crate::made::{cell, ground, middle, ring, tags, through, P2};
        use m7_osm_format::{barrier, house, key, land, over, surface, way, Brick, Land, Line, Stretch};
        let m = middle(cell());
        let at = |p: P2| [m[0] + p[0], m[1] + p[1]];
        let road = |id: u32, kind: u8, t: &[(u8, i32)], a: P2, b: P2| {
            let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / 20.0).round() as usize;
            let mut r = through(id, &(0..=n).map(|i| at([0, 1].map(|k| a[k] + (b[k] - a[k]) * i as f64 / n as f64))).collect::<Vec<_>>());
            r.ways = vec![Stretch { from: 0, id: 100 * id as u64, kind, tags: tags(t) }];
            r
        };
        let one = [(key::WIDTH, 600), (key::ONEWAY, 1)];
        let mut main = road(1, way::PRIMARY, &[(key::WIDTH, 900)], [-800.0, -60.0], [800.0, -60.0]);
        // (a point every 20 m: the bridge from x = -620 to -580)
        for (from, t) in [(9, &[(key::WIDTH, 900), (key::OVER, over::BRIDGE)][..]), (11, &[(key::WIDTH, 900)])] {
            main.ways.push(Stretch { from, id: 100 + from as u64, kind: way::PRIMARY, tags: tags(t) });
        }
        let mut roads = vec![main];
        roads.extend([(2, 0.0, 950), (3, 80.0, 950), (4, 160.0, 800)].map(|(id, z, wide)| road(id, way::RESIDENTIAL, &[(key::WIDTH, wide)], [-300.0, z], [300.0, z])));
        roads.extend([-200.0, 200.0].iter().zip(5..).map(|(x, id)| road(id, way::RESIDENTIAL, &one, [*x, -60.0], [*x, 220.0])));
        let line = |id: u64, kind: u8, pts: &[P2]| Line { id, kind, pts: pts.iter().map(|p| at(*p).map(|v| (v * 100.0).round() as i32)).collect(), ..Default::default() };
        // (a row of houses north of each road, 18 m from one to the next, none on the one-way streets)
        let houses = [-60.0, 0.0, 80.0, 160.0].iter().flat_map(|z| (0..32).map(move |i| [-290.0 + 18.0 * i as f64, z - 20.0]));
        let clear = |p: &P2| [-200.0, 200.0].iter().all(|x: &f64| (p[0] + 6.0 - x).abs() > 14.0);
        let houses = houses.filter(clear).enumerate().map(|(i, p)| Line { id: i as u64 + 1, kind: house::HOUSE, pts: ring(at(p), at([p[0] + 12.0, p[1] + 10.0])), ..Default::default() });
        let map = Brick {
            roads,
            houses: houses.collect(),
            barriers: vec![
                line(1, barrier::RETAINING, &[[-150.0, 86.0], [150.0, 86.0]]),
                line(2, barrier::WALL, &[[-100.0, 180.0], [-100.0, 214.0], [0.0, 214.0], [0.0, 180.0]]),
            ],
            land: vec![Land { kind: land::SQUARE, tags: tags(&[(key::SURFACE, surface::ASPHALT)]), rings: vec![ring(at([-100.0, 170.0]), at([0.0, 214.0]))] }],
            ..Default::default()
        };
        let height = move |p: P2| {
            let (x, z) = (p[0] - m[0], p[1] - m[1]);
            let gully = 8.0 * ((20.0 - (x + 600.0).abs()) / 10.0).clamp(0.0, 1.0);
            let terrace = if (-150.0..150.0).contains(&x) && (86.0..130.0).contains(&z) { 2.0 } else { 0.0 };
            Some(40.0 + 0.02 * x - gully + terrace)
        };
        (map, ground(cell(), height, |_| 0.0, |_| None))
    }

    /// In a made-up village vehicles are parked, and no parked vehicle is on a driven lane (inside a road's edge
    /// lines; on a street, within the test driver's path and the car's half width), on another road's formation,
    /// on a bridge or in a tunnel, in a wall or a building, or overlapping another vehicle; every one stands on
    /// its wheels.
    #[test]
    fn parked_vehicles_clear_of_lanes_walls_and_each_other() {
        let (map, ground) = village();
        let mut scene = crate::made::joined(&map, &ground);
        let t = Arc::new(m7_scene::join::set_down(&mut scene));
        let village = RoadScene::made(&(scene, t));
        // (a regression band; and the made-up run's streets, 5 m wide and two-way, have no pavement and so no room for any)
        for (name, road, range) in [("village", &village, 230..=350), ("run", &*crate::made_run::road(), 0..=0)] {
            let (sc, t) = (&road.scene, road.terrain.as_ref());
            let list = place(sc, t);
            let vans = list.iter().filter(|p| p.kind == VehicleKind::Bus).count();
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
                "{}: {} parked ({})",
                name,
                list.len(),
                per_kind.join(", ")
            );
            if list.len() >= 60 {
                // Every kind among them, city cars the most.
                for k in VehicleKind::ALL {
                    // (the cup hatchback is a racing car: not parked at the roadside)
                    if k == VehicleKind::Peperina {
                        continue;
                    }
                    let n = list.iter().filter(|p| p.kind == k).count();
                    assert!(n > 0, "{}: no {}", name, k.name());
                    assert!(
                        n <= list
                            .iter()
                            .filter(|p| p.kind == VehicleKind::Piera)
                            .count(),
                        "{}: more {} than city cars",
                        name,
                        k.name()
                    );
                }
            }
            assert!(
                range.contains(&list.len()),
                "{}: {} parked vehicles, want {range:?}",
                name,
                list.len()
            );
            assert!(
                vans * 3 <= list.len(),
                "{}: {vans} vans of {}",
                name,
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
                    "{} {:?} at {:.1},{:.1}",
                    name, p.kind, p.c[0], p.c[1]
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

    /// A brick with a street through a challenge's start keeps its vehicles, but for those at the start.
    #[test]
    fn a_brick_parks_no_vehicle_at_a_start_in_it() {
        use crate::world_folders::{bare, write_areas};
        use m7_osm_format::{key, way, Brick, Kind, Stretch};
        use m7_scene::s2cell::{xyz_of_latlon, Cell};
        let list = crate::challenge_list::list();
        let [lat, lon] = list.iter().find(|e| e.on_earth()).expect("a start on the earth").start.at;
        let c = Cell::of_latlon(lat, lon, crate::world_bricks::BRICK_LEVEL);
        let m = m7_open_format::frame_of(c).local_of(xyz_of_latlon(lat, lon));
        let mut street = crate::made::through(1, &(-15..=15).map(|i| [m[0] + 20.0 * i as f64, m[1]]).collect::<Vec<_>>());
        street.ways = vec![Stretch { from: 0, id: 1, kind: way::RESIDENTIAL, tags: crate::made::tags(&[(key::WIDTH, 950)]) }];
        let mut own = bare(c, 40);
        own.0[0] = Brick { roads: vec![street], ..Default::default() }.object(Kind::Map, c);
        let root = std::env::temp_dir().join(format!("7m-parked-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        write_areas([own], &root);
        let sim = crate::road_bricks_tests::in_world(&root, None);
        let b = crate::world_bricks::of(&sim.world.as_ref().unwrap().root, c).unwrap();
        let starts = crate::challenge_list::marks_in(b.cell, &b.frame);
        let full = b.full(c).unwrap();
        let mut scene = (*full.scene).clone();
        let terrain = m7_scene::join::set_down(&mut scene);
        let (stay, go): (Vec<_>, Vec<_>) = place(&scene, &terrain).into_iter().partition(|p| starts.iter().all(|s| clear_of_start(p, s)));
        assert!(!go.is_empty() && stay.len() > 20, "{} at the start, {} elsewhere", go.len(), stay.len());
        let at = |l: &[Parked]| l.iter().map(|p| (p.kind, p.c.map(f64::to_bits))).collect::<Vec<_>>();
        assert!(at(&full.parked) == at(&stay), "{} parked, {} wanted", full.parked.len(), stay.len());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A two-way street the map gives no width is 5 m wide, just what is to stay free beside a parked vehicle:
    /// where the houses leave it a pavement, vehicles stand there, off its asphalt.
    #[test]
    fn vehicles_are_parked_on_a_street_of_just_the_width_to_stay_free() {
        use crate::made::{cell, middle, ring};
        let (mut map, ground) = village();
        let m = middle(cell());
        map.roads = vec![map.roads.swap_remove(1)];
        map.roads[0].ways[0].tags = Default::default();
        // (houses along both sides, 5.5 m from the street's middle)
        let house = |i: usize| {
            let (x, z) = (m[0] - 290.0 + 18.0 * (i / 2) as f64, m[1] + [-15.5, 5.5][i % 2]);
            m7_osm_format::Line { id: i as u64 + 1, kind: m7_osm_format::house::HOUSE, pts: ring([x, z], [x + 12.0, z + 10.0]), ..Default::default() }
        };
        map.houses = (0..64).map(house).collect();
        (map.barriers, map.land) = Default::default();
        let mut scene = crate::made::joined(&map, &ground);
        let t = m7_scene::join::set_down(&mut scene);
        let widths: Vec<f64> = t.samples(0).iter().map(|q| q.hw[0] + q.hw[1]).collect();
        assert!(widths.iter().all(|w| *w == CLEAR_TWOWAY), "{widths:?}");
        let parked = place(&scene, &t);
        let along: Vec<&Parked> = parked.iter().filter(|p| p.road == 0).collect();
        assert!(!along.is_empty(), "none of {} at its kerbs", parked.len());
        for p in along {
            // (the 0.1 m: a vehicle stands up to 3 degrees askew, a corner that much nearer)
            let d = p.corners(0.0).map(|c| t.nearest_on(0, c[0], c[1]).unwrap().1.abs());
            assert!(d.iter().all(|d| *d >= 0.5 * CLEAR_TWOWAY - 0.1), "{d:?} m from its middle");
        }
    }

    /// A challenge's start is kept clear: of a street's vehicles those over its box, beside it where its board
    /// stands, or at its flag go, and no other.
    #[test]
    fn no_vehicle_is_parked_at_a_start() {
        let (map, ground) = village();
        let brick = crate::made::cell();
        let sim = crate::road_bricks_tests::in_world(&crate::world_folders::set_of("starts", map, ground), None);
        let parked = crate::world_bricks::of(&sim.world.as_ref().unwrap().root, brick).unwrap().full(brick).unwrap().parked.clone();
        assert!(parked.len() > 3, "{} vehicles", parked.len());
        let start = |box_at: [f64; 2], flag_at: [f64; 2]| crate::challenge_list::Marks { box_at, box_yaw: 0.7, flag_at, flag_yaw: 0.0 };
        let far = [parked[0].c[0] + 5000.0, parked[0].c[1]];
        let gone = |s| (0..parked.len()).filter(|n| !clear_of_start(&parked[*n], &s)).collect::<Vec<_>>();
        assert!(gone(start(far, far)).is_empty());
        for (n, p) in parked.iter().enumerate() {
            let off = |q: &Parked| (q.c[0] - p.c[0]).hypot(q.c[1] - p.c[1]);
            for g in [gone(start(p.c, far)), gone(start(far, p.c))] {
                assert!(g.contains(&n) && g.iter().all(|k| off(&parked[*k]) < 16.0), "{n}: {g:?}");
            }
            // Its middle 5 m from the box's: over the box's edge or beside it.
            assert!(gone(start([p.c[0] + 3.0, p.c[1] + 4.0], far)).contains(&n));
        }
    }

    /// No vehicle is parked in a pergola: a bay of vines is in the way all along, as far as its arms reach, a tree by its trunk.
    #[test]
    fn a_bay_of_vines_is_in_the_way_all_along() {
        use m7_scene::format::{Tree, BAYS};
        let mut s = crate::made::town().0.clone();
        let at = crate::made::middle(crate::made::cell()).map(|v| v + 900.0);
        let tree = Tree { p: [at[0] as f32, 0.0, at[1] as f32], height: 2.1, kind: 0, row: None };
        // (2.4 m along its row from the middle, and 1.9 m to a side)
        let places = [[2.4 * 0.6, 2.4 * 0.8], [-1.9 * 0.8, 1.9 * 0.6]].map(|d| [at[0] + d[0], at[1] + d[1]]);
        for (tree, want) in [(tree, false), (Tree { kind: 10, height: BAYS[0][2] as f32, row: Some([0.6, 0.0, 0.8]), ..tree }, true)] {
            s.trees = vec![tree];
            let t = SceneTerrain::new(&s);
            let cx = Ctx::new(&s, &t);
            let on = |p: [f64; 2]| cx.blockers.values().flatten().any(|b| {
                let (d, l2) = ([b.b[0] - b.a[0], b.b[1] - b.a[1]], (b.b[0] - b.a[0]).powi(2) + (b.b[1] - b.a[1]).powi(2));
                let k = if l2 > 0.0 { (((p[0] - b.a[0]) * d[0] + (p[1] - b.a[1]) * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
                (p[0] - b.a[0] - k * d[0]).hypot(p[1] - b.a[1] - k * d[1]) <= b.r
            });
            assert_eq!(places.map(on), [want; 2], "{tree:?}");
        }
    }

    /// A vehicle parked at the roadside is solid in a world: each one a brick draws has its obstacle in the
    /// layout once its ground is read.
    #[test]
    fn a_parked_vehicle_is_solid_in_a_world() {
        use crate::world_store::bits;
        let (map, ground) = village();
        let mut sim = crate::road_bricks_tests::in_world(&crate::world_folders::set_of("parked", map, ground), None);
        let w = sim.world.clone().unwrap();
        let brick = crate::made::cell();
        let parked = crate::world_bricks::of(&w.root, brick).unwrap().full(brick).unwrap().parked.clone();
        assert!(!parked.is_empty(), "nothing parked there");
        for p in parked {
            assert!(w.read_round(p.c, &mut sim.layout), "no ground at {:?}", p.c);
            let want = bits(&crate::vehicles::obstacle(p.kind, p.c, p.yaw));
            assert!(sim.layout.obstacles.iter().any(|o| bits(o) == want), "{:?} at {:?} is not solid", p.kind, p.c);
        }
    }

    /// A street 12 m inside a brick, along its side. From the brick beside it, once the ground round the car is
    /// there (`ready_near`), each vehicle parked within the car's reach is solid, once, where it is drawn; it is
    /// so again after its ground was let go of and read once more; and a car driven at one touches it and does
    /// not get through.
    #[test]
    fn a_vehicle_over_a_bricks_border_is_solid_as_bricks_come_and_go() {
        use crate::controls::shaping::RawInput;
        use crate::world_bricks::BRICK_LEVEL;
        use crate::world_folders::{bare, write_areas};
        use crate::world_store::{bits, HOLD_REACH, TILE_DROP};
        use m7_osm_format::{key, way, Brick, Kind, Stretch};
        use m7_scene::world::TILE_LEVEL;
        let c = crate::made::cell();
        let f = m7_open_format::frame_of(c);
        // (the middle of one of its sides, the way along it and the way in)
        let k = f.corners(c);
        let side = [0, 1].map(|i| 0.5 * (k[0][i] + k[1][i]));
        let l = (k[1][0] - k[0][0]).hypot(k[1][1] - k[0][1]);
        let along = [(k[1][0] - k[0][0]) / l, (k[1][1] - k[0][1]) / l];
        let m = crate::made::middle(c);
        let turn = if (m[0] - side[0]) * -along[1] + (m[1] - side[1]) * along[0] > 0.0 { 1.0 } else { -1.0 };
        let inward = [-along[1] * turn, along[0] * turn];
        let at = |a: f64, b: f64| [0, 1].map(|i| side[i] + a * along[i] + b * inward[i]);
        let mut street = crate::made::through(1, &(-15..=15).map(|i| at(20.0 * i as f64, 12.0)).collect::<Vec<_>>());
        street.ways = vec![Stretch { from: 0, id: 1, kind: way::RESIDENTIAL, tags: crate::made::tags(&[(key::WIDTH, 950)]) }];
        let over = at(0.0, -20.0);
        let beside = f.cell(over[0], over[1], BRICK_LEVEL);
        assert_ne!(beside, c);
        let mut own = bare(c, 40);
        own.0[0] = Brick { roads: vec![street], ..Default::default() }.object(Kind::Map, c);
        let root = std::env::temp_dir().join(format!("7m-parked-border-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        write_areas([own, bare(beside, 40)], &root);
        let mut sim = crate::road_bricks_tests::in_world(&root, None);
        let w = sim.world.clone().unwrap();
        let wait = |sim: &mut crate::sim::Sim, p: [f64; 2], done: &dyn Fn() -> bool| {
            let t0 = std::time::Instant::now();
            while !done() {
                assert!(t0.elapsed().as_secs() < 60, "the ground round {p:?} did not come or go");
                w.pump(p, &mut sim.layout);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        };
        let near: Vec<Parked> = crate::world_bricks::of(&w.root, c).unwrap().full(c).unwrap().parked.iter().filter(|p| (p.c[0] - over[0]).hypot(p.c[1] - over[1]) < HOLD_REACH).cloned().collect();
        assert!(!near.is_empty(), "nothing parked near the side");
        let solid = |sim: &crate::sim::Sim, when: &str| {
            for p in &near {
                let want = bits(&crate::vehicles::obstacle(p.kind, p.c, p.yaw));
                let n = sim.layout.obstacles.iter().filter(|o| bits(o) == want).count();
                assert_eq!(n, 1, "{:?} at {:?}, {when}", p.kind, p.c);
            }
        };
        wait(&mut sim, over, &|| w.ready_near(over));
        solid(&sim, "read from the brick beside it");
        let tile = f.cell(near[0].c[0], near[0].c[1], TILE_LEVEL);
        let away = at(0.0, -2.0 * TILE_DROP);
        wait(&mut sim, away, &|| !w.terrain.has(tile));
        wait(&mut sim, over, &|| w.ready_near(over) && w.terrain.has(tile));
        solid(&sim, "read again");

        // From the middle of the street, 4 m from the vehicle's middle, its nose at the vehicle's side, in first
        // gear. (Half the car's length and half the vehicle's width leave it 1.5 m or so.)
        let p = near[0];
        let from_side = |q: [f64; 2]| (q[0] - side[0]) * inward[0] + (q[1] - side[1]) * inward[1];
        let way = if from_side(p.c) > 12.0 { 1.0 } else { -1.0 };
        let start = [0, 1].map(|i| p.c[i] - 4.0 * way * inward[i]);
        let yaw = (-way * inward[1]).atan2(way * inward[0]);
        sim.teleport_level(0, start, yaw, m7_physics::Terrain::height(&*w.terrain, start[0], start[1]));
        let still = RawInput { direct_pedals: true, direct_steer: true, ..Default::default() };
        let raw = RawInput { throttle: 0.4, direct_pedals: true, direct_steer: true, ..Default::default() };
        let mut force = 0.0f64;
        for tick in 0..4000 {
            if tick == 500 {
                sim.cars[0].queue_shift(true);
            }
            sim.tick(if tick < 500 { &still } else { &raw });
            force = force.max(sim.cars[0].contacts_debug().iter().map(|c| c.force.norm()).sum());
        }
        let q = sim.cars[0].car.cg_position();
        let gone = way * (from_side([q.x, q.z]) - from_side(start));
        assert!(gone > 0.5, "the car did not set off: {gone:.2} m");
        assert!(force > 0.0 && gone < 3.0, "{:?} at {:?}: {force:.0} N, the car went {gone:.2} m of 4", p.kind, p.c);
        let _ = std::fs::remove_dir_all(&root);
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
}
