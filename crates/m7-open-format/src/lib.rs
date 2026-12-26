//! The format of the scene bricks' folder `open/` (v12): what the open data under CC BY and
//! like terms gives a brick, and how it is written and read. No source is read here: the CC
//! Baker (`m7_open`) writes the folder, the game reads it.
//!
//! - **[`Ground`]** (a brick, S2 level 11): the ground's heights on the 2 m nodes of the
//!   brick's frame, the coarser surface model's own posts where the 2 m model has nothing,
//!   the tops of what stands on the ground (trees, and roofs too: which is which takes
//!   another source), and the surface where it is flat over the ground (decks, and roofs).
//! - **[`Far`]**: a brick's ground at 16 m, and a level-9 cell's from the coarse model.
//!
//! **No data is no data.** A node of the brick without a height was not measured (sea, or a
//! hole), or no value of a source whose own spacing is 2 m fell on it (single lines of nodes,
//! where the source's grid and the frame's drift apart); filling it takes the coastline, so it
//! is done where the folders are joined.
//! A node is in a brick when it or one of its eight neighbours lies in the brick's cell, so
//! the ground can be read between nodes anywhere in the cell from that brick alone.

use m7_cells::geo::{Tangent, FRAME_LEVEL};
use m7_cells::object::{read_step, read_varint, step, take, varint, write_set};
use m7_cells::s2cell::Cell;
use m7_cells::s2frame::S2Frame;
use std::path::Path;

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
}

impl m7_cells::object::Kind for Kind {
    const ALL: &'static [Kind] = &[Kind::Ground, Kind::Far];
    const HOME: &'static str = FOLDER;
    fn name(self) -> &'static str {
        match self {
            Kind::Ground => "ground",
            Kind::Far => "far",
        }
    }
    fn code(self) -> u8 {
        match self {
            Kind::Ground => 6,
            Kind::Far => 7,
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
    /// The heights of the nodes [i0, k0, i1, k1] (the last ones included) that are `inside`
    /// or beside one that is.
    pub fn cut([i0, k0, i1, k1]: [i64; 4], inside: impl Fn(i64, i64) -> bool, height: impl Fn(i64, i64) -> Option<i32>) -> Nodes {
        let (ni, nk) = ((i1 - i0 + 1).max(0) as usize, (k1 - k0 + 1).max(0) as usize);
        // (with a rim of one node round the window)
        let w = ni + 2;
        let own: Vec<bool> = (0..w * (nk + 2)).map(|n| inside(i0 - 1 + (n % w) as i64, k0 - 1 + (n / w) as i64)).collect();
        let v = (0..ni * nk)
            .map(|n| {
                let at = (n / ni + 1) * w + n % ni + 1;
                let near = [at - w, at, at + w].iter().any(|&r| own[r - 1] || own[r] || own[r + 1]);
                if near { height(i0 + (n % ni) as i64, k0 + (n / ni) as i64).unwrap_or(NONE) } else { NONE }
            })
            .collect();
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
    /// Low growth: the highest node of a 6 m square that stays under 3 m.
    pub low: bool,
}

/// A brick's ground as measured.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ground {
    /// Its sources, by the names the folder's licence gives them.
    pub from: Vec<String>,
    /// [cm], on the nodes of [`NODE`].
    pub nodes: Nodes,
    /// The coarse model's posts round every node without a height [cm]: post (i, k) lies `i`
    /// arc seconds east and `-k` north ([`POSTS`]). Its heights stand apart from the 2 m
    /// model's by a constant of the region.
    pub posts: Nodes,
    /// Sorted; each in the one brick its node lies in.
    pub tops: Vec<Top>,
    /// The surface's height [cm] where it is flat and stands over the ground (decks, and
    /// roofs too), on the nodes of [`NODE`].
    pub flat: Nodes,
}

/// The ground seen from far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Far {
    pub from: Vec<String>,
    /// Of a brick: every eighth node ([`FAR_NODE`]) [cm]. Of a level-9 cell: the mean of two
    /// by two posts of the coarse model [dm], mean (i, k) at (2i + 1/2) arc seconds east and
    /// -(2k - 1/2) north.
    pub nodes: Nodes,
}

const FROM: &[u8; 4] = b"FROM";
const NODES: &[u8; 4] = b"NODE";
const POST: &[u8; 4] = b"POST";
const TOPS: &[u8; 4] = b"TOPS";
const FLAT: &[u8; 4] = b"FLAT";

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

impl Ground {
    pub fn object(&self, c: Cell) -> Object {
        let mut o = Object::new(Kind::Ground, c);
        o.put(FROM, self.from.join("\n").into_bytes());
        o.put(NODES, self.nodes.to_bytes());
        o.put(POST, self.posts.to_bytes());
        let mut b = Vec::new();
        varint(&mut b, self.tops.len() as u64);
        let (mut k, mut i) = (0, 0);
        for t in &self.tops {
            step(&mut b, t.k - k);
            step(&mut b, t.i - i);
            varint(&mut b, (t.dm as u64) << 1 | t.low as u64);
            (k, i) = (t.k, t.i);
        }
        o.put(TOPS, b);
        o.put(FLAT, self.flat.to_bytes());
        o
    }

    pub fn of(o: &Object) -> Result<Ground, String> {
        of_kind(o, Kind::Ground)?;
        let b = section(o, TOPS)?;
        let (mut at, mut k, mut i) = (0, 0i64, 0i64);
        let mut tops = Vec::new();
        for _ in 0..read_varint(b, &mut at)? {
            k = k.wrapping_add(read_step(b, &mut at)?);
            i = i.wrapping_add(read_step(b, &mut at)?);
            let h = read_varint(b, &mut at)?;
            tops.push(Top { k, i, dm: u32::try_from(h >> 1).map_err(|_| "brick: a top too high")?, low: h & 1 == 1 });
        }
        if at != b.len() {
            return Err("brick: bytes left after its tops".into());
        }
        Ok(Ground { from: names(o)?, nodes: Nodes::from_bytes(section(o, NODES)?)?, posts: Nodes::from_bytes(section(o, POST)?)?, tops, flat: Nodes::from_bytes(section(o, FLAT)?)? })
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
        Nodes::cut([-40, -30, 60, 50], |i, k| r(i - 3, k - 5) < 400, |i, k| (r(i, k) > 25).then_some((i * 37 - k * 512 + (i * k) % 7) as i32))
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
        // The disc's nodes and one more all round (its radius is just under 20).
        assert_eq!((n.i0, n.k0, n.ni, n.nk), (3 - 20, 5 - 20, 41, 41));
        assert_eq!((n.get(0, 0), n.get(3, 25), n.get(3, 26)), (None, Some(3 * 37 - 25 * 512 + 75 % 7), None));
        // The same heights cut from a wider window are the same bytes.
        let r = |i: i64, k: i64| i * i + k * k;
        let wide = Nodes::cut([-90, -90, 90, 90], |i, k| r(i - 3, k - 5) < 400, |i, k| (r(i, k) > 25).then_some((i * 37 - k * 512 + (i * k) % 7) as i32));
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
}
