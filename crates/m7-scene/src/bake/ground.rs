//! The ground: cleaned height grid (sea and holes filled), land cover, trees, railway and
//! minor roads.

use super::input::{Dem, Ortho, Way};
use super::line::{self, P2};
use crate::format::{Cover, CoverGrid, Grid, Line3, Tree};
use crate::terrain::SceneTerrain;
use m7_physics::Terrain;

/// Deterministic pseudo-random numbers (64-bit LCG, top bits).
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Coastline segments (land on the left of the way direction, OSM convention); closed
/// islets are skipped.
pub fn coastline(ways: &[Way]) -> Vec<[P2; 2]> {
    let mut segs = Vec::new();
    for w in ways {
        if w.tag("natural") == Some("coastline") && line::dist(w.pts[0], *w.pts.last().unwrap()) > 1.0 {
            for s in w.pts.windows(2) {
                segs.push([s[0], s[1]]);
            }
        }
    }
    segs
}

/// Signed distance to the coastline: positive on the sea side (right of the way).
pub fn sea_side(segs: &[[P2; 2]], p: P2) -> f64 {
    let mut best = (f64::INFINITY, 0.0);
    for s in segs {
        let d = [s[1][0] - s[0][0], s[1][1] - s[0][1]];
        let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
        let t = (((p[0] - s[0][0]) * d[0] + (p[1] - s[0][1]) * d[1]) / l2).clamp(0.0, 1.0);
        let q = [s[0][0] + t * d[0], s[0][1] + t * d[1]];
        let dist = line::dist(p, q);
        if dist < best.0 - 1e-9 {
            // Side: in the local frame (x east, z south) the 2-D cross product of the
            // direction and (p - start) is positive to the right of the direction when
            // looking down with north up (z grows downwards on the map).
            let c = d[0] * (p[1] - s[0][1]) - d[1] * (p[0] - s[0][0]);
            best = (dist, if c > 0.0 { dist } else { -dist });
        }
    }
    best.1
}

/// [`sea_side`] through a segment index: exact within a radius, else the side only.
pub struct SeaSide<'a> {
    segs: &'a [[P2; 2]],
    index: super::index::SegIndex,
}

impl<'a> SeaSide<'a> {
    pub fn new(segs: &'a [[P2; 2]]) -> SeaSide<'a> {
        SeaSide { segs, index: super::index::SegIndex::new(segs.iter().map(|s| vec![s[0], s[1]]).collect(), 64.0) }
    }

    /// Signed distance (positive on the sea side) if the coast is within r.
    pub fn near(&self, p: P2, r: f64) -> Option<f64> {
        let h = self.index.nearest(p, r)?;
        let s = self.segs[h.line];
        let d = [s[1][0] - s[0][0], s[1][1] - s[0][1]];
        let c = d[0] * (p[1] - s[0][1]) - d[1] * (p[0] - s[0][0]);
        Some(if c > 0.0 { h.d } else { -h.d })
    }

    /// Signed distance however far the coast is.
    pub fn far(&self, p: P2) -> f64 {
        for r in [250.0, 1000.0, 4000.0] {
            if let Some(v) = self.near(p, r) {
                return v;
            }
        }
        sea_side(self.segs, p)
    }
}

/// Fill the DEM: sea pixels (no data on the sea side of the coastline) get a seabed that
/// deepens away from the shore; other holes are filled smoothly from their edges.
/// Returns the grid and the sea mask.
pub fn clean_dem(dem: &Dem, coast: &[[P2; 2]], cop: Option<&super::panorama::Copernicus>) -> (Grid, Vec<bool>, usize, usize) {
    let (nx, nz) = (dem.nx, dem.nz);
    let mut h = dem.h.clone();
    let side = SeaSide::new(coast);
    // Side of the coast per 32 m block (only blocks with no-data pixels), for pixels too
    // far from the coast for the exact (depth-giving) query.
    const B: usize = 16;
    let (bx, bz) = (nx.div_ceil(B), nz.div_ceil(B));
    let mut block = vec![0.0f64; bx * bz];
    for kb in 0..bz {
        for ib in 0..bx {
            let any = (kb * B..((kb + 1) * B).min(nz)).any(|k| (ib * B..((ib + 1) * B).min(nx)).any(|i| !h[k * nx + i].is_finite()));
            if any && !coast.is_empty() {
                let p = [dem.x0 + ((ib * B) as f64 + B as f64 * 0.5) * dem.cell, dem.z0 + ((kb * B) as f64 + B as f64 * 0.5) * dem.cell];
                block[kb * bx + ib] = side.far(p);
            }
        }
    }
    let mut sea = vec![false; nx * nz];
    let mut holes = Vec::new();
    for k in 0..nz {
        for i in 0..nx {
            let idx = k * nx + i;
            if h[idx].is_finite() {
                continue;
            }
            let p = [dem.x0 + i as f64 * dem.cell, dem.z0 + k as f64 * dem.cell];
            let sd = if coast.is_empty() {
                -1.0
            } else {
                side.near(p, 200.0).unwrap_or_else(|| block[(k / B) * bx + i / B].signum() * 1000.0)
            };
            if sd > 0.0 {
                sea[idx] = true;
                h[idx] = -(0.5 + 0.05 * sd).min(8.0);
            } else {
                holes.push(idx);
            }
        }
    }
    // Land holes: start from the mean of valid neighbours, then relax (Jacobi).
    let n_holes = holes.len();
    let n_sea = sea.iter().filter(|s| **s).count();
    let mean_valid = {
        let v: Vec<f64> = h.iter().copied().filter(|x| x.is_finite()).collect();
        v.iter().sum::<f64>() / v.len().max(1) as f64
    };
    for &idx in &holes {
        h[idx] = f64::NAN;
    }
    // With the Copernicus model: fill the holes with it, carrying the lidar - Copernicus
    // difference in from the holes' edges (the fill below runs on that difference).
    let pos = |idx: usize| [dem.x0 + (idx % nx) as f64 * dem.cell, dem.z0 + (idx / nx) as f64 * dem.cell];
    let mut edge: Vec<(usize, f64)> = Vec::new();
    let mut hole_cop: Vec<f64> = Vec::new();
    let mean_valid = if let Some(c) = cop {
        let mut mark = vec![false; nx * nz];
        for &idx in &holes {
            let (i, k) = (idx % nx, idx / nx);
            for (di, dk) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let (ii, kk) = (i as i64 + di, k as i64 + dk);
                if ii >= 0 && kk >= 0 && (ii as usize) < nx && (kk as usize) < nz {
                    let j = kk as usize * nx + ii as usize;
                    if h[j].is_finite() && !mark[j] {
                        mark[j] = true;
                        edge.push((j, h[j]));
                    }
                }
            }
        }
        let ce = par_map(&edge.iter().map(|e| e.0).collect::<Vec<_>>(), |&j| { let p = pos(j); c.at(p[0], p[1]) });
        for (e, cv) in edge.iter().zip(&ce) {
            h[e.0] = e.1 - cv;
        }
        hole_cop = par_map(&holes, |&j| { let p = pos(j); c.at(p[0], p[1]) });
        0.0
    } else {
        mean_valid
    };
    let mut known: Vec<bool> = h.iter().map(|x| x.is_finite()).collect();
    // Grow inwards ring by ring.
    let mut pending = holes.clone();
    while !pending.is_empty() {
        let mut next = Vec::new();
        let mut updates = Vec::new();
        for &idx in &pending {
            let (i, k) = (idx % nx, idx / nx);
            let mut acc = 0.0;
            let mut c = 0;
            for (di, dk) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let (ii, kk) = (i as i64 + di, k as i64 + dk);
                if ii >= 0 && kk >= 0 && (ii as usize) < nx && (kk as usize) < nz {
                    let j = kk as usize * nx + ii as usize;
                    if known[j] {
                        acc += h[j];
                        c += 1;
                    }
                }
            }
            if c > 0 {
                updates.push((idx, acc / c as f64));
            } else {
                next.push(idx);
            }
        }
        if updates.is_empty() {
            for &idx in &next {
                h[idx] = mean_valid;
            }
            break;
        }
        for (idx, v) in updates {
            h[idx] = v;
            known[idx] = true;
        }
        pending = next;
    }
    // Jacobi: all new values from the old ones, then written back.
    let mut upd = vec![0.0; holes.len()];
    for _ in 0..60 {
        for (u, &idx) in upd.iter_mut().zip(&holes) {
            let (i, k) = (idx % nx, idx / nx);
            let mut acc = 0.0;
            let mut c = 0;
            for (di, dk) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let (ii, kk) = (i as i64 + di, k as i64 + dk);
                if ii >= 0 && kk >= 0 && (ii as usize) < nx && (kk as usize) < nz {
                    acc += h[kk as usize * nx + ii as usize];
                    c += 1;
                }
            }
            *u = acc / c as f64;
        }
        for (&u, &idx) in upd.iter().zip(&holes) {
            h[idx] = u;
        }
    }
    if cop.is_some() {
        for (&idx, &cv) in holes.iter().zip(&hole_cop) {
            h[idx] += cv;
        }
        for &(j, v) in &edge {
            h[j] = v;
        }
    }
    let grid = Grid::dense(dem.x0, dem.z0, dem.cell, nx, nz, h.iter().map(|v| *v as f32).collect());
    (grid, sea, n_sea, n_holes)
}

/// Land cover on a `cell` grid over the height grid: water from the sea mask, the rest
/// from the orthophoto colour where there is one, else from height and slope.
pub fn cover(grid: &Grid, sea: &[bool], ortho: &Ortho, cell: f64) -> CoverGrid {
    let nx = ((grid.x_max() - grid.x0) / cell).floor() as usize;
    let nz = ((grid.z_max() - grid.z0) / cell).floor() as usize;
    let mut c = vec![Cover::Scrub as u8; nx * nz];
    for k in 0..nz {
        for i in 0..nx {
            let x = grid.x0 + (i as f64 + 0.5) * cell;
            let z = grid.z0 + (k as f64 + 0.5) * cell;
            let gi = ((x - grid.x0) / grid.cell).round() as usize;
            let gk = ((z - grid.z0) / grid.cell).round() as usize;
            let h = grid.sample(x, z);
            if sea[gk.min(grid.nz - 1) * grid.nx + gi.min(grid.nx - 1)] || h < 0.0 {
                c[k * nx + i] = Cover::Sea as u8;
                continue;
            }
            let slope = {
                let e = 2.0;
                let gx = (grid.sample(x + e, z) - grid.sample(x - e, z)) / (2.0 * e);
                let gz = (grid.sample(x, z + e) - grid.sample(x, z - e)) / (2.0 * e);
                gx.hypot(gz)
            };
            // Mean orthophoto colour over the cell.
            let mut acc = [0.0; 3];
            let mut n = 0;
            for a in [-0.33, 0.0, 0.33] {
                for b in [-0.33, 0.0, 0.33] {
                    if let Some(rgb) = ortho.rgb(x + a * cell, z + b * cell) {
                        for q in 0..3 {
                            acc[q] += rgb[q];
                        }
                        n += 1;
                    }
                }
            }
            let class = if n >= 5 {
                let (r, g, b) = (acc[0] / n as f64, acc[1] / n as f64, acc[2] / n as f64);
                let lum = (r + g + b) / 3.0;
                let sat = r.max(g).max(b) - r.min(g).min(b);
                if b > g + 4.0 && b > r + 8.0 && lum < 140.0 && h < 3.0 {
                    Cover::Sea
                } else if lum > 165.0 && h < 8.0 {
                    Cover::Sand
                } else if lum > 150.0 && sat < 16.0 {
                    Cover::Paved
                } else if lum > 150.0 {
                    if slope > 0.8 { Cover::Rock } else { Cover::Grass }
                } else if g >= r - 2.0 && lum < 78.0 {
                    Cover::Trees
                } else if g >= r - 6.0 && lum < 115.0 {
                    Cover::Scrub
                } else if slope > 1.0 {
                    Cover::Rock
                } else {
                    Cover::Grass
                }
            } else if slope > 1.1 {
                Cover::Rock
            } else if h < 4.0 {
                Cover::Sand
            } else {
                // Unphotographed hills: scrub with patches of trees and dry grass.
                let v = ((x * 0.013).sin() * (z * 0.017).cos() + (x * 0.031 + z * 0.023).sin() * 0.5) * 0.7;
                if v > 0.35 {
                    Cover::Trees
                } else if v < -0.45 {
                    Cover::Grass
                } else {
                    Cover::Scrub
                }
            };
            c[k * nx + i] = class as u8;
        }
    }
    CoverGrid::dense(grid.x0, grid.z0, cell, nx, nz, c)
}

/// Mark cover cells along polylines (railway ballast, minor roads).
pub fn paint_cover(cg: &mut CoverGrid, line: &[P2], half: f64, class: Cover) {
    for w in line.windows(2) {
        let n = (line::dist(w[0], w[1]) / (cg.cell * 0.5)).ceil().max(1.0) as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let p = [w[0][0] + t * (w[1][0] - w[0][0]), w[0][1] + t * (w[1][1] - w[0][1])];
            let r = (half / cg.cell).ceil() as i64;
            for di in -r..=r {
                for dk in -r..=r {
                    let x = p[0] + di as f64 * cg.cell;
                    let z = p[1] + dk as f64 * cg.cell;
                    if line::dist(p, [x, z]) > half + 0.5 * cg.cell {
                        continue;
                    }
                    let i = ((x - cg.x0) / cg.cell).floor();
                    let kk = ((z - cg.z0) / cg.cell).floor();
                    if i >= 0.0 && kk >= 0.0 && (i as usize) < cg.nx && (kk as usize) < cg.nz {
                        let (i, kk) = (i as usize, kk as usize);
                        if cg.class(i, kk).is_some_and(|c| c != Cover::Sea) {
                            cg.set(i, kk, class);
                        }
                    }
                }
            }
        }
    }
}

/// Railway lines: the non-tunnel rail ways, clipped to the grid, resampled every 4 m, with
/// a lightly smoothed height from the ground (the bare-earth model keeps the embankment).
pub fn railway(ways: &[Way], grid: &Grid) -> Vec<Vec<P2>> {
    let mut out = Vec::new();
    for w in ways {
        if w.tag("railway") != Some("rail") || w.tag("tunnel").is_some() || w.tag("bridge").is_some() {
            continue;
        }
        let inside: Vec<P2> = w
            .pts
            .iter()
            .copied()
            .filter(|p| p[0] > grid.x0 + 4.0 && p[0] < grid.x_max() - 4.0 && p[1] > grid.z0 + 4.0 && p[1] < grid.z_max() - 4.0)
            .collect();
        if inside.len() >= 2 && line::length(&inside) > 20.0 {
            out.push(line::smooth_pts(&line::resample(&inside, 4.0), 1.5, false));
        }
    }
    out
}

/// Minor roads and tracks near the main road (drawn only): unclassified, residential,
/// service and track ways within `reach` of `near`, clipped to the grid.
pub fn minor_roads(ways: &[Way], grid: &Grid, near: &[P2], reach: f64) -> Vec<Vec<P2>> {
    let mut out = Vec::new();
    for w in ways {
        let Some(hwy) = w.tag("highway") else { continue };
        if !matches!(hwy, "unclassified" | "residential" | "service" | "track" | "tertiary") || w.tag("tunnel").is_some() {
            continue;
        }
        // Split where points are dropped (one polyline per kept run, so no segment
        // jumps across the dropped part).
        let mut run: Vec<P2> = Vec::new();
        for p in line::resample(&w.pts, 3.0) {
            let keep = p[0] > grid.x0 + 4.0 && p[0] < grid.x_max() - 4.0 && p[1] > grid.z0 + 4.0 && p[1] < grid.z_max() - 4.0 && near.iter().step_by(10).any(|q| line::dist(p, *q) < reach);
            if keep {
                run.push(p);
            } else if !run.is_empty() {
                if run.len() >= 3 {
                    out.push(std::mem::take(&mut run));
                }
                run.clear();
            }
        }
        if run.len() >= 3 {
            out.push(run);
        }
    }
    out
}

/// Drape a polyline on the final surface.
pub fn drape(t: &SceneTerrain, pts: &[P2], lift: f64) -> Line3 {
    Line3 { pts: pts.iter().map(|p| [p[0], t.height(p[0], p[1]) + lift, p[1]]).collect() }
}

/// Trees and shrubs: jittered cells over the land cover near the roads, clear of the road
/// formations, rails and railway, on slopes below 45 degrees.
pub fn trees(t: &SceneTerrain, cg: &CoverGrid, near: &[P2], reach: f64, avoid: &[Vec<P2>]) -> Vec<Tree> {
    let mut rng = Rng(0x7EE5_5EED);
    let cell = 5.0;
    let g = t.grid();
    let mut out = Vec::new();
    let nx = ((g.x_max() - g.x0) / cell) as usize;
    let nz = ((g.z_max() - g.z0) / cell) as usize;
    // Coarse "near the road" mask from the road samples.
    for k in 0..nz {
        for i in 0..nx {
            let (r1, r2, r3, r4) = (rng.next(), rng.next(), rng.next(), rng.next());
            let x = g.x0 + (i as f64 + r1) * cell;
            let z = g.z0 + (k as f64 + r2) * cell;
            let class = cg.at(x, z);
            let p = match class {
                Cover::Trees => 0.55,
                Cover::Scrub => 0.28,
                Cover::Grass => 0.04,
                Cover::Rock => 0.03,
                _ => 0.0,
            };
            if r3 >= p {
                continue;
            }
            let dmin = near.iter().step_by(4).map(|q| line::dist(*q, [x, z])).fold(f64::INFINITY, f64::min);
            if dmin > reach {
                continue;
            }
            // Clear of every road formation plus 3 m, and of rails / railway.
            let hits = t.hits(x, z);
            let mut clear = true;
            for h in hits.iter().flatten() {
                let lat = t.lateral(h.road, h.seg, h.t);
                if h.d.abs() < lat.formation(h.d) + 3.0 && h.beyond < 3.0 {
                    clear = false;
                }
            }
            if !clear || avoid.iter().any(|l| l.iter().any(|q| line::dist(*q, [x, z]) < 4.0)) {
                continue;
            }
            // The ground (not a bridge deck or the hill's top level); nothing under a deck.
            let y = t.ground_at(x, z);
            if t.level_at(x, z).is_some_and(|l| l > y) {
                continue;
            }
            let e = 1.5;
            let slope = ((t.ground_at(x + e, z) - t.ground_at(x - e, z)).hypot(t.ground_at(x, z + e) - t.ground_at(x, z - e))) / (2.0 * e);
            if y < 1.0 || slope > 1.0 {
                continue;
            }
            let (kind, height) = match class {
                Cover::Trees => {
                    if r4 < 0.25 { (1u8, 9.0 + 5.0 * rng.next()) } else if r4 < 0.33 { (2, 8.0 + 4.0 * rng.next()) } else { (0, 5.0 + 4.0 * rng.next()) }
                }
                Cover::Scrub => {
                    if r4 < 0.6 { (3u8, 1.2 + 1.5 * rng.next()) } else { (0, 3.5 + 3.0 * rng.next()) }
                }
                _ => (3u8, 0.8 + 1.0 * rng.next()),
            };
            out.push(Tree { p: [x as f32, y as f32, z as f32], height: height as f32, kind });
        }
    }
    out
}

/// Keep the 2 m terrain (and 4 m cover) only in the tiles within `keep` of a road, a
/// building or a structure; everywhere else a 16 m terrain far field (32 m cover) is
/// stored. Returns (tiles kept, tiles in all) of the terrain lattice.
pub fn sparsify(scene: &mut crate::format::Scene, keep: f64) -> (usize, usize) {
    use crate::lattice::{Dense, Lattice};
    let mut anchors: Vec<P2> = Vec::new();
    for r in &scene.roads {
        anchors.extend(r.samples.iter().step_by(4).map(|s| s.p));
    }
    for b in &scene.buildings {
        anchors.extend(b.pts.iter().copied());
    }
    for l in &scene.minor {
        anchors.extend(l.pts.iter().map(|p| [p[0], p[2]]));
    }
    let mark = |l: &Lattice, r: f64| -> Vec<bool> {
        let tm = l.tile as f64 * l.cell;
        let mut want = vec![false; l.tx * l.tz];
        for p in &anchors {
            let (i0, i1) = (((p[0] - r - l.x0) / tm).floor().max(0.0) as usize, (((p[0] + r - l.x0) / tm).floor().max(0.0) as usize).min(l.tx - 1));
            let (k0, k1) = (((p[1] - r - l.z0) / tm).floor().max(0.0) as usize, (((p[1] + r - l.z0) / tm).floor().max(0.0) as usize).min(l.tz - 1));
            for k in k0..=k1 {
                for i in i0..=i1 {
                    let (x0, z0) = (l.x0 + i as f64 * tm, l.z0 + k as f64 * tm);
                    let dx = (x0 - p[0]).max(p[0] - (x0 + tm)).max(0.0);
                    let dz = (z0 - p[1]).max(p[1] - (z0 + tm)).max(0.0);
                    if dx * dx + dz * dz <= r * r {
                        want[k * l.tx + i] = true;
                    }
                }
            }
        }
        want
    };
    // Terrain.
    let g = &scene.grid;
    let fine = &g.fine;
    let fc = 16.0;
    let (fnx, fnz) = ((((fine.nx - 1) as f64 * fine.cell) / fc).ceil() as usize + 1, (((fine.nz - 1) as f64 * fine.cell) / fc).ceil() as usize + 1);
    let mut fh = Vec::with_capacity(fnx * fnz);
    for k in 0..fnz {
        for i in 0..fnx {
            fh.push(g.sample(fine.x0 + i as f64 * fc, fine.z0 + k as f64 * fc) as f32);
        }
    }
    let far = Dense { x0: fine.x0, z0: fine.z0, cell: fc, nx: fnx, nz: fnz, h: fh };
    let want = mark(fine, keep);
    let mut out = Lattice::new(fine.x0, fine.z0, fine.cell, fine.nx, fine.nz, fine.tile);
    for (ti, tk) in fine.tiles() {
        if want[tk * fine.tx + ti] {
            out.add_tile(ti, tk);
            out.tile_values_mut(ti, tk).unwrap().copy_from_slice(fine.tile_values(ti, tk).unwrap());
        }
    }
    let kept = (out.tile_count(), fine.tile_count());
    scene.grid = Grid { fine: out, far };
    scene.grid.quantise();
    // Cover.
    let c = &scene.cover.cells;
    let cc = 32.0;
    let (cnx, cnz) = ((((c.nx) as f64 * c.cell) / cc).ceil() as usize, (((c.nz) as f64 * c.cell) / cc).ceil() as usize);
    let mut ch = Vec::with_capacity(cnx * cnz);
    for k in 0..cnz {
        for i in 0..cnx {
            ch.push(scene.cover.at(c.x0 + (i as f64 + 0.5) * cc, c.z0 + (k as f64 + 0.5) * cc) as u8 as f32);
        }
    }
    // Nearest-cell lookup in the far field uses cell centres at x0 + i cc: shift by half a cell.
    let cfar = Dense { x0: c.x0 + 0.5 * cc, z0: c.z0 + 0.5 * cc, cell: cc, nx: cnx, nz: cnz, h: ch };
    let want = mark(c, keep);
    let mut cout = Lattice::new(c.x0, c.z0, c.cell, c.nx, c.nz, c.tile);
    for (ti, tk) in c.tiles() {
        if want[tk * c.tx + ti] {
            cout.add_tile(ti, tk);
            cout.tile_values_mut(ti, tk).unwrap().copy_from_slice(c.tile_values(ti, tk).unwrap());
        }
    }
    scene.cover = CoverGrid { cells: cout, far: cfar };
    kept
}

/// Named places (OSM place nodes: town, village, suburb, hamlet) within `near` of road 0,
/// with the station of the nearest open point of road 0, sorted by station.
pub fn places(nodes: &[super::input::Node], road: &crate::format::Road, near: f64) -> Vec<crate::format::Place> {
    let open: Vec<&crate::format::RoadSample> = road.samples.iter().filter(|s| s.flags & crate::format::flags::CLOSED == 0).collect();
    let mut out: Vec<crate::format::Place> = nodes
        .iter()
        .filter_map(|n| {
            let kind = n.tag("place")?;
            if !matches!(kind, "town" | "village" | "suburb" | "hamlet") {
                return None;
            }
            let name = n.tag("name")?;
            let best = open.iter().min_by(|a, b| line::dist(a.p, n.p).total_cmp(&line::dist(b.p, n.p)))?;
            if line::dist(best.p, n.p) > near {
                return None;
            }
            Some(crate::format::Place { name: name.to_string(), kind: kind.to_string(), s: best.s, p: n.p, start: None })
        })
        .collect();
    out.sort_by(|a, b| a.s.total_cmp(&b.s).then(a.name.cmp(&b.name)));
    out
}

/// `f` over `v` on all cores (order kept).
pub fn par_map<T: Sync, R: Send + Default + Clone>(v: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
    let mut out = vec![R::default(); v.len()];
    let per = v.len().div_ceil(threads).max(1);
    let f = &f;
    std::thread::scope(|sc| {
        for (a, b) in v.chunks(per).zip(out.chunks_mut(per)) {
            sc.spawn(move || {
                for (x, o) in a.iter().zip(b.iter_mut()) {
                    *o = f(x);
                }
            });
        }
    });
    out
}

// ---------------------------------------------------------------------------------------
// The ground under bridge decks and viaducts, river and stream beds
// ---------------------------------------------------------------------------------------

/// Beyond a deck's edges the ground is reconstructed this far too [m].
pub const DECK_MARGIN: f64 = 4.0;
/// The valley sides are read in this band beyond the footprint plus margin [m].
const SIDE_BAND: [f64; 2] = [6.0, 30.0];
/// A station is over a valley when the ground on both sides lies at least this much below
/// the deck's underside [m].
const VALLEY_DROP: f64 = 2.0;
/// Underside of a deck below its top for these checks [m] (`terrain::DECK`).
const DECK_DEPTH: f64 = crate::terrain::DECK;
/// River beds stay monotone this far up and down the waterway from a crossing [m].
const BED_REACH: f64 = 80.0;

/// A deck's footprint: centre line points (x, deck top y, z) about 1-5 m apart, the unit
/// right normals there, half widths left / right of the centre line.
pub struct Deck {
    pub pts: Vec<[f64; 3]>,
    pub nrm: Vec<P2>,
    pub half: [f64; 2],
    pub name: String,
}

/// A waterway centre line in OSM order (the flow direction), with its kind
/// (river, stream, ...) and whether OSM tags it intermittent (dry most of the year).
pub struct Water {
    pub pts: Vec<P2>,
    pub kind: String,
    pub intermittent: bool,
    pub name: String,
}

/// River, stream, canal, ditch and drain centre lines (not those in culverts or tunnels).
pub fn water_courses(ways: &[Way]) -> Vec<Water> {
    ways.iter()
        .filter(|w| w.pts.len() >= 2 && w.tag("tunnel").is_none_or(|t| t == "no"))
        .filter_map(|w| {
            let kind = w.tag("waterway")?;
            if !matches!(kind, "river" | "stream" | "canal" | "ditch" | "drain" | "torrent" | "brook") {
                return None;
            }
            let yes = |k: &str| w.tag(k).is_some_and(|v| v == "yes");
            Some(Water { pts: w.pts.clone(), kind: kind.to_string(), intermittent: yes("intermittent") || yes("seasonal") || yes("ephemeral"), name: w.tag("name").unwrap_or("").to_string() })
        })
        .collect()
}

/// Half width of the flat bed of a waterway [m] and how far its gravel can reach from the
/// line [m].
fn bed_width(kind: &str) -> (f64, f64) {
    match kind {
        "river" => (4.0, 30.0),
        "canal" => (3.0, 6.0),
        "stream" | "torrent" => (1.5, 10.0),
        _ => (1.0, 3.0),
    }
}

fn node_range(g: &Grid, lo: f64, hi: f64, x: bool) -> (usize, usize) {
    let (o, n) = if x { (g.x0, g.nx) } else { (g.z0, g.nz) };
    let a = ((lo - o) / g.cell).floor().max(0.0) as usize;
    let b = (((hi - o) / g.cell).ceil().max(0.0) as usize).min(n - 1);
    (a.min(n - 1), b)
}

/// Lowest grid node within `r` of p.
fn lowest_near(g: &Grid, p: P2, r: f64) -> f64 {
    let (i0, i1) = node_range(g, p[0] - r, p[0] + r, true);
    let (k0, k1) = node_range(g, p[1] - r, p[1] + r, false);
    let mut m = f64::INFINITY;
    for k in k0..=k1 {
        for i in i0..=i1 {
            let q = g.pos(i, k);
            if line::dist(p, q) <= r {
                m = m.min(g.node(i, k));
            }
        }
    }
    if m.is_finite() { m } else { g.sample(p[0], p[1]) }
}

/// Where the waterway crosses the deck's centre line: arc length along the waterway.
fn crossing(w: &[P2], deck: &[P2]) -> Option<f64> {
    let mut acc = 0.0;
    for a in w.windows(2) {
        for b in deck.windows(2) {
            let r = [a[1][0] - a[0][0], a[1][1] - a[0][1]];
            let s = [b[1][0] - b[0][0], b[1][1] - b[0][1]];
            let den = r[0] * s[1] - r[1] * s[0];
            if den.abs() < 1e-12 {
                continue;
            }
            let q = [b[0][0] - a[0][0], b[0][1] - a[0][1]];
            let t = (q[0] * s[1] - q[1] * s[0]) / den;
            let u = (q[0] * r[1] - q[1] * r[0]) / den;
            if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                return Some(acc + t * line::dist(a[0], a[1]));
            }
        }
        acc += line::dist(a[0], a[1]);
    }
    None
}

/// The ground under every deck: where the bare-earth model still holds the deck (the
/// ground under the footprint within a few metres of the deck and the first returns on
/// it, while both sides of the footprint lie well below the deck: a deck, not an
/// embankment), those nodes are removed and filled harmonically from the valley around
/// them (never raised). Where a waterway crosses a deck, its bed under the deck (the
/// footprint plus 6 m) is then made monotone (never rising downstream, from `BED_REACH` m
/// upstream of the crossing) and carved as a flat channel with 1 : 1 banks (up to 6 m
/// out). Returns report lines.
pub fn under_decks(grid: &mut Grid, decks: &[Deck], dsm: Option<&Dem>, water: &[Water]) -> Vec<String> {
    let mut report = Vec::new();
    let (mut n_masked, mut n_beds) = (0usize, 0usize);
    for deck in decks {
        let n = deck.pts.len();
        if n < 2 {
            continue;
        }
        let c2: Vec<P2> = deck.pts.iter().map(|p| [p[0], p[2]]).collect();
        // Valley test per station.
        let side = |i: usize, sd: f64| -> f64 {
            let h = deck.half[(sd > 0.0) as usize] + DECK_MARGIN;
            let mut v: Vec<f64> = Vec::new();
            let mut u = SIDE_BAND[0];
            while u <= SIDE_BAND[1] {
                let d = sd * (h + u);
                v.push(grid.sample(c2[i][0] + d * deck.nrm[i][0], c2[i][1] + d * deck.nrm[i][1]));
                u += 2.0;
            }
            v.sort_by(|a, b| a.total_cmp(b));
            v[v.len() / 2]
        };
        let valley: Vec<bool> = (0..n).map(|i| deck.pts[i][1] - DECK_DEPTH - side(i, -1.0).max(side(i, 1.0)) > VALLEY_DROP).collect();
        let reach = deck.half[0].max(deck.half[1]) + DECK_MARGIN + 2.0 * grid.cell;
        let (lo, hi) = c2.iter().fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
        let (i0, i1) = node_range(grid, lo[0] - reach, hi[0] + reach, true);
        let (k0, k1) = node_range(grid, lo[1] - reach, hi[1] + reach, false);
        let (w, h) = (i1 - i0 + 1, k1 - k0 + 1);
        let idx = super::index::SegIndex::new(vec![c2.clone()], 16.0);
        // Per node: the station frame (deck y, signed offset), if over the deck's length.
        let mut at: Vec<Option<(f64, f64, bool)>> = vec![None; w * h];
        for k in 0..h {
            for i in 0..w {
                let p = grid.pos(i0 + i, k0 + k);
                let Some(hit) = idx.nearest(p, reach) else { continue };
                if (hit.seg == 0 && hit.t <= 0.0) || (hit.seg == n - 2 && hit.t >= 1.0) {
                    continue;
                }
                let (a, b) = (hit.seg, hit.seg + 1);
                let nn = [deck.nrm[a][0] + hit.t * (deck.nrm[b][0] - deck.nrm[a][0]), deck.nrm[a][1] + hit.t * (deck.nrm[b][1] - deck.nrm[a][1])];
                let d = (p[0] - hit.p[0]) * nn[0] + (p[1] - hit.p[1]) * nn[1];
                let y = deck.pts[a][1] + hit.t * (deck.pts[b][1] - deck.pts[a][1]);
                at[k * w + i] = Some((y, d, valley[a] && valley[b]));
            }
        }
        let foot = |d: f64, extra: f64| d.abs() <= deck.half[(d > 0.0) as usize] + DECK_MARGIN + extra;
        let mut mask = vec![false; w * h];
        for k in 0..h {
            for i in 0..w {
                let Some((y, d, v)) = at[k * w + i] else { continue };
                if !v || !foot(d, 0.0) {
                    continue;
                }
                let p = grid.pos(i0 + i, k0 + k);
                let g = grid.node(i0 + i, k0 + k);
                let first = dsm.map_or(g, |s| s.sample(p[0], p[1]));
                if g > y - DECK_DEPTH - 1.0 && (!first.is_finite() || first - g < 1.0) {
                    mask[k * w + i] = true;
                }
            }
        }
        // One node more around what was found (the deck's edges), inside the footprint.
        let grown: Vec<bool> = (0..w * h)
            .map(|j| {
                let (i, k) = (j % w, j / w);
                mask[j]
                    || (at[j].is_some_and(|(_, d, v)| v && foot(d, grid.cell))
                        && [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)].iter().any(|(di, dk)| {
                            let (ii, kk) = (i as i64 + di, k as i64 + dk);
                            ii >= 0 && kk >= 0 && (ii as usize) < w && (kk as usize) < h && mask[kk as usize * w + ii as usize]
                        }))
            })
            .collect();
        let masked: Vec<usize> = (0..w * h).filter(|&j| grown[j]).collect();
        let mut lowered = 0.0f64;
        if !masked.is_empty() {
            // Start from the mean of the known neighbours, ring by ring inwards, then relax
            // (Gauss-Seidel in a fixed order; the known nodes are the boundary).
            let old: Vec<f64> = masked.iter().map(|&j| grid.node(i0 + j % w, k0 + j / w)).collect();
            let mut v: Vec<f64> = (0..w * h).map(|j| grid.node(i0 + j % w, k0 + j / w)).collect();
            let mut known: Vec<bool> = grown.iter().map(|m| !m).collect();
            let nb = |j: usize| -> Vec<usize> {
                let (i, k) = (j % w, j / w);
                let mut o = Vec::with_capacity(4);
                if i > 0 { o.push(j - 1); }
                if i + 1 < w { o.push(j + 1); }
                if k > 0 { o.push(j - w); }
                if k + 1 < h { o.push(j + w); }
                o
            };
            let mut pending = masked.clone();
            while !pending.is_empty() {
                let mut next = Vec::new();
                let mut upd = Vec::new();
                for &j in &pending {
                    let ks: Vec<usize> = nb(j).into_iter().filter(|&q| known[q]).collect();
                    if ks.is_empty() {
                        next.push(j);
                    } else {
                        upd.push((j, ks.iter().map(|&q| v[q]).sum::<f64>() / ks.len() as f64));
                    }
                }
                if upd.is_empty() {
                    break;
                }
                for (j, x) in upd {
                    v[j] = x;
                    known[j] = true;
                }
                pending = next;
            }
            for _ in 0..400 {
                for &j in &masked {
                    let ks = nb(j);
                    v[j] = ks.iter().map(|&q| v[q]).sum::<f64>() / ks.len() as f64;
                }
            }
            for (m, &j) in masked.iter().enumerate() {
                let nv = v[j].min(old[m]);
                lowered = lowered.max(old[m] - nv);
                grid.fine.set(i0 + j % w, k0 + j / w, nv as f32);
            }
            n_masked += masked.len();
        }
        // Waterways under the deck.
        let mut beds = Vec::new();
        for wc in water {
            let Some(at_s) = crossing(&wc.pts, &c2) else { continue };
            let (w0, _) = bed_width(&wc.kind);
            let pts = line::resample(&wc.pts, 2.0);
            let j0 = ((at_s - BED_REACH) / 2.0).floor().max(0.0) as usize;
            let jc = ((at_s / 2.0).round() as usize).min(pts.len() - 1);
            let jmax = ((at_s + BED_REACH) / 2.0).ceil().min((pts.len() - 1) as f64) as usize;
            let mut bed = f64::INFINITY;
            let mut line_b: Vec<(P2, f64)> = Vec::new();
            for p in pts.iter().take(jmax + 1).skip(j0) {
                bed = bed.min(lowest_near(grid, *p, w0.max(2.0)));
                line_b.push((*p, bed));
            }
            let band = deck.half[0].max(deck.half[1]) + DECK_MARGIN + 6.0;
            let under = |q: P2| idx.nearest(q, band).is_some_and(|hit| !((hit.seg == 0 && hit.t <= 0.0) || (hit.seg == n - 2 && hit.t >= 1.0)));
            let mut deepest = 0.0f64;
            for (p, b) in &line_b {
                let r = w0 + 6.0;
                let (a0, a1) = node_range(grid, p[0] - r, p[0] + r, true);
                let (b0, b1) = node_range(grid, p[1] - r, p[1] + r, false);
                for kk in b0..=b1 {
                    for ii in a0..=a1 {
                        let q = grid.pos(ii, kk);
                        let d = line::dist(*p, q);
                        // Only under the deck (its footprint plus a band), not up and down
                        // the valley: culverts and embankments there stay.
                        if d > r || !under(q) {
                            continue;
                        }
                        let g = grid.node(ii, kk);
                        let cap = b + (d - w0).max(0.0);
                        if cap < g {
                            deepest = deepest.max(g - cap);
                            grid.fine.set(ii, kk, cap as f32);
                        }
                    }
                }
            }
            if let Some(&(_, b)) = line_b.get(jc.saturating_sub(j0).min(line_b.len().saturating_sub(1))) {
                beds.push(format!("{} {}{} bed {:.1} m (lowered up to {:.1} m)", wc.kind, if wc.name.is_empty() { "(unnamed)" } else { &wc.name }, if wc.intermittent { ", intermittent" } else { "" }, b, deepest));
            }
            n_beds += 1;
        }
        // Clearance from the deck's underside to the ground, along the centre line.
        let clear: Vec<f64> = deck.pts.iter().map(|p| p[1] - DECK_DEPTH - grid.sample(p[0], p[2])).collect();
        let len = line::length(&c2);
        if len >= 30.0 || !masked.is_empty() || !beds.is_empty() {
            report.push(format!(
                "  under {} ({len:.0} m): {} of {} stations over a valley, {} nodes of deck in the terrain model refilled (lowered up to {:.1} m), clearance under the deck max {:.1} m{}",
                if deck.name.is_empty() { "deck" } else { &deck.name },
                valley.iter().filter(|v| **v).count(),
                n,
                masked.len(),
                lowered,
                clear.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                if beds.is_empty() { String::new() } else { format!("; {}", beds.join("; ")) }
            ));
        }
    }
    grid.quantise();
    report.insert(0, format!("ground under {} decks: {n_masked} nodes refilled, {n_beds} waterway beds made monotone", decks.len()));
    report
}

/// River and stream beds as gravel: along each river / stream (and canal, torrent) the
/// cover cells within its reach (`bed_width`) whose ground is at most 1.5 m (river) /
/// 0.8 m (others) above the lowest ground near the line there, and that the orthophoto
/// shows bare (bright, not green) where it covers them; the line's own flat bed always.
/// Not on the sea. Returns a report line.
pub fn river_beds(cg: &mut CoverGrid, grid: &Grid, water: &[Water], ortho: &Ortho) -> String {
    let mut n = 0usize;
    let (mut dry, mut wet) = (0usize, 0usize);
    for wc in water {
        if !matches!(wc.kind.as_str(), "river" | "stream" | "torrent" | "canal") {
            continue;
        }
        if wc.intermittent { dry += 1 } else { wet += 1 }
        let (w0, reach) = bed_width(&wc.kind);
        let band = if wc.kind == "river" { 1.5 } else { 0.8 };
        let inside = |p: P2| p[0] > grid.x0 + reach && p[0] < grid.x_max() - reach && p[1] > grid.z0 + reach && p[1] < grid.z_max() - reach;
        for p in line::resample(&wc.pts, 4.0) {
            if !inside(p) {
                continue;
            }
            let bed = lowest_near(grid, p, w0.max(2.0));
            let r = (reach / cg.cell).ceil() as i64;
            let (ci, ck) = (((p[0] - cg.x0) / cg.cell).floor() as i64, ((p[1] - cg.z0) / cg.cell).floor() as i64);
            for dk in -r..=r {
                for di in -r..=r {
                    let (i, k) = (ci + di, ck + dk);
                    if i < 0 || k < 0 || i as usize >= cg.nx || k as usize >= cg.nz {
                        continue;
                    }
                    let (i, k) = (i as usize, k as usize);
                    let q = [cg.x0 + (i as f64 + 0.5) * cg.cell, cg.z0 + (k as f64 + 0.5) * cg.cell];
                    let d = line::dist(p, q);
                    if d > reach || !cg.class(i, k).is_some_and(|c| c != Cover::Sea && c != Cover::Gravel) {
                        continue;
                    }
                    let flat = d <= w0 + 0.5 * cg.cell;
                    let low = grid.sample(q[0], q[1]) <= bed + band;
                    let bare = ortho.rgb(q[0], q[1]).is_none_or(|c| {
                        let lum = (c[0] + c[1] + c[2]) / 3.0;
                        lum > 125.0 && c[1] < c[0] + 4.0
                    });
                    if flat || (low && bare) {
                        cg.set(i, k, Cover::Gravel);
                        n += 1;
                    }
                }
            }
        }
    }
    format!("river and stream beds: {n} cover cells of gravel ({} cells of {} m) along {} intermittent and {} other waterways (all drawn as dry gravel)", n, cg.cell, dry, wet)
}

/// Streets under railway bridges: the lidar's ground model runs over a short railway deck
/// (the deck is classed as ground, continuous with the embankment), so under it the street
/// would climb to rail level. Along each highway crossing under a railway bridge, within
/// `CORRIDOR` of its line, the ground is replaced by the straight line between the street's
/// levels beyond the deck and the ground model's ramp up to it (`APPROACH` m out, median of
/// the samples there); only lowered.
/// Crossings closer than the approach distance (two tracks) are one underpass. Only
/// crossings where `keep(p)` (the drivable areas).
pub fn rail_underpasses(dem: &mut Dem, ways: &[Way], keep: &dyn Fn(P2) -> bool) -> Vec<String> {
    const CORRIDOR: f64 = 3.5;
    const APPROACH: [f64; 2] = [3.0, 8.0];
    const DECK_HALF: f64 = 2.6;
    let decks: Vec<&Way> = ways.iter().filter(|w| w.tag("railway") == Some("rail") && w.tag("bridge").is_some_and(|b| b != "no") && w.pts.len() >= 2).collect();
    let cross = |a: P2, b: P2, c: P2, d: P2| -> Option<(f64, f64)> {
        let r = [b[0] - a[0], b[1] - a[1]];
        let s = [d[0] - c[0], d[1] - c[1]];
        let den = r[0] * s[1] - r[1] * s[0];
        if den.abs() < 1e-12 {
            return None;
        }
        let t = ((c[0] - a[0]) * s[1] - (c[1] - a[1]) * s[0]) / den;
        let u = ((c[0] - a[0]) * r[1] - (c[1] - a[1]) * r[0]) / den;
        ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some((t, (r[0] * s[0] + r[1] * s[1]).abs() / (r[0].hypot(r[1]) * s[0].hypot(s[1]))))
    };
    let mut report = Vec::new();
    // (Roads for vehicles only: a footpath under the line may pass through a culvert.)
    let vehicles = |w: &Way| w.tag("highway").is_some_and(|h| !matches!(h, "footway" | "path" | "steps" | "cycleway" | "track" | "bridleway" | "corridor" | "pedestrian" | "platform" | "construction" | "proposed"));
    let roads: Vec<&Way> = ways.iter().filter(|w| vehicles(w) && w.tag("bridge").is_none_or(|b| b == "no") && w.pts.len() >= 2).collect();
    // A way's line continued (up to 30 m) along the straightest road joined at each end
    // (the approaches may lie on the next way). Returns the line and the offset of the
    // way's own start along it.
    let extended = |w: &Way| -> (Vec<P2>, f64) {
        let mut pts = w.pts.clone();
        let mut lead = 0.0;
        for at_start in [true, false] {
            let (end, inner) = if at_start { (pts[0], pts[1]) } else { (pts[pts.len() - 1], pts[pts.len() - 2]) };
            let out = [end[0] - inner[0], end[1] - inner[1]];
            let lo = out[0].hypot(out[1]).max(1e-9);
            let next = roads
                .iter()
                .filter(|v| v.id != w.id)
                .filter_map(|v| {
                    let (q, rest): (Vec<P2>, bool) = if line::dist(v.pts[0], end) < 0.05 { (v.pts.clone(), true) } else if line::dist(v.pts[v.pts.len() - 1], end) < 0.05 { (v.pts.iter().rev().copied().collect(), true) } else { (Vec::new(), false) };
                    if !rest {
                        return None;
                    }
                    let d = [q[1][0] - q[0][0], q[1][1] - q[0][1]];
                    let c = (d[0] * out[0] + d[1] * out[1]) / (d[0].hypot(d[1]).max(1e-9) * lo);
                    (c > 0.5).then_some((c, q))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, q)) = next {
                let mut add = Vec::new();
                let mut l = 0.0;
                for e in q.windows(2) {
                    if l > 30.0 {
                        break;
                    }
                    l += line::dist(e[0], e[1]);
                    add.push(e[1]);
                }
                if at_start {
                    lead = line::length(&[vec![pts[0]], add.clone()].concat());
                    add.reverse();
                    add.extend(pts);
                    pts = add;
                } else {
                    pts.extend(add);
                }
            }
        }
        (pts, lead)
    };
    for hw in &roads {
        // Arc-length intervals of the underpass along this highway (on its extended line).
        let (line_pts, lead) = extended(hw);
        let mut iv: Vec<[f64; 2]> = Vec::new();
        let mut acc = lead;
        for e in hw.pts.windows(2) {
            let l = line::dist(e[0], e[1]);
            for d in &decks {
                for f in d.pts.windows(2) {
                    if let Some((t, cos)) = cross(e[0], e[1], f[0], f[1]).filter(|(t, _)| keep([e[0][0] + t * (e[1][0] - e[0][0]), e[0][1] + t * (e[1][1] - e[0][1])])) {
                        let sin = (1.0 - cos * cos).sqrt().max(0.3);
                        let s = acc + t * l;
                        // (The ground model ramps up to the deck over ~4 m either side.)
                        let half = DECK_HALF / sin + 4.0;
                        iv.push([s - half, s + half]);
                    }
                }
            }
            acc += l;
        }
        if iv.is_empty() {
            continue;
        }
        iv.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut merged: Vec<[f64; 2]> = Vec::new();
        for v in iv {
            match merged.last_mut() {
                Some(m) if v[0] <= m[1] + APPROACH[1] => m[1] = m[1].max(v[1]),
                _ => merged.push(v),
            }
        }
        let acc = line::length(&line_pts);
        let pts = line::resample(&line_pts, 0.5);
        let at = |s: f64| pts[((s / 0.5).round().max(0.0) as usize).min(pts.len() - 1)];
        for [a, b] in merged {
            let level = |s0: f64, s1: f64| {
                let mut v: Vec<f64> = (0..=8).map(|k| s0 + (s1 - s0) * k as f64 / 8.0).filter(|s| *s >= 0.0 && *s <= acc).map(|s| { let p = at(s); dem.sample(p[0], p[1]) }).filter(|h| h.is_finite()).collect();
                v.sort_by(|x, y| x.total_cmp(y));
                v.get(v.len() / 2).copied()
            };
            let (Some(ya), Some(yb)) = (level(a - APPROACH[1], a - APPROACH[0]), level(b + APPROACH[0], b + APPROACH[1])) else { continue };
            let (sa, sb) = (a - 0.5 * (APPROACH[0] + APPROACH[1]), b + 0.5 * (APPROACH[0] + APPROACH[1]));
            // Nodes near the corridor.
            let seg: Vec<P2> = pts[((a.max(0.0) / 0.5) as usize).min(pts.len() - 1)..=((b.min(acc) / 0.5) as usize).min(pts.len() - 1)].to_vec();
            let (lo, hi) = seg.iter().fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
            let i0 = (((lo[0] - CORRIDOR - dem.x0) / dem.cell).floor().max(0.0) as usize).min(dem.nx - 1);
            let i1 = (((hi[0] + CORRIDOR - dem.x0) / dem.cell).ceil().max(0.0) as usize).min(dem.nx - 1);
            let k0 = (((lo[1] - CORRIDOR - dem.z0) / dem.cell).floor().max(0.0) as usize).min(dem.nz - 1);
            let k1 = (((hi[1] + CORRIDOR - dem.z0) / dem.cell).ceil().max(0.0) as usize).min(dem.nz - 1);
            let (mut n, mut most) = (0usize, 0.0f64);
            let s_base = (a.max(0.0) / 0.5).floor() * 0.5;
            for k in k0..=k1 {
                for i in i0..=i1 {
                    let p = [dem.x0 + i as f64 * dem.cell, dem.z0 + k as f64 * dem.cell];
                    let (j, d) = seg.iter().enumerate().map(|(j, q)| (j, line::dist(*q, p))).min_by(|x, y| x.1.total_cmp(&y.1)).unwrap();
                    if d > CORRIDOR || j == 0 || j + 1 == seg.len() {
                        continue;
                    }
                    let s = s_base + j as f64 * 0.5;
                    let y = ya + (yb - ya) * ((s - sa) / (sb - sa)).clamp(0.0, 1.0);
                    let h = &mut dem.h[k * dem.nx + i];
                    if h.is_finite() && *h > y {
                        most = most.max(*h - y);
                        *h = y;
                        n += 1;
                    }
                }
            }
            if n > 0 {
                report.push(format!("street under a railway bridge: {} ({}) s {a:.0}-{b:.0}: ground {ya:.2} m to {yb:.2} m, {n} lidar nodes lowered (up to {most:.1} m: the deck classed as ground)", hw.tag("name").unwrap_or("unnamed"), hw.id));
            }
        }
    }
    report
}

/// The railway embankment beside a deck over a street, shaped as a clean bank: along the
/// track for `EMB_LEN` m beyond each end of the deck (`a`, `b`: its ends, x y z), the
/// lidar ground's lumps (rubble, bushes and the deck read as ground) replaced by a
/// crest at the track's level (median across ±1.5 m, smoothed along) falling at
/// `EMB_SLOPE` from 3 m off the track to the ground beside it (median 11-15 m off,
/// smoothed); the change limited to `EMB_RAISE` m upwards (no bank filled out against a
/// viaduct's face) and faded out over the last 3 m across and 8 m along. Returns the
/// nodes changed and the largest change.
fn smoothstep_e(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

pub fn shape_embankment(grid: &mut Grid, a: [f64; 3], b: [f64; 3]) -> (usize, f64) {
    const EMB_LEN: f64 = 30.0;
    const EMB_SLOPE: f64 = 1.0;
    const EMB_RAISE: f64 = 0.8;
    const REACH: f64 = 15.0;
    let (mut n, mut big) = (0usize, 0.0f64);
    let ax = [b[0] - a[0], b[2] - a[2]];
    let l = ax[0].hypot(ax[1]).max(1e-6);
    let t = [ax[0] / l, ax[1] / l];
    let nrm = [-t[1], t[0]];
    for (end, dir) in [([a[0], a[2]], -1.0f64), ([b[0], b[2]], 1.0)] {
        let td = [t[0] * dir, t[1] * dir];
        let at = |u: f64, d: f64| [end[0] + td[0] * u + nrm[0] * d, end[1] + td[1] * u + nrm[1] * d];
        let med = |mut v: Vec<f64>| {
            v.retain(|x| x.is_finite());
            v.sort_by(|a, b| a.total_cmp(b));
            if v.is_empty() { f64::NAN } else { v[v.len() / 2] }
        };
        let m = EMB_LEN as usize + 1;
        let crest: Vec<f64> = (0..m).map(|u| med((-3..=3).map(|j| { let p = at(u as f64, j as f64 * 0.5); grid.sample(p[0], p[1]) }).collect())).collect();
        let floor = |side: f64| -> Vec<f64> { (0..m).map(|u| med((11..=15).map(|j| { let p = at(u as f64, side * j as f64); grid.sample(p[0], p[1]) }).collect())).collect() };
        let (fl, fr) = (floor(-1.0), floor(1.0));
        let smooth = |v: &[f64]| -> Vec<f64> { (0..v.len()).map(|i| { let lo = i.saturating_sub(3); let hi = (i + 3).min(v.len() - 1); let s: Vec<f64> = v[lo..=hi].iter().copied().filter(|x| x.is_finite()).collect(); if s.is_empty() { f64::NAN } else { s.iter().sum::<f64>() / s.len() as f64 } }).collect() };
        let (crest, fl, fr) = (smooth(&crest), smooth(&fl), smooth(&fr));
        // An embankment at all: the crest 1.5 m or more above the ground on a side.
        let lo = [end[0].min(at(EMB_LEN, 0.0)[0]) - REACH, end[1].min(at(EMB_LEN, 0.0)[1]) - REACH];
        let hi = [end[0].max(at(EMB_LEN, 0.0)[0]) + REACH, end[1].max(at(EMB_LEN, 0.0)[1]) + REACH];
        let (i0, i1) = node_range(grid, lo[0], hi[0], true);
        let (k0, k1) = node_range(grid, lo[1], hi[1], false);
        let mut set = Vec::new();
        for k in k0..=k1 {
            for i in i0..=i1 {
                let p = grid.pos(i, k);
                let (rx, rz) = (p[0] - end[0], p[1] - end[1]);
                let u = rx * td[0] + rz * td[1];
                let d = rx * nrm[0] + rz * nrm[1];
                if u < 0.0 || u > EMB_LEN || d.abs() > REACH {
                    continue;
                }
                let j = (u.round() as usize).min(m - 1);
                let f = if d < 0.0 { fl[j] } else { fr[j] };
                let c = crest[j];
                if !c.is_finite() || !f.is_finite() || c - f < 1.5 {
                    continue;
                }
                let old = grid.node(i, k);
                let target = (c - (d.abs() - 3.0).max(0.0) * EMB_SLOPE).max(f).min(old + EMB_RAISE);
                let w = smoothstep_e((REACH - d.abs()) / 3.0) * smoothstep_e((EMB_LEN - u) / 8.0);
                let nv = old + (target - old) * w;
                if (nv - old).abs() > 0.01 {
                    set.push((i, k, nv));
                    big = big.max((nv - old).abs());
                }
            }
        }
        n += set.len();
        for (i, k, v) in set {
            grid.fine.set(i, k, v as f32);
        }
    }
    (n, big)
}
