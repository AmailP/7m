//! COMPARISON ONLY (`m7-bake --compare-sitr`): the national lidar terrain model (the bake's
//! terrain source) against the regional 2 m model `dem_2m.tif` if it is still in the data
//! folder. Height differences on land and along the route, the horizontal offset between
//! the two, no-data coverage and where they disagree by more than 1 m. Nothing here is
//! needed to bake.

use super::input::{self, Dem};
use super::line::{self, P2};
use crate::geo::LocalFrame;
use crate::Scene;
use std::path::Path;

fn stats(v: &mut [f64]) -> String {
    if v.is_empty() {
        return "no samples".into();
    }
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    let rms = (v.iter().map(|x| x * x).sum::<f64>() / n).sqrt();
    let sd = (v.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / n).sqrt();
    v.sort_by(|a, b| a.total_cmp(b));
    let med = v[v.len() / 2];
    let mut a: Vec<f64> = v.iter().map(|x| x.abs()).collect();
    a.sort_by(|a, b| a.total_cmp(b));
    let p95 = a[((a.len() as f64 * 0.95) as usize).min(a.len() - 1)];
    let mut dm: Vec<f64> = v.iter().map(|x| (x - med).abs()).collect();
    dm.sort_by(|a, b| a.total_cmp(b));
    let p95m = dm[((dm.len() as f64 * 0.95) as usize).min(dm.len() - 1)];
    format!(
        "n {}, mean {:+.2} m, median {:+.2} m, rms {:.2} m (sd {:.2}), p95 |d| {:.2} m (p95 |d - median| {:.2} m), min {:+.2} / max {:+.2} m",
        v.len(),
        mean,
        med,
        rms,
        sd,
        p95,
        p95m,
        v[0],
        v[v.len() - 1]
    )
}

/// The comparison report. `scene`: the baked scene (for the route's centre line).
pub fn compare_sitr(dir: &Path, scene: &Scene) -> Result<Vec<String>, String> {
    let m = input::read_manifest(dir)?;
    let frame = LocalFrame { origin: m.origin_utm, zone: m.zone };
    let sitr = input::read_sitr(dir, &frame, &m)?;
    let mase = input::read_lidar(dir, &frame, &m)?.dtm;
    let mut out = vec!["MASE lidar DTM (bake source) vs regional SITR 2 m model (comparison only); d = MASE - SITR".to_string()];
    if (sitr.x0 - mase.x0).abs() > 1e-6 || (sitr.z0 - mase.z0).abs() > 1e-6 || sitr.nx != mase.nx || sitr.nz != mase.nz {
        out.push(format!("  grids differ (SITR {}x{} at ({:.2}, {:.2}), MASE {}x{} at ({:.2}, {:.2})); SITR sampled bilinearly", sitr.nx, sitr.nz, sitr.x0, sitr.z0, mase.nx, mase.nz, mase.x0, mase.z0));
    }
    let (nx, nz) = (mase.nx, mase.nz);
    let pos = |i: usize, k: usize| [mase.x0 + i as f64 * mase.cell, mase.z0 + k as f64 * mase.cell];
    let s_at = |i: usize, k: usize| {
        let p = pos(i, k);
        sitr.sample(p[0], p[1])
    };
    // Coverage.
    let (mut both, mut only_s, mut only_m, mut none) = (0usize, 0usize, 0usize, 0usize);
    let mut d_all = Vec::new();
    let mut diff = vec![f64::NAN; nx * nz];
    for k in 0..nz {
        for i in 0..nx {
            let (a, b) = (mase.at(i, k), s_at(i, k));
            match (a.is_finite(), b.is_finite()) {
                (true, true) => {
                    both += 1;
                    if b > 0.5 {
                        d_all.push(a - b);
                        diff[k * nx + i] = a - b;
                    }
                }
                (false, true) => only_s += 1,
                (true, false) => only_m += 1,
                _ => none += 1,
            }
        }
    }
    let tot = (nx * nz) as f64;
    out.push(format!(
        "  coverage of the {}x{} window ({:.1} km2): both {:.1} %, SITR only {:.2} % ({} px), MASE only {:.2} % ({} px), neither (sea) {:.1} %",
        nx,
        nz,
        tot * mase.cell * mase.cell / 1e6,
        100.0 * both as f64 / tot,
        100.0 * only_s as f64 / tot,
        only_s,
        100.0 * only_m as f64 / tot,
        only_m,
        100.0 * none as f64 / tot
    ));
    out.push(format!("  land (both valid, SITR > 0.5 m): {}", stats(&mut d_all.clone())));
    // Where only one has data: which side of the OSM coastline.
    {
        let ways = input::read_osm(dir, &frame)?;
        let coast = super::ground::coastline(&ways);
        let (mut s_land, mut s_sea, mut m_land, mut m_sea) = (0, 0, 0, 0);
        let mut shore = Vec::new();
        for k in 0..nz {
            for i in 0..nx {
                let (a, b) = (mase.at(i, k).is_finite(), s_at(i, k).is_finite());
                if a == b && !a {
                    continue;
                }
                let p = pos(i, k);
                let sd = super::ground::sea_side(&coast, p);
                if a != b {
                    match (b, sd > 0.0) {
                        (true, false) => s_land += 1,
                        (true, true) => s_sea += 1,
                        (false, false) => m_land += 1,
                        (false, true) => m_sea += 1,
                    }
                }
                // Beach heights 2-6 m inland of the coastline (vertical datum check).
                if a && b && sd < -2.0 && sd > -6.0 {
                    shore.push((mase.at(i, k), s_at(i, k)));
                }
            }
        }
        out.push(format!("  data on one side only: SITR only {s_land} px inland of the OSM coastline, {s_sea} px seaward; MASE only {m_land} px inland, {m_sea} px seaward"));
        let mut a: Vec<f64> = shore.iter().map(|x| x.0).collect();
        let mut b: Vec<f64> = shore.iter().map(|x| x.1).collect();
        a.sort_by(|x, y| x.total_cmp(y));
        b.sort_by(|x, y| x.total_cmp(y));
        if !a.is_empty() {
            out.push(format!(
                "  ground 2-6 m inland of the OSM coastline ({} px): median MASE {:.2} m, SITR {:.2} m; 10th percentile MASE {:.2} m, SITR {:.2} m",
                a.len(),
                a[a.len() / 2],
                b[b.len() / 2],
                a[a.len() / 10],
                b[b.len() / 10]
            ));
        }
    }
    // Disagreement vs canopy / buildings in the lidar surface model.
    if let Some(dsm) = input::read_lidar(dir, &frame, &m)?.dsm {
        let (mut low_veg, mut low, mut all_veg, mut all) = (0usize, 0usize, 0usize, 0usize);
        for k in 0..nz {
            for i in 0..nx {
                let d = diff[k * nx + i];
                let c = dsm.at(i, k) - mase.at(i, k);
                if !d.is_finite() || !c.is_finite() {
                    continue;
                }
                all += 1;
                all_veg += (c > 2.0) as usize;
                if d < -1.0 {
                    low += 1;
                    low_veg += (c > 2.0) as usize;
                }
            }
        }
        out.push(format!(
            "  of the land pixels where MASE is more than 1 m lower, {:.0} % lie under canopy / roofs (lidar DSM - DTM > 2 m), against {:.0} % of all land pixels",
            100.0 * low_veg as f64 / low.max(1) as f64,
            100.0 * all_veg as f64 / all.max(1) as f64
        ));
    }

    // Along the route's centre line (open part), every metre.
    let r0 = &scene.roads[0];
    let mut d_road = Vec::new();
    let mut road_pts: Vec<(f64, P2)> = Vec::new();
    for s in r0.samples.iter().filter(|s| s.flags & crate::format::flags::CLOSED == 0) {
        let (a, b) = (mase.sample(s.p[0], s.p[1]), sitr.sample(s.p[0], s.p[1]));
        road_pts.push((s.s, s.p));
        if a.is_finite() && b.is_finite() {
            d_road.push(a - b);
        }
    }
    out.push(format!("  route centre line ({} m): {}", road_pts.len(), stats(&mut d_road.clone())));
    // The route's profile from either model (same centre line and rules).
    {
        let pts: Vec<P2> = r0.samples.iter().map(|s| s.p).collect();
        let nrm: Vec<P2> = r0.samples.iter().map(|s| s.n).collect();
        let open: Vec<usize> = (0..r0.samples.len()).filter(|&i| r0.samples[i].flags & crate::format::flags::CLOSED == 0).collect();
        for (name, dem) in [("SITR", &sitr), ("MASE", &mase)] {
            let p = super::road::profile_with(dem, &pts, &nrm, 0.10, &[]);
            let ys: Vec<f64> = open.iter().map(|&i| p.y[i]).collect();
            let g = open.iter().map(|&i| p.dy[i].abs()).fold(0.0, f64::max);
            out.push(format!(
                "  route profile from {name}: height {:.1} .. {:.1} m, max gradient {:.1} %, min vertical radius {:.0} m, dips filled {} m, cut down {} m",
                ys.iter().copied().fold(f64::INFINITY, f64::min),
                ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                100.0 * g,
                super::min_vertical_radius(&ys),
                p.dips,
                p.cut
            ));
        }
    }
    // Per 250 m of route.
    let mut per = Vec::new();
    for chunk in road_pts.chunks(250) {
        let mut v: Vec<f64> = chunk.iter().filter_map(|(_, p)| {
            let (a, b) = (mase.sample(p[0], p[1]), sitr.sample(p[0], p[1]));
            (a.is_finite() && b.is_finite()).then_some(a - b)
        }).collect();
        if v.is_empty() {
            continue;
        }
        v.sort_by(|a, b| a.total_cmp(b));
        per.push(format!("{:.0}: {:+.2}", chunk[0].0, v[v.len() / 2]));
    }
    out.push(format!("  route, median d per 250 m from s = ...: {}", per.join(", ")));

    // Horizontal offset: shift the MASE sampling point by (dx, dz) and minimise the spread
    // of d (sd over land pixels with |d| < 3 m, every 3rd pixel; slopes carry the signal).
    let mut pts: Vec<([f64; 2], f64, f64)> = Vec::new(); // local (x, z), sitr, slope
    for k in (2..nz - 2).step_by(3) {
        for i in (2..nx - 2).step_by(3) {
            let d = diff[k * nx + i];
            if !d.is_finite() || d.abs() > 3.0 {
                continue;
            }
            let p = pos(i, k);
            let e = 2.0;
            let gx = (sitr.sample(p[0] + e, p[1]) - sitr.sample(p[0] - e, p[1])) / (2.0 * e);
            let gz = (sitr.sample(p[0], p[1] + e) - sitr.sample(p[0], p[1] - e)) / (2.0 * e);
            let sl = gx.hypot(gz);
            if sl.is_finite() {
                pts.push((p, sitr.sample(p[0], p[1]), sl));
            }
        }
    }
    let spread = |dx: f64, dn: f64| -> f64 {
        // dx metres east, dn metres north (local z is south).
        let mut v = Vec::with_capacity(pts.len());
        for (p, s, _) in &pts {
            let a = mase.sample(p[0] + dx, p[1] - dn);
            if a.is_finite() {
                v.push(a - s);
            }
        }
        let n = v.len() as f64;
        let mean = v.iter().sum::<f64>() / n;
        (v.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / n).sqrt()
    };
    let mut best = (f64::INFINITY, 0.0, 0.0);
    let step = 0.5;
    for a in -8..=8 {
        for b in -8..=8 {
            let (dx, dn) = (a as f64 * step, b as f64 * step);
            let s = spread(dx, dn);
            if s < best.0 {
                best = (s, dx, dn);
            }
        }
    }
    // Refine at 0.1 m.
    let (cx, cn) = (best.1, best.2);
    for a in -5..=5 {
        for b in -5..=5 {
            let (dx, dn) = (cx + a as f64 * 0.1, cn + b as f64 * 0.1);
            let s = spread(dx, dn);
            if s < best.0 {
                best = (s, dx, dn);
            }
        }
    }
    let s0 = spread(0.0, 0.0);
    out.push(format!(
        "  horizontal offset (MASE sampled at SITR point + shift; minimises sd of d over {} land pixels with |d| < 3 m): best shift {:+.1} m east, {:+.1} m north (sd {:.3} m there, {:.3} m unshifted). I.e. a feature in MASE lies {:.1} m east / {:.1} m north of the same feature in SITR.",
        pts.len(),
        best.1,
        best.2,
        best.0,
        s0,
        best.1,
        best.2
    ));
    // Steep pixels only (slope > 0.5): the same estimate, less diluted.
    let steep: Vec<usize> = (0..pts.len()).filter(|&i| pts[i].2 > 0.5).collect();
    out.push(format!("  ({} of those pixels steeper than 1:2)", steep.len()));

    // Where they disagree by more than 1 m: 8-connected components on land.
    let mut seen = vec![false; nx * nz];
    let mut comps: Vec<(usize, f64, f64, P2, f64)> = Vec::new(); // (pixels, mean d, max |d|, centroid, area m2)
    for start in 0..nx * nz {
        if seen[start] || !(diff[start].abs() > 1.0) {
            continue;
        }
        let mut stack = vec![start];
        seen[start] = true;
        let (mut n, mut sum, mut mx, mut cx, mut cz) = (0usize, 0.0, 0.0f64, 0.0, 0.0);
        while let Some(j) = stack.pop() {
            let (i, k) = (j % nx, j / nx);
            n += 1;
            sum += diff[j];
            mx = mx.max(diff[j].abs());
            let p = pos(i, k);
            cx += p[0];
            cz += p[1];
            for dk in -1i64..=1 {
                for di in -1i64..=1 {
                    let (ii, kk) = (i as i64 + di, k as i64 + dk);
                    if ii < 0 || kk < 0 || ii >= nx as i64 || kk >= nz as i64 {
                        continue;
                    }
                    let q = kk as usize * nx + ii as usize;
                    if !seen[q] && diff[q].abs() > 1.0 {
                        seen[q] = true;
                        stack.push(q);
                    }
                }
            }
        }
        comps.push((n, sum / n as f64, mx, [cx / n as f64, cz / n as f64], n as f64 * mase.cell * mase.cell));
    }
    let n_over: usize = comps.iter().map(|c| c.0).sum();
    comps.sort_by(|a, b| b.0.cmp(&a.0));
    out.push(format!("  |d| > 1 m on {} land pixels ({:.1} % of land) in {} patches; largest, and every patch of 100 m2 or more within 40 m of the route:", n_over, 100.0 * n_over as f64 / d_all.len().max(1) as f64, comps.len()));
    let near_route = |p: P2| road_pts.iter().map(|(s, q)| (line::dist(*q, p), *s)).fold((f64::INFINITY, 0.0), |a, b| if b.0 < a.0 { b } else { a });
    let mut shown = 0;
    for c in &comps {
        let (dr, s) = near_route(c.3);
        if shown < 12 || (c.4 >= 100.0 && dr < 40.0) {
            out.push(format!("    {:6.0} m2 at ({:6.0}, {:5.0}): mean d {:+.2} m, max |d| {:.1} m; {:.0} m from the route (s = {:.0} m)", c.4, c.3[0], c.3[1], c.1, c.2, dr, s));
            shown += 1;
        }
        if shown > 40 {
            break;
        }
    }
    Ok(out)
}

/// Write a false-colour map of d = MASE - SITR (red: MASE higher, blue: lower, full at
/// 3 m; black: no data) as PNG.
pub fn diff_map(dir: &Path, path: &Path) -> Result<(), String> {
    let m = input::read_manifest(dir)?;
    let frame = LocalFrame { origin: m.origin_utm, zone: m.zone };
    let sitr = input::read_sitr(dir, &frame, &m)?;
    let mase: Dem = input::read_lidar(dir, &frame, &m)?.dtm;
    let mut img = image::RgbImage::new(mase.nx as u32, mase.nz as u32);
    for k in 0..mase.nz {
        for i in 0..mase.nx {
            let p = [mase.x0 + i as f64 * mase.cell, mase.z0 + k as f64 * mase.cell];
            let d = mase.at(i, k) - sitr.sample(p[0], p[1]);
            let px = if !d.is_finite() {
                [0, 0, 0]
            } else {
                let t = (d / 3.0).clamp(-1.0, 1.0);
                if t >= 0.0 {
                    [200, (200.0 * (1.0 - t)) as u8, (200.0 * (1.0 - t)) as u8]
                } else {
                    [(200.0 * (1.0 + t)) as u8, (200.0 * (1.0 + t)) as u8, 200]
                }
            };
            img.put_pixel(i as u32, k as u32, image::Rgb(px));
        }
    }
    img.save(path).map_err(|e| format!("{}: {e}", path.display()))
}
