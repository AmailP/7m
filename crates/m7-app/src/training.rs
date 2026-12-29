//! The off-road training area west of the parking lot, through a gate in the lot's west
//! wall: flat strips of each surface, slope ramps, side slopes, an axle twister, ruts,
//! steps, a ditch and two crests (plain data, no Bevy).
//!
//! Every piece is a lattice of nodes over an axis-aligned rectangle, its heights given
//! at the nodes and planar over the two triangles of each cell (split along the
//! diagonal from node (i, k) to (i + 1, k + 1)). That surface is the physics ground and
//! the drawn ground both (`training_view` draws exactly these triangles), so nothing is
//! drawn above or below what the tyres roll on. A piece's outermost nodes are at height
//! 0, so it meets the yard around it without a step; a "vertical" face is a slope over
//! 2 cm, as the lot's kerbs (finite contact forces). Pieces do not overlap.
//!
//! Coordinates: world X east, Z south, as the lot. `u` is the distance west of the lot's
//! west wall (its inner face at x = −100); every lane runs west, away from the gate.
//!
//! Grounds (see `m7_physics::SoilKind` for the soils' published values):
//! - Concrete (ramps, side slopes, axle twister, steps, ditch, crests): rigid, friction
//!   1.0, the tyre's reference dry surface. ASSUMED: brushed concrete taken as dry
//!   asphalt; no measured figure for it here.
//! - The yard around the pieces and the gravel strip: rigid, the scenes' gravel
//!   friction (`Cover::Gravel`, an estimate flagged there).
//! - The soil strips and soil ramps: the scenes' soils, with the scenes' friction scale
//!   for their cover (ignored on loose ground: the soil's own shear sets the forces).
//!   The mud pit is the mud as a layer `MUD_PIT_DEPTH` deep over firm ground (a choice).

use m7_physics::{Composite, Ground, SoilKind, Terrain};
use m7_scene::format::Cover;

/// x of the lot's west wall, inner face: `u = WALL_X − x`.
pub const WALL_X: f64 = -100.0;
/// The gate in the west wall (z range) [m].
pub const GATE_Z: [f64; 2] = [-6.0, 6.0];
/// The area: x from `AREA_X[0]` to `AREA_X[1]` (the wall's outer face), |z| ≤
/// `AREA_HALF_Z`. Outside it the ground is the lot's as before.
pub const AREA_X: [f64; 2] = [-275.0, -100.6];
pub const AREA_HALF_Z: f64 = 150.0;
/// Depth of the mud pit's soft layer over firm ground [m] (a choice: the depth the
/// soil tests use for mud on firm ground, `m7-physics/tests/soil.rs`; within reach of
/// every car's tyres, so the pit has a bottom; deep mud has none).
pub const MUD_PIT_DEPTH: f64 = 0.15;
/// Concrete's friction scale (ASSUMED equal to the tyre's reference dry asphalt).
pub const CONCRETE_MU: f64 = 1.0;
/// "Vertical" faces: the run of a step or a wall [m].
const FACE: f64 = 0.02;

/// How a piece is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Asphalt,
    Gravel,
    Loam,
    WetSand,
    DrySand,
    Clay,
    Mud,
    DeepMud,
    Concrete,
    /// The circuit's and the yard's own: wet asphalt (the yard's wet pad), the ford's wet
    /// gravel bed, the scrub land and banks round the circuit, the logs' faces.
    WetAsphalt,
    WetGravel,
    Scrub,
    Wood,
    /// The Scrub Loop's windrows: loose graded dirt, lighter than the track.
    Windrow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Strip,
    Ramp,
    Camber,
    Twister,
    Ruts,
    Step,
    Ditch,
    Crest,
    /// A piece of the circuit's or the yard's ground (`circuit`, `test_yard`).
    Course,
}

/// One feature of the area.
#[derive(Clone, Debug)]
pub struct Piece {
    /// Its start point's name (`--at KEY`).
    pub key: &'static str,
    /// What is painted on the yard before it.
    pub label: &'static str,
    pub kind: Kind,
    pub look: Look,
    pub ground: Ground,
    /// Node x (ascending) and z (ascending) [m]: world, or the piece's own axes when it
    /// is turned (`turn`).
    pub xs: Vec<f64>,
    pub zs: Vec<f64>,
    /// A turned piece: its origin (world x, z) and the world directions of its own x and
    /// z axes (unit, on the ground). `None`: the node axes are the world's.
    pub turn: Option<Turn>,
    /// A piece bent round a circle (`ArcFrame`): its own x is the distance along the
    /// centre line, its own z the offset to the right of the way along. `None`: straight.
    pub arc: Option<ArcFrame>,
    /// World bounding box (`rect`), kept: the broad phase asks for it on every query.
    bbox: [f64; 4],
    /// Node heights, `[i * zs.len() + k]` for node (xs[i], zs[k]) [m].
    pub h: Vec<f64>,
    /// Every node at 0 (a strip).
    pub flat: bool,
    /// The lane's centre line (z) and the u of its start point.
    pub centre_z: f64,
    pub start_u: f64,
}

/// A piece bent round a circle (`Piece::arc`): the circle's centre, the angle of the
/// piece's start seen from it, the way round (+1: the angle grows, a right-hand bend with
/// X east and Z south; −1: a left-hand one) and the centre line's radius. Own (s, w) lies
/// at angle `phi0 + d s / r` and radius `r − d w`. The nodes of one s stand on one ray
/// from the centre, so a cell is a trapezoid between two rays and two chords: the drawn
/// triangles are the world triangles between the nodes, and `Piece::height` finds them
/// exactly (by the ray, then the chord), so the physics rolls on the drawn ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcFrame {
    pub c: [f64; 2],
    pub phi0: f64,
    pub d: f64,
    pub r: f64,
}

/// Where a turned piece lies (`Piece::turn`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub origin: [f64; 2],
    pub ax: [f64; 2],
    pub az: [f64; 2],
}

impl Piece {
    /// A lane of heights `f(a, b)` from a profile along it (`along`: (u, a), u
    /// ascending) and one across it (`across`: (z offset from `centre_z`, b), ascending).
    #[allow(clippy::too_many_arguments)]
    fn product(
        key: &'static str,
        label: &'static str,
        kind: Kind,
        look: Look,
        ground: Ground,
        centre_z: f64,
        along: &[(f64, f64)],
        across: &[(f64, f64)],
        f: impl Fn(f64, f64) -> f64,
    ) -> Piece {
        // x ascending is u descending.
        let xs: Vec<f64> = along.iter().rev().map(|&(u, _)| WALL_X - u).collect();
        let zs: Vec<f64> = across.iter().map(|&(z, _)| centre_z + z).collect();
        let mut h = Vec::with_capacity(xs.len() * zs.len());
        for &(_, a) in along.iter().rev() {
            for &(_, b) in across {
                // (Rounding of an analytic zero, e.g. sin(2π), is a zero.)
                let v = f(a, b);
                h.push(if v.abs() < 1e-12 { 0.0 } else { v });
            }
        }
        let flat = h.iter().all(|&v| v == 0.0);
        let start_u = along[0].0 - 4.0;
        Piece {
            key,
            label,
            kind,
            look,
            ground,
            xs,
            zs,
            turn: None,
            arc: None,
            bbox: [0.0; 4],
            h,
            flat,
            centre_z,
            start_u,
        }
        .with_bbox()
    }

    /// A lane of heights `f(s, w)` sampled on a regular lattice: s from 0 to `len` along
    /// it (from `u0` west), w from −`half` to `half` across it (z offset from `centre_z`),
    /// `n_s` × `n_w` cells.
    #[allow(clippy::too_many_arguments)]
    fn lattice(
        key: &'static str,
        label: &'static str,
        kind: Kind,
        look: Look,
        ground: Ground,
        centre_z: f64,
        u0: f64,
        len: f64,
        half: f64,
        n_s: usize,
        n_w: usize,
        f: impl Fn(f64, f64) -> f64,
    ) -> Piece {
        let along: Vec<(f64, f64)> = (0..=n_s)
            .map(|i| {
                (
                    u0 + len * i as f64 / n_s as f64,
                    len * i as f64 / n_s as f64,
                )
            })
            .collect();
        let across: Vec<(f64, f64)> = (0..=n_w)
            .map(|k| {
                (
                    -half + 2.0 * half * k as f64 / n_w as f64,
                    -half + 2.0 * half * k as f64 / n_w as f64,
                )
            })
            .collect();
        Piece::product(key, label, kind, look, ground, centre_z, &along, &across, f)
    }

    /// A piece from its node lattice (own x, z ascending; heights `[i * zs.len() + k]`),
    /// straight in world axes, turned (`turn`) or bent (`arc`). For the circuit and the
    /// yard, which name their own start points (`centre_z`, `start_u` unused).
    #[allow(clippy::too_many_arguments)]
    pub fn grid(
        key: &'static str,
        kind: Kind,
        look: Look,
        ground: Ground,
        xs: Vec<f64>,
        zs: Vec<f64>,
        h: Vec<f64>,
        turn: Option<Turn>,
        arc: Option<ArcFrame>,
    ) -> Piece {
        assert_eq!(h.len(), xs.len() * zs.len(), "{key}");
        let h: Vec<f64> = h
            .into_iter()
            .map(|v| if v.abs() < 1e-12 { 0.0 } else { v })
            .collect();
        let flat = h.iter().all(|&v| v == 0.0);
        Piece {
            key,
            label: "",
            kind,
            look,
            ground,
            xs,
            zs,
            turn,
            arc,
            bbox: [0.0; 4],
            h,
            flat,
            centre_z: 0.0,
            start_u: 0.0,
        }
        .with_bbox()
    }

    /// A piece from every one of its fields as the lot's record holds them
    /// (`lot_record`); its world box is worked out as the builders do (`with_bbox`).
    /// Nodes that do not make a lattice (fewer than two along an axis, heights not one
    /// per node) are an error: a height lookup needs a cell between two nodes.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_record(
        key: &'static str,
        label: &'static str,
        kind: Kind,
        look: Look,
        ground: Ground,
        xs: Vec<f64>,
        zs: Vec<f64>,
        turn: Option<Turn>,
        arc: Option<ArcFrame>,
        h: Vec<f64>,
        flat: bool,
        centre_z: f64,
        start_u: f64,
    ) -> Result<Piece, String> {
        if xs.len() < 2 || zs.len() < 2 || xs.len().checked_mul(zs.len()) != Some(h.len()) {
            return Err(format!(
                "piece {key}: {} heights for {} x {} nodes",
                h.len(),
                xs.len(),
                zs.len()
            ));
        }
        Ok(Piece {
            key,
            label,
            kind,
            look,
            ground,
            xs,
            zs,
            turn,
            arc,
            bbox: [0.0; 4],
            h,
            flat,
            centre_z,
            start_u,
        }
        .with_bbox())
    }

    /// The node rectangle in the piece's own axes: x0, x1, z0, z1.
    fn own_rect(&self) -> [f64; 4] {
        [
            self.xs[0],
            *self.xs.last().unwrap(),
            self.zs[0],
            *self.zs.last().unwrap(),
        ]
    }

    /// World position of the piece's own (x, z).
    pub fn world(&self, x: f64, z: f64) -> [f64; 2] {
        if let Some(a) = self.arc {
            let phi = a.phi0 + a.d * x / a.r;
            let rad = a.r - a.d * z;
            return [a.c[0] + rad * phi.cos(), a.c[1] + rad * phi.sin()];
        }
        match self.turn {
            None => [x, z],
            Some(t) => [
                t.origin[0] + x * t.ax[0] + z * t.az[0],
                t.origin[1] + x * t.ax[1] + z * t.az[1],
            ],
        }
    }

    /// The piece's own (x, z) of a world position.
    #[inline]
    fn own(&self, x: f64, z: f64) -> (f64, f64) {
        match self.turn {
            None => (x, z),
            Some(t) => {
                let (dx, dz) = (x - t.origin[0], z - t.origin[1]);
                (dx * t.ax[0] + dz * t.ax[1], dx * t.az[0] + dz * t.az[1])
            }
        }
    }

    /// The outline's corners, world, in order round it.
    pub fn corners(&self) -> [[f64; 2]; 4] {
        let r = self.own_rect();
        [
            self.world(r[0], r[2]),
            self.world(r[1], r[2]),
            self.world(r[1], r[3]),
            self.world(r[0], r[3]),
        ]
    }

    /// World bounding box: x0, x1, z0, z1 (the outline itself unless turned).
    #[inline]
    pub fn rect(&self) -> [f64; 4] {
        self.bbox
    }

    /// Sets `bbox` from the outline (after building or turning the piece).
    fn with_bbox(mut self) -> Piece {
        self.bbox = self.outline_box();
        self
    }

    fn outline_box(&self) -> [f64; 4] {
        let c: Vec<[f64; 2]> = if self.arc.is_some() {
            // (The outline is chords between nodes: its box is the nodes' box.)
            let (nx, nz) = (self.xs.len(), self.zs.len());
            (0..nx)
                .flat_map(|i| [0, nz - 1].map(|k| self.world(self.xs[i], self.zs[k])))
                .collect()
        } else {
            self.corners().to_vec()
        };
        let mut r = [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ];
        for p in c {
            r = [
                r[0].min(p[0]),
                r[1].max(p[0]),
                r[2].min(p[1]),
                r[3].max(p[1]),
            ];
        }
        r
    }

    pub(crate) fn contains(&self, x: f64, z: f64) -> bool {
        if self.arc.is_some() {
            return self.arc_cell(x, z).is_some();
        }
        let (x, z) = self.own(x, z);
        let r = self.own_rect();
        x >= r[0] && x <= r[1] && z >= r[2] && z <= r[3]
    }

    #[inline]
    pub fn node(&self, i: usize, k: usize) -> f64 {
        self.h[i * self.zs.len() + k]
    }

    /// Height at (x, z) inside the piece: planar over the cell's triangle.
    pub fn height(&self, x: f64, z: f64) -> f64 {
        if self.flat {
            return 0.0;
        }
        if self.arc.is_some() {
            return self
                .arc_cell(x, z)
                .map_or(0.0, |(i, k)| self.arc_height(i, k, x, z));
        }
        let (x, z) = self.own(x, z);
        let (nx, nz) = (self.xs.len(), self.zs.len());
        let i = self.xs.partition_point(|&v| v <= x).clamp(1, nx - 1) - 1;
        let k = self.zs.partition_point(|&v| v <= z).clamp(1, nz - 1) - 1;
        let u = ((x - self.xs[i]) / (self.xs[i + 1] - self.xs[i])).clamp(0.0, 1.0);
        let v = ((z - self.zs[k]) / (self.zs[k + 1] - self.zs[k])).clamp(0.0, 1.0);
        let h00 = self.node(i, k);
        let h11 = self.node(i + 1, k + 1);
        if u >= v {
            let h10 = self.node(i + 1, k);
            h00 + u * (h10 - h00) + v * (h11 - h10)
        } else {
            let h01 = self.node(i, k + 1);
            h00 + v * (h01 - h00) + u * (h11 - h01)
        }
    }

    /// A bent piece: the cell (i, k) whose trapezoid holds (x, z), if any. The cell's
    /// sides are the rays through its nodes and its ends the chords between them; a
    /// chord between two nodes at radius ρ, Δ apart in angle, stands ρ cos(Δ/2) from the
    /// centre along the bisector of the two rays.
    fn arc_cell(&self, x: f64, z: f64) -> Option<(usize, usize)> {
        let a = self.arc?;
        let (vx, vz) = (x - a.c[0], z - a.c[1]);
        let span = *self.xs.last().unwrap() / a.r;
        let tau = std::f64::consts::TAU;
        // Angle along the piece, wrapped round the piece's middle.
        let raw = a.d * (vz.atan2(vx) - a.phi0) - 0.5 * span;
        let t = raw - tau * ((raw + std::f64::consts::PI) / tau).floor() + 0.5 * span;
        if !(0.0..=span).contains(&t) {
            return None;
        }
        let s = t * a.r;
        let nx = self.xs.len();
        let i = self.xs.partition_point(|&v| v <= s).clamp(1, nx - 1) - 1;
        let half = 0.5 * (self.xs[i + 1] - self.xs[i]) / a.r;
        let bis = a.phi0 + a.d * 0.5 * (self.xs[i] + self.xs[i + 1]) / a.r;
        let proj = vx * bis.cos() + vz * bis.sin();
        let ch = |k: usize| (a.r - a.d * self.zs[k]) * half.cos();
        // Distance of chord k from the centre: falls with k on a right-hand bend.
        let (nz, eps) = (self.zs.len(), 1e-9);
        let (lo, hi) = (ch(0).min(ch(nz - 1)), ch(0).max(ch(nz - 1)));
        if proj < lo - eps || proj > hi + eps {
            return None;
        }
        let k = if a.d > 0.0 {
            (0..nz - 1).find(|&k| proj >= ch(k + 1) - eps)
        } else {
            (0..nz - 1).find(|&k| proj <= ch(k + 1) + eps)
        }
        .unwrap_or(nz - 2);
        Some((i, k))
    }

    /// Height at (x, z) on the bent piece's cell (i, k): planar over the world triangle
    /// of the cell that holds it, split along (i, k)-(i + 1, k + 1) as drawn.
    fn arc_height(&self, i: usize, k: usize, x: f64, z: f64) -> f64 {
        let p = |i: usize, k: usize| {
            let w = self.world(self.xs[i], self.zs[k]);
            [w[0], w[1], self.node(i, k)]
        };
        let (a, c) = (p(i, k), p(i + 1, k + 1));
        // Barycentric weights of (x, z) in the triangle a, b, c (plane through them).
        let bary = |b: [f64; 3]| {
            let det = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
            let l1 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (z - c[1])) / det;
            let l2 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (z - c[1])) / det;
            (l1, l2, 1.0 - l1 - l2, b)
        };
        let first = bary(p(i + 1, k));
        let (l1, l2, l3, b) = if first.0.min(first.1).min(first.2) >= -1e-9 {
            first
        } else {
            bary(p(i, k + 1))
        };
        l1 * a[2] + l2 * b[2] + l3 * c[2]
    }

    /// The start point: on the yard 4 m before the lane, facing west (x, z, yaw).
    pub fn start(&self) -> ([f64; 2], f64) {
        ([WALL_X - self.start_u, self.centre_z], std::f64::consts::PI)
    }
}

/// Rigid concrete.
pub fn concrete() -> Ground {
    Ground::rigid(CONCRETE_MU)
}

/// The yard between the pieces: rigid, gravel friction.
pub fn yard() -> Ground {
    Ground::rigid(Cover::Gravel.mu())
}

/// A place outside the lot: its pieces, the ground between them (`yard`, flat at 0) and
/// a broad phase over them. The training area (`Area::new`), the circuit and the yard
/// (`circuit`, `test_yard`) are each one.
#[derive(Clone, Debug)]
pub struct Area {
    pub pieces: Vec<Piece>,
    /// x0, x1, z0, z1: outside it the ground is the lot's.
    pub bounds: [f64; 4],
    /// The ground between the pieces.
    pub yard: Ground,
    /// How the ground between the pieces looks (the tyre sound and marks, `feel`).
    pub yard_look: Look,
    /// The place's ground as one height field (the Scrub Loop's land and track), under
    /// any pieces: where no piece lies, heights and grounds are its own.
    pub field: Option<crate::field::Field>,
    /// Per `CELL` cell of the area: the pieces whose rectangle meets it.
    start: Vec<u32>,
    items: Vec<u32>,
    nx: usize,
    nz: usize,
}

/// Broad-phase cell [m].
const CELL: f64 = 4.0;

/// Slope ramps: (key, label, grade, look, ground).
fn ramps() -> Vec<(&'static str, &'static str, f64, Look, Ground)> {
    let sand = Ground::loose(Cover::Sand.mu(), SoilKind::DrySand.soil());
    let loam = Ground::loose(Cover::Grass.mu(), SoilKind::SandyLoam.soil());
    vec![
        ("ramp-10", "10%", 0.10, Look::Concrete, concrete()),
        ("ramp-20", "20%", 0.20, Look::Concrete, concrete()),
        ("ramp-30", "30%", 0.30, Look::Concrete, concrete()),
        ("ramp-40", "40%", 0.40, Look::Concrete, concrete()),
        ("ramp-50", "50%", 0.50, Look::Concrete, concrete()),
        ("sand-10", "SAND 10%", 0.10, Look::DrySand, sand),
        ("sand-20", "SAND 20%", 0.20, Look::DrySand, sand),
        ("sand-30", "SAND 30%", 0.30, Look::DrySand, sand),
        ("loam-10", "LOAM 10%", 0.10, Look::Loam, loam),
        ("loam-20", "LOAM 20%", 0.20, Look::Loam, loam),
        ("loam-30", "LOAM 30%", 0.30, Look::Loam, loam),
    ]
}

/// Ramp layout [m]: foot at `RAMP_U`, an easing of `EASE` at half the grade at each
/// change of grade, `RAMP_RUN` at the full grade, a flat top `RAMP_TOP` long, and down
/// the far side at the grade or `DOWN_GRADE`, whichever is gentler. Lanes `RAMP_HALF`
/// either side of the centre line, `RAMP_PITCH` apart.
pub const RAMP_U: f64 = 110.0;
pub const EASE: f64 = 2.0;
pub const RAMP_RUN: f64 = 10.0;
pub const RAMP_TOP: f64 = 8.0;
pub const DOWN_GRADE: f64 = 0.20;
pub const RAMP_HALF: f64 = 3.0;
pub const RAMP_PITCH: f64 = 12.0;

/// The height of a ramp of `grade` at the top [m]: half grade over `EASE`, full grade
/// over `RAMP_RUN`, half grade over `EASE`.
pub fn ramp_height(grade: f64) -> f64 {
    grade * (EASE + RAMP_RUN)
}

/// Strips [m]: from `STRIP_U[0]` to `STRIP_U[1]`, 15 m wide side by side from z = −60.
pub const STRIP_U: [f64; 2] = [20.0, 95.0];
pub const STRIP_W: f64 = 15.0;

/// Surface strips: (key, label, look, ground), north to south.
fn strips() -> Vec<(&'static str, &'static str, Look, Ground)> {
    let loose = |c: Cover, k: SoilKind| Ground::loose(c.mu(), k.soil());
    vec![
        ("asphalt", "ASPHALT", Look::Asphalt, Ground::rigid(1.0)),
        (
            "gravel",
            "GRAVEL",
            Look::Gravel,
            Ground::rigid(Cover::Gravel.mu()),
        ),
        (
            "loam",
            "GRASS",
            Look::Loam,
            loose(Cover::Grass, SoilKind::SandyLoam),
        ),
        (
            "wet-sand",
            "WET SAND",
            Look::WetSand,
            loose(Cover::Sand, SoilKind::WetSand),
        ),
        (
            "dry-sand",
            "DRY SAND",
            Look::DrySand,
            loose(Cover::Sand, SoilKind::DrySand),
        ),
        (
            "clay",
            "CLAY",
            Look::Clay,
            loose(Cover::Wetland, SoilKind::Clay),
        ),
        (
            "mud-pit",
            "MUD PIT",
            Look::Mud,
            Ground::loose(
                Cover::Wetland.mu(),
                SoilKind::Mud.soil().with_depth(MUD_PIT_DEPTH),
            ),
        ),
        (
            "deep-mud",
            "DEEP MUD",
            Look::DeepMud,
            loose(Cover::Wetland, SoilKind::Mud),
        ),
    ]
}

/// Side slopes: cross grade, lanes at these z.
pub const CAMBERS: [(&str, &str, f64, f64); 2] = [
    ("camber-15", "CAMBER 15%", 0.15, -76.0),
    ("camber-25", "CAMBER 25%", 0.25, -92.0),
];
/// Width of the side slope [m] (its low edge at the yard's level).
pub const CAMBER_W: f64 = 8.0;
/// Axle twister: humps and holes `TWIST_A` high and deep, `TWIST_P` apart along the
/// lane and `TWIST_T` across it (a hump under one wheel of an axle and a hole under the
/// other, the next axle `TWIST_P` back the other way round: a wheelbase near `TWIST_P`
/// stands on two diagonal humps). Choices: `TWIST_P` within the cars' wheelbases
/// (1.84 m the city car to 2.45 m the cup hatchback, their parameter files), `TWIST_T`
/// at the widest track (1.43 m) so a narrower car's wheels still stand near the crests
/// (the 4x4's 1.25 m: 98 % of the height); `TWIST_A` so that it lifts a wheel on the
/// 4x4, checked by `cars_on_the_20_percent_ramp_and_the_dry_sand` (it lifts one on
/// every car).
pub const TWIST_A: f64 = 0.20;
pub const TWIST_P: f64 = 2.4;
pub const TWIST_T: f64 = 1.4;
pub const TWIST_N: usize = 10;
pub const TWIST_Z: f64 = -108.0;
/// Ruts: two grooves `RUT_D` deep, centres `RUT_TRACK` apart, bottoms `RUT_BOTTOM`
/// wide, in wet loam. Choices: cut by a vehicle a little wider than the widest of ours
/// (1.43 m), so narrower cars run with their inner tyre walls against the grooves'
/// inner sides; walls 10 cm wide for the 20 cm depth.
pub const RUT_D: f64 = 0.20;
pub const RUT_TRACK: f64 = 1.44;
pub const RUT_BOTTOM: f64 = 0.26;
pub const RUTS_Z: f64 = -124.0;
/// Steps: heights [m], lanes at these z; the top is `STEP_TOP` long.
pub const STEPS: [(&str, &str, f64, f64); 2] = [
    ("step-15", "STEP 15 CM", 0.15, 76.0),
    ("step-25", "STEP 25 CM", 0.25, 92.0),
];
pub const STEP_TOP: f64 = 8.0;
/// Ditch: `DITCH_D` deep, `DITCH_BOTTOM` wide at the bottom and `DITCH_TOP` at the top,
/// its line at `DITCH_ANGLE` to the lane.
pub const DITCH_D: f64 = 0.5;
pub const DITCH_BOTTOM: f64 = 1.0;
pub const DITCH_TOP: f64 = 3.0;
pub const DITCH_ANGLE: f64 = std::f64::consts::FRAC_PI_4;
pub const DITCH_LEN: f64 = 18.0;
pub const DITCH_U: f64 = 35.0;
pub const DITCH_Z: f64 = 108.0;
/// Crests: (key, label, grade either side, lane z); `CREST_RUN` up, a sharp top,
/// `CREST_RUN` down.
pub const CRESTS: [(&str, &str, f64, f64); 2] = [
    ("crest-20", "CREST 20%", 0.20, 124.0),
    ("crest-40", "CREST 40%", 0.40, 140.0),
];
pub const CREST_RUN: f64 = 3.0;

impl Area {
    /// The training area, built once (it never changes while the game runs).
    pub fn shared() -> &'static Area {
        static A: std::sync::OnceLock<Area> = std::sync::OnceLock::new();
        A.get_or_init(Area::new)
    }

    pub fn new() -> Area {
        let mut pieces = Vec::new();
        // Surface strips.
        for (j, (key, label, look, ground)) in strips().into_iter().enumerate() {
            let z0 = -60.0 + STRIP_W * j as f64;
            let c = z0 + 0.5 * STRIP_W;
            pieces.push(Piece::product(
                key,
                label,
                Kind::Strip,
                look,
                ground,
                c,
                &[(STRIP_U[0], 0.0), (STRIP_U[1], 0.0)],
                &[(-0.5 * STRIP_W, 0.0), (0.5 * STRIP_W, 0.0)],
                |_, _| 0.0,
            ));
        }
        // Slope ramps.
        for (j, (key, label, g, look, ground)) in ramps().into_iter().enumerate() {
            let c = -60.0 + RAMP_PITCH * j as f64;
            let top = ramp_height(g);
            let d = g.min(DOWN_GRADE);
            let u1 = RAMP_U + 2.0 * EASE + RAMP_RUN;
            let u2 = u1 + RAMP_TOP;
            // Down: half grade over EASE, the grade, half grade over EASE.
            let down_run = (top - d * EASE) / d;
            let along = [
                (RAMP_U, 0.0),
                (RAMP_U + EASE, 0.5 * g * EASE),
                (RAMP_U + EASE + RAMP_RUN, 0.5 * g * EASE + g * RAMP_RUN),
                (u1, top),
                (u2, top),
                (u2 + EASE, top - 0.5 * d * EASE),
                (u2 + EASE + down_run, 0.5 * d * EASE),
                (u2 + 2.0 * EASE + down_run, 0.0),
            ];
            let across = [
                (-RAMP_HALF - FACE, 0.0),
                (-RAMP_HALF, 1.0),
                (RAMP_HALF, 1.0),
                (RAMP_HALF + FACE, 0.0),
            ];
            pieces.push(Piece::product(
                key,
                label,
                Kind::Ramp,
                look,
                ground,
                c,
                &along,
                &across,
                |a, b| a * b,
            ));
        }
        // Side slopes: rising to the north across CAMBER_W, a 1 m flat top, back down at
        // 60 %; twisting in from flat over 10 m at either end.
        for (key, label, g, c) in CAMBERS {
            let rise = g * CAMBER_W;
            let back = rise / 0.6;
            let across = [
                (-CAMBER_W / 2.0 - 1.0 - back, 0.0),
                (-CAMBER_W / 2.0 - 1.0, rise),
                (-CAMBER_W / 2.0, rise),
                (CAMBER_W / 2.0, 0.0),
            ];
            let along = [(20.0, 0.0), (30.0, 1.0), (70.0, 1.0), (80.0, 0.0)];
            pieces.push(Piece::product(
                key,
                label,
                Kind::Camber,
                Look::Concrete,
                concrete(),
                c,
                &along,
                &across,
                |a, b| a * b,
            ));
        }
        // Axle twister.
        {
            let len = TWIST_P * TWIST_N as f64;
            let half = 2.0 * TWIST_T;
            let ns = (len / 0.2).round() as usize;
            let nw = 32;
            pieces.push(Piece::lattice(
                "twister",
                "TWISTER",
                Kind::Twister,
                Look::Concrete,
                concrete(),
                TWIST_Z,
                22.0,
                len,
                half,
                ns,
                nw,
                |s, w| {
                    TWIST_A
                        * (std::f64::consts::PI * s / TWIST_P).sin()
                        * (std::f64::consts::PI * w / TWIST_T).sin()
                },
            ));
        }
        // Ruts in wet loam, deepening over 4 m at either end.
        {
            let (a, b) = (
                0.5 * RUT_TRACK - 0.5 * RUT_BOTTOM,
                0.5 * RUT_TRACK + 0.5 * RUT_BOTTOM,
            );
            let wall = 0.10;
            let across = [
                (-6.0, 0.0),
                (-b - wall, 0.0),
                (-b, 1.0),
                (-a, 1.0),
                (-a + wall, 0.0),
                (a - wall, 0.0),
                (a, 1.0),
                (b, 1.0),
                (b + wall, 0.0),
                (6.0, 0.0),
            ];
            let along = [(20.0, 0.0), (24.0, 1.0), (76.0, 1.0), (80.0, 0.0)];
            let wet_loam = Ground::loose(Cover::Grass.mu(), SoilKind::WetLoam.soil());
            pieces.push(Piece::product(
                "ruts",
                "RUTS",
                Kind::Ruts,
                Look::Loam,
                wet_loam,
                RUTS_Z,
                &along,
                &across,
                |a, b| -RUT_D * a * b,
            ));
        }
        // Steps up and down, square faces.
        for (key, label, hgt, c) in STEPS {
            let along = [
                (30.0, 0.0),
                (30.0 + FACE, hgt),
                (30.0 + STEP_TOP, hgt),
                (30.0 + STEP_TOP + FACE, 0.0),
            ];
            let across = [
                (-5.0 - FACE, 0.0),
                (-5.0, 1.0),
                (5.0, 1.0),
                (5.0 + FACE, 0.0),
            ];
            pieces.push(Piece::product(
                key,
                label,
                Kind::Step,
                Look::Concrete,
                concrete(),
                c,
                &along,
                &across,
                |a, b| a * b,
            ));
        }
        // Ditch at an angle: a straight ditch DITCH_LEN long across the lane at
        // DITCH_ANGLE to it, its line through the lane's centre DITCH_U west of the wall,
        // its depth fading out over the last metre at either end.
        {
            let (hb, ht) = (0.5 * DITCH_BOTTOM, 0.5 * DITCH_TOP);
            let across = [(-ht, 0.0), (-hb, 1.0), (hb, 1.0), (ht, 0.0)];
            let hl = 0.5 * DITCH_LEN;
            let along = [(-hl, 0.0), (-hl + 1.0, 1.0), (hl - 1.0, 1.0), (hl, 0.0)];
            let xs: Vec<f64> = across.iter().map(|a| a.0).collect();
            let zs: Vec<f64> = along.iter().map(|a| a.0).collect();
            let h = across
                .iter()
                .flat_map(|a| along.iter().map(move |b| -DITCH_D * a.1 * b.1))
                .collect();
            // The line runs west-south-west at DITCH_ANGLE to the lane (heading west).
            let (sa, ca) = DITCH_ANGLE.sin_cos();
            let az = [-ca, sa];
            let ax = [az[1], -az[0]];
            let mut p = Piece {
                key: "ditch",
                label: "DITCH",
                kind: Kind::Ditch,
                look: Look::Concrete,
                ground: concrete(),
                xs,
                zs,
                turn: Some(Turn {
                    origin: [WALL_X - DITCH_U, DITCH_Z],
                    ax,
                    az,
                }),
                arc: None,
                h,
                flat: false,
                centre_z: DITCH_Z,
                start_u: 0.0,
                bbox: [0.0; 4],
            }
            .with_bbox();
            p.start_u = WALL_X - p.rect()[1] - 4.0;
            pieces.push(p);
        }
        // Crests: straight up, a sharp top, straight down.
        for (key, label, g, c) in CRESTS {
            let top = g * CREST_RUN;
            let along = [
                (25.0, 0.0),
                (25.0 + CREST_RUN, top),
                (25.0 + 2.0 * CREST_RUN, 0.0),
            ];
            let across = [
                (-5.0 - FACE, 0.0),
                (-5.0, 1.0),
                (5.0, 1.0),
                (5.0 + FACE, 0.0),
            ];
            pieces.push(Piece::product(
                key,
                label,
                Kind::Crest,
                Look::Concrete,
                concrete(),
                c,
                &along,
                &across,
                |a, b| a * b,
            ));
        }

        Area::with_pieces(
            pieces,
            [AREA_X[0], AREA_X[1], -AREA_HALF_Z, AREA_HALF_Z],
            yard(),
            Look::Gravel,
        )
    }

    /// A place of these pieces inside `bounds` (x0, x1, z0, z1), `yard` between them,
    /// looking like `yard_look`.
    pub fn with_pieces(
        pieces: Vec<Piece>,
        bounds: [f64; 4],
        yard: Ground,
        yard_look: Look,
    ) -> Area {
        let nx = ((bounds[1] - bounds[0]) / CELL).ceil() as usize;
        let nz = ((bounds[3] - bounds[2]) / CELL).ceil() as usize;
        let mut a = Area {
            pieces,
            bounds,
            yard,
            yard_look,
            field: None,
            start: Vec::new(),
            items: Vec::new(),
            nx,
            nz,
        };
        let mut lists: Vec<Vec<u32>> = vec![Vec::new(); nx * nz];
        for (p, piece) in a.pieces.iter().enumerate() {
            let r = piece.rect();
            let (i0, i1) = (a.ix(r[0]), a.ix(r[1]));
            let (k0, k1) = (a.kz(r[2]), a.kz(r[3]));
            for i in i0..=i1 {
                for k in k0..=k1 {
                    lists[i * nz + k].push(p as u32);
                }
            }
        }
        let mut start = Vec::with_capacity(nx * nz + 1);
        let mut items = Vec::new();
        for l in &lists {
            start.push(items.len() as u32);
            items.extend_from_slice(l);
        }
        start.push(items.len() as u32);
        a.start = start;
        a.items = items;
        a
    }

    /// A place whose ground is a height field (`field::Field`) inside `bounds`, no pieces.
    pub fn with_field(field: crate::field::Field, bounds: [f64; 4], yard: Ground) -> Area {
        let mut a = Area::with_pieces(Vec::new(), bounds, yard, Look::Scrub);
        a.field = Some(field);
        a
    }

    #[inline]
    fn ix(&self, x: f64) -> usize {
        (((x - self.bounds[0]) / CELL).floor().max(0.0) as usize).min(self.nx - 1)
    }
    #[inline]
    fn kz(&self, z: f64) -> usize {
        (((z - self.bounds[2]) / CELL).floor().max(0.0) as usize).min(self.nz - 1)
    }

    /// Whether (x, z) is in the training area (else the lot's ground applies).
    #[inline]
    pub fn covers(x: f64, z: f64) -> bool {
        (AREA_X[0]..=AREA_X[1]).contains(&x) && z.abs() <= AREA_HALF_Z
    }

    /// Whether (x, z) is in this place.
    #[inline]
    pub fn holds(&self, x: f64, z: f64) -> bool {
        let b = &self.bounds;
        x >= b[0] && x <= b[1] && z >= b[2] && z <= b[3]
    }

    fn overlaps(&self, x0: f64, x1: f64, z0: f64, z1: f64) -> bool {
        let b = &self.bounds;
        x1 >= b[0] && x0 <= b[1] && z1 >= b[2] && z0 <= b[3]
    }

    /// The piece under (x, z) (in the area).
    pub fn piece_at(&self, x: f64, z: f64) -> Option<&Piece> {
        let c = self.ix(x) * self.nz + self.kz(z);
        self.items[self.start[c] as usize..self.start[c + 1] as usize]
            .iter()
            .map(|&p| &self.pieces[p as usize])
            .find(|p| p.contains(x, z))
    }

    pub fn piece(&self, key: &str) -> Option<&Piece> {
        self.pieces.iter().find(|p| p.key == key)
    }

    /// Height at (x, z) in the area.
    pub fn height(&self, x: f64, z: f64) -> f64 {
        match (self.piece_at(x, z), &self.field) {
            (Some(p), _) => p.height(x, z),
            (None, Some(f)) => f.height(x, z),
            (None, None) => 0.0,
        }
    }

    /// Ground at (x, z) in the area.
    pub fn ground(&self, x: f64, z: f64) -> Ground {
        match (self.piece_at(x, z), &self.field) {
            (Some(p), _) => p.ground,
            (None, Some(f)) => f.surface(x, z).ground,
            (None, None) => self.yard,
        }
    }

    /// How the ground at (x, z) in the area looks (the tyre sound and marks, `feel`).
    pub fn look_at(&self, x: f64, z: f64) -> Look {
        match (self.piece_at(x, z), &self.field) {
            (Some(p), _) => p.look,
            (None, Some(f)) => f.surface(x, z).look,
            (None, None) => self.yard_look,
        }
    }

    /// The highest ground in the square of half side `r` round (x, z) (at least the
    /// ground at the centre): sampled every 5 cm, finer than any piece's cells except
    /// the 2 cm faces, whose tops are on the samples' lattice of the piece next to them
    /// within 5 cm of height change (a step's top is flat). For a reset, not the hot path.
    pub fn highest_near(&self, x: f64, z: f64, r: f64) -> f64 {
        let n = (2.0 * r / 0.05).ceil() as i32;
        let mut top = self.height(x, z);
        for i in 0..=n {
            for k in 0..=n {
                let (px, pz) = (
                    x - r + 2.0 * r * i as f64 / n as f64,
                    z - r + 2.0 * r * k as f64 / n as f64,
                );
                if self.holds(px, pz) {
                    top = top.max(self.height(px, pz));
                }
            }
        }
        if let Some(h) = self.field.as_ref().and_then(|f| f.highest_node(x, z, r)) {
            top = top.max(h);
        }
        // Every node of a piece inside the square (the humps' and crests' tops).
        for p in &self.pieces {
            let b = p.rect();
            if p.flat || b[0] > x + r || b[1] < x - r || b[2] > z + r || b[3] < z - r {
                continue;
            }
            for (i, &nx) in p.xs.iter().enumerate() {
                for (k, &nz) in p.zs.iter().enumerate() {
                    let w = p.world(nx, nz);
                    if (w[0] - x).abs() <= r && (w[1] - z).abs() <= r {
                        top = top.max(p.node(i, k));
                    }
                }
            }
        }
        top
    }

    /// Whether the rectangle meets no piece with any height.
    fn flat(&self, x0: f64, x1: f64, z0: f64, z1: f64) -> bool {
        if self.field.as_ref().is_some_and(|f| !f.flat(x0, x1, z0, z1)) {
            return false;
        }
        let (i0, i1) = (self.ix(x0), self.ix(x1));
        let (k0, k1) = (self.kz(z0), self.kz(z1));
        for i in i0..=i1 {
            for k in k0..=k1 {
                let c = i * self.nz + k;
                for &p in &self.items[self.start[c] as usize..self.start[c + 1] as usize] {
                    let p = &self.pieces[p as usize];
                    let r = p.rect();
                    if !p.flat && r[0] <= x1 && r[1] >= x0 && r[2] <= z1 && r[3] >= z0 {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Named start points: "offroad" (the yard outside the gate, facing west) and every
    /// piece's key.
    pub fn start(&self, name: &str) -> Option<([f64; 2], f64)> {
        let name = name.trim().to_ascii_lowercase();
        if name == "offroad" {
            return Some(([WALL_X - 6.0, 0.0], std::f64::consts::PI));
        }
        self.piece(&name).map(|p| p.start())
    }

    /// Every start point name.
    pub fn start_names(&self) -> Vec<&'static str> {
        std::iter::once("offroad")
            .chain(self.pieces.iter().map(|p| p.key))
            .collect()
    }
}

/// The place outside the lot holding (x, z) (for a reset, not the hot path).
pub fn place_at(x: f64, z: f64) -> Option<&'static Area> {
    if Area::covers(x, z) {
        return Some(Area::shared());
    }
    // (The challenges' ground, in the table's order: `challenges`.)
    crate::challenges::Place::lot()
        .map(|(_, ch)| (ch.area)())
        .find(|a| a.holds(x, z))
}

impl Default for Area {
    fn default() -> Self {
        Area::new()
    }
}

/// The lot's ground (`Layout::terrain`) and the places outside its walls: the training
/// area outside the west wall, then each challenge's ground in the table's order
/// (`challenges`: the circuit outside the east wall, the yard outside the south wall)
/// (`areas`, in that order). Inside the lot every query goes straight to the
/// lot's own terrain, so the lot drives exactly as before.
pub struct LotTerrain {
    pub lot: Composite,
    pub areas: Vec<Area>,
}

impl LotTerrain {
    /// The place holding (x, z), if any.
    #[inline]
    pub fn area_at(&self, x: f64, z: f64) -> Option<&Area> {
        self.areas.iter().find(|a| a.holds(x, z))
    }
}

impl Terrain for LotTerrain {
    #[inline]
    fn height(&self, x: f64, z: f64) -> f64 {
        match self.area_at(x, z) {
            Some(a) => a.height(x, z),
            None => self.lot.height(x, z),
        }
    }
    #[inline]
    fn mu_scale(&self, x: f64, z: f64) -> f64 {
        match self.area_at(x, z) {
            Some(a) => a.ground(x, z).mu_scale,
            None => self.lot.mu_scale(x, z),
        }
    }
    fn flat_region(&self, x0: f64, x1: f64, z0: f64, z1: f64) -> Option<f64> {
        let lot = self.lot.flat_region(x0, x1, z0, z1);
        // (The lot's ground and the places' yards are all at 0.)
        match lot {
            Some(h)
                if self
                    .areas
                    .iter()
                    .all(|a| !a.overlaps(x0, x1, z0, z1) || a.flat(x0, x1, z0, z1)) =>
            {
                Some(h)
            }
            _ => None,
        }
    }
    #[inline]
    fn ground_near(&self, x: f64, z: f64, y: f64) -> Ground {
        match self.area_at(x, z) {
            Some(a) => a.ground(x, z),
            None => self.lot.ground_near(x, z, y),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Layout;

    fn at(a: &Area, key: &str, u: f64, dz: f64) -> (f64, f64, Ground) {
        let p = a.piece(key).unwrap();
        let (x, z) = (WALL_X - u, p.centre_z + dz);
        (x, z, a.ground(x, z))
    }

    #[test]
    fn pieces_do_not_overlap_and_stay_in_the_area() {
        let a = Area::new();
        for (i, p) in a.pieces.iter().enumerate() {
            let r = p.rect();
            assert!(
                Area::covers(r[0], r[2]) && Area::covers(r[1], r[3]),
                "{} outside the area",
                p.key
            );
            assert!(r[1] < WALL_X - 10.0, "{} too near the wall", p.key);
            // Edges at 0: continuous with the yard.
            let (nx, nz) = (p.xs.len(), p.zs.len());
            for i in 0..nx {
                assert_eq!(p.node(i, 0), 0.0, "{}", p.key);
                assert_eq!(p.node(i, nz - 1), 0.0, "{}", p.key);
            }
            for k in 0..nz {
                assert!(
                    p.node(0, k).abs() < 1e-12 && p.node(nx - 1, k).abs() < 1e-12,
                    "{} end {k}: {} {}",
                    p.key,
                    p.node(0, k),
                    p.node(nx - 1, k)
                );
            }
            for q in &a.pieces[i + 1..] {
                let s = q.rect();
                let apart = r[1] <= s[0] || s[1] <= r[0] || r[3] <= s[2] || s[3] <= r[2];
                assert!(apart, "{} overlaps {}", p.key, q.key);
            }
        }
        // The gate's way out is the yard.
        assert!(a.piece_at(WALL_X - 3.0, 0.0).is_none());
    }

    #[test]
    fn feature_heights_and_grounds() {
        let a = Area::new();
        let t = Layout::parking_lot().terrain();
        let h = |x: f64, z: f64| t.height(x, z);
        let soil = |g: Ground| g.soil.map(|s| (s.n, s.k_phi, s.depth));
        // Strips: flat, their soils.
        for (key, kind) in [
            ("loam", Some(SoilKind::SandyLoam)),
            ("wet-sand", Some(SoilKind::WetSand)),
            ("dry-sand", Some(SoilKind::DrySand)),
            ("clay", Some(SoilKind::Clay)),
            ("deep-mud", Some(SoilKind::Mud)),
            ("asphalt", None),
            ("gravel", None),
        ] {
            for (u, dz) in [(21.0, 0.0), (57.5, -7.0), (94.0, 7.0)] {
                let (x, z, g) = at(&a, key, u, dz);
                assert_eq!(h(x, z), 0.0, "{key}");
                assert_eq!(
                    soil(g),
                    kind.map(|k| soil(Ground::loose(1.0, k.soil())).unwrap()),
                    "{key} at {u}"
                );
                assert_eq!(t.ground_near(x, z, 0.0), g);
            }
        }
        let (_, _, g) = at(&a, "asphalt", 50.0, 0.0);
        assert_eq!(g, Ground::rigid(1.0));
        let (_, _, g) = at(&a, "gravel", 50.0, 0.0);
        assert_eq!(g, Ground::rigid(Cover::Gravel.mu()));
        let (_, _, g) = at(&a, "mud-pit", 50.0, 0.0);
        assert_eq!(g.soil.unwrap().depth, MUD_PIT_DEPTH);
        // Yard: gravel, flat.
        assert_eq!(t.ground_near(WALL_X - 10.0, 0.0, 0.0), yard());
        assert_eq!(h(WALL_X - 100.0, 0.0), 0.0);
        // Ramps: the grade on the main run, the top, the way down.
        for (key, g) in [
            ("ramp-10", 0.1),
            ("ramp-20", 0.2),
            ("ramp-30", 0.3),
            ("ramp-40", 0.4),
            ("ramp-50", 0.5),
            ("sand-20", 0.2),
            ("loam-30", 0.3),
        ] {
            let c = a.piece(key).unwrap().centre_z;
            let x = |u: f64| WALL_X - u;
            let slope = (h(x(RAMP_U + 8.0), c) - h(x(RAMP_U + 4.0), c)) / 4.0;
            assert!((slope - g).abs() < 1e-9, "{key}: {slope}");
            let top = ramp_height(g);
            assert!(
                (h(x(RAMP_U + 2.0 * EASE + RAMP_RUN + 4.0), c + 2.5) - top).abs() < 1e-9,
                "{key} top"
            );
            let d = g.min(DOWN_GRADE);
            let u2 = RAMP_U + 2.0 * EASE + RAMP_RUN + RAMP_TOP;
            let down = (h(x(u2 + 4.0), c) - h(x(u2 + 6.0), c)) / 2.0;
            assert!((down - d).abs() < 1e-9, "{key} down {down}");
            // The side wall: full height 1 cm inside, nothing 3 cm outside.
            assert!((h(x(u2 - 1.0), c + RAMP_HALF - 0.001) - top).abs() < 1e-9);
            assert_eq!(h(x(u2 - 1.0), c + RAMP_HALF + 0.03), 0.0);
        }
        let (x, z, g) = at(&a, "sand-10", RAMP_U + 6.0, 0.0);
        assert_eq!(soil(g), soil(Ground::loose(1.0, SoilKind::DrySand.soil())));
        assert!(h(x, z) > 0.4);
        let (_, _, g) = at(&a, "ramp-40", RAMP_U + 6.0, 0.0);
        assert_eq!(g, concrete());
        // Side slopes: the cross grade in the middle.
        for (key, _, g, c) in CAMBERS {
            let x = WALL_X - 50.0;
            let cross = (h(x, c - 2.0) - h(x, c + 2.0)) / 4.0;
            assert!((cross - g).abs() < 1e-9, "{key}: {cross}");
            assert_eq!(h(x, c + CAMBER_W / 2.0), 0.0);
        }
        // Twister: a hump and a hole at the wheel stations.
        let x0 = WALL_X - 22.0;
        let hump = h(x0 - 0.5 * TWIST_P, TWIST_Z + 0.5 * TWIST_T);
        let hole = h(x0 - 0.5 * TWIST_P, TWIST_Z - 0.5 * TWIST_T);
        assert!(
            hump.abs() > 0.97 * TWIST_A && (hump + hole).abs() < 1e-9,
            "{hump} {hole}"
        );
        let next = h(x0 - 1.5 * TWIST_P, TWIST_Z + 0.5 * TWIST_T);
        assert!(
            (next + hump).abs() < 1e-9,
            "the next axle station the other way: {next}"
        );
        // Ruts: the bottom, the crown between them, wet loam.
        let (x, z, g) = at(&a, "ruts", 50.0, 0.5 * RUT_TRACK);
        assert!((h(x, z) + RUT_D).abs() < 1e-9);
        assert_eq!(h(x, RUTS_Z), 0.0);
        assert_eq!(soil(g), soil(Ground::loose(1.0, SoilKind::WetLoam.soil())));
        // Steps.
        for (key, _, hgt, c) in STEPS {
            assert_eq!(h(WALL_X - 29.9, c), 0.0, "{key}");
            assert!((h(WALL_X - 30.1, c) - hgt).abs() < 1e-9, "{key}");
            assert!(
                (h(WALL_X - 30.01, c) - 0.5 * hgt).abs() < 1e-9,
                "{key} face"
            );
            assert_eq!(h(WALL_X - 38.1, c), 0.0, "{key}");
        }
        // Ditch: full depth on its line at the lane's centre, nothing far off it.
        assert!((h(WALL_X - 35.0, DITCH_Z) + DITCH_D).abs() < 1e-9);
        assert_eq!(h(WALL_X - 25.0, DITCH_Z), 0.0);
        // Its line crosses the lane at 45°: 3 m along, 3 m across.
        assert!((h(WALL_X - 38.0, DITCH_Z + 3.0) + DITCH_D).abs() < 1e-9);
        // Crests.
        for (key, _, g, c) in CRESTS {
            assert!(
                (h(WALL_X - 25.0 - CREST_RUN, c) - g * CREST_RUN).abs() < 1e-9,
                "{key}"
            );
            assert!((h(WALL_X - 26.0, c) - g).abs() < 1e-9, "{key}");
            assert_eq!(h(WALL_X - 31.0, c), 0.0, "{key}");
        }
    }

    #[test]
    fn the_lot_is_unchanged() {
        // Every query inside the lot (and anywhere outside the places: this area, the
        // circuit and the yard, each checked by its own tests) is the lot's own.
        let in_place = |x: f64, z: f64| {
            [crate::circuit::BOUNDS, crate::test_yard::BOUNDS]
                .iter()
                .any(|b| x >= b[0] - 0.6 && x <= b[1] + 0.6 && z >= b[2] - 0.6 && z <= b[3] + 0.6)
        };
        let l = Layout::parking_lot();
        let lot = Composite::new(0.0, &l.ground.iter().map(|g| g.feature).collect::<Vec<_>>());
        let t = l.terrain();
        let mut n = 0;
        let mut x = -100.55;
        while x < 130.0 {
            let mut z = -80.0;
            while z < 80.0 {
                if in_place(x, z) {
                    z += 0.37;
                    continue;
                }
                assert_eq!(
                    t.height(x, z).to_bits(),
                    lot.height(x, z).to_bits(),
                    "{x} {z}"
                );
                assert_eq!(t.ground_near(x, z, 0.0), lot.ground_near(x, z, 0.0));
                assert_eq!(
                    t.flat_region(x - 0.6, x + 0.6, z - 0.6, z + 0.6),
                    lot.flat_region(x - 0.6, x + 0.6, z - 0.6, z + 0.6)
                );
                n += 1;
                z += 0.37;
            }
            x += 0.41;
        }
        assert!(n > 150_000, "{n}");
        // Rectangles reaching into the area from the gate: flat (the yard is flat there).
        assert_eq!(t.flat_region(-101.0, -99.0, -1.0, 1.0), Some(0.0));
        // Near a piece: not flat.
        assert_eq!(
            t.flat_region(WALL_X - 31.0, WALL_X - 29.0, 75.0, 77.0),
            None
        );
    }

    #[test]
    fn reset_lift_sees_the_twisters_humps() {
        // A point on the twister's centreline between humps: the ground there is at 0,
        // humps 20 cm high stand within a wheelbase and half a track of it.
        let a = Area::new();
        let p = a.piece("twister").unwrap();
        let x = p.rect()[1] - 2.4 * 2.0;
        let h0 = a.height(x, TWIST_Z);
        let top = a.highest_near(x, TWIST_Z, 2.6);
        assert!(h0.abs() < 0.02, "{h0}");
        assert!(top > TWIST_A - 0.01, "{top}");
        // On the flat yard nothing is lifted.
        assert_eq!(a.highest_near(-120.0, 0.0, 2.6), 0.0);
    }

    #[test]
    fn start_points() {
        let a = Area::new();
        for name in a.start_names() {
            let (p, yaw) = a.start(name).unwrap();
            assert!(Area::covers(p[0], p[1]), "{name}");
            assert_eq!(a.height(p[0], p[1]), 0.0, "{name} starts on flat ground");
            assert_eq!(yaw, std::f64::consts::PI);
        }
        assert!(a.start("nowhere").is_none());
    }

    // -----------------------------------------------------------------------------------
    // The cars in the area (a report: printed, not tuned; only sanity is asserted).
    // -----------------------------------------------------------------------------------

    use crate::cars::CarKind;
    use crate::controls::settings::Settings;
    use crate::controls::shaping::RawInput;
    use crate::sim::{Sim, DT};
    use m7_physics::nalgebra::Point3;

    const CARS: [(&str, CarKind, bool); 9] = [
        ("scheggia", CarKind::Scheggia, false),
        ("il Camoscio, lever out", CarKind::Camoscio, false),
        ("il Camoscio, lever in", CarKind::Camoscio, true),
        ("la Piera", CarKind::Piera, false),
        ("la Peperina", CarKind::Peperina, false),
        ("paciosa", CarKind::Paciosa, false),
        ("berta", CarKind::Berta, false),
        ("la Gipippa, lever out", CarKind::Gipippa, false),
        ("la Gipippa, lever in", CarKind::Gipippa, true),
    ];

    fn sim_for(kind: CarKind, lever: bool) -> Sim {
        let mut sim = Sim::new();
        sim.set_car(0, kind);
        if lever {
            sim.cars[0].toggle_transfer();
        }
        sim
    }

    fn steer_to(sim: &Sim, target: [f64; 2]) -> f64 {
        let l = sim.cars[0]
            .car
            .chassis_pose()
            .inverse_transform_point(&Point3::new(target[0], 0.0, target[1]));
        (3.0 * l.z.atan2(l.x.max(0.1))).clamp(-1.0, 1.0)
    }

    /// A driver holding `target` m/s on the lane's centre line; on soil (`feather`) never
    /// letting the fastest wheel's rim run more than 25 % (plus 0.1 m/s) ahead of the car
    /// (feathering against wheelspin, as `m7-physics/tests/soil.rs`). State: (integral,
    /// feather).
    fn drive(sim: &Sim, z: f64, target: f64, feather: bool, st: &mut (f64, f64)) -> RawInput {
        let v = sim.cars[0].car.telemetry().speed.max(0.0);
        let p = sim.cars[0].car.params();
        let r = [
            p.tyre_front.radius,
            p.tyre_front.radius,
            p.tyre_rear.radius,
            p.tyre_rear.radius,
        ];
        let w = sim.cars[0].car.telemetry().wheels;
        // (Forward spin positive: a car rolling back has no wheelspin.)
        let rim = (0..4)
            .map(|k| w[k].spin_speed * r[k])
            .fold(f64::MIN, f64::max);
        st.0 = (st.0 + (target - v) * 0.8 * DT).clamp(0.0, 1.0);
        st.1 = if feather {
            (st.1 + (1.25 * v + 0.1 - rim) * DT).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let th = (st.0 + 0.4 * (target - v)).clamp(0.0, 1.0).min(st.1);
        let cg = sim.cars[0].car.cg_position();
        // (Pedals as a wheel's: used as given, no keyboard ramp or throttle aid.)
        RawInput {
            steer: steer_to(sim, [cg.x - 15.0, z]),
            throttle: th,
            direct_pedals: true,
            ..Default::default()
        }
    }

    fn u_of(sim: &Sim) -> f64 {
        WALL_X - sim.cars[0].car.cg_position().x
    }

    /// On the 20 % concrete ramp: (reached mid-slope, drift while held on the brake for
    /// 3 s [m], rolled back at the restart [m], seconds from the restart to the top).
    fn ramp_run(kind: CarKind, lever: bool) -> (bool, f64, f64, Option<f64>) {
        let area = Area::new();
        let mut sim = sim_for(kind, lever);
        let (p, yaw) = area.start("ramp-20").unwrap();
        let z = p[1];
        sim.teleport(0, p, yaw);
        for _ in 0..300 {
            sim.tick(&RawInput::default());
        }
        let mid = RAMP_U + EASE + 0.5 * RAMP_RUN;
        let mut st = (0.0, 1.0);
        let mut reached = false;
        for _ in 0..(30.0 / DT) as usize {
            let raw = drive(&sim, z, 2.5, false, &mut st);
            sim.tick(&raw);
            if u_of(&sim) >= mid {
                reached = true;
                break;
            }
        }
        if !reached {
            return (false, 0.0, 0.0, None);
        }
        // Stop and hold on the brake.
        for _ in 0..(3.0 / DT) as usize {
            sim.tick(&RawInput {
                brake: Settings::fixture().keys.brake.full_press,
                ..Default::default()
            });
        }
        let u0 = u_of(&sim);
        for _ in 0..(3.0 / DT) as usize {
            sim.tick(&RawInput {
                brake: Settings::fixture().keys.brake.full_press,
                ..Default::default()
            });
        }
        let drift = u0 - u_of(&sim);
        // Restart: off the brake, the same driver.
        let u1 = u_of(&sim);
        let mut low = u1;
        let top = RAMP_U + 2.0 * EASE + RAMP_RUN + 2.0;
        let mut st = (0.0, 1.0);
        let mut t_top = None;
        for i in 0..(30.0 / DT) as usize {
            let raw = drive(&sim, z, 2.5, false, &mut st);
            sim.tick(&raw);
            assert!(
                sim.cars[0].fault.is_none(),
                "{kind:?}: {:?}",
                sim.cars[0].fault
            );
            low = low.min(u_of(&sim));
            if u_of(&sim) >= top {
                t_top = Some(i as f64 * DT);
                break;
            }
        }
        (true, drift, u1 - low, t_top)
    }

    /// From rest on the dry-sand strip: (metres in 20 s, speed at the end [km/h], largest
    /// underbody force [N]).
    fn sand_run(kind: CarKind, lever: bool) -> (f64, f64, f64) {
        let area = Area::new();
        let mut sim = sim_for(kind, lever);
        let z = area.piece("dry-sand").unwrap().centre_z;
        sim.teleport(0, [WALL_X - STRIP_U[0] - 3.0, z], std::f64::consts::PI);
        for _ in 0..300 {
            sim.tick(&RawInput::default());
        }
        let u0 = u_of(&sim);
        let mut st = (0.0, 1.0);
        let mut under: f64 = 0.0;
        for _ in 0..(20.0 / DT) as usize {
            let raw = drive(&sim, z, 6.0, true, &mut st);
            sim.tick(&raw);
            assert!(
                sim.cars[0].fault.is_none(),
                "{kind:?}: {:?}",
                sim.cars[0].fault
            );
            under = under.max(sim.cars[0].car.telemetry().underbody_force);
        }
        (
            u_of(&sim) - u0,
            sim.cars[0].car.telemetry().speed * 3.6,
            under,
        )
    }

    /// Over the axle twister at 1.5 m/s: (a wheel off the ground, seconds through it).
    fn twister_run(kind: CarKind, lever: bool) -> (bool, Option<f64>) {
        let area = Area::new();
        let mut sim = sim_for(kind, lever);
        let (p, yaw) = area.start("twister").unwrap();
        sim.teleport(0, p, yaw);
        for _ in 0..300 {
            sim.tick(&RawInput::default());
        }
        let end = 22.0 + TWIST_P * TWIST_N as f64 + 3.0;
        let mut st = (0.0, 1.0);
        let mut lifted = false;
        for i in 0..(40.0 / DT) as usize {
            let raw = drive(&sim, TWIST_Z, 1.5, true, &mut st);
            sim.tick(&raw);
            assert!(
                sim.cars[0].fault.is_none(),
                "{kind:?}: {:?}",
                sim.cars[0].fault
            );
            let u = u_of(&sim);
            if u > 23.0 && u < end - 4.0 {
                lifted |= sim.cars[0]
                    .car
                    .telemetry()
                    .wheels
                    .iter()
                    .any(|w| w.fz < 1.0);
            }
            if u >= end {
                return (lifted, Some(i as f64 * DT));
            }
        }
        (lifted, None)
    }

    #[test]
    fn cars_on_the_20_percent_ramp_and_the_dry_sand() {
        // (Each car's ramp, sand and twister runs in their own threads: the runs are
        // independent.)
        let (ramps, sands, twisters) = std::thread::scope(|sc| {
            let ramps =
                sc.spawn(|| crate::par::par_map(&CARS, |&(_, kind, lever)| ramp_run(kind, lever)));
            let sands =
                sc.spawn(|| crate::par::par_map(&CARS, |&(_, kind, lever)| sand_run(kind, lever)));
            let twisters = crate::par::par_map(&CARS, |&(_, kind, lever)| twister_run(kind, lever));
            let ramps = ramps
                .join()
                .unwrap_or_else(|e| std::panic::resume_unwind(e));
            let sands = sands
                .join()
                .unwrap_or_else(|e| std::panic::resume_unwind(e));
            (ramps, sands, twisters)
        });
        let rows: Vec<_> = CARS
            .iter()
            .zip(ramps)
            .zip(sands)
            .zip(twisters)
            .map(|(((&(name, _, _), r), s), t)| (name, r, s, t))
            .collect();
        println!("20 % concrete ramp (2.5 m/s, stop mid-slope, 3 s on the brake, restart) and dry sand (from rest, 20 s, 6 m/s asked):");
        println!("and the axle twister at 1.5 m/s (a wheel off the ground, time through):");
        println!(
            "  {:26} {:>9} {:>11} {:>14} {:>10} | {:>9} {:>8} {:>11} | {:>7} {:>8}",
            "car",
            "mid-slope",
            "held: drift",
            "restart: back",
            "to the top",
            "sand: m",
            "km/h",
            "floor N",
            "lifts",
            "through"
        );
        for (name, (reached, drift, back, top), (d, v, under), (lifted, through)) in rows {
            println!(
                "  {:26} {:>9} {:>9.3} m {:>12.2} m {:>10} | {:>7.1} m {:>8.1} {:>11.0} | {:>7} {:>8}",
                name,
                if reached { "yes" } else { "no" },
                drift,
                back,
                top.map_or("no".to_string(), |t| format!("{t:.1} s")),
                d,
                v,
                under,
                if lifted { "yes" } else { "no" },
                through.map_or("no".to_string(), |t| format!("{t:.1} s"))
            );
            assert!(d.is_finite() && drift.is_finite());
        }
    }

    #[test]
    fn step_cost_in_the_area() {
        // Wall time per tick of the 4x4 driving on the lot's asphalt, the yard, the dry
        // sand and the twister (printed; the lot's own figure is the self-test's).
        let area = Area::new();
        let mut out = Vec::new();
        for (name, p, z) in [
            ("lot asphalt", [-80.0, 0.0], 0.0),
            ("yard (gravel)", [WALL_X - 8.0, -20.0], -20.0),
            (
                "dry sand",
                [
                    WALL_X - STRIP_U[0] - 3.0,
                    area.piece("dry-sand").unwrap().centre_z,
                ],
                area.piece("dry-sand").unwrap().centre_z,
            ),
            ("twister", area.start("twister").unwrap().0, TWIST_Z),
        ] {
            let mut sim = sim_for(CarKind::Camoscio, true);
            let yaw = if p[0] > WALL_X {
                0.0
            } else {
                std::f64::consts::PI
            };
            sim.teleport(0, p, yaw);
            let mut st = (0.0, 1.0);
            let dir = if yaw == 0.0 { 1.0 } else { -1.0 };
            let n = 4000;
            let t0 = std::time::Instant::now();
            for _ in 0..n {
                let mut raw = drive(&sim, z, 2.0, true, &mut st);
                let cg = sim.cars[0].car.cg_position();
                raw.steer = steer_to(&sim, [cg.x + dir * 15.0, z]);
                sim.tick(&raw);
            }
            out.push((name, t0.elapsed().as_secs_f64() / n as f64 * 1e6));
        }
        for (name, us) in &out {
            println!("  4x4 on {name:14}: {us:6.1} µs a tick");
        }
    }

    /// Through one piece along its centre line from its start point: (seconds to 3 m past
    /// its far end or None, metres of the piece covered, largest underbody force [N], a
    /// wheel off the ground).
    fn lane_run(key: &str, kind: CarKind, lever: bool) -> (Option<f64>, f64, f64, bool) {
        let area = Area::new();
        let p = area.piece(key).unwrap();
        let mut sim = sim_for(kind, lever);
        let (at, yaw) = p.start();
        sim.teleport(0, at, yaw);
        for _ in 0..300 {
            sim.tick(&RawInput::default());
        }
        let (u0, u1) = (WALL_X - p.rect()[1], WALL_X - p.rect()[0]);
        let speed = if p.kind == Kind::Strip { 6.0 } else { 2.5 };
        let soil = p.ground.soil.is_some();
        let mut st = (0.0, 1.0);
        let (mut under, mut lifted, mut far): (f64, bool, f64) = (0.0, false, 0.0);
        for i in 0..(45.0 / DT) as usize {
            let raw = drive(&sim, p.centre_z, speed, soil, &mut st);
            sim.tick(&raw);
            assert!(
                sim.cars[0].fault.is_none(),
                "{key} {kind:?}: {:?}",
                sim.cars[0].fault
            );
            let u = u_of(&sim);
            far = far.max(u - u0);
            let tl = sim.cars[0].car.telemetry();
            if u > u0 && u < u1 {
                under = under.max(tl.underbody_force);
                lifted |= tl.wheels.iter().any(|w| w.fz < 1.0);
            }
            if u >= u1 + 3.0 {
                return (Some(i as f64 * DT), u1 - u0, under, lifted);
            }
        }
        (None, far.clamp(0.0, u1 - u0), under, lifted)
    }

    /// Every car through every piece (slow: `cargo test --release -p m7-app -- --ignored
    /// course_table --nocapture`). A report for the guide, not a pass mark.
    #[test]
    #[ignore]
    fn course_table() {
        let area = Area::new();
        let keys: Vec<&'static str> = area.pieces.iter().map(|p| p.key).collect();
        let rows: Vec<Vec<(Option<f64>, f64, f64, bool)>> = std::thread::scope(|sc| {
            let hs: Vec<Vec<_>> = CARS
                .iter()
                .map(|&(_, kind, lever)| {
                    keys.iter()
                        .map(|&k| sc.spawn(move || lane_run(k, kind, lever)))
                        .collect()
                })
                .collect();
            hs.into_iter()
                .map(|r| r.into_iter().map(|h| h.join().unwrap()).collect())
                .collect()
        });
        println!("Through each piece on its centre line (2.5 m/s asked, 6 on the strips; feathering on soil): seconds, or metres reached of the piece's length; F = floor touched (N), L = a wheel lifted");
        let mut head = format!("  {:12}", "piece");
        for (name, _, _) in CARS {
            head += &format!(
                " | {:>22}",
                name.replace("il Camoscio, ", "4x4 ")
                    .replace("lever ", "")
            );
        }
        println!("{head}");
        for (j, key) in keys.iter().enumerate() {
            let mut line = format!("  {:12}", key);
            for row in &rows {
                let (t, d, under, lifted) = row[j];
                let res = match t {
                    Some(t) => format!("{t:.0} s"),
                    None => format!("stuck {d:.0} m"),
                };
                let f = if under > 0.0 {
                    format!(" F{under:.0}")
                } else {
                    String::new()
                };
                line += &format!(
                    " | {:>22}",
                    format!("{res}{f}{}", if lifted { " L" } else { "" })
                );
            }
            println!("{line}");
        }
    }
}
