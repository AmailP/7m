//! The lot's record: everything the physics and the self-test read from the parking lot
//! and the places round it, as one run of bytes (`docs/superpowers/specs/
//! 2026-12-24-lot-on-bricks-design.md`, "One record of the lot"). The game reads the lot
//! from it (`Layout::parking_lot`); today it is written from the builders
//! (`Layout::built_lot`, `Layout::terrain_built`) once a run.
//!
//! In this first stage the record and its types live here in m7-app beside the builders;
//! the loop's and the yard's own geometry (`Circuit::shared`, `TestYard::shared`), the
//! courses, `training::place_at` and the views still read the builders' statics.
//!
//! The container: the magic `M7LOT\0\0\0`, a u32 version, then sections, each a 4-byte
//! tag, a u64 length and its bytes. Numbers are little-endian; an f64 is stored as its
//! bits, so every figure reads back to the same bits; a string or a list is its length
//! (u64) and then its items. Every enum is written as an explicit tag from a table both
//! ways, so reordering an enum cannot change the bytes silently.
//!
//! Sections, each once, written in this order (the reader takes them in any order):
//! - `OBST`: the obstacles in their written order (the contact model keys its memory by
//!   index): kind and shape with every figure (a segment's height range, infinities
//!   kept), and whether the layout has a broad phase;
//! - `CONE`: the lot's own cones, the slalom's and the lot's counts (the challenges'
//!   come from their files, `Layout::with_challenges`);
//! - `PARK`: the parked cars: kind by name (`VehicleKind::name`), colour, the collider's
//!   spot, the drawn spot, turn;
//! - `STRT`: the spawn, then the training area's named starts in order (the
//!   challenges' from their files);
//! - `PANT`: the painted lines and arrows;
//! - `GRND`: the islands, the raised ground (kind and the physics' `Feature`), poles,
//!   shrubs, the circle, the walls' thickness;
//! - `AREA`: the places in the order the terrain asks them: each one's pieces, bounds,
//!   yard ground and look, and height field. A place is rebuilt through its own
//!   constructor (`Area::with_pieces`), so its broad phase is made as the builders make it.
//!
//! A damaged record (cut short, wrong magic or version, an unknown or missing section, a
//! tag out of its table, sizes that do not fit) is an error naming the section, never a
//! panic.

use crate::field::{Field, Surface};
use crate::layout::{
    Arrow, Ground as LotGround, GroundKind, Layout, Obstacle, ObstacleGrid, ObstacleKind,
    ParkedCar, Shape,
};
use crate::training::{ArcFrame, Area, Kind, Look, LotTerrain, Piece, Turn};
use crate::vehicle_kinds::VehicleKind;
use m7_physics::{BumpProfile, Edge, Feature, Ground, Slide, Soil};

/// The record's first bytes.
pub const MAGIC: [u8; 8] = *b"M7LOT\0\0\0";
/// The record's format version: 2 since `STRT` and `CONE` hold the lot's own only (the
/// challenges' come from their files), 3 since a ground says how much of a tyre's grip counts
/// and what its forces do at large slip, and a soil what a rolling tyre throws aside.
pub const VERSION: u32 = 3;

/// The sections, in their written order.
const TAGS: [[u8; 4]; 7] = [
    *b"OBST", *b"CONE", *b"PARK", *b"STRT", *b"PANT", *b"GRND", *b"AREA",
];

/// The record of today's lot, written from the builders once a run.
pub fn of_today() -> &'static [u8] {
    static BYTES: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    BYTES.get_or_init(|| {
        let built = Layout::built_lot();
        write(&built, &built.terrain_built())
    })
}

/// A string read from a record as a `&'static str`: a piece's key and label and a field
/// surface's line are `&'static str` (the builders give literals, and the game keeps them
/// in statics), so a string read back is leaked once and every later read of the same
/// text gets that one copy. The lot is read once a run, so this holds a few dozen short
/// names.
fn intern(s: &str) -> &'static str {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static SEEN: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut seen = SEEN
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(&k) = seen.get(s) {
        return k;
    }
    let k: &'static str = Box::leak(s.to_owned().into_boxed_str());
    seen.insert(k);
    k
}

// ---------------------------------------------------------------------------------------
// Bytes.

#[derive(Default)]
pub(crate) struct W(pub(crate) Vec<u8>);

impl W {
    pub(crate) fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub(crate) fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub(crate) fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub(crate) fn n(&mut self, v: usize) {
        self.u64(v as u64);
    }
    pub(crate) fn bool(&mut self, v: bool) {
        self.u8(v as u8);
    }
    pub(crate) fn f(&mut self, v: f64) {
        self.u64(v.to_bits());
    }
    pub(crate) fn p(&mut self, p: [f64; 2]) {
        self.f(p[0]);
        self.f(p[1]);
    }
    pub(crate) fn fs(&mut self, v: &[f64]) {
        self.n(v.len());
        for &x in v {
            self.f(x);
        }
    }
    pub(crate) fn s(&mut self, s: &str) {
        self.n(s.len());
        self.0.extend_from_slice(s.as_bytes());
    }
}

/// Reads one section's bytes; every error names the section.
pub(crate) struct R<'a> {
    b: &'a [u8],
    at: usize,
    section: String,
}

impl<'a> R<'a> {
    pub(crate) fn new(b: &'a [u8], section: &str) -> R<'a> {
        R {
            b,
            at: 0,
            section: section.to_string(),
        }
    }
    pub(crate) fn err<T>(&self, what: impl std::fmt::Display) -> Result<T, String> {
        Err(format!(
            "lot record, section {}, byte {}: {what}",
            self.section, self.at
        ))
    }
    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.b.len() - self.at < n {
            return self.err(format!(
                "cut short ({n} bytes wanted, {} left)",
                self.b.len() - self.at
            ));
        }
        let s = &self.b[self.at..self.at + n];
        self.at += n;
        Ok(s)
    }
    pub(crate) fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    pub(crate) fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub(crate) fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub(crate) fn n(&mut self) -> Result<usize, String> {
        let v = self.u64()?;
        usize::try_from(v).or_else(|_| self.err(format!("a count of {v}")))
    }
    /// A list's length, each item at least `each` bytes: one longer than the bytes left
    /// is an error before anything is allocated.
    pub(crate) fn count(&mut self, each: usize) -> Result<usize, String> {
        let n = self.n()?;
        if n.saturating_mul(each.max(1)) > self.b.len() - self.at {
            return self.err(format!("{n} items do not fit in what is left"));
        }
        Ok(n)
    }
    pub(crate) fn bool(&mut self) -> Result<bool, String> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            v => self.err(format!("{v} is not a yes or a no")),
        }
    }
    pub(crate) fn f(&mut self) -> Result<f64, String> {
        Ok(f64::from_bits(self.u64()?))
    }
    pub(crate) fn p(&mut self) -> Result<[f64; 2], String> {
        Ok([self.f()?, self.f()?])
    }
    pub(crate) fn fs(&mut self) -> Result<Vec<f64>, String> {
        let n = self.count(8)?;
        (0..n).map(|_| self.f()).collect()
    }
    pub(crate) fn s(&mut self) -> Result<String, String> {
        let n = self.count(1)?;
        let b = self.take(n)?;
        match std::str::from_utf8(b) {
            Ok(s) => Ok(s.to_string()),
            Err(_) => self.err("a name that is not UTF-8"),
        }
    }
    pub(crate) fn done(&self) -> Result<(), String> {
        if self.at == self.b.len() {
            Ok(())
        } else {
            self.err(format!("{} bytes past its end", self.b.len() - self.at))
        }
    }
}

// ---------------------------------------------------------------------------------------
// Enum tables, both ways.

pub(crate) fn obstacle_kind_tag(k: ObstacleKind) -> u8 {
    match k {
        ObstacleKind::Wall => 0,
        ObstacleKind::Pole => 1,
        ObstacleKind::Shrub => 2,
        ObstacleKind::ParkedCar => 3,
        ObstacleKind::Rail => 4,
        ObstacleKind::Barrier => 5,
    }
}

pub(crate) fn obstacle_kind(r: &R, t: u8) -> Result<ObstacleKind, String> {
    Ok(match t {
        0 => ObstacleKind::Wall,
        1 => ObstacleKind::Pole,
        2 => ObstacleKind::Shrub,
        3 => ObstacleKind::ParkedCar,
        4 => ObstacleKind::Rail,
        5 => ObstacleKind::Barrier,
        _ => return r.err(format!("obstacle kind {t}")),
    })
}

fn ground_kind_tag(k: GroundKind) -> u8 {
    match k {
        GroundKind::Island => 0,
        GroundKind::DroppedKerb => 1,
        GroundKind::KerbStrip => 2,
        GroundKind::SpeedBump => 3,
        GroundKind::Platform => 4,
        GroundKind::PlatformRamp => 5,
    }
}

fn ground_kind(r: &R, t: u8) -> Result<GroundKind, String> {
    Ok(match t {
        0 => GroundKind::Island,
        1 => GroundKind::DroppedKerb,
        2 => GroundKind::KerbStrip,
        3 => GroundKind::SpeedBump,
        4 => GroundKind::Platform,
        5 => GroundKind::PlatformRamp,
        _ => return r.err(format!("raised ground kind {t}")),
    })
}

fn look_tag(l: Look) -> u8 {
    match l {
        Look::Asphalt => 0,
        Look::Gravel => 1,
        Look::Loam => 2,
        Look::WetSand => 3,
        Look::DrySand => 4,
        Look::Clay => 5,
        Look::Mud => 6,
        Look::DeepMud => 7,
        Look::Concrete => 8,
        Look::WetAsphalt => 9,
        Look::WetGravel => 10,
        Look::Scrub => 11,
        Look::Wood => 12,
        Look::Windrow => 13,
    }
}

fn look(r: &R, t: u8) -> Result<Look, String> {
    Ok(match t {
        0 => Look::Asphalt,
        1 => Look::Gravel,
        2 => Look::Loam,
        3 => Look::WetSand,
        4 => Look::DrySand,
        5 => Look::Clay,
        6 => Look::Mud,
        7 => Look::DeepMud,
        8 => Look::Concrete,
        9 => Look::WetAsphalt,
        10 => Look::WetGravel,
        11 => Look::Scrub,
        12 => Look::Wood,
        13 => Look::Windrow,
        _ => return r.err(format!("look {t}")),
    })
}

fn piece_kind_tag(k: Kind) -> u8 {
    match k {
        Kind::Strip => 0,
        Kind::Ramp => 1,
        Kind::Camber => 2,
        Kind::Twister => 3,
        Kind::Ruts => 4,
        Kind::Step => 5,
        Kind::Ditch => 6,
        Kind::Crest => 7,
        Kind::Course => 8,
    }
}

fn piece_kind(r: &R, t: u8) -> Result<Kind, String> {
    Ok(match t {
        0 => Kind::Strip,
        1 => Kind::Ramp,
        2 => Kind::Camber,
        3 => Kind::Twister,
        4 => Kind::Ruts,
        5 => Kind::Step,
        6 => Kind::Ditch,
        7 => Kind::Crest,
        8 => Kind::Course,
        _ => return r.err(format!("piece kind {t}")),
    })
}

fn vehicle_kind(r: &R, name: &str) -> Result<VehicleKind, String> {
    match VehicleKind::parse(name) {
        Some(k) => Ok(k),
        None => r.err(format!("vehicle kind {name:?}")),
    }
}

// ---------------------------------------------------------------------------------------
// Parts.

pub(crate) fn w_shape(w: &mut W, s: &Shape) {
    match *s {
        Shape::Circle { c, r } => {
            w.u8(0);
            w.p(c);
            w.f(r);
        }
        Shape::Aabb { c, half } => {
            w.u8(1);
            w.p(c);
            w.p(half);
        }
        Shape::Turned { .. } => unreachable!("a parked car of a road, which no record has"),
        Shape::Segment { a, b, r, y } => {
            w.u8(2);
            w.p(a);
            w.p(b);
            w.f(r);
            w.p(y);
        }
    }
}

pub(crate) fn r_shape(r: &mut R) -> Result<Shape, String> {
    Ok(match r.u8()? {
        0 => Shape::Circle {
            c: r.p()?,
            r: r.f()?,
        },
        1 => Shape::Aabb {
            c: r.p()?,
            half: r.p()?,
        },
        2 => Shape::Segment {
            a: r.p()?,
            b: r.p()?,
            r: r.f()?,
            y: r.p()?,
        },
        t => return r.err(format!("shape {t}")),
    })
}

fn w_ground(w: &mut W, g: &Ground) {
    w.f(g.mu_scale);
    w.f(g.tyre_most);
    w.u8(match g.slide {
        Slide::Falls => 0,
        Slide::Levels => 1,
        Slide::Ploughs => 2,
    });
    match g.soil {
        None => w.u8(0),
        Some(s) => {
            w.u8(1);
            let Soil {
                n,
                k_c,
                k_phi,
                c,
                phi,
                k_shear,
                unload_k0,
                unload_a,
                steel_mu,
                depth,
                thrown,
            } = s;
            for v in [
                n, k_c, k_phi, c, phi, k_shear, unload_k0, unload_a, steel_mu, depth, thrown,
            ] {
                w.f(v);
            }
        }
    }
}

fn r_ground(r: &mut R) -> Result<Ground, String> {
    let mu_scale = r.f()?;
    let tyre_most = r.f()?;
    let slide = match r.u8()? {
        0 => Slide::Falls,
        1 => Slide::Levels,
        2 => Slide::Ploughs,
        t => return r.err(format!("slide {t}")),
    };
    let soil = match r.u8()? {
        0 => None,
        1 => Some(Soil {
            n: r.f()?,
            k_c: r.f()?,
            k_phi: r.f()?,
            c: r.f()?,
            phi: r.f()?,
            k_shear: r.f()?,
            unload_k0: r.f()?,
            unload_a: r.f()?,
            steel_mu: r.f()?,
            depth: r.f()?,
            thrown: r.f()?,
        }),
        t => return r.err(format!("soil {t}")),
    };
    Ok(Ground { mu_scale, tyre_most, slide, soil })
}

fn w_edge(w: &mut W, e: &Edge) {
    match *e {
        Edge::Square { width } => {
            w.u8(0);
            w.f(width);
        }
        Edge::Chamfer { width } => {
            w.u8(1);
            w.f(width);
        }
    }
}

fn r_edge(r: &mut R) -> Result<Edge, String> {
    Ok(match r.u8()? {
        0 => Edge::Square { width: r.f()? },
        1 => Edge::Chamfer { width: r.f()? },
        t => return r.err(format!("edge {t}")),
    })
}

pub(crate) fn w_feature(w: &mut W, f: &Feature) {
    match *f {
        Feature::Block {
            x,
            z,
            half_x,
            half_z,
            yaw,
            height,
            edge,
        } => {
            w.u8(0);
            for v in [x, z, half_x, half_z, yaw, height] {
                w.f(v);
            }
            w_edge(w, &edge);
        }
        Feature::Bump {
            x,
            z,
            half_x,
            half_z,
            yaw,
            height,
            profile,
            side,
        } => {
            w.u8(1);
            for v in [x, z, half_x, half_z, yaw, height] {
                w.f(v);
            }
            match profile {
                BumpProfile::Sine => w.u8(0),
                BumpProfile::Trapezoid { ramp } => {
                    w.u8(1);
                    w.f(ramp);
                }
            }
            w.f(side);
        }
        Feature::Ramp {
            x,
            z,
            half_x,
            half_z,
            yaw,
            height,
        } => {
            w.u8(2);
            for v in [x, z, half_x, half_z, yaw, height] {
                w.f(v);
            }
        }
    }
}

pub(crate) fn r_feature(r: &mut R) -> Result<Feature, String> {
    let t = r.u8()?;
    if t > 2 {
        return r.err(format!("raised ground feature {t}"));
    }
    let (x, z, half_x, half_z, yaw, height) = (r.f()?, r.f()?, r.f()?, r.f()?, r.f()?, r.f()?);
    Ok(match t {
        0 => Feature::Block {
            x,
            z,
            half_x,
            half_z,
            yaw,
            height,
            edge: r_edge(r)?,
        },
        1 => {
            let profile = match r.u8()? {
                0 => BumpProfile::Sine,
                1 => BumpProfile::Trapezoid { ramp: r.f()? },
                p => return r.err(format!("bump profile {p}")),
            };
            Feature::Bump {
                x,
                z,
                half_x,
                half_z,
                yaw,
                height,
                profile,
                side: r.f()?,
            }
        }
        _ => Feature::Ramp {
            x,
            z,
            half_x,
            half_z,
            yaw,
            height,
        },
    })
}

fn w_piece(w: &mut W, p: &Piece) {
    w.s(p.key);
    w.s(p.label);
    w.u8(piece_kind_tag(p.kind));
    w.u8(look_tag(p.look));
    w_ground(w, &p.ground);
    w.fs(&p.xs);
    w.fs(&p.zs);
    match p.turn {
        None => w.u8(0),
        Some(Turn { origin, ax, az }) => {
            w.u8(1);
            w.p(origin);
            w.p(ax);
            w.p(az);
        }
    }
    match p.arc {
        None => w.u8(0),
        Some(ArcFrame { c, phi0, d, r }) => {
            w.u8(1);
            w.p(c);
            w.f(phi0);
            w.f(d);
            w.f(r);
        }
    }
    w.fs(&p.h);
    w.bool(p.flat);
    w.f(p.centre_z);
    w.f(p.start_u);
}

fn r_piece(r: &mut R) -> Result<Piece, String> {
    let key = intern(&r.s()?);
    let label = intern(&r.s()?);
    let t = r.u8()?;
    let kind = piece_kind(r, t)?;
    let t = r.u8()?;
    let look = look(r, t)?;
    let ground = r_ground(r)?;
    let xs = r.fs()?;
    let zs = r.fs()?;
    let turn = match r.u8()? {
        0 => None,
        1 => Some(Turn {
            origin: r.p()?,
            ax: r.p()?,
            az: r.p()?,
        }),
        t => return r.err(format!("turn {t}")),
    };
    let arc = match r.u8()? {
        0 => None,
        1 => Some(ArcFrame {
            c: r.p()?,
            phi0: r.f()?,
            d: r.f()?,
            r: r.f()?,
        }),
        t => return r.err(format!("arc {t}")),
    };
    let h = r.fs()?;
    let flat = r.bool()?;
    let centre_z = r.f()?;
    let start_u = r.f()?;
    Piece::from_record(
        key, label, kind, look, ground, xs, zs, turn, arc, h, flat, centre_z, start_u,
    )
    .or_else(|e| r.err(e))
}

fn w_field(w: &mut W, f: &Field) {
    w.p(f.origin);
    w.n(f.nx);
    w.n(f.nz);
    w.n(f.surfaces.len());
    for s in &f.surfaces {
        let Surface { look, ground, line } = *s;
        w.u8(look_tag(look));
        w_ground(w, &ground);
        match line {
            None => w.u8(0),
            Some(l) => {
                w.u8(1);
                w.s(l);
            }
        }
    }
    let blocks: Vec<_> = f.blocks_raw().collect();
    w.n(blocks.len());
    for (n, h, surf) in blocks {
        w.n(n);
        w.fs(h);
        w.n(surf.len());
        w.0.extend_from_slice(surf);
    }
}

fn r_field(r: &mut R) -> Result<Field, String> {
    let origin = r.p()?;
    let nx = r.n()?;
    let nz = r.n()?;
    let ns = r.count(10)?;
    let mut surfaces = Vec::with_capacity(ns);
    for _ in 0..ns {
        let t = r.u8()?;
        let look = look(r, t)?;
        let ground = r_ground(r)?;
        let line = match r.u8()? {
            0 => None,
            1 => Some(intern(&r.s()?)),
            t => return r.err(format!("line {t}")),
        };
        surfaces.push(Surface { look, ground, line });
    }
    let nb = r.count(24)?;
    let mut blocks = Vec::with_capacity(nb);
    for _ in 0..nb {
        let n = r.n()?;
        let h = r.fs()?;
        let ns = r.count(1)?;
        let surf = r.take(ns)?.to_vec();
        blocks.push((n, h, surf));
    }
    Field::from_raw(origin, nx, nz, blocks, surfaces).or_else(|e| r.err(e))
}

pub(crate) fn w_area(w: &mut W, a: &Area) {
    w.n(a.pieces.len());
    for p in &a.pieces {
        w_piece(w, p);
    }
    for b in a.bounds {
        w.f(b);
    }
    w_ground(w, &a.yard);
    w.u8(look_tag(a.yard_look));
    match &a.field {
        None => w.u8(0),
        Some(f) => {
            w.u8(1);
            w_field(w, f);
        }
    }
}

/// The most broad-phase cells of 4 m a place may have: 100,000, about five times the
/// whole deck's 810 m by 420 m (21,263 cells), so a damaged figure cannot ask for a vast
/// allocation.
const MAX_CELLS: f64 = 1.0e5;

pub(crate) fn r_area(r: &mut R) -> Result<Area, String> {
    let np = r.count(1)?;
    let pieces = (0..np).map(|_| r_piece(r)).collect::<Result<Vec<_>, _>>()?;
    let bounds = [r.f()?, r.f()?, r.f()?, r.f()?];
    let (dx, dz) = (bounds[1] - bounds[0], bounds[3] - bounds[2]);
    // (Not `!(dx > 0.0)` alone: a NaN fails every comparison, and is caught here too.)
    if !(dx > 0.0 && dz > 0.0 && dx.is_finite() && dz.is_finite())
        || (dx / 4.0).ceil() * (dz / 4.0).ceil() > MAX_CELLS
    {
        return r.err(format!("a place's bounds {bounds:?}"));
    }
    let yard = r_ground(r)?;
    let t = r.u8()?;
    let yard_look = look(r, t)?;
    let field = match r.u8()? {
        0 => None,
        1 => Some(r_field(r)?),
        t => return r.err(format!("field {t}")),
    };
    // As `Area::with_field` does: the place of its pieces, then its field under them.
    let mut a = Area::with_pieces(pieces, bounds, yard, yard_look);
    a.field = field;
    Ok(a)
}

// ---------------------------------------------------------------------------------------
// The record.

/// The record of a lot and its places (`terrain`'s areas, in their order).
pub fn write(layout: &Layout, terrain: &LotTerrain) -> Vec<u8> {
    // (Every field named, so a field added to the layout is a compile error here until
    // the record holds it.)
    let Layout {
        obstacles,
        lines,
        arrows,
        islands,
        ground,
        poles,
        shrubs,
        parked,
        cones,
        slalom_cones,
        lot_cones,
        circle_centre,
        circle_radius,
        spawn,
        starts,
        wall_thickness,
        grid,
        lot_areas: _,
        // (the placed cones' boxes: none on the lot, whose cones keep to their places)
        placed_cones: _,
        // (the lot placed at sea: a world scene's, none on the lot)
        lot_props: _,
    } = layout;
    let mut sections: Vec<W> = Vec::new();

    let mut w = W::default();
    w.n(obstacles.len());
    for o in obstacles {
        w.u8(obstacle_kind_tag(o.kind));
        w_shape(&mut w, &o.shape);
    }
    w.bool(grid.is_some());
    sections.push(w);

    let mut w = W::default();
    w.n(cones.len());
    for &c in cones {
        w.p(c);
    }
    w.n(*slalom_cones);
    w.n(*lot_cones);
    sections.push(w);

    let mut w = W::default();
    w.n(parked.len());
    for p in parked {
        let ParkedCar {
            c,
            yaw,
            kind,
            colour,
            at,
        } = *p;
        w.s(kind.name());
        w.n(colour);
        w.p(c);
        w.p(at);
        w.f(yaw);
    }
    sections.push(w);

    let mut w = W::default();
    w.p(spawn.0);
    w.f(spawn.1);
    w.n(starts.len());
    for (name, p, yaw) in starts {
        w.s(name);
        w.p(*p);
        w.f(*yaw);
    }
    sections.push(w);

    let mut w = W::default();
    w.n(lines.len());
    for &(a, b) in lines {
        w.p(a);
        w.p(b);
    }
    w.n(arrows.len());
    for &Arrow { c, yaw } in arrows {
        w.p(c);
        w.f(yaw);
    }
    sections.push(w);

    let mut w = W::default();
    w.n(islands.len());
    for &(c, half, h) in islands {
        w.p(c);
        w.p(half);
        w.f(h);
    }
    w.n(ground.len());
    for g in ground {
        w.u8(ground_kind_tag(g.kind));
        w_feature(&mut w, &g.feature);
    }
    w.n(poles.len());
    for &(c, r, on_island) in poles {
        w.p(c);
        w.f(r);
        w.bool(on_island);
    }
    w.n(shrubs.len());
    for &s in shrubs {
        w.p(s);
    }
    w.p(*circle_centre);
    w.f(*circle_radius);
    w.f(*wall_thickness);
    sections.push(w);

    let mut w = W::default();
    w.n(terrain.areas.len());
    for a in &terrain.areas {
        w_area(&mut w, a);
    }
    sections.push(w);

    let mut out = W::default();
    out.0.extend_from_slice(&MAGIC);
    out.u32(VERSION);
    for (tag, s) in TAGS.iter().zip(sections) {
        out.0.extend_from_slice(tag);
        out.n(s.0.len());
        out.0.extend_from_slice(&s.0);
    }
    out.0
}

/// The lot and its places read from a record: the layout (its `lot_areas` empty) and the
/// places in the terrain's order.
pub fn read(bytes: &[u8]) -> Result<(Layout, Vec<Area>), String> {
    let mut top = R::new(bytes, "header");
    if top.take(8)? != MAGIC {
        return top.err("not a lot record (wrong magic)");
    }
    let version = top.u32()?;
    if version != VERSION {
        return top.err(format!("version {version}, this game reads {VERSION}"));
    }
    let mut found: [Option<&[u8]>; 7] = [None; 7];
    while top.at < bytes.len() {
        let tag: [u8; 4] = top.take(4)?.try_into().unwrap();
        let name = String::from_utf8_lossy(&tag).into_owned();
        top.section = name.clone();
        let len = top.n()?;
        let body = top.take(len)?;
        match TAGS.iter().position(|t| *t == tag) {
            None => return top.err(format!("unknown section {name:?}")),
            Some(i) if found[i].is_some() => return top.err("section twice"),
            Some(i) => found[i] = Some(body),
        }
    }
    let mut body = |i: usize| {
        let name = String::from_utf8_lossy(&TAGS[i]).into_owned();
        match found[i].take() {
            Some(b) => Ok(R::new(b, &name)),
            None => Err(format!("lot record: section {name} missing")),
        }
    };

    let mut r = body(0)?;
    let n = r.count(2)?;
    let mut obstacles = Vec::with_capacity(n);
    for _ in 0..n {
        let t = r.u8()?;
        let kind = obstacle_kind(&r, t)?;
        obstacles.push(Obstacle {
            shape: r_shape(&mut r)?,
            kind,
        });
    }
    let grid = r.bool()?.then(|| ObstacleGrid::build(&obstacles));
    r.done()?;

    let mut r = body(1)?;
    let n = r.count(16)?;
    let cones = (0..n).map(|_| r.p()).collect::<Result<Vec<_>, _>>()?;
    let slalom_cones = r.n()?;
    let lot_cones = r.n()?;
    if slalom_cones > cones.len() || lot_cones > cones.len() {
        return r.err(format!(
            "{slalom_cones} slalom and {lot_cones} lot cones of {}",
            cones.len()
        ));
    }
    r.done()?;

    let mut r = body(2)?;
    let n = r.count(48)?;
    let mut parked = Vec::with_capacity(n);
    for _ in 0..n {
        let name = r.s()?;
        let kind = vehicle_kind(&r, &name)?;
        parked.push(ParkedCar {
            kind,
            colour: r.n()?,
            c: r.p()?,
            at: r.p()?,
            yaw: r.f()?,
        });
    }
    r.done()?;

    let mut r = body(3)?;
    let spawn = (r.p()?, r.f()?);
    let n = r.count(32)?;
    let starts = (0..n)
        .map(|_| Ok((r.s()?, r.p()?, r.f()?)))
        .collect::<Result<Vec<_>, String>>()?;
    r.done()?;

    let mut r = body(4)?;
    let n = r.count(32)?;
    let lines = (0..n)
        .map(|_| Ok((r.p()?, r.p()?)))
        .collect::<Result<Vec<_>, String>>()?;
    let n = r.count(24)?;
    let arrows = (0..n)
        .map(|_| {
            Ok(Arrow {
                c: r.p()?,
                yaw: r.f()?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    r.done()?;

    let mut r = body(5)?;
    let n = r.count(40)?;
    let islands = (0..n)
        .map(|_| Ok((r.p()?, r.p()?, r.f()?)))
        .collect::<Result<Vec<_>, String>>()?;
    let n = r.count(50)?;
    let mut ground = Vec::with_capacity(n);
    for _ in 0..n {
        let t = r.u8()?;
        let kind = ground_kind(&r, t)?;
        ground.push(LotGround {
            kind,
            feature: r_feature(&mut r)?,
        });
    }
    let n = r.count(25)?;
    let poles = (0..n)
        .map(|_| Ok((r.p()?, r.f()?, r.bool()?)))
        .collect::<Result<Vec<_>, String>>()?;
    let n = r.count(16)?;
    let shrubs = (0..n).map(|_| r.p()).collect::<Result<Vec<_>, _>>()?;
    let circle_centre = r.p()?;
    let circle_radius = r.f()?;
    let wall_thickness = r.f()?;
    r.done()?;

    let mut r = body(6)?;
    let n = r.count(1)?;
    let areas = (0..n)
        .map(|_| r_area(&mut r))
        .collect::<Result<Vec<_>, _>>()?;
    r.done()?;

    let layout = Layout {
        obstacles,
        lines,
        arrows,
        islands,
        ground,
        poles,
        shrubs,
        parked,
        cones,
        slalom_cones,
        lot_cones,
        circle_centre,
        circle_radius,
        spawn,
        starts,
        wall_thickness,
        grid,
        lot_areas: Vec::new(),
        placed_cones: Vec::new(),
        lot_props: None,
    };
    Ok((layout, areas))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> &'static [u8] {
        of_today()
    }

    #[test]
    fn lot_record_reads_back_to_the_same_bytes() {
        let bytes = record();
        println!("the lot's record: {} bytes", bytes.len());
        let (mut l, areas) = read(bytes).unwrap();
        l.lot_areas = areas;
        let again = write(&l, &l.terrain());
        assert!(
            again == bytes,
            "write(read(record)) differs from the record"
        );
    }

    #[test]
    fn lot_record_gives_the_built_lot_back_to_the_bit() {
        use crate::lot_guard_tests as g;
        let built = Layout::built_lot();
        let bt = built.terrain_built();
        // (The record holds the lot's own cones and starts; the challenges' are added from
        // their files on both sides.)
        let built = built.with_challenges();
        let read = Layout::parking_lot();
        let rt = read.terrain();
        let parts = [
            ("obstacles", g::obstacles(&built).0, g::obstacles(&read).0),
            ("cones", g::cones(&built).0, g::cones(&read).0),
            ("parked", g::parked(&built).0, g::parked(&read).0),
            ("starts", g::starts(&built).0, g::starts(&read).0),
            ("drawn", g::drawn(&built).0, g::drawn(&read).0),
            ("features", g::features(&built).0, g::features(&read).0),
            ("places", g::places(&bt).0, g::places(&rt).0),
            // Both sides build their courses from the same statics (`courses::courses`);
            // this row checks only the lot's cone count that the record carries.
            (
                "courses",
                g::course_records(&built).0,
                g::course_records(&read).0,
            ),
            ("ground", g::ground(&bt).0, g::ground(&rt).0),
        ];
        let wrong: Vec<String> = parts
            .iter()
            .filter(|(_, a, b)| a != b)
            .map(|(n, a, b)| format!("{n}: built 0x{a:016x}, read 0x{b:016x}"))
            .collect();
        assert!(
            wrong.is_empty(),
            "the record differs in: {}",
            wrong.join("; ")
        );
    }

    #[test]
    fn lot_record_damaged_is_an_error() {
        let good = record();
        // Cut short anywhere in the header and the first section's head, in the middle,
        // and one byte before the end.
        for cut in [
            0,
            4,
            8,
            11,
            12,
            14,
            16,
            20,
            30,
            good.len() / 2,
            good.len() - 1,
        ] {
            assert!(read(&good[..cut]).is_err(), "cut at {cut}");
        }
        let mut b = good.to_vec();
        b[0] = b'X';
        let e = read(&b).unwrap_err();
        assert!(e.contains("magic"), "{e}");

        let mut b = good.to_vec();
        b[8..12].copy_from_slice(&(VERSION + 1).to_le_bytes());
        let e = read(&b).unwrap_err();
        assert!(e.contains(&format!("version {}", VERSION + 1)), "{e}");

        let mut b = good.to_vec();
        b[12..16].copy_from_slice(b"XXXX");
        let e = read(&b).unwrap_err();
        assert!(e.contains("unknown section \"XXXX\""), "{e}");

        // A section's length past the end.
        let mut b = good.to_vec();
        b[16..24].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(read(&b).is_err());

        // A section missing: the record without its last one (AREA).
        let mut at = 12;
        let mut last = at;
        while at < good.len() {
            last = at;
            let len = u64::from_le_bytes(good[at + 4..at + 12].try_into().unwrap()) as usize;
            at += 12 + len;
        }
        assert_eq!(&good[last..last + 4], b"AREA");
        let e = read(&good[..last]).unwrap_err();
        assert!(e.contains("AREA missing"), "{e}");

        // One byte changed at a spread of places: an error or a lot, never a panic.
        let step = (good.len() / 300).max(1);
        for i in (0..good.len()).step_by(step) {
            let mut b = good.to_vec();
            b[i] ^= 0xa5;
            let _ = read(&b);
        }
    }
}
