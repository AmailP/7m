//! A gridded elevation model in projected GeoTIFF files of any UTM zone (`terrain.format`
//! `"geotiff-utm"` in `window.json`): read whole, kept as its own posts, and interpolated
//! onto the scene's nodes, which may lie in another zone (the posts are reached through
//! latitude and longitude).
//!
//! Made for a model much coarser than the scene's 2 m grid (a 10 m one): every scene node
//! is interpolated from the posts round it, bicubically (Catmull-Rom, the Keys kernel with
//! a = -0.5, as `Mosaic::sample`). Why bicubic and not bilinear: sampled every 2 m, a
//! bilinear surface over 10 m posts is a quilt of twisted planes whose slope jumps on
//! every post line, a crease every 10 m that the shading shows and the wheels feel off the
//! road; the cubic passes through the posts as well, with a slope that is continuous
//! across them. Its cost is a small overshoot beside a sharp break of slope (a lava front,
//! a cliff edge), at most about 7 % of the step there by the kernel's shape (computed);
//! where any of the 16 posts is missing, the inner four are taken bilinearly.
//!
//! SIMPLIFICATIONS: the files' datum (WGS 84, EPSG 326zz) is taken as the scene's
//! (ETRS89): the two differ by under a metre in Italy, a tenth of a 10 m post; the posts'
//! heights are taken as they are (orthometric, as the lidar's).

use crate::geo::{latlon_to_utm, LocalFrame};
use std::path::Path;

/// One file's posts: post (i, k) at easting `e0 + i cell`, northing `n0 - k cell` in UTM
/// zone `zone` (row 0 north); NaN = no data. Cut to the rows and columns a window needs.
pub struct Posts {
    pub file: String,
    pub zone: u32,
    pub e0: f64,
    pub n0: f64,
    pub cell: f64,
    pub nx: usize,
    pub nz: usize,
    pub h: Vec<f32>,
}

/// The UTM zone of a projected coordinate system's EPSG code: WGS 84 / UTM north (326zz)
/// or ETRS89 / UTM (258zz).
pub fn zone_of_epsg(epsg: u32) -> Option<u32> {
    match epsg {
        32601..=32660 => Some(epsg - 32600),
        25801..=25860 => Some(epsg - 25800),
        _ => None,
    }
}

impl Posts {
    /// A GeoTIFF's posts inside `bounds` (latitude / longitude [deg]: [lat0, lon0, lat1,
    /// lon1]) and three posts round them (the cubic's reach); None if it misses them.
    pub fn read(path: &Path, bounds: [f64; 4]) -> Result<Option<Posts>, String> {
        let file = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let r = crate::tiff::read_f32(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        drop(bytes);
        let epsg = r.epsg.ok_or(format!("{}: no projected coordinate system (GeoKey 3072)", path.display()))?;
        let zone = zone_of_epsg(epsg).ok_or(format!("{}: EPSG:{epsg} is not a northern UTM zone of WGS 84 or ETRS89", path.display()))?;
        let (Some(o), Some(px)) = (r.origin, r.pixel) else {
            return Err(format!("{}: no tie point or pixel size", path.display()));
        };
        if (px[0] - px[1]).abs() > 1e-9 * px[0] {
            return Err(format!("{}: pixels of {} x {} m: only square ones are read", path.display(), px[0], px[1]));
        }
        let cell = px[0];
        // (PixelIsArea: the tie point is the corner of the first pixel, its post the centre)
        let (e0, n0) = if r.pixel_is_point { (o[0], o[1]) } else { (o[0] + 0.5 * cell, o[1] - 0.5 * cell) };
        // The window's outline in this zone.
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for k in 0..=20 {
            let f = k as f64 / 20.0;
            let (lat, lon) = (bounds[0] + (bounds[2] - bounds[0]) * f, bounds[1] + (bounds[3] - bounds[1]) * f);
            for ll in [[bounds[0], lon], [bounds[2], lon], [lat, bounds[1]], [lat, bounds[3]]] {
                let u = latlon_to_utm(ll[0], ll[1], zone);
                lo = [lo[0].min(u[0]), lo[1].min(u[1])];
                hi = [hi[0].max(u[0]), hi[1].max(u[1])];
            }
        }
        let c0 = (((lo[0] - e0) / cell).floor() as i64 - 3).max(0);
        let c1 = (((hi[0] - e0) / cell).ceil() as i64 + 3).min(r.width as i64 - 1);
        let r0 = (((n0 - hi[1]) / cell).floor() as i64 - 3).max(0);
        let r1 = (((n0 - lo[1]) / cell).ceil() as i64 + 3).min(r.height as i64 - 1);
        if c1 < c0 || r1 < r0 {
            return Ok(None);
        }
        let (nx, nz) = ((c1 - c0 + 1) as usize, (r1 - r0 + 1) as usize);
        let nodata = r.nodata.map(|v| v as f32);
        let mut h = Vec::with_capacity(nx * nz);
        for row in r0 as usize..=r1 as usize {
            for col in c0 as usize..=c1 as usize {
                let v = r.get(col, row);
                // (no data: the file's value, or anything not a height on land or sea floor)
                h.push(if !v.is_finite() || Some(v) == nodata || !(-1000.0..9000.0).contains(&v) { f32::NAN } else { v });
            }
        }
        Ok(Some(Posts { file, zone, e0: e0 + c0 as f64 * cell, n0: n0 - r0 as f64 * cell, cell, nx, nz, h }))
    }

    fn post(&self, i: i64, k: i64) -> f32 {
        if i < 0 || k < 0 || i >= self.nx as i64 || k >= self.nz as i64 {
            return f32::NAN;
        }
        self.h[k as usize * self.nx + i as usize]
    }

    /// Height at UTM (e, n) of this file's zone: bicubic Catmull-Rom over the 4 x 4 posts
    /// round it; where any is missing, bilinear over the valid ones of the inner 2 x 2;
    /// NaN if none.
    pub fn sample(&self, e: f64, n: f64) -> f64 {
        let fx = (e - self.e0) / self.cell;
        let fy = (self.n0 - n) / self.cell;
        let (c, r) = (fx.floor() as i64, fy.floor() as i64);
        let (u, v) = (fx - c as f64, fy - r as f64);
        let cr = |t: f64| -> [f64; 4] {
            let (t2, t3) = (t * t, t * t * t);
            [-0.5 * t3 + t2 - 0.5 * t, 1.5 * t3 - 2.5 * t2 + 1.0, -1.5 * t3 + 2.0 * t2 + 0.5 * t, 0.5 * t3 - 0.5 * t2]
        };
        let (wu, wv) = (cr(u), cr(v));
        let mut acc = 0.0;
        let mut ok = true;
        'outer: for (j, wj) in wv.iter().enumerate() {
            for (i, wi) in wu.iter().enumerate() {
                let h = self.post(c - 1 + i as i64, r - 1 + j as i64);
                if !h.is_finite() {
                    ok = false;
                    break 'outer;
                }
                acc += wi * wj * h as f64;
            }
        }
        if ok {
            return acc;
        }
        let (mut acc, mut w) = (0.0, 0.0);
        for (di, dj, ww) in [(0, 0, (1.0 - u) * (1.0 - v)), (1, 0, u * (1.0 - v)), (0, 1, (1.0 - u) * v), (1, 1, u * v)] {
            let h = self.post(c + di, r + dj);
            if h.is_finite() && ww > 1e-12 {
                acc += ww * h as f64;
                w += ww;
            }
        }
        if w > 1e-9 {
            acc / w
        } else {
            f64::NAN
        }
    }
}

/// The GeoTIFF files (`*.tif`, `*.tiff`) of `dir` that cover any of `bounds` (latitude /
/// longitude [deg]: [lat0, lon0, lat1, lon1]), sorted by name.
pub fn load(dir: &Path, bounds: [f64; 4]) -> Result<Vec<Posts>, String> {
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("tif") || x.eq_ignore_ascii_case("tiff")))
        .collect();
    paths.sort();
    let mut out = Vec::new();
    for p in &paths {
        if let Some(posts) = Posts::read(p, bounds)? {
            out.push(posts);
        }
    }
    if out.is_empty() {
        return Err(format!("{}: no GeoTIFF covers the window ({} files looked at)", dir.display(), paths.len()));
    }
    Ok(out)
}

/// Every how many nodes along a row a node's place in the files' zone is computed exactly;
/// linearly between (the frame's mapping to another zone bends a 32 m piece of a row by
/// micrometres: its rotation changes by under 2e-7 rad per metre, computed).
const EXACT_EVERY: usize = 16;

/// Rows per piece of work (a fixed number: the result does not depend on the threads).
const BAND: usize = 64;

/// The files' heights at the nodes (x0 + i cell, z0 + k cell) of `frame`, `nx` x `nz`
/// row by row from the north: each node taken to latitude and longitude, then into the
/// zone of the files, and sampled there ([`Posts::sample`]; the first file whose posts
/// give a height). NaN where none does.
pub fn resample(posts: &[Posts], frame: &LocalFrame, x0: f64, z0: f64, cell: f64, nx: usize, nz: usize) -> Vec<f64> {
    let mut h = vec![f64::NAN; nx * nz];
    if nx == 0 || nz == 0 {
        return h;
    }
    let place = |p: [f64; 2], zone: u32| {
        let ll = frame.local_to_latlon(p);
        latlon_to_utm(ll[0], ll[1], zone)
    };
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
    let next = std::sync::atomic::AtomicUsize::new(0);
    {
        let chunks: Vec<std::sync::Mutex<&mut [f64]>> = h.chunks_mut(BAND * nx).map(std::sync::Mutex::new).collect();
        std::thread::scope(|sc| {
            for _ in 0..threads {
                sc.spawn(|| {
                    let mut us = vec![[0.0f64; 2]; nx];
                    loop {
                        let b = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if b >= chunks.len() {
                            break;
                        }
                        let mut out = chunks[b].lock().unwrap();
                        for kk in 0..out.len() / nx {
                            let z = z0 + (b * BAND + kk) as f64 * cell;
                            for f in posts {
                                let mut i = 0;
                                loop {
                                    let j = (i + EXACT_EVERY).min(nx - 1);
                                    let a = place([x0 + i as f64 * cell, z], f.zone);
                                    let c = place([x0 + j as f64 * cell, z], f.zone);
                                    for (t, u) in us.iter_mut().enumerate().take(j + 1).skip(i) {
                                        let s = if j > i { (t - i) as f64 / (j - i) as f64 } else { 0.0 };
                                        *u = [a[0] + (c[0] - a[0]) * s, a[1] + (c[1] - a[1]) * s];
                                    }
                                    if j >= nx - 1 {
                                        break;
                                    }
                                    i = j;
                                }
                                for (v, u) in out[kk * nx..(kk + 1) * nx].iter_mut().zip(&us) {
                                    if !v.is_finite() {
                                        *v = f.sample(u[0], u[1]);
                                    }
                                }
                            }
                        }
                    }
                });
            }
        });
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::utm_to_latlon;

    /// A small GeoTIFF in UTM zone 32N (10 m posts, PixelIsArea, EPSG:32632) of a smooth
    /// hill, read for a window in zone 33 and interpolated onto a world frame's 2 m nodes
    /// and onto the zone-33 grid of a plain bake: every node within 5 cm of the hill at its
    /// own place (the cubic over 10 m posts of a hill 400 m across); on a post the post's
    /// value; a node off the file's posts has no data.
    #[test]
    fn utm32_file_read_in_zone_33() {
        let dir = std::env::temp_dir().join(format!("m7-utmdem-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // The file: 200 x 150 posts from E 1,030,000, N 4,190,000 (zone 32): about 37.73 N,
        // 15.02 E, in zone 33's longitudes.
        let (w, hgt, cell, corner) = (200usize, 150usize, 10.0, [1_030_000.0, 4_190_000.0]);
        let hill = |e: f64, n: f64| 1200.0 + 80.0 * (-((e - 1_031_000.0).powi(2) + (n - 4_189_250.0).powi(2)) / (200.0f64 * 200.0)).exp() + 0.02 * (e - corner[0]);
        let mut data = vec![0.0f32; w * hgt];
        for r in 0..hgt {
            for c in 0..w {
                data[r * w + c] = hill(corner[0] + (c as f64 + 0.5) * cell, corner[1] - (r as f64 + 0.5) * cell) as f32;
            }
        }
        // (one post with no data, far from the nodes checked)
        data[3 * w + 3] = -9999.0;
        let bytes = crate::tiff::tests::geotiff_keys(w, hgt, &data, [cell, cell], corner, &[[1025, 1], [3072, 32632]]);
        std::fs::write(dir.join("dem.tif"), bytes).unwrap();
        std::fs::write(dir.join("notes.txt"), b"not a raster").unwrap();
        let mid = utm_to_latlon(1_031_000.0, 4_189_250.0, 32);
        let bounds = [mid[0] - 0.004, mid[1] - 0.005, mid[0] + 0.004, mid[1] + 0.005];
        let posts = load(&dir, bounds).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(posts.len(), 1);
        let p = &posts[0];
        assert_eq!((p.zone, p.cell), (32, 10.0));
        // (cut to the window and three posts round it)
        assert!(p.nx < w && p.nz < hgt && (p.e0 - 1_030_005.0) % 10.0 == 0.0, "{} x {} from {}", p.nx, p.nz, p.e0);
        // On a post: the post's value (to the f32 of the file).
        let (pe, pn) = (corner[0] + 100.5 * cell, corner[1] - 75.5 * cell);
        assert!((p.sample(pe, pn) - hill(pe, pn)).abs() < 1e-3);
        // A world frame at the window's middle, its UTM inputs in zone 33.
        for frame in [LocalFrame::tangent(mid[0], mid[1], 33), LocalFrame::utm(latlon_to_utm(mid[0], mid[1], 33), 33)] {
            let (x0, z0, n) = (-300.0, -300.0, 301);
            let h = resample(&posts, &frame, x0, z0, 2.0, n, n);
            let mut worst: f64 = 0.0;
            for k in 0..n {
                for i in 0..n {
                    let ll = frame.local_to_latlon([x0 + 2.0 * i as f64, z0 + 2.0 * k as f64]);
                    let u = latlon_to_utm(ll[0], ll[1], 32);
                    worst = worst.max((h[k * n + i] - hill(u[0], u[1])).abs());
                }
            }
            assert!(worst < 0.05, "worst {worst} m");
            // Off the file: no data.
            let far = resample(&posts, &frame, 5000.0, 5000.0, 2.0, 2, 2);
            assert!(far.iter().all(|v| v.is_nan()));
        }
        // A missing post: bilinear over the other three of its cell, NaN at the post.
        let (me, mn) = (corner[0] + 3.5 * cell, corner[1] - 3.5 * cell);
        let full = load_all_posts(&data, w, hgt, corner, cell);
        assert!(full.sample(me, mn).is_nan());
        let q = full.sample(me + 5.0, mn - 5.0);
        assert!((q - hill(me + 5.0, mn - 5.0)).abs() < 0.5, "{q}");
        assert_eq!(zone_of_epsg(25833), Some(33));
        assert_eq!(zone_of_epsg(4326), None);
    }

    fn load_all_posts(data: &[f32], w: usize, h: usize, corner: [f64; 2], cell: f64) -> Posts {
        Posts {
            file: String::new(),
            zone: 32,
            e0: corner[0] + 0.5 * cell,
            n0: corner[1] - 0.5 * cell,
            cell,
            nx: w,
            nz: h,
            h: data.iter().map(|&v| if v == -9999.0 { f32::NAN } else { v }).collect(),
        }
    }
}
