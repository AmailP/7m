//! Lakes and reservoirs: bodies of standing water, each with its own level.
//!
//! The outlines are OSM's water areas (`input::read_water`); rivers, streams, canals and
//! the like are left out (flowing water has no one level), and so is anything under a
//! hectare. A water body's level is measured, not taken from a tag:
//!
//! - where the scene's lidar terrain model covers it, the median of the model's nodes
//!   inside the outline (the model shows the water's surface as the survey saw it: flat);
//! - elsewhere the median of the Copernicus model inside the outline, with the scene's
//!   lidar - Copernicus offset (that model's lakes are flattened to one height).
//!
//! A water area that touches a larger one already made (a marina or a bay mapped as an
//! area of its own) is part of it, at its level.
//!
//! An outline whose inside is not flat in the model that measures it (a drained reservoir,
//! a reach of river mapped as a lake, an outline off its water) is not made a water body.
//!
//! Inside the scene's grid the water's nodes are those inside the outline that lie at the
//! level, and the nodes at the level joined to them just outside it (the outline is a
//! drawing; the shore is where the terrain model rises from the water). Under them the
//! ground becomes a bed. SIMPLIFICATION: no depths are known; the bed is drawn like the
//! sea's, 0.5 m under the surface at the shore and 5 cm deeper per metre from it, to 8 m.

use super::input::WaterArea;
use super::line::P2;
use super::panorama::Copernicus;
use crate::format::{Grid, Water};
use crate::lattice::Dense;

/// Smallest water body made [m2].
pub const MIN_AREA: f64 = 10_000.0;
/// A lidar node is at the water's level within this [m] (the survey's flights differ by
/// about a decimetre over one lake; its stated height accuracy is 0.25 m).
const AT_LEVEL: f64 = 0.3;
/// A node outside the outline joins the water when it is no more than this over the level [m].
const JOIN: f64 = 0.15;
/// How far outside its outline a water body may reach [m].
const JOIN_REACH: f64 = 60.0;
/// The share of the nodes inside an outline that must be at its level, in the lidar model
/// and in the Copernicus model (within 1 m there).
const FLAT_SHARE: f64 = 0.6;
/// Fewest lidar nodes inside an outline to measure its level from them.
const MIN_NODES: usize = 200;
/// Two water areas touch when an outline point of one is within this of the other's
/// outline [m].
const TOUCH: f64 = 25.0;

/// Whether an outline point of `w` lies within `TOUCH` of `other`'s outline.
fn touches(w: &WaterArea, other: &WaterArea) -> bool {
    let (a, b) = (bbox(w), bbox(other));
    if a[1] < b[0] - TOUCH || a[0] > b[1] + TOUCH || a[3] < b[2] - TOUCH || a[2] > b[3] + TOUCH {
        return false;
    }
    let near = |p: P2| p[0] >= a[0] - TOUCH && p[0] <= a[1] + TOUCH && p[1] >= a[2] - TOUCH && p[1] <= a[3] + TOUCH;
    for r in other.outer.iter().chain(&other.inner) {
        for i in 0..r.len() {
            let (p, q) = (r[i], r[(i + 1) % r.len()]);
            if !near(p) && !near(q) && super::line::dist(p, q) < TOUCH {
                continue;
            }
            if w.outer.iter().flatten().any(|v| super::features::seg_dist(p, q, *v) < TOUCH) {
                return true;
            }
        }
    }
    false
}

fn flowing(kind: &str) -> bool {
    matches!(kind, "river" | "stream" | "canal" | "ditch" | "drain" | "moat" | "lock" | "fish_pass" | "wastewater" | "rapids" | "stream_pool" | "tidal_channel")
}

fn ring_area(r: &[P2]) -> f64 {
    let mut a = 0.0;
    for i in 0..r.len() {
        let (p, q) = (r[i], r[(i + 1) % r.len()]);
        a += p[0] * q[1] - q[0] * p[1];
    }
    0.5 * a.abs()
}

/// Area of a water area: its outlines less its islands [m2].
pub fn area(w: &WaterArea) -> f64 {
    w.outer.iter().map(|r| ring_area(r)).sum::<f64>() - w.inner.iter().map(|r| ring_area(r)).sum::<f64>()
}

/// [x_min, x_max, z_min, z_max] of a water area.
fn bbox(w: &WaterArea) -> [f64; 4] {
    w.outer.iter().flatten().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])])
}

/// The spans [x_a, x_b) of the line z = `z` inside a water area (even-odd over all its
/// rings, so islands are out), sorted.
fn spans(w: &WaterArea, z: f64) -> Vec<[f64; 2]> {
    let mut xs = Vec::new();
    for r in w.outer.iter().chain(&w.inner) {
        for i in 0..r.len() {
            let (p, q) = (r[i], r[(i + 1) % r.len()]);
            if (p[1] > z) != (q[1] > z) {
                xs.push(p[0] + (z - p[1]) * (q[0] - p[0]) / (q[1] - p[1]));
            }
        }
    }
    xs.sort_by(|a, b| a.total_cmp(b));
    xs.chunks_exact(2).map(|c| [c[0], c[1]]).collect()
}

/// The nodes (i, k) of a regular grid (node (i, k) at x0 + i cell, z0 + k cell) inside a
/// water area, row by row.
fn nodes_inside(w: &WaterArea, x0: f64, z0: f64, cell: f64, nx: usize, nz: usize, mut f: impl FnMut(usize, usize)) {
    let b = bbox(w);
    let k0 = (((b[2] - z0) / cell).ceil().max(0.0)) as usize;
    let k1 = (((b[3] - z0) / cell).floor()).min(nz as f64 - 1.0);
    if k1 < 0.0 {
        return;
    }
    for k in k0..=(k1 as usize) {
        for s in spans(w, z0 + k as f64 * cell) {
            let i0 = ((s[0] - x0) / cell).ceil().max(0.0);
            let i1 = ((s[1] - x0) / cell).ceil().min(nx as f64);
            let mut i = i0 as usize;
            while (i as f64) < i1 {
                f(i, k);
                i += 1;
            }
        }
    }
}

fn median_and_share(v: &mut [f64], tol: f64) -> (f64, f64) {
    v.sort_by(|a, b| a.total_cmp(b));
    let m = v[v.len() / 2];
    (m, v.iter().filter(|x| (**x - m).abs() <= tol).count() as f64 / v.len() as f64)
}

/// The water bodies of a bake: what goes into the scene, and what the rest of the bake
/// needs to place them.
pub struct Waters {
    pub list: Vec<Water>,
    /// The areas made, each with the index of its water body, for the panorama's cells.
    areas: Vec<(usize, WaterArea)>,
    /// Per node of the scene's grid: 0, or 1 + the index of the water body it is under.
    pub node: Vec<u16>,
    pub report: Vec<String>,
}

/// Find the water bodies among `areas` within `reach` of the scene's grid, measure their
/// levels, make their beds in `grid` (a dense grid: every node present) and mark their
/// nodes in `wet` (the mask the land cover takes its water from).
pub fn make(areas: &[WaterArea], grid: &mut Grid, cop: Option<&Copernicus>, reach: f64, wet: &mut [bool]) -> Waters {
    let (nx, nz, cell) = (grid.fine.nx, grid.fine.nz, grid.fine.cell);
    let (gx0, gz0, gx1, gz1) = (grid.fine.x0, grid.fine.z0, grid.fine.x_max(), grid.fine.z_max());
    let mut out = Waters { list: Vec::new(), areas: Vec::new(), node: vec![0u16; nx * nz], report: Vec::new() };
    let (mut flow, mut small, mut far, mut rough, mut parts) = (0, 0, 0, Vec::new(), Vec::new());
    // The largest first: a water area touching a larger one is part of it.
    let mut order: Vec<(f64, &WaterArea)> = Vec::new();
    for w in areas {
        if flowing(&w.kind) {
            flow += 1;
            continue;
        }
        let a = area(w);
        if a < MIN_AREA {
            small += 1;
            continue;
        }
        let b = bbox(w);
        if b[1] < gx0 - reach || b[0] > gx1 + reach || b[3] < gz0 - reach || b[2] > gz1 + reach {
            far += 1;
            continue;
        }
        order.push((a, w));
    }
    order.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.id.cmp(&y.1.id)));
    for (a, w) in order {
        let b = bbox(w);
        let label = if w.name.is_empty() { format!("water {}", w.id) } else { w.name.clone() };
        // The level: from the lidar nodes inside the outline, else from Copernicus.
        let mut inside = Vec::new();
        nodes_inside(w, gx0, gz0, cell, nx, nz, |i, k| inside.push(k * nx + i));
        let mut hs: Vec<f64> = inside.iter().map(|&j| grid.fine.get(j % nx, j / nx) as f64).filter(|h| h.is_finite()).collect();
        let part_of = out.areas.iter().find(|(_, big)| touches(w, big)).map(|(n, _)| *n);
        let (level, basis) = if let Some(n) = part_of {
            (out.list[n].level, String::new())
        } else if hs.len() >= MIN_NODES {
            let (m, share) = median_and_share(&mut hs, AT_LEVEL);
            if share < FLAT_SHARE {
                rough.push(format!("{label} (lidar: {:.0} % of {} nodes within {AT_LEVEL} m of {m:.2} m)", 100.0 * share, hs.len()));
                continue;
            }
            (m, format!("lidar, median of {} nodes inside the outline, {:.0} % of them within {AT_LEVEL} m", hs.len(), 100.0 * share))
        } else {
            let Some(c) = cop else { continue };
            // Points every 30 m inside the outline (the Copernicus model's own spacing).
            let step = 30.0;
            let mut v = Vec::new();
            let (ci, ck) = (((b[1] - b[0]) / step).ceil() as usize + 1, ((b[3] - b[2]) / step).ceil() as usize + 1);
            nodes_inside(w, b[0], b[2], step, ci, ck, |i, k| {
                if let Some(h) = c.raw(b[0] + i as f64 * step, b[2] + k as f64 * step) {
                    v.push(h);
                }
            });
            if v.len() < 5 {
                small += 1;
                continue;
            }
            let (m, share) = median_and_share(&mut v, 1.0);
            if share < FLAT_SHARE {
                rough.push(format!("{label} (Copernicus: {:.0} % of {} points within 1 m of {m:.1} m)", 100.0 * share, v.len()));
                continue;
            }
            (m + c.offset, format!("Copernicus, median of {} points inside the outline {m:.1} m, {:+.2} m offset", v.len(), c.offset))
        };
        if out.list.len() >= u16::MAX as usize - 1 {
            break;
        }
        let id = part_of.unwrap_or(out.list.len()) as u16 + 1;
        // Its nodes in the grid: those inside the outline at the level, then the nodes at
        // the level joined to them, up to JOIN_REACH outside.
        let mut front: Vec<(usize, u32)> = Vec::new();
        for &j in &inside {
            let h = grid.fine.get(j % nx, j / nx) as f64;
            if out.node[j] == 0 && h.is_finite() && h <= level + AT_LEVEL {
                out.node[j] = id;
                front.push((j, 0));
            }
        }
        let n_in = front.len();
        let max_steps = (JOIN_REACH / cell).round() as u32;
        let mut joined = 0usize;
        // (breadth first: a node's steps are its shortest way out of the outline)
        let mut at = 0;
        while at < front.len() {
            let (j, steps) = front[at];
            at += 1;
            if steps >= max_steps {
                continue;
            }
            let (i, k) = (j % nx, j / nx);
            for (di, dk) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let (ii, kk) = (i as i64 + di, k as i64 + dk);
                if ii < 0 || kk < 0 || ii as usize >= nx || kk as usize >= nz {
                    continue;
                }
                let jj = kk as usize * nx + ii as usize;
                let h = grid.fine.get(ii as usize, kk as usize) as f64;
                if out.node[jj] == 0 && h.is_finite() && h <= level + JOIN {
                    out.node[jj] = id;
                    joined += 1;
                    front.push((jj, steps + 1));
                }
            }
        }
        if let Some(n) = part_of {
            parts.push(format!("{label} of {}", out.list[n].name));
            out.areas.push((n, w.clone()));
            continue;
        }
        out.report.push(format!(
            "water {}: {label}{}, {:.2} km2 in OSM, level {level:.2} m ({basis}){}",
            out.list.len(),
            if w.kind.is_empty() { String::new() } else { format!(" ({})", w.kind) },
            a / 1e6,
            if n_in + joined > 0 { format!("; in the grid {n_in} nodes inside the outline at the level and {joined} joined to them outside it") } else { String::new() }
        ));
        out.areas.push((out.list.len(), w.clone()));
        out.list.push(Water { name: label, level });
    }
    if !parts.is_empty() {
        out.report.push(format!("water areas touching a larger one, made part of it: {}", parts.join(", ")));
    }
    // The beds: steps from the shore (a water node with a dry neighbour; the grid's edge is
    // not a shore), breadth first.
    let mut steps = vec![u32::MAX; nx * nz];
    let mut front = Vec::new();
    for k in 0..nz {
        for i in 0..nx {
            let j = k * nx + i;
            if out.node[j] == 0 {
                continue;
            }
            let dry = [(i.wrapping_sub(1), k), (i + 1, k), (i, k.wrapping_sub(1)), (i, k + 1)].iter().any(|&(a, c)| a < nx && c < nz && out.node[c * nx + a] == 0);
            if dry {
                steps[j] = 0;
                front.push(j);
            }
        }
    }
    let mut at = 0;
    while at < front.len() {
        let j = front[at];
        at += 1;
        let (i, k) = (j % nx, j / nx);
        for (a, c) in [(i.wrapping_sub(1), k), (i + 1, k), (i, k.wrapping_sub(1)), (i, k + 1)] {
            if a < nx && c < nz && out.node[c * nx + a] != 0 && steps[c * nx + a] == u32::MAX {
                steps[c * nx + a] = steps[j] + 1;
                front.push(c * nx + a);
            }
        }
    }
    let mut n_wet = 0usize;
    for j in 0..nx * nz {
        let id = out.node[j];
        if id == 0 {
            continue;
        }
        // (a body with no shore in the grid: all of it far from one)
        let d = if steps[j] == u32::MAX { f64::INFINITY } else { (steps[j] as f64 + 0.5) * cell };
        let bed = out.list[id as usize - 1].level - (0.5 + 0.05 * d).min(8.0);
        grid.fine.set(j % nx, j / nx, bed as f32);
        wet[j] = true;
        n_wet += 1;
    }
    out.report.insert(
        0,
        format!(
            "waters: {} lakes and reservoirs of {} OSM water areas ({flow} flowing waters, {small} under {:.0} ha, {far} beyond the panorama left out{}); {n_wet} grid nodes under water, their ground made a bed",
            out.list.len(),
            areas.len(),
            MIN_AREA / 1e4,
            if rough.is_empty() { String::new() } else { format!("; not flat in the model that measures them, not made: {}", rough.join(", ")) }
        ),
    );
    out
}

impl Waters {
    /// Which water body lies at each node of a grid with the panorama's geometry (0 = none,
    /// else 1 + index): inside the scene's grid what its nodes say (the nearest one), outside
    /// it the outlines.
    pub fn cells(&self, pano: &Dense, grid: &Grid) -> Dense {
        let mut h = vec![0f32; pano.nx * pano.nz];
        if self.list.is_empty() {
            return Dense::default();
        }
        let g = &grid.fine;
        for (n, w) in &self.areas {
            nodes_inside(w, pano.x0, pano.z0, pano.cell, pano.nx, pano.nz, |i, k| {
                let (x, z) = (pano.x0 + i as f64 * pano.cell, pano.z0 + k as f64 * pano.cell);
                if !(x >= g.x0 && x <= g.x_max() && z >= g.z0 && z <= g.z_max()) && h[k * pano.nx + i] == 0.0 {
                    h[k * pano.nx + i] = (*n + 1) as f32;
                }
            });
        }
        for k in 0..pano.nz {
            for i in 0..pano.nx {
                let (x, z) = (pano.x0 + i as f64 * pano.cell, pano.z0 + k as f64 * pano.cell);
                if x >= g.x0 && x <= g.x_max() && z >= g.z0 && z <= g.z_max() {
                    let (gi, gk) = ((((x - g.x0) / g.cell).round() as usize).min(g.nx - 1), (((z - g.z0) / g.cell).round() as usize).min(g.nz - 1));
                    h[k * pano.nx + i] = self.node[gk * g.nx + gi] as f32;
                }
            }
        }
        Dense { x0: pano.x0, z0: pano.z0, cell: pano.cell, nx: pano.nx, nz: pano.nz, h }
    }

    /// Put the panorama's water cells outside the scene's grid 1 m under their water's
    /// level (a bed for the drawn surface to lie over; inside the grid the panorama already
    /// has the grid's beds), and its dry cells within `SHORE_CELLS` of them at least
    /// `SHORE_OVER` over that level: a shore does not lie under its water. (The panorama's
    /// heights are another model's than the level of a water body measured in the lidar,
    /// and some metres off it. SIMPLIFICATION: the ground below a dam that close to its
    /// reservoir is raised too.) Returns the numbers of cells: bedded, raised.
    pub fn bed_panorama(&self, pano: &mut Dense, cells: &Dense, grid: &Grid) -> (usize, usize) {
        const SHORE_CELLS: usize = 2;
        const SHORE_OVER: f32 = 0.5;
        let g = &grid.fine;
        let outside = |j: usize| {
            let (x, z) = (pano.x0 + (j % pano.nx) as f64 * pano.cell, pano.z0 + (j / pano.nx) as f64 * pano.cell);
            !(x >= g.x0 && x <= g.x_max() && z >= g.z0 && z <= g.z_max())
        };
        let (mut bedded, mut raised) = (0, 0);
        for j in 0..cells.h.len() {
            let id = cells.h[j] as usize;
            if id != 0 && outside(j) {
                pano.h[j] = (self.list[id - 1].level - 1.0) as f32;
                bedded += 1;
            }
        }
        let (nx, nz) = (cells.nx, cells.nz);
        for k in 0..nz {
            for i in 0..nx {
                let j = k * nx + i;
                if cells.h[j] != 0.0 || !outside(j) {
                    continue;
                }
                // The highest water within reach.
                let mut level = f32::NEG_INFINITY;
                for kk in k.saturating_sub(SHORE_CELLS)..=(k + SHORE_CELLS).min(nz - 1) {
                    for ii in i.saturating_sub(SHORE_CELLS)..=(i + SHORE_CELLS).min(nx - 1) {
                        let id = cells.h[kk * nx + ii] as usize;
                        if id != 0 {
                            level = level.max(self.list[id - 1].level as f32);
                        }
                    }
                }
                if pano.h[j] < level + SHORE_OVER {
                    pano.h[j] = level + SHORE_OVER;
                    raised += 1;
                }
            }
        }
        (bedded, raised)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(id: u64, kind: &str, x: f64, z: f64, s: f64) -> WaterArea {
        WaterArea { id, name: format!("w{id}"), kind: kind.into(), outer: vec![vec![[x, z], [x + s, z], [x + s, z + s], [x, z + s]]], inner: Vec::new() }
    }

    #[test]
    fn spans_leave_islands_out() {
        let mut w = square(1, "lake", 0.0, 0.0, 100.0);
        w.inner.push(vec![[40.0, 40.0], [60.0, 40.0], [60.0, 60.0], [40.0, 60.0]]);
        assert_eq!(spans(&w, 10.0), vec![[0.0, 100.0]]);
        assert_eq!(spans(&w, 50.0), vec![[0.0, 40.0], [60.0, 100.0]]);
        assert!((area(&w) - 9600.0).abs() < 1e-9);
        let mut n = 0;
        nodes_inside(&w, 0.0, 0.0, 10.0, 11, 11, |_, _| n += 1);
        // (rows z = 0 .. 90 and columns x = 0 .. 90, the far edges left to the next area:
        // 10 x 10 nodes, less the island's 2 x 2 on rows 40 and 50)
        assert_eq!(n, 10 * 10 - 4);
    }

    /// A lake at 65 m in a bowl and one at 570 m on a shelf, a river reach and a pond
    /// under a hectare: two water bodies, each at its own level, with beds.
    #[test]
    fn lakes_get_their_own_levels_and_beds() {
        let (nx, nz, cell) = (300usize, 200usize, 2.0);
        let mut h = vec![0f32; nx * nz];
        for k in 0..nz {
            for i in 0..nx {
                let (x, z) = (i as f64 * cell, k as f64 * cell);
                // Lake A: x 40..240, z 40..200 at 65 m, shore rising 5 cm a metre; its
                // outline is drawn 10 m short of the water on the west side.
                let a = (40.0 - x).max(x - 240.0).max(40.0 - z).max(z - 200.0);
                // Lake B: x 400..520, z 240..360 at 570 m on a shelf at 572 m.
                let b = (400.0 - x).max(x - 520.0).max(240.0 - z).max(z - 360.0);
                h[k * nx + i] = if b <= 0.0 {
                    570.0
                } else if x > 360.0 {
                    572.0 + 0.5 * b.min(20.0)
                } else if a <= 0.0 {
                    65.0
                } else {
                    65.0 + 0.05 * a
                } as f32;
            }
        }
        let mut grid = Grid::dense(0.0, 0.0, cell, nx, nz, h.clone());
        let lake_a = WaterArea { id: 10, name: "A".into(), kind: "lake".into(), outer: vec![vec![[50.0, 40.0], [240.0, 40.0], [240.0, 200.0], [50.0, 200.0]]], inner: Vec::new() };
        // (a marina mapped as its own area in the lake's south-east corner: part of it)
        let marina = WaterArea { id: 12, name: "marina".into(), kind: "".into(), outer: vec![vec![[130.0, 100.0], [240.0, 100.0], [240.0, 200.0], [130.0, 200.0]]], inner: Vec::new() };
        let areas = vec![square(1, "river", 250.0, 10.0, 105.0), square(2, "pond", 300.0, 300.0, 50.0), square(11, "", 400.0, 240.0, 120.0), marina, lake_a];
        let mut wet = vec![false; nx * nz];
        let w = make(&areas, &mut grid, None, 1000.0, &mut wet);
        assert_eq!(w.list.len(), 2, "{:?}", w.report);
        assert!(w.report.iter().any(|l| l.contains("marina of A")), "{:?}", w.report);
        assert_eq!(w.list[0].name, "A");
        assert!((w.list[0].level - 65.0).abs() < 1e-6 && (w.list[1].level - 570.0).abs() < 1e-6, "{:?}", w.list);
        let at = |x: f64, z: f64| (z / cell) as usize * nx + (x / cell) as usize;
        // In the middle of each: under water, the bed below its own level.
        for (p, id, level) in [([140.0, 120.0], 1u16, 65.0), ([460.0, 300.0], 2, 570.0)] {
            let j = at(p[0], p[1]);
            assert_eq!(w.node[j], id);
            assert!(wet[j]);
            let bed = grid.fine.get(j % nx, j / nx) as f64;
            assert!(bed < level - 2.0 && bed >= level - 8.0, "bed {bed} under {level}");
        }
        // The water the outline left out on the west side is joined (x 40..50), and so is
        // the first node of shore, no more than JOIN over the level.
        assert_eq!(w.node[at(44.0, 120.0)], 1);
        assert_eq!(w.node[at(39.0, 120.0)], 1);
        assert_eq!(w.node[at(36.0, 120.0)], 0);
        assert!(!wet[at(30.0, 120.0)]);
        // At the shore the bed is half a metre down, and it deepens inwards.
        let shore = grid.fine.get(19, 60) as f64;
        assert!((shore - (65.0 - 0.5 - 0.05 * 0.5 * cell)).abs() < 0.011, "{shore}");
        assert!((grid.fine.get(20, 60) as f64) < shore && (grid.fine.get(40, 60) as f64) < shore - 1.0);
        // Dry ground is untouched.
        assert_eq!(grid.fine.get(5, 5), h[5 * nx + 5]);
        // The panorama's cells: inside the grid what the nodes say.
        let pano = Dense { x0: -120.0, z0: -120.0, cell: 60.0, nx: 16, nz: 12, h: vec![100.0; 16 * 12] };
        let cells = w.cells(&pano, &grid);
        let c = |x: f64, z: f64| cells.h[((z + 120.0) / 60.0) as usize * 16 + ((x + 120.0) / 60.0) as usize];
        assert_eq!(c(120.0, 120.0), 1.0);
        assert_eq!(c(480.0, 300.0), 2.0);
        assert_eq!(c(0.0, 0.0), 0.0);
    }
}
