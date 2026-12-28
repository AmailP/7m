//! Files in degrees on one common pixel grid, whose pixels are copies of a metric grid's cells,
//! and that grid, found again under them.

use crate::heights::Tile;
use crate::lidar::Files;
use crate::system::System;
use m7_inputs::Entry;
use std::collections::HashMap;

pub struct Mosaic {
    /// Pixel size [deg] (longitude, latitude).
    pub dlon: f64,
    pub dlat: f64,
    /// Centre of global pixel (0, 0) [deg]; columns go east, rows go south.
    lon0: f64,
    lat0: f64,
    tw: i64,
    th: i64,
    tiles: HashMap<(i64, i64), Vec<f64>>,
}

impl Mosaic {
    /// These files as one.
    pub fn load(files: &Files) -> Result<Mosaic, String> {
        let mut m = Mosaic { dlon: 0.0, dlat: 0.0, lon0: 0.0, lat0: 0.0, tw: 0, th: 0, tiles: HashMap::new() };
        for e in &files.entries {
            m.add(files, e)?;
        }
        Ok(m)
    }

    fn add(&mut self, files: &Files, e: &Entry) -> Result<(), String> {
        let t = Tile::of(files, e)?;
        let [lon, dlon, a, lat, b, down] = t.place;
        if !matches!(t.system, System::Degrees) || a != 0.0 || b != 0.0 || dlon <= 0.0 || down >= 0.0 {
            return Err(format!("{}: its pixels are not rows of degrees from the north-west, as copies of a metric grid are", t.path));
        }
        let (dlat, w, h) = (-down, t.cols as i64, t.rows as i64);
        if self.tiles.is_empty() {
            (self.dlon, self.dlat, self.lon0, self.lat0, self.tw, self.th) = (dlon, dlat, lon, lat, w, h);
        } else if (dlon - self.dlon).abs() > 1e-6 * self.dlon || (dlat - self.dlat).abs() > 1e-6 * self.dlat || w != self.tw || h != self.th {
            return Err(format!("{}: pixel size or tile size differs from the other tiles", t.path));
        }
        let (fc, fr) = ((lon - self.lon0) / self.dlon, (self.lat0 - lat) / self.dlat);
        let (col, row) = (fc.round() as i64, fr.round() as i64);
        if (fc - col as f64).abs() > 0.01 || (fr - row as f64).abs() > 0.01 || col.rem_euclid(w) != 0 || row.rem_euclid(h) != 0 {
            return Err(format!("{}: tile is not on the common tile grid", t.path));
        }
        if self.tiles.insert((col / w, row / h), t.heights(files, e)?).is_some() {
            return Err(format!("{}: a second tile for one place", t.path));
        }
        Ok(())
    }

    /// Global pixel (col east, row south); NaN when missing or outside the tiles.
    pub fn pixel(&self, col: i64, row: i64) -> f64 {
        let (tc, tr) = (col.div_euclid(self.tw), row.div_euclid(self.th));
        match self.tiles.get(&(tc, tr)) {
            Some(d) => d[(row.rem_euclid(self.th) * self.tw + col.rem_euclid(self.tw)) as usize],
            None => f64::NAN,
        }
    }
}

/// A regular UTM grid recovered from a mosaic (see [`Mosaic::lattice`]): node (i, k) is at
/// easting `e0 + i * cell`, northing `n0 - k * cell` (row 0 north); NaN = no data.
pub struct UtmGrid {
    pub e0: f64,
    pub n0: f64,
    pub cell: f64,
    pub nx: usize,
    pub nz: usize,
    pub h: Vec<f64>,
}

impl Mosaic {
    /// Pixel centre (lat, lon) of global pixel (col, row).
    fn centre(&self, col: i64, row: i64) -> (f64, f64) {
        (self.lat0 - row as f64 * self.dlat, self.lon0 + col as f64 * self.dlon)
    }

    /// Global (col, row) of the pixel whose centre is nearest to (lat, lon).
    fn nearest(&self, lat: f64, lon: f64) -> (i64, i64) {
        (((lon - self.lon0) / self.dlon).round() as i64, ((self.lat0 - lat) / self.dlat).round() as i64)
    }

    /// Many products are made by nearest-neighbour resampling of a metric grid (UTM,
    /// `cell` m) to geographic pixels; the values then repeat (pixels smaller than the
    /// grid) or skip rows / columns (pixels larger), which shows as stripes and up to half
    /// a cell of position error when resampled again. Detect that: the phase (easting,
    /// northing of a node, modulo `cell`) of the source grid in UTM `zone`, if the pixels
    /// fit it (adjacent pixels mapping to the same node are equal in > 80 % of cases, those
    /// mapping to different nodes in < 10 %). Also returns the fraction of equal pairs.
    pub fn lattice(&self, zone: u32, cell: f64) -> Option<([f64; 2], f64)> {
        use crate::geo::latlon_to_utm;
        // Pairs of valid neighbours (east, south) over all tiles, every 7th pixel.
        let mut pairs: Vec<([f64; 2], [f64; 2], f64, f64)> = Vec::new(); // (a, b, values)
        let mut keys: Vec<&(i64, i64)> = self.tiles.keys().collect();
        keys.sort();
        for &(tc, tr) in keys {
            for r in (3..self.th - 3).step_by(7) {
                for c in (3..self.tw - 3).step_by(7) {
                    let (col, row) = (tc * self.tw + c, tr * self.th + r);
                    let v = self.pixel(col, row);
                    if !v.is_finite() {
                        continue;
                    }
                    let (la, lo) = self.centre(col, row);
                    let a = latlon_to_utm(la, lo, zone);
                    for (dc, dr) in [(1, 0), (0, 1)] {
                        let w = self.pixel(col + dc, row + dr);
                        if w.is_finite() {
                            let (lb, lob) = self.centre(col + dc, row + dr);
                            pairs.push((a, latlon_to_utm(lb, lob, zone), v, w));
                        }
                    }
                }
            }
        }
        if pairs.len() < 1000 {
            return None;
        }
        let node = |x: f64, ph: f64| ((x - ph) / cell).round() as i64;
        // Per axis: equality rate of pairs that map to the same node vs to different
        // nodes, as a function of the phase; and the mean |difference| of pairs two nodes
        // apart vs one apart (a skipped node doubles the step).
        let steps = (cell / 0.01).round() as usize;
        let score = |axis: usize, ph: f64| -> (f64, f64, f64) {
            let (mut same, mut eq_same, mut diff, mut eq_diff) = (0usize, 0usize, 0usize, 0usize);
            for (a, b, va, vb) in &pairs {
                // Only pairs that step along this axis.
                if (a[axis] - b[axis]).abs() < 0.5 * cell * 0.5 || (a[1 - axis] - b[1 - axis]).abs() > 0.25 * cell {
                    continue;
                }
                let eq = (va == vb) as usize;
                if node(a[axis], ph) == node(b[axis], ph) {
                    same += 1;
                    eq_same += eq;
                } else {
                    diff += 1;
                    eq_diff += eq;
                }
            }
            (same as f64, eq_same as f64 / same.max(1) as f64, eq_diff as f64 / diff.max(1) as f64)
        };
        let mut phase = [f64::NAN; 2];
        let mut rate = 0.0;
        for axis in 0..2 {
            // An axis with pixels smaller than the cell has same-node pairs.
            let mut best = (f64::NEG_INFINITY, 0.0, 0.0, 0.0);
            for k in 0..steps {
                let ph = k as f64 * 0.01;
                let (n, es, ed) = score(axis, ph);
                if n > 100.0 && es - ed > best.0 {
                    best = (es - ed, ph, es, ed);
                }
            }
            if best.0.is_finite() {
                if best.2 < 0.8 || best.3 > 0.1 {
                    return None;
                }
                phase[axis] = best.1;
                rate = best.2;
            }
        }
        // Axes with pixels larger than the cell: skipped nodes. Pairs whose nodes differ by
        // two should step about twice as far as pairs one node apart.
        for axis in 0..2 {
            if phase[axis].is_finite() {
                continue;
            }
            let mut best = (0.0, f64::NAN);
            for k in 0..steps {
                let ph = k as f64 * 0.01;
                let (mut s1, mut n1, mut s2, mut n2) = (0.0, 0usize, 0.0, 0usize);
                for (a, b, va, vb) in &pairs {
                    let d = (node(a[axis], ph) - node(b[axis], ph)).abs();
                    if d == 0 || d > 2 || (a[1 - axis] - b[1 - axis]).abs() > 0.5 * cell {
                        continue;
                    }
                    let dh = (va - vb).abs();
                    if d == 1 {
                        s1 += dh;
                        n1 += 1;
                    } else {
                        s2 += dh;
                        n2 += 1;
                    }
                }
                if n1 > 100 && n2 > 30 {
                    let ratio = (s2 / n2 as f64) / (s1 / n1 as f64).max(1e-9);
                    if ratio > best.0 {
                        best = (ratio, ph);
                    }
                }
            }
            if best.0 < 1.5 {
                return None;
            }
            phase[axis] = best.1;
        }
        Some((phase, rate))
    }

    /// The source grid's nodes over [e_min, e_max] x [n_min, n_max] (UTM `zone`) with node
    /// phase `phase` and spacing `cell`: each node takes the value of a pixel whose centre
    /// is nearest to that node (the inverse of the nearest-neighbour resampling); nodes no
    /// pixel carried are filled along their column (cubic, else linear), else NaN.
    pub fn reconstruct(&self, zone: u32, phase: [f64; 2], cell: f64, bounds: [f64; 4]) -> UtmGrid {
        use crate::geo::{latlon_to_utm, utm_to_latlon};
        let e0 = phase[0] + cell * ((bounds[0] - phase[0]) / cell).ceil();
        let n0 = phase[1] + cell * ((bounds[3] - phase[1]) / cell).floor();
        let nx = ((bounds[2] - e0) / cell).floor() as usize + 1;
        let nz = ((n0 - bounds[1]) / cell).floor() as usize + 1;
        let mut h = vec![f64::NAN; nx * nz];
        let mut carried = vec![false; nx * nz];
        // Rows in parallel (each node is independent; the result does not depend on the
        // number of threads).
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
        let rows_per = nz.div_ceil(threads).max(1);
        std::thread::scope(|sc| {
            for (band, (hb, cb)) in h.chunks_mut(rows_per * nx).zip(carried.chunks_mut(rows_per * nx)).enumerate() {
                sc.spawn(move || {
                    let k0 = band * rows_per;
                    for (kr, (hrow, crow)) in hb.chunks_mut(nx).zip(cb.chunks_mut(nx)).enumerate() {
                        let k = k0 + kr;
                        for i in 0..nx {
                            let (e, n) = (e0 + i as f64 * cell, n0 - k as f64 * cell);
                            let ll = utm_to_latlon(e, n, zone);
                            let (c, r) = self.nearest(ll[0], ll[1]);
                            // The pixel nearest to the node, or a neighbour, whose own nearest
                            // node is this one.
                            let mut best: Option<(f64, f64)> = None;
                            for dr in -1..=1 {
                                for dc in -1..=1 {
                                    let (la, lo) = self.centre(c + dc, r + dr);
                                    let u = latlon_to_utm(la, lo, zone);
                                    let (ni, nk) = (((u[0] - e0) / cell).round(), ((n0 - u[1]) / cell).round());
                                    if ni != i as f64 || nk != k as f64 {
                                        continue;
                                    }
                                    let d = (u[0] - e).hypot(u[1] - n);
                                    let v = self.pixel(c + dc, r + dr);
                                    if best.is_none_or(|b| d < b.0) {
                                        best = Some((d, v));
                                    }
                                }
                            }
                            if let Some((_, v)) = best {
                                crow[i] = true;
                                hrow[i] = v;
                            }
                        }
                    }
                });
            }
        });
        let get = |h: &[f64], i: usize, k: i64| if k < 0 || k >= nz as i64 { f64::NAN } else { h[k as usize * nx + i] };
        let src = h.clone();
        for k in 0..nz {
            for i in 0..nx {
                if carried[k * nx + i] {
                    continue;
                }
                let kk = k as i64;
                // Column neighbours; a skipped row has carried rows on both sides.
                let (a, b, c, d) = (get(&src, i, kk - 2), get(&src, i, kk - 1), get(&src, i, kk + 1), get(&src, i, kk + 2));
                let v = if a.is_finite() && b.is_finite() && c.is_finite() && d.is_finite() {
                    (-a + 9.0 * b + 9.0 * c - d) / 16.0
                } else if b.is_finite() && c.is_finite() {
                    0.5 * (b + c)
                } else {
                    f64::NAN
                };
                h[k * nx + i] = v;
            }
        }
        UtmGrid { e0, n0, cell, nx, nz, h }
    }
}
