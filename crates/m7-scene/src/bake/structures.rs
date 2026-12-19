//! Bridges, culverts, tunnels and retaining walls of the ribbons, and the motorway's
//! viaducts and tunnel portals as scenery.
//!
//! Rules:
//! - bridge: OSM `bridge=*` on the ribbon's ways (with a surface model its ends moved to
//!   where the lidar sees the deck begin, by up to 20 m in or 25 m out), or, with a lidar surface model, where
//!   the first returns show a deck: across the asphalt the bare-earth ground lies more
//!   than `DECK_DROP` m below the road while the surface model stays at road level
//!   (`deck_evidence`), over at least `DECK_MIN` m (gaps up to 4 m closed; the run, plus
//!   1 m at each end, is the deck). Without a surface model: where the smoothed profile
//!   runs more than `BRIDGE_GAP` m above the bare-earth ground for at least `BRIDGE_MIN`
//!   m; its ends go out to where the gap drops below 1 m. Piers at most `SPAN` m apart.
//!   Parapets 1 m high on both deck edges.
//! - culvert: a shorter deck run (2 m or more), or (without a surface model) a shorter or shallower dip
//!   more than 1 m deep, or a waterway crossing the ribbon outside a bridge: the road stays
//!   on its embankment, with headwalls. With a surface model a dip without any deck in
//!   the first returns is not a structure (the road runs on the ground there).
//! - tunnel: OSM `tunnel=*` on the ribbon's ways (the profile runs straight between the
//!   portals); bore walls along both sides.
//! - retaining wall: where the bare-earth ground rises at least `WALL_RISE` m above the
//!   formation edge within 2.5 m of it, at a slope the DEM can only show for a near
//!   vertical face (`WALL_GRADE`), over at least 8 m.

use super::input::Way;
use super::line::{self, dist, P2};
use super::road::Profile;
use crate::format::{flags, scenery, wall, RoadSample, Scenery, StructKind, Structure, Wall};
use crate::format::Grid;

pub const BRIDGE_GAP: f64 = 2.0;
pub const DECK_DROP: f64 = 1.5;
pub const DECK_MIN: usize = 6;
pub const BRIDGE_MIN: usize = 8;
pub const SPAN: f64 = 25.0;
pub const PARAPET: f64 = 1.0;
pub const BORE_HEIGHT: f64 = 5.0;
pub const WALL_RISE: f64 = 1.5;
pub const WALL_GRADE: f64 = 0.75;

/// Structures of one ribbon from its profile and OSM tags (station ranges `tunnels`,
/// `bridges` along the samples).
/// Deck evidence per sample from the lidar models: at five offsets across the asphalt
/// (0, +-0.4, +-0.8 of the half widths) whether the bare-earth ground is more than
/// `DECK_DROP` m below the road centre height while the first-return surface is within
/// -0.6 .. +1.0 m of it (a deck, not the valley floor or a tree). A sample is on a deck
/// when at least two offsets say so.
pub fn deck_evidence(ss: &[RoadSample], dtm: &super::input::Dem, dsm: &super::input::Dem) -> Vec<bool> {
    ss.iter()
        .map(|s| {
            let mut n = 0;
            for f in [-0.8, -0.4, 0.0, 0.4, 0.8] {
                let d = f * if f < 0.0 { s.hw[0] } else { s.hw[1] };
                let p = [s.p[0] + d * s.n[0], s.p[1] + d * s.n[1]];
                let (g, top) = (dtm.sample(p[0], p[1]) - s.y, dsm.sample(p[0], p[1]) - s.y);
                if g < -DECK_DROP && top > -0.6 && top < 1.0 {
                    n += 1;
                }
            }
            n >= 2
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn detect(road: u32, ss: &[RoadSample], prof: &Profile, tunnels: &[(f64, f64, String)], bridges: &[(f64, f64, String)], waterways: &[Vec<P2>], deck: Option<&[bool]>) -> Vec<Structure> {
    let n = ss.len();
    let mut out = Vec::new();
    let gap: Vec<f64> = (0..n).map(|i| prof.y[i] - prof.ground[i]).collect();
    let open = |i: usize| ss[i].flags & flags::CLOSED == 0;
    let half_at = |i: usize, extra: f64| [ss[i].hw[0] + extra, ss[i].hw[1] + extra];
    let mut taken = vec![false; n];
    for (a, b, name) in tunnels {
        let (i, j) = ((*a as usize).min(n - 1), (*b as usize).min(n - 1));
        let m = (i + j) / 2;
        out.push(Structure { kind: StructKind::Tunnel, road, s: [ss[i].s, ss[j].s], half: half_at(m, 1.0), height: BORE_HEIGHT, piers: vec![], name: name.clone() });
        for t in taken.iter_mut().take(j + 1).skip(i) {
            *t = true;
        }
    }
    let mut spans: Vec<(usize, usize, String)> = bridges.iter().map(|(a, b, nm)| ((*a as usize).min(n - 1), (*b as usize).min(n - 1), nm.clone())).collect();
    // Decks seen by the lidar.
    if let Some(deck) = deck {
        let mut on: Vec<bool> = deck.to_vec();
        let mut i = 0;
        while i < n {
            if !on[i] {
                let j = (i..n).find(|&j| on[j]).unwrap_or(n);
                if i > 0 && j < n && j - i <= 4 {
                    on[i..j].iter_mut().for_each(|v| *v = true);
                }
                i = j;
            } else {
                i += 1;
            }
        }
        // OSM bridge ends follow the deck the lidar sees: trimmed (up to 20 m) where the
        // road is still on the ground, extended (up to 25 m) where the deck goes on.
        for sp in spans.iter_mut() {
            if (sp.0..=sp.1).filter(|&k| on[k]).count() < 3 {
                continue;
            }
            let (mut a, mut b) = (sp.0, sp.1);
            let (a0, b0) = (a, b);
            while a + 6 < b && !on[a] && a - a0 < 20 {
                a += 1;
            }
            while b > a + 6 && !on[b] && b0 - b < 20 {
                b -= 1;
            }
            let (a1, b1) = (a, b);
            while a > 0 && on[a - 1] && !taken[a - 1] && a1 - a < 25 {
                a -= 1;
            }
            while b + 1 < n && on[b + 1] && !taken[b + 1] && b - b1 < 25 {
                b += 1;
            }
            // The deck runs 1 m beyond the last sample that shows it.
            sp.0 = if a > a0 { a - 1 } else { a };
            sp.1 = if b < b0 { b + 1 } else { b };
        }
        let mut i = 0;
        while i < n {
            if !on[i] || taken[i] {
                i += 1;
                continue;
            }
            let j = (i..n).find(|&j| !on[j] || taken[j]).unwrap_or(n);
            if !(i..j).all(open) || spans.iter().any(|sp| sp.0 <= j && sp.1 >= i) {
                i = j;
                continue;
            }
            if j - i >= DECK_MIN {
                spans.push((i.saturating_sub(1), j.min(n - 1), String::new()));
            } else if j - i >= 2 {
                let m = (i + j) / 2;
                let d = (gap[m] * 0.5).clamp(0.6, 1.5);
                out.push(Structure { kind: StructKind::Culvert, road, s: [ss[m].s - 0.5 * d, ss[m].s + 0.5 * d], half: half_at(m, ss[m].verge + 2.0), height: d, piers: vec![], name: String::new() });
            }
            taken[i..j].iter_mut().for_each(|t| *t = true);
            i = j;
        }
    }
    // Dips (only without a surface model).
    let mut i = if deck.is_some() { n } else { 0 };
    while i < n {
        if gap[i] > 1.0 && !taken[i] {
            let j = (i..n).find(|&j| gap[j] <= 1.0 || taken[j]).unwrap_or(n);
            let deep = (i..j).filter(|&k| gap[k] > BRIDGE_GAP).count();
            let peak = (i..j).max_by(|&a, &b| gap[a].total_cmp(&gap[b])).unwrap();
            if !(i..j).all(open) {
                i = j;
                continue;
            }
            if deep >= BRIDGE_MIN {
                spans.push((i, j - 1, String::new()));
            } else {
                let d = (gap[peak] * 0.5).clamp(0.6, 1.5);
                out.push(Structure { kind: StructKind::Culvert, road, s: [ss[peak].s - 0.5 * d, ss[peak].s + 0.5 * d], half: half_at(peak, ss[peak].verge + 2.0), height: d, piers: vec![], name: String::new() });
                for t in taken.iter_mut().take(j).skip(i) {
                    *t = true;
                }
            }
            i = j;
        } else {
            i += 1;
        }
    }
    for (i, j, name) in spans {
        if j <= i + 2 {
            continue;
        }
        let len = ss[j].s - ss[i].s;
        let np = if len > SPAN { (len / SPAN).ceil() as usize - 1 } else { 0 };
        let piers = (1..=np).map(|k| ss[i].s + len * k as f64 / (np + 1) as f64).collect();
        let m = (i + j) / 2;
        out.push(Structure { kind: StructKind::Bridge, road, s: [ss[i].s, ss[j].s], half: half_at(m, 0.6), height: PARAPET, piers, name });
        for t in taken.iter_mut().take(j + 1).skip(i) {
            *t = true;
        }
    }
    // Waterways crossing outside the structures: culverts.
    let centre: Vec<P2> = ss.iter().map(|s| s.p).collect();
    for w in waterways {
        for k in 0..w.len().saturating_sub(1) {
            for i in 0..n - 1 {
                if let Some(u) = seg_cross(centre[i], centre[i + 1], w[k], w[k + 1]) {
                    let s = ss[i].s + u * (ss[i + 1].s - ss[i].s);
                    let ii = (i + (u > 0.5) as usize).min(n - 1);
                    if taken[ii] || !open(ii) || out.iter().any(|st| s > st.s[0] - 5.0 && s < st.s[1] + 5.0) {
                        continue;
                    }
                    out.push(Structure { kind: StructKind::Culvert, road, s: [s - 0.5, s + 0.5], half: half_at(ii, ss[ii].verge + 2.0), height: 1.0, piers: vec![], name: String::new() });
                }
            }
        }
    }
    out.sort_by(|a, b| a.s[0].total_cmp(&b.s[0]));
    out
}

fn seg_cross(a: P2, b: P2, c: P2, d: P2) -> Option<f64> {
    let r = [b[0] - a[0], b[1] - a[1]];
    let s = [d[0] - c[0], d[1] - c[1]];
    let den = r[0] * s[1] - r[1] * s[0];
    if den.abs() < 1e-12 {
        return None;
    }
    let q = [c[0] - a[0], c[1] - a[1]];
    let t = (q[0] * s[1] - q[1] * s[0]) / den;
    let u = (q[0] * r[1] - q[1] * r[0]) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
}

/// Waterway centre lines (streams, rivers, ditches, drains, culverts).
pub fn waterways(ways: &[Way]) -> Vec<Vec<P2>> {
    ways.iter()
        .filter(|w| matches!(w.tag("waterway"), Some("stream" | "river" | "ditch" | "drain" | "canal")) || w.tag("tunnel") == Some("culvert"))
        .map(|w| w.pts.clone())
        .collect()
}

/// Retaining walls along a ribbon: sets `WALL_LEFT` / `WALL_RIGHT` on the samples and
/// returns the walls. `design(i, d)`: the ribbon's surface height at sample i, offset d.
/// `village(i)`: sample i is in a drivable area: a cut gets its wall whatever the slope
/// of the ground beyond (no room there for an embankment), and a fill where the ground
/// falls away under the formation gets one too (a street on a terrace: the wall holds it
/// up, its top a parapet).
/// `house(i, side)`: the point nearest the road of a building footprint standing beside
/// sample i on that side, within 4 m of the road's edge.
#[allow(clippy::too_many_arguments)]
pub fn retaining_walls(ss: &mut [RoadSample], grid: &Grid, design: &dyn Fn(usize, f64) -> f64, skip: &dyn Fn(usize) -> bool, village: &dyn Fn(usize) -> bool, house: &dyn Fn(usize, f64) -> Option<P2>) -> Vec<Wall> {
    let n = ss.len();
    let mut out = Vec::new();
    for side in [-1.0f64, 1.0] {
        let k = (side > 0.0) as usize;
        let want: Vec<bool> = (0..n)
            .map(|i| {
                let s = &ss[i];
                if s.flags & flags::CLOSED != 0 || skip(i) {
                    return false;
                }
                // (The formation's edge: past a kerbed pavement where the street has one, as
                // `Lateral::formation` has it; the cut steps there.)
                let e = s.hw[k] + s.verge.max(s.kerb[k]);
                let at = |u: f64| grid.sample(s.p[0] + side * (e + u) * s.n[0], s.p[1] + side * (e + u) * s.n[1]);
                let ye = design(i, side * e);
                let (g0, g1) = (at(0.5), at(2.5));
                let v = village(i);
                (g1 - ye >= WALL_RISE && (v || (g1 - g0) / 2.0 >= WALL_GRADE)) || (v && ye - g1 >= WALL_RISE && (g0 - g1) / 2.0 >= WALL_GRADE)
            })
            .collect();
        // Close gaps up to 5 m, keep runs of 8 m or more.
        let mut on = want.clone();
        // In the village a run reaches on, up to 12 m, to where a house stands within 4 m of
        // the road's edge, and turns in to the footprint (no bank left between the two).
        let mut cap: Vec<Option<P2>> = vec![None; n];
        let mut i = 0;
        while i < n {
            if !want[i] {
                i += 1;
                continue;
            }
            let j = (i..n).find(|&j| !want[j]).unwrap_or(n);
            if village(i) {
                if let Some((h, p)) = (i.saturating_sub(12)..i).rev().find_map(|q| house(q, side).map(|p| (q, p))) {
                    if (h..i).all(|q| !skip(q) && ss[q].flags & flags::CLOSED == 0) {
                        for v in on.iter_mut().take(i).skip(h) {
                            *v = true;
                        }
                        cap[h] = Some(p);
                    }
                }
                if let Some((h, p)) = (j..(j + 12).min(n)).find_map(|q| house(q, side).map(|p| (q, p))) {
                    if (j..=h).all(|q| !skip(q) && ss[q].flags & flags::CLOSED == 0) {
                        for v in on.iter_mut().take(h + 1).skip(j) {
                            *v = true;
                        }
                        cap[h] = Some(p);
                    }
                }
            }
            i = j;
        }
        let mut i = 0;
        while i < n {
            if !on[i] {
                let j = (i..n).find(|&j| on[j]).unwrap_or(n);
                if i > 0 && j < n && j - i <= 5 {
                    for v in on.iter_mut().take(j).skip(i) {
                        *v = true;
                    }
                }
                i = j;
            } else {
                i += 1;
            }
        }
        let mut i = 0;
        while i < n {
            if !on[i] {
                i += 1;
                continue;
            }
            let j = (i..n).find(|&j| !on[j]).unwrap_or(n);
            if j - i >= 8 {
                let mut pts = Vec::new();
                let mut foot = Vec::new();
                let mut top = Vec::new();
                for (ii, s) in ss.iter_mut().enumerate().take(j).skip(i) {
                    s.flags |= if side < 0.0 { flags::WALL_LEFT } else { flags::WALL_RIGHT };
                    if (ii - i) % 2 == 0 || ii + 1 == j {
                        let e = s.hw[k] + s.verge.max(s.kerb[k]) + 0.2;
                        let p = [s.p[0] + side * e * s.n[0], s.p[1] + side * e * s.n[1]];
                        let ye = design(ii, side * (e - 0.2));
                        let g = grid.sample(s.p[0] + side * (e + 2.5) * s.n[0], s.p[1] + side * (e + 2.5) * s.n[1]);
                        pts.push(p);
                        if g < ye {
                            // (A fill: from the ground below up to a parapet.)
                            foot.push(g.max(ye - 8.0) - 0.3);
                            top.push(ye + PARAPET);
                        } else {
                            foot.push(ye - 0.3);
                            top.push((g + 0.3).clamp(ye + 1.0, ye + 8.0));
                        }
                    }
                }
                // (Turned in to the house at an end that reaches one.)
                if let Some(p) = cap[i] {
                    pts.insert(0, p);
                    foot.insert(0, foot[0]);
                    top.insert(0, top[0]);
                }
                if let Some(p) = cap[j - 1] {
                    pts.push(p);
                    foot.push(foot[foot.len() - 1]);
                    top.push(top[top.len() - 1]);
                }
                if pts.len() >= 2 {
                    out.push(Wall { pts, foot, top, thick: 0.4, kind: wall::RETAINING });
                }
            }
            i = j;
        }
    }
    out
}

/// Parapets along bridge decks and bore walls along tunnels. `y(s, d)`: the ribbon's
/// design surface.
pub fn structure_walls(ss: &[RoadSample], st: &Structure, y: &dyn Fn(f64, f64) -> f64) -> Vec<Wall> {
    let (kind, h, inset, thick) = match st.kind {
        StructKind::Bridge => (wall::PARAPET, st.height, 0.15, 0.3),
        StructKind::Tunnel => (wall::BORE, st.height, -0.25, 0.5),
        StructKind::Culvert => return vec![],
    };
    let mut out = Vec::new();
    for side in [-1.0f64, 1.0] {
        let half = st.half[(side > 0.0) as usize] - inset;
        let mut pts = Vec::new();
        let mut foot = Vec::new();
        let mut top = Vec::new();
        let mut s = st.s[0];
        loop {
            let i = (s.round() as usize).min(ss.len() - 1);
            let smp = &ss[i];
            // Interpolate the centre and normal between samples.
            let j = (i + 1).min(ss.len() - 1);
            let u = (s - smp.s).clamp(-1.0, 1.0);
            let (a, b) = if u >= 0.0 { (smp, &ss[j]) } else { (&ss[i.saturating_sub(1)], smp) };
            let f = if u >= 0.0 { u } else { 1.0 + u };
            let c = [a.p[0] + f * (b.p[0] - a.p[0]), a.p[1] + f * (b.p[1] - a.p[1])];
            let nn = [a.n[0] + f * (b.n[0] - a.n[0]), a.n[1] + f * (b.n[1] - a.n[1])];
            let p = [c[0] + side * half * nn[0], c[1] + side * half * nn[1]];
            let yy = y(s, side * (half - 0.3));
            pts.push(p);
            foot.push(yy);
            top.push(yy + h);
            if s >= st.s[1] {
                break;
            }
            s = (s + 2.0).min(st.s[1]);
        }
        out.push(Wall { pts, foot, top, thick, kind });
    }
    out
}

/// Sample index ranges of the OSM-tagged bridges along a ribbon (`bridges`: station
/// ranges, stations = sample indices), for the height profile to bridge them. With a
/// surface model each end moves outwards (up to 25 m) until the bare earth meets the
/// first returns (within 0.3 m; they must stay continuous with the deck): the OSM ends
/// are a few metres off in places, and the bare earth sags under the last metres of a deck,
/// so the profile starts bridging where the road is on the ground, at deck level.
pub fn deck_spans(bridges: &[(f64, f64, String)], pts: &[P2], nrm: &[P2], dtm: &super::input::Dem, dsm: Option<&super::input::Dem>) -> Vec<(usize, usize)> {
    let n = pts.len();
    let med = |m: &super::input::Dem, i: usize| -> f64 {
        let mut v: Vec<f64> = [-3.0, -1.5, 0.0, 1.5, 3.0].iter().map(|d| m.sample(pts[i][0] + d * nrm[i][0], pts[i][1] + d * nrm[i][1])).filter(|h| h.is_finite()).collect();
        if v.is_empty() {
            return f64::NAN;
        }
        v.sort_by(|a, b| a.total_cmp(b));
        v[v.len() / 2]
    };
    bridges
        .iter()
        .filter_map(|(a, b, _)| {
            let (mut i, mut j) = ((a.round().max(0.0) as usize).min(n - 1), (b.round().max(0.0) as usize).min(n - 1));
            if j <= i {
                return None;
            }
            if let Some(s) = dsm {
                let deck = |k: usize, prev: f64| {
                    let (top, g) = (med(s, k), med(dtm, k));
                    top - g > 0.3 && (top - prev).abs() < 0.5
                };
                let mut prev = med(s, i);
                let mut moved = 0;
                while i > 0 && moved < 25 && deck(i - 1, prev) {
                    i -= 1;
                    moved += 1;
                    prev = med(s, i);
                }
                if moved > 0 && i > 0 {
                    i -= 1;
                }
                let mut prev = med(s, j);
                let mut moved = 0;
                while j + 1 < n && moved < 25 && deck(j + 1, prev) {
                    j += 1;
                    moved += 1;
                    prev = med(s, j);
                }
                if moved > 0 && j + 1 < n {
                    j += 1;
                }
            }
            Some((i, j))
        })
        .collect()
}

/// Deck footprints for `ground::under_decks`: the bridges of the ribbons (centre line
/// and design height at the samples) and the motorway viaducts.
pub fn deck_footprints(roads: &[crate::format::Road], structs: &[Structure], scenery: &[Scenery]) -> Vec<super::ground::Deck> {
    let mut out = Vec::new();
    for st in structs.iter().filter(|st| st.kind == StructKind::Bridge) {
        let ss = &roads[st.road as usize].samples;
        let on: Vec<&RoadSample> = ss.iter().filter(|q| q.s >= st.s[0] - 0.5 && q.s <= st.s[1] + 0.5).collect();
        if on.len() < 2 {
            continue;
        }
        let name = if st.name.is_empty() { format!("bridge on {} at s {:.0}", roads[st.road as usize].name, st.s[0]) } else { st.name.clone() };
        out.push(super::ground::Deck { pts: on.iter().map(|q| [q.p[0], q.y, q.p[1]]).collect(), nrm: on.iter().map(|q| q.n).collect(), half: st.half, name });
    }
    for sc in scenery.iter().filter(|sc| sc.kind == scenery::VIADUCT && sc.pts.len() >= 2) {
        let n = sc.pts.len();
        let nrm = (0..n)
            .map(|i| {
                let (a, b) = (sc.pts[i.saturating_sub(1)], sc.pts[(i + 1).min(n - 1)]);
                let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
                let l = dx.hypot(dz).max(1e-9);
                [-dz / l, dx / l]
            })
            .collect();
        out.push(super::ground::Deck { pts: sc.pts.clone(), nrm, half: [sc.half, sc.half], name: format!("motorway viaduct at ({:.0}, {:.0})", sc.pts[0][0], sc.pts[0][2]) });
    }
    out
}

/// The motorway's viaducts and tunnel portals inside the terrain grid (scenery). A
/// viaduct's deck runs straight between its ends; an end's height is the bare earth
/// there, or (with a surface model) the first returns where they show the deck well above
/// the ground (an OSM way can end over the valley, where the viaduct forks).
pub fn motorway_scenery(ways: &[Way], grid: &Grid, skip: &[u64], dsm: Option<&super::input::Dem>) -> Vec<Scenery> {
    let mut out = Vec::new();
    let inside = |p: P2| p[0] > grid.x0 + 2.0 && p[0] < grid.x_max() - 2.0 && p[1] > grid.z0 + 2.0 && p[1] < grid.z_max() - 2.0;
    for w in ways {
        if skip.contains(&w.id) || !matches!(w.tag("highway"), Some("motorway" | "motorway_link" | "trunk")) {
            continue;
        }
        let lanes = w.tag("lanes").and_then(|l| l.parse::<f64>().ok()).unwrap_or(2.0);
        let half = 0.5 * lanes * 3.75 + 1.5;
        if w.tag("bridge").is_some_and(|b| b != "no") {
            let pts = line::resample(&w.pts, 5.0);
            if !pts.iter().any(|p| inside(*p)) {
                continue;
            }
            // Deck straight between the ground at the ends (bare earth).
            let end = |k: usize| {
                let g = grid.sample(pts[k][0], pts[k][1]);
                let Some(s) = dsm else { return g };
                // Median of the first returns over the end's 10 m.
                let mut v: Vec<f64> = (0..pts.len()).filter(|&q| dist(pts[q], pts[k]) <= 10.0).map(|q| s.sample(pts[q][0], pts[q][1])).filter(|h| h.is_finite()).collect();
                v.sort_by(|a, b| a.total_cmp(b));
                match v.get(v.len() / 2) {
                    Some(&top) if top - g > 3.0 => top,
                    _ => g,
                }
            };
            let (y0, y1) = (end(0), end(pts.len() - 1));
            let total = line::length(&pts);
            let mut acc = 0.0;
            let mut p3 = Vec::new();
            for (k, p) in pts.iter().enumerate() {
                if k > 0 {
                    acc += dist(pts[k - 1], *p);
                }
                p3.push([p[0], y0 + (y1 - y0) * acc / total.max(1e-9), p[1]]);
            }
            out.push(Scenery { kind: scenery::VIADUCT, pts: p3, half, height: 2.0, ends: None });
        }
        if w.tag("tunnel").is_some_and(|b| b != "no" && b != "culvert") {
            for (a, b) in [(w.pts[0], w.pts[1]), (w.pts[w.pts.len() - 1], w.pts[w.pts.len() - 2])] {
                if !inside(a) {
                    continue;
                }
                let d = dist(a, b).max(1e-9);
                let into = [a[0] + (b[0] - a[0]) / d, a[1] + (b[1] - a[1]) / d];
                let y = grid.sample(a[0], a[1]);
                out.push(Scenery { kind: scenery::PORTAL, pts: vec![[a[0], y, a[1]], [into[0], y, into[1]]], half, height: 6.5, ends: None });
            }
        }
    }
    out
}

/// The motorway's viaducts wholly beyond the terrain grid but within `reach` of it (seen
/// from the coast road across the valleys: drawn only in the far field), their decks
/// straight between the panorama's heights at their ends.
pub fn outer_viaducts(ways: &[Way], grid: &Grid, pano: &crate::lattice::Dense, reach: f64) -> Vec<Scenery> {
    let mut out = Vec::new();
    if pano.is_empty() {
        return out;
    }
    let inside = |p: P2| p[0] > grid.x0 + 2.0 && p[0] < grid.x_max() - 2.0 && p[1] > grid.z0 + 2.0 && p[1] < grid.z_max() - 2.0;
    let near = |p: P2| p[0] > grid.x0 - reach && p[0] < grid.x_max() + reach && p[1] > grid.z0 - reach && p[1] < grid.z_max() + reach;
    for w in ways {
        if !matches!(w.tag("highway"), Some("motorway" | "motorway_link" | "trunk")) || !w.tag("bridge").is_some_and(|b| b != "no") {
            continue;
        }
        let pts = line::resample(&w.pts, 5.0);
        if pts.len() < 2 || pts.iter().any(|p| inside(*p)) || !pts.iter().all(|p| near(*p)) {
            continue;
        }
        let lanes = w.tag("lanes").and_then(|l| l.parse::<f64>().ok()).unwrap_or(2.0);
        let half = 0.5 * lanes * 3.75 + 1.5;
        let (y0, y1) = (pano.sample(pts[0][0], pts[0][1]), pano.sample(pts[pts.len() - 1][0], pts[pts.len() - 1][1]));
        let total = line::length(&pts).max(1e-9);
        let mut acc = 0.0;
        let mut p3 = Vec::new();
        for (k, p) in pts.iter().enumerate() {
            if k > 0 {
                acc += dist(pts[k - 1], *p);
            }
            p3.push([p[0], y0 + (y1 - y0) * acc / total, p[1]]);
        }
        out.push(Scenery { kind: scenery::VIADUCT, pts: p3, half, height: 2.0, ends: None });
    }
    out
}

/// Railway bridges over the streets of a drivable area (`over(p)`: a point of the bridge
/// lies over a street): a deck of the railway's width, straight between the railway's
/// height at its ends (the first returns there when they stand over 3 m above the bare
/// earth, else the bare earth: the embankment), as scenery (the car passes under it).
/// Returns the decks and, per deck: the lowest clearance over the street below it from the
/// ends' line [m], the change applied, the clearance the lidar shows over the street, the
/// street's OSM maxheight, and which was used (`street_y(p)`: the street surface at p, if p
/// is on one).
/// A railway deck's clearance report: way id, clearance from the ends' line, lift, lidar
/// (surface model) clearance, OSM maxheight, the source used, rail level and street level.
pub type RailClearance = (u64, f64, f64, Option<f64>, Option<f64>, &'static str, Option<f64>, Option<f64>);

pub fn rail_bridges(ways: &[Way], grid: &Grid, dsm: Option<&super::input::Dem>, over: &dyn Fn(P2) -> bool, street_y: &dyn Fn(P2) -> Option<f64>) -> (Vec<Scenery>, Vec<RailClearance>) {
    const DEPTH: f64 = 1.0;
    let mut out = Vec::new();
    let mut clear = Vec::new();
    for w in ways {
        if w.tag("railway") != Some("rail") || !w.tag("bridge").is_some_and(|b| b != "no") {
            continue;
        }
        let pts = line::resample(&w.pts, 1.0);
        if pts.len() < 2 || !pts.iter().any(|p| over(*p)) {
            continue;
        }
        let end = |k: usize| {
            let g = grid.sample(pts[k][0], pts[k][1]);
            let Some(s) = dsm else { return g };
            let mut v: Vec<f64> = (0..pts.len()).filter(|&q| dist(pts[q], pts[k]) <= 3.0).map(|q| s.sample(pts[q][0], pts[q][1])).filter(|h| h.is_finite()).collect();
            v.sort_by(|a, b| a.total_cmp(b));
            match v.get(v.len() / 2) {
                Some(&top) if top - g > 3.0 => top,
                _ => g,
            }
        };
        let (y0, y1) = (end(0), end(pts.len() - 1));
        let total = line::length(&pts).max(1e-9);
        let mut acc = 0.0;
        let mut p3 = Vec::new();
        let mut low = f64::INFINITY;
        for (k, p) in pts.iter().enumerate() {
            if k > 0 {
                acc += dist(pts[k - 1], *p);
            }
            let y = y0 + (y1 - y0) * acc / total;
            if let Some(sy) = street_y(*p) {
                low = low.min(y - DEPTH - sy);
            }
            p3.push([p[0], y, p[1]]);
        }
        // The clearance over the street: the lidar's first return over the street under the
        // deck is the deck's top (median over the street points, when it gives 2.2 to 8 m);
        // else the street's OSM `maxheight` (the sign's height: the deck that much above it);
        // else at least `MIN_CLEAR` (the ends' line raised to it).
        const MIN_CLEAR: f64 = 3.0;
        let under: Vec<(usize, f64)> = pts.iter().enumerate().filter_map(|(k, p)| street_y(*p).map(|sy| (k, sy))).collect();
        let lidar = dsm.and_then(|d| {
            let mut c: Vec<f64> = under.iter().map(|&(k, sy)| d.sample(pts[k][0], pts[k][1]) - DEPTH - sy).filter(|c| c.is_finite()).collect();
            c.sort_by(|a, b| a.total_cmp(b));
            c.get(c.len() / 2).copied().filter(|c| (2.2..=8.0).contains(c))
        });
        let sign = under
            .iter()
            .filter_map(|&(k, _)| {
                ways.iter()
                    .filter(|v| v.tag("highway").is_some())
                    .filter_map(|v| Some((v, v.tag("maxheight")?.trim_end_matches(" m").parse::<f64>().ok()?)))
                    .filter(|(v, _)| v.pts.windows(2).any(|e| super::features::seg_dist(e[0], e[1], pts[k]) < 4.0))
                    .map(|(_, h)| h)
                    .next()
            })
            .fold(None, |a: Option<f64>, h| Some(a.map_or(h, |a| a.min(h))));
        // Else the rail level: the ground model along the track 4-30 m beyond both ends
        // (the embankment, median), less a 0.9 m deck, over the street under it.
        const RAIL_DECK: f64 = 0.9;
        let (pa, pb) = (pts[0], pts[pts.len() - 1]);
        let lt = dist(pa, pb).max(1e-9);
        let tng = [(pb[0] - pa[0]) / lt, (pb[1] - pa[1]) / lt];
        let mut rail: Vec<f64> = (4..=30)
            .step_by(2)
            .flat_map(|u| [[pa[0] - u as f64 * tng[0], pa[1] - u as f64 * tng[1]], [pb[0] + u as f64 * tng[0], pb[1] + u as f64 * tng[1]]])
            .filter(|p| !over(*p))
            .map(|p| grid.sample(p[0], p[1]))
            .collect();
        rail.sort_by(|a, b| a.total_cmp(b));
        let rail = rail.get(rail.len() / 2).copied();
        let mut sy: Vec<f64> = under.iter().map(|&(_, y)| y).collect();
        sy.sort_by(|a, b| a.total_cmp(b));
        let street_mid = sy.get(sy.len() / 2).copied();
        let by_rail = match (rail, street_mid) {
            (Some(r), Some(s)) => Some(r - RAIL_DECK - s).filter(|c| (2.2..=8.0).contains(c)),
            _ => None,
        };
        let (target, from) = match (lidar, by_rail, sign) {
            (Some(c), _, _) => (c, "lidar over the street"),
            (None, Some(c), _) => (c + RAIL_DECK - DEPTH, "rail level from the lidar ground model"),
            (None, None, Some(h)) => (h + 0.1, "OSM maxheight"),
            _ => (low.max(MIN_CLEAR), "at least 3 m (guessed)"),
        };
        let lift = if low.is_finite() { target - low } else { 0.0 };
        for q in &mut p3 {
            q[1] += lift;
        }
        // One straight slab from end to end (the way's 1 m points wander by a few
        // decimetres: drawn through them the deck was a row of slabs at odd angles). The
        // heights were already on the straight line between the ends.
        let p3 = vec![p3[0], p3[p3.len() - 1]];
        out.push(Scenery { kind: scenery::VIADUCT, pts: p3, half: 2.6, height: DEPTH, ends: None });
        clear.push((w.id, low, lift, lidar, sign, from, rail, street_mid));
    }
    (out, clear)
}

/// The railway decks over the village streets (`rail_bridges`: straight two-point decks)
/// that stand side by side, a double track's two decks over one street: groups of
/// indices (each deck in one group; most alone). Side by side: parallel within 18 degrees,
/// overlapping along their lines, at most 4 m apart edge to edge.
pub fn deck_groups(decks: &[Scenery]) -> Vec<Vec<usize>> {
    let n = decks.len();
    let mut group: Vec<usize> = (0..n).collect();
    let frame = |d: &Scenery| {
        let (a, b) = ([d.pts[0][0], d.pts[0][2]], [d.pts[d.pts.len() - 1][0], d.pts[d.pts.len() - 1][2]]);
        let l = dist(a, b).max(1e-9);
        (a, b, [(b[0] - a[0]) / l, (b[1] - a[1]) / l], l)
    };
    for i in 0..n {
        for j in i + 1..n {
            let (a, _, u, l) = frame(&decks[i]);
            let (c, e, v, _) = frame(&decks[j]);
            if (u[0] * v[0] + u[1] * v[1]).abs() < 0.95 {
                continue;
            }
            let m = [0.5 * (c[0] + e[0]) - a[0], 0.5 * (c[1] + e[1]) - a[1]];
            let lat = (m[0] * -u[1] + m[1] * u[0]).abs();
            let (s0, s1) = {
                let p = |q: P2| (q[0] - a[0]) * u[0] + (q[1] - a[1]) * u[1];
                (p(c).min(p(e)), p(c).max(p(e)))
            };
            if lat - decks[i].half - decks[j].half <= 4.0 && s1 > 0.0 && s0 < l {
                let (gi, gj) = (group[i], group[j]);
                for g in group.iter_mut() {
                    if *g == gj {
                        *g = gi;
                    }
                }
            }
        }
    }
    let mut out: Vec<Vec<usize>> = Vec::new();
    for i in 0..n {
        match out.iter_mut().find(|g| group[g[0]] == group[i]) {
            Some(g) => g.push(i),
            None => out.push(vec![i]),
        }
    }
    out
}

/// One deck under the decks of a group (`deck_groups`): straight, along the first deck's
/// line, from the earliest start to the latest end, as wide as all of them, its top at
/// each end their mean top there. (A group of one: that deck.)
pub fn merge_decks(decks: &[Scenery], g: &[usize]) -> Scenery {
    let d0 = &decks[g[0]];
    if g.len() == 1 {
        return d0.clone();
    }
    let (a, b) = ([d0.pts[0][0], d0.pts[0][2]], [d0.pts[d0.pts.len() - 1][0], d0.pts[d0.pts.len() - 1][2]]);
    let l = dist(a, b).max(1e-9);
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let nm = [-u[1], u[0]];
    let (mut s0, mut s1, mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    // (per deck: along and across the first deck's line, its top at its ends)
    let mut lines: Vec<(f64, f64, f64, f64)> = Vec::new();
    for &k in g {
        let d = &decks[k];
        let (p, q) = (d.pts[0], d.pts[d.pts.len() - 1]);
        let al = |r: [f64; 3]| (r[0] - a[0]) * u[0] + (r[2] - a[1]) * u[1];
        let ac = |r: [f64; 3]| (r[0] - a[0]) * nm[0] + (r[2] - a[1]) * nm[1];
        let (sp, sq) = (al(p), al(q));
        let ((sp, yp), (sq, yq)) = if sp <= sq { ((sp, p[1]), (sq, q[1])) } else { ((sq, q[1]), (sp, p[1])) };
        s0 = s0.min(sp);
        s1 = s1.max(sq);
        let c = 0.5 * (ac(p) + ac(q));
        lo = lo.min(c - d.half);
        hi = hi.max(c + d.half);
        lines.push((sp, sq, yp, yq));
    }
    let y_at = |s: f64| {
        let v: Vec<f64> = lines.iter().map(|&(sp, sq, yp, yq)| yp + (yq - yp) * ((s - sp) / (sq - sp).max(1e-9)).clamp(0.0, 1.0)).collect();
        v.iter().sum::<f64>() / v.len() as f64
    };
    let c = 0.5 * (lo + hi);
    let pt = |s: f64| [a[0] + s * u[0] + c * nm[0], y_at(s), a[1] + s * u[1] + c * nm[1]];
    Scenery { kind: d0.kind, pts: vec![pt(s0), pt(s1)], half: 0.5 * (hi - lo), height: d0.height, ends: None }
}

/// A straight two-point deck at plan point p: the distance from its line less its half
/// width, and its top level at p's place along it.
pub fn deck_point(d: &Scenery, p: P2) -> (f64, f64) {
    let (a, b) = (d.pts[0], d.pts[d.pts.len() - 1]);
    let len2 = ((b[0] - a[0]).powi(2) + (b[2] - a[2]).powi(2)).max(1e-9);
    let u = (((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[2]) * (b[2] - a[2])) / len2).clamp(0.0, 1.0);
    (super::features::seg_dist([a[0], a[2]], [b[0], b[2]], p) - d.half, a[1] + u * (b[1] - a[1]))
}

// ---------------------------------------------------------------------------------------
// Road bridges side by side: one deck
// ---------------------------------------------------------------------------------------
//
// OSM tags every lane way of a junction's fan of ramps as its own bridge; built one by one
// they stood a few metres apart at different levels, each with its own parapets and
// abutments. Rule: bridges of different ribbons whose decks come within `GROUP_GAP` m of
// each other edge to edge (over at least 3 m, roughly parallel: within 30 degrees) at
// levels less than `GROUP_RISE` m apart are one structure (`road_bridge_groups`): their
// ends moved to two common lines across the group, one plane deck under all of them (the
// least-squares plane through their centre lines; each ribbon blended back to its own
// profile over up to `GROUP_BLEND` m beyond the ends), their inner deck edges widened to
// close the gaps between them, parapets only along the group's outer edges
// (`group_walls`), and the game draws one deck, one pair of abutments (`group_deck`).
// The route (road 0) is never moved: a group containing it is left as it is.

pub const GROUP_GAP: f64 = 3.0;
pub const GROUP_RISE: f64 = 1.5;
pub const GROUP_BLEND: f64 = 20.0;

/// A road bridge's centre line within its range: (point, unit tangent, height) per sample.
fn bridge_line(roads: &[crate::format::Road], st: &Structure) -> Vec<(P2, P2, f64)> {
    let ss = &roads[st.road as usize].samples;
    let tang = |i: usize| {
        let (a, b) = (ss[i.saturating_sub(1)].p, ss[(i + 1).min(ss.len() - 1)].p);
        let l = dist(a, b).max(1e-9);
        [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
    };
    // (the exact ends, interpolated between the samples, first and last)
    let end = |s: f64| {
        let i = ss.partition_point(|q| q.s <= s).clamp(1, ss.len() - 1) - 1;
        let (a, b) = (&ss[i], &ss[i + 1]);
        let f = ((s - a.s) / (b.s - a.s).max(1e-9)).clamp(0.0, 1.0);
        ([a.p[0] + f * (b.p[0] - a.p[0]), a.p[1] + f * (b.p[1] - a.p[1])], tang(i), a.y + f * (b.y - a.y))
    };
    let mut out = vec![end(st.s[0])];
    out.extend(ss.iter().enumerate().filter(|(_, q)| q.s > st.s[0] + 1e-6 && q.s < st.s[1] - 1e-6).map(|(i, q)| (q.p, tang(i), q.y)));
    out.push(end(st.s[1]));
    out
}

/// Groups of road bridges (indices into `structs`, two or more each) that stand side by
/// side as one structure (see the notes above).
pub fn road_bridge_groups(roads: &[crate::format::Road], structs: &[Structure]) -> Vec<Vec<usize>> {
    let br: Vec<usize> = (0..structs.len()).filter(|&k| structs[k].kind == StructKind::Bridge).collect();
    let lines: Vec<Vec<(P2, P2, f64)>> = br.iter().map(|&k| bridge_line(roads, &structs[k])).collect();
    let n = br.len();
    let mut group: Vec<usize> = (0..n).collect();
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (&structs[br[i]], &structs[br[j]]);
            if a.road == b.road || lines[i].len() < 2 || lines[j].len() < 2 {
                continue;
            }
            let reach = a.half[0].max(a.half[1]) + b.half[0].max(b.half[1]) + GROUP_GAP;
            let close = lines[i]
                .iter()
                .filter(|(p, t, y)| {
                    let best = lines[j]
                        .windows(2)
                        .map(|w| (super::features::seg_dist(w[0].0, w[1].0, *p), w))
                        .min_by(|x, y| x.0.total_cmp(&y.0));
                    let Some((d, w)) = best else { return false };
                    let (yq, tq) = (0.5 * (w[0].2 + w[1].2), w[0].1);
                    d <= reach && (y - yq).abs() < GROUP_RISE && (t[0] * tq[0] + t[1] * tq[1]).abs() > 0.866
                })
                .count();
            if close >= 3 {
                let (gi, gj) = (group[i], group[j]);
                for g in group.iter_mut() {
                    if *g == gj {
                        *g = gi;
                    }
                }
            }
        }
    }
    let mut out: Vec<(usize, Vec<usize>)> = Vec::new();
    for i in 0..n {
        match out.iter_mut().find(|(r, _)| *r == group[i]) {
            Some((_, g)) => g.push(br[i]),
            None => out.push((group[i], vec![br[i]])),
        }
    }
    out.into_iter().map(|(_, g)| g).filter(|g| g.len() > 1).collect()
}

/// The frame of a group: origin, unit axis (the members' mean direction), its right normal.
fn group_axis(roads: &[crate::format::Road], structs: &[Structure], g: &[usize]) -> (P2, P2, P2) {
    let (mut u, mut o, mut first): ([f64; 2], [f64; 2], Option<P2>) = ([0.0; 2], [0.0; 2], None);
    for &k in g {
        let l = bridge_line(roads, &structs[k]);
        let (a, b) = (l[0].0, l[l.len() - 1].0);
        let len = dist(a, b).max(1e-9);
        let mut t = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
        if let Some(f) = first {
            if t[0] * f[0] + t[1] * f[1] < 0.0 {
                t = [-t[0], -t[1]];
            }
        } else {
            first = Some(t);
        }
        u = [u[0] + len * t[0], u[1] + len * t[1]];
        o = [o[0] + 0.5 * (a[0] + b[0]), o[1] + 0.5 * (a[1] + b[1])];
    }
    let l = u[0].hypot(u[1]).max(1e-9);
    let u = [u[0] / l, u[1] / l];
    let o = [o[0] / g.len() as f64, o[1] / g.len() as f64];
    (o, u, [-u[1], u[0]])
}

/// One deck under a group of road bridges, as the game draws it: cross-sections square to
/// the group's axis every metre between its two end lines, each from the leftmost to the
/// rightmost deck edge of the members there.
#[derive(Clone, Debug)]
pub struct GroupDeck {
    pub o: P2,
    pub u: P2,
    pub nm: P2,
    /// (along the axis, left and right edge across it, mean centre-line height there)
    pub secs: Vec<(f64, [f64; 2], f64)>,
}

impl GroupDeck {
    pub fn at(&self, a: f64, v: f64) -> P2 {
        [self.o[0] + a * self.u[0] + v * self.nm[0], self.o[1] + a * self.u[1] + v * self.nm[1]]
    }
    pub fn along(&self, p: P2) -> (f64, f64) {
        let q = [p[0] - self.o[0], p[1] - self.o[1]];
        (q[0] * self.u[0] + q[1] * self.u[1], q[0] * self.nm[0] + q[1] * self.nm[1])
    }
}

/// Member `st`'s centre line where it crosses the line `a` along the group's axis: its
/// point, unit tangent, right normal, height and station (within its range).
fn member_at(roads: &[crate::format::Road], st: &Structure, o: P2, u: P2, a: f64, tol: f64) -> Option<(P2, P2, P2, f64, f64)> {
    let ss = &roads[st.road as usize].samples;
    let pr = |p: P2| (p[0] - o[0]) * u[0] + (p[1] - o[1]) * u[1];
    for i in 0..ss.len() - 1 {
        let (q0, q1) = (&ss[i], &ss[i + 1]);
        if q1.s < st.s[0] - tol - 1.0 || q0.s > st.s[1] + tol + 1.0 {
            continue;
        }
        let (f0, f1) = (pr(q0.p) - a, pr(q1.p) - a);
        if (f0 <= 0.0 && f1 >= 0.0) || (f0 >= 0.0 && f1 <= 0.0) {
            let f = if (f1 - f0).abs() < 1e-12 { 0.0 } else { -f0 / (f1 - f0) };
            let s = q0.s + f * (q1.s - q0.s);
            if s < st.s[0] - tol || s > st.s[1] + tol {
                continue;
            }
            let p = [q0.p[0] + f * (q1.p[0] - q0.p[0]), q0.p[1] + f * (q1.p[1] - q0.p[1])];
            let l = dist(q0.p, q1.p).max(1e-9);
            let t = [(q1.p[0] - q0.p[0]) / l, (q1.p[1] - q0.p[1]) / l];
            return Some((p, t, [-t[1], t[0]], q0.y + f * (q1.y - q0.y), s));
        }
    }
    None
}

/// The deck of a group (`road_bridge_groups`) from the baked ribbons and structures.
pub fn group_deck(roads: &[crate::format::Road], structs: &[Structure], g: &[usize]) -> GroupDeck {
    let (o, u, nm) = group_axis(roads, structs, g);
    let pr = |p: P2| (p[0] - o[0]) * u[0] + (p[1] - o[1]) * u[1];
    let (mut a0, mut a1) = (f64::INFINITY, f64::NEG_INFINITY);
    for &k in g {
        let l = bridge_line(roads, &structs[k]);
        for p in [l[0].0, l[l.len() - 1].0] {
            a0 = a0.min(pr(p));
            a1 = a1.max(pr(p));
        }
    }
    let n = ((a1 - a0) / 1.0).ceil().max(1.0) as usize;
    let mut secs = Vec::new();
    for k in 0..=n {
        let a = (a0 + 0.02) + (a1 - a0 - 0.04) * k as f64 / n as f64;
        let (mut lo, mut hi, mut ys, mut m) = (f64::INFINITY, f64::NEG_INFINITY, 0.0, 0);
        for &q in g {
            let st = &structs[q];
            let Some((p, t, nq, y, _)) = member_at(roads, st, o, u, a, 0.05) else { continue };
            let v = (p[0] - o[0]) * nm[0] + (p[1] - o[1]) * nm[1];
            let c = (t[0] * u[0] + t[1] * u[1]).abs().max(0.5);
            let (l, r) = if nq[0] * nm[0] + nq[1] * nm[1] >= 0.0 { (st.half[0], st.half[1]) } else { (st.half[1], st.half[0]) };
            lo = lo.min(v - l / c);
            hi = hi.max(v + r / c);
            ys += y;
            m += 1;
        }
        if m > 0 {
            secs.push((a, [lo, hi], ys / m as f64));
        }
    }
    GroupDeck { o, u, nm, secs }
}

/// Merge a group: common end lines, one plane deck, the inner edges widened. Changes the
/// members' samples (heights, gradients, crossfall) and structures (ranges, half widths,
/// piers); returns the report line.
pub fn merge_road_bridges(roads: &mut [crate::format::Road], structs: &mut Vec<Structure>, g: &mut Vec<usize>) -> String {
    let mut names = g.iter().map(|&k| format!("road {} s {:.0}-{:.0}", structs[k].road, structs[k].s[0], structs[k].s[1])).collect::<Vec<_>>().join(", ");
    if g.iter().any(|&k| structs[k].road == 0) {
        return format!("{names}: contains the route, left as it is");
    }
    // Ribbons running on the deck without a bridge of their own (a lane way of the fan
    // OSM does not tag as a bridge): members too, over the run of their centre line on it.
    {
        let gd = group_deck(roads, structs, g);
        let inside = |p: P2, y: f64| {
            let (a, v) = gd.along(p);
            if a < gd.secs[0].0 || a > gd.secs[gd.secs.len() - 1].0 {
                return false;
            }
            let sec = gd.secs.iter().min_by(|x, z| (x.0 - a).abs().total_cmp(&(z.0 - a).abs())).unwrap();
            v > sec.1[0] + 0.5 && v < sec.1[1] - 0.5 && (y - sec.2).abs() < GROUP_RISE
        };
        let on: Vec<u32> = g.iter().map(|&k| structs[k].road).collect();
        for ri in 1..roads.len() {
            if on.contains(&(ri as u32)) || structs.iter().any(|st| st.road == ri as u32 && st.kind != StructKind::Culvert && roads[ri].samples.iter().any(|q| q.s >= st.s[0] && q.s <= st.s[1] && inside(q.p, q.y))) {
                continue;
            }
            let ss = &roads[ri].samples;
            let mut i = 0;
            while i < ss.len() {
                if !inside(ss[i].p, ss[i].y) {
                    i += 1;
                    continue;
                }
                let j = (i..ss.len()).find(|&j| !inside(ss[j].p, ss[j].y)).unwrap_or(ss.len());
                if j - i >= 3 {
                    let m = (i + j) / 2;
                    structs.push(Structure { kind: StructKind::Bridge, road: ri as u32, s: [ss[i].s, ss[j - 1].s], half: [ss[m].hw[0] + 0.6, ss[m].hw[1] + 0.6], height: PARAPET, piers: vec![], name: String::new() });
                    g.push(structs.len() - 1);
                    names += &format!(", road {ri} s {:.0}-{:.0} (on the deck, untagged)", ss[i].s, ss[j - 1].s);
                }
                i = j;
            }
        }
    }
    let g: &[usize] = g;
    // Common end lines: square to the group's axis, through the members' mean end (the
    // axis follows the members' ranges: a few rounds, until the ends sit on the lines).
    let mut o = [0.0; 2];
    for _round in 0..6 {
    let (o_, u, _) = group_axis(roads, structs, g);
    o = o_;
    let pr = |p: P2| (p[0] - o[0]) * u[0] + (p[1] - o[1]) * u[1];
    let (mut a0, mut a1) = (0.0, 0.0);
    for &k in g {
        let l = bridge_line(roads, &structs[k]);
        let (x, y) = (pr(l[0].0), pr(l[l.len() - 1].0));
        a0 += x.min(y) / g.len() as f64;
        a1 += x.max(y) / g.len() as f64;
    }
    for &k in g {
        let st = structs[k].clone();
        let ss = &roads[st.road as usize].samples;
        let mut ends = st.s;
        let mut found: Vec<f64> = Vec::new();
        for a in [a0, a1] {
            // (the crossing of the line nearest the current ends, within 30 m of them)
            let wide = Structure { s: [st.s[0] - 30.0, st.s[1] + 30.0], ..st.clone() };
            let mut best: Option<f64> = None;
            for i in 0..ss.len() - 1 {
                if ss[i + 1].s < wide.s[0] || ss[i].s > wide.s[1] {
                    continue;
                }
                let (f0, f1) = (pr(ss[i].p) - a, pr(ss[i + 1].p) - a);
                if (f0 <= 0.0 && f1 >= 0.0) || (f0 >= 0.0 && f1 <= 0.0) {
                    let f = if (f1 - f0).abs() < 1e-12 { 0.0 } else { -f0 / (f1 - f0) };
                    let s = ss[i].s + f * (ss[i + 1].s - ss[i].s);
                    let near = |x: f64| st.s.iter().map(|e| (x - e).abs()).fold(f64::INFINITY, f64::min);
                    if best.is_none_or(|b| near(s) < near(b)) {
                        best = Some(s);
                    }
                }
            }
            if let Some(s) = best {
                found.push(s);
            }
        }
        if found.len() == 2 {
            ends = [found[0].min(found[1]), found[0].max(found[1])];
        } else if let Some(&s) = found.first() {
            // (which of the two ends the one line replaces: the one nearer it)
            let j = if (s - st.s[0]).abs() <= (s - st.s[1]).abs() { 0 } else { 1 };
            ends[j] = s;
        }
        if ends[1] > ends[0] + 2.0 {
            structs[k].s = ends;
            let len = ends[1] - ends[0];
            let np = if len > SPAN { (len / SPAN).ceil() as usize - 1 } else { 0 };
            structs[k].piers = (1..=np).map(|q| ends[0] + len * q as f64 / (np + 1) as f64).collect();
        }
    }
    }
    // The deck's crossfall held to `CROSS_MAX`: where the members' own profiles would put a
    // steeper plane across the group's axis, the two outer members' profiles are moved
    // towards each other by up to `CROSS_SHIFT` over the deck, eased back to their own over
    // `CROSS_EASE` m (or to their ends) either way.
    let cross = cross_hold(roads, structs, g);
    // The plane through the members' centre lines (least squares, about their centroid).
    let mut pts: Vec<[f64; 3]> = Vec::new();
    for &k in g {
        let st = &structs[k];
        for q in roads[st.road as usize].samples.iter().filter(|q| q.s >= st.s[0] && q.s <= st.s[1]) {
            pts.push([q.p[0], q.p[1], q.y]);
        }
    }
    let m = pts.len() as f64;
    let c = pts.iter().fold([0.0; 3], |a, p| [a[0] + p[0] / m, a[1] + p[1] / m, a[2] + p[2] / m]);
    let (mut sxx, mut sxz, mut szz, mut sxy, mut szy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for p in &pts {
        let (x, z, y) = (p[0] - c[0], p[1] - c[1], p[2] - c[2]);
        sxx += x * x;
        sxz += x * z;
        szz += z * z;
        sxy += x * y;
        szy += z * y;
    }
    let det = sxx * szz - sxz * sxz;
    let (gx, gz) = if det.abs() > 1e-9 { ((sxy * szz - szy * sxz) / det, (szy * sxx - sxy * sxz) / det) } else { (0.0, 0.0) };
    let plane = |p: P2| c[2] + gx * (p[0] - c[0]) + gz * (p[1] - c[1]);
    // The members' ribbons on the plane, blended back beyond the ends: the weight a
    // function of the place (the distance past the common end line along the group's
    // axis), the same for every member there, so ribbons overlapping beyond the deck stay
    // on one surface as far as their own profiles agreed (a weight per ribbon, by station,
    // left a lane diverging across the plane's fall a hump above its neighbour).
    let (ga_o, ga_u, _) = group_axis(roads, structs, g);
    let ga = |p: P2| (p[0] - ga_o[0]) * ga_u[0] + (p[1] - ga_o[1]) * ga_u[1];
    let (mut ga0, mut ga1) = (f64::INFINITY, f64::NEG_INFINITY);
    for &k in g {
        let l = bridge_line(roads, &structs[k]);
        for e in [l[0].0, l[l.len() - 1].0] {
            ga0 = ga0.min(ga(e));
            ga1 = ga1.max(ga(e));
        }
    }
    let mut moved = Vec::new();
    for &k in g {
        let st = structs[k].clone();
        let ss = &mut roads[st.road as usize].samples;
        let n = ss.len();
        let (s_first, s_last) = (ss[0].s, ss[n - 1].s);
        let l0 = GROUP_BLEND.min(st.s[0] - s_first - 2.0).max(0.0);
        let l1 = GROUP_BLEND.min(s_last - st.s[1] - 2.0).max(0.0);
        let mut worst = 0.0f64;
        let mut touched = Vec::new();
        for (i, q) in ss.iter_mut().enumerate() {
            let past = (ga0 - ga(q.p)).max(ga(q.p) - ga1).max(0.0);
            let w_place = smooth(1.0 - past / GROUP_BLEND);
            let w = if q.s >= st.s[0] && q.s <= st.s[1] {
                1.0
            } else if q.s < st.s[0] {
                // (a ribbon ending sooner: back on its own profile at its end)
                if l0 > 0.0 { w_place.min(if l0 < GROUP_BLEND { smooth(1.0 - (st.s[0] - q.s) / l0) } else { 1.0 }) } else { 0.0 }
            } else if l1 > 0.0 {
                w_place.min(if l1 < GROUP_BLEND { smooth(1.0 - (q.s - st.s[1]) / l1) } else { 1.0 })
            } else {
                0.0
            };
            if w <= 0.0 {
                continue;
            }
            let target = plane(q.p);
            let y = q.y + w * (target - q.y);
            worst = if (y - q.y).abs() > worst.abs() { y - q.y } else { worst };
            q.y = y;
            q.slope += w * ((gx * q.n[0] + gz * q.n[1]) - q.slope);
            q.crown *= 1.0 - w;
            touched.push(i);
        }
        // Gradients from the new heights.
        if let (Some(&i0), Some(&i1)) = (touched.first(), touched.last()) {
            let ys: Vec<(f64, f64)> = ss.iter().map(|q| (q.s, q.y)).collect();
            for i in i0.saturating_sub(1)..=(i1 + 1).min(n - 1) {
                let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
                if b > a {
                    ss[i].dy = (ys[b].1 - ys[a].1) / (ys[b].0 - ys[a].0);
                }
            }
        }
        moved.push(format!("road {} {:+.2} m", st.road, worst));
    }
    // The inner deck edges out to the neighbours' centre lines (not past their far edges).
    let orig: Vec<Structure> = structs.to_vec();
    let mut gaps = Vec::new();
    for &k in g {
        let st = &orig[k];
        let ss = &roads[st.road as usize].samples;
        for side in 0..2 {
            let sg = if side == 0 { -1.0 } else { 1.0 };
            let (mut need, mut lo, mut hi, mut any) = (0.0f64, 0.0f64, f64::INFINITY, false);
            for q in ss.iter().filter(|q| q.s >= st.s[0] + 0.5 && q.s <= st.s[1] - 0.5) {
                let far = [q.p[0] + sg * 20.0 * q.n[0], q.p[1] + sg * 20.0 * q.n[1]];
                // (the nearest neighbour on this side only)
                let nearest = g
                    .iter()
                    .filter(|&&k2| k2 != k)
                    .filter_map(|&k2| bridge_line(roads, &orig[k2]).windows(2).filter_map(|w| seg_cross(q.p, far, w[0].0, w[1].0)).map(|f| (f, k2)).min_by(|a, b| a.0.total_cmp(&b.0)))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|x| x.1);
                for &k2 in g.iter().filter(|&&k2| Some(k2) == nearest) {
                    let o2 = &orig[k2];
                    let l2 = bridge_line(roads, o2);
                    let hit = l2.windows(2).filter_map(|w| seg_cross(q.p, far, w[0].0, w[1].0).map(|f| (f * 20.0, w[0].0, w[0].1))).min_by(|a, b| a.0.total_cmp(&b.0));
                    let Some((d, p2, t2)) = hit else { continue };
                    if d - st.half[side] - o2.half[0].max(o2.half[1]) > GROUP_GAP + 1.0 {
                        continue;
                    }
                    let n2 = [-t2[1], t2[0]];
                    let left_of_q2 = (q.p[0] - p2[0]) * n2[0] + (q.p[1] - p2[1]) * n2[1] < 0.0;
                    let (near, farh) = if left_of_q2 { (o2.half[0], o2.half[1]) } else { (o2.half[1], o2.half[0]) };
                    any = true;
                    need = need.max(d);
                    lo = lo.max(d - near + 0.05);
                    hi = hi.min(d + farh - 0.3);
                }
            }
            if !any {
                continue;
            }
            // (just into the neighbour's deck: 0.3 m past its near edge, at most 10 m out;
            // the group's outline follows the widened edges, so a deck pushed out past the
            // neighbour's far edge only widens the outline there)
            let base = st.half[side];
            let _ = (need, hi);
            let h = (lo + 0.25).clamp(base, base + 10.0);
            if lo + 0.25 > base + 10.0 {
                gaps.push(format!("road {} {} side: {:.1} m open", st.road, if side == 0 { "left" } else { "right" }, lo + 0.25 - base - 10.0));
            }
            structs[k].half[side] = h;
        }
    }
    let matched = match_approaches(roads, structs, g);
    let grade = (gx * gx + gz * gz).sqrt();
    format!(
        "{names} at ({:.0}, {:.0}): one deck, ends on two common lines, plane at {:.1} % fall; level change {}; deck halves now {}{}",
        o[0],
        o[1],
        100.0 * grade,
        moved.join(", "),
        g.iter().map(|&k| format!("road {} [{:.1}, {:.1}]", structs[k].road, structs[k].half[0], structs[k].half[1])).collect::<Vec<_>>().join(", "),
        if gaps.is_empty() { String::new() } else { format!("; not closed: {}", gaps.join(", ")) },
    ) + &cross + &format!("; approaches on the ribbons they overlap: {matched}")
}

/// Largest crossfall of a group's deck plane across its axis (members' own profiles
/// permitting) and the target when it is steeper.
const CROSS_MAX: f64 = 0.05;
const CROSS_TARGET: f64 = 0.045;
/// Largest change of an outer member's profile for it [m], eased out over [m].
const CROSS_SHIFT: f64 = 0.2;
const CROSS_EASE: f64 = 30.0;
const CROSS_CLEAR: f64 = 16.0;

/// The plane fit of a group's members over their decks with the outer two members' heights
/// moved by `dy` (lowest across, highest across): (crossfall across the group's axis, the
/// two members' indices into `g`), or None with fewer than three members.
fn group_cross(roads: &[crate::format::Road], structs: &[Structure], g: &[usize], dy: [f64; 2]) -> Option<(f64, [usize; 2])> {
    if g.len() < 3 {
        return None;
    }
    let (_, u, _) = group_axis(roads, structs, g);
    let nn = [-u[1], u[0]];
    let decks = |k: usize| roads[structs[k].road as usize].samples.iter().filter(move |q| q.s >= structs[k].s[0] && q.s <= structs[k].s[1]);
    // (members by their mean place across the axis)
    let mut v: Vec<(f64, usize)> = Vec::new();
    for (j, &k) in g.iter().enumerate() {
        let (sum, n) = decks(k).fold((0.0, 0usize), |a, q| (a.0 + q.p[0] * nn[0] + q.p[1] * nn[1], a.1 + 1));
        if n > 0 {
            v.push((sum / n as f64, j));
        }
    }
    if v.len() < 3 {
        return None;
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let outer = [v[0].1, v[v.len() - 1].1];
    let mut pts: Vec<[f64; 3]> = Vec::new();
    for (j, &k) in g.iter().enumerate() {
        let off = if j == outer[0] { dy[0] } else if j == outer[1] { dy[1] } else { 0.0 };
        pts.extend(decks(k).map(|q| [q.p[0], q.p[1], q.y + off]));
    }
    let m = pts.len() as f64;
    let c = pts.iter().fold([0.0; 3], |a, p| [a[0] + p[0] / m, a[1] + p[1] / m, a[2] + p[2] / m]);
    let (mut sxx, mut sxz, mut szz, mut sxy, mut szy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for p in &pts {
        let (x, z, y) = (p[0] - c[0], p[1] - c[1], p[2] - c[2]);
        sxx += x * x;
        sxz += x * z;
        szz += z * z;
        sxy += x * y;
        szy += z * y;
    }
    let det = sxx * szz - sxz * sxz;
    if det.abs() < 1e-9 {
        return None;
    }
    let (gx, gz) = ((sxy * szz - szy * sxz) / det, (szy * sxx - sxy * sxz) / det);
    Some((gx * nn[0] + gz * nn[1], outer))
}

/// Holds a group deck's crossfall (see `CROSS_MAX`): moves the outer members' profiles and
/// says what it did.
fn cross_hold(roads: &mut [crate::format::Road], structs: &[Structure], g: &[usize]) -> String {
    let Some((c0, outer)) = group_cross(roads, structs, g, [0.0, 0.0]) else { return String::new() };
    if c0.abs() <= CROSS_MAX {
        return String::new();
    }
    // (the lowest member across rises where the plane falls towards it, the highest sinks)
    let target = c0.signum() * CROSS_TARGET;
    let mut dy = [0.0f64; 2];
    let mut c = c0;
    for _ in 0..12 {
        let (ca, _) = group_cross(roads, structs, g, [dy[0] + 0.01, dy[1] - 0.01]).unwrap();
        let rate = (ca - c) / 0.02;
        if rate.abs() < 1e-9 {
            break;
        }
        let step = (target - c) / rate;
        let d = (step).clamp(-CROSS_SHIFT, CROSS_SHIFT);
        dy = [(dy[0] + d).clamp(-CROSS_SHIFT, CROSS_SHIFT), (dy[1] - d).clamp(-CROSS_SHIFT, CROSS_SHIFT)];
        c = group_cross(roads, structs, g, dy).unwrap().0;
        if (c - target).abs() < 1e-4 {
            break;
        }
    }
    let mut out = Vec::new();
    for (e, &j) in outer.iter().enumerate() {
        let st = &structs[g[j]];
        let ss = &mut roads[st.road as usize].samples;
        let n = ss.len();
        let (first, last) = (ss[0].s, ss[n - 1].s);
        // (finished `CROSS_CLEAR` m short of the ribbon's end where 10 m of ease are left:
        // the junction patch there levels the end on the ribbon's own height, and a ribbon
        // still lifted inside it met the patch's surface in a kink of up to 0.13 m)
        let ease = |room: f64| if room - CROSS_CLEAR >= 10.0 { CROSS_EASE.min(room - CROSS_CLEAR) } else { CROSS_EASE.min(room) };
        let (l0, l1) = (ease(st.s[0] - first), ease(last - st.s[1]));
        let mut moved = Vec::with_capacity(n);
        for q in ss.iter_mut() {
            let w = if q.s < st.s[0] {
                if l0 > 0.0 { smooth(1.0 - (st.s[0] - q.s) / l0) } else { 0.0 }
            } else if q.s > st.s[1] {
                if l1 > 0.0 { smooth(1.0 - (q.s - st.s[1]) / l1) } else { 0.0 }
            } else {
                1.0
            };
            q.y += w * dy[e];
            moved.push(w > 0.0);
        }
        let ys: Vec<(f64, f64)> = ss.iter().map(|q| (q.s, q.y)).collect();
        for i in 0..n {
            let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
            if b > a && (moved[a] || moved[i] || moved[b]) {
                ss[i].dy = (ys[b].1 - ys[a].1) / (ys[b].0 - ys[a].0);
            }
        }
        out.push(format!("road {} {:+.2} m (eased over {:.0} / {:.0} m)", st.road, dy[e], l0, l1));
    }
    format!("; crossfall {:.1} % held to {:.1} %: {}", 100.0 * c0.abs(), 100.0 * c.abs(), out.join(", "))
}

/// How far from its deck a member's approach is fitted to the ribbons it overlaps [m].
const APPROACH: f64 = 70.0;

/// A ribbon's surface (asphalt level, no verge drop) at a point, if the point lies within
/// its formation (not past its ends): (height, distance beyond its asphalt edge).
fn ribbon_surface(ss: &[crate::format::RoadSample], p: P2) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64, f64)> = None;
    for j in 0..ss.len().saturating_sub(1) {
        let (a, b) = (&ss[j], &ss[j + 1]);
        let ab = [b.p[0] - a.p[0], b.p[1] - a.p[1]];
        let l2 = (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-12);
        let t = ((p[0] - a.p[0]) * ab[0] + (p[1] - a.p[1]) * ab[1]) / l2;
        if (j == 0 && t < -0.05) || (j + 2 == ss.len() && t > 1.05) {
            continue;
        }
        let t = t.clamp(0.0, 1.0);
        let c = [a.p[0] + t * ab[0], a.p[1] + t * ab[1]];
        let dd = dist(c, p);
        if best.is_some_and(|b| b.0 <= dd) || dd > 15.0 {
            continue;
        }
        let l = |x: f64, y: f64| x + (y - x) * t;
        let n = [l(a.n[0], b.n[0]), l(a.n[1], b.n[1])];
        let d = (p[0] - c[0]) * n[0] + (p[1] - c[1]) * n[1];
        let side = if d < 0.0 { 0 } else { 1 };
        if d.abs() > l(a.hw[side], b.hw[side]) + l(a.verge, b.verge) {
            best = Some((dd, f64::NAN, 0.0));
            continue;
        }
        // (centre height: cubic Hermite, as the terrain has it)
        let h = b.s - a.s;
        let (t2, t3) = (t * t, t * t * t);
        let yc = (2.0 * t3 - 3.0 * t2 + 1.0) * a.y + (t3 - 2.0 * t2 + t) * h * a.dy + (-2.0 * t3 + 3.0 * t2) * b.y + (t3 - t2) * h * b.dy;
        let y = yc - l(a.crown, b.crown) * ((d * d + 0.25).sqrt() - 0.5) + l(a.slope, b.slope) * d;
        best = Some((dd, y, d.abs() - l(a.hw[side], b.hw[side])));
    }
    best.filter(|b| b.1.is_finite()).map(|b| (b.1, b.2))
}

/// The members' approaches where they overlap lower-index ribbons (the fan of lanes the
/// deck carries, spreading out beyond it): each section off its deck fitted to the surface
/// it lies on there (least squares across its asphalt, its own surface weighing little
/// where nothing is under it), the change feathered along it and smoothed, so overlapping
/// ribbons share one surface: no steps where one's formation ends on the other's lane.
/// Lower-index ribbons first (the terrain's priority: the one whose surface is driven).
fn match_approaches(roads: &mut [crate::format::Road], structs: &[Structure], g: &[usize]) -> String {
    let mut order: Vec<usize> = g.to_vec();
    order.sort_by_key(|&k| (structs[k].road, k));
    let mut out = Vec::new();
    for &k in &order {
        let st = structs[k].clone();
        let r = st.road as usize;
        if r == 0 {
            continue;
        }
        // (the group's other ribbons of lower index: the fan of lanes; a junction patch
        // levels the ribbons' meeting with anything else)
        let mut masters: Vec<usize> = order.iter().map(|&k2| structs[k2].road as usize).filter(|&m| m < r).collect();
        masters.dedup();
        let zone = |s: f64| (s < st.s[0] && s > st.s[0] - APPROACH) || (s > st.s[1] && s < st.s[1] + APPROACH);
        if let Some((touched, worst)) = fit_to_masters(roads, r, &masters, &zone) {
            out.push(format!("road {} {touched} sections ({:+.2} m)", r, worst));
        }
    }
    if out.is_empty() { "none".into() } else { out.join(", ") }
}

/// Ribbon ends meeting at a node next to a bridge or tunnel end [m]: no junction patch can
/// level such a meeting (patches keep clear of structures: `junction::overlaps`).
const NODE_REACH: f64 = 18.0;
/// Around such a node the meeting ribbons take one plane up to `NODE_HOLD` m from it, eased
/// back to their own surfaces by `NODE_EASE` m [m].
const NODE_HOLD: f64 = 7.0;
const NODE_EASE: f64 = 16.0;

/// Nodes where three or more ribbons end within `NODE_REACH` of a structure (no junction
/// patch there): the sections of the meeting ribbons and of those passing within 12 m near the node are blended into one plane
/// (least squares through their surfaces within `NODE_HOLD` m, the structure's own ribbons,
/// tied to their deck, weighing 4 x): all of it within `NODE_HOLD` m, eased out by
/// `NODE_EASE` m (a structure's ribbon not within 3 m of its structure). Before, their own
/// crossfalls met in steps of up to 0.3 m between the drawn ribbons and in the physics'
/// composition.
pub fn match_nodes(roads: &mut [crate::format::Road], structs: &[Structure]) -> String {
    let ends: Vec<(usize, bool, P2)> = (1..roads.len())
        .flat_map(|r| {
            let ss = &roads[r].samples;
            [(r, false, ss[0].p), (r, true, ss[ss.len() - 1].p)]
        })
        .collect();
    let mut done = vec![false; ends.len()];
    let mut out = Vec::new();
    for e in 0..ends.len() {
        if done[e] {
            continue;
        }
        let node = ends[e].2;
        let members: Vec<usize> = (0..ends.len()).filter(|&f| dist(ends[f].2, node) < 1.0).collect();
        for &f in &members {
            done[f] = true;
        }
        if members.len() < 3 {
            continue;
        }
        // (the distance along ribbon r from s to its nearest structure end, if any)
        let to_structure = |r: usize, s: f64| structs.iter().filter(|st| st.road as usize == r).map(|st| if s < st.s[0] { st.s[0] - s } else if s > st.s[1] { s - st.s[1] } else { 0.0 }).fold(f64::INFINITY, f64::min);
        let at_structure = |r: usize, at_end: bool| {
            let ss = &roads[r].samples;
            to_structure(r, if at_end { ss[ss.len() - 1].s } else { ss[0].s }) < NODE_REACH
        };
        if !members.iter().any(|&f| at_structure(ends[f].0, ends[f].1)) {
            continue;
        }
        // (and the ribbons passing near it: the surface driven there is the first formation's)
        let mut rs: Vec<usize> = members.iter().map(|&f| ends[f].0).chain((1..roads.len()).filter(|&q| roads[q].samples.iter().any(|s| dist(s.p, node) < NODE_HOLD + 5.0))).collect();
        rs.sort();
        rs.dedup();
        // The plane: y = c0 + c1 (x - x0) + c2 (z - z0), weighted least squares.
        let mut m = [[0.0f64; 3]; 3];
        let mut v = [0.0f64; 3];
        for &r in &rs {
            let w = if structs.iter().any(|st| st.road as usize == r) { 4.0 } else { 1.0 };
            for q in &roads[r].samples {
                if dist(q.p, node) > NODE_HOLD {
                    continue;
                }
                let k = ((q.hw[0] + q.hw[1]) / 0.5).ceil().max(2.0) as usize;
                for j in 0..=k {
                    let d = -q.hw[0] + (q.hw[0] + q.hw[1]) * j as f64 / k as f64;
                    let y = q.y - q.crown * ((d * d + 0.25).sqrt() - 0.5) + q.slope * d;
                    let f = [1.0, q.p[0] + d * q.n[0] - node[0], q.p[1] + d * q.n[1] - node[1]];
                    for a in 0..3 {
                        for b in 0..3 {
                            m[a][b] += w * f[a] * f[b];
                        }
                        v[a] += w * f[a] * y;
                    }
                }
            }
        }
        let det3 = |m: &[[f64; 3]; 3]| m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        let dm = det3(&m);
        if dm.abs() < 1e-9 {
            continue;
        }
        let mut c = [0.0; 3];
        for (a, ca) in c.iter_mut().enumerate() {
            let mut mm = m;
            for row in 0..3 {
                mm[row][a] = v[row];
            }
            *ca = det3(&mm) / dm;
        }
        let mut fitted = Vec::new();
        for &r in &rs {
            let n = roads[r].samples.len();
            let mut worst = 0.0f64;
            let mut touched = Vec::new();
            for i in 0..n {
                let q = roads[r].samples[i];
                let dn = dist(q.p, node);
                let mut w = 1.0 - smooth((dn - NODE_HOLD) / (NODE_EASE - NODE_HOLD));
                if structs.iter().any(|st| st.road as usize == r) {
                    w *= smooth((to_structure(r, q.s) - 3.0) / 3.0);
                }
                if w <= 0.0 {
                    continue;
                }
                let yp = c[0] + c[1] * (q.p[0] - node[0]) + c[2] * (q.p[1] - node[1]);
                let sp = c[1] * q.n[0] + c[2] * q.n[1];
                let s = &mut roads[r].samples[i];
                let y = s.y + w * (yp - s.y);
                if (y - s.y).abs() > worst.abs() {
                    worst = y - s.y;
                }
                s.y = y;
                s.slope += w * (sp - s.slope);
                s.crown *= 1.0 - w;
                touched.push(i);
            }
            if touched.is_empty() {
                continue;
            }
            // (gradients from the new heights)
            let ys: Vec<(f64, f64)> = roads[r].samples.iter().map(|q| (q.s, q.y)).collect();
            let (lo, hi) = (touched[0].saturating_sub(1), (touched[touched.len() - 1] + 1).min(n - 1));
            for i in lo..=hi {
                let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
                if b > a {
                    roads[r].samples[i].dy = (ys[b].1 - ys[a].1) / (ys[b].0 - ys[a].0);
                }
            }
            fitted.push(format!("road {r} {} sections ({worst:+.2} m)", touched.len()));
        }
        out.push(format!("({:.1}, {:.1}) plane {:.2} m, {:.1} % fall: {}", node[0], node[1], c[0], 100.0 * c[1].hypot(c[2]), fitted.join(", ")));
    }
    if out.is_empty() { "none".into() } else { out.join("; ") }
}

/// Fit ribbon `r`'s sections where `zone(s)` holds to the surfaces of the `masters` it
/// overlaps (see `match_approaches`); the number of sections changed and the largest height
/// change, if any.
fn fit_to_masters(roads: &mut [crate::format::Road], r: usize, masters: &[usize], zone: &dyn Fn(f64) -> bool) -> Option<(usize, f64)> {
    let n = roads[r].samples.len();
    let mut y: Vec<f64> = roads[r].samples.iter().map(|q| q.y).collect();
    let mut sl: Vec<f64> = roads[r].samples.iter().map(|q| q.slope).collect();
    let mut wsm = vec![0.0f64; n];
    for pass in 0..4 {
        let ss = &roads[r].samples;
        let mut ty = y.clone();
        let mut tsl = sl.clone();
        let mut wc = vec![0.0f64; n];
        for i in 0..n {
            let q = &ss[i];
            if !zone(q.s) {
                continue;
            }
            let crown = q.crown * (1.0 - wsm[i]);
            let own = |d: f64| y[i] - crown * ((d * d + 0.25).sqrt() - 0.5) + sl[i] * d;
            let m = ((q.hw[0] + q.hw[1]) / 0.5).ceil().max(2.0) as usize;
            let (mut a11, mut a12, mut a22, mut b1, mut b2, mut cov) = (0.0, 0.0, 0.0, 0.0, 0.0, 0usize);
            for j in 0..=m {
                let d = -q.hw[0] + (q.hw[0] + q.hw[1]) * j as f64 / m as f64;
                let p = [q.p[0] + d * q.n[0], q.p[1] + d * q.n[1]];
                let under = masters.iter().find_map(|&mi| ribbon_surface(&roads[mi].samples, p).filter(|ym| (ym.0 - own(d)).abs() < 1.0));
                // (most where the other's asphalt ends: there the surface driven
                // passes from its ribbon to this one)
                let (w, v) = match under {
                    Some((ym, edge)) => {
                        cov += 1;
                        (0.1 + (-(edge / 0.6).powi(2)).exp(), ym)
                    }
                    None => (0.03, own(d)),
                };
                a11 += w;
                a12 += w * d;
                a22 += w * d * d;
                b1 += w * v;
                b2 += w * v * d;
            }
            if cov == 0 {
                continue;
            }
            let det = a11 * a22 - a12 * a12;
            if det.abs() < 1e-9 {
                continue;
            }
            ty[i] = (b1 * a22 - b2 * a12) / det;
            tsl[i] = (a11 * b2 - a12 * b1) / det;
            wc[i] = (3.0 * cov as f64 / (m + 1) as f64).min(1.0);
        }
        // (feathered along the ribbon: the widest coverage within 3 samples, averaged
        // over 4 either side)
        if pass == 0 {
            let mx: Vec<f64> = (0..n).map(|i| wc[i.saturating_sub(3)..(i + 4).min(n)].iter().cloned().fold(0.0, f64::max)).collect();
            wsm = (0..n)
                .map(|i| {
                    let w = &mx[i.saturating_sub(4)..(i + 5).min(n)];
                    w.iter().sum::<f64>() / w.len() as f64
                })
                .collect();
            for i in 0..n {
                if !zone(ss[i].s) {
                    wsm[i] = 0.0;
                }
            }
        }
        for i in 0..n {
            if wsm[i] > 0.0 {
                let w = if wc[i] > 0.0 { wsm[i] } else { 0.0 };
                y[i] += w * (ty[i] - y[i]);
                sl[i] += w * (tsl[i] - sl[i]);
            }
        }
        // (smoothed along it, the deck and the untouched ribbon held; not after the
        // last fit)
        if pass < 3 {
            for _ in 0..3 {
                let (y0, s0) = (y.clone(), sl.clone());
                for i in 1..n - 1 {
                    if wsm[i] > 0.0 && zone(ss[i].s) {
                        y[i] = 0.25 * y0[i - 1] + 0.5 * y0[i] + 0.25 * y0[i + 1];
                        sl[i] = 0.25 * s0[i - 1] + 0.5 * s0[i] + 0.25 * s0[i + 1];
                    }
                }
            }
        }
    }
    let ss = &mut roads[r].samples;
    let (mut worst, mut touched) = (0.0f64, 0usize);
    for i in 0..n {
        if wsm[i] > 0.0 {
            worst = if (y[i] - ss[i].y).abs() > worst.abs() { y[i] - ss[i].y } else { worst };
            ss[i].y = y[i];
            ss[i].slope = sl[i];
            ss[i].crown *= 1.0 - wsm[i];
            touched += 1;
        }
    }
    if touched > 0 {
        let ys: Vec<(f64, f64)> = ss.iter().map(|q| (q.s, q.y)).collect();
        for i in 0..n {
            let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
            if b > a && (wsm[a] > 0.0 || wsm[i] > 0.0 || wsm[b] > 0.0) {
                ss[i].dy = (ys[b].1 - ys[a].1) / (ys[b].0 - ys[a].0);
            }
        }
        return Some((touched, worst));
    }
    None
}

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The parapets of a group's deck: along its outer edges only. `level(p, y)`: the deck
/// level at p (near the height y).
pub fn group_walls(gd: &GroupDeck, level: &dyn Fn(P2, f64) -> f64) -> Vec<Wall> {
    let mut out = Vec::new();
    for side in 0..2 {
        let sg = if side == 0 { 1.0 } else { -1.0 };
        let mut w = Wall { pts: Vec::new(), foot: Vec::new(), top: Vec::new(), thick: 0.3, kind: wall::PARAPET };
        for (k, &(a, v, y)) in gd.secs.iter().enumerate() {
            if k % 2 == 1 && k + 1 != gd.secs.len() {
                continue;
            }
            let e = v[side];
            let p = gd.at(a, e + sg * 0.15);
            let f = level(gd.at(a, e + sg * 0.3), y);
            w.pts.push(p);
            w.foot.push(f);
            w.top.push(f + PARAPET);
        }
        if w.pts.len() >= 2 {
            out.push(w);
        }
    }
    out
}
