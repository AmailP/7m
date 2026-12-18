//! Steep shaped faces beside the streets held by retaining walls: where the ground
//! a road's embankment shaped (not the lidar's own) still stands steeper than 60 degrees
//! in the 10 m band beside a street (embankments that must fade out within 2-5 m, between
//! two roads or on the inside of a tight bend), a wall stands along the face; and two
//! village retaining walls whose ends face each other across a short gap of steep ground
//! (the corner of a junction cut into the hillside) are joined. The faces beside every
//! street; the wall ends joined only inside the scene's village areas and beside the
//! spec's named streets.

use super::line::P2;
use crate::format::{wall, Building, Wall};
use crate::terrain::SceneTerrain;

/// Faces steeper than this (rise over run; 60 degrees is 1.73) get a wall (some margin).
const STEEP: f64 = 1.6;
/// The band beside a street searched [m] (from 0.3 m past the edge, 0.5 m steps).
const BAND: usize = 20;
/// Wall ends joined across a gap of at most this [m].
const JOIN_GAP: f64 = 25.0;

fn seg_d(p: P2, a: P2, b: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
    let u = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
    (p[0] - a[0] - u * d[0]).hypot(p[1] - a[1] - u * d[1])
}

fn inside(poly: &[P2], p: P2) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

/// New walls for the steep faces and the joined wall ends, and the report.
pub fn walls(t: &SceneTerrain, walls: &[Wall], buildings: &[Building], in_village: &dyn Fn(P2) -> bool) -> (Vec<Wall>, Vec<String>) {
    let mut out: Vec<Wall> = Vec::new();
    let mut report = Vec::new();
    let streets: Vec<usize> = (0..t.road_count()).filter(|&r| t.is_street(r)).collect();
    if streets.is_empty() {
        return (out, report);
    }
    // --- Wall ends facing each other across a steep gap ---
    let mut joined = 0usize;
    let ends: Vec<(usize, bool, P2, f64)> = walls
        .iter()
        .enumerate()
        .filter(|(_, w)| wall::holds_ground(w.kind) && w.pts.len() >= 2)
        .flat_map(|(i, w)| {
            let n = w.pts.len();
            [(i, false, w.pts[0], w.top[0] - w.foot[0]), (i, true, w.pts[n - 1], w.top[n - 1] - w.foot[n - 1])]
        })
        .filter(|e| e.3 > 1.5 && in_village(e.2))
        .filter(|e| streets.iter().any(|&r| t.nearest_on(r, e.2[0], e.2[1]).is_some_and(|o| o.1.abs() < 12.0)))
        .collect();
    let mut used = vec![false; ends.len()];
    for a in 0..ends.len() {
        if used[a] {
            continue;
        }
        let best = (0..ends.len())
            .filter(|&b| b != a && !used[b] && ends[b].0 != ends[a].0)
            .map(|b| (b, (ends[b].2[0] - ends[a].2[0]).hypot(ends[b].2[1] - ends[a].2[1])))
            .filter(|x| x.1 > 1.0 && x.1 < JOIN_GAP)
            .min_by(|x, y| x.1.total_cmp(&y.1));
        let Some((b, len)) = best else { continue };
        let (pa, pb) = (ends[a].2, ends[b].2);
        let n = len.ceil() as usize;
        let pts: Vec<P2> = (0..=n).map(|k| {
            let f = k as f64 / n as f64;
            [pa[0] + f * (pb[0] - pa[0]), pa[1] + f * (pb[1] - pa[1])]
        }).collect();
        // Off the paving and the formations all along.
        if pts[1..n].iter().any(|p| t.patch_sdf(p[0], p[1]).is_some_and(|d| d.1 < 0.3) || t.owner_road(p[0], p[1]).is_some()) {
            continue;
        }
        // Not beside a main road (the SS113's own walls leave their gaps for the drives
        // and side roads off it): 6 m clear of its edge.
        let main_road_near = |p: &P2| {
            (0..t.road_count()).filter(|&r| !t.is_street(r)).any(|r| {
                t.nearest_on(r, p[0], p[1]).is_some_and(|o| {
                    let q = &t.samples(r)[(o.0.round().max(0.0) as usize).min(t.samples(r).len() - 1)];
                    o.1.abs() < q.hw[0].max(q.hw[1]) + 6.0
                })
            })
        };
        if pts.iter().any(main_road_near) {
            continue;
        }
        // The high side: the one with the higher ground 1.5 m off the middle.
        let dir = [(pb[0] - pa[0]) / len, (pb[1] - pa[1]) / len];
        let nrm = [-dir[1], dir[0]];
        let m = pts[n / 2];
        let g = |p: P2, s: f64, d: f64| t.ground_at(p[0] + s * d * nrm[0], p[1] + s * d * nrm[1]);
        let s = if g(m, 1.0, 1.5) >= g(m, -1.0, 1.5) { 1.0 } else { -1.0 };
        let top: Vec<f64> = pts.iter().map(|&p| g(p, s, 1.5).max(t.ground_at(p[0], p[1])) + 0.15).collect();
        let foot: Vec<f64> = pts.iter().map(|&p| g(p, -s, 0.5).min(t.ground_at(p[0], p[1])) - 0.2).collect();
        // (Only where the ground in the gap stands steep and high: a face to hold.)
        let high = top.iter().zip(&foot).filter(|(a, b)| *a - *b > 1.5).count();
        if high * 2 < pts.len() {
            continue;
        }
        // Tops in whole lifts of 1 m over the lower foot (a stepped wall), never under the ground.
        let top: Vec<f64> = top.iter().zip(&foot).map(|(&tp, &f)| f + ((tp - f) / 1.0).ceil()).collect();
        used[a] = true;
        used[b] = true;
        joined += 1;
        report.push(format!("  wall ends joined across a steep gap: ({:.1}, {:.1}) - ({:.1}, {:.1}), {len:.1} m, up to {:.1} m high", pa[0], pa[1], pb[0], pb[1], top.iter().zip(&foot).map(|(a, b)| a - b).fold(0.0, f64::max)));
        out.push(Wall { pts, foot, top, thick: 0.5, kind: wall::RETAINING });
    }
    // --- Steep shaped faces in the band beside the streets ---
    // (the buildings by the 60 m cell of their first corner, for `near` below)
    let mut by_corner: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    for (i, b) in buildings.iter().enumerate().filter(|(_, b)| !b.pts.is_empty()) {
        by_corner.entry(((b.pts[0][0] / 60.0).floor() as i64, (b.pts[0][1] / 60.0).floor() as i64)).or_default().push(i);
    }
    let mut faces = 0usize;
    let mut face_len = 0.0;
    for _pass in 0..3 {
        // Walls (not kerbs or bores) and footprint edges in a 4 m hash grid.
        let mut segs: Vec<(P2, P2)> = Vec::new();
        for w in walls.iter().chain(out.iter()) {
            if w.kind != wall::KERB && w.kind != wall::BORE {
                segs.extend(w.pts.windows(2).map(|p| (p[0], p[1])));
            }
        }
        for b in buildings {
            let n = b.pts.len();
            segs.extend((0..n).map(|i| (b.pts[i], b.pts[(i + 1) % n])));
        }
        let cell = |p: P2| ((p[0] / 4.0).floor() as i64, (p[1] / 4.0).floor() as i64);
        let mut grid: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
        for (i, (a, b)) in segs.iter().enumerate() {
            let (c0, c1) = (cell([a[0].min(b[0]) - 1.0, a[1].min(b[1]) - 1.0]), cell([a[0].max(b[0]) + 1.0, a[1].max(b[1]) + 1.0]));
            for x in c0.0..=c1.0 {
                for z in c0.1..=c1.1 {
                    grid.entry((x, z)).or_default().push(i);
                }
            }
        }
        let near = |p: P2| {
            grid.get(&cell(p)).is_some_and(|v| v.iter().any(|&i| seg_d(p, segs[i].0, segs[i].1) < 1.0))
                || {
                    // (the buildings whose first corner is within 60 m, from their 60 m cells;
                    // a cell more each way than that needs, against rounding at a cell edge)
                    let (cx, cz) = (((p[0] - 60.0) / 60.0).floor() as i64, ((p[1] - 60.0) / 60.0).floor() as i64);
                    (cx - 1..=cx + 3).any(|x| {
                        (cz - 1..=cz + 3).any(|z| {
                            by_corner.get(&(x, z)).is_some_and(|v| {
                                v.iter().any(|&i| {
                                    let b = &buildings[i];
                                    (b.pts[0][0] - p[0]).abs() < 60.0 && (b.pts[0][1] - p[1]).abs() < 60.0 && inside(&b.pts, p)
                                })
                            })
                        })
                    })
                }
        };
        let mut added = 0usize;
        for &ri in &streets {
            // (Every street, inside the village areas or not: a street's shaped bank is as
            // steep outside them, Via dei Mulini's 5 m down to the railway's ballast at
            // Cefalù's edge. Outside them not within 6 m of a main road's asphalt, as the
            // joined wall ends above: the main road's own walls leave their gaps there.)
            let ss = t.samples(ri);
            let outside = !ss.iter().any(|q| in_village(q.p));
            let main_near = |p: P2| outside && t.hits(p[0], p[1]).iter().flatten().any(|h| !t.is_street(h.road) && h.beyond == 0.0 && h.d.abs() < h.lat.asphalt(h.d) + 6.0);
            for side in [-1.0f64, 1.0] {
                // (station, offset of the face, low, high) of each steep step.
                let mut hits: Vec<(f64, f64, f64, f64)> = Vec::new();
                for (i, q) in ss.iter().enumerate() {
                    if q.flags & crate::format::flags::CLOSED != 0 || i < 2 || i + 2 >= ss.len() {
                        continue;
                    }
                    let k = if side < 0.0 { 0 } else { 1 };
                    let e = q.hw[k] + q.verge.max(q.kerb[k]);
                    let mut prev: Option<(P2, f64, f64)> = None;
                    for j in 0..=BAND {
                        let u = e + 0.3 + 0.5 * j as f64;
                        let (p, _, _) = t.road_point(ri, q.s, side * u);
                        if t.patch_sdf(p[0], p[1]).is_some() || t.owner_road(p[0], p[1]).is_some() || near(p) || main_near(p) {
                            prev = None;
                            continue;
                        }
                        let g = t.ground_at(p[0], p[1]);
                        if let Some((pp, gp, up)) = prev {
                            let run = (p[0] - pp[0]).hypot(p[1] - pp[1]).max(0.05);
                            let natural = (g - t.natural(p[0], p[1])).abs() < 0.05 && (gp - t.natural(pp[0], pp[1])).abs() < 0.05;
                            if (g - gp).abs() / run > STEEP && !natural {
                                hits.push((q.s, 0.5 * (u + up), g.min(gp), g.max(gp)));
                            }
                        }
                        prev = Some((p, g, u));
                    }
                }
                // Runs of consecutive stations, one wall each along the face (its offset
                // smoothed), 1 m past either end.
                hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
                // (A face: steps at neighbouring stations and offsets; two faces apart across
                // the band, one beyond the other, each get their own wall.)
                let mut runs: Vec<Vec<(f64, f64, f64, f64)>> = Vec::new();
                for h in hits {
                    let open = runs.iter_mut().rev().find(|r| {
                        let l = r.last().unwrap();
                        h.0 - l.0 <= 2.0 && (h.1 - l.1).abs() <= 2.0
                    });
                    match open {
                        Some(r) => {
                            if h.0 == r.last().unwrap().0 {
                                // (Several steps of one face at one station: the wall at the middle one, the whole rise.)
                                let l = r.last_mut().unwrap();
                                *l = (l.0, 0.5 * (l.1 + h.1), l.2.min(h.2), l.3.max(h.3));
                            } else {
                                r.push(h);
                            }
                        }
                        None => runs.push(vec![h]),
                    }
                }
                for r in runs {
                    let (s0, s1) = (r[0].0 - 1.0, r[r.len() - 1].0 + 1.0);
                    let at = |s: f64| {
                        let k = r.iter().enumerate().min_by(|a, b| (a.1 .0 - s).abs().total_cmp(&(b.1 .0 - s).abs())).unwrap().0;
                        r[k]
                    };
                    let n = ((s1 - s0) / 1.0).ceil().max(1.0) as usize;
                    let mut pts = Vec::new();
                    let mut foot = Vec::new();
                    let mut top = Vec::new();
                    for k in 0..=n {
                        let s = s0 + (s1 - s0) * k as f64 / n as f64;
                        let h = at(s);
                        let (p, _, _) = t.road_point(ri, s, side * h.1);
                        pts.push(p);
                        foot.push(h.2 - 0.2);
                        top.push(h.3 + 0.15);
                    }
                    face_len += s1 - s0;
                    faces += 1;
                    added += 1;
                    out.push(Wall { pts, foot, top, thick: 0.4, kind: wall::RETAINING });
                }
            }
        }
        if added == 0 {
            break;
        }
    }
    report.insert(0, format!("steep shaped faces beside the streets held by retaining walls: {faces} walls ({face_len:.0} m); {joined} pairs of wall ends joined across a steep gap"));
    (out, report)
}

/// Faces of shaped ground beside the route steeper than this (rise over run, 0.5 m lattice).
const FACE_STEEP: f64 = 3.0;
/// The lattice searched around each face found from the route [m].
const FACE_REACH: f64 = 12.0;

/// Abrupt faces of shaped ground beside the route held by retaining walls: where the ground
/// beside road 0 (off every formation and patch, not under a deck, not the lidar's own
/// cliff) falls more than 3 m per metre between neighbouring points 1 m apart along the road
/// (an embankment cut off at a bridge's end, a fill meeting a railway cutting, two roads'
/// slopes meeting), the faces on a 0.5 m lattice around it (12 m) are grouped by position
/// and the direction they fall; each group gets a wall along its middle line, its top 0.1 m
/// over the high ground, its foot 0.3 m under the low, carried on past either end while
/// 0.4 m or more stands (the top follows the high ground down: a tapered end). Not within
/// 12 m of a tunnel's ends (the portals' cuts are meant) nor along walls already there.
pub fn route_faces(t: &SceneTerrain, walls: &[Wall]) -> (Vec<Wall>, Vec<String>) {
    use crate::format::{flags, StructKind};
    use std::collections::{HashMap, HashSet};
    let mut out: Vec<Wall> = Vec::new();
    if t.road_count() == 0 {
        return (out, vec![]);
    }
    let ss = t.samples(0);
    let Some(s0) = ss.iter().find(|q| q.flags & flags::CLOSED == 0).map(|q| q.s) else { return (out, vec![]) };
    let s1 = ss.iter().rev().find(|q| q.flags & flags::CLOSED == 0).map_or(s0, |q| q.s);
    let tunnels: Vec<[f64; 2]> = t.gaps(0).iter().filter(|g| g.kind == StructKind::Tunnel).map(|g| g.s).collect();
    // A point of plain shaped ground: off the formations, patches and decks.
    let plain = |p: P2| {
        t.formation_gap(p[0], p[1]) > 0.2 && t.patch_sdf(p[0], p[1]).is_none() && (t.height_at(p[0], p[1]) - t.ground_at(p[0], p[1])).abs() < 0.05
    };
    // --- Seeds: the faces crossing lines at fixed offsets beside the route ---
    let mut seeds: Vec<P2> = Vec::new();
    let mut s = s0;
    while s + 1.0 <= s1 {
        if tunnels.iter().any(|g| s > g[0] - 12.0 && s < g[1] + 12.0) {
            s += 1.0;
            continue;
        }
        for side in [-1.0f64, 1.0] {
            let mut d = 0.5;
            while d <= 30.0 {
                let (p0, _, _) = t.road_point(0, s, side * d);
                let (p1, _, _) = t.road_point(0, s + 1.0, side * d);
                let run = (p1[0] - p0[0]).hypot(p1[1] - p0[1]).max(0.3);
                let g = (t.height_at(p1[0], p1[1]) - t.height_at(p0[0], p0[1])).abs() / run;
                if g > FACE_STEEP && plain(p0) && plain(p1) && (t.natural(p1[0], p1[1]) - t.natural(p0[0], p0[1])).abs() / run < FACE_STEEP {
                    seeds.push([0.5 * (p0[0] + p1[0]), 0.5 * (p0[1] + p1[1])]);
                }
                d += 0.5;
            }
        }
        s += 1.0;
    }
    // Walls already there (a 4 m hash grid of their segments).
    let segs: Vec<(P2, P2)> = walls.iter().filter(|w| w.kind != wall::KERB).flat_map(|w| w.pts.windows(2).map(|p| (p[0], p[1]))).collect();
    let cell = |p: P2| ((p[0] / 4.0).floor() as i64, (p[1] / 4.0).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, (a, b)) in segs.iter().enumerate() {
        let (c0, c1) = (cell([a[0].min(b[0]) - 2.0, a[1].min(b[1]) - 2.0]), cell([a[0].max(b[0]) + 2.0, a[1].max(b[1]) + 2.0]));
        for x in c0.0..=c1.0 {
            for z in c0.1..=c1.1 {
                grid.entry((x, z)).or_default().push(i);
            }
        }
    }
    let walled = |p: P2| grid.get(&cell(p)).is_some_and(|v| v.iter().any(|&i| seg_d(p, segs[i].0, segs[i].1) < 1.5));
    let holding: Vec<bool> = walls.iter().filter(|w| w.kind != wall::KERB).flat_map(|w| std::iter::repeat_n(wall::holds_ground(w.kind), w.pts.len().saturating_sub(1))).collect();
    let by_held = |p: P2| grid.get(&cell(p)).is_some_and(|v| v.iter().any(|&i| holding[i] && seg_d(p, segs[i].0, segs[i].1) < 2.5));
    // --- The faces on the lattice around the seeds ---
    const H: f64 = 0.5;
    let r = (FACE_REACH / H) as i64;
    let mut nodes: HashSet<(i64, i64)> = HashSet::new();
    for p in &seeds {
        let (ci, cj) = ((p[0] / H).round() as i64, (p[1] / H).round() as i64);
        for i in -r..=r {
            for j in -r..=r {
                nodes.insert((ci + i, cj + j));
            }
        }
    }
    let mut nodes: Vec<(i64, i64)> = nodes.into_iter().collect();
    nodes.sort_unstable();
    // (midpoint, high, low, unit direction of the fall)
    let mut faces: Vec<(P2, f64, f64, P2)> = Vec::new();
    for &(i, j) in &nodes {
        let a = [i as f64 * H, j as f64 * H];
        for dir in [[1.0, 0.0], [0.0, 1.0]] {
            let b = [a[0] + H * dir[0], a[1] + H * dir[1]];
            let (ha, hb) = (t.ground_at(a[0], a[1]), t.ground_at(b[0], b[1]));
            if (hb - ha).abs() / H <= FACE_STEEP || (t.natural(b[0], b[1]) - t.natural(a[0], a[1])).abs() / H >= FACE_STEEP {
                continue;
            }
            let m = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
            if !plain(a) || !plain(b) || walled(m) {
                continue;
            }
            let sg = if hb < ha { 1.0 } else { -1.0 };
            faces.push((m, ha.max(hb), ha.min(hb), [sg * dir[0], sg * dir[1]]));
        }
    }
    // Groups: faces within 1.1 m of each other falling within 60 degrees of each other.
    let n = faces.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], i: usize) -> usize {
        let mut i = i;
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut fgrid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (k, f) in faces.iter().enumerate() {
        fgrid.entry(((f.0[0]).floor() as i64, (f.0[1]).floor() as i64)).or_default().push(k);
    }
    for k in 0..n {
        let (ci, cj) = ((faces[k].0[0]).floor() as i64, (faces[k].0[1]).floor() as i64);
        for di in -1..=1 {
            for dj in -1..=1 {
                let Some(v) = fgrid.get(&(ci + di, cj + dj)) else { continue };
                for &l in v {
                    let (a, b) = (&faces[k], &faces[l]);
                    if l > k && (a.0[0] - b.0[0]).hypot(a.0[1] - b.0[1]) < 1.1 && a.3[0] * b.3[0] + a.3[1] * b.3[1] > 0.4 {
                        let (x, y) = (find(&mut parent, k), find(&mut parent, l));
                        parent[x.max(y)] = x.min(y);
                    }
                }
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut gi: HashMap<usize, usize> = HashMap::new();
    for k in 0..n {
        let root = find(&mut parent, k);
        let g = *gi.entry(root).or_insert_with(|| {
            groups.push(vec![]);
            groups.len() - 1
        });
        groups[g].push(k);
    }
    let mut total = 0.0;
    for g in groups.iter().filter(|g| g.len() >= 3) {
        // The group's fall and its line across it (u along the line, v down the fall).
        let (mut fx, mut fz, mut cx, mut cz) = (0.0, 0.0, 0.0, 0.0);
        for &k in g {
            fx += faces[k].3[0];
            fz += faces[k].3[1];
            cx += faces[k].0[0];
            cz += faces[k].0[1];
        }
        let fl = fx.hypot(fz).max(1e-9);
        let fall = [fx / fl, fz / fl];
        let along = [-fall[1], fall[0]];
        let c = [cx / g.len() as f64, cz / g.len() as f64];
        let uv = |p: P2| ((p[0] - c[0]) * along[0] + (p[1] - c[1]) * along[1], (p[0] - c[0]) * fall[0] + (p[1] - c[1]) * fall[1]);
        let at = |u: f64, v: f64| [c[0] + u * along[0] + v * fall[0], c[1] + u * along[1] + v * fall[1]];
        // 1 m bins along the line: the mean offset of the faces in each.
        let mut bins: std::collections::BTreeMap<i64, (f64, usize)> = std::collections::BTreeMap::new();
        for &k in g {
            let (u, v) = uv(faces[k].0);
            let e = bins.entry(u.round() as i64).or_insert((0.0, 0));
            e.0 += v;
            e.1 += 1;
        }
        let keys: Vec<i64> = bins.keys().copied().collect();
        let (b0, b1) = (keys[0], keys[keys.len() - 1]);
        if b1 - b0 < 2 {
            continue;
        }
        // (gaps in the line filled from the neighbours, then smoothed)
        let mut vs: Vec<Option<f64>> = (b0..=b1).map(|b| bins.get(&b).map(|e| e.0 / e.1 as f64)).collect();
        for k in 0..vs.len() {
            if vs[k].is_none() {
                let prev = (0..k).rev().find_map(|q| vs[q].map(|v| (q, v)));
                let next = (k + 1..vs.len()).find_map(|q| vs[q].map(|v| (q, v)));
                if let (Some((qa, va)), Some((qb, vb))) = (prev, next) {
                    vs[k] = Some(va + (vb - va) * (k - qa) as f64 / (qb - qa) as f64);
                }
            }
        }
        let vs: Vec<f64> = vs.into_iter().map(|v| v.unwrap_or(0.0)).collect();
        let vs: Vec<f64> = (0..vs.len()).map(|k| (vs[k.saturating_sub(1)] + 2.0 * vs[k] + vs[(k + 1).min(vs.len() - 1)]) / 4.0).collect();
        // One point of the wall: (position, foot, top), or None where nothing stands to hold.
        let point = |u: f64, v: f64| {
            let p = at(u, v);
            if !plain(p) || walled(p) {
                return None;
            }
            let hi = t.ground_at(at(u, v - 1.0)[0], at(u, v - 1.0)[1]).max(t.ground_at(p[0], p[1]));
            let lo = t.ground_at(at(u, v + 1.0)[0], at(u, v + 1.0)[1]).min(t.ground_at(p[0], p[1]));
            (hi - lo >= 0.4).then_some((p, lo - 0.3, hi + 0.1))
        };
        let mut pts: Vec<(P2, f64, f64)> = (b0..=b1).zip(&vs).filter_map(|(b, &v)| point(b as f64, v)).collect();
        if pts.len() < 3 {
            continue;
        }
        // A face falling along the route (across the slope beside it) only at a bridge's end
        // and reaching the route's formation (an embankment cut off at the abutment), or
        // carrying on a wall that holds ground already (a portal's or a wing wall). (Elsewhere
        // such a wall stood as a fin across the slope, the ground showing between it and its
        // neighbours.)
        let mid = pts[pts.len() / 2].0;
        if let Some((sm, _, yaw)) = t.nearest_on(0, mid[0], mid[1]) {
            let tan = [yaw.cos(), -yaw.sin()];
            if (fall[0] * tan[0] + fall[1] * tan[1]).abs() > std::f64::consts::FRAC_1_SQRT_2 {
                let at_bridge = t.gaps(0).iter().any(|g| g.kind == StructKind::Bridge && (sm - g.s[0]).abs().min((sm - g.s[1]).abs()) < 10.0);
                let reaches = pts.iter().any(|q| t.formation_gap(q.0[0], q.0[1]) < 3.0);
                if !(at_bridge && reaches) && !pts.iter().any(|q| by_held(q.0)) {
                    continue;
                }
            }
        }
        // Carried on past either end while it holds something (0.5 m steps, up to 6 m).
        for (end, step) in [(b0 as f64, -0.5), (b1 as f64, 0.5)] {
            let v = if step < 0.0 { vs[0] } else { vs[vs.len() - 1] };
            let mut ext = Vec::new();
            for k in 1..=12 {
                match point(end + step * k as f64, v) {
                    Some(q) => ext.push(q),
                    None => break,
                }
            }
            if step < 0.0 {
                ext.reverse();
                ext.extend(pts);
                pts = ext;
            } else {
                pts.extend(ext);
            }
        }
        // (the top's notches between the 1 m points filled: never under its neighbours' mean)
        let top: Vec<f64> = (0..pts.len()).map(|k| if k == 0 || k + 1 == pts.len() { pts[k].2 } else { pts[k].2.max(0.5 * (pts[k - 1].2 + pts[k + 1].2)) }).collect();
        let w = Wall { pts: pts.iter().map(|q| q.0).collect(), foot: pts.iter().map(|q| q.1).collect(), top, thick: 0.5, kind: wall::RETAINING };
        total += super::line::length(&w.pts);
        out.push(w);
    }
    let lattice_walls = out.len();
    // --- Drops at the formation's edge ---
    // The ground falling `EDGE_DROP` m or more within 1.5 m somewhere in the first 5 m past
    // the route's formation edge (the embankment cut away by a railway cutting beside it,
    // km 12.6): the lattice faces above miss it where the high ground is the formation's
    // margin or the face runs at a slant. A wall stands at the top of the steepest such
    // fall along every run of 3 m or more of such stations (1 m apart), its top 0.1 m over
    // the ground above it, its foot 0.3 m under the low ground, carried on past either end
    // while 0.4 m or more stands; not within 12 m of a tunnel's ends or 10 m of a bridge's,
    // nor along walls already there (those above included).
    let bridges: Vec<[f64; 2]> = t.gaps(0).iter().filter(|g| g.kind == StructKind::Bridge).map(|g| g.s).collect();
    let lattice: Vec<(P2, P2)> = out.iter().flat_map(|w| w.pts.windows(2).map(|p| (p[0], p[1]))).collect();
    // (at station s on `side`: the wall's point, the ground above it and the low ground)
    let edge = |s: f64, side: f64| -> Option<(P2, f64, f64)> {
        let at = |d: f64| t.road_point(0, s, side * d).0;
        let gd = |d: f64| {
            let q = at(d);
            t.ground_at(q[0], q[1])
        };
        let mut d = 1.0;
        while d < 30.0 && t.formation_gap(at(d)[0], at(d)[1]) < 0.0 {
            d += 0.1;
        }
        if d >= 30.0 {
            return None;
        }
        // (the steepest fall: from 0.3 m past k over the next 1.5 m)
        let mut best: Option<(f64, f64, f64)> = None;
        let mut k = 0.0;
        while k <= 5.0 {
            let hi = gd(d + k);
            let lo = [0.5, 1.0, 1.5].iter().map(|&j| gd(d + k + j)).fold(f64::INFINITY, f64::min);
            if best.is_none_or(|b| hi - lo > b.1 - b.2) {
                best = Some((k, hi, lo));
            }
            k += 0.25;
        }
        let (k, hi, lo) = best?;
        let p = at(d + k + 0.3);
        let (e, q) = (at(d + k), at(d + k + 1.5));
        let natural_drop = t.natural(e[0], e[1]) - t.natural(q[0], q[1]);
        let near_lattice = lattice.iter().any(|(a, b)| seg_d(p, *a, *b) < 2.5);
        (plain(e) && plain(q) && !walled(p) && !near_lattice && natural_drop < 0.5 * (hi - lo)).then_some((p, hi, lo))
    };
    let mut edge_len = 0.0;
    for side in [-1.0f64, 1.0] {
        let mut run: Vec<(P2, f64, f64)> = Vec::new();
        let mut s = s0;
        loop {
            let skip = s > s1 || tunnels.iter().any(|g| s > g[0] - 12.0 && s < g[1] + 12.0) || bridges.iter().any(|g| s > g[0] - 10.0 && s < g[1] + 10.0);
            let hit = if skip { None } else { edge(s, side).filter(|e| e.1 - e.2 >= EDGE_DROP) };
            match hit {
                Some(e) => run.push(e),
                None => {
                    if run.len() >= 4 {
                        // (carried on past either end while 0.4 m or more stands, 0.5 m steps)
                        let s_first = s - run.len() as f64;
                        let mut pts: Vec<(P2, f64, f64)> = Vec::new();
                        for k in (1..=12).map(|k| s_first - 0.5 * k as f64) {
                            match edge(k, side).filter(|e| e.1 - e.2 >= 0.4) {
                                Some(e) => pts.push(e),
                                None => break,
                            }
                        }
                        pts.reverse();
                        pts.extend(run.iter().copied());
                        for k in (0..12).map(|k| s - 1.0 + 0.5 * (k + 1) as f64) {
                            if k > s1 {
                                break;
                            }
                            match edge(k, side).filter(|e| e.1 - e.2 >= 0.4) {
                                Some(e) => pts.push(e),
                                None => break,
                            }
                        }
                        let w = Wall { pts: pts.iter().map(|q| q.0).collect(), foot: pts.iter().map(|q| q.2 - 0.3).collect(), top: pts.iter().map(|q| q.1 + 0.1).collect(), thick: 0.4, kind: wall::RETAINING };
                        edge_len += super::line::length(&w.pts);
                        out.push(w);
                    }
                    run.clear();
                }
            }
            if s > s1 {
                break;
            }
            s += 1.0;
        }
    }
    let report = vec![
        format!(
            "abrupt faces of shaped ground beside the route held by retaining walls: {} walls ({total:.0} m) from {} faces at {} points{}",
            lattice_walls,
            faces.len(),
            seeds.len(),
            out[..lattice_walls].iter().map(|w| format!(" ({:.0}, {:.0}) {:.1} m high", w.pts[w.pts.len() / 2][0], w.pts[w.pts.len() / 2][1], w.top.iter().zip(&w.foot).map(|(a, b)| a - b).fold(0.0, f64::max))).collect::<String>()
        ),
        format!(
            "drops at the route's formation edge held by retaining walls: {} walls ({edge_len:.0} m){}",
            out.len() - lattice_walls,
            out[lattice_walls..].iter().map(|w| format!(" ({:.0}, {:.0}) {:.1} m high", w.pts[w.pts.len() / 2][0], w.pts[w.pts.len() / 2][1], w.top.iter().zip(&w.foot).map(|(a, b)| a - b).fold(0.0, f64::max))).collect::<String>()
        ),
    ];
    (out, report)
}

/// The ground falling this much within 1.5 m of the route's formation edge gets a wall
/// there (`route_faces`) [m].
const EDGE_DROP: f64 = 2.5;
