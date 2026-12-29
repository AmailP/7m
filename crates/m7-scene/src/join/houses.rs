//! The houses in use: the map's, or those of the open ground ([`m7_open_format::House`]). They are chosen here, once, in
//! memory, before the streets are laid out between them.
//!
//! **One source to a place.** An S2 cell of level [`PLACE`] in which the map has no house takes the open ones; every other
//! keeps the map's. Such a cell lies in one brick, so two bricks choose alike. That is the common rule; a place can be
//! given another ([`Source`], [`super::Base::with_houses`]).
//!
//! **Beside what stands there of ours** ([`left_open`]) the open houses of a brick are thinned before that, as the map is
//! ([`super::without`]), so that every join is given the same ones.

use super::laid::{meet, Boxes, Laid};
use super::meets::Metre;
use super::plan::{bounds, dist, inside, metres, split, P2};
use super::round::{Maps, Rim};
use super::things::area;
use crate::world::grow;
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
/// A house stands on the paving when it reaches this far in [m] (chosen: less is within what an outline is good to).
const IN: f64 = 0.15;
/// The least that is left of a house cut at a road [m²] (chosen: less is a shed).
const LEAST: f64 = 12.0;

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

/// The part of an outline past the line through `o` across `n`, on the side `n` points to.
fn past(ring: &[P2], o: P2, n: P2) -> Vec<P2> {
    let up = |p: P2| (p[0] - o[0]) * n[0] + (p[1] - o[1]) * n[1];
    let mut out = Vec::new();
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let (u, v) = (up(a), up(b));
        if u >= 0.0 {
            out.push(a);
        }
        if (u >= 0.0) != (v >= 0.0) {
            out.push([0, 1].map(|d| a[d] + u / (u - v) * (b[d] - a[d])));
        }
    }
    out
}

/// The paving of the roads laid out round a brick, by place.
struct Paving<'r> {
    roads: &'r [Laid],
    /// Road and the first of two points, on the ground.
    metres: Vec<(usize, usize)>,
    /// Of each road, where it leaves the ground (a tunnel's mouth, a bridge's end), and the way on from there.
    mouths: Vec<Vec<(P2, P2)>>,
    near: Boxes,
}

impl Paving<'_> {
    fn new(roads: &[Laid]) -> Paving<'_> {
        let mut out = Paving { roads, metres: Vec::new(), mouths: roads.iter().map(mouths).collect(), near: Boxes::new(16.0) };
        for (n, r) in roads.iter().enumerate() {
            for i in (0..r.pts.len() - 1).filter(|i| !(r.off_ground[*i] && r.off_ground[*i + 1])) {
                out.near.add(out.metres.len(), grow(bounds(&r.pts[i..i + 2]), r.widest(i).max(r.widest(i + 1))));
                out.metres.push((n, i));
            }
        }
        out
    }

    /// The roads on whose paving `p` lies: road, point, how far in from its edge [m], and the way out over it.
    fn on(&self, p: P2) -> impl Iterator<Item = (usize, usize, f64, P2)> + '_ {
        self.near.find(bounds([&p])).into_iter().filter_map(move |m| {
            let (n, i) = self.metres[m];
            let r = &self.roads[n];
            let metre = Metre::of(r, i);
            let (along, (off, out)) = (metre.along(p), metre.from(p));
            (off < 0.0 && !(along < 0.0 && past_the_ground(r, i, -1, p) || along > metre.l && past_the_ground(r, i + 1, 1, p))).then_some((n, i, -off, out))
        })
    }

    /// Where a road's paving on the ground ends straight across it, and the way out over that end: where nothing comes
    /// after it, and at its [`Paving::mouths`].
    fn ends(&self, n: usize) -> impl Iterator<Item = (P2, P2)> + '_ {
        let r = &self.roads[n];
        let k = r.pts.len() - 1;
        let of = [(r.pts[0], r.pts[1]), (r.pts[k], r.pts[k - 1])];
        (0..2).filter(move |e| r.ends()[*e] && !r.meets[*e] && !self.on(of[*e].0).any(|q| q.0 != n)).map(move |e| {
            let (d, l) = (less(of[e].0, of[e].1), dist(of[e].0, of[e].1).max(f64::MIN_POSITIVE));
            (of[e].0, d.map(|v| v / l))
        }).chain(self.mouths[n].iter().copied())
    }
}

/// See [`Paving::mouths`].
fn mouths(r: &Laid) -> Vec<(P2, P2)> {
    let of = |on: usize, off: usize| (!r.off_ground[on] && r.off_ground[off]).then(|| {
        let l = dist(r.pts[on], r.pts[off]).max(f64::MIN_POSITIVE);
        (r.pts[off], less(r.pts[off], r.pts[on]).map(|v| v / l))
    });
    (1..r.pts.len()).flat_map(|i| [of(i - 1, i), of(i, i - 1)]).flatten().collect()
}

/// Whether `p`, near point `i` of a road and past it in direction `by`, lies past a tunnel's mouth or the end of a bridge
/// there: the road's paving on the ground ends straight across it.
fn past_the_ground(r: &Laid, i: usize, by: isize, p: P2) -> bool {
    let next = |j: usize| j.checked_add_signed(by).filter(|j| *j < r.pts.len());
    let near = |j: &usize| dist(r.pts[*j], r.pts[i]) <= r.widest(i);
    let Some(end) = std::iter::successors(Some(i), |j| next(*j)).take_while(near).find(|j| r.off_ground[*j]) else { return false };
    let before = end.checked_add_signed(-by).unwrap();
    dot(less(p, r.pts[end]), less(r.pts[end], r.pts[before])) > 0.0
}

fn less(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// Cuts the open houses of a map along the edges of the paving they reach onto: along the road or, where it ends at
/// the house or goes into a tunnel or onto a bridge there, across its end, whichever leaves more. One of which too
/// little is left goes. (The streets have made room for them before, as for the map's; the two sources differ by a
/// metre or two.) `roads` are those laid out round the brick, not only what it holds of them: a long house at the line
/// is cut alike in both bricks.
pub fn off_the_paving(map: &mut Brick, roads: &[Laid]) {
    if map.houses.iter().any(is_open) {
        let paving = Paving::new(roads);
        map.houses.retain_mut(|h| !is_open(h) || cut(h, &paving));
    }
}

/// A place this near a line is on it: outlines are whole centimetres [m].
const SAME: f64 = 0.01;

/// Whether enough of a house is left.
fn cut(h: &mut Line, paving: &Paving) -> bool {
    let mut ring = metres(&h.pts);
    if paving.near.find(bounds(&ring)).is_empty() {
        return true;
    }
    // (a bend takes a cut for every few metres of it)
    for turn in 0..16 {
        // (of two as deep, the same one in every brick)
        let mut most = (IN, (0, 0), None);
        for p in split(&[&ring[..], &ring[..1]].concat(), 0.5) {
            for (n, i, side, out) in paving.on(p) {
                let r = &paving.roads[n];
                // (an end farther off than that has no part in how deep `p` lies)
                let ends = paving.ends(n).filter(|e| dist(p, e.0) <= 2.0 * r.widest(i));
                let deep = ends.map(|(o, out)| -dot(less(p, o), out)).filter(|d| *d >= 0.0).fold(side, f64::min);
                let by = (r.key, r.first + i);
                if deep > most.0 || deep == most.0 && by > most.1 {
                    most = (deep, by, Some((n, i, p, side, out)));
                }
            }
        }
        let Some((n, i, p, side, out)) = most.2 else {
            if turn > 0 {
                h.pts = ring.iter().map(|p| p.map(|v| (v * 100.0).round() as i32)).collect();
            }
            return true;
        };
        let r = &paving.roads[n];
        let wide = r.half[0][i] + r.half[1][i];
        let edges = [([0, 1].map(|d| p[d] + side * out[d]), out), ([0, 1].map(|d| p[d] - (wide - side) * out[d]), out.map(|v| -v))];
        // (an end counts where it lies at the house and the cut takes the place that is on the paving: not again where
        // the wall it made stands)
        let at = grow(bounds(&ring), r.widest(i));
        let over = paving.ends(n).filter(|(o, out)| meet(bounds([o]), at) && dot(less(p, *o), *out) < -SAME);
        ring = edges.into_iter().chain(over).map(|(o, out)| past(&ring, o, out)).max_by(|a, b| area(a).total_cmp(&area(b))).unwrap();
        if ring.len() < 3 || area(&ring) < LEAST {
            return false;
        }
    }
    false
}
