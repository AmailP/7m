//! A brick's records and those of the bricks round it, put together: near its edges a brick is
//! read with its neighbours' files, since each folder stores everything once.
//!
//! A line that was cut at a cell's side is one again ([`joined`], and [`super::laid`] for the
//! roads); what is wide stays in its parts, which lie side by side. The map's records are taken
//! cell by cell in the cells' order, so two bricks that both hold something hold the same.

use super::near::Near;
use super::plan::{bounds, metres, P2};
use m7_cells::s2cell::Cell;
use m7_open_format::{Area, Ground, Nodes, Paving, Step, Top, NODE, NONE};
use m7_osm_format::{key, land, Brick, Land, Line, Water};
use std::collections::BTreeMap;

/// The maps of some bricks of one frame, each with its cell.
pub type Maps<'a> = [(Cell, &'a Brick)];

fn sorted<'a>(maps: &Maps<'a>) -> Vec<(Cell, &'a Brick)> {
    let mut out = maps.to_vec();
    out.sort_by_key(|m| m.0);
    out
}

/// The lines of one kind of list, put together from their parts. An end that still is a cut goes
/// on in a brick that is not at hand.
pub fn joined<'a>(maps: &Maps<'a>, of: impl Fn(&'a Brick) -> &'a Vec<Line>) -> Vec<Line> {
    let parts: Vec<&Line> = sorted(maps).into_iter().flat_map(|m| of(m.1)).filter(|l| l.pts.len() >= 2).collect();
    let mut begins: BTreeMap<(u64, u8, [i32; 2]), Vec<usize>> = BTreeMap::new();
    let mut ends = BTreeMap::new();
    for (n, l) in parts.iter().enumerate() {
        if l.cut[0] {
            begins.entry((l.id, l.kind, l.pts[0])).or_default().push(n);
        }
        if l.cut[1] {
            ends.insert((l.id, l.kind, l.pts[l.pts.len() - 1]), n);
        }
    }
    let mut taken = vec![false; parts.len()];
    let mut out = Vec::new();
    // (first those nothing comes before, then rings cut all round)
    let first = |l: &Line| !l.cut[0] || !ends.contains_key(&(l.id, l.kind, l.pts[0]));
    let order = (0..parts.len()).filter(|n| first(parts[*n])).chain((0..parts.len()).filter(|n| !first(parts[*n])));
    for n in order.collect::<Vec<_>>() {
        if std::mem::replace(&mut taken[n], true) {
            continue;
        }
        let mut whole = parts[n].clone();
        while whole.cut[1] {
            let end = whole.pts[whole.pts.len() - 1];
            let Some(&next) = begins.get(&(whole.id, whole.kind, end)).and_then(|v| v.iter().find(|n| !taken[**n])) else { break };
            taken[next] = true;
            whole.pts.pop();
            whole.pts.extend(&parts[next].pts[1..]);
            whole.cut[1] = parts[next].cut[1];
        }
        if whole.pts.len() >= 2 {
            out.push(whole);
        }
    }
    out
}

/// Rings a cell's sides cut, a little over those sides: the part beside lies against it and no place is
/// between the two.
pub fn over(near: &Near, rings: &[Vec<[i32; 2]>]) -> Vec<Vec<[i32; 2]>> {
    rings.iter().map(|r| r.iter().map(|p| near.over(p.map(|v| v as f64 * 0.01)).map(|v| (v * 100.0).round() as i32)).collect()).collect()
}

fn closed(ring: &[[i32; 2]]) -> Vec<P2> {
    metres(&[ring, &ring[..ring.len().min(1)]].concat())
}

/// The map of brick `c` and [`super::MARGIN`] round it, but for its roads (which are laid out from the maps
/// themselves). Its lines go on as far as the maps do.
pub fn map(c: Cell, maps: &Maps) -> Brick {
    let near = Near::of(c);
    let all = sorted(maps);
    let meets = |rings: &[Vec<[i32; 2]>]| rings.iter().any(|r| near.meets(&closed(r)));
    let lines = |of: for<'b> fn(&'b Brick) -> &'b Vec<Line>| -> Vec<Line> { joined(&all, of).into_iter().filter(|l| near.meets(&metres(&l.pts))).collect() };
    let mut out = Brick {
        houses: all.iter().flat_map(|m| &m.1.houses).filter(|h| near.meets(&closed(&h.pts))).cloned().collect(),
        paths: lines(|b| &b.paths),
        barriers: lines(|b| &b.barriers),
        lines: lines(|b| &b.lines),
        ..Default::default()
    };
    // (each map counts its texts by itself)
    for (_, m) in &all {
        for t in m.things.iter().filter(|t| near.holds(metres(&[t.at])[0])) {
            let mut t = t.clone();
            if t.tags.get(key::NAME).is_some() {
                let name = m.text(&t.tags, key::NAME).to_string();
                let n = out.texts.iter().position(|x| *x == name).unwrap_or(out.texts.len());
                if n == out.texts.len() {
                    out.texts.push(name);
                }
                t.tags.set(key::NAME, n as i32);
            }
            out.things.push(t);
        }
    }
    // Paved squares are stored whole: where one reaches over its cell's side it lies on what the
    // brick beside has there, and what lies on it at home does so again.
    let mut again: Vec<Land> = Vec::new();
    for (cell, m) in &all {
        let of = Near::of(*cell);
        out.waters.extend(m.waters.iter().filter(|w| meets(&w.rings)).map(|w| Water { rings: over(&of, &w.rings), ..w.clone() }));
        for (n, l) in m.land.iter().enumerate().filter(|(_, l)| meets(&l.rings)) {
            let whole = matches!(l.kind, land::PARKING | land::SQUARE);
            if whole && l.rings.iter().any(|r| closed(r).iter().any(|p| of.distance(*p) > 0.0)) {
                let on = bounds(l.rings.iter().flat_map(|r| closed(r)).collect::<Vec<_>>().iter());
                let lies = |o: &&Land| o.kind != land::ORCHARD && super::laid::meet(bounds(o.rings.iter().flat_map(|r| closed(r)).collect::<Vec<_>>().iter()), on);
                again.push(l.clone());
                again.extend(m.land[n + 1..].iter().filter(lies).cloned());
            }
            out.land.push(Land { rings: if whole { l.rings.clone() } else { over(&of, &l.rings) }, ..l.clone() });
        }
    }
    out.land.extend(again);
    // (the parts of one lake one after the other)
    out.waters.sort_by_key(|w| w.id);
    out
}

/// The maps of some cells of the far view as one: its land, waters and lines.
pub fn far(maps: &Maps) -> Brick {
    let mut out = Brick::default();
    for (cell, m) in sorted(maps) {
        let of = Near::of(cell);
        out.land.extend(m.land.iter().map(|l| Land { rings: over(&of, &l.rings), ..l.clone() }));
        out.waters.extend(m.waters.iter().map(|w| Water { rings: over(&of, &w.rings), ..w.clone() }));
        out.lines.extend(m.lines.iter().cloned());
    }
    out.waters.sort_by_key(|w| w.id);
    out
}

/// Runs of a grid's nodes: its row, the first one's number in it, their values.
type Runs = Vec<(i64, i64, Vec<i32>)>;

/// What the bricks beside a brick need of its ground: what lies within [`super::MARGIN`] of its
/// own sides.
#[derive(Clone, Debug, Default)]
pub struct Rim {
    nodes: Runs,
    stands: Runs,
    flat: Runs,
    posts: Nodes,
    tops: Vec<Top>,
    steps: Vec<Step>,
    /// All of them, whole: a block of houses is held against an outline, not against its part in the margin.
    areas: Vec<Area>,
    /// The same of the paving.
    paved: Vec<Paving>,
}

/// A cell's parts of the areas, a little over its sides ([`over`]): no place is between two parts of one.
fn areas_over(near: &Near, all: &[Area]) -> Vec<Area> {
    all.iter().map(|a| Area { outline: over(near, std::slice::from_ref(&a.outline)).remove(0), ..a.clone() }).collect()
}

/// The same of the paving.
fn paved_over(near: &Near, all: &[Paving]) -> Vec<Paving> {
    all.iter().map(|p| Paving { outline: over(near, std::slice::from_ref(&p.outline)).remove(0), ..p.clone() }).collect()
}

impl Rim {
    pub fn of(c: Cell, g: &Ground) -> Rim {
        let near = Near::of(c);
        let runs = |n: &Nodes| {
            let mut out: Runs = Vec::new();
            for (row, k) in n.v.chunks(n.ni.max(1)).zip(n.k0..) {
                let mut add = |a: usize, b: usize| {
                    let has = |v: &i32| *v != NONE;
                    if let (Some(first), Some(last)) = (row[a..b].iter().position(has), row[a..b].iter().rposition(has)) {
                        out.push((k, n.i0 + (a + first) as i64, row[a + first..=a + last].to_vec()));
                    }
                };
                match near.deep(k as f64 * NODE) {
                    Some([x0, x1]) => {
                        let at = |v: i64| (v - n.i0).clamp(0, n.ni as i64) as usize;
                        let (a, b) = (at((x0 / NODE).floor() as i64 + 1), at((x1 / NODE).ceil() as i64));
                        add(0, a.min(b));
                        add(b, n.ni);
                    }
                    None => add(0, n.ni),
                }
            }
            out
        };
        let rim = |p: P2| near.deep(p[1]).is_none_or(|d| p[0] <= d[0] || p[0] >= d[1]);
        Rim {
            nodes: runs(&g.nodes),
            stands: runs(&g.stands),
            flat: runs(&g.flat),
            posts: g.posts.clone(),
            tops: g.tops.iter().filter(|t| rim(place(t))).copied().collect(),
            steps: g.steps.iter().filter(|s| metres(&s.pts).iter().any(|p| rim(*p))).cloned().collect(),
            areas: areas_over(&near, &g.areas),
            paved: paved_over(&near, &g.paved),
        }
    }
}

fn place(t: &Top) -> P2 {
    [t.i as f64 * NODE, t.k as f64 * NODE]
}

/// The ground of brick `c` and [`super::MARGIN`] round it: its own, and the rims of those beside it.
pub fn ground(c: Cell, own: &Ground, rims: &[&Rim]) -> Ground {
    let near = Near::of(c);
    let b = crate::world::grow(m7_open_format::frame_of(c).bbox(c), super::MARGIN).map(|v| v / NODE);
    let (i0, k0) = (b[0].ceil() as i64, b[2].ceil() as i64);
    let (ni, nk) = ((b[1].floor() as i64 + 1 - i0) as usize, (b[3].floor() as i64 + 1 - k0) as usize);
    let layer = |own: &Nodes, of: fn(&Rim) -> &Runs| {
        let mut v = vec![NONE; ni * nk];
        let at = |i: i64, k: i64| ((0..ni as i64).contains(&(i - i0)) && (0..nk as i64).contains(&(k - k0))).then(|| (k - k0) as usize * ni + (i - i0) as usize);
        for (row, k) in own.v.chunks(own.ni.max(1)).zip(own.k0..) {
            // (a brick's own nodes lie in its cell, and so in the window)
            if let Some(n) = at(own.i0, k) {
                v[n..n + row.len()].copy_from_slice(row);
            }
        }
        for (k, i, row) in rims.iter().flat_map(|r| of(r)) {
            for (h, i) in row.iter().zip(*i..).filter(|(h, _)| **h != NONE) {
                if let Some(n) = at(i, *k).filter(|_| near.holds([i as f64 * NODE, *k as f64 * NODE])) {
                    v[n] = *h;
                }
            }
        }
        Nodes { i0, k0, ni, nk, v }
    };
    Ground {
        from: own.from.clone(),
        nodes: layer(&own.nodes, |r| &r.nodes),
        stands: layer(&own.stands, |r| &r.stands),
        flat: layer(&own.flat, |r| &r.flat),
        posts: rims.iter().fold(own.posts.clone(), |p, r| p.or(&r.posts)),
        tops: own.tops.iter().chain(rims.iter().flat_map(|r| &r.tops).filter(|t| near.holds(place(t)))).copied().collect(),
        steps: own.steps.iter().chain(rims.iter().flat_map(|r| &r.steps).filter(|s| near.meets(&metres(&s.pts)))).cloned().collect(),
        areas: areas_over(&near, &own.areas).into_iter().chain(rims.iter().flat_map(|r| r.areas.iter().cloned())).collect(),
        paved: paved_over(&near, &own.paved).into_iter().chain(rims.iter().flat_map(|r| r.paved.iter().cloned())).collect(),
    }
}
