//! The houses in use: the map's, or those of the open ground ([`m7_open_format::House`]). They are chosen here, once, in
//! memory, before the streets are laid out between them.
//!
//! **One source to a place.** An S2 cell of level [`PLACE`] in which the map has no house takes the open ones; every other
//! keeps the map's. Such a cell lies in one brick, so two bricks choose alike. That is the common rule; a place can be
//! given another ([`Source`], [`super::Base::with_houses`]).
//!
//! **Beside what stands there of ours** ([`left_open`]) the open houses of a brick are thinned before that, as the map is
//! ([`super::without`]), so that every join is given the same ones.

use super::laid::{meet, Boxes};
use super::plan::{bounds, inside, metres, P2};
use super::round::{Maps, Rim};
use m7_cells::s2cell::Cell;
use m7_open_format::{Ground, House};
use m7_osm_format::{key, middle, Brick, Line, Tags};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The level of the cells the source is chosen by: some 570 m a side, a hamlet with its fields (chosen).
pub const PLACE: u8 = 14;

/// Whose houses a place has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// The map's; the open ones where it has none.
    #[default]
    Common,
    Map,
    /// The open ones; the map's where there is none.
    Open,
}

/// The bit of an open house's number; the map's numbers are far below it.
const OPEN: u64 = 1 << 63;
/// Whether a house is one of the open ground's.
pub fn is_open(h: &Line) -> bool {
    h.id & OPEN != 0
}

/// An open house as the map's are.
fn line(h: &House) -> Line {
    let mut tags = Tags::default();
    if h.up > 0 {
        tags.set(key::HEIGHT, h.up.min(i32::MAX as u32 / 10) as i32 * 10);
    }
    // (its number seeds its looks: its first corner, the same in every brick)
    let [x, z] = h.outline[0].map(|v| v as u32 as u64);
    Line { id: OPEN | ((x << 31) ^ z), tags, pts: h.outline.clone(), ..Default::default() }
}

/// The place an outline is of, in the frame of brick `c`: that of its middle.
fn places(c: Cell) -> impl Fn(&[[i32; 2]]) -> Cell {
    let f = m7_osm_format::frame_of(c);
    move |pts| {
        let p = metres(&[middle(pts)])[0];
        f.cell(p[0], p[1], PLACE)
    }
}

/// The open houses of brick `c` that stay beside what stands there of ours. One that a shape of it (`shapes`, outlines in
/// the frame's metres) stands on goes. So do all those of a place whose every house of the map went for it (`was`: the map
/// as the bricks have it, `left`: what is laid out): the place stays the map's.
pub fn left_open(houses: &mut Vec<House>, c: Cell, shapes: &[Vec<P2>], was: &Brick, left: &Brick) {
    let place = places(c);
    let of = |map: &Brick| map.houses.iter().map(|h| place(&h.pts)).collect::<BTreeSet<Cell>>();
    let emptied: BTreeSet<Cell> = if was.houses.len() == left.houses.len() { BTreeSet::new() } else { &of(was) - &of(left) };
    houses.retain(|h| {
        let ring = metres(&h.outline);
        !emptied.contains(&place(&h.outline)) && !shapes.iter().any(|s| overlap(s, &ring))
    });
}

/// The maps with the houses in use: `own`, `rims` and `past` are the ground of brick `c`, of those beside it and of those
/// a bridge of it ends in. A map that takes no open house is the one given.
pub fn in_use<'a>(c: Cell, maps: &Maps<'a>, own: &Ground, rims: &[&Rim], past: &[Arc<Ground>], source: &dyn Fn(Cell) -> Source) -> Vec<(Cell, Cow<'a, Brick>)> {
    let mut out: Vec<(Cell, Cow<Brick>)> = maps.iter().map(|m| (m.0, Cow::Borrowed(m.1))).collect();
    let open: Vec<&House> = own.houses.iter().chain(rims.iter().flat_map(|r| &r.houses)).chain(past.iter().flat_map(|g| &g.houses)).collect();
    if open.is_empty() {
        return out;
    }
    let place = places(c);
    let mapped: BTreeSet<Cell> = maps.iter().flat_map(|m| &m.1.houses).map(|h| place(&h.pts)).collect();
    let taken: BTreeSet<Cell> = (open.iter().map(|h| place(&h.outline)))
        .filter(|at| match source(*at) {
            Source::Common => !mapped.contains(at),
            Source::Map => false,
            Source::Open => true,
        })
        .collect();
    for (_, map) in &mut out {
        if map.houses.iter().any(|h| taken.contains(&place(&h.pts))) {
            map.to_mut().houses.retain(|h| !taken.contains(&place(&h.pts)));
        }
    }
    let (mut rings, mut near) = (Vec::new(), Boxes::new(16.0));
    for h in out.iter().flat_map(|m| &m.1.houses) {
        let ring = metres(&h.pts);
        near.add(rings.len(), bounds(&ring));
        rings.push(ring);
    }
    let mut more: BTreeMap<Cell, Vec<Line>> = BTreeMap::new();
    // (a brick can lie beside it and at a bridge's end too)
    let mut had = BTreeSet::new();
    for h in open.into_iter().filter(|h| had.insert(&h.outline)) {
        let (at, ring) = (place(&h.outline), metres(&h.outline));
        // (at the side of a cell one of the map's may stand on it)
        if taken.contains(&at) && !near.find(bounds(&ring)).iter().any(|n| overlap(&rings[*n], &ring)) {
            more.entry(at.parent(c.level)).or_default().push(line(h));
        }
    }
    for (cell, map) in &mut out {
        if let Some(more) = more.remove(cell) {
            map.to_mut().houses.extend(more);
        }
    }
    out
}

/// Whether two outlines have ground in common.
fn overlap(a: &[P2], b: &[P2]) -> bool {
    let side = |p: P2, q: P2, r: P2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    let edges = |r: &[P2]| (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()])).collect::<Vec<_>>();
    let of_b = edges(b);
    let cross = |(p, q): (P2, P2), (r, s): (P2, P2)| side(p, q, r) * side(p, q, s) < 0.0 && side(r, s, p) * side(r, s, q) < 0.0;
    meet(bounds(a), bounds(b)) && (inside(a, b[0]) || inside(b, a[0]) || edges(a).iter().any(|e| of_b.iter().any(|g| cross(*e, *g))))
}
