//! The public roads laid out in plan, from the map alone: smooth centre lines with their
//! widths, pavements and surfaces, by rules of a road's kind where the map says nothing.
//!
//! Everything at a point follows from the map within about 60 m of it: a road's points are
//! counted from its own start ([`m7_osm_format::step`]), so it is laid out alike whichever
//! brick asks.

use super::plan::{bounds, dist, metres, P2};
use super::near::Near;
use super::round::Maps;
use crate::format::surf;
use crate::world::grow;
use m7_osm_format::{key, over, step, surface, way, Brick, Tags};
use std::collections::HashMap;
use std::hash::Hash;

/// A road's verge [m]: gravel along a road between towns, and a strip beside a street (both
/// chosen; the map does not say it).
const VERGE_ROAD: f64 = 1.0;
const VERGE_STREET: f64 = 0.25;
/// A street stops this far short of a house [m].
const HOUSE_GAP: f64 = 0.1;
/// The most a road goes over to one side for the houses beside it [m].
const ASIDE: f64 = 1.5;
/// The narrowest half of a street that a house leaves [m]: a small car's own width and a hand.
const NARROWEST: f64 = 1.1;
/// The strip between a street and the houses is a raised pavement when there is this much of
/// it, up to its widest; houses farther than the last leave the street open [m] (chosen after
/// the pavements of small towns).
const WALK: [f64; 3] = [0.9, 1.8, 4.0];
/// A street's end piece shorter than this that leads nowhere is left out [m].
const STUB: f64 = 10.0;

/// A road by how it is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    Motorway,
    Main,
    Road,
    Link,
    Street,
}

impl Class {
    fn of(kind: u8) -> Class {
        match kind {
            way::MOTORWAY => Class::Motorway,
            way::TRUNK | way::PRIMARY => Class::Main,
            way::SECONDARY | way::TERTIARY => Class::Road,
            way::MOTORWAY_LINK..=way::TERTIARY_LINK => Class::Link,
            _ => Class::Street,
        }
    }

    /// Half of what a road of the class takes with its verges, no figure being said [m].
    pub fn half(self) -> f64 {
        match self {
            Class::Motorway => 6.35,
            Class::Main | Class::Link => 4.5,
            Class::Road => 4.0,
            Class::Street => 2.75,
        }
    }
}

/// A stretch on a bridge or in a tunnel.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub tunnel: bool,
    /// Its first and last point, by their numbers in the whole road.
    pub from: usize,
    pub to: usize,
    pub name: String,
}

/// A piece of a road, a point about every metre.
#[derive(Clone, Debug, PartialEq)]
pub struct Laid {
    /// The whole road's number.
    pub key: u32,
    pub class: Class,
    pub name: String,
    pub ways: Vec<u64>,
    pub lanes: u8,
    /// A lane by its class that the map gives the width of a local road (type F, which the table of
    /// guard rails of DM 2367/2004 has): 8.5 m with its shoulders (not checked in the road norm).
    pub wide: bool,
    /// One way only, along its points.
    pub oneway: bool,
    /// The map says that its lanes are marked.
    pub marked: bool,
    /// The number of its first point in the whole road, that road's last one, and from one to
    /// the next [m].
    pub first: usize,
    pub last: usize,
    pub ds: f64,
    /// Whether the whole road's start and end lie on another road.
    pub meets: [bool; 2],
    pub verge: f64,
    pub pts: Vec<P2>,
    /// The same points where the map has the road, before it went over to one side for the houses.
    pub mapped: Vec<P2>,
    /// To the right of its direction.
    pub normals: Vec<P2>,
    /// The paved half width to the left and right, and the raised pavement beyond it [m].
    pub half: [Vec<f64>; 2],
    pub walk: [Vec<f64>; 2],
    /// `surf::*`.
    pub surface: Vec<u8>,
    /// Whether its edges and its centre have a line.
    pub edged: Vec<bool>,
    pub centred: Vec<bool>,
    /// The limit the map tells [km/h]; 0: none.
    pub limit: Vec<u8>,
    pub off_ground: Vec<bool>,
    pub spans: Vec<Span>,
}

impl Laid {
    /// Its points `a` to `b`.
    pub fn cut(&self, a: usize, b: usize) -> Laid {
        let half = |v: &[Vec<f64>; 2]| [v[0][a..=b].to_vec(), v[1][a..=b].to_vec()];
        Laid {
            name: self.name.clone(),
            ways: self.ways.clone(),
            wide: self.wide,
            first: self.first + a,
            pts: self.pts[a..=b].to_vec(),
            mapped: self.mapped[a..=b].to_vec(),
            normals: self.normals[a..=b].to_vec(),
            half: half(&self.half),
            walk: half(&self.walk),
            surface: self.surface[a..=b].to_vec(),
            edged: self.edged[a..=b].to_vec(),
            centred: self.centred[a..=b].to_vec(),
            limit: self.limit[a..=b].to_vec(),
            off_ground: self.off_ground[a..=b].to_vec(),
            spans: self.spans.iter().filter(|s| s.from < self.first + b && s.to > self.first + a).cloned().collect(),
            ..*self
        }
    }

    /// Whether its first and last points here are the whole road's.
    pub fn ends(&self) -> [bool; 2] {
        [self.first == 0, self.first + self.pts.len() > self.last]
    }

    /// Whether the traffic something at point `i` is for goes along its points: as a one-way road
    /// does, as the map tells (`traffic`: its heading [degrees]), else as `or` says.
    pub fn forward(&self, i: usize, traffic: Option<i32>, or: bool) -> bool {
        self.oneway
            || traffic.map_or(or, |t| {
                let (n, a) = (self.normals[i], (t as f64).to_radians());
                n[1] * a.sin() + n[0] * a.cos() > 0.0
            })
    }

    pub fn widest(&self, i: usize) -> f64 {
        self.half[0][i].max(self.half[1][i])
    }

    pub fn beside(&self, i: usize, off: f64) -> P2 {
        [0, 1].map(|k| self.pts[i][k] + self.normals[i][k] * off)
    }
}

/// Where two roads or more meet.
pub struct Meeting {
    pub at: P2,
    /// The roads, and the point of each there.
    pub roads: Vec<(usize, usize)>,
}

/// A stretch of a road with its texts at hand.
#[derive(Clone)]
struct Stretch<'a> {
    from: u32,
    id: u64,
    kind: u8,
    tags: &'a Tags,
    name: &'a str,
}

/// So much of a road before a bridge or a tunnel and after it is read with it [mm]: more than twice
/// what a road's height is the mean of.
const LEAD: u32 = 90_000;

/// A road put together from its parts: the cuts are out again where the part beside is at hand.
struct Chain<'a> {
    key: u32,
    length: u32,
    /// Whether its ends are still cuts.
    cut: [bool; 2],
    pts: Vec<[i32; 2]>,
    /// How far along the whole road each lies [mm].
    at: Vec<u32>,
    /// What it is from which of these points on.
    ways: Vec<(usize, Stretch<'a>)>,
}

impl Chain<'_> {
    /// Its bridges and tunnels: first and last point.
    fn spans(&self) -> Vec<(usize, usize)> {
        let to = |k: usize| self.ways.get(k + 1).map_or(self.pts.len() - 1, |w| w.0);
        (0..self.ways.len()).filter(|k| matches!(self.ways[*k].1.tags.get(key::OVER), Some(over::BRIDGE | over::TUNNEL))).map(|k| (self.ways[k].0, to(k))).filter(|s| s.1 > s.0).collect()
    }

}

/// The roads that go on from the end `from` of one, `left` of them, and where a road is shorter than that those
/// that go on from its other end: each with whether it is entered at its first point, and how much of it.
/// `road` gives a road's length and its ends, where they are the whole road's.
pub fn onward<K: Copy + Eq + Hash>(from: Option<K>, left: u32, at: &HashMap<K, Vec<(usize, bool)>>, road: impl Fn(usize) -> (u32, [Option<K>; 2])) -> Vec<(usize, bool, u32)> {
    let (mut out, mut most, mut next) = (Vec::new(), HashMap::new(), vec![(from, left)]);
    while let Some((end, left)) = next.pop() {
        let Some(p) = end.filter(|p| left > most.get(p).copied().unwrap_or(0)) else { continue };
        most.insert(p, left);
        for &(n, first) in at.get(&p).into_iter().flatten() {
            out.push((n, first, left));
            let (long, ends) = road(n);
            next.push((ends[first as usize], left.saturating_sub(long)));
        }
    }
    out
}

/// Which pieces of each road (each from a point to the next) belong to a bridge or tunnel that comes `near` a
/// brick, or to what leads up to it. Where the road ends there, those that begin or end at the same point go on
/// from it.
fn led_of(chains: &[Chain], near: &Near) -> Vec<Vec<bool>> {
    let mut led: Vec<Vec<bool>> = chains.iter().map(|c| vec![false; c.pts.len() - 1]).collect();
    let mut spans: Vec<(usize, (usize, usize))> = chains.iter().enumerate().flat_map(|(n, c)| c.spans().into_iter().map(move |s| (n, s))).collect();
    let (mut now, mut left): (Vec<_>, Vec<_>) = spans.into_iter().partition(|(n, s)| near.meets(&metres(&chains[*n].pts[s.0..=s.1])));
    let mut at: HashMap<[i32; 2], Vec<(usize, bool)>> = HashMap::new();
    let whole = |n: usize| {
        let c: &Chain = &chains[n];
        [(c.cut[0], c.pts[0]), (c.cut[1], c.pts[c.pts.len() - 1])].map(|(cut, p)| (!cut).then_some(p))
    };
    let long = |n: usize| chains[n].at[chains[n].at.len() - 1];
    if !now.is_empty() {
        (0..chains.len()).for_each(|n| whole(n).iter().zip([true, false]).for_each(|(p, first)| p.iter().for_each(|p| at.entry(*p).or_default().push((n, first)))));
    }
    while !now.is_empty() {
        for (n, (a, b)) in now {
            let mut mark = |n: usize, from: u32, to: u32| {
                let at = &chains[n].at;
                (0..at.len() - 1).filter(|&i| at[i + 1] >= from && at[i] <= to).for_each(|i| led[n][i] = true);
            };
            let (from, to) = (chains[n].at[a], chains[n].at[b]);
            mark(n, from.saturating_sub(LEAD), to + LEAD);
            // (what is left of it past the road's own end)
            for (p, far) in whole(n).into_iter().zip([from, long(n) - to]) {
                for (o, first, left) in onward(p, LEAD.saturating_sub(far), &at, |n| (long(n), whole(n))) {
                    if first { mark(o, 0, left) } else { mark(o, long(o).saturating_sub(left), u32::MAX) }
                }
            }
        }
        spans = left;
        (now, left) = spans.into_iter().partition(|(n, s)| led[*n][s.0..s.1].contains(&true));
    }
    led
}

/// The roads of some bricks, by their numbers.
fn chains<'a>(maps: &Maps<'a>) -> Vec<Chain<'a>> {
    let mut parts: Vec<(&Brick, &m7_osm_format::Road)> = maps.iter().flat_map(|m| m.1.roads.iter().map(move |r| (m.1, r))).filter(|r| r.1.pts.len() >= 2 && r.1.count >= 2).collect();
    parts.sort_by_key(|(_, r)| (r.key, r.first, r.start));
    let mut out: Vec<Chain> = Vec::new();
    // (the number the next of the last road's own points has)
    let mut next = 0;
    for (map, r) in parts {
        let goes_on = out.last().is_some_and(|c| c.key == r.key && c.cut[1] && r.cut[0] && next == r.first && c.pts.last() == r.pts.first());
        // (a part begins at its first own point's place, or at its cut's if it has none)
        let mut at = if r.cut[0] && r.own() > 0 { r.start.saturating_sub(step(r.pts[0], r.pts[1])) } else { r.start };
        let ats: Vec<u32> = (0..r.pts.len())
            .map(|i| {
                at = match i {
                    0 => at,
                    1 if r.cut[0] && r.own() > 0 => r.start,
                    _ => at + step(r.pts[i - 1], r.pts[i]),
                };
                at
            })
            .collect();
        if goes_on {
            let c = out.last_mut().unwrap();
            c.pts.pop();
            c.at.pop();
        } else {
            out.push(Chain { key: r.key, length: r.length, cut: r.cut, pts: Vec::new(), at: Vec::new(), ways: Vec::new() });
        }
        let c = out.last_mut().unwrap();
        // (where this part's first own point comes to stand)
        let own = c.pts.len() + usize::from(r.cut[0] && !goes_on);
        let skip = usize::from(goes_on);
        c.pts.extend(&r.pts[skip..]);
        c.at.extend(&ats[skip..]);
        c.cut[1] = r.cut[1];
        for s in &r.ways {
            if c.ways.last().is_none_or(|w| w.1.from < s.from) {
                let n = if s.from < r.first { 0 } else { own + (s.from - r.first) as usize };
                c.ways.push((n, Stretch { from: s.from, id: s.id, kind: s.kind, tags: &s.tags, name: map.text(&s.tags, key::NAME) }));
            }
        }
        next = r.first + r.own() as u32;
    }
    out.retain(|c| c.pts.len() >= 2);
    out
}

/// Where bridges and tunnels near a brick go on into others that are not at hand: the places of
/// the cuts.
pub fn open_ends(maps: &Maps, near: &Near) -> Vec<P2> {
    let chains = chains(maps);
    let led = led_of(&chains, near);
    let ends = |(c, led): (&Chain, Vec<bool>)| {
        [(c.cut[0] && led[0], 0), (c.cut[1] && led[led.len() - 1], led.len())].into_iter().filter(|e| e.0).map(|e| metres(&[c.pts[e.1]])[0]).collect::<Vec<_>>()
    };
    chains.iter().zip(led).filter(|(c, _)| c.cut != [false; 2]).flat_map(ends).collect()
}

/// The bridges and tunnels that come near a brick, with what leads up to them.
pub fn led(maps: &Maps, near: &Near) -> Vec<Vec<P2>> {
    let chains = chains(maps);
    let led = led_of(&chains, near);
    let of = |(c, led): (&Chain, Vec<bool>)| {
        let some: Vec<usize> = (0..led.len()).filter(|i| led[*i]).collect();
        some.chunk_by(|a, b| *b == a + 1).map(|r| metres(&c.pts[r[0]..=r[r.len() - 1] + 1])).collect::<Vec<_>>()
    };
    chains.iter().zip(led).flat_map(of).collect()
}

/// A run of a road's points.
struct Run<'a> {
    key: u32,
    length: u32,
    /// Whether it begins and ends where the whole road does.
    whole: [bool; 2],
    pts: Vec<[i32; 2]>,
    at: Vec<u32>,
    ways: Vec<(usize, Stretch<'a>)>,
}

/// The roads in box `b`, and the bridges and tunnels `near` a brick from end to end.
fn runs<'a>(maps: &Maps<'a>, b: [f64; 4], near: &Near) -> Vec<Run<'a>> {
    let mut out = Vec::new();
    let chains = chains(maps);
    let led = led_of(&chains, near);
    for (c, led) in chains.into_iter().zip(led) {
        let some: Vec<usize> = (0..led.len()).filter(|&i| led[i] || meet(bounds(&metres(&c.pts[i..i + 2])), b)).collect();
        for r in some.chunk_by(|a, b| *b == a + 1) {
            let (from, to) = (r[0], r[r.len() - 1] + 1);
            let a = c.ways.partition_point(|w| w.0 <= from).max(1) - 1;
            let ways = c.ways[a..].iter().take_while(|w| w.0 < to).map(|(n, s)| (n.max(&from) - from, s.clone())).collect();
            out.push(Run { key: c.key, length: c.length, whole: [from == 0 && !c.cut[0], to + 1 == c.pts.len() && !c.cut[1]], pts: c.pts[from..=to].to_vec(), at: c.at[from..=to].to_vec(), ways });
        }
    }
    out
}

pub fn meet(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[1] && a[1] >= b[0] && a[2] <= b[3] && a[3] >= b[2]
}

/// Things with a box, found by place.
pub struct Boxes {
    side: f64,
    squares: HashMap<(i32, i32), Vec<u32>>,
}

impl Boxes {
    pub fn new(side: f64) -> Boxes {
        Boxes { side, squares: HashMap::new() }
    }

    fn over(&self, b: [f64; 4]) -> impl Iterator<Item = (i32, i32)> + use<> {
        let of = |v: f64| (v / self.side).floor() as i32;
        let (x, z) = (of(b[0])..=of(b[1]), of(b[2])..=of(b[3]));
        z.flat_map(move |k| x.clone().map(move |i| (i, k)))
    }

    pub fn add(&mut self, n: usize, b: [f64; 4]) {
        for q in self.over(b) {
            self.squares.entry(q).or_default().push(n as u32);
        }
    }

    /// The numbers of those whose squares a box touches, each once.
    pub fn find(&self, b: [f64; 4]) -> Vec<usize> {
        let mut out: Vec<usize> = self.over(b).filter_map(|q| self.squares.get(&q)).flatten().map(|n| *n as usize).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// The houses' outlines and where they are.
pub struct Outlines {
    pub rings: Vec<Vec<P2>>,
    pub near: Boxes,
}

impl Outlines {
    pub fn new(maps: &Maps, b: [f64; 4]) -> Outlines {
        let mut out = Outlines { rings: Vec::new(), near: Boxes::new(16.0) };
        for h in maps.iter().flat_map(|m| &m.1.houses) {
            let ring = metres(&h.pts);
            let at = bounds(&ring);
            if meet(at, b) {
                out.near.add(out.rings.len(), at);
                out.rings.push(ring);
            }
        }
        out
    }
}

/// The mean over a bell of width `sigma` points, of what `of` makes of a point's own value and
/// another's; past its ends the row is taken to go on as its mirror image through the end
/// point.
fn mean(v: &[f64], sigma: f64, of: impl Fn(f64, f64) -> f64) -> Vec<f64> {
    let r = (3.0 * sigma).ceil() as i64;
    let bell: Vec<f64> = (-r..=r).map(|i| 1.0 / (1.0 + (i as f64 / sigma) * (i as f64 / sigma)).powi(4)).collect();
    let sum: f64 = bell.iter().sum();
    let last = v.len() as i64 - 1;
    let at = |i: i64| match i {
        i if i < 0 => 2.0 * v[0] - v[(-i).min(last) as usize],
        i if i > last => 2.0 * v[last as usize] - v[(2 * last - i).max(0) as usize],
        i => v[i as usize],
    };
    (0..=last).map(|i| bell.iter().zip(-r..=r).map(|(b, j)| b * of(v[i as usize], at(i + j))).sum::<f64>() / sum).collect()
}

/// A row smoothed: a straight one stays as it is, and the ends stay where they are.
fn smooth(v: &[f64], sigma: f64) -> Vec<f64> {
    mean(v, sigma, |_, other| other)
}

/// Widths smoothed: what is averaged is how far the others are from each, which is nothing where
/// all are alike, so a road of one width keeps it to the last bit: the mean of 5 m itself is
/// 4.999999999999998, and a rule that asks for 5 m turns that down.
fn smooth_widths(v: &[f64], sigma: f64) -> Vec<f64> {
    mean(v, sigma, |own, other| other - own).iter().zip(v).map(|(d, own)| own + d).collect()
}

/// A line smoothed so that a curve keeps its radius: what the bell takes off is worked out by
/// smoothing again and put back.
fn smooth_line(pts: &[P2], sigma: f64) -> Vec<P2> {
    let one = |k: usize| {
        let v: Vec<f64> = pts.iter().map(|p| p[k]).collect();
        let g = smooth(&v, sigma);
        let gg = smooth(&g, sigma);
        g.into_iter().zip(gg).map(|(a, b)| 2.0 * a - b).collect::<Vec<f64>>()
    };
    one(0).into_iter().zip(one(1)).map(|(x, z)| [x, z]).collect()
}

fn normals(pts: &[P2]) -> Vec<P2> {
    (0..pts.len())
        .map(|i| {
            let (a, b) = (pts[i.saturating_sub(1)], pts[(i + 1).min(pts.len() - 1)]);
            let l = dist(a, b).max(1e-12);
            [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
        })
        .collect()
}

/// How far a street may go to each side of its line before it meets a house [m], up to `reach`.
fn free(pts: &[P2], normals: &[P2], houses: &Outlines, reach: f64) -> [Vec<f64>; 2] {
    let mut out = [vec![reach; pts.len()], vec![reach; pts.len()]];
    for i in 0..pts.len() {
        let (p, n) = (pts[i], normals[i]);
        for h in houses.near.find(grow([p[0], p[0], p[1], p[1]], reach)) {
            let ring = &houses.rings[h];
            for k in 0..ring.len() {
                let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
                // (where the wall crosses the line's normal, in metres along and across)
                let of = |q: P2| [(q[0] - p[0]) * n[0] + (q[1] - p[1]) * n[1], (q[0] - p[0]) * n[1] - (q[1] - p[1]) * n[0]];
                let (u, v) = (of(a), of(b));
                // (a wall that passes within half a metre along counts: corners are met)
                if u[1].max(v[1]) < -0.5 || u[1].min(v[1]) > 0.5 {
                    continue;
                }
                let at = |s: f64| if (v[1] - u[1]).abs() < 1e-9 { u[0] } else { u[0] + (v[0] - u[0]) * ((s - u[1]) / (v[1] - u[1])).clamp(0.0, 1.0) };
                for d in [at(-0.5), at(0.0), at(0.5)] {
                    let side = usize::from(d >= 0.0);
                    out[side][i] = out[side][i].min(d.abs());
                }
            }
        }
    }
    out
}

fn lowest(v: &[f64], half: usize) -> Vec<f64> {
    (0..v.len()).map(|i| v[i.saturating_sub(half)..(i + half + 1).min(v.len())].iter().copied().fold(f64::MAX, f64::min)).collect()
}

/// Half the way a road between towns takes to move over by [`ASIDE`], the most it moves for a house [points, 1 m
/// apart]: the square root of radius times move. The radius is 96 m, the least at 50 km/h, the limit in towns, on a level road:
/// V^2 / (127 f), with 0.205 of side friction (the Italian design rules for roads, D.M. 6792 of 2001, 5.2.4: 0.21 at 40 km/h
/// and 0.20 at 60 in towns).
const EASE: usize = 12;

/// From 0 to 1 in two arcs of one radius.
fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 2.0 * t * t } else { 1.0 - 2.0 * (1.0 - t) * (1.0 - t) }
}

/// The moves `push` to the side, begun so far before their place and ended so far after it that the line gets there in arcs of
/// the radius `EASE` is made of: each is carried on for that length, as far as the `room` on the side it goes to
/// lasts, and two running means of the same length make the arcs.
fn eased(push: &[f64], room: &[Vec<f64>; 2]) -> Vec<f64> {
    let side = |k: usize| {
        let own: Vec<f64> = push.iter().map(|p| (if k == 1 { *p } else { -*p }).max(0.0)).collect();
        let far = lowest(&own.iter().map(|v| -v).collect::<Vec<_>>(), EASE);
        (0..own.len()).map(|i| (-far[i]).min(room[k][i].max(own[i]))).collect::<Vec<_>>()
    };
    let (left, right) = (side(0), side(1));
    let mut v: Vec<f64> = right.iter().zip(&left).map(|(r, l)| r - l).collect();
    for _ in 0..2 {
        let last = v.len() - 1;
        v = (0..=last).map(|i| (0..=EASE).map(|k| v[(i + k).saturating_sub(EASE / 2).min(last)]).sum::<f64>() / (EASE + 1) as f64).collect();
    }
    v
}

/// Runs of zeros (`gaps`) or of anything else shorter than `least` that are not at the row's
/// ends take the lower of the values round them, or zero.
fn fill(v: &mut [f64], least: usize, gaps: bool) {
    let mut i = 0;
    while i < v.len() {
        let zero = v[i] == 0.0;
        let end = (i..v.len()).find(|k| (v[*k] == 0.0) != zero).unwrap_or(v.len());
        if zero == gaps && end - i < least {
            let to = if gaps && i > 0 && end < v.len() { v[i - 1].min(v[end]) } else { 0.0 };
            v[i..end].fill(to);
        }
        i = end;
    }
}

/// Whether traffic goes one way only (a motorway and a roundabout say so by what they are).
fn oneway(s: &Stretch) -> bool {
    s.tags.get(key::ONEWAY).unwrap_or(i32::from(s.kind == way::MOTORWAY || s.tags.get(key::ROUNDABOUT).is_some())) != 0
}

fn lanes(s: &Stretch) -> Option<f64> {
    s.tags.get(key::LANES).filter(|n| (1..=8).contains(n)).map(f64::from)
}

/// Its paved width [m]: as the map says, or by its class and lanes. The widths by class are
/// estimates after the Italian road norm's lanes (3.75 m on motorways, 3.5 m on main roads,
/// 2.75 to 3.25 m on local ones), with the hard shoulders of a motorway.
fn width(s: &Stretch, class: Class) -> f64 {
    if let Some(v) = s.tags.get(key::WIDTH).map(|v| v as f64 * 0.01).filter(|v| (1.5..=40.0).contains(v)) {
        return v;
    }
    let (one, lanes) = (oneway(s), lanes(s));
    match class {
        Class::Motorway => lanes.unwrap_or(2.0) * 3.75 + 3.2,
        Class::Main => lanes.map_or(if one { 4.5 } else { 7.0 }, |n| (n * 3.5).max(4.5)),
        Class::Road => lanes.map_or(if one { 4.0 } else { 6.0 }, |n| (n * 3.0).max(4.0)),
        Class::Link => lanes.map_or(if one { 5.0 } else { 7.0 }, |n| (n * 3.5).max(5.0)),
        Class::Street if one || matches!(s.kind, way::SERVICE | way::PEDESTRIAN) => lanes.map_or(3.5, |n| n * 3.0).max(3.0),
        Class::Street => lanes.map_or(5.0, |n| (n * 2.75).max(3.0)),
    }
}

/// What a surface of the map is to the car and the eye (`surf::*`). `on_foot`: an old town's
/// closed streets are stone nearly everywhere.
pub fn paving(said: Option<i32>, on_foot: bool) -> u8 {
    match said {
        Some(surface::SETT | surface::COBBLES | surface::SLABS | surface::PEBBLES) => surf::STONE,
        Some(surface::GRAVEL | surface::COMPACTED | surface::UNPAVED | surface::DIRT | surface::SAND) => surf::GRAVEL,
        None if on_foot => surf::STONE,
        _ => surf::ASPHALT,
    }
}

/// The roads in box `b` (the bridges and tunnels `near` a brick from end to end), and where they
/// meet.
pub fn roads(maps: &Maps, b: [f64; 4], near: &Near, houses: &Outlines) -> (Vec<Laid>, Vec<Meeting>) {
    let mut runs = runs(maps, b, near);
    // The map's points two roads share.
    let shared = |runs: &[Run]| {
        let mut at: HashMap<[i32; 2], Vec<(usize, usize)>> = HashMap::new();
        for (n, r) in runs.iter().enumerate() {
            r.pts.iter().enumerate().for_each(|(i, p)| at.entry(*p).or_default().push((n, i)));
        }
        at.retain(|_, v| v.iter().any(|a| runs[a.0].key != runs[v[0].0].key));
        at
    };
    let at = shared(&runs);
    let keep: Vec<bool> = runs
        .iter()
        .map(|r| {
            let long = r.length as f64 * 0.001;
            long >= STUB || r.whole != [true; 2] || long > 2.0 && [&r.pts[0], &r.pts[r.pts.len() - 1]].iter().all(|p| at.contains_key(*p))
        })
        .collect();
    let mut kept = keep.iter();
    runs.retain(|_| *kept.next().unwrap());
    let at = shared(&runs);
    let mut out: Vec<Laid> = runs.iter().map(|r| laid(r, [0, r.pts.len() - 1].map(|i| at.contains_key(&r.pts[i])), houses, &runs)).collect();
    let mut at: Vec<([i32; 2], Vec<(usize, usize)>)> = at.into_iter().collect();
    at.sort();
    let meetings = at.into_iter().map(|(p, who)| Meeting {
        at: metres(&[p])[0],
        roads: who.iter().map(|&(n, i)| (n, ((runs[n].at[i] as f64 * 0.001 / out[n].ds).round() as usize).clamp(out[n].first, out[n].first + out[n].pts.len() - 1) - out[n].first)).collect(),
    });
    let meetings: Vec<Meeting> = meetings.collect();
    meetings.iter().for_each(|m| reach(&mut out, m));
    (out, meetings)
}

/// Where a road went over to one side, those that end on it in the map go on as far as its paving.
fn reach(roads: &mut [Laid], at: &Meeting) {
    for &(n, i) in &at.roads {
        let r = &roads[n];
        let last = r.pts.len() - 1;
        if !(i == 0 && r.ends()[0] || i == last && r.ends()[1]) {
            continue;
        }
        let end = r.pts[i];
        // (how far it is outside the paving of each, and which way that is)
        let lacks = at.roads.iter().filter(|o| o.0 != n).map(|&(o, k)| {
            let o = &roads[o];
            // (the point beside the end: a road moves straight to the side)
            let (p, a) = (o.pts[k], o.normals[k]);
            let off = (end[0] - p[0]) * a[0] + (end[1] - p[1]) * a[1];
            let lack = (off.abs() - o.half[usize::from(off >= 0.0)][k]).max(0.0);
            (lack, a.map(|v| -v * lack * off.signum()))
        });
        // (on the paving of one of them it has arrived)
        let Some((lack, by)) = lacks.min_by(|a, b| a.0.total_cmp(&b.0)) else { continue };
        if lack > 0.0 {
            let r = &mut roads[n];
            for k in 0..=last {
                let hold = 1.0 - (k.abs_diff(i) as f64 / 6.0).min(1.0);
                r.pts[k] = [0, 1].map(|d| r.pts[k][d] + by[d] * hold);
            }
            r.normals = normals(&r.pts);
        }
    }
}

/// At which of its points a road, `half` wide on either side with its verge, has another beside it that is no street
/// and goes along with it or against it: so near that the two would meet if each went over to the other's side.
fn beside(r: &Run, all: &[Run], pts: &[P2], half: f64) -> Vec<bool> {
    let b = bounds(pts);
    let mut lines = Vec::new();
    for o in all.iter().filter(|o| o.key != r.key) {
        let class = Class::of(o.ways[0].1.kind);
        if class == Class::Street {
            continue;
        }
        let wide = o.ways.iter().map(|w| width(&w.1, class)).fold(0.0, f64::max);
        let reach = half + 0.5 * wide + VERGE_ROAD + 2.0 * ASIDE;
        lines.extend(metres(&o.pts).windows(2).filter(|w| meet(bounds(*w), grow(b, reach))).map(|w| (w[0], w[1], reach)));
    }
    let way = |a: P2, b: P2| [0, 1].map(|k| (b[k] - a[k]) / dist(a, b).max(1e-9));
    let dot = |a: P2, b: P2| a[0] * b[0] + a[1] * b[1];
    let one = |i: usize| {
        let along = way(pts[i.max(1) - 1], pts[(i + 1).min(pts.len() - 1)]);
        lines.iter().any(|&(a, b, reach)| {
            let d = way(a, b);
            let on = dot([0, 1].map(|k| pts[i][k] - a[k]), d).clamp(0.0, dist(a, b));
            let v = [0, 1].map(|k| a[k] + on * d[k] - pts[i][k]);
            // (beside it, not the road that goes on where it ends)
            v[0].hypot(v[1]) < reach && dot(along, d).abs() > 0.5f64.sqrt() && dot(v, along).abs() < 0.5f64.sqrt() * v[0].hypot(v[1])
        })
    };
    (0..pts.len()).map(one).collect()
}

fn laid(r: &Run, shared: [bool; 2], houses: &Outlines, all: &[Run]) -> Laid {
    let class = Class::of(r.ways[0].1.kind);
    let street = class == Class::Street;
    let long = r.length as f64 * 0.001;
    let last = (long.round() as usize).max(2);
    let ds = long / last as f64;
    let along: Vec<f64> = r.at.iter().map(|v| *v as f64 * 0.001).collect();
    let ends = r.whole;
    let first = if ends[0] { 0 } else { (along[0] / ds).ceil() as usize };
    let to = if ends[1] { last } else { ((along[along.len() - 1] / ds).floor() as usize).clamp(first + 1, last) };
    let raw = metres(&r.pts);
    let mut k = 0;
    let line: Vec<P2> = (first..=to)
        .map(|i| {
            let s = i as f64 * ds;
            while k + 2 < raw.len() && along[k + 1] < s {
                k += 1;
            }
            let t = ((s - along[k]) / (along[k + 1] - along[k]).max(1e-9)).clamp(0.0, 1.0);
            [0, 1].map(|d| raw[k][d] + t * (raw[k + 1][d] - raw[k][d]))
        })
        .collect();
    let n = line.len();
    let most = last as f64 / 6.0;
    // (drawn by hand in the map, corner by corner: a road between towns is smoothed more than a
    // street, whose corners are real)
    let mut pts = smooth_line(&line, if street { 2.5f64 } else { 7.0 }.min(most));
    let mapped = pts.clone();
    let mut across = normals(&pts);
    // What the map says at each point.
    let begins: Vec<f64> = r.ways.iter().map(|w| along[w.0]).collect();
    let of = |i: usize| begins.partition_point(|b| *b < (first + i) as f64 * ds).max(1) - 1;
    let of: Vec<usize> = (0..n).map(of).collect();
    let wide: Vec<f64> = r.ways.iter().map(|w| width(&w.1, class)).collect();
    let wide = smooth_widths(&of.iter().map(|w| wide[*w]).collect::<Vec<_>>(), 4.0f64.min(most));
    let verge = if street { VERGE_STREET } else { VERGE_ROAD };
    let room = WALK[2] + 12.0;
    // (the houses over a tunnel stand on the hill)
    let clear = |pts: &[P2], across: &[P2]| {
        let mut open = free(pts, across, houses, room);
        for i in (0..n).filter(|i| r.ways[of[*i]].1.tags.get(key::OVER) == Some(over::TUNNEL)) {
            open.iter_mut().for_each(|o| o[i] = room);
        }
        open
    };
    let mut open = clear(&pts, &across);
    if class != Class::Motorway {
        // Between houses the line moves to the middle of what they leave, where the map's
        // line lies too near one of them.
        let push: Vec<f64> = (0..n)
            .map(|i| {
                let (l, r) = (open[0][i] - HOUSE_GAP - verge, open[1][i] - HOUSE_GAP - verge);
                let need = 0.5 * wide[i];
                match () {
                    _ if l >= need && r >= need => 0.0,
                    _ if l + r >= 2.0 * need => if l < need { need - l } else { r - need },
                    _ => 0.5 * (r - l),
                }
                .clamp(-ASIDE, ASIDE)
            })
            .collect();
        let push = if street {
            smooth(&push, 3.0f64.min(most))
        } else {
            // (a carriageway stays where the map has it, with the other, or a slip road, beside it)
            let moves = push.iter().any(|p| *p != 0.0) && r.ways.iter().any(|w| oneway(&w.1));
            let beside = if moves { beside(r, all, &pts, 0.5 * wide.iter().fold(0.0, |a: f64, w| a.max(*w)) + verge) } else { vec![false; n] };
            let held: Vec<bool> = of.iter().zip(&beside).map(|(w, b)| *b && oneway(&r.ways[*w].1)).collect();
            let push: Vec<f64> = push.iter().zip(&held).map(|(p, h)| if *h { 0.0 } else { *p }).collect();
            let left = |o: &Vec<f64>| (0..n).map(|i| if held[i] { 0.0 } else { o[i] - HOUSE_GAP - verge - 0.5 * wide[i] }).collect();
            eased(&push, &open.each_ref().map(left))
        };
        for i in 0..n {
            // (its ends stay on the road they meet)
            let end = (first + i).min(last - first - i) as f64;
            let hold = if street { (end / 6.0).min(1.0) } else { ease(end / (2 * EASE) as f64) };
            pts[i] = [0, 1].map(|k| pts[i][k] + across[i][k] * push[i] * hold);
        }
        across = normals(&pts);
        open = clear(&pts, &across);
    }
    let open = open.map(|o| lowest(&o, 1));
    let half: [Vec<f64>; 2] = std::array::from_fn(|k| {
        let v: Vec<f64> = (0..n).map(|i| (0.5 * wide[i]).min(open[k][i] - HOUSE_GAP - verge).max(NARROWEST)).collect();
        let s = smooth_widths(&v, 2.0f64.min(most));
        s.into_iter().zip(&v).map(|(a, b)| a.min(*b + 0.1).max(NARROWEST)).collect()
    });
    let walk: [Vec<f64>; 2] = std::array::from_fn(|k| {
        let mut v: Vec<f64> = (0..n)
            .map(|i| {
                let left = open[k][i] - HOUSE_GAP - half[k][i];
                if street && left >= WALK[0] && left <= WALK[2] { left.min(WALK[1]) } else { 0.0 }
            })
            .collect();
        // (a gap of a few metres between two houses does not end it; a few metres alone are none)
        fill(&mut v, 6, true);
        fill(&mut v, 8, false);
        v
    });
    let mut spans: Vec<Span> = Vec::new();
    let mut off_ground = vec![false; n];
    for (w, (_, s)) in r.ways.iter().enumerate() {
        let tunnel = match s.tags.get(key::OVER) {
            Some(over::BRIDGE) => false,
            Some(over::TUNNEL) => true,
            _ => continue,
        };
        let at = |v: f64| ((v / ds).round() as usize).clamp(first, to);
        let (from, to) = (at(begins[w]), begins.get(w + 1).map_or(to, |b| at(*b)));
        match spans.last_mut() {
            Some(l) if l.tunnel == tunnel && l.to == from => l.to = to,
            _ if to > from => spans.push(Span { tunnel, from, to, name: s.name.into() }),
            _ => {}
        }
        off_ground[from - first..=to - first].fill(true);
    }
    let len = |w: usize| begins.get(w + 1).copied().unwrap_or(along[along.len() - 1]) - begins[w];
    let long = &r.ways[(0..r.ways.len()).max_by(|a, b| len(*a).total_cmp(&len(*b))).unwrap()].1;
    let mut ways: Vec<u64> = r.ways.iter().map(|w| w.1.id).collect();
    ways.dedup();
    let ones: Vec<bool> = r.ways.iter().map(|w| oneway(&w.1)).collect();
    // (a street has no lines unless the map says its lanes are marked)
    let edged: Vec<bool> = r.ways.iter().map(|w| w.1.tags.get(key::PAINTED).map_or(!street, |v| v == 1)).collect();
    Laid {
        key: r.key,
        class,
        name: long.name.into(),
        ways,
        lanes: lanes(long).unwrap_or(if oneway(long) { 1.0 } else { 2.0 }) as u8,
        wide: long.kind == way::UNCLASSIFIED && long.tags.get(key::WIDTH).is_some_and(|w| w >= 850),
        oneway: oneway(long),
        marked: long.tags.is(key::PAINTED, 1),
        first,
        last,
        ds,
        meets: [0, 1].map(|k| ends[k] && shared[k]),
        verge,
        surface: of.iter().map(|w| &r.ways[*w].1).map(|w| paving(w.tags.get(key::SURFACE), w.kind == way::PEDESTRIAN)).collect(),
        edged: of.iter().map(|w| edged[*w]).collect(),
        centred: of.iter().map(|w| edged[*w] && !ones[*w] && lanes(&r.ways[*w].1).unwrap_or(2.0) >= 2.0).collect(),
        limit: of.iter().map(|w| r.ways[*w].1.tags.get(key::SPEED).map_or(0, |v| v.clamp(0, 255) as u8)).collect(),
        pts,
        mapped,
        normals: across,
        half,
        walk,
        off_ground,
        spans,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bells a road's widths are smoothed with, the shortest road's among them.
    const BELLS: [f64; 4] = [1.0 / 3.0, 1.0, 2.0, 4.0];

    #[test]
    fn a_road_of_one_width_keeps_it_to_the_last_bit() {
        for w in (100..1500).map(|w| w as f64 * 0.01) {
            for sigma in BELLS {
                for n in [2, 3, 7, 40] {
                    assert!(smooth_widths(&vec![w; n], sigma).iter().all(|s| *s == w), "{w} m over {n} points, bell {sigma}");
                }
            }
        }
    }

    #[test]
    fn widths_that_change_are_smoothed_as_any_row_is() {
        let row: Vec<f64> = (0..90).map(|i| [5.0, 3.5, 7.25][i / 30] + 0.2 * (i as f64 / 5.0).sin()).collect();
        for sigma in BELLS {
            let most = smooth_widths(&row, sigma).iter().zip(smooth(&row, sigma)).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            assert!(most < 1e-12, "bell {sigma}: {most} m");
        }
    }
}
