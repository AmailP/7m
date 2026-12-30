//! The format of the scene bricks' folder `open/` (v12): what the open data under CC BY and
//! like terms gives a brick, and how it is written and read. No source is read here: the CC
//! Baker (`m7_open`) writes the folder, the game reads it.
//!
//! - **[`Ground`]** (a brick, S2 level 11): the ground's heights on the 2 m nodes of the
//!   brick's frame, the coarser surface model's own posts where the 2 m model has nothing,
//!   how high the surface stands over the ground, the tops of what stands there (trees, and roofs
//!   too: which is which takes another source), the surface where it is flat over the ground
//!   (decks, and roofs), the steps in the ground (terrace walls), and the outlines of houses.
//! - **[`Far`]**: a brick's ground at 16 m, and a level-9 cell's from the coarse model.
//! - **[`platform`]**: the level platforms a rule given to the baker puts in a brick. No survey has them.
//!
//! **A small hole is filled, a wide one is a hole.** Where the ground was not measured and
//! measured ground lies close round it (under a house, in a lane, single lines of nodes where
//! the source's grid and the frame's drift apart), the baker gives the nodes heights drawn from that
//! ground, and they are not told apart here. A node of the brick without a height lies in a
//! wide hole (sea, a lake); filling it takes the coastline, so it is done where the folders
//! are joined.
//!
//! **Everything is stored once.** A height, a post and a top are in the one brick whose cell holds
//! their place, and a step is cut at the sides of the cells ([`m7_cells::cut`]): each part is in the
//! brick it lies in, and two parts that meet have the point of the cut in common. Who needs the
//! ground past a brick's edge reads the bricks beside it. (Two bricks of different level-5 cells
//! have a frame each, and so nodes of their own: there no node of one is a node of the other.)

use m7_cells::geo::{Tangent, FRAME_LEVEL};
use m7_cells::object::{read_step, read_varint, step, take, varint, write_set};
use m7_cells::s2cell::Cell;
use m7_cells::s2frame::S2Frame;
use std::path::Path;

pub mod platform;
mod step;
pub use platform::Platform;
pub use step::Step;

/// The folder, and the licence written beside its bricks: every source's credit and terms.
pub const FOLDER: &str = "open";
pub const LICENCE: &str = include_str!("../../../packaging/world/v12/LICENCE-open.txt");

/// What an object of the folder is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// A brick's ground ([`Ground`], `open/11`).
    Ground,
    /// The same seen from far ([`Far`], `open/11`, `open/9`).
    Far,
    /// The level platforms in a brick ([`platform`], `open/11`), where there are any.
    Platforms,
}

impl m7_cells::object::Kind for Kind {
    const ALL: &'static [Kind] = &[Kind::Ground, Kind::Far, Kind::Platforms];
    const HOME: &'static str = FOLDER;
    fn name(self) -> &'static str {
        match self {
            Kind::Ground => "ground",
            Kind::Far => "far",
            Kind::Platforms => "platforms",
        }
    }
    fn code(self) -> u8 {
        match self {
            Kind::Ground => 6,
            Kind::Far => 7,
            // (8 is the map's)
            Kind::Platforms => 9,
        }
    }
}

pub type Object = m7_cells::object::Object<Kind>;
pub type List = m7_cells::object::List<Kind>;

/// Write the folder `open/` under `out`: these objects, its lists, its index and its
/// licence; how many objects and bytes ([`write_set`]).
pub fn write(objects: Vec<Object>, out: &Path) -> Result<(usize, usize), String> {
    write_set(&mut objects.into_iter(), LICENCE, out)
}

/// Metres between the nodes of [`Ground::nodes`]: node (i, k) lies at (i, k) times this in
/// the brick's frame.
pub const NODE: f64 = 2.0;
/// The same for a brick's [`Far`].
pub const FAR_NODE: f64 = 16.0;
/// Posts of the coarse model to a degree, each way.
pub const POSTS: f64 = 3600.0;
/// The level of the coarse model's own far cells.
pub const FAR_LEVEL: u8 = 9;

/// The frame a brick's nodes lie in: its level-5 cell's.
pub fn frame_of(c: Cell) -> S2Frame {
    S2Frame::of(&Tangent::of_cell(c.parent(FRAME_LEVEL)))
}

/// No height at this node.
pub const NONE: i32 = i32::MIN;
/// The most nodes a window holds: damaged data past it.
const MOST: usize = 1 << 24;

/// Heights, whole numbers, on a window of a grid's nodes. The window is the smallest that
/// holds every height, so the same heights are the same bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Nodes {
    /// The first node's numbers.
    pub i0: i64,
    pub k0: i64,
    pub ni: usize,
    pub nk: usize,
    /// Row by row; [`NONE`] where there is no height.
    pub v: Vec<i32>,
}

impl Nodes {
    /// The heights of the nodes [i0, k0, i1, k1] (the last ones included).
    pub fn of([i0, k0, i1, k1]: [i64; 4], height: impl Fn(i64, i64) -> Option<i32>) -> Nodes {
        let (ni, nk) = ((i1 - i0 + 1).max(0) as usize, (k1 - k0 + 1).max(0) as usize);
        let v = (0..ni * nk).map(|n| height(i0 + (n % ni) as i64, k0 + (n / ni) as i64).unwrap_or(NONE)).collect();
        Nodes { i0, k0, ni, nk, v }.trimmed()
    }

    fn trimmed(self) -> Nodes {
        let has = |n: &usize| self.v[*n] != NONE;
        let (mut a, mut b) = ([usize::MAX; 2], [0; 2]);
        for n in (0..self.v.len()).filter(has) {
            let p = [n % self.ni, n / self.ni];
            for d in 0..2 {
                a[d] = a[d].min(p[d]);
                b[d] = b[d].max(p[d] + 1);
            }
        }
        if a[0] == usize::MAX {
            return Nodes::default();
        }
        let v = (a[1]..b[1]).flat_map(|k| self.v[k * self.ni + a[0]..k * self.ni + b[0]].iter().copied()).collect();
        Nodes { i0: self.i0 + a[0] as i64, k0: self.k0 + a[1] as i64, ni: b[0] - a[0], nk: b[1] - a[1], v }
    }

    pub fn is_empty(&self) -> bool {
        self.v.is_empty()
    }

    pub fn get(&self, i: i64, k: i64) -> Option<i32> {
        let (a, b) = (i - self.i0, k - self.k0);
        let inside = a >= 0 && b >= 0 && a < self.ni as i64 && b < self.nk as i64;
        inside.then(|| self.v[b as usize * self.ni + a as usize]).filter(|h| *h != NONE)
    }

    /// These heights, and where there is none `other`'s.
    pub fn or(self, other: &Nodes) -> Nodes {
        if self.is_empty() {
            return other.clone();
        }
        if other.is_empty() {
            return self;
        }
        let (i0, k0) = (self.i0.min(other.i0), self.k0.min(other.k0));
        let (i1, k1) = ((self.i0 + self.ni as i64).max(other.i0 + other.ni as i64), (self.k0 + self.nk as i64).max(other.k0 + other.nk as i64));
        let v = (k0..k1).flat_map(|k| (i0..i1).map(move |i| (i, k))).map(|(i, k)| self.get(i, k).or_else(|| other.get(i, k)).unwrap_or(NONE)).collect();
        Nodes { i0, k0, ni: (i1 - i0) as usize, nk: (k1 - k0) as usize, v }
    }

    /// The window; which nodes have a height, as the lengths of runs without and with, in
    /// turn; the heights as steps from the one before (a row's first from the last row's
    /// first), folded to positive numbers, their low bytes first, then the next, as many
    /// bytes each as the largest needs.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = Vec::new();
        step(&mut b, self.i0);
        step(&mut b, self.k0);
        varint(&mut b, self.ni as u64);
        varint(&mut b, self.nk as u64);
        let (mut runs, mut have, mut n) = (Vec::new(), false, 0u64);
        for h in &self.v {
            if (*h != NONE) != have {
                varint(&mut runs, n);
                (have, n) = (!have, 0);
            }
            n += 1;
        }
        varint(&mut runs, n);
        varint(&mut b, runs.len() as u64);
        b.extend(runs);
        let mut z = Vec::new();
        let mut first = 0i32;
        for row in self.v.chunks(self.ni.max(1)) {
            let mut last = None;
            for &h in row.iter().filter(|h| **h != NONE) {
                let d = h.wrapping_sub(last.unwrap_or(first));
                if last.is_none() {
                    first = h;
                }
                last = Some(h);
                z.push(((d << 1) ^ (d >> 31)) as u32);
            }
        }
        let wide = (0..4).rev().find(|p| z.iter().any(|x| x >> (8 * p) != 0)).map_or(1, |p| p + 1);
        b.push(wide as u8);
        for p in 0..wide {
            b.extend(z.iter().map(|x| (x >> (8 * p)) as u8));
        }
        b
    }

    pub fn from_bytes(b: &[u8]) -> Result<Nodes, String> {
        let mut at = 0;
        let (i0, k0) = (read_step(b, &mut at)?, read_step(b, &mut at)?);
        let (ni, nk) = (read_varint(b, &mut at)?, read_varint(b, &mut at)?);
        let n = ni.checked_mul(nk).filter(|n| *n <= MOST as u64).ok_or("brick: a window too large")? as usize;
        let far = 1 << 40;
        if i0.abs() > far || k0.abs() > far || (n == 0 && (ni, nk) != (0, 0)) {
            return Err("brick: a window off the earth".into());
        }
        let len = read_varint(b, &mut at)?;
        let runs = take(b, &mut at, len)?;
        let (mut have, mut r) = (Vec::with_capacity(n), 0);
        let mut on = false;
        while r < runs.len() {
            let m = read_varint(runs, &mut r)?;
            if m > (n - have.len()) as u64 {
                return Err("brick: a run past its window".into());
            }
            have.resize(have.len() + m as usize, on);
            on = !on;
        }
        if have.len() != n {
            return Err("brick: runs short of their window".into());
        }
        let count = have.iter().filter(|h| **h).count();
        let wide = *b.get(at).ok_or("brick: a grid cut short")? as usize;
        at += 1;
        if !(1..=4).contains(&wide) {
            return Err("brick: heights of no width".into());
        }
        let z = take(b, &mut at, (count * wide) as u64)?;
        if at != b.len() {
            return Err("brick: bytes left after a grid".into());
        }
        let ni = ni as usize;
        let mut v = vec![NONE; n];
        let (mut j, mut first, mut last) = (0, 0i32, None);
        for (n, have) in have.iter().enumerate() {
            if n % ni == 0 {
                last = None;
            }
            if *have {
                let x = (0..wide).fold(0u32, |x, p| x | (z[p * count + j] as u32) << (8 * p));
                let h = last.unwrap_or(first).wrapping_add(((x >> 1) as i32) ^ -((x & 1) as i32));
                if h == NONE {
                    return Err("brick: a height that is none".into());
                }
                if last.is_none() {
                    first = h;
                }
                last = Some(h);
                v[n] = h;
                j += 1;
            }
        }
        Ok(Nodes { i0, k0, ni, nk: nk as usize, v })
    }
}

/// The highest point of something that stands on the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Top {
    /// Its node, row (south) first.
    pub k: i64,
    pub i: i64,
    /// Over the ground [dm].
    pub dm: u32,
    /// Low growth: the highest node of an 18 m square, of its 6 m squares that stay under 3 m.
    pub low: bool,
}

/// A piece of ground a rule given to the baker is about, and what it switches on there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Area {
    /// Its corners in turn [cm], three or more, cut at the cell's sides: where it goes on, the brick
    /// beside has the rest.
    pub outline: Vec<[i32; 2]>,
    /// What stands on a town's ground here and is not on the map becomes houses. (Which that is takes the
    /// map: the reader's to find.)
    pub houses_from_lidar: bool,
}

/// A house of an open technical map.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct House {
    /// The middle of the surface model's heights over the ground in it [dm]; 0: none was measured there.
    pub up: u32,
    /// Its corners in turn [cm], counter-clockwise seen from above. It is whole, in the brick whose cell holds the
    /// middle of the box round it.
    pub outline: Vec<[i32; 2]>,
}

/// A brick's ground as measured, or as made from a surveyed map, what stands on it, and what is switched on over it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ground {
    /// Its sources, by the names the folder's licence gives them.
    pub from: Vec<String>,
    /// [cm], on the nodes of [`NODE`] in the cell.
    pub nodes: Nodes,
    /// The coarse model's posts in the cell that lie round a node without a height, of this brick
    /// or of one beside it [cm]: post (i, k) lies `i` arc seconds east and `-k` north ([`POSTS`]).
    /// Its heights stand apart from the 2 m model's by a constant of the region.
    pub posts: Nodes,
    /// What stands on the ground, where that is 2.5 m or more: the surface over the ground in
    /// quarter metres (10 is 2.5 m), on the nodes of [`NODE`] in the cell.
    pub stands: Nodes,
    /// Sorted. Thinned by the baker.
    pub tops: Vec<Top>,
    /// The surface's height [cm] where it is flat and stands over the ground (decks, and
    /// roofs too), on the nodes of [`NODE`] in the cell.
    pub flat: Nodes,
    /// The parts of the steps in the ground (terrace walls) in the cell, sorted.
    pub steps: Vec<Step>,
    /// In the order of the rules. A brick without one has no section for them.
    pub areas: Vec<Area>,
    /// Sorted by their outlines. A brick without one has no section for them.
    pub houses: Vec<House>,
}

/// The ground seen from far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Far {
    pub from: Vec<String>,
    /// In the cell. Of a brick: every eighth node ([`FAR_NODE`]) [cm]. Of a level-9 cell: the mean of two
    /// by two posts of the coarse model [dm], mean (i, k) at (2i + 1/2) arc seconds east and
    /// -(2k - 1/2) north.
    pub nodes: Nodes,
}

const FROM: &[u8; 4] = b"FROM";
const NODES: &[u8; 4] = b"NODE";
const POST: &[u8; 4] = b"POST";
const STANDS: &[u8; 4] = b"STND";
const TOPS: &[u8; 4] = b"TOPS";
const FLAT: &[u8; 4] = b"FLAT";
const STEPS: &[u8; 4] = b"STEP";
const AREAS: &[u8; 4] = b"AREA";
const HOUSES: &[u8; 4] = b"HOUS";
/// The bit of each switch of an area.
const HOUSES_FROM_LIDAR: u64 = 1;

fn names(o: &Object) -> Result<Vec<String>, String> {
    let s = std::str::from_utf8(section(o, FROM)?).map_err(|e| format!("brick: {e}"))?;
    Ok(s.lines().map(String::from).collect())
}

fn section<'a>(o: &'a Object, tag: &[u8; 4]) -> Result<&'a [u8], String> {
    o.get(tag).ok_or("brick: a section is missing".into())
}

fn of_kind(o: &Object, kind: Kind) -> Result<(), String> {
    if o.kind == kind { Ok(()) } else { Err(format!("brick: an object of kind {:?}", o.kind)) }
}

/// How many, then column by column: the rows and the places in them as steps from the one before,
/// and the heights with a last bit for low growth.
fn tops_to_bytes(tops: &[Top]) -> Vec<u8> {
    let mut b = Vec::new();
    varint(&mut b, tops.len() as u64);
    for of in [|t: &Top| t.k, |t: &Top| t.i] {
        let mut last = 0;
        for t in tops {
            step(&mut b, of(t) - last);
            last = of(t);
        }
    }
    for t in tops {
        varint(&mut b, (t.dm as u64) << 1 | t.low as u64);
    }
    b
}

fn tops_from_bytes(b: &[u8]) -> Result<Vec<Top>, String> {
    let mut at = 0;
    let n = read_varint(b, &mut at)?;
    // (three numbers each, of a byte or more)
    if n > b.len() as u64 / 3 {
        return Err("brick: more tops than bytes".into());
    }
    let mut column = || -> Result<Vec<i64>, String> {
        let mut last = 0i64;
        (0..n).map(|_| read_step(b, &mut at).map(|d| (last = last.wrapping_add(d), last).1)).collect()
    };
    let (k, i) = (column()?, column()?);
    let mut tops = Vec::with_capacity(n as usize);
    for (k, i) in k.into_iter().zip(i) {
        let h = read_varint(b, &mut at)?;
        tops.push(Top { k, i, dm: u32::try_from(h >> 1).map_err(|_| "brick: a top too high")?, low: h & 1 == 1 });
    }
    if at != b.len() {
        return Err("brick: bytes left after its tops".into());
    }
    Ok(tops)
}

/// How many; of each its switches, how many corners, and those as steps from the one before (the
/// first from the last of the area before).
fn areas_to_bytes(areas: &[Area]) -> Vec<u8> {
    let mut b = Vec::new();
    varint(&mut b, areas.len() as u64);
    let mut last = [0i64; 2];
    for a in areas {
        varint(&mut b, if a.houses_from_lidar { HOUSES_FROM_LIDAR } else { 0 });
        ring_to_bytes(&mut b, &a.outline, &mut last);
    }
    b
}

/// How many corners, and those as steps from the one before, the first from `last`.
fn ring_to_bytes(b: &mut Vec<u8>, ring: &[[i32; 2]], last: &mut [i64; 2]) {
    varint(b, ring.len() as u64);
    for p in ring {
        for d in 0..2 {
            step(b, p[d] as i64 - last[d]);
            last[d] = p[d] as i64;
        }
    }
}

fn ring_from_bytes(b: &[u8], at: &mut usize, last: &mut [i64; 2]) -> Result<Vec<[i32; 2]>, String> {
    let corners = read_varint(b, at)?;
    // (two numbers each, of a byte or more)
    if !(3..=b.len() as u64 / 2).contains(&corners) {
        return Err(format!("brick: an outline of {corners} corners"));
    }
    let mut ring = Vec::with_capacity(corners as usize);
    for _ in 0..corners {
        for v in last.iter_mut() {
            *v = v.wrapping_add(read_step(b, at)?);
        }
        let whole = |v: i64| i32::try_from(v).map_err(|_| "brick: an outline off the earth".to_string());
        ring.push([whole(last[0])?, whole(last[1])?]);
    }
    Ok(ring)
}

fn areas_from_bytes(b: &[u8]) -> Result<Vec<Area>, String> {
    let mut at = 0;
    let n = read_varint(b, &mut at)?;
    let mut out = Vec::new();
    let mut last = [0i64; 2];
    for _ in 0..n {
        let on = read_varint(b, &mut at)?;
        if on != HOUSES_FROM_LIDAR {
            return Err(format!("brick: an area with switches that are not known here: {on}"));
        }
        out.push(Area { outline: ring_from_bytes(b, &mut at, &mut last)?, houses_from_lidar: true });
    }
    if out.is_empty() || at != b.len() {
        return Err("brick: areas that are none, or bytes left after them".into());
    }
    Ok(out)
}

/// How many; of each its height, how many corners, and those as steps from the one before (the first from
/// the last of the house before).
fn houses_to_bytes(houses: &[House]) -> Vec<u8> {
    let mut b = Vec::new();
    varint(&mut b, houses.len() as u64);
    let mut last = [0i64; 2];
    for h in houses {
        varint(&mut b, h.up as u64);
        ring_to_bytes(&mut b, &h.outline, &mut last);
    }
    b
}

fn houses_from_bytes(b: &[u8]) -> Result<Vec<House>, String> {
    let mut at = 0;
    let n = read_varint(b, &mut at)?;
    let mut out = Vec::new();
    let mut last = [0i64; 2];
    for _ in 0..n {
        let up = u32::try_from(read_varint(b, &mut at)?).map_err(|_| "brick: a house too high")?;
        out.push(House { up, outline: ring_from_bytes(b, &mut at, &mut last)? });
    }
    if out.is_empty() || at != b.len() {
        return Err("brick: houses that are none, or bytes left after them".into());
    }
    Ok(out)
}

impl Ground {
    pub fn object(&self, c: Cell) -> Object {
        let mut o = Object::new(Kind::Ground, c);
        o.put(FROM, self.from.join("\n").into_bytes());
        o.put(NODES, self.nodes.to_bytes());
        o.put(POST, self.posts.to_bytes());
        o.put(STANDS, self.stands.to_bytes());
        o.put(TOPS, tops_to_bytes(&self.tops));
        o.put(FLAT, self.flat.to_bytes());
        o.put(STEPS, step::to_bytes(&self.steps));
        if !self.areas.is_empty() {
            o.put(AREAS, areas_to_bytes(&self.areas));
        }
        if !self.houses.is_empty() {
            o.put(HOUSES, houses_to_bytes(&self.houses));
        }
        o
    }

    pub fn of(o: &Object) -> Result<Ground, String> {
        of_kind(o, Kind::Ground)?;
        if o.sections.iter().any(|s| ![FROM, NODES, POST, STANDS, TOPS, FLAT, STEPS, AREAS, HOUSES].contains(&&s.0)) {
            return Err("brick: a section that is not known here".into());
        }
        let nodes = |tag| Nodes::from_bytes(section(o, tag)?);
        let (tops, steps) = (tops_from_bytes(section(o, TOPS)?)?, step::from_bytes(section(o, STEPS)?)?);
        let areas = o.get(AREAS).map_or(Ok(Vec::new()), areas_from_bytes)?;
        let houses = o.get(HOUSES).map_or(Ok(Vec::new()), houses_from_bytes)?;
        Ok(Ground { from: names(o)?, nodes: nodes(NODES)?, posts: nodes(POST)?, stands: nodes(STANDS)?, tops, flat: nodes(FLAT)?, steps, areas, houses })
    }
}

impl Far {
    pub fn object(&self, c: Cell) -> Object {
        let mut o = Object::new(Kind::Far, c);
        o.put(FROM, self.from.join("\n").into_bytes());
        o.put(NODES, self.nodes.to_bytes());
        o
    }

    pub fn of(o: &Object) -> Result<Far, String> {
        of_kind(o, Kind::Far)?;
        Ok(Far { from: names(o)?, nodes: Nodes::from_bytes(section(o, NODES)?)? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some() -> Nodes {
        // A disc of a slope with a hole in it.
        let r = |i: i64, k: i64| i * i + k * k;
        Nodes::of([-40, -30, 60, 50], |i, k| (r(i - 3, k - 5) < 400 && r(i, k) > 25).then_some((i * 37 - k * 512 + (i * k) % 7) as i32))
    }

    #[test]
    fn heights_read_back() {
        for n in [some(), Nodes::default(), Nodes { i0: -5, k0: 9, ni: 1, nk: 1, v: vec![i32::MAX] }, Nodes { i0: 0, k0: 0, ni: 2, nk: 2, v: vec![i32::MAX, NONE, i32::MIN + 1, 7] }] {
            assert_eq!(Nodes::from_bytes(&n.to_bytes()).unwrap(), n);
        }
    }

    #[test]
    fn a_window_is_as_small_as_its_heights() {
        let n = some();
        // The disc's nodes (its radius is just under 20).
        assert_eq!((n.i0, n.k0, n.ni, n.nk), (3 - 19, 5 - 19, 39, 39));
        assert_eq!((n.get(0, 0), n.get(3, 24), n.get(3, 25)), (None, Some(3 * 37 - 24 * 512 + 72 % 7), None));
        // The same heights cut from a wider window are the same bytes.
        let r = |i: i64, k: i64| i * i + k * k;
        let wide = Nodes::of([-90, -90, 90, 90], |i, k| (r(i - 3, k - 5) < 400 && r(i, k) > 25).then_some((i * 37 - k * 512 + (i * k) % 7) as i32));
        assert_eq!(wide.to_bytes(), n.to_bytes());
    }

    #[test]
    fn the_first_of_two_grids_has_the_word() {
        let a = Nodes { i0: 0, k0: 0, ni: 2, nk: 1, v: vec![1, NONE] };
        let b = Nodes { i0: 1, k0: -1, ni: 1, nk: 2, v: vec![8, 9] };
        let c = a.clone().or(&b);
        assert_eq!(((c.i0, c.k0, c.ni, c.nk), &c.v[..]), ((0, -1, 2, 2), &[NONE, 8, 1, 9][..]));
        assert_eq!((a.clone().or(&Nodes::default()), Nodes::default().or(&a)), (a.clone(), a));
    }

    #[test]
    fn a_damaged_grid_is_an_error() {
        let b = some().to_bytes();
        for n in 0..b.len() {
            assert!(Nodes::from_bytes(&b[..n]).is_err(), "cut to {n} bytes");
        }
        assert!(Nodes::from_bytes(&[b.clone(), vec![0]].concat()).is_err());
        // (a window of 2^40 nodes in a few bytes)
        let mut huge = vec![0, 0];
        varint(&mut huge, 1 << 20);
        varint(&mut huge, 1 << 20);
        assert!(Nodes::from_bytes(&huge).unwrap_err().contains("too large"));
    }

    fn field(x: i32) -> Area {
        Area { outline: vec![[x, 0], [x + 9000, -100], [i32::MAX, 5], [i32::MIN, 4000]], houses_from_lidar: true }
    }

    fn house(x: i32, up: u32) -> House {
        House { up, outline: vec![[x, 0], [x + 900, -100], [x + 5, i32::MAX]] }
    }

    fn a_ground() -> Ground {
        let tops = vec![Top { k: -70, i: 9, dm: 81, low: false }, Top { k: -70, i: 12, dm: 9, low: true }, Top { k: 4000, i: -8, dm: u32::MAX, low: false }];
        let wall = Step { pts: vec![[-500, 40], [-300, 44], [900, 80]], foot: vec![100, 104, 90], top: vec![250, 260, 251] };
        let stands = Nodes { i0: 4, k0: 5, ni: 3, nk: 1, v: vec![10, NONE, 41] };
        Ground { from: vec!["a".into(), "b".into()], nodes: some(), posts: Nodes { i0: 1, k0: 1, ni: 1, nk: 1, v: vec![3] }, stands, tops, flat: Nodes::default(), steps: vec![wall], areas: vec![field(0), field(700_000)], houses: vec![house(0, 31), house(i32::MIN, u32::MAX)] }
    }

    #[test]
    fn a_ground_reads_back() {
        let c = Cell::from_token("13173bc").unwrap();
        for g in [a_ground(), Ground::default()] {
            let o = Object::from_bytes(&g.object(c).to_bytes()).unwrap();
            assert_eq!(Ground::of(&o).unwrap(), g);
        }
    }

    #[test]
    fn a_damaged_ground_is_an_error() {
        let whole = a_ground().object(Cell::from_token("13173bc").unwrap());
        for s in 0..whole.sections.len() {
            let mut o = whole.clone();
            o.sections.remove(s);
            // (without areas or houses it is a ground with none)
            assert!([AREAS, HOUSES].contains(&&whole.sections[s].0) || Ground::of(&o).is_err(), "without its section {s}");
            let b = &whole.sections[s].1;
            for n in 0..b.len() {
                // (the names are text: cut short they are other names)
                let mut o = whole.clone();
                o.sections[s].1.truncate(n);
                assert!(&whole.sections[s].0 == FROM || Ground::of(&o).is_err(), "section {s} cut to {n} bytes");
                // Another byte: an error or another ground.
                for x in [0, 1, 0x7f, 0x80, 0xff] {
                    let mut o = whole.clone();
                    o.sections[s].1[n] = x;
                    let _ = Ground::of(&o);
                }
            }
        }
        let mut many = Vec::new();
        varint(&mut many, 1 << 60);
        assert!(tops_from_bytes(&many).unwrap_err().contains("more tops"));
    }

    #[test]
    fn a_ground_without_a_rule_or_a_house_says_nothing_of_them() {
        let c = Cell::from_token("13173bc").unwrap();
        let o = Ground { areas: Vec::new(), ..a_ground() }.object(c);
        assert!(o.get(AREAS).is_none() && a_ground().object(c).get(AREAS).is_some());
        let o = Ground { houses: Vec::new(), ..a_ground() }.object(c);
        assert!(o.get(HOUSES).is_none() && a_ground().object(c).get(HOUSES).is_some());
    }

    #[test]
    fn an_area_or_a_house_that_is_not_understood_is_an_error() {
        let two = vec![field(0), field(5)];
        assert_eq!(areas_from_bytes(&areas_to_bytes(&two)).unwrap(), two);
        // No area, a switch of another kind, one with nothing on, two corners, 2^60 areas and corners.
        let of = |v: &[u64]| {
            let mut b = Vec::new();
            v.iter().for_each(|v| varint(&mut b, *v));
            areas_from_bytes(&b).unwrap_err()
        };
        assert!(of(&[0]).contains("none"));
        assert!(of(&[1, 3, 3, 0, 0, 0, 0, 0, 0]).contains("not known here: 3"));
        assert!(of(&[1, 0, 3, 0, 0, 0, 0, 0, 0]).contains("not known here: 0"));
        assert!(of(&[1, 1, 2, 0, 0, 0, 0]).contains("2 corners"));
        assert!(of(&[1, 1, 1 << 60, 0, 0]).contains("corners"));
        assert!(!of(&[1 << 60]).is_empty());
        // No house, one of two corners, one as high as no number here, 2^60 of them.
        let of = |v: &[u64]| {
            let mut b = Vec::new();
            v.iter().for_each(|v| varint(&mut b, *v));
            houses_from_bytes(&b).unwrap_err()
        };
        assert!(of(&[0]).contains("none"));
        assert!(of(&[1, 30, 2, 0, 0, 0, 0]).contains("2 corners"));
        assert!(of(&[1, 1 << 40, 3, 0, 0, 0, 0, 0, 0]).contains("too high"));
        assert!(!of(&[1 << 60]).is_empty());
        // A section of another name.
        let mut o = a_ground().object(Cell::from_token("13173bc").unwrap());
        o.put(b"ELSE", vec![0]);
        assert!(Ground::of(&o).unwrap_err().contains("not known"));
    }
}
