//! The roads that are driven, as smooth centre lines with widths: from the map's lines, their
//! class and tags, and the outlines of the houses beside them. Nothing here knows a height.
//!
//! One rule for the whole map, by what a way is, never by where it lies: every public road
//! and street is driven ([`class_of`]), a street of the old towns closed to cars too.

use crate::line::{self, dist, Near, P2};
use crate::map::{Feature, Point};
use m7_osm_format::{class, over, surface, Road, Span};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A road's verge [m]: gravel along a road between towns, and a strip beside a street (both
/// chosen; no tag says it).
const VERGE_ROAD: f64 = 1.0;
const VERGE_STREET: f64 = 0.25;
/// A street stops this far short of a house [m].
const HOUSE_GAP: f64 = 0.1;
/// The narrowest half of a street that a house leaves [m]: a small car's own width and a hand.
const NARROWEST: f64 = 1.1;
/// The strip between a street and the houses is a raised pavement when there is this much of
/// it, up to its widest; houses farther than the last leave the street open [m] (chosen after
/// the pavements of small towns).
const WALK: [f64; 3] = [0.9, 1.8, 4.0];
/// A street's end piece shorter than this that leads nowhere is left out [m].
const STUB: f64 = 10.0;

/// The class of a way that is driven; None: not a road, or not a public one.
pub fn class_of(w: &Feature) -> Option<u8> {
    w.way()?;
    let c = match w.tag("highway")? {
        "motorway" => class::MOTORWAY,
        "trunk" | "primary" => class::MAIN,
        "secondary" | "tertiary" => class::ROAD,
        "motorway_link" | "trunk_link" | "primary_link" | "secondary_link" | "tertiary_link" => class::LINK,
        "unclassified" | "residential" | "living_street" | "road" => class::STREET,
        "service" if !w.is("service", &["driveway", "emergency_access"]) => class::STREET,
        // (a street of an old town: narrow, closed to cars today, and what there is to drive there)
        "pedestrian" => class::STREET,
        _ => return None,
    };
    // What is open on foot is public, though cars are kept out. (A passage through a house: no
    // opening is drawn in the house.)
    let on_foot = w.is("foot", &["yes", "designated", "permissive"]) || w.is("highway", &["pedestrian"]);
    let private = w.is("access", &["private"]) || w.is("motor_vehicle", &["private"]) || w.is("access", &["no"]) && !on_foot;
    let path = w.is("highway", &["service"]) && w.is("motor_vehicle", &["no"]);
    (w.tag("area").is_none() && !private && !path && !w.is("tunnel", &["building_passage"])).then_some(c)
}

/// 1: one way along its points, -1: against them, 0: both ways.
fn oneway_of(w: &Feature) -> i8 {
    match w.tag("oneway") {
        Some("yes" | "true" | "1") => 1,
        Some("-1" | "reverse") => -1,
        Some(_) => 0,
        None if w.is("highway", &["motorway"]) || w.is("junction", &["roundabout", "circular"]) => 1,
        None => 0,
    }
}

/// A way's paved width [m]: as tagged, or by its class and lanes. The widths by class are
/// estimates after the Italian road norm's lanes (3.75 m on motorways, 3.5 m on main roads,
/// 2.75 to 3.25 m on local ones), with the hard shoulders of a motorway.
fn width_of(w: &Feature, class: u8) -> f64 {
    if let Some(v) = w.number("width").filter(|v| (1.5..=40.0).contains(v)) {
        return v;
    }
    let one = oneway_of(w) != 0;
    let lanes = w.number("lanes").filter(|n| (1.0..=8.0).contains(n));
    match class {
        class::MOTORWAY => lanes.unwrap_or(2.0) * 3.75 + 3.2,
        class::MAIN => lanes.map_or(if one { 4.5 } else { 7.0 }, |n| (n * 3.5).max(4.5)),
        class::ROAD => lanes.map_or(if one { 4.0 } else { 6.0 }, |n| (n * 3.0).max(4.0)),
        class::LINK => lanes.map_or(if one { 5.0 } else { 7.0 }, |n| (n * 3.5).max(5.0)),
        _ if w.is("highway", &["service", "pedestrian"]) || one => lanes.map_or(3.5, |n| n * 3.0).max(3.0),
        _ => lanes.map_or(5.0, |n| (n * 2.75).max(3.0)),
    }
}

fn surface_of(w: &Feature) -> u8 {
    match w.tag("surface") {
        Some("sett" | "paving_stones" | "cobblestone" | "unhewn_cobblestone" | "pebblestone") => surface::STONE,
        Some("gravel" | "fine_gravel" | "compacted" | "unpaved" | "dirt" | "ground" | "earth" | "sand") => surface::GRAVEL,
        // (an old town's closed streets are stone nearly everywhere)
        None if w.is("highway", &["pedestrian"]) => surface::STONE,
        _ => surface::ASPHALT,
    }
}

/// One-way streets whose only way in is a passage through a house, which is not driven: left
/// out with it, for their one way in would be against their direction.
fn shut_in(ways: &[Feature]) -> BTreeSet<u64> {
    let mut at: HashMap<Point, Vec<usize>> = HashMap::new();
    for (n, w) in ways.iter().enumerate().filter(|w| w.1.has("highway") && w.1.way().is_some()) {
        for p in w.exact().iter().collect::<BTreeSet<_>>() {
            at.entry(*p).or_default().push(n);
        }
    }
    let mut out = BTreeSet::new();
    loop {
        let was = out.len();
        for w in ways.iter().filter(|w| class_of(w).is_some()) {
            let into = match oneway_of(w) {
                1 => w.exact()[0],
                -1 => w.exact()[w.exact().len() - 1],
                _ => continue,
            };
            let others = || at[&into].iter().map(|n| &ways[*n]).filter(|o| o.id() != w.id());
            let passage = |o: &Feature| o.is("tunnel", &["building_passage"]) || out.contains(&o.id());
            if others().any(passage) && !others().any(|o| class_of(o).is_some() && !passage(o)) {
                out.insert(w.id());
            }
        }
        if out.len() == was {
            return out;
        }
    }
}

/// A piece of a way between two points where ways meet.
struct Edge {
    way: usize,
    ends: [Point; 2],
    pts: Vec<P2>,
}

/// A road's line and what is known along it, before it is cut to bricks.
pub struct Whole {
    pub road: Road,
    pub pts: Vec<P2>,
    pub normals: Vec<P2>,
    /// Paved half widths, left and right [m].
    pub half: [Vec<f64>; 2],
    pub bbox: [f64; 4],
}

impl Whole {
    /// Whether its point `i` lies on a bridge or in a tunnel.
    pub fn off_ground(&self, i: usize) -> bool {
        self.road.spans.iter().any(|s| i >= s.from as usize && i <= s.to as usize)
    }
}

/// Where two roads or more meet, or one ends against another.
pub struct Meeting {
    pub at: P2,
    /// The roads, and the point of each that is nearest.
    pub roads: Vec<(usize, usize)>,
}

/// The driven roads of these features, and where they meet. `houses`: the outlines that limit
/// a street's width.
pub fn roads(ways: &[Feature], houses: &[Vec<P2>]) -> (Vec<Whole>, Vec<Meeting>) {
    let shut = shut_in(ways);
    let driven: Vec<(usize, u8)> = ways.iter().enumerate().filter(|w| !shut.contains(&w.1.id())).filter_map(|(n, w)| Some((n, class_of(w)?))).collect();
    let class: HashMap<usize, u8> = driven.iter().copied().collect();
    // Ways cut where they meet.
    let mut met: HashMap<Point, u32> = HashMap::new();
    for (n, _) in &driven {
        let e = ways[*n].exact();
        for (i, p) in e.iter().enumerate() {
            *met.entry(*p).or_default() += if i == 0 || i + 1 == e.len() { 2 } else { 1 };
        }
    }
    let mut edges: Vec<Edge> = Vec::new();
    for (n, _) in &driven {
        let (e, l) = (ways[*n].exact(), &ways[*n].lines[0]);
        let mut from = 0;
        for i in 1..e.len() {
            if i + 1 == e.len() || met[&e[i]] >= 2 {
                if line::length(&l[from..=i]) > 0.01 {
                    edges.push(Edge { way: *n, ends: [e[from], e[i]], pts: l[from..=i].to_vec() });
                }
                from = i;
            }
        }
    }
    let mut at: BTreeMap<Point, Vec<usize>> = BTreeMap::new();
    for (k, e) in edges.iter().enumerate() {
        at.entry(e.ends[0]).or_default().push(k);
        at.entry(e.ends[1]).or_default().push(k);
    }
    // Edges in a row are one road: where only two meet, where a way goes on, or where the
    // name does and the line runs on within 30 degrees.
    let way = |k: usize| &ways[edges[k].way];
    let goes_on = |k: usize, end: usize| -> Option<(usize, usize)> {
        let p = edges[k].ends[end];
        let here = &at[&p];
        let leaving = |k: usize, end: usize| {
            let l = &edges[k].pts;
            let (a, b) = if end == 0 { (l[0], l[1]) } else { (l[l.len() - 1], l[l.len() - 2]) };
            let d = dist(a, b);
            [(b[0] - a[0]) / d, (b[1] - a[1]) / d]
        };
        let mine = leaving(k, end);
        // (the traffic arrives by one of the two and leaves by the other)
        let flow = |k: usize, end: usize| oneway_of(way(k)) * if end == 1 { 1 } else { -1 };
        let mut best: Option<(u8, f64, usize, usize)> = None;
        for &o in here {
            for other in 0..2 {
                if (o, other) == (k, end) || o == k || edges[o].ends[other] != p {
                    continue;
                }
                if class[&edges[o].way] != class[&edges[k].way] || flow(k, end) != -flow(o, other) {
                    continue;
                }
                let d = leaving(o, other);
                let on = -(mine[0] * d[0] + mine[1] * d[1]);
                let name = way(k).tag("name").is_some() && way(k).tag("name") == way(o).tag("name");
                let rank = match () {
                    _ if edges[o].way == edges[k].way => 3,
                    _ if here.len() == 2 => 2,
                    _ if on > 0.866 && name => 1,
                    _ => continue,
                };
                if best.is_none_or(|b| (rank, on) > (b.0, b.1)) {
                    best = Some((rank, on, o, other));
                }
            }
        }
        best.map(|b| (b.2, b.3))
    };
    let mut used = vec![false; edges.len()];
    let mut chains: Vec<Vec<(usize, bool)>> = Vec::new();
    for k in 0..edges.len() {
        if std::mem::replace(&mut used[k], true) {
            continue;
        }
        // (edge, whether it is walked from its first end)
        let mut chain = std::collections::VecDeque::from([(k, true)]);
        for front in [false, true] {
            loop {
                let (e, forward) = if front { chain[0] } else { chain[chain.len() - 1] };
                let end = usize::from(forward != front);
                // (both must choose each other, so the order of the edges has no say)
                let Some((o, other)) = goes_on(e, end).filter(|(o, other)| !used[*o] && goes_on(*o, *other) == Some((e, end))) else { break };
                used[o] = true;
                if front {
                    chain.push_front((o, other == 1));
                } else {
                    chain.push_back((o, other == 0));
                }
            }
        }
        let mut chain: Vec<(usize, bool)> = chain.into();
        // One way: along the traffic. Both ways: from the end the map numbers lower.
        let (e, f) = chain[0];
        let last = chain[chain.len() - 1];
        let ends = [edges[e].ends[usize::from(!f)], edges[last.0].ends[usize::from(last.1)]];
        let back = match oneway_of(way(e)) {
            0 => ends[1] < ends[0],
            w => (w == 1) != f,
        };
        if back {
            chain.reverse();
            chain.iter_mut().for_each(|c| c.1 = !c.1);
        }
        chains.push(chain);
    }
    let end = |c: &[(usize, bool)], last: bool| {
        let (e, f) = c[if last { c.len() - 1 } else { 0 }];
        edges[e].ends[usize::from(f == last)]
    };
    let len = |c: &[(usize, bool)]| c.iter().map(|e| line::length(&edges[e.0].pts)).sum::<f64>();
    chains.retain(|c| len(c) >= STUB || len(c) > 2.0 && [false, true].iter().all(|l| at[&end(c, *l)].len() > 1));
    // (a chain left out no longer meets anything)
    let mut touch: BTreeMap<Point, BTreeSet<usize>> = BTreeMap::new();
    for (n, c) in chains.iter().enumerate() {
        for (e, _) in c {
            for p in edges[*e].ends {
                touch.entry(p).or_default().insert(n);
            }
        }
    }
    let mut near = Near::new(32.0);
    houses.iter().enumerate().for_each(|(n, h)| near.add(n, line::box_of(h)));
    let mut out: Vec<Whole> = Vec::new();
    for c in &chains {
        let ends = [end(c, false), end(c, true)];
        let meets = ends.map(|p| touch[&p].len() > 1);
        let parts: Vec<(&Feature, f64)> = c.iter().map(|(e, _)| (way(*e), line::length(&edges[*e].pts))).collect();
        let mut raw: Vec<P2> = Vec::new();
        for (e, f) in c {
            let mut p = edges[*e].pts.clone();
            if !f {
                p.reverse();
            }
            raw.extend(&p[usize::from(!raw.is_empty())..]);
        }
        out.push(whole(&raw, &parts, class[&edges[c[0].0].way], ends, meets, houses, &near));
    }
    // Where they meet: the map's points that two roads share.
    let mut meetings = Vec::new();
    for (p, who) in touch.iter().filter(|t| t.1.len() > 1) {
        let e = &edges[at[p][0]];
        let q = if e.ends[0] == *p { e.pts[0] } else { e.pts[e.pts.len() - 1] };
        let roads = who
            .iter()
            .map(|n| {
                let l = &out[*n].pts;
                (*n, (0..l.len()).min_by(|a, b| dist(l[*a], q).total_cmp(&dist(l[*b], q))).unwrap_or(0))
            })
            .collect();
        meetings.push(Meeting { at: q, roads });
    }
    (out, meetings)
}

/// How far a street may go to each side of its line before it meets a house [m], up to `reach`.
fn free(pts: &[P2], normals: &[P2], houses: &[Vec<P2>], near: &Near, reach: f64) -> [Vec<f64>; 2] {
    let mut out = [vec![reach; pts.len()], vec![reach; pts.len()]];
    for i in 0..pts.len() {
        let (p, n) = (pts[i], normals[i]);
        for h in near.find(line::grown([p[0], p[0], p[1], p[1]], reach)) {
            let ring = &houses[h];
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

fn whole(raw: &[P2], parts: &[(&Feature, f64)], class: u8, ends: [Point; 2], meets: [bool; 2], houses: &[Vec<P2>], near: &Near) -> Whole {
    let street = class == class::STREET;
    let n = (line::length(raw).round() as usize).max(2);
    // (drawn by hand in the map, corner by corner: a road between towns is smoothed more than a
    // street, whose corners are real)
    let sigma: f64 = if street { 2.5 } else { 7.0 };
    let smooth = line::smooth_line(&line::resample(raw, n), sigma.min(n as f64 / 6.0));
    let mut pts = line::resample(&smooth, n);
    let mut normals = line::normals(&pts);
    // What the map says at each point.
    let total: f64 = parts.iter().map(|p| p.1).sum();
    let mut bounds = Vec::new();
    let mut sum = 0.0;
    for p in parts {
        sum += p.1;
        bounds.push(sum / total * n as f64);
    }
    let part = |i: usize| bounds.iter().position(|b| i as f64 <= *b).unwrap_or(parts.len() - 1);
    let width: Vec<f64> = (0..=n).map(|i| width_of(parts[part(i)].0, class)).collect();
    let width = line::smooth(&width, 4.0f64.min(n as f64 / 6.0));
    let verge = if street { VERGE_STREET } else { VERGE_ROAD };
    let room = WALK[2] + 12.0;
    let mut open = free(&pts, &normals, houses, near, room);
    if street {
        // Between houses the line moves to the middle of what they leave, where the map's
        // line lies too near one of them.
        let push: Vec<f64> = (0..=n)
            .map(|i| {
                let (l, r) = (open[0][i] - HOUSE_GAP - verge, open[1][i] - HOUSE_GAP - verge);
                let need = 0.5 * width[i];
                match () {
                    _ if l >= need && r >= need => 0.0,
                    _ if l + r >= 2.0 * need => if l < need { need - l } else { r - need },
                    _ => 0.5 * (r - l),
                }
                .clamp(-1.5, 1.5)
            })
            .collect();
        // (its ends stay on the road they meet)
        let push = line::smooth(&push, 3.0f64.min(n as f64 / 6.0));
        for i in 0..=n {
            let hold = (i.min(n - i) as f64 / 6.0).min(1.0);
            pts[i] = std::array::from_fn(|k| pts[i][k] + normals[i][k] * push[i] * hold);
        }
        normals = line::normals(&pts);
        open = free(&pts, &normals, houses, near, room);
    }
    let open = open.map(|o| lowest(&o, 1));
    let half: [Vec<f64>; 2] = std::array::from_fn(|k| {
        let v: Vec<f64> = (0..=n).map(|i| (0.5 * width[i]).min(open[k][i] - HOUSE_GAP - verge).max(NARROWEST)).collect();
        let s = line::smooth(&v, 2.0f64.min(n as f64 / 6.0));
        s.into_iter().zip(&v).map(|(a, b)| a.min(*b + 0.1).max(NARROWEST)).collect()
    });
    let walk: [Vec<u8>; 2] = std::array::from_fn(|k| {
        let mut v: Vec<f64> = (0..=n)
            .map(|i| {
                let left = open[k][i] - HOUSE_GAP - half[k][i];
                if street && left >= WALK[0] && left <= WALK[2] { left.min(WALK[1]) } else { 0.0 }
            })
            .collect();
        // (a gap of a few metres between two houses does not end it; a few metres alone are none)
        fill(&mut v, 6, true);
        fill(&mut v, 8, false);
        v.into_iter().map(|w| (w * 100.0).round() as u8).collect()
    });
    let mut spans: Vec<Span> = Vec::new();
    for (k, (w, _)) in parts.iter().enumerate() {
        let kind = if w.has("tunnel") { over::TUNNEL } else if w.has("bridge") { over::BRIDGE } else { continue };
        let from = if k == 0 { 0 } else { bounds[k - 1].round() as u32 };
        let to = bounds[k].round() as u32;
        match spans.last_mut() {
            Some(s) if s.kind == kind && s.to == from => s.to = to,
            _ if to > from => spans.push(Span { kind, from, to, name: w.text("name") }),
            _ => {}
        }
    }
    let longest = parts.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
    let mut ways: Vec<u64> = parts.iter().map(|p| p.0.id()).collect();
    ways.dedup();
    let cm = |v: f64| (v * 100.0).round() as u16;
    let mm = |p: &P2| p.map(|v| (v * 1000.0).round() as i32);
    let walks: Vec<f64> = (0..=n).flat_map(|i| [half[0][i] + verge.max(walk[0][i] as f64 / 100.0), half[1][i] + verge.max(walk[1][i] as f64 / 100.0)]).collect();
    let bbox = line::box_of(&pts);
    let pts_mm: Vec<[i32; 2]> = pts.iter().map(mm).collect();
    let mut key = Vec::new();
    ways.iter().for_each(|w| key.extend(w.to_le_bytes()));
    ends.iter().for_each(|p| key.extend([p.lat.to_le_bytes(), p.lon.to_le_bytes()].concat()));
    let key = m7_cells::object::fnv1a(&key);
    let road = Road {
        key: (key ^ key >> 32) as u32,
        class,
        name: longest.text("name"),
        ways,
        lanes: longest.number("lanes").map_or(if oneway_of(longest) != 0 { 1 } else { 2 }, |v| v.clamp(1.0, 8.0) as u8),
        oneway: oneway_of(parts[0].0) != 0,
        first: 0,
        count: n as u32 + 1,
        length: (line::length(&pts) * 1000.0).round() as u32,
        widest: cm(walks.iter().copied().fold(0.0, f64::max)),
        meets,
        // (a street has no lines unless the map says its lanes are marked)
        marked: !street || longest.is("lane_markings", &["yes"]),
        verge: cm(verge),
        pts: pts_mm,
        left: half[0].iter().map(|v| cm(*v)).collect(),
        right: half[1].iter().map(|v| cm(*v)).collect(),
        walk_left: walk[0].clone(),
        walk_right: walk[1].clone(),
        surface: (0..=n).map(|i| surface_of(parts[part(i)].0)).collect(),
        spans,
    };
    Whole { road, pts, normals, half, bbox }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{elements_of, Map};
    use m7_cells::geo::FRAME_LEVEL;
    use m7_cells::s2cell::Cell;
    use m7_osm_format::frame_of;

    /// Ways by their number, tags and points, metres from a spot in the town brick.
    fn driven(ways: &[(u64, &[(&str, &str)], &[P2])], houses: &[Vec<P2>]) -> (Vec<Road>, Vec<usize>) {
        let c = Cell::from_token("13173bc").unwrap();
        let f = frame_of(c);
        let b = f.bbox(c);
        let mid = [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])];
        let e: Vec<serde_json::Value> = ways
            .iter()
            .map(|(id, tags, pts)| {
                let g: Vec<serde_json::Value> = pts
                    .iter()
                    .map(|p| {
                        let [lat, lon] = m7_cells::s2cell::latlon_of_xyz(f.xyz(mid[0] + p[0], mid[1] + p[1]));
                        serde_json::json!({"lat": (lat * 1e7).round() / 1e7, "lon": (lon * 1e7).round() / 1e7})
                    })
                    .collect();
                let t: serde_json::Map<String, serde_json::Value> = tags.iter().map(|(k, v)| (k.to_string(), serde_json::json!(v))).collect();
                serde_json::json!({"type": "way", "id": id, "tags": t, "geometry": g})
            })
            .collect();
        let map = Map::of(elements_of(&serde_json::json!({ "elements": e })).unwrap());
        let houses: Vec<Vec<P2>> = houses.iter().map(|h| h.iter().map(|p| [mid[0] + p[0], mid[1] + p[1]]).collect()).collect();
        let (r, m) = roads(&map.near(c.parent(FRAME_LEVEL), &f), &houses);
        (r.into_iter().map(|w| w.road).collect(), m.iter().map(|m| m.roads.len()).collect())
    }

    const LANE: &[(&str, &str)] = &[("highway", "residential"), ("name", "Via Lunga")];

    #[test]
    fn a_street_goes_on_through_its_pieces_and_past_a_side_street() {
        let side: &[(&str, &str)] = &[("highway", "residential")];
        let (r, meet) = driven(&[(1, LANE, &[[0.0, 0.0], [50.0, 0.0]]), (2, LANE, &[[50.0, 0.0], [120.0, 5.0]]), (3, side, &[[50.0, 0.0], [50.0, 40.0]])], &[]);
        assert_eq!(r.len(), 2);
        assert_eq!(meet, [2]);
        let long = r.iter().find(|r| r.name == "Via Lunga").unwrap();
        assert_eq!((long.ways.len(), long.count, long.meets), (2, 121, [false; 2]));
        assert!(r.iter().find(|r| r.name.is_empty()).unwrap().meets.contains(&true));
    }

    #[test]
    fn a_road_is_as_wide_as_its_tag_or_its_class_says() {
        let wide = |tags: &[(&str, &str)]| {
            let (r, _) = driven(&[(1, tags, &[[0.0, 0.0], [80.0, 0.0]])], &[]);
            r[0].left[40] + r[0].right[40]
        };
        assert_eq!(wide(&[("highway", "residential"), ("width", "4.2 m")]), 420);
        assert_eq!(wide(LANE), 500);
        assert_eq!(wide(&[("highway", "primary")]), 700);
        assert_eq!(wide(&[("highway", "motorway"), ("lanes", "2")]), 1070);
    }

    #[test]
    fn what_is_private_or_goes_through_a_house_is_not_driven() {
        for t in [[("highway", "residential"), ("access", "private")], [("highway", "service"), ("service", "driveway")], [("highway", "residential"), ("tunnel", "building_passage")], [("highway", "footway"), ("name", "x")], [("highway", "pedestrian"), ("area", "yes")]] {
            assert!(driven(&[(1, &t, &[[0.0, 0.0], [80.0, 0.0]])], &[]).0.is_empty(), "{t:?}");
        }
        // A street closed to cars and open on foot is driven, however the map says it.
        for t in [&[("highway", "pedestrian")][..], &[("highway", "residential"), ("motor_vehicle", "no")], &[("highway", "residential"), ("access", "no"), ("foot", "yes")]] {
            assert_eq!(driven(&[(1, t, &[[0.0, 0.0], [80.0, 0.0]])], &[]).0.len(), 1, "{t:?}");
        }
    }

    #[test]
    fn a_street_fits_between_its_houses() {
        // (a house 1.5 m from the line on one side, 4 m on the other: the street moves over)
        let house = |z0: f64, z1: f64| vec![[20.0, z0], [20.0, z1], [60.0, z1], [60.0, z0]];
        let (r, _) = driven(&[(1, LANE, &[[0.0, 0.0], [80.0, 0.0]])], &[house(1.5, 9.0), house(-9.0, -4.0)]);
        let r = &r[0];
        let z = (r.pts[40][1] - r.pts[0][1]) as f64 / 1000.0;
        let (north, south) = (z - r.left[40] as f64 / 100.0, z + r.right[40] as f64 / 100.0);
        assert!((south - 1.15).abs() < 0.06 && (north + 3.65).abs() < 0.06, "from {north} to {south}");
    }

    #[test]
    fn a_strip_before_the_houses_is_a_pavement() {
        let (r, _) = driven(&[(1, LANE, &[[0.0, 0.0], [80.0, 0.0]])], &[vec![[20.0, 4.0], [20.0, 9.0], [60.0, 9.0], [60.0, 4.0]]]);
        assert!((138..=142).contains(&r[0].walk_right[40]) && r[0].walk_left[40] == 0 && r[0].walk_right[5] == 0, "{}", r[0].walk_right[40]);
    }

    #[test]
    fn a_bridge_is_a_stretch_of_its_road() {
        let over_it: &[(&str, &str)] = &[("highway", "residential"), ("name", "Via Lunga"), ("bridge", "yes")];
        let (r, _) = driven(&[(1, LANE, &[[0.0, 0.0], [50.0, 0.0]]), (2, over_it, &[[50.0, 0.0], [80.0, 0.0]]), (3, LANE, &[[80.0, 0.0], [130.0, 0.0]])], &[]);
        assert_eq!(r.len(), 1);
        let s = &r[0].spans;
        assert!(s.len() == 1 && s[0].to - s[0].from == 30 && s[0].from == 50, "{s:?}");
    }
}
