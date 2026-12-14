//! Terraced groves on the hillside around a village: dry-stone terrace walls where the
//! lidar ground shows a riser between two flat treads, and olive and citrus groves on the
//! hillside benches (the treads above them and the other flat benches between slope
//! breaks).

use super::input::{Dem, Ortho};
use super::line::P2;
use crate::format::{wall, Building, Tree, Wall};
use crate::terrain::SceneTerrain;

/// A riser: ground falling 1-4 m over 6 m across it, steeper than 1:2 at it, the treads
/// 3 m either side flatter than 1:3.
const RISE: [f64; 2] = [1.0, 4.0];
const RISER_SLOPE: f64 = 0.5;
const TREAD_SLOPE: f64 = 0.33;
/// Shortest riser taken as a wall's start [m], and shortest wall kept once followed along
/// its riser [m].
const SEED_LEN: f64 = 4.0;
const MIN_LEN: f64 = 12.0;
/// A riser followed along the contour from a wall's ends while the ground there still
/// falls at least this steeply (rise over run) ...
const FOLLOW_SLOPE: f64 = 0.35;
/// ... and at least this much over 6 m across it [m]; up to this far each way [m].
const FOLLOW_DROP: f64 = 0.8;
const FOLLOW_MAX: f64 = 250.0;
/// Walls within this distance of a street are solid (`wall::RETAINING`), farther ones
/// drawn only (`wall::TERRACE`) [m].
const SOLID_NEAR: f64 = 10.0;

pub struct Terraces {
    pub walls: Vec<Wall>,
    pub trees: Vec<Tree>,
    /// Indices of the given trees standing in an orchard row (to be drawn as orchard trees).
    pub orchard: Vec<usize>,
    pub report: Vec<String>,
}

/// `within`: the hillside searched (around the village); `clear`: no wall or tree there
/// (streets, junctions, buildings and what stands close to them); `avoid`: no wall there
/// either (the railway's embankments).
#[allow(clippy::too_many_arguments)]
pub fn build(t: &SceneTerrain, dem: &Dem, ortho: &Ortho, bbox: [f64; 4], buildings: &[Building], trees: &[Tree], street_near: &dyn Fn(P2, f64) -> bool, avoid: &dyn Fn(P2) -> bool) -> Terraces {
    let mut out = Terraces { walls: Vec::new(), trees: Vec::new(), orchard: Vec::new(), report: Vec::new() };
    let c = dem.cell;
    let (i0, i1) = ((((bbox[0] - dem.x0) / c).floor().max(1.0)) as usize, (((bbox[1] - dem.x0) / c).ceil() as usize).min(dem.nx - 2));
    let (k0, k1) = ((((bbox[2] - dem.z0) / c).floor().max(1.0)) as usize, (((bbox[3] - dem.z0) / c).ceil() as usize).min(dem.nz - 2));
    if i1 <= i0 || k1 <= k0 {
        return out;
    }
    let grad = |x: f64, z: f64| {
        let e = c;
        [(dem.sample(x + e, z) - dem.sample(x - e, z)) / (2.0 * e), (dem.sample(x, z + e) - dem.sample(x, z - e)) / (2.0 * e)]
    };
    // Buildings as boxes (a 4 m margin).
    let bboxes: Vec<[f64; 4]> = buildings.iter().map(|b| b.pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |a, p| [a[0].min(p[0] - 4.0), a[1].max(p[0] + 4.0), a[2].min(p[1] - 4.0), a[3].max(p[1] + 4.0)])).collect();
    let near_building = |p: P2| bboxes.iter().any(|b| p[0] > b[0] && p[0] < b[1] && p[1] > b[2] && p[1] < b[3]);
    let (w, h) = (i1 - i0 + 1, k1 - k0 + 1);
    // Riser nodes: their downhill direction.
    let mut riser: Vec<Option<P2>> = vec![None; w * h];
    for k in 0..h {
        for i in 0..w {
            let p = [dem.x0 + (i0 + i) as f64 * c, dem.z0 + (k0 + k) as f64 * c];
            let g = grad(p[0], p[1]);
            let s = g[0].hypot(g[1]);
            if !s.is_finite() || s < RISER_SLOPE || s > 2.0 {
                continue;
            }
            let down = [-g[0] / s, -g[1] / s];
            let up_p = [p[0] - 3.0 * down[0], p[1] - 3.0 * down[1]];
            let dn_p = [p[0] + 3.0 * down[0], p[1] + 3.0 * down[1]];
            let (gu, gd) = (grad(up_p[0], up_p[1]), grad(dn_p[0], dn_p[1]));
            if gu[0].hypot(gu[1]) > TREAD_SLOPE || gd[0].hypot(gd[1]) > TREAD_SLOPE {
                continue;
            }
            let drop = dem.sample(up_p[0], up_p[1]) - dem.sample(dn_p[0], dn_p[1]);
            if !(RISE[0]..=RISE[1]).contains(&drop) {
                continue;
            }
            if near_building(p) || street_near(p, 4.0) || avoid(p) || t.patch_sdf(p[0], p[1]).is_some() || t.formation_gap(p[0], p[1]) < 6.0 {
                continue;
            }
            // (A road's cut or bank, mapped or not: asphalt on a tread in the orthophoto.)
            if [up_p, dn_p, [p[0] + 6.0 * down[0], p[1] + 6.0 * down[1]]].iter().any(|q| ortho.rgb(q[0], q[1]).is_some_and(super::measure::is_road_rgb)) {
                continue;
            }
            riser[k * w + i] = Some(down);
        }
    }
    // Components (8-connected, similar downhill direction), each a wall along its nodes
    // ordered across the slope.
    let mut seen = vec![false; w * h];
    let (mut n_walls, mut n_solid, mut len_all) = (0usize, 0usize, 0.0f64);
    let placed: Vec<[f64; 2]> = trees.iter().map(|t| [t.p[0] as f64, t.p[2] as f64]).collect();
    for start in 0..w * h {
        let Some(d0) = riser[start] else { continue };
        if seen[start] {
            continue;
        }
        let mut comp = Vec::new();
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(j) = stack.pop() {
            comp.push(j);
            let (i, k) = ((j % w) as i64, (j / w) as i64);
            for dk in -1..=1i64 {
                for di in -1..=1i64 {
                    let (a, b) = (i + di, k + dk);
                    if a < 0 || b < 0 || a >= w as i64 || b >= h as i64 {
                        continue;
                    }
                    let q = b as usize * w + a as usize;
                    if seen[q] {
                        continue;
                    }
                    if let Some(dq) = riser[q] {
                        if dq[0] * d0[0] + dq[1] * d0[1] > 0.7 {
                            seen[q] = true;
                            stack.push(q);
                        }
                    }
                }
            }
        }
        let pos = |j: usize| [dem.x0 + (i0 + j % w) as f64 * c, dem.z0 + (k0 + j / w) as f64 * c];
        let mean = comp.iter().fold([0.0, 0.0], |a, &j| [a[0] + riser[j].unwrap()[0], a[1] + riser[j].unwrap()[1]]);
        let ml = mean[0].hypot(mean[1]).max(1e-9);
        let down = [mean[0] / ml, mean[1] / ml];
        let along = [-down[1], down[0]];
        // Stations every 2 m along: the mean position across of the nodes there.
        let mut st: std::collections::BTreeMap<i64, (f64, f64, usize)> = std::collections::BTreeMap::new();
        for &j in &comp {
            let p = pos(j);
            let u = p[0] * along[0] + p[1] * along[1];
            let v = p[0] * down[0] + p[1] * down[1];
            let e = st.entry((u / 2.0).round() as i64).or_insert((0.0, 0.0, 0));
            e.0 += u;
            e.1 += v;
            e.2 += 1;
        }
        let pts: Vec<(f64, f64)> = st.values().map(|&(u, v, n)| (u / n as f64, v / n as f64)).collect();
        // Split where stations are more than 4 m apart.
        let mut runs: Vec<Vec<(f64, f64)>> = vec![Vec::new()];
        for q in pts {
            if let Some(&last) = runs.last().unwrap().last() {
                if q.0 - last.0 > 4.0 {
                    runs.push(Vec::new());
                }
            }
            runs.last_mut().unwrap().push(q);
        }
        for run in runs {
            if run.len() < 2 || run[run.len() - 1].0 - run[0].0 < SEED_LEN {
                continue;
            }
            // Smoothed across (3-point mean), the wall 1 m downhill of the riser's middle
            // (at the lower tread's edge: the slope of the 2 m ground rises behind it).
            let m = run.len();
            let line: Vec<P2> = (0..m)
                .map(|i| {
                    let lo = i.saturating_sub(1);
                    let hi = (i + 1).min(m - 1);
                    let v = run[lo..=hi].iter().map(|q| q.1).sum::<f64>() / (hi - lo + 1) as f64 + 1.0;
                    [run[i].0 * along[0] + v * down[0], run[i].0 * along[1] + v * down[1]]
                })
                .collect();
            if line.iter().any(|&p| near_building(p) || street_near(p, 3.0) || avoid(p)) {
                continue;
            }
            // Followed along the riser from both ends as far as it runs (the contour, not
            // a straight piece): 1 m steps, each put back across the slope onto the
            // steepest point within 1.5 m, while the ground there is still a riser.
            let line = {
                let follow = |from: P2, mut dir: P2, taken: &Vec<P2>| -> Vec<P2> {
                    let mut r = [from[0] - down[0], from[1] - down[1]];
                    let mut ext = Vec::new();
                    let mut went = 0.0;
                    while went < FOLLOW_MAX {
                        let q = [r[0] + dir[0], r[1] + dir[1]];
                        let g = grad(q[0], q[1]);
                        let sl = g[0].hypot(g[1]);
                        if !sl.is_finite() || sl < 0.2 {
                            break;
                        }
                        let dn = [-g[0] / sl, -g[1] / sl];
                        let best = (-6..=6)
                            .map(|k| {
                                let v = 0.25 * k as f64;
                                let p = [q[0] + v * dn[0], q[1] + v * dn[1]];
                                let gg = grad(p[0], p[1]);
                                (gg[0].hypot(gg[1]), p)
                            })
                            .max_by(|a, b| a.0.total_cmp(&b.0))
                            .unwrap();
                        let (sl, q) = best;
                        let g = grad(q[0], q[1]);
                        let gl = g[0].hypot(g[1]).max(1e-9);
                        let dn = [-g[0] / gl, -g[1] / gl];
                        let drop = dem.sample(q[0] - 3.0 * dn[0], q[1] - 3.0 * dn[1]) - dem.sample(q[0] + 3.0 * dn[0], q[1] + 3.0 * dn[1]);
                        let w = [q[0] + dn[0], q[1] + dn[1]];
                        if sl < FOLLOW_SLOPE || drop < FOLLOW_DROP || drop > RISE[1] + 1.0 || near_building(w) || street_near(w, 4.0) || avoid(w) || t.patch_sdf(w[0], w[1]).is_some() || t.formation_gap(w[0], w[1]) < 6.0 {
                            break;
                        }
                        // (another wall's riser already there: stop short of it)
                        if taken.iter().any(|o| (o[0] - w[0]).hypot(o[1] - w[1]) < 3.0) {
                            break;
                        }
                        // (the contour's direction, kept turning no more than 35 degrees a step)
                        let mut nd = [-dn[1], dn[0]];
                        if nd[0] * dir[0] + nd[1] * dir[1] < 0.0 {
                            nd = [-nd[0], -nd[1]];
                        }
                        if nd[0] * dir[0] + nd[1] * dir[1] < 0.82 {
                            break;
                        }
                        dir = nd;
                        r = q;
                        ext.push(w);
                        went += 1.0;
                    }
                    ext
                };
                let taken: Vec<P2> = out.walls.iter().flat_map(|w| w.pts.iter().copied()).collect();
                let m = line.len();
                let unit = |a: P2, b: P2| {
                    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
                    [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
                };
                let mut head = follow(line[0], unit(line[1], line[0]), &taken);
                let tail = follow(line[m - 1], unit(line[m - 2], line[m - 1]), &taken);
                head.reverse();
                head.extend(line.iter().copied());
                head.extend(tail);
                head
            };
            if line.windows(2).map(|q| (q[1][0] - q[0][0]).hypot(q[1][1] - q[0][1])).sum::<f64>() < MIN_LEN {
                continue;
            }
            // (each point's own downhill direction: the wall follows the contour)
            let down_at = |p: P2| {
                let g = grad(p[0], p[1]);
                let l = g[0].hypot(g[1]);
                if l > 1e-6 { [-g[0] / l, -g[1] / l] } else { down }
            };
            let foot: Vec<f64> = line.iter().map(|p| {
                let d = down_at(*p);
                t.ground_at(p[0] + 0.4 * d[0], p[1] + 0.4 * d[1]) - 0.2
            }).collect();
            let top: Vec<f64> = line.iter().map(|p| {
                let d = down_at(*p);
                t.ground_at(p[0] - 2.2 * d[0], p[1] - 2.2 * d[1]) + 0.15
            }).collect();
            if foot.iter().zip(&top).any(|(f, t)| !(t - f).is_finite()) {
                continue;
            }
            // (at least 0.6 m of stone where the riser is low)
            let top: Vec<f64> = foot.iter().zip(&top).map(|(f, t)| t.max(f + 0.6)).collect();
            let len: f64 = line.windows(2).map(|q| (q[1][0] - q[0][0]).hypot(q[1][1] - q[0][1])).sum();
            let solid = line.iter().any(|&p| street_near(p, SOLID_NEAR));
            n_walls += 1;
            n_solid += solid as usize;
            len_all += len;
            out.walls.push(Wall { pts: line, foot, top, thick: 0.5, kind: if solid { wall::RETAINING } else { wall::TERRACE } });
        }
    }
    out.report.push(format!(
        "terraces: {n_walls} dry-stone terrace walls from the lidar ground's risers ({len_all:.0} m; {n_solid} within {SOLID_NEAR} m of a street solid, the rest drawn only)"
    ));
    groves(&mut out, t, dem, ortho, [i0, i1, k0, k1], &near_building, buildings, &placed, street_near, avoid);
    out
}

/// Grove spacing [m] (olive groves 6-8 m apart) and the jitter either way [m].
const GROVE_STEP: f64 = 6.0;
const GROVE_JITTER: f64 = 0.5;
/// A bench: ground flatter than this (over 2 m either way) ...
const BENCH_FLAT: f64 = 0.25;
/// ... on a hillside: the mean fall over 8 m around steeper than this.
const BENCH_HILL: f64 = 0.2;
/// Smallest bench planted [m2].
const BENCH_MIN: f64 = 60.0;
/// Citrus on the benches within this distance of a house (the lowest, by the houses).
const CITRUS_NEAR: f64 = 30.0;

/// Olive and citrus groves on the hillside benches (the flat treads above the terrace walls
/// and the other benches the lidar ground shows between slope breaks): olive trees (kind
/// 6) every 6-8 m on a seeded jittered grid, citrus (kind 7) on the benches near houses;
/// not where the orthophoto shows bare ground, roofs or paving, not within 3 m of a street
/// edge, a junction or a formation, nor near buildings or another tree.
#[allow(clippy::too_many_arguments)]
fn groves(out: &mut Terraces, t: &SceneTerrain, dem: &Dem, ortho: &Ortho, ik: [usize; 4], near_building: &dyn Fn(P2) -> bool, buildings: &[Building], placed: &[[f64; 2]], street_near: &dyn Fn(P2, f64) -> bool, avoid: &dyn Fn(P2) -> bool) {
    let c = 2.0;
    let x0 = dem.x0 + ik[0] as f64 * dem.cell;
    let z0 = dem.z0 + ik[2] as f64 * dem.cell;
    let w = (((ik[1] - ik[0]) as f64 * dem.cell) / c) as usize;
    let h = (((ik[3] - ik[2]) as f64 * dem.cell) / c) as usize;
    let fall = |x: f64, z: f64, e: f64| ((dem.sample(x + e, z) - dem.sample(x - e, z)) / (2.0 * e)).hypot((dem.sample(x, z + e) - dem.sample(x, z - e)) / (2.0 * e));
    // Vegetation in the orthophoto (or no orthophoto there): not bare ground, roofs, paving.
    let vegetation = |p: P2| match ortho.rgb(p[0], p[1]) {
        None => true,
        Some(q) => {
            let (r, g, b) = (q[0], q[1], q[2]);
            let lum = (r + g + b) / 3.0;
            let green = g + 8.0 >= r && g > b + 4.0;
            !super::measure::is_road_rgb(q) && !(r > g + 25.0 && r > 110.0) && (green || lum < 95.0)
        }
    };
    let walls_poly: Vec<Vec<P2>> = out.walls.iter().map(|w| w.pts.clone()).collect();
    let bench_ok = |p: P2| {
        t.ground_at(p[0], p[1]) > 3.0
            && !near_building(p)
            && !street_near(p, 3.0)
            && !avoid(p)
            && t.patch_sdf(p[0], p[1]).is_none_or(|d| d.1 > 3.0)
            && t.formation_gap(p[0], p[1]) > 3.0
            && t.owner_road(p[0], p[1]).is_none()
    };
    let bench = |p: P2| fall(p[0], p[1], 2.0) < BENCH_FLAT && fall(p[0], p[1], 8.0) > BENCH_HILL && bench_ok(p);
    let mut wall_row = vec![0usize; walls_poly.len()];
    let mut mask = vec![false; w * h];
    for k in 0..h {
        for i in 0..w {
            mask[k * w + i] = bench([x0 + (i as f64 + 0.5) * c, z0 + (k as f64 + 0.5) * c]);
        }
    }
    // Benches: 8-connected components of the mask.
    let mut label = vec![u32::MAX; w * h];
    let mut comps: Vec<Vec<usize>> = Vec::new();
    for s in 0..w * h {
        if !mask[s] || label[s] != u32::MAX {
            continue;
        }
        let id = comps.len() as u32;
        let mut stack = vec![s];
        label[s] = id;
        let mut cells = Vec::new();
        while let Some(j) = stack.pop() {
            cells.push(j);
            let (i, k) = ((j % w) as i64, (j / w) as i64);
            for dk in -1..=1i64 {
                for di in -1..=1i64 {
                    let (a, b) = (i + di, k + dk);
                    if a < 0 || b < 0 || a >= w as i64 || b >= h as i64 {
                        continue;
                    }
                    let q = b as usize * w + a as usize;
                    if mask[q] && label[q] == u32::MAX {
                        label[q] = id;
                        stack.push(q);
                    }
                }
            }
        }
        comps.push(cells);
    }
    let big: Vec<bool> = comps.iter().map(|v| v.len() as f64 * c * c >= BENCH_MIN).collect();
    // Houses for the citrus rule.
    let centres: Vec<P2> = buildings.iter().map(|b| {
        let n = b.pts.len() as f64;
        [b.pts.iter().map(|p| p[0]).sum::<f64>() / n, b.pts.iter().map(|p| p[1]).sum::<f64>() / n]
    }).collect();
    let near_house = |p: P2| centres.iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < CITRUS_NEAR);
    let hash = |a: i64, b: i64, s: u64| {
        let mut x = (a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (b as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ s;
        x ^= x >> 31;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 29;
        (x >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut planted: Vec<P2> = Vec::new();
    let mut per_comp = vec![(0usize, 0usize); comps.len()];
    let (gx0, gz0) = ((x0 / GROVE_STEP).floor() as i64, (z0 / GROVE_STEP).floor() as i64);
    let (gx1, gz1) = (((x0 + w as f64 * c) / GROVE_STEP).ceil() as i64, ((z0 + h as f64 * c) / GROVE_STEP).ceil() as i64);
    for gz in gz0..=gz1 {
        for gx in gx0..=gx1 {
            let p = [(gx as f64 + 0.5 + (2.0 * hash(gx, gz, 1) - 1.0) * GROVE_JITTER / GROVE_STEP) * GROVE_STEP, (gz as f64 + 0.5 + (2.0 * hash(gx, gz, 2) - 1.0) * GROVE_JITTER / GROVE_STEP) * GROVE_STEP];
            let (i, k) = (((p[0] - x0) / c).floor(), ((p[1] - z0) / c).floor());
            if i < 0.0 || k < 0.0 || i >= w as f64 || k >= h as f64 {
                continue;
            }
            let j = k as usize * w + i as usize;
            if !mask[j] || !big[label[j] as usize] || !vegetation(p) {
                continue;
            }
            if placed.iter().chain(planted.iter()).any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 4.0) {
                continue;
            }
            let citrus = near_house(p);
            let y = t.ground_at(p[0], p[1]);
            let height = if citrus { 2.6 + 0.8 * hash(gx, gz, 3) } else { 3.2 + 1.4 * hash(gx, gz, 3) };
            out.trees.push(Tree { p: [p[0] as f32, y as f32, p[1] as f32], height: height as f32, kind: if citrus { 7 } else { 6 } });
            planted.push(p);
            let e = &mut per_comp[label[j] as usize];
            if citrus { e.1 += 1 } else { e.0 += 1 }
        }
    }
    // The tread above each terrace wall planted in regular rows along the wall (following
    // it, a tree every 5 m): one 2.5 m uphill of the wall, a second 6 m uphill where the
    // tread is that deep.
    for (wi, wp) in walls_poly.iter().enumerate() {
        if wp.len() < 2 {
            continue;
        }
        let mut along = 0.0;
        let mut next = 2.5;
        for seg in wp.windows(2) {
            let (a, b) = (seg[0], seg[1]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if l < 1e-6 {
                continue;
            }
            let d = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let n = [-d[1], d[0]];
            while next <= along + l {
                let f = next - along;
                let m = [a[0] + f * d[0], a[1] + f * d[1]];
                let sgn = if dem.sample(m[0] + 3.0 * n[0], m[1] + 3.0 * n[1]) > dem.sample(m[0] - 3.0 * n[0], m[1] - 3.0 * n[1]) { 1.0 } else { -1.0 };
                for off in [2.5, 6.0] {
                    let p = [m[0] + sgn * off * n[0], m[1] + sgn * off * n[1]];
                    let (i, kk) = (((p[0] - x0) / c).floor(), ((p[1] - z0) / c).floor());
                    if i < 0.0 || kk < 0.0 || i >= w as f64 || kk >= h as f64 {
                        continue;
                    }
                    let j = kk as usize * w + i as usize;
                    if !(fall(p[0], p[1], 1.5) < BENCH_FLAT + 0.15 && bench_ok(p)) || !vegetation(p) {
                        break;
                    }
                    if placed.iter().chain(planted.iter()).any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 3.5) {
                        continue;
                    }
                    let citrus = near_house(p);
                    let hh = hash((p[0] * 10.0) as i64, (p[1] * 10.0) as i64, 3);
                    let height = if citrus { 2.6 + 0.8 * hh } else { 3.2 + 1.4 * hh };
                    out.trees.push(Tree { p: [p[0] as f32, t.ground_at(p[0], p[1]) as f32, p[1] as f32], height: height as f32, kind: if citrus { 7 } else { 6 } });
                    planted.push(p);
                    if mask[j] {
                        let e = &mut per_comp[label[j] as usize];
                        if citrus { e.1 += 1 } else { e.0 += 1 }
                    } else {
                        wall_row[wi] += 1;
                    }
                }
                next += 5.0;
            }
            along += l;
        }
    }
    // The report: per terrace wall (the bench above it, within 10 m uphill of its middle),
    // then the other benches.
    let comp_of_wall: Vec<Option<usize>> = out.walls.iter().enumerate().map(|(wi, _)| {
        let pts = &walls_poly[wi];
        let m = pts[pts.len() / 2];
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        let n = [-(b[1] - a[1]), b[0] - a[0]];
        let l = n[0].hypot(n[1]).max(1e-9);
        let n = [n[0] / l, n[1] / l];
        // (The uphill side: higher ground.)
        let sgn = if dem.sample(m[0] + 3.0 * n[0], m[1] + 3.0 * n[1]) > dem.sample(m[0] - 3.0 * n[0], m[1] - 3.0 * n[1]) { 1.0 } else { -1.0 };
        (1..=10).find_map(|d| {
            let q = [m[0] + sgn * d as f64 * n[0], m[1] + sgn * d as f64 * n[1]];
            let (i, k) = (((q[0] - x0) / c).floor(), ((q[1] - z0) / c).floor());
            if i < 0.0 || k < 0.0 || i >= w as f64 || k >= h as f64 {
                return None;
            }
            let j = k as usize * w + i as usize;
            mask[j].then_some(label[j] as usize)
        })
    }).collect();
    let (olive, citrus) = per_comp.iter().fold((0, 0), |a, e| (a.0 + e.0, a.1 + e.1));
    let benches = per_comp.iter().filter(|e| e.0 + e.1 > 0).count();
    out.report.push(format!("groves: {olive} olive and {citrus} citrus trees on {benches} hillside benches (a {GROVE_STEP} m grid with {GROVE_JITTER} m jitter; citrus within {CITRUS_NEAR} m of a house)"));
    for (wi, cmp) in comp_of_wall.iter().enumerate() {
        let m = walls_poly[wi][walls_poly[wi].len() / 2];
        match cmp {
            Some(ci) => out.report.push(format!("  terrace wall {} at ({:.0}, {:.0}): bench of {:.0} m2 above it, {} olive, {} citrus (+ {} in the row along its tread off the bench)", wi + 1, m[0], m[1], comps[*ci].len() as f64 * c * c, per_comp[*ci].0, per_comp[*ci].1, wall_row[wi])),
            None => out.report.push(format!("  terrace wall {} at ({:.0}, {:.0}): no bench in the mask above it within 10 m; {} trees in the row along its tread", wi + 1, m[0], m[1], wall_row[wi])),
        }
    }
}
