//! The world scene's bricks, format v11 (docs/superpowers/specs/2026-12-20-scene-bricks-v11.md):
//! the scene's own data cut to S2 cells, in two sets of files, one per licence, each object
//! compressed with deflate. This module holds the parts that do not depend on the frame the
//! bricks are kept in: the objects, their grids, and the ground as heights plus carving.
//!
//! - **Two sets**: `osm/` holds what comes from the map (everything but the heights, and
//!   the carving of the ground: per node, the change in height the baker made from the
//!   map, 0 where nothing was carved); `open/` holds the elevation data as measured, only
//!   resampled to the 2 m, 16 m and 60 m grids. The game adds the carving to the heights,
//!   which gives the baker's ground node for node: both are kept as whole centimetres (the
//!   panorama decimetres), as the scene file keeps them ([`cm`], [`dm`]).
//! - **An object**: `M7BRICK\0`, `u32` 1, `u8` its kind, the cell (`u8` face, `u8` level,
//!   `u32` i, `u32` j), `u64` the payload's length, `u64` the payload's FNV-1a 64 (its
//!   checksum, in its name), then the payload deflated (`miniz_oxide` at level 6, the
//!   same bytes on every machine; it reads back as fast as zstd at `ruzstd`'s level and is
//!   a fifth smaller, design note "How the ground is coded"). The payload is a list of sections,
//!   each a 4-byte tag, a `u64` length and its bytes. Named
//!   `<set>/<level>/<token>.<checksum>.<kind>.m7z` under `v11/`.
//! - **The brick lists** ([`List`]): one per level-5 cell, `osm/5/<token>.list`, a table of
//!   rows sorted by cell number (the cell, the kind, the checksum: the set is the kind's),
//!   one per object under that cell. A section (any cell) is one unbroken run of rows
//!   ([`List::split`]); two lists merge as sorted tables, the newer row winning
//!   ([`List::merge`]).
//! - **The index** (`index.m7i`, [`index_bytes`]): the level-5 cells that have a list.

use crate::format::H_BASE;
use crate::lattice::{Dense, Lattice};
pub use m7_cells::object::{chosen, deflated_len, fnv1a, id_range, index_bytes, index_of, path, read_step, read_varint, step, take, varint, INDEX, LEVEL, LIST_LEVEL};

/// The map's set and the heights' set.
pub const OSM: &str = "osm";
pub const OPEN: &str = "open";

/// What an object of format v11 is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// A scene brick's map data and its carving (`osm/11`).
    Brick,
    /// A brick's 2 m ground as measured (`open/11`).
    Heights,
    /// A coarse cell's map data and carving (`osm/11`, `osm/9`).
    Coarse,
    /// A coarse cell's ground as measured (`open/11`, `open/9`).
    CoarseHeights,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Brick, Kind::Heights, Kind::Coarse, Kind::CoarseHeights];
    pub fn name(self) -> &'static str {
        match self {
            Kind::Brick => "brick",
            Kind::Heights => "heights",
            Kind::Coarse => "coarse",
            Kind::CoarseHeights => "coarseheights",
        }
    }
    /// The set (folder, licence) an object of this kind is in.
    pub fn set(self) -> &'static str {
        match self {
            Kind::Heights | Kind::CoarseHeights => OPEN,
            _ => OSM,
        }
    }
}

impl m7_cells::object::Kind for Kind {
    const ALL: &'static [Kind] = &Kind::ALL;
    const HOME: &'static str = OSM;
    fn name(self) -> &'static str {
        self.name()
    }
    fn code(self) -> u8 {
        match self {
            Kind::Brick => 1,
            Kind::Heights => 2,
            Kind::Coarse => 3,
            Kind::CoarseHeights => 4,
        }
    }
    fn set(self) -> &'static str {
        self.set()
    }
}

pub type Object = m7_cells::object::Object<Kind>;
pub type Row = m7_cells::object::Row<Kind>;
pub type List = m7_cells::object::List<Kind>;

/// An object's path read back: (kind, cell, checksum); None for anything else.
pub fn parse_path(rel: &str) -> Option<(Kind, crate::s2cell::Cell, u64)> {
    m7_cells::object::parse_path(rel)
}

/// The folder of this format.
pub const FOLDER: &str = "v11";
/// A height (or level) with no value.
pub const NONE_Q: i32 = i32::MIN;

// ---- Numbers -------------------------------------------------------------------------

/// A height as the scene file keeps it: whole centimetres above `H_BASE` ([`NONE_Q`]: none).
pub fn cm(v: f32) -> i32 {
    if v.is_nan() {
        NONE_Q
    } else {
        ((v as f64 - H_BASE) * 100.0).round() as i32
    }
}

/// The height of `q` centimetres, as the scene file reads it back (the same expression).
pub fn from_cm(q: i32) -> f32 {
    if q == NONE_Q {
        f32::NAN
    } else {
        (q as f64 / 100.0 + H_BASE) as f32
    }
}

/// A panorama height as the scene file keeps it: whole decimetres above `H_BASE`.
pub fn dm(v: f32) -> i32 {
    ((v as f64 - H_BASE) * 10.0).round() as i32
}

pub fn from_dm(q: i32) -> f32 {
    (q as f64 / 10.0 + H_BASE) as f32
}

/// A level or class kept as it is (water, cover).
pub fn whole(v: f32) -> i32 {
    if v.is_nan() {
        NONE_Q
    } else {
        v as i32
    }
}

pub fn from_whole(q: i32) -> f32 {
    if q == NONE_Q {
        f32::NAN
    } else {
        q as f32
    }
}

struct W(Vec<u8>);

impl W {
    fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: usize) {
        self.0.extend_from_slice(&(v as u32).to_le_bytes());
    }
    /// Values, with `diff` each less the one before it in its row of `row` (smooth heights
    /// become small numbers; integer adds read them back), zigzagged (small of either sign
    /// become small) and laid out as four byte planes (the high planes of small numbers are
    /// zeros, which compress to nothing). Measured against neighbour predictors and z-order
    /// in the design note ("How the ground is coded").
    fn values(&mut self, v: &[i32], row: usize, diff: bool) {
        self.0.push(diff as u8);
        let z: Vec<u32> = v
            .iter()
            .enumerate()
            .map(|(n, &x)| {
                let y = if diff && n % row.max(1) != 0 { x.wrapping_sub(v[n - 1]) } else { x };
                ((y << 1) ^ (y >> 31)) as u32
            })
            .collect();
        for plane in 0..4 {
            self.0.extend(z.iter().map(|x| (x >> (8 * plane)) as u8));
        }
    }
}

struct R<'a>(&'a [u8], usize);

impl R<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let s = self.0.get(self.1..self.1.checked_add(n).ok_or("brick: bad length")?).ok_or("brick: a grid cut short")?;
        self.1 += n;
        Ok(s)
    }
    fn f64(&mut self) -> Result<f64, String> {
        Ok(f64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<usize, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize)
    }
    fn values(&mut self, n: usize, row: usize) -> Result<Vec<i32>, String> {
        let diff = self.take(1)?[0] != 0;
        let b = self.take(n.checked_mul(4).ok_or("brick: bad length")?)?;
        let mut out: Vec<i32> = (0..n)
            .map(|j| {
                let z = b[j] as u32 | (b[n + j] as u32) << 8 | (b[2 * n + j] as u32) << 16 | (b[3 * n + j] as u32) << 24;
                ((z >> 1) as i32) ^ -((z & 1) as i32)
            })
            .collect();
        if diff {
            for k in 1..out.len() {
                if k % row.max(1) != 0 {
                    out[k] = out[k].wrapping_add(out[k - 1]);
                }
            }
        }
        Ok(out)
    }
    fn end(&self) -> Result<(), String> {
        if self.1 == self.0.len() {
            Ok(())
        } else {
            Err("brick: bytes left after a grid".into())
        }
    }
}

/// The most nodes along a side of a grid's window that an object holds (`Crop`), and in
/// all: an area's 16 m far field and 60 m panorama up to about 64 km by 64 km of fine
/// ground, with the panorama's 32 km round it (an assumed bound on an area's size: the
/// coast road's is 30 km by 5 km). Larger numbers are damaged data.
pub const GRID_MAX_SIDE: usize = 1 << 13;
pub const GRID_MAX_NODES: usize = 1 << 24;
/// The same for a brick's 2 m lattice (`IntLattice`): its nodes along a side (131 km), and
/// its tiles or blocks in all (the blocks of a brick's cut are 32 m: 65 km by 65 km).
pub const LATTICE_MAX_SIDE: usize = 1 << 16;
pub const LATTICE_MAX_TILES: usize = 1 << 22;

/// A rectangle of a dense grid's nodes, `ni` by `nk` from its first node (`x0`, `z0`): the
/// window alone, not the grid it was taken from, so the same nodes give the same bytes
/// whichever area's grid held them (every area's grids lie on the frame's whole multiples
/// of `world::GRID_ANCHOR`). Sampled back on a grid of the window's nodes, it gives what the
/// grid gave wherever the cell is a power of two (2, 4, 16, 32 m) and the grid lies away
/// from the frame's centre, as an area's does (moving the origin by whole cells leaves
/// bilinear interpolation's numbers as they were: a point's distance from either origin
/// is then exact); the 60 m panorama's, and a grid's across the frame's centre, may
/// differ in the last bits.
#[derive(Clone, Debug, PartialEq)]
pub struct Crop {
    pub x0: f64,
    pub z0: f64,
    pub cell: f64,
    pub ni: usize,
    pub nk: usize,
    pub v: Vec<i32>,
}

impl Crop {
    /// A window with no nodes, the same whatever grid it was cut from.
    pub const EMPTY: Crop = Crop { x0: 0.0, z0: 0.0, cell: 0.0, ni: 0, nk: 0, v: Vec::new() };

    /// The nodes of `d` within `b` grown by a cell and a half (the nodes
    /// `world::mask_dense` keeps), through `q`.
    pub fn of(d: &Dense, b: [f64; 4], q: impl Fn(f32) -> i32) -> Crop {
        let b = crate::world::grow(b, 1.5 * d.cell);
        let xs: Vec<usize> = (0..d.nx).filter(|&i| crate::world::inside(&[b[0], b[1], f64::NEG_INFINITY, f64::INFINITY], d.x0 + i as f64 * d.cell, 0.0)).collect();
        let zs: Vec<usize> = (0..d.nz).filter(|&k| crate::world::inside(&[f64::NEG_INFINITY, f64::INFINITY, b[2], b[3]], 0.0, d.z0 + k as f64 * d.cell)).collect();
        let (i0, ni) = (xs.first().copied().unwrap_or(0), xs.len());
        let (k0, nk) = (zs.first().copied().unwrap_or(0), zs.len());
        let (ni, nk) = if ni == 0 || nk == 0 { (0, 0) } else { (ni, nk) };
        if ni == 0 {
            return Crop::EMPTY;
        }
        let mut v = Vec::with_capacity(ni * nk);
        for k in k0..k0 + nk {
            for i in i0..i0 + ni {
                v.push(q(d.h[k * d.nx + i]));
            }
        }
        Crop { x0: d.x0 + i0 as f64 * d.cell, z0: d.z0 + k0 as f64 * d.cell, cell: d.cell, ni, nk, v }
    }

    /// Another crop of the same nodes, its values `f` of this one's and `o`'s.
    pub fn zip(&self, o: &Crop, f: impl Fn(i32, i32) -> i32) -> Result<Crop, String> {
        if (self.ni, self.nk) != (o.ni, o.nk) || [self.x0, self.z0, self.cell].map(f64::to_bits) != [o.x0, o.z0, o.cell].map(f64::to_bits) {
            return Err("brick: two grids of different nodes".into());
        }
        Ok(Crop { v: self.v.iter().zip(&o.v).map(|(&a, &b)| f(a, b)).collect(), ..self.clone() })
    }

    pub fn is_empty(&self) -> bool {
        self.ni == 0 || self.nk == 0
    }

    /// The window as a dense grid, through `q`.
    pub fn dense(&self, q: impl Fn(i32) -> f32) -> Dense {
        Dense { x0: self.x0, z0: self.z0, cell: self.cell, nx: self.ni, nz: self.nk, h: self.v.iter().map(|&v| q(v)).collect() }
    }

    /// Its nodes' first and last positions [x0, x1, z0, z1] (none when it holds none).
    fn span(&self) -> Option<[f64; 4]> {
        (!self.is_empty()).then(|| [self.x0, self.x0 + (self.ni - 1) as f64 * self.cell, self.z0, self.z0 + (self.nk - 1) as f64 * self.cell])
    }

    /// The value at node (i, k) of a grid of this one's cell starting at (x0, z0), if this
    /// window holds it.
    fn at(&self, x0: f64, z0: f64, i: usize, k: usize) -> Option<i32> {
        let (di, dk) = (((x0 - self.x0) / self.cell).round() as i64 + i as i64, ((z0 - self.z0) / self.cell).round() as i64 + k as i64);
        ((0..self.ni as i64).contains(&di) && (0..self.nk as i64).contains(&dk)).then(|| self.v[dk as usize * self.ni + di as usize])
    }

    pub fn to_bytes(&self, diff: bool) -> Vec<u8> {
        let mut w = W(Vec::new());
        for v in [self.x0, self.z0, self.cell] {
            w.f64(v);
        }
        for v in [self.ni, self.nk] {
            w.u32(v);
        }
        w.values(&self.v, self.ni, diff);
        w.0
    }

    pub fn from_bytes(b: &[u8]) -> Result<Crop, String> {
        let mut r = R(b, 0);
        let (x0, z0, cell) = (r.f64()?, r.f64()?, r.f64()?);
        let (ni, nk) = (r.u32()?, r.u32()?);
        // (an empty window, an area without water, has no cell)
        if ni > GRID_MAX_SIDE || nk > GRID_MAX_SIDE || ni * nk > GRID_MAX_NODES || (ni * nk > 0 && !(cell.is_finite() && cell > 0.0 && x0.is_finite() && z0.is_finite())) {
            return Err("brick: a grid's window larger than an area's".into());
        }
        let v = r.values(ni * nk, ni)?;
        r.end()?;
        Ok(Crop { x0, z0, cell, ni, nk, v })
    }
}

/// The span over the windows of `crops` that hold nodes, checked to be of one cell with
/// their nodes on the same places of the frame (`world::GRID_ANCHOR`): (x0, z0, cell, ni,
/// nk); none when none holds a node.
fn span_of<'a>(crops: impl IntoIterator<Item = &'a Crop>) -> Result<Option<(f64, f64, f64, usize, usize)>, String> {
    let mut b: Option<([f64; 4], &Crop)> = None;
    for c in crops {
        let Some(s) = c.span() else { continue };
        if let Some((_, first)) = b {
            let whole = |v: f64| (v / first.cell).fract() == 0.0;
            if c.cell.to_bits() != first.cell.to_bits() || !whole(c.x0 - first.x0) || !whole(c.z0 - first.z0) {
                return Err("brick: two grids whose nodes do not meet".into());
            }
        }
        b = Some(match b {
            None => (s, c),
            Some((o, first)) => ([o[0].min(s[0]), o[1].max(s[1]), o[2].min(s[2]), o[3].max(s[3])], first),
        });
    }
    Ok(b.map(|(b, c)| (b[0], b[2], c.cell, ((b[1] - b[0]) / c.cell).round() as usize + 1, ((b[3] - b[2]) / c.cell).round() as usize + 1)))
}

/// Crops of one kind of grid put together through `q` on a grid spanning their nodes
/// (`span_of`), the later crop's value where two hold a node, NaN where none does. Empty
/// crops (an area without water) are left out; an empty grid when none holds a node; None
/// without crops.
pub fn put_together(crops: &[Crop], q: impl Fn(i32) -> f32) -> Result<Option<Dense>, String> {
    if crops.is_empty() {
        return Ok(None);
    }
    let Some((x0, z0, cell, nx, nz)) = span_of(crops)? else { return Ok(Some(Dense::default())) };
    let mut d = Dense { x0, z0, cell, nx, nz, h: vec![f32::NAN; nx * nz] };
    for c in crops.iter().filter(|c| !c.is_empty()) {
        let (di, dk) = (((c.x0 - x0) / cell).round() as usize, ((c.z0 - z0) / cell).round() as usize);
        for k in 0..c.nk {
            for i in 0..c.ni {
                d.h[(dk + k) * nx + di + i] = q(c.v[k * c.ni + i]);
            }
        }
    }
    Ok(Some(d))
}

/// A coarse cell's grid baked again (`new`) over the one published (`old`), on the span of
/// both windows. Inside `own` ([x0, x1, z0, z1], the new bake's own ground and the reach it
/// answers for) a node takes the new value where the new bake holds one; beyond it, the
/// published value where there is one, the new elsewhere; with `wet` (the water cells) a
/// lake beyond `own` (a value other than 0, dry) also takes a dry node. [`NONE_Q`] where
/// neither holds one (`Crop::EMPTY` where both windows are empty). Each bake answers for its
/// own ground and keeps what others found beyond it.
pub fn over(old: &Crop, new: &Crop, own: [f64; 4], wet: bool) -> Result<Crop, String> {
    let Some((x0, z0, cell, ni, nk)) = span_of([old, new])? else { return Ok(Crop::EMPTY) };
    let mut v = Vec::with_capacity(ni * nk);
    for k in 0..nk {
        for i in 0..ni {
            let (x, z) = (x0 + i as f64 * cell, z0 + k as f64 * cell);
            let (o, n) = (old.at(x0, z0, i, k).filter(|&q| q != NONE_Q), new.at(x0, z0, i, k).filter(|&q| q != NONE_Q));
            let mine = x >= own[0] && x <= own[1] && z >= own[2] && z <= own[3];
            let q = match (o, n) {
                (_, Some(n)) if mine => n,
                (Some(0), Some(n)) if wet && n != 0 => n,
                (Some(o), _) => o,
                (None, Some(n)) => n,
                (None, None) => NONE_Q,
            };
            v.push(q);
        }
    }
    Ok(Crop { x0, z0, cell, ni, nk, v })
}

/// A sparse lattice's nodes as whole numbers: its geometry (x0, z0, cell, nx, nz, tile)
/// and its present tiles, sorted by (tile z, tile x).
#[derive(Clone, Debug, PartialEq)]
pub struct IntLattice {
    pub geometry: (f64, f64, f64, usize, usize, usize),
    /// (tile x, tile z, `tile`² values row by row).
    pub tiles: Vec<(usize, usize, Vec<i32>)>,
}

impl IntLattice {
    pub fn of(l: &Lattice, q: impl Fn(f32) -> i32) -> IntLattice {
        let mut t: Vec<(usize, usize)> = l.tiles().collect();
        t.sort_by_key(|&(i, k)| (k, i));
        IntLattice { geometry: (l.x0, l.z0, l.cell, l.nx, l.nz, l.tile), tiles: t.into_iter().map(|(ti, tk)| (ti, tk, l.tile_values(ti, tk).unwrap().iter().map(|&v| q(v)).collect())).collect() }
    }

    /// The lattice, its values `q` of these.
    pub fn lattice(&self, q: impl Fn(i32) -> f32) -> Lattice {
        let (x0, z0, cell, nx, nz, tile) = self.geometry;
        let mut l = Lattice::new(x0, z0, cell, nx, nz, tile);
        for (ti, tk, v) in &self.tiles {
            l.add_tile(*ti, *tk);
            for (o, &x) in l.tile_values_mut(*ti, *tk).unwrap().iter_mut().zip(v) {
                *o = q(x);
            }
        }
        l
    }

    pub fn same_nodes(&self, o: &IntLattice) -> bool {
        let g = |x: &IntLattice| (x.geometry.0.to_bits(), x.geometry.1.to_bits(), x.geometry.2.to_bits(), x.geometry.3, x.geometry.4, x.geometry.5);
        g(self) == g(o) && self.tiles.len() == o.tiles.len() && self.tiles.iter().zip(&o.tiles).all(|(a, b)| (a.0, a.1) == (b.0, b.1))
    }

    pub fn to_bytes(&self, diff: bool) -> Vec<u8> {
        let (x0, z0, cell, nx, nz, tile) = self.geometry;
        let mut w = W(Vec::new());
        for v in [x0, z0, cell] {
            w.f64(v);
        }
        for v in [nx, nz, tile, self.tiles.len()] {
            w.u32(v);
        }
        for (ti, tk, v) in &self.tiles {
            w.u32(*ti);
            w.u32(*tk);
            w.values(v, tile, diff);
        }
        w.0
    }

    pub fn from_bytes(b: &[u8]) -> Result<IntLattice, String> {
        let mut r = R(b, 0);
        let (x0, z0, cell) = (r.f64()?, r.f64()?, r.f64()?);
        let (nx, nz, tile, n) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
        if !(2..=4096).contains(&tile) || !(cell.is_finite() && cell > 0.0) || nx > LATTICE_MAX_SIDE || nz > LATTICE_MAX_SIDE {
            return Err("brick: bad lattice".into());
        }
        let (tx, tz) = (nx.div_ceil(tile), nz.div_ceil(tile));
        if tx * tz > LATTICE_MAX_TILES || n > tx * tz {
            return Err("brick: a lattice larger than an area's".into());
        }
        let mut tiles = Vec::with_capacity(n);
        for _ in 0..n {
            let (ti, tk) = (r.u32()?, r.u32()?);
            if ti >= tx || tk >= tz {
                return Err("brick: a lattice tile outside it".into());
            }
            tiles.push((ti, tk, r.values(tile * tile, tile)?));
        }
        r.end()?;
        Ok(IntLattice { geometry: (x0, z0, cell, nx, nz, tile), tiles })
    }
}

/// Nodes whose final value is given whole, not as measured plus carving (where one of the
/// two has no value): (i, k, value).
pub type Overrides = Vec<(u32, u32, i32)>;

/// The ground as heights plus carving: the measured lattice `mes` (whole centimetres) and
/// the carving that turns it into the final one `fin` (the same nodes), with the nodes a
/// difference cannot say.
pub fn split_ground(fin: &Lattice, mes: &Lattice) -> Result<(IntLattice, IntLattice, Overrides), String> {
    let (f, m) = (IntLattice::of(fin, cm), IntLattice::of(mes, cm));
    if !f.same_nodes(&m) {
        return Err("the measured ground is not on the final ground's nodes".into());
    }
    let tile = f.geometry.5;
    let mut over = Vec::new();
    let tiles = f
        .tiles
        .iter()
        .zip(&m.tiles)
        .map(|(a, b)| {
            let v = b.2.iter().zip(&a.2).enumerate().map(|(n, (&mv, &fv))| {
                if mv == NONE_Q || fv == NONE_Q {
                    if mv != fv {
                        over.push(((a.0 * tile + n % tile) as u32, (a.1 * tile + n / tile) as u32, fv));
                    }
                    0
                } else {
                    fv.wrapping_sub(mv)
                }
            });
            (a.0, a.1, v.collect())
        })
        .collect();
    Ok((m, IntLattice { geometry: f.geometry, tiles }, over))
}

/// The final ground from the measured lattice and its carving (`split_ground`).
pub fn join_ground(mes: &IntLattice, carve: &IntLattice, over: &Overrides) -> Result<Lattice, String> {
    if !carve.same_nodes(mes) {
        return Err("the carving is not on the heights' nodes".into());
    }
    let fin = IntLattice { geometry: mes.geometry, tiles: mes.tiles.iter().zip(&carve.tiles).map(|(m, c)| (m.0, m.1, m.2.iter().zip(&c.2).map(|(&a, &d)| if a == NONE_Q { a } else { a.wrapping_add(d) }).collect())).collect() };
    let mut l = fin.lattice(from_cm);
    for &(i, k, v) in over {
        l.set(i as usize, k as usize, from_cm(v));
    }
    Ok(l)
}


/// The carving as zero runs (it is zero away from the roads: 0.5 % of the coast road's
/// nodes are carved): over its nodes in order (tiles as listed, each row by row), the
/// number of zeros before each carved node, then its value zigzagged, both as varints;
/// the zeros at the end last. Its nodes are the heights' (`same_nodes`).
pub fn carve_runs(c: &IntLattice) -> Vec<u8> {
    let mut out = Vec::new();
    let mut zeros = 0u64;
    for v in c.tiles.iter().flat_map(|t| t.2.iter()) {
        if *v == 0 {
            zeros += 1;
        } else {
            varint(&mut out, zeros);
            varint(&mut out, ((v << 1) ^ (v >> 31)) as u32 as u64);
            zeros = 0;
        }
    }
    varint(&mut out, zeros);
    out
}

/// The carving back from its runs, on the nodes of `like` (the heights).
pub fn carve_of_runs(b: &[u8], like: &IntLattice) -> Result<IntLattice, String> {
    let n: usize = like.tiles.iter().map(|t| t.2.len()).sum();
    let mut flat = Vec::with_capacity(n);
    let mut at = 0;
    loop {
        let zeros = usize::try_from(read_varint(b, &mut at)?).ok().and_then(|z| flat.len().checked_add(z)).filter(|&e| e <= n).ok_or("brick: carving longer than its ground")? - flat.len();
        flat.resize(flat.len() + zeros, 0i32);
        if at == b.len() {
            break;
        }
        let z = read_varint(b, &mut at)? as u32;
        flat.push(((z >> 1) as i32) ^ -((z & 1) as i32));
    }
    if flat.len() != n {
        return Err("brick: carving shorter than its ground".into());
    }
    let mut it = flat.into_iter();
    Ok(IntLattice { geometry: like.geometry, tiles: like.tiles.iter().map(|t| (t.0, t.1, it.by_ref().take(t.2.len()).collect())).collect() })
}

pub fn overrides_bytes(o: &Overrides) -> Vec<u8> {
    let mut b = Vec::with_capacity(4 + 12 * o.len());
    b.extend_from_slice(&(o.len() as u32).to_le_bytes());
    for &(i, k, v) in o {
        b.extend_from_slice(&i.to_le_bytes());
        b.extend_from_slice(&k.to_le_bytes());
        b.extend_from_slice(&v.to_le_bytes());
    }
    b
}

pub fn overrides_of(b: &[u8]) -> Result<Overrides, String> {
    let mut r = R(b, 0);
    let n = r.u32()?;
    let mut o = Vec::with_capacity(n.min(1 << 20));
    for _ in 0..n {
        o.push((r.u32()? as u32, r.u32()? as u32, r.u32()? as u32 as i32));
    }
    r.end()?;
    Ok(o)
}

/// A coarse dense grid as heights plus carving round box `b`: (the carving, final less
/// measured, and the measured), in units of `q`.
pub fn split_dense(fin: &Dense, mes: &Dense, b: [f64; 4], q: fn(f32) -> i32) -> Result<(Crop, Crop), String> {
    let (cf, m) = (Crop::of(fin, b, q), Crop::of(mes, b, q));
    Ok((cf.zip(&m, |f, m| if f == NONE_Q || m == NONE_Q { f } else { f.wrapping_sub(m) })?, m))
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::s2cell::Cell;

    #[test]
    fn objects_round_trip_and_refuse_damage() {
        let c = Cell { face: 2, level: 13, i: 147, j: 3097 };
        let mut o = Object::new(Kind::Brick, c);
        o.put(b"SCEN", (0..5000u32).flat_map(|v| (v % 97).to_le_bytes()).collect());
        o.put(b"KIDS", vec![1, 2, 3]);
        let b = o.to_bytes();
        assert!(b.len() < 5000 * 4 / 2, "{}", b.len());
        let back = Object::from_bytes(&b).unwrap();
        assert_eq!(back, o);
        assert_eq!(back.to_bytes(), b);
        let p = o.path(&b);
        assert_eq!(parse_path(&p), Some((Kind::Brick, c, Object::checksum(&b))));
        assert!(p.starts_with("osm/13/"));
        assert_eq!(parse_path(&path(Kind::Heights, c, 7)).map(|x| x.0), Some(Kind::Heights));
        assert!(parse_path("open/13/47821724.0000000000000007.brick.m7z").is_none());
        assert!(Object::from_bytes(&b[..b.len() - 3]).is_err());
        let mut bad = b.clone();
        let n = bad.len();
        bad[n - 10] ^= 0x40;
        assert!(Object::from_bytes(&bad).is_err());
    }

    #[test]
    fn heights_keep_their_centimetres() {
        for v in [-49.99f32, 0.0, 12.34, 605.27, 1802.55, 3311.03] {
            let q = from_cm(cm(v));
            assert_eq!(from_cm(cm(q)).to_bits(), q.to_bits());
            assert_eq!(cm(q), cm(v));
            let p = from_dm(dm(v));
            assert_eq!(from_dm(dm(p)).to_bits(), p.to_bits());
        }
        assert!(from_cm(cm(f32::NAN)).is_nan());
    }

    #[test]
    fn a_crop_is_what_the_mask_keeps() {
        let h: Vec<f32> = (0..40 * 30).map(|n| ((n * 37) % 211) as f32).collect();
        // (a grid away from the frame's centre, as an area's is)
        let d = Dense { x0: -70_016.0, z0: 40.0, cell: 16.0, nx: 40, nz: 30, h };
        let b = [-69_910.0, -69_720.0, 100.0, 300.0];
        let c = Crop::of(&d, b, whole);
        let back = Crop::from_bytes(&c.to_bytes(true)).unwrap();
        assert_eq!(back, c);
        // (the window's nodes are the mask's, and sample as the grid does)
        let m = crate::world::mask_dense(&d, b);
        let e = c.dense(from_whole);
        for k in 0..e.nz {
            for i in 0..e.nx {
                let (x, z) = (e.x0 + i as f64 * e.cell, e.z0 + k as f64 * e.cell);
                assert_eq!(e.h[k * e.nx + i].to_bits(), (m.sample(x, z) as f32).to_bits(), "({x}, {z})");
                // (inside the window's cells; past its last node the window keeps its edge)
                if i + 1 < e.nx && k + 1 < e.nz {
                    assert_eq!(e.sample(x + 3.7, z + 5.1).to_bits(), m.sample(x + 3.7, z + 5.1).to_bits(), "({x}, {z}) + (3.7, 5.1)");
                }
            }
        }
        assert_eq!(m.h.iter().filter(|v| **v != 0.0).count(), e.h.iter().filter(|v| **v != 0.0).count());
    }

    #[test]
    fn crops_go_together_an_empty_one_is_left_out_and_a_bake_goes_over() {
        let d = |x0: f64, v: f32| Dense { x0, z0: 0.0, cell: 16.0, nx: 10, nz: 10, h: vec![v; 100] };
        let (a, b) = (Crop::of(&d(0.0, 10.0), [0.0, 144.0, 0.0, 144.0], cm), Crop::of(&d(256.0, 20.0), [256.0, 400.0, 0.0, 144.0], cm));
        let none = Crop::of(&Dense::default(), [0.0, 1.0, 0.0, 1.0], cm);
        assert!(none.is_empty());
        let t = put_together(&[a.clone(), none.clone(), b.clone()], from_cm).unwrap().unwrap();
        assert_eq!((t.x0, t.nx), (0.0, 26));
        assert_eq!(t.sample(16.0, 16.0), from_cm(cm(10.0)) as f64);
        assert_eq!(t.sample(320.0, 16.0), from_cm(cm(20.0)) as f64);
        assert!(t.sample(200.0, 16.0).is_nan(), "between the two: nothing");
        assert_eq!(put_together(&[none.clone()], from_cm).unwrap().unwrap(), Dense::default());
        // (off the nodes of the other: refused)
        assert!(put_together(&[a.clone(), Crop::of(&d(8.0, 1.0), [8.0, 100.0, 0.0, 100.0], cm)], from_cm).is_err());
        // baked again over: inside the new bake's own box its value where it has one, beyond
        // it the old where the old has one, the new elsewhere
        let one = Crop::of(&d(0.0, 10.0), [0.0, 144.0, 0.0, 144.0], cm);
        let mut two = Crop::of(&d(64.0, 30.0), [64.0, 208.0, 0.0, 144.0], cm);
        two.v[0] = NONE_Q;
        let own = [96.0, 208.0, 0.0, 144.0];
        let t = over(&one, &two, own, false).unwrap().dense(from_cm);
        assert_eq!(t.sample(32.0, 16.0), from_cm(cm(10.0)) as f64, "the old where the new has no data");
        assert_eq!(t.sample(64.0, 0.0), from_cm(cm(10.0)) as f64, "the old where the new's node has no value");
        assert_eq!(t.sample(80.0, 16.0), from_cm(cm(10.0)) as f64, "the old where both have data, beyond the new's own box");
        assert_eq!(t.sample(112.0, 16.0), from_cm(cm(30.0)) as f64, "the new where both have data, in its own box");
        assert_eq!(t.sample(192.0, 16.0), from_cm(cm(30.0)) as f64, "the new's window alone");
        // (water: a lake beyond the new's own box takes a dry node; a dry one keeps a lake)
        let (dry, lake) = (Crop::of(&d(0.0, 0.0), [0.0, 144.0, 0.0, 144.0], |_| 0), Crop::of(&d(0.0, 0.0), [0.0, 144.0, 0.0, 144.0], |_| 7));
        let none = [1e6, 1e6, 1e6, 1e6];
        assert!(over(&dry, &lake, none, true).unwrap().v.iter().all(|&q| q == 7), "a lake found beyond the new's own ground");
        assert!(over(&lake, &dry, none, true).unwrap().v.iter().all(|&q| q == 7), "a lake kept beyond the new's own ground");
        assert!(over(&dry, &lake, none, false).unwrap().v.iter().all(|&q| q == 0), "not water: the published kept");
    }

    #[test]
    fn heights_and_carving_add_up_to_the_ground() {
        let h = |i: usize, k: usize| from_cm(1000 + ((k * 64 + i) as i32 * 13) % 900);
        let mut fin = Lattice::new(0.0, 0.0, 2.0, 64, 48, 16);
        let mut mes = Lattice::new(0.0, 0.0, 2.0, 64, 48, 16);
        for (ti, tk) in [(0, 0), (2, 1), (3, 2)] {
            fin.add_tile(ti, tk);
            mes.add_tile(ti, tk);
        }
        for k in 0..48 {
            for i in 0..64 {
                mes.set(i, k, h(i, k));
                let carved = if i % 7 == 0 { from_cm(cm(h(i, k)) - 250) } else { h(i, k) };
                fin.set(i, k, if (i, k) == (5, 5) { f32::NAN } else { carved });
            }
        }
        mes.set(50, 40, f32::NAN);
        let (m, c, over) = split_ground(&fin, &mes).unwrap();
        assert_eq!(over.len(), 2);
        let m2 = IntLattice::from_bytes(&m.to_bytes(true)).unwrap();
        let c2 = IntLattice::from_bytes(&c.to_bytes(false)).unwrap();
        let o2 = overrides_of(&overrides_bytes(&over)).unwrap();
        assert_eq!(join_ground(&m2, &c2, &o2).unwrap(), fin);
        // Dense grids likewise.
        let df = Dense { x0: 0.0, z0: 0.0, cell: 16.0, nx: 20, nz: 10, h: (0..200).map(|n| from_cm(5000 + n * 7 - if n % 5 == 0 { 300 } else { 0 })).collect() };
        let dm_ = Dense { h: (0..200).map(|n| from_cm(5000 + n * 7)).collect(), ..df.clone() };
        let (carve, meas) = split_dense(&df, &dm_, [0.0, 400.0, 0.0, 400.0], cm).unwrap();
        let back = meas.zip(&carve, |a, d| a.wrapping_add(d)).unwrap();
        assert_eq!(back.dense(from_cm), df);
    }

    #[test]
    fn lists_split_into_sections_and_merge_back() {
        let top = Cell::of_latlon(37.98, 14.23, LIST_LEVEL);
        // every level-13 cell of two level-9 cells, a brick and its heights each, and a
        // coarse object per level-11 cell
        let nines: Vec<Cell> = top.children(4).skip(100).take(2).collect();
        let mut rows = Vec::new();
        for (n, c9) in nines.iter().enumerate() {
            for c in c9.children(4) {
                rows.push(Row { id: c.id(), kind: Kind::Brick, sum: n as u64 + 1 });
                rows.push(Row { id: c.id(), kind: Kind::Heights, sum: 7 });
            }
            for c in c9.children(2) {
                rows.push(Row { id: c.id(), kind: Kind::Coarse, sum: 9 });
            }
        }
        rows.reverse();
        let list = List::of(rows);
        assert_eq!(List::from_bytes(&list.to_bytes()).unwrap(), list);
        // a section is one run of rows, and only its own
        let (a, rest) = list.split(nines[0]);
        assert_eq!(a.rows.len(), 2 * 256 + 16);
        assert!(a.rows.iter().all(|r| nines[0].contains(r.cell())));
        assert!(rest.rows.iter().all(|r| !nines[0].contains(r.cell())));
        assert_eq!(rest.merge(&a), list);
        assert_eq!(a.merge(&rest), list);
        // the newer bake's row wins, the rows it does not make stay
        let mut newer = a.clone();
        newer.rows[0].sum = 42;
        newer.rows.pop();
        let m = list.merge(&newer);
        assert_eq!(m.rows.len(), list.rows.len());
        assert_eq!(m.rows.iter().find(|r| (r.id, r.kind) == (newer.rows[0].id, newer.rows[0].kind)).unwrap().sum, 42);
        // damage is refused
        let mut b = list.to_bytes();
        b.truncate(b.len() - 1);
        assert!(List::from_bytes(&b).is_err());
        assert_eq!(index_of(&index_bytes(&[top, top])).unwrap(), vec![top]);
    }

    #[test]
    fn carving_runs_read_back() {
        let like = IntLattice { geometry: (0.0, 0.0, 2.0, 32, 32, 16), tiles: vec![(0, 0, vec![5; 256]), (1, 1, vec![7; 256])] };
        let mut c = like.clone();
        for t in &mut c.tiles {
            t.2.iter_mut().for_each(|v| *v = 0);
        }
        c.tiles[0].2[3] = -40;
        c.tiles[1].2[0] = 1189;
        c.tiles[1].2[255] = i32::MIN + 1;
        let b = carve_runs(&c);
        assert!(b.len() < 20, "{}", b.len());
        assert_eq!(carve_of_runs(&b, &like).unwrap(), c);
        assert!(carve_of_runs(&b[..b.len() - 1], &like).is_err());
    }

    #[test]
    fn the_files_of_this_format_are_the_same_bytes() {
        // The packs in players' hands and the online set hold these: names, codes and bytes as
        // the program before the two bakers wrote them.
        let c = Cell::from_token("478210c").unwrap();
        let mut rows = Vec::new();
        let mut all = Vec::new();
        for kind in [Kind::Brick, Kind::Heights, Kind::Coarse, Kind::CoarseHeights] {
            let mut o = Object::new(kind, c);
            o.put(b"SCEN", (0..5000u32).flat_map(|v| (v * v % 97).to_le_bytes()).collect());
            o.put(b"KIDS", vec![1, 2, 3]);
            let b = o.to_bytes();
            assert_eq!(Object::from_bytes(&b).unwrap(), o);
            rows.push(Row { id: c.id(), kind, sum: Object::checksum(&b) });
            all.push((o.path(&b), b.len(), fnv1a(&b)));
        }
        let list = List::of(rows).to_bytes();
        all.push((List::path(c.parent(LIST_LEVEL)), list.len(), fnv1a(&list)));
        let index = index_bytes(&[c.parent(LIST_LEVEL)]);
        all.push((INDEX.into(), index.len(), fnv1a(&index)));
        let got: Vec<String> = all.iter().map(|(p, n, h)| format!("{p} {n} {h:016x}")).collect();
        assert_eq!(got, [
            "osm/11/478210c.88d4ca4c9ab58ef4.brick.m7z 330 036cddfbe71278f4",
            "open/11/478210c.88d4ca4c9ab58ef4.heights.m7z 330 999f507d72c351a7",
            "osm/11/478210c.88d4ca4c9ab58ef4.coarse.m7z 330 fa9228faac38db46",
            "open/11/478210c.88d4ca4c9ab58ef4.coarseheights.m7z 330 6710d3dcdbf6a0d9",
            "osm/5/4784.list 84 49a9d1f3c94c64ce",
            "index.m7i 24 74907d347f4c40bb",
        ]);
    }
}
