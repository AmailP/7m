//! Where roads meet: the edge of the one paved surface they make, its islands and its paint,
//! from the roads as they are laid out ([`super::laid`]).
//!
//! - **The zone** is where a junction's own surface takes the roads' place: a rectangle round
//!   each meeting, as far as its roads lie beside each other, and round each paved square a
//!   road runs into. Rectangles that overlap are not made into one.
//! - **It is made in squares** of the frame's own net, [`SIDE`] along: a square that the zone
//!   touches is one piece ([`Square`]), and follows from the roads near it alone. Its owner
//!   is the brick whose cell holds its middle ([`Plan::owner`]). That brick makes it, once, and
//!   every brick it reaches into reads that one.
//! - **The paved surface** is every road's own width and the paved squares, with each corner
//!   between two of them rounded ([`FILLET`]): the distance to the nearest edge on a net of
//!   points ([`NET`]). Unpaved ground it goes round is an island.

use super::laid::{meet, paving, Boxes, Class, Laid, Meeting, Outlines};
use super::plan::{bounds, dist, inside, metres, to_piece, P2};
use super::round::Maps;
use crate::format::{paint, surf, Island, Paint};
use crate::world::grow;
use m7_cells::s2cell::Cell;
use m7_cells::s2frame::S2Frame;
use m7_open_format::paving::Surface;
use m7_open_format::Paving;
use m7_osm_format::{key, land, thing};
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The side of a piece [m] (eight make a chunk of the ground, `crate::ground::CHUNK`), and its nodes
/// along a side less one.
pub const SIDE: f64 = 32.0;
/// The net's step [m].
pub const NET: f64 = 0.5;
const N: usize = (SIDE / NET) as usize;
/// The distances are worked out this far from an edge [m]: as far as a patch holds them.
pub const MOST: f64 = 6.35;
/// The radius of a corner's rounding [m] (chosen: what a kerb at a street corner has).
const FILLET: f64 = 2.5;
/// How far past where the roads' surfaces overlap a junction reaches [m]: the rounding, and
/// room to lead its surface over to the roads'.
const ROUND: f64 = 9.0;
/// A junction keeps this far from the end of a bridge or tunnel, which has a surface of its
/// own [m].
const OFF_BRIDGE: f64 = 8.0;
/// How far two roads that part slowly are followed [m].
const FOLLOW: f64 = 150.0;
/// A paved square wider than this is land beside its roads [m].
const WIDEST: f64 = 250.0;
/// Unpaved ground the paving goes round is an island from the first of these areas to the
/// last, painted below the second [m2]; less is paved over, more is a block of the town.
const ISLAND: [f64; 3] = [3.0, 12.0, 700.0];
/// An island is no longer than this [m].
const LONGEST: f64 = 94.0;
/// A kerb's height [m] (chosen: 15 cm is the common one).
const KERB: f64 = 0.15;
/// The roads are laid out this far beyond a cell [m]: the pieces that reach into the brick
/// (a square past its margin and an island from there), a meeting as far from there as a
/// junction reaches, and that meeting's roads as far again.
pub const REACH: f64 = super::MARGIN + SIDE + LONGEST + 2.0 * (FOLLOW + ROUND + 4.0);

/// A square of the frame's net by its column and row.
pub type Square = (i32, i32);

pub fn square_of(p: P2) -> Square {
    ((p[0] / SIDE).floor() as i32, (p[1] / SIDE).floor() as i32)
}

pub fn box_of(q: Square) -> [f64; 4] {
    [q.0 as f64 * SIDE, (q.0 + 1) as f64 * SIDE, q.1 as f64 * SIDE, (q.1 + 1) as f64 * SIDE]
}

/// A paved square or a car park, or a brick's part of ground a rule says is paved.
pub struct Paved {
    pub ring: Vec<P2>,
    /// The pieces of the line where the paving ends, round it: the ring's own. Of a part: those of the parts it
    /// goes on in too, and none along the line between two of them.
    edges: Vec<[P2; 2]>,
    /// Of a part: which paving it is of, one number for all of them.
    whole: Option<u32>,
    /// `surf::*`.
    pub surface: u8,
    /// A square for people on foot, no car park.
    pub on_foot: bool,
}

/// What a piece's surface is made of: the paving's edge and what lies on it.
pub struct Piece {
    pub square: Square,
    /// The zone's rectangles that touch it [x0, x1, z0, z1]; none: paint alone.
    pub within: Vec<[f64; 4]>,
    /// Its nodes' distances to the paving's edge, below 0 on it [m], row by row.
    pub sdf: Vec<f32>,
    pub islands: Vec<Island>,
    pub paint: Vec<Paint>,
}

/// The pieces of a ring's line.
fn sides(ring: &[P2]) -> Vec<[P2; 2]> {
    (0..ring.len()).map(|i| [ring[i], ring[(i + 1) % ring.len()]]).collect()
}

/// Whether two pieces of a line cross.
fn cross(e: &[P2; 2], o: &[P2; 2]) -> bool {
    let left = |a: P2, b: P2, p: P2| (b[0] - a[0]) * (p[1] - a[1]) > (b[1] - a[1]) * (p[0] - a[0]);
    left(e[0], e[1], o[0]) != left(e[0], e[1], o[1]) && left(o[0], o[1], e[0]) != left(o[0], o[1], e[1])
}

/// From a place to the nearest of these pieces of a line; [`MOST`] and more: that.
fn to_edge(p: P2, edges: &[[P2; 2]]) -> f64 {
    edges.iter().map(|e| to_piece(p, e[0], e[1])).fold(MOST, f64::min)
}

/// Where paving ends along a line, a step to each side of it is looked at [m]: more than the parts of one paving
/// lie over one another at a brick's side, and the centimetres their corners are written in.
const ASIDE: f64 = 0.1;
/// A stretch shorter than this is none [m].
const STUB: f64 = 0.03;

/// Those stretches of the rings' lines that have paving on one side alone: where rings overlap, and where a ring
/// goes back along its own line (as one cut at a brick's side does), the paving goes on or there is none.
fn ends(rings: &[&Vec<P2>]) -> Vec<[P2; 2]> {
    let own: Vec<[P2; 2]> = rings.iter().flat_map(|r| sides(r)).collect();
    let paved = |p: P2| rings.iter().any(|r| inside(r, p));
    let mut out = Vec::new();
    for [a, b] in &own {
        let (l, d) = (dist(*a, *b), [b[0] - a[0], b[1] - a[1]]);
        if l < 1e-9 {
            continue;
        }
        let d = d.map(|v| v / l);
        // (along the line and off it)
        let on = |p: &P2| [(p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1], (p[1] - a[1]) * d[0] - (p[0] - a[0]) * d[1]];
        // (cut where another line crosses it, and beside each corner near it)
        let mut cuts = vec![0.0, l];
        for [p, q] in &own {
            let (p, q) = (on(p), on(q));
            if (p[1] > 0.0) != (q[1] > 0.0) {
                cuts.push(p[0] + (q[0] - p[0]) * p[1] / (p[1] - q[1]));
            }
            if p[1].abs() < ASIDE {
                cuts.push(p[0]);
            }
        }
        cuts.retain(|t| (0.0..=l).contains(t));
        cuts.sort_by(f64::total_cmp);
        let at = |t: f64, off: f64| [a[0] + t * d[0] - off * d[1], a[1] + t * d[1] + off * d[0]];
        // (what is left of a side by a corner written a centimetre off is no edge: its way out is another)
        for w in cuts.windows(2).filter(|w| w[1] - w[0] > STUB) {
            let mid = 0.5 * (w[0] + w[1]);
            if paved(at(mid, ASIDE)) != paved(at(mid, -ASIDE)) {
                out.push([at(w[0], 0.0), at(w[1], 0.0)]);
            }
        }
    }
    out
}

/// The parts of the ground the rules say is paved, each a little over its cell's sides. Those of one surface that
/// lie over one another are one paving.
fn by_rule(all: &[Paving]) -> Vec<Paved> {
    let mut rings: Vec<(Vec<P2>, Surface)> = all.iter().map(|p| (metres(&p.outline), p.surface)).collect();
    // (one way round, as an edge's way out goes by it)
    rings.iter_mut().filter(|r| area(&r.0) < 0.0).for_each(|r| r.0.reverse());
    let own: Vec<Vec<[P2; 2]>> = rings.iter().map(|r| sides(&r.0)).collect();
    let goes_on = |a: usize, b: usize| a != b && rings[a].1 == rings[b].1 && own[a].iter().any(|e| own[b].iter().any(|o| cross(e, o)) || inside(&rings[b].0, e[0]));
    let mut whole: Vec<usize> = (0..rings.len()).collect();
    for _ in 0..rings.len() {
        let next = (0..rings.len()).map(|a| (0..rings.len()).filter(|&b| goes_on(a, b) || goes_on(b, a)).map(|b| whole[b]).fold(whole[a], usize::min)).collect();
        if whole == next {
            break;
        }
        whole = next;
    }
    let edges = |a: usize| {
        let all: Vec<&Vec<P2>> = (0..rings.len()).filter(|&b| whole[b] == whole[a]).map(|b| &rings[b].0).collect();
        ends(&all)
    };
    (0..rings.len())
        .map(|a| Paved { ring: rings[a].0.clone(), edges: edges(a), whole: Some(whole[a] as u32), surface: if rings[a].1 == Surface::Setts { surf::STONE } else { surf::ASPHALT }, on_foot: false })
        .collect()
}

/// The roads and junctions round a brick in plan.
pub struct Plan {
    cell: Cell,
    frame: S2Frame,
    bricks: BTreeSet<Cell>,
    pub roads: Vec<Laid>,
    pub paved: Vec<Paved>,
    houses: Outlines,
    zone: BTreeMap<Square, Vec<[f64; 4]>>,
    /// The roads' metres (road, first point) and the paved squares by the squares they are near.
    metres: HashMap<Square, Vec<(u32, u32)>>,
    squares: HashMap<Square, Vec<u32>>,
    /// The lines and bars, and where the middle of each lies.
    paint: BTreeMap<Square, Vec<Paint>>,
}

impl Plan {
    /// From the brick's own map and those round it, and what the rules say is paved there. `bricks`: those there
    /// are, in its frame.
    pub fn new(c: Cell, maps: &Maps, by_rules: &[Paving], bricks: BTreeSet<Cell>) -> Plan {
        let frame = m7_osm_format::frame_of(c);
        let b = grow(frame.bbox(c), REACH);
        let houses = Outlines::new(maps, grow(b, 20.0));
        let (roads, meetings) = super::laid::roads(maps, b, &super::near::Near::of(c), &houses);
        let mut near = Boxes::new(32.0);
        for (n, r) in roads.iter().enumerate() {
            (0..r.pts.len() - 1).step_by(16).for_each(|i| near.add(n, bounds(&r.pts[i..(i + 17).min(r.pts.len())])));
        }
        let mut rects: Vec<[f64; 4]> = meetings.iter().filter_map(|m| rectangle(m, &roads)).collect();
        let mut paved: Vec<Paved> = Vec::new();
        for l in maps.iter().flat_map(|m| &m.1.land).filter(|l| matches!(l.kind, land::PARKING | land::SQUARE)) {
            let ring = metres(&l.rings[0]);
            let at = bounds(&ring);
            if !meet(at, b) || at[1] - at[0] >= WIDEST || at[3] - at[2] >= WIDEST {
                continue;
            }
            if near.find(at).iter().any(|r| roads[*r].pts.iter().zip(&roads[*r].off_ground).any(|(p, off)| !off && meet(bounds([p]), at) && inside(&ring, *p))) {
                rects.push(on_net(grow(at, ROUND)));
                paved.push(Paved { edges: sides(&ring), whole: None, ring, surface: paving(l.tags.get(key::SURFACE), l.kind == land::SQUARE), on_foot: l.kind == land::SQUARE });
            }
        }
        // (with no road on it too: the map leaves such a square to its cover, a rule says it is paved)
        for q in by_rule(by_rules).into_iter().filter(|q| meet(bounds(&q.ring), b)) {
            rects.push(on_net(grow(bounds(&q.ring), ROUND)));
            paved.push(q);
        }
        // (whichever brick asks, the same one after the other)
        rects.sort_by(|a, b| a.iter().zip(b).fold(std::cmp::Ordering::Equal, |o, (x, y)| o.then(x.total_cmp(y))));
        rects.dedup();
        paved.sort_by(|a, b| a.ring[0][0].total_cmp(&b.ring[0][0]).then(a.ring[0][1].total_cmp(&b.ring[0][1])).then(a.ring.len().cmp(&b.ring.len())));
        let mut zone: BTreeMap<Square, Vec<[f64; 4]>> = BTreeMap::new();
        for r in rects {
            let (lo, hi) = (square_of([r[0], r[2]]), square_of([r[1] - 0.1, r[3] - 0.1]));
            (lo.1..=hi.1).flat_map(|k| (lo.0..=hi.0).map(move |i| (i, k))).for_each(|q| zone.entry(q).or_default().push(r));
        }
        let mut out = Plan { cell: c, frame, bricks, roads, paved, houses, zone, metres: HashMap::new(), squares: HashMap::new(), paint: BTreeMap::new() };
        out.index();
        out.walks();
        out.lines();
        out.across(maps, &near);
        out
    }

    fn index(&mut self) {
        let over = |b: [f64; 4]| {
            let (lo, hi) = (square_of([b[0], b[2]]), square_of([b[1], b[3]]));
            (lo.1..=hi.1).flat_map(move |k| (lo.0..=hi.0).map(move |i| (i, k)))
        };
        for (n, r) in self.roads.iter().enumerate() {
            for i in (0..r.pts.len() - 1).filter(|i| !(r.off_ground[*i] && r.off_ground[i + 1])) {
                let b = grow(bounds(&r.pts[i..i + 2]), r.widest(i).max(r.widest(i + 1)) + MOST);
                over(b).filter(|q| self.zone.contains_key(q)).for_each(|q| self.metres.entry(q).or_default().push((n as u32, i as u32)));
            }
        }
        for (n, p) in self.paved.iter().enumerate() {
            over(grow(bounds(&p.ring), MOST)).for_each(|q| self.squares.entry(q).or_default().push(n as u32));
        }
    }

    pub fn houses(&self) -> &Outlines {
        &self.houses
    }

    /// How far a place lies outside the nearest paved square [m] (inside: negative; [`MOST`] and
    /// more: that).
    pub fn paving(&self, p: P2) -> f64 {
        let one = |n: &u32| {
            let q = &self.paved[*n as usize];
            let d = to_edge(p, &q.edges);
            if inside(&q.ring, p) { -d } else { d }
        };
        self.squares.get(&square_of(p)).into_iter().flatten().map(one).fold(MOST, f64::min)
    }

    /// Whether a place lies on a square for people on foot, up to `r` beyond its edge, or as near to a
    /// car park's edge.
    pub fn stands_on(&self, p: P2, r: f64) -> bool {
        self.squares.get(&square_of(p)).into_iter().flatten().any(|n| {
            let q = &self.paved[*n as usize];
            let edge = q.edges.iter().any(|e| to_piece(p, e[0], e[1]) <= r);
            edge || q.on_foot && inside(&q.ring, p)
        })
    }

    /// How far inside the zone a place lies [m]; 0 and less outside.
    pub fn inset(&self, p: P2) -> f64 {
        self.zone.get(&square_of(p)).map_or(0.0, |z| z.iter().map(|r| (p[0] - r[0]).min(r[1] - p[0]).min(p[1] - r[2]).min(r[3] - p[1])).fold(0.0, f64::max))
    }

    /// The brick that makes a square: the one whose cell holds its middle; where there is no
    /// such brick, the first of those at its corners.
    pub fn owner(&self, q: Square) -> Option<Cell> {
        let b = box_of(q);
        let at = |x: f64, z: f64| Some(self.frame.cell(x, z, self.cell.level)).filter(|c| self.bricks.contains(c));
        at(0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])).or_else(|| [at(b[0], b[2]), at(b[1], b[2]), at(b[0], b[3]), at(b[1], b[3])].into_iter().flatten().min())
    }

    /// The squares with something in them that touch a box.
    pub fn touched(&self, b: [f64; 4]) -> BTreeSet<Square> {
        self.zone.keys().chain(self.paint.keys()).copied().filter(|q| meet(box_of(*q), b)).collect()
    }

    /// Whether `p` lies on the paving of another road than `who`, 0.3 m and more in from its
    /// edge, or on a paved square.
    fn on_other(&self, who: usize, p: P2) -> bool {
        const IN: f64 = 0.3;
        let q = square_of(p);
        let road = |&(r, i): &(u32, u32)| {
            let (r, i) = (r as usize, i as usize);
            r != who && Metre::of(&self.roads[r], i).from(p).0 < -IN
        };
        self.metres.get(&q).is_some_and(|v| v.iter().any(road))
            || self.squares.get(&q).is_some_and(|v| v.iter().any(|n| {
                let q = &self.paved[*n as usize];
                inside(&q.ring, p) && q.edges.iter().all(|e| to_piece(p, e[0], e[1]) > IN)
            }))
    }

    /// The roads' own lines through the junctions. Where another road's paving lies a centre
    /// line stops, and an edge is a broken line if the road goes through, none if it comes in
    /// there. They are cut where the road's points have whole numbers of [`PART`].
    fn lines(&mut self) {
        /// (the dashes of both kinds begin anew there: 4.5 m of every 12, 1 m of every 2)
        const PART: usize = 48;
        /// An edge line stands this far in from the paving's edge [m].
        const IN: f64 = 0.3;
        /// This near to an end that lies on another road, a road comes in and does not go
        /// through [m].
        const COMES_IN: usize = 25;
        let mut out: Vec<(Square, Paint)> = Vec::new();
        for (who, r) in self.roads.iter().enumerate().filter(|(_, r)| r.edged.contains(&true)) {
            let n = r.pts.len();
            let ending = |i: usize| r.meets[0] && r.first + i < COMES_IN || r.meets[1] && r.first + i + COMES_IN >= r.last;
            for side in [-1.0f64, 0.0, 1.0] {
                let mut run: Vec<P2> = Vec::new();
                let mut kind: Option<[f64; 2]> = None;
                let mut flush = |run: &mut Vec<P2>, kind: Option<[f64; 2]>| {
                    if let (Some(dash), true) = (kind, run.len() >= 2) {
                        out.push((square_of(run[run.len() / 2]), Paint { kind: paint::LINE, width: 0.15, dash, pts: simplified(run, 0.01) }));
                    }
                    run.clear();
                };
                for i in 0..n {
                    let off = side * (r.half[usize::from(side > 0.0)][i] - IN);
                    let p = r.beside(i, off);
                    let here = r.edged[i] && (side != 0.0 || r.centred[i]) && !r.off_ground[i] && self.inset(p) > 0.0;
                    let want = here.then(|| {
                        // (a road that only ends here is on one side of the centre line: it
                        // does not cross it)
                        let crossed = match side == 0.0 {
                            true => [-1.0, 1.0].iter().all(|o| self.on_other(who, r.beside(i, *o))),
                            false => self.on_other(who, p),
                        };
                        match crossed {
                            false if side == 0.0 => Some([4.5, 12.0]),
                            false => Some([0.0, 0.0]),
                            true if side == 0.0 || ending(i) => None,
                            true => Some([1.0, 2.0]),
                        }
                    });
                    let want = want.flatten();
                    let cut = (r.first + i).is_multiple_of(PART);
                    if want == kind && want.is_some() && cut {
                        run.push(p);
                    }
                    if want != kind || cut {
                        flush(&mut run, kind);
                        kind = want;
                    }
                    if want.is_some() {
                        run.push(p);
                    }
                }
                flush(&mut run, kind);
            }
        }
        out.into_iter().for_each(|(q, p)| self.paint.entry(q).or_default().push(p));
    }

    /// The raised pavements that run into a junction, as areas along its roads.
    fn walks(&mut self) {
        /// (an area is this many points long, cut at whole numbers of it)
        const PART: usize = 12;
        for r in &self.roads {
            for (k, side) in [(0, -1.0), (1, 1.0)] {
                let has: Vec<usize> = (0..r.pts.len()).filter(|&i| r.walk[k][i] > 0.0 && self.inset(r.pts[i]) > 0.0).collect();
                for run in has.chunk_by(|a, b| *b == a + 1).filter(|r| r.len() >= 2) {
                    let (mut a, z) = (run[0], run[run.len() - 1]);
                    while a < z {
                        // (each goes on to the next one's first point, so that they meet)
                        let b = (a + PART - (r.first + a) % PART).min(z);
                        let edge = |w: f64| move |i: usize| r.beside(i, side * (r.half[k][i] + w * r.walk[k][i]));
                        let pts = (a..=b).map(edge(0.0)).chain((a..=b).rev().map(edge(1.0))).collect();
                        self.paint.entry(square_of(r.pts[(a + b) / 2])).or_default().push(Paint { pts, width: 0.0, dash: [0.0; 2], kind: paint::PAVEMENT });
                        a = b;
                    }
                }
            }
        }
    }

    /// Stop and give-way lines and zebra crossings at the map's points for them.
    fn across(&mut self, maps: &Maps, near: &Boxes) {
        let mut points: Vec<(P2, u8, Option<i32>)> = maps
            .iter()
            .flat_map(|m| &m.1.things)
            .filter(|t| matches!(t.kind, thing::STOP | thing::GIVE_WAY) || t.kind == thing::CROSSING && !t.tags.is(key::PAINTED, 0))
            .map(|t| (metres(&[t.at])[0], t.kind, t.tags.get(key::TRAFFIC)))
            .collect();
        points.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]).then(a.0[1].total_cmp(&b.0[1])).then(a.1.cmp(&b.1)));
        let mut zebras: Vec<(usize, usize)> = Vec::new();
        for (p, kind, traffic) in points {
            let around = near.find(grow([p[0], p[0], p[1], p[1]], 3.0));
            let at = around.iter().flat_map(|r| (0..self.roads[*r].pts.len()).map(move |i| (*r, i))).map(|(r, i)| (dist(self.roads[r].pts[i], p), r, i)).min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, r, i)) = at.filter(|a| a.0 < 2.5) else { continue };
            let me = &self.roads[r];
            if me.off_ground[i] {
                continue;
            }
            let made = if kind == thing::CROSSING {
                if zebras.iter().any(|z| z.0 == r && z.1.abs_diff(i) < 6) {
                    continue;
                }
                zebras.push((r, i));
                // Whole bars of half a metre, a metre apart, in the middle of the road.
                let (l, w) = (me.half[0][i] - 0.3, me.half[1][i] - 0.3);
                let bars = (l + w + 0.5).floor().max(1.0);
                let from = 0.5 * (w - l) - 0.5 * (bars - 0.5);
                Paint { kind: paint::ZEBRA, width: if me.class == Class::Street { 2.5 } else { 3.0 }, dash: [0.5, 1.0], pts: vec![me.beside(i, from), me.beside(i, from + bars - 0.5)] }
            } else {
                // The way the map says its traffic goes, else towards the nearer end; up to the
                // other road's edge.
                let forward = me.forward(i, traffic, (me.first + i) * 2 > me.last);
                let mut k = i;
                let edge = loop {
                    let q = me.pts[k];
                    let beside = |o: &usize| {
                        let him = &self.roads[*o];
                        *o != r && (0..him.pts.len() - 1).any(|j| to_piece(q, him.pts[j], him.pts[j + 1]) < him.widest(j) + 0.6)
                    };
                    if around.iter().any(beside) {
                        break Some(k);
                    }
                    k = match forward {
                        true if k + 1 < me.pts.len() && k - i < 40 => k + 1,
                        false if k > 0 && i - k < 40 => k - 1,
                        _ => break None,
                    };
                };
                let Some(k) = edge else { continue };
                let (a, b) = match (me.oneway, forward) {
                    (true, _) => (-me.half[0][k] + 0.3, me.half[1][k] - 0.3),
                    (_, true) => (0.15, me.half[1][k] - 0.3),
                    _ => (-me.half[0][k] + 0.3, -0.15),
                };
                let mut pts = vec![me.beside(k, a), me.beside(k, b)];
                if forward {
                    pts.reverse();
                }
                let (kind, width, dash) = if kind == thing::STOP { (paint::STOP, 0.5, [0.0, 0.0]) } else { (paint::GIVE_WAY, 0.6, [0.5, 0.8]) };
                Paint { kind, width, dash, pts }
            };
            let q = [0, 1].map(|k| 0.5 * (made.pts[0][k] + made.pts[1][k]));
            self.paint.entry(square_of(q)).or_default().push(made);
        }
    }

    /// These squares made: every one follows from the plan alone, not from which others are
    /// asked for with it.
    pub fn pieces(&self, which: &BTreeSet<Square>) -> Vec<Piece> {
        let own: Vec<Square> = which.iter().copied().filter(|q| self.zone.contains_key(q)).collect();
        let made = own.iter().copied().zip(super::side::each(&own, |q| (self.net(*q), vec![NEW; (N + 1) * (N + 1)]))).collect();
        let mut nets = Nets { plan: self, made };
        let mut islands = nets.islands(which);
        which
            .iter()
            .map(|q| Piece {
                square: *q,
                within: self.zone.get(q).cloned().unwrap_or_default(),
                sdf: nets.made.remove(q).map(|m| m.0).unwrap_or_default(),
                islands: islands.remove(q).unwrap_or_default(),
                paint: self.paint.get(q).cloned().unwrap_or_default(),
            })
            .collect()
    }

    /// The distances to the paving's edge on a square's nodes.
    fn net(&self, q: Square) -> Vec<f32> {
        let mut net = Net::new(q);
        for &(r, i) in self.metres.get(&q).into_iter().flatten() {
            net.road(r, &self.roads[r as usize], i as usize);
        }
        for &n in self.squares.get(&q).into_iter().flatten() {
            // (the parts of one paving are one: no corner is rounded between them)
            let q = &self.paved[n as usize];
            net.square(self.roads.len() as u32 + q.whole.map_or(n, |w| self.paved.len() as u32 + w), q);
        }
        net.rounded()
    }
}

/// A node of the frame's net by its column and row.
type Node = (i32, i32);
const S: i32 = N as i32;

/// The square a node is in (the first of those it is on the side of), and its place there.
fn index(n: Node) -> (Square, usize) {
    ((n.0.div_euclid(S), n.1.div_euclid(S)), (n.1.rem_euclid(S) * (S + 1) + n.0.rem_euclid(S)) as usize)
}

/// What is known of the ground at a node: not looked at, of a region gone through, of one
/// that is no island.
const NEW: u8 = 0;
const MET: u8 = 1;
const OPEN: u8 = 2;

/// The distances of the squares made so far, each made when it is first asked for.
struct Nets<'a> {
    plan: &'a Plan,
    made: BTreeMap<Square, (Vec<f32>, Vec<u8>)>,
}

impl Nets<'_> {
    /// None outside the zone.
    fn get(&mut self, q: Square) -> Option<&mut (Vec<f32>, Vec<u8>)> {
        let plan = self.plan;
        match self.made.entry(q) {
            Entry::Occupied(e) => Some(e.into_mut()),
            Entry::Vacant(e) => plan.zone.contains_key(&q).then(|| e.insert((plan.net(q), vec![NEW; (N + 1) * (N + 1)]))),
        }
    }

    /// The unpaved ground round `from` with the box it lies in; None if it is no island:
    /// it reaches the zone's border or is too large.
    fn region(&mut self, from: Node) -> Option<(Vec<Node>, [i32; 4])> {
        let most = 1.2 * ISLAND[2] / (NET * NET);
        let (q, j) = index(from);
        self.get(q)?.1[j] = MET;
        let mut region = vec![from];
        let mut b = [from.0, from.0, from.1, from.1];
        let mut at = 0;
        let open = 'all: loop {
            let Some(&n) = region.get(at) else { break false };
            at += 1;
            b = [b[0].min(n.0), b[1].max(n.0), b[2].min(n.1), b[3].max(n.1)];
            if region.len() as f64 > most || self.plan.inset([n.0 as f64 * NET, n.1 as f64 * NET]) <= NET {
                break true;
            }
            for (di, dk) in [(-1, 0), (0, -1), (1, 0), (0, 1)] {
                let m = (n.0 + di, n.1 + dk);
                let (s, j) = index(m);
                let Some((d, met)) = self.get(s) else { break 'all true };
                match met[j] {
                    _ if d[j] < 0.0 => {}
                    // (the rest of a region that was not gone through to its end)
                    OPEN => break 'all true,
                    NEW => {
                        met[j] = MET;
                        region.push(m);
                    }
                    _ => {}
                }
            }
        };
        if !open {
            return Some((region, b));
        }
        for n in region {
            let (s, j) = index(n);
            if let Some(m) = self.get(s) {
                m.1[j] = OPEN;
            }
        }
        None
    }

    /// The islands in these squares, by the square of their first node; the small ones are
    /// paved over.
    fn islands(&mut self, which: &BTreeSet<Square>) -> BTreeMap<Square, Vec<Island>> {
        let mut out: BTreeMap<Square, Vec<Island>> = BTreeMap::new();
        let mut over: Vec<Node> = Vec::new();
        for q in which {
            for (i, k) in (0..=S).flat_map(|k| (0..=S).map(move |i| (i, k))) {
                let Some(m) = self.get(*q) else { break };
                if m.0[(k * (S + 1) + i) as usize] < 0.0 {
                    continue;
                }
                let from = (q.0 * S + i, q.1 * S + k);
                let (s, j) = index(from);
                if self.get(s).is_none_or(|m| m.1[j] != NEW) {
                    continue;
                }
                let Some((region, b)) = self.region(from) else { continue };
                if (b[1] - b[0]).max(b[3] - b[2]) as f64 * NET >= LONGEST {
                    continue;
                }
                if region.len() as f64 * NET * NET < 0.5 * ISLAND[0] {
                    over.extend(region);
                    continue;
                }
                // Its outline, on a net of its own.
                let own: BTreeSet<Node> = region.iter().copied().collect();
                let small = Small { from: (b[0] - 1, b[2] - 1), n: ((b[1] - b[0] + 3) as usize, (b[3] - b[2] + 3) as usize) };
                let d: Vec<f64> = (0..small.n.0 * small.n.1)
                    .map(|j| {
                        let n = (small.from.0 + (j % small.n.0) as i32, small.from.1 + (j / small.n.0) as i32);
                        let (s, j) = index(n);
                        let d = self.get(s).map_or(-0.25, |m| m.0[j] as f64);
                        if own.contains(&n) { d.max(1e-3) } else if d >= 0.0 { -0.25 } else { d }
                    })
                    .collect();
                let Some(ring) = small.outline(&d) else { continue };
                let size = area(&ring).abs();
                if size < ISLAND[0] {
                    over.extend(region);
                    continue;
                }
                let (edge, houses) = (bounds(&ring), &self.plan.houses);
                if size > ISLAND[2] || houses.near.find(edge).iter().any(|h| houses.rings[*h].iter().any(|p| inside(&ring, *p))) {
                    continue;
                }
                if size < ISLAND[1] {
                    over.extend(&region);
                }
                let mut pts = simplified_ring(&ring, 0.02);
                if area(&pts) < 0.0 {
                    pts.reverse();
                }
                let first = region.iter().min_by_key(|n| (n.1, n.0)).map(|n| index(*n).0).unwrap_or(*q);
                out.entry(first).or_default().push(Island { pts, kerb: if size < ISLAND[1] { 0.0 } else { KERB } });
            }
        }
        for n in over {
            // (a node on the side of a square is each neighbour's too)
            for (di, dk) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let s = ((n.0 - di).div_euclid(S), (n.1 - dk).div_euclid(S));
                let (i, k) = (n.0 - s.0 * S, n.1 - s.1 * S);
                if let Some(m) = self.made.get_mut(&s) {
                    m.0[(k * (S + 1) + i) as usize] = -0.5;
                }
            }
        }
        out.values_mut().for_each(|v| v.sort_by(|a, b| a.pts[0][1].total_cmp(&b.pts[0][1]).then(a.pts[0][0].total_cmp(&b.pts[0][0]))));
        out
    }
}

/// The rectangle's sides moved out to the net's nodes.
fn on_net(b: [f64; 4]) -> [f64; 4] {
    [(b[0] / NET).floor() * NET, (b[1] / NET).ceil() * NET, (b[2] / NET).floor() * NET, (b[3] / NET).ceil() * NET]
}

/// The rectangle of one meeting; None where the roads meet on a bridge or in a tunnel.
fn rectangle(m: &Meeting, roads: &[Laid]) -> Option<[f64; 4]> {
    let inner = |r: &Laid, i: usize| r.spans.iter().any(|s| r.first + i > s.from && r.first + i < s.to);
    if m.roads.iter().any(|(r, i)| inner(&roads[*r], *i)) {
        return None;
    }
    let mut b = [m.at[0], m.at[0], m.at[1], m.at[1]];
    let mut wide = 0.0f64;
    for &(r, at) in &m.roads {
        let me = &roads[r];
        wide = wide.max(me.widest(at));
        for step in [1i64, -1] {
            // Followed while another road of the meeting is beside it.
            let mut i = at as i64;
            loop {
                i += step;
                if i < 0 || i >= me.pts.len() as i64 || (i - at as i64).abs() as f64 > FOLLOW || me.off_ground[i as usize] {
                    break;
                }
                let p = me.pts[i as usize];
                let beside = m.roads.iter().filter(|o| roads[o.0].key != me.key).any(|&(o, k)| {
                    let him = &roads[o];
                    let span = (i - at as i64).unsigned_abs() as usize + 12;
                    let (a, z) = (k.saturating_sub(span), (k + span).min(him.pts.len() - 1));
                    (a..z).any(|j| to_piece(p, him.pts[j], him.pts[j + 1]) < him.widest(j) + me.widest(i as usize) + 0.5)
                });
                b = [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])];
                if !beside {
                    break;
                }
            }
        }
    }
    let mut b = grow(b, wide.min(4.0) + ROUND);
    // Clear of the bridges and tunnels of its roads.
    for &(r, _) in &m.roads {
        let me = &roads[r];
        for p in me.pts.iter().zip(&me.off_ground).filter(|p| *p.1).map(|p| *p.0) {
            if p[0] <= b[0] || p[0] >= b[1] || p[1] <= b[2] || p[1] >= b[3] {
                continue;
            }
            // (off the bridge, but not past the meeting itself)
            let off = |k: usize| {
                let to = m.at[k] - p[k];
                p[k] + to.signum() * OFF_BRIDGE.min(to.abs() - 2.0).max(0.0)
            };
            let cuts = [[off(0), b[1], b[2], b[3]], [b[0], off(0), b[2], b[3]], [b[0], b[1], off(1), b[3]], [b[0], b[1], b[2], off(1)]];
            let size = |c: &[f64; 4]| (c[1] - c[0]) * (c[3] - c[2]);
            let holds = |c: &&[f64; 4]| m.at[0] > c[0] + 1.0 && m.at[0] < c[1] - 1.0 && m.at[1] > c[2] + 1.0 && m.at[1] < c[3] - 1.0;
            b = *cuts.iter().filter(holds).max_by(|a, b| size(a).total_cmp(&size(b)))?;
        }
    }
    (b[1] - b[0] > 4.0 && b[3] - b[2] > 4.0).then(|| on_net(b))
}

/// A metre of a road, from one of its points to the next.
struct Metre {
    at: P2,
    /// Its direction and length.
    t: P2,
    l: f64,
    /// The paved half widths left and right, at its start and at its end.
    half: [[f64; 2]; 2],
    /// Whether the road starts and ends with it.
    ends: [bool; 2],
}

impl Metre {
    fn of(r: &Laid, i: usize) -> Metre {
        let (a, b) = (r.pts[i], r.pts[i + 1]);
        let l = dist(a, b).max(1e-9);
        Metre { at: a, t: [(b[0] - a[0]) / l, (b[1] - a[1]) / l], l, half: [0, 1].map(|k| [r.half[k][i], r.half[k][i + 1]]), ends: [i == 0, i + 2 == r.pts.len()] }
    }

    fn along(&self, p: P2) -> f64 {
        (p[0] - self.at[0]) * self.t[0] + (p[1] - self.at[1]) * self.t[1]
    }

    /// How far `p` lies from its paved edge (below 0: on it), and the way out over that edge
    /// ([`NO_CORNER`]: no corner is rounded there). Past a road's own end nothing of it is
    /// there: the distance is that to the end's own edge.
    fn from(&self, p: P2) -> (f64, P2) {
        let (t, l) = (self.t, self.l);
        let along = self.along(p);
        let across = (p[1] - self.at[1]) * t[0] - (p[0] - self.at[0]) * t[1];
        let side = &self.half[usize::from(across >= 0.0)];
        let half = side[0] + (along / l).clamp(0.0, 1.0) * (side[1] - side[0]);
        // (round the outside of a bend the next metre goes on from this one's end point)
        let past = (along - l).max(-along).max(0.0);
        let last = along < 0.0 && self.ends[0] || along > l && self.ends[1];
        let sign = if across >= 0.0 { 1.0 } else { -1.0 };
        let beside = [-t[1] * sign, t[0] * sign];
        let ahead = if along < 0.0 { [-t[0], -t[1]] } else { t };
        let round = |x: f64| -> (f64, P2) {
            let l = (x * x + past * past).sqrt().max(1e-9);
            (l, [0, 1].map(|k| (beside[k] * x + ahead[k] * past) / l))
        };
        match () {
            _ if past == 0.0 => (across.abs() - half, beside),
            // (a road's end makes no corner: what it ends on goes on there)
            _ if last && across.abs() <= half => (past, NO_CORNER),
            _ if last => (round(across.abs() - half).0, NO_CORNER),
            _ => {
                let (l, out) = round(across.abs());
                (l - half, out)
            }
        }
    }
}

const NO_CORNER: P2 = [0.0, 0.0];
const NOBODY: u32 = u32::MAX;

/// The net of a square: at each node how far it is from the nearest paved edge, whose, and the
/// same of the nearest other road, each with the way out of it.
struct Net {
    from: P2,
    d: [Vec<f32>; 2],
    out: [Vec<[f32; 2]>; 2],
    who: Vec<u32>,
}

impl Net {
    fn new(q: Square) -> Net {
        let n = (N + 1) * (N + 1);
        let b = box_of(q);
        Net { from: [b[0], b[2]], d: [vec![MOST as f32; n], vec![MOST as f32; n]], out: [vec![[0.0; 2]; n], vec![[0.0; 2]; n]], who: vec![NOBODY; n] }
    }

    fn put(&mut self, n: usize, who: u32, d: f64, out: P2) {
        let (d, out) = (d as f32, out.map(|v| v as f32));
        let k = if self.who[n] == who || d < self.d[0][n] { 0 } else { 1 };
        if k == 0 && self.who[n] != who {
            (self.d[1][n], self.out[1][n]) = (self.d[0][n], self.out[0][n]);
            self.who[n] = who;
        } else if d >= self.d[k][n] {
            return;
        }
        (self.d[k][n], self.out[k][n]) = (d, out);
    }

    /// Every node in a box, with its place.
    fn each(&self, b: [f64; 4]) -> impl Iterator<Item = (usize, P2)> + use<> {
        let from = self.from;
        let lo = |v: f64, k: usize| ((v - from[k]) / NET).ceil().max(0.0) as usize;
        let hi = |v: f64, k: usize| ((v - from[k]) / NET).floor().clamp(-1.0, N as f64) + 1.0;
        let (i0, i1, k0, k1) = (lo(b[0], 0), hi(b[1], 0) as usize, lo(b[2], 1), hi(b[3], 1) as usize);
        (k0..k1).flat_map(move |k| (i0..i1).map(move |i| (k * (N + 1) + i, [from[0] + i as f64 * NET, from[1] + k as f64 * NET])))
    }

    fn road(&mut self, who: u32, r: &Laid, i: usize) {
        let me = Metre::of(r, i);
        let reach = r.widest(i).max(r.widest(i + 1)) + MOST;
        // (the nodes abreast of the metre, and round the outside of a bend those as far past
        // it as the bend opens up between it and the next metre)
        let past = |end: bool, other: usize| {
            if end {
                return MOST;
            }
            let o = Metre::of(r, other);
            (reach * (me.t[0] * o.t[1] - me.t[1] * o.t[0]).abs() + 0.01).min(2.5)
        };
        let (lo, hi) = (-past(me.ends[0], i.wrapping_sub(1)), me.l + past(me.ends[1], i + 1));
        for (n, p) in self.each(grow(bounds(&r.pts[i..i + 2]), reach)) {
            let along = me.along(p);
            if along >= lo && along <= hi {
                let (d, out) = me.from(p);
                if d < MOST {
                    self.put(n, who, d, out);
                }
            }
        }
    }

    fn square(&mut self, who: u32, q: &Paved) {
        let sign = area(&q.ring).signum();
        for (n, p) in self.each(grow(bounds(&q.ring), MOST)) {
            let to = |e: &[P2; 2]| to_piece(p, e[0], e[1]);
            let Some(e) = q.edges.iter().min_by(|a, b| to(a).total_cmp(&to(b))) else { continue };
            let [a, b] = *e;
            let l = dist(a, b).max(1e-9);
            let d = if inside(&q.ring, p) { -to(e) } else { to(e) };
            if d < MOST {
                self.put(n, who, d, [(b[1] - a[1]) / l * sign, (a[0] - b[0]) / l * sign]);
            }
        }
    }

    /// The distances with each corner between two of them rounded by a circle of [`FILLET`]
    /// that touches both edges.
    fn rounded(&self) -> Vec<f32> {
        /// Two roads that part more slowly than at 60 degrees have a smaller circle, down to this
        /// radius [m] where they are nearly parallel: a nose 2.5 m wide at its tip. (Chosen: the
        /// whole circle would pave a hundred metres between them.)
        const NOSE: f64 = 1.25;
        let one = |n: usize| {
            let (a, b) = (self.d[0][n] as f64, self.d[1][n] as f64);
            // (the cosine between the ways out of the two)
            let c = (0..2).map(|k| (self.out[0][n][k] * self.out[1][n][k]) as f64).sum::<f64>().max(-0.9999);
            let r = FILLET + (NOSE - FILLET) * ((-c - 0.5) / 0.5).clamp(0.0, 1.0);
            // (what is left to the circle's middle, from each edge)
            let (u, v) = (r - a, r - b);
            let none = self.out[0][n] == [0.0; 2] || self.out[1][n] == [0.0; 2];
            if none || c > 0.98 || u < c * v || v < c * u {
                return a as f32;
            }
            a.min(r - ((u * u + v * v - 2.0 * c * u * v) / (1.0 - c * c)).sqrt()) as f32
        };
        (0..self.who.len()).map(one).collect()
    }
}

/// A window of the net's nodes round one island.
struct Small {
    from: (i32, i32),
    n: (usize, usize),
}

impl Small {
    /// The line where `d` is nothing round the ground above it: the longest there is.
    fn outline(&self, d: &[f64]) -> Option<Vec<P2>> {
        // A crossing by the side of a square it lies on: (column, row, whether the side runs down).
        type Side = (usize, usize, bool);
        let v = |i: usize, k: usize| d[k * self.n.0 + i];
        let place = |(i, k, down): Side| -> P2 {
            let (a, b) = (v(i, k), if down { v(i, k + 1) } else { v(i + 1, k) });
            let t = a / (a - b);
            [NET * (self.from.0 as f64 + i as f64 + if down { 0.0 } else { t }), NET * (self.from.1 as f64 + k as f64 + if down { t } else { 0.0 })]
        };
        let mut next: BTreeMap<Side, Side> = BTreeMap::new();
        for (i, k) in (0..self.n.1 - 1).flat_map(|k| (0..self.n.0 - 1).map(move |i| (i, k))) {
            // The corners round the square, and the side after each.
            let corner = [v(i, k), v(i + 1, k), v(i + 1, k + 1), v(i, k + 1)];
            let paved = corner.map(|c| c < 0.0);
            let side: [Side; 4] = [(i, k, false), (i + 1, k, true), (i, k + 1, false), (i, k, true)];
            // Going round (clockwise seen from above), the paving is left where a side goes from
            // paved to not. The line runs to there from where it was met (from the nearer
            // one: a square with two opposite corners paved joins them when its middle is).
            let out: Vec<usize> = (0..4).filter(|s| paved[*s] && !paved[(s + 1) % 4]).collect();
            let into: Vec<usize> = (0..4).filter(|s| !paved[*s] && paved[(s + 1) % 4]).collect();
            let joined = corner.iter().sum::<f64>() < 0.0;
            for s in &out {
                let from = if out.len() == 1 { into[0] } else if joined { (s + 1) % 4 } else { (s + 3) % 4 };
                next.insert(side[from], side[*s]);
            }
        }
        let mut best: Option<Vec<P2>> = None;
        while let Some((&from, _)) = next.first_key_value() {
            let mut ring = Vec::new();
            let mut at = from;
            while let Some(to) = next.remove(&at) {
                ring.push(place(at));
                at = to;
            }
            ring.dedup_by(|a, b| dist(*a, *b) < 1e-6);
            if ring.len() >= 3 && best.as_ref().is_none_or(|b| area(b).abs() < area(&ring).abs()) {
                best = Some(ring);
            }
        }
        best
    }
}

/// A ring's area, above zero when it runs counter-clockwise seen from above (x east, z south).
fn area(ring: &[P2]) -> f64 {
    let n = ring.len();
    -0.5 * (0..n).map(|i| (ring[i], ring[(i + 1) % n])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>()
}

/// The points of a line that it needs to stay within `off` of itself; its ends stay.
fn simplified(pts: &[P2], off: f64) -> Vec<P2> {
    let mut keep = vec![false; pts.len()];
    let mut todo = vec![(0, pts.len() - 1)];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    while let Some((a, b)) = todo.pop() {
        let far = (a + 1..b).map(|i| (to_piece(pts[i], pts[a], pts[b]), i)).max_by(|x, y| x.0.total_cmp(&y.0));
        if let Some((_, i)) = far.filter(|f| f.0 > off) {
            keep[i] = true;
            todo.extend([(a, i), (i, b)]);
        }
    }
    pts.iter().zip(keep).filter(|k| k.1).map(|k| *k.0).collect()
}

/// A ring simplified as [`simplified`], split where it is widest.
fn simplified_ring(ring: &[P2], off: f64) -> Vec<P2> {
    let far = (0..ring.len()).max_by(|&a, &b| dist(ring[0], ring[a]).total_cmp(&dist(ring[0], ring[b]))).unwrap_or(0);
    if far == 0 {
        return ring.to_vec();
    }
    let mut out = simplified(&ring[..=far], off);
    let back: Vec<P2> = ring[far..].iter().chain(&ring[..1]).copied().collect();
    out.pop();
    out.extend(simplified(&back, off));
    out.pop();
    out
}

/// Whether a square's paving is laid in setts.
pub fn in_setts(p: &Paved) -> bool {
    p.surface == surf::STONE
}

#[cfg(test)]
mod tests {
    use super::*;
    use m7_osm_format::{over, step, way, Brick, Line, Road, Stretch, Tags};

    fn cell() -> Cell {
        Cell::from_token("13173bc").unwrap()
    }

    /// A net's node amid the cell, and in the middle of its square.
    fn middle() -> P2 {
        let b = m7_osm_format::frame_of(cell()).bbox(cell());
        [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])].map(|v| ((v / SIDE).floor() + 0.5) * SIDE)
    }

    fn cm(p: P2) -> [i32; 2] {
        let m = middle();
        [0, 1].map(|k| ((p[k] + m[k]) * 100.0).round() as i32)
    }

    /// A main road through points about the middle, so wide, with more tags from a point on.
    fn road(id: u32, pts: &[P2], wide: i32, more: &[(u32, u8, i32)]) -> Road {
        let pts: Vec<[i32; 2]> = pts.iter().map(|p| cm(*p)).collect();
        let tags = |k: Option<&(u32, u8, i32)>| {
            let mut t = Tags::default();
            t.set(key::WIDTH, wide);
            k.into_iter().for_each(|k| t.set(k.1, k.2));
            t
        };
        let mut ways = vec![Stretch { from: 0, id: id as u64, kind: way::PRIMARY, tags: tags(None) }];
        ways.extend(more.iter().map(|k| Stretch { from: k.0, id: id as u64, kind: way::PRIMARY, tags: tags(Some(k)) }));
        Road { key: id, first: 0, count: pts.len() as u32, start: 0, length: pts.windows(2).map(|w| step(w[0], w[1])).sum(), pts, ways, ..Default::default() }
    }

    struct Made(Plan, Vec<Piece>);

    fn made(roads: Vec<Road>, houses: Vec<Line>) -> Made {
        let map = Brick { roads, houses, ..Default::default() };
        let p = Plan::new(cell(), &[(cell(), &map)], &[], BTreeSet::from([cell()]));
        let all = p.touched([-1e9, 1e9, -1e9, 1e9]);
        let v = p.pieces(&all);
        Made(p, v)
    }

    impl Made {
        /// How far a place about the middle is from the paving's edge.
        fn at(&self, p: P2) -> f64 {
            let m = middle();
            let p = [p[0] + m[0], p[1] + m[1]];
            let q = square_of(p);
            let piece = self.1.iter().find(|j| j.square == q).expect("a square there");
            let b = box_of(q);
            let (u, v) = ((p[0] - b[0]) / NET, (p[1] - b[2]) / NET);
            let (i, k) = ((u as usize).min(N - 1), (v as usize).min(N - 1));
            let (f, g) = (u - i as f64, v - k as f64);
            let d = |i: usize, k: usize| piece.sdf[k * (N + 1) + i] as f64;
            (1.0 - g) * ((1.0 - f) * d(i, k) + f * d(i + 1, k)) + g * ((1.0 - f) * d(i, k + 1) + f * d(i + 1, k + 1))
        }

        fn paved(&self, p: P2) -> bool {
            self.at(p) < 0.0
        }

        fn islands(&self) -> Vec<&Island> {
            self.1.iter().flat_map(|p| &p.islands).collect()
        }
    }

    fn cross(more: &[(u32, u8, i32)]) -> Vec<Road> {
        let main = [-60.0, -30.0, 0.0, 10.0, 40.0, 60.0].map(|x| [x, 0.0]);
        vec![road(1, &main, 600, more), road(2, &[[0.0, 0.0], [0.0, 60.0]], 400, &[])]
    }

    #[test]
    fn the_paving_is_the_roads_with_their_corners_rounded() {
        let m = made(cross(&[]), vec![]);
        for x in [-9.0, -4.0, 0.0, 6.0] {
            assert!(m.paved([x, -2.95]) && !m.paved([x, -3.05]), "at {x}");
        }
        assert!(m.paved([1.95, 10.0]) && !m.paved([2.05, 10.0]));
        // In the corner: a quarter of a circle of 2.5 m touches both edges.
        let off = FILLET - FILLET / 2f64.sqrt();
        let on = |d: f64| m.paved([2.0 + d, 3.0 + d]);
        assert!(on(off - 0.06) && !on(off + 0.06));
        assert!(m.islands().is_empty());
    }

    #[test]
    fn a_road_that_comes_in_aslant_leaves_the_far_edge_as_it_is() {
        let m = made(vec![road(1, &[[-60.0, 0.0], [0.0, 0.0], [60.0, 0.0]], 400, &[]), road(2, &[[0.0, 0.0], [50.0, 40.0]], 560, &[])], vec![]);
        for x in [-4.0, -2.0, -1.0, 0.0, 1.0, 3.0] {
            assert!(!m.paved([x, -2.35]), "at {x}");
        }
    }

    #[test]
    fn a_road_that_goes_on_as_another_has_no_bulge() {
        let m = made(vec![road(1, &[[-60.0, 0.0], [0.0, 0.0]], 600, &[]), road(2, &[[0.0, 0.0], [60.0, 0.0]], 600, &[])], vec![]);
        for x in [-1.0, -0.4, 0.0, 0.3, 1.2] {
            assert!(m.paved([x, 2.95]) && !m.paved([x, 3.05]), "at {x}");
        }
    }

    fn triangle() -> Vec<Road> {
        let (a, b, c) = ([0.0, 0.0], [30.0, 0.0], [15.0, 26.0]);
        vec![road(1, &[a, b], 400, &[]), road(2, &[b, c], 400, &[]), road(3, &[c, a], 400, &[])]
    }

    #[test]
    fn unpaved_ground_the_roads_go_round_is_an_island() {
        let m = made(triangle(), vec![]);
        assert_eq!(m.islands().iter().map(|i| i.kerb).collect::<Vec<_>>(), [KERB]);
        assert!(!m.paved([15.0, 9.0]) && m.paved([15.0, 0.0]));
        let house = Line { pts: [[14.0, 8.0], [14.0, 10.0], [16.0, 10.0], [16.0, 8.0]].map(cm).to_vec(), ..Default::default() };
        assert!(made(triangle(), vec![house]).islands().is_empty(), "a block with a house");
    }

    #[test]
    fn a_junction_keeps_off_a_bridge() {
        let m = middle();
        let from = |more| {
            let p = made(cross(more), vec![]).0;
            move |x: f64| p.inset([m[0] + x, m[1]])
        };
        let clear = from(&[(3, key::OVER, over::BRIDGE)]);
        assert!(clear(0.0) > 0.0 && clear(9.0) == 0.0, "{} {}", clear(0.0), clear(9.0));
        assert_eq!(from(&[(1, key::OVER, over::BRIDGE)])(0.0), 0.0, "a meeting on the bridge");
    }

    #[test]
    fn a_road_s_lines_stop_where_another_comes_in() {
        let m = made(cross(&[]), vec![]);
        let z = middle()[1];
        let along: Vec<&Paint> = m.1.iter().flat_map(|p| &p.paint).filter(|p| p.pts.iter().all(|q| (q[1] - z).abs() < 2.9)).collect();
        // (cut in parts at fixed points of the road: what each length adds up to)
        let long = |dash: [f64; 2], side: f64| along.iter().filter(|p| p.dash == dash && ((p.pts[0][1] - z) - side).abs() < 0.1).map(|p| dist(p.pts[0], p.pts[p.pts.len() - 1])).sum::<f64>();
        let whole = long([0.0, 0.0], -2.7);
        assert!(whole > 20.0, "{whole}");
        assert!((long([4.5, 12.0], 0.0) - whole).abs() < 1.5);
        let broken = long([1.0, 2.0], 2.7);
        // (points a metre apart over a mouth of 3.4 m)
        assert!((1.5..4.5).contains(&broken), "{broken}");
        assert!((long([0.0, 0.0], 2.7) + broken - whole).abs() < 3.0);
    }

    /// A square made alone is the square made with all the others.
    #[test]
    fn a_square_follows_from_the_plan_alone() {
        let Made(plan, all) = made(triangle(), vec![]);
        assert!(all.len() > 1);
        for a in &all {
            let one = &plan.pieces(&BTreeSet::from([a.square]))[0];
            assert!(one.sdf == a.sdf && one.islands == a.islands && one.paint == a.paint, "{:?}", a.square);
        }
    }
}    /// Paving over the corner of four bricks ends round itself alone, its four parts one.
    #[test]
    fn the_parts_of_a_paving_round_a_corner_of_bricks_are_one() {
        // (each part a little over the two sides, as `Rim` hands them on)
        let part = |x: [i32; 2], z: [i32; 2]| Paving { outline: vec![[x[0], z[0]], [x[1], z[0]], [x[1], z[1]], [x[0], z[1]]], surface: Surface::Asphalt };
        let (lo, hi) = ([-4000, 3], [-3, 5000]);
        let all = by_rule(&[part(lo, lo), part(lo, hi), part(hi, lo), part(hi, hi), part([20_000, 21_000], lo)]);
        let round = |q: &Paved| q.edges.iter().map(|e| dist(e[0], e[1])).sum::<f64>();
        assert!(all[..4].iter().all(|q| q.whole == all[0].whole && (round(q) - 360.0).abs() < 1.0), "{:?}", all.iter().map(round).collect::<Vec<_>>());
        assert!(all[4].whole != all[0].whole && (round(&all[4]) - 100.06).abs() < 0.1);
    }


