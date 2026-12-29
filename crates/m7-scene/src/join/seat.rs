//! Houses beside a road stand at the road's level. The lidar's ground has the houses taken out
//! and runs on under them from the road's edge up to the hill behind: it is cut down to the road
//! under each house, in front of it, and in the narrow gaps between two of them; the house hides
//! the cut behind it. A wall of the map that stands between a road and a house holds the ground on
//! the house's side: that road does not seat the house, and nothing is dug behind the wall.

use super::land::{Land, DRY};
use super::plan::{bounds, inside, split, to_piece, P2};
use super::roads::Roads;
use super::things::Lines;
use crate::format::Building;
use std::collections::BTreeMap;

/// A house within this of a road's edge [m] has no garden on a bank before it (estimate).
const STRIP: f64 = 6.5;
/// The most that is cut away [m]: what stands higher over the road stands there (estimate).
const MOST: f64 = 4.0;
/// Two houses nearer than this [m] have no bank between them, up to `DEEP` from the road.
const GAP: f64 = 6.0;
const DEEP: f64 = 15.0;
/// So many points of a road along it are the same stretch.
const SAME: usize = 8;
/// The ground lies this far under the road's edge [m]: the verge or the pavement covers it.
const UNDER: f64 = 0.1;

/// The ground of a house follows the road's edge within this [m]: a long house on a climbing street
/// has it higher at its upper end (chosen: a common house has one level).
const ALONG: f64 = 25.0;

/// A road's edge before a house: the place on the house's outline, the height of the edge, the road's point there
/// and the way from it to the house's side.
struct Front {
    on: P2,
    y: f64,
    at: P2,
    out: P2,
}

/// The roads' edges before a house, with no wall between; `alone`: and no other road.
fn front(ring: &[P2], roads: &Roads, walls: &Lines, alone: bool) -> Vec<Front> {
    // (from the house to the edge, in half metres)
    let across = |p: P2, of: (usize, usize), e: f64| {
        let q = roads.roads[of.0].samples[of.1].p;
        let far = (q[0] - p[0]).hypot(q[1] - p[1]);
        (1..((far - e).max(0.0) / 0.5) as usize).map(|k| 0.5 * k as f64 / far).any(|t| {
            let on = [0, 1].map(|d| p[d] + t * (q[d] - p[d]));
            roads.standing(on, 0.0).any(|(r, i, _)| !roads.off_ground[r][i] && (r != of.0 || i.abs_diff(of.1) > SAME))
        })
    };
    let edges = split(ring, 2.0).into_iter().filter_map(|p| {
        let edges = roads.around(p).filter(|(r, i, _)| !roads.off_ground[*r][*i]).filter_map(|(r, i, d)| {
            let s = &roads.roads[r].samples[i];
            let right = (p[0] - s.p[0]) * s.n[0] + (p[1] - s.p[1]) * s.n[1] >= 0.0;
            let e = s.hw[right as usize] + s.verge.max(s.kerb[right as usize]);
            let out = s.n.map(|v| if right { v } else { -v });
            let y = s.y - s.crown * e + if right { s.slope * e } else { -s.slope * e } - UNDER;
            ((-0.5..=STRIP).contains(&(d - e)) && !walls.between(p, s.p) && !(alone && across(p, (r, i), e))).then_some(Front { on: p, y, at: s.p, out })
        });
        edges.min_by(|a, b| a.y.total_cmp(&b.y))
    });
    edges.collect()
}

/// Cuts the ground of the houses beside the roads, and stands them on it. Their roofs stay where
/// they were measured. An open house (`open`, one for each) is seated by the road it faces and digs on its own side of
/// it alone; one of the map lowers the ground across the street too.
pub fn seat(houses: &mut [Building], open: &[bool], land: &mut Land, roads: &Roads, walls: &Lines) {
    let w = land.win;
    // Whether a wall holds the ground at a place over the road nearest to it.
    let held = |p: P2| {
        let near = roads.around(p).filter(|(r, i, _)| !roads.off_ground[*r][*i]).min_by(|a, b| a.2.total_cmp(&b.2));
        near.is_some_and(|(r, i, _)| walls.between(p, roads.roads[r].samples[i].p))
    };
    let mut cut: BTreeMap<usize, f64> = BTreeMap::new();
    let mut between: BTreeMap<usize, Vec<(f64, f64)>> = BTreeMap::new();
    let mut seated = Vec::new();
    for (h, b) in houses.iter().enumerate() {
        let ring = [&b.pts[..], &b.pts[..1]].concat();
        let front = front(&ring, roads, walls, open[h]);
        if front.is_empty() {
            continue;
        }
        seated.push(h);
        let e = crate::world::grow(bounds(&b.pts), STRIP);
        let [i0, i1, k0, k1] = [(e[0], 1.0), (e[1], -1.0), (e[2], 1.0), (e[3], -1.0)].map(|(v, up)| (up * (up * v / w.cell).ceil()) as i64);
        for n in (k0..=k1).flat_map(|k| (i0..=i1).map(move |i| (i, k))).filter_map(|(i, k)| w.index(i, k)) {
            let p = w.place(n);
            let d = if inside(&b.pts, p) { 0.0 } else { ring.windows(2).map(|s| to_piece(p, s[0], s[1])).fold(f64::INFINITY, f64::min) };
            if d > STRIP || held(p) {
                continue;
            }
            // (nor is it dug to the level of a road past a wall that the house meets on another side)
            let faces = |f: &&Front| !open[h] || (p[0] - f.at[0]) * f.out[0] + (p[1] - f.at[1]) * f.out[1] > 0.0;
            let seen = front.iter().filter(faces).filter(|f| (f.on[0] - p[0]).hypot(f.on[1] - p[1]) <= ALONG && !walls.between(p, f.at));
            let Some(y) = seen.map(|f| f.y).min_by(f64::total_cmp) else { continue };
            let gap = roads.gap(p, |r, i| roads.off_ground[r][i]);
            if d <= 1.0 || (0.0..=STRIP - d + 1.0).contains(&gap) {
                cut.entry(n).and_modify(|v| *v = v.min(y)).or_insert(y);
            } else if d < GAP && (0.0..=DEEP).contains(&gap) {
                between.entry(n).or_default().push((d, y));
            }
        }
    }
    for (n, mut v) in between {
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        if let [a, b, ..] = v[..] {
            if a.0 + b.0 < GAP {
                let y = a.1.min(b.1);
                cut.entry(n).and_modify(|v| *v = v.min(y)).or_insert(y);
            }
        }
    }
    for (n, y) in cut {
        if land.wet[n] == DRY && land.h[n] as f64 > y {
            land.h[n] = (land.h[n] as f64 - MOST).max(y) as f32;
        }
    }
    for h in seated {
        let b = &mut houses[h];
        let floor = feet(b, land).fold(f64::MIN, f64::max);
        if floor < b.floor {
            b.height += b.floor - floor;
            b.floor = floor;
        }
    }
}

/// The ground along a house's outline.
fn feet<'a>(b: &Building, land: &'a Land) -> impl Iterator<Item = f64> + use<'a> {
    split(&[&b.pts[..], &b.pts[..1]].concat(), 4.0).into_iter().map(|p| land.at(p)).filter(|y| y.is_finite())
}

/// The walls of every house go down to the lowest ground along them, whatever cut it: to be called when all of
/// it is cut.
pub fn found(houses: &mut [Building], land: &Land) {
    for b in houses {
        b.foot = feet(b, land).fold(b.foot, f64::min);
    }
}
