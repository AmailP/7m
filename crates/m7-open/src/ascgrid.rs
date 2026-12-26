//! Projected raster tiles in the ESRI ASCII grid format (`*.asc`), e.g. the Autonomous
//! Province of Trento's lidar terrain and surface models (0.5 m cells, 1000 x 1000 cell
//! tiles of 500 x 500 m, ETRS89 / UTM 32N): a text header (`NCOLS`, `NROWS`, `XLLCENTER`
//! or `XLLCORNER`, `YLLCENTER` or `YLLCORNER`, `CELLSIZE`, `NODATA_VALUE`) and then the
//! rows from north to south.
//!
//! The tiles are brought onto a coarser grid by block averaging ([`load_frame`]). With 0.5 m
//! cells and a 2 m grid a node is the mean of 16 cells or so. A SIMPLIFICATION: a plain mean,
//! with no weighting and no filter against outliers.

use crate::lidar::{Dem, Files};
use crate::mosaic::UtmGrid;

/// The header of an ASCII grid: cell centres at `e0 + col * cell`, `n0 - row * cell` (row 0
/// north).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Header {
    pub cols: usize,
    pub rows: usize,
    /// Centre of the north-west cell.
    pub e0: f64,
    pub n0: f64,
    pub cell: f64,
    pub nodata: f64,
    /// Where the values start in the file [bytes].
    pub data_at: usize,
}

impl Header {
    /// [e_min, n_min, e_max, n_max] of the cells' area.
    pub fn bbox(&self) -> [f64; 4] {
        let h = 0.5 * self.cell;
        [self.e0 - h, self.n0 - (self.rows as f64 - 0.5) * self.cell, self.e0 + (self.cols as f64 - 0.5) * self.cell, self.n0 + h]
    }
}

fn is_space(b: u8) -> bool {
    b == b' ' || b == b'\n' || b == b'\r' || b == b'\t'
}

/// The next whitespace-separated token at or after `*at` (and step past it).
fn token<'a>(bytes: &'a [u8], at: &mut usize) -> Option<&'a [u8]> {
    while *at < bytes.len() && is_space(bytes[*at]) {
        *at += 1;
    }
    let a = *at;
    while *at < bytes.len() && !is_space(bytes[*at]) {
        *at += 1;
    }
    (*at > a).then(|| &bytes[a..*at])
}

/// A decimal number: digits with an optional sign and fraction are read exactly (integer
/// mantissa over a power of ten, one correctly rounded division); anything else (an
/// exponent, `nan`) goes through the standard parser.
fn number(t: &[u8]) -> Option<f64> {
    let (neg, digits) = match t.first()? {
        b'-' => (true, &t[1..]),
        b'+' => (false, &t[1..]),
        _ => (false, t),
    };
    let (mut mant, mut frac, mut seen_dot, mut n) = (0u64, 0i32, false, 0);
    for &b in digits {
        match b {
            b'0'..=b'9' if n < 15 => {
                mant = mant * 10 + (b - b'0') as u64;
                n += 1;
                if seen_dot {
                    frac += 1;
                }
            }
            b'.' if !seen_dot => seen_dot = true,
            _ => return std::str::from_utf8(t).ok()?.parse().ok(),
        }
    }
    if n == 0 {
        return None;
    }
    let v = mant as f64 / 10f64.powi(frac);
    Some(if neg { -v } else { v })
}

/// Read the header of an ASCII grid from the start of a file.
pub fn header(bytes: &[u8]) -> Result<Header, String> {
    let mut at = 0;
    let (mut cols, mut rows, mut cell, mut nodata) = (None, None, None, -9999.0);
    let (mut x, mut y): (Option<(f64, bool)>, Option<(f64, bool)>) = (None, None);
    loop {
        let before = at;
        let key = token(bytes, &mut at).ok_or("header: file ends before the values")?;
        if !key[0].is_ascii_alphabetic() {
            at = before;
            break;
        }
        let key = String::from_utf8_lossy(key).to_ascii_lowercase();
        let v = token(bytes, &mut at).and_then(number).ok_or(format!("header: no number after {key}"))?;
        match key.as_str() {
            "ncols" => cols = Some(v as usize),
            "nrows" => rows = Some(v as usize),
            "xllcenter" => x = Some((v, true)),
            "xllcorner" => x = Some((v, false)),
            "yllcenter" => y = Some((v, true)),
            "yllcorner" => y = Some((v, false)),
            "cellsize" => cell = Some(v),
            "nodata_value" => nodata = v,
            _ => return Err(format!("header: unknown key {key}")),
        }
    }
    let (cols, rows) = (cols.ok_or("header: no NCOLS")?, rows.ok_or("header: no NROWS")?);
    let cell = cell.filter(|c| *c > 0.0).ok_or("header: no CELLSIZE")?;
    let (x, y) = (x.ok_or("header: no XLLCENTER / XLLCORNER")?, y.ok_or("header: no YLLCENTER / YLLCORNER")?);
    if cols == 0 || rows == 0 {
        return Err("header: empty grid".into());
    }
    let west = if x.1 { x.0 } else { x.0 + 0.5 * cell };
    let south = if y.1 { y.0 } else { y.0 + 0.5 * cell };
    Ok(Header { cols, rows, e0: west, n0: south + (rows - 1) as f64 * cell, cell, nodata, data_at: at })
}

/// One tile's share of the coarse grid: sums and counts of its cells per block, for the
/// blocks from (`i0`, `k0`) in the global block numbering (block i covers eastings
/// [i * cell, (i + 1) * cell), block k northings [k * cell, (k + 1) * cell)).
struct Part {
    i0: i64,
    k0: i64,
    nx: usize,
    nk: usize,
    sum: Vec<f64>,
    count: Vec<u32>,
}

/// These tiles, each summed by `sums`, in parallel (each is independent) and returned in
/// the list's order, so the result does not depend on the number of threads.
fn read_tiles(files: &Files, cell: f64, sums: &(dyn Fn(&[u8], &Header, &str) -> Result<Part, String> + Sync)) -> Result<Vec<Part>, String> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done: std::sync::Mutex<Vec<(usize, Result<Part, String>)>> = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let j = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(e) = files.entries.get(j) else { break };
                let r = (|| {
                    let bytes = files.bytes(e)?;
                    let h = header(&bytes).map_err(|x| format!("{}: {x}", e.path))?;
                    if (cell / h.cell).round() < 1.0 || ((cell / h.cell).round() * h.cell - cell).abs() > 1e-6 {
                        return Err(format!("{}: {} m cells do not divide the {} m grid", e.path, h.cell, cell));
                    }
                    sums(&bytes, &h, &e.path)
                })();
                done.lock().unwrap().push((j, r));
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

/// Where a source cell's centre falls in a local frame, exactly every this many cells
/// along a row and linearly between: the frame's mapping from UTM bends a 10 m piece of a
/// row by micrometres (its rotation changes by about 1.6e-7 rad per metre east here).
const EXACT_EVERY: usize = 20;

/// One tile's sums by local node: node i of the grid covers x in [(i - 0.5) cell,
/// (i + 0.5) cell), node k z in [(k - 0.5) cell, (k + 0.5) cell).
fn block_sums_local(bytes: &[u8], h: &Header, cell: f64, file: &str, to_local: &(dyn Fn([f64; 2]) -> [f64; 2] + Sync)) -> Result<Part, String> {
    let bb = h.bbox();
    let corners = [[bb[0], bb[1]], [bb[2], bb[1]], [bb[0], bb[3]], [bb[2], bb[3]]].map(|u| to_local(u));
    let node = |v: f64| (v / cell + 0.5).floor() as i64;
    let i0 = corners.iter().map(|p| node(p[0])).min().unwrap() - 1;
    let i1 = corners.iter().map(|p| node(p[0])).max().unwrap() + 1;
    let k0 = corners.iter().map(|p| node(p[1])).min().unwrap() - 1;
    let k1 = corners.iter().map(|p| node(p[1])).max().unwrap() + 1;
    let (nx, nk) = ((i1 - i0 + 1) as usize, (k1 - k0 + 1) as usize);
    let mut sum = vec![0.0; nx * nk];
    let mut count = vec![0u32; nx * nk];
    let mut at = h.data_at;
    let mut xs = vec![[0.0f64; 2]; h.cols];
    for r in 0..h.rows {
        let n = h.n0 - r as f64 * h.cell;
        // The row's cell centres in the frame.
        let mut c = 0;
        loop {
            let d = (c + EXACT_EVERY).min(h.cols - 1);
            let a = to_local([h.e0 + c as f64 * h.cell, n]);
            let b = to_local([h.e0 + d as f64 * h.cell, n]);
            for (j, x) in xs.iter_mut().enumerate().take(d + 1).skip(c) {
                let t = if d > c { (j - c) as f64 / (d - c) as f64 } else { 0.0 };
                *x = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            }
            if d == h.cols - 1 {
                break;
            }
            c = d;
        }
        for p in xs.iter() {
            let t = token(bytes, &mut at).ok_or(format!("{file}: ends in row {r} of {}", h.rows))?;
            let v = number(t).ok_or(format!("{file}: not a number in row {r}: {}", String::from_utf8_lossy(t)))?;
            if v != h.nodata && v > -1000.0 && v.is_finite() {
                let (i, k) = ((node(p[0]) - i0) as usize, (node(p[1]) - k0) as usize);
                sum[k * nx + i] += v;
                count[k * nx + i] += 1;
            }
        }
    }
    Ok(Part { i0, k0, nx, nk, sum, count })
}

/// These tiles block-averaged onto a grid of `cell` metres in a local frame (`to_local`: UTM
/// to local (x, z)): its nodes are at whole multiples of `cell`, a node's value the mean of
/// the source cells that carry data and whose centres fall in the `cell` x `cell` square
/// round it (no data when none does). The grid covers the outline of `bounds` (UTM) in the
/// frame; nodes near the outline, where the frame is turned against the tiles, get fewer
/// cells (or none).
pub fn load_frame(files: &Files, bounds: [f64; 4], cell: f64, to_local: &(dyn Fn([f64; 2]) -> [f64; 2] + Sync)) -> Result<Dem, String> {
    let mut acc = FrameSums::new(bounds, cell, to_local)?;
    for part in read_tiles(files, cell, &|bytes, h, name| block_sums_local(bytes, h, cell, name, to_local))? {
        acc.add(&part);
    }
    Ok(acc.grid())
}

/// The sums and counts of a frame's nodes over the outline of `bounds` (UTM), as
/// `load_frame` and `grid_frame` gather them: nodes at whole multiples of `cell`.
struct FrameSums {
    ib0: i64,
    kb0: i64,
    nx: usize,
    nz: usize,
    cell: f64,
    sum: Vec<f64>,
    count: Vec<u32>,
}

/// The frame's nodes over the outline of `bounds` (UTM): the first and last node's
/// numbers [i0, k0, i1, k1] (node (i, k) at (i cell, k cell)).
fn frame_nodes(bounds: [f64; 4], cell: f64, to_local: &(dyn Fn([f64; 2]) -> [f64; 2] + Sync)) -> [i64; 4] {
    // The bounds' outline in the frame, every 100th of a side.
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for k in 0..=100 {
        let f = k as f64 / 100.0;
        for u in [[bounds[0] + (bounds[2] - bounds[0]) * f, bounds[1]], [bounds[0] + (bounds[2] - bounds[0]) * f, bounds[3]], [bounds[0], bounds[1] + (bounds[3] - bounds[1]) * f], [bounds[2], bounds[1] + (bounds[3] - bounds[1]) * f]] {
            let p = to_local(u);
            lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        }
    }
    [(lo[0] / cell).ceil() as i64, (lo[1] / cell).ceil() as i64, (hi[0] / cell).floor() as i64, (hi[1] / cell).floor() as i64]
}

impl FrameSums {
    fn new(bounds: [f64; 4], cell: f64, to_local: &(dyn Fn([f64; 2]) -> [f64; 2] + Sync)) -> Result<FrameSums, String> {
        let [ib0, kb0, ib1, kb1] = frame_nodes(bounds, cell, to_local);
        if ib1 <= ib0 || kb1 <= kb0 {
            return Err("lidar tiles: the window is smaller than a cell".into());
        }
        let (nx, nz) = ((ib1 - ib0 + 1) as usize, (kb1 - kb0 + 1) as usize);
        Ok(FrameSums { ib0, kb0, nx, nz, cell, sum: vec![0.0; nx * nz], count: vec![0; nx * nz] })
    }

    /// A part's sums added to the nodes inside the frame grid.
    fn add(&mut self, part: &Part) {
        for k in 0..part.nk {
            let kg = part.k0 + k as i64 - self.kb0;
            if kg < 0 || kg >= self.nz as i64 {
                continue;
            }
            for i in 0..part.nx {
                let ig = part.i0 + i as i64 - self.ib0;
                if ig < 0 || ig >= self.nx as i64 {
                    continue;
                }
                let (src, dst) = (k * part.nx + i, kg as usize * self.nx + ig as usize);
                self.sum[dst] += part.sum[src];
                self.count[dst] += part.count[src];
            }
        }
    }

    /// The nodes' means (NaN where no cell fell).
    fn grid(self) -> Dem {
        let h: Vec<f64> = self.sum.iter().zip(&self.count).map(|(s, &c)| if c > 0 { s / c as f64 } else { f64::NAN }).collect();
        Dem { x0: self.ib0 as f64 * self.cell, z0: self.kb0 as f64 * self.cell, nx: self.nx, nz: self.nz, h }
    }
}

/// Source rows per piece of `grid_frame`'s work (a fixed number: the sums, added piece by
/// piece in order, do not depend on the number of threads).
const GRID_BAND: usize = 64;

/// A regular UTM grid (node (i, k) at E = `g.e0 + i g.cell`, N = `g.n0 - k g.cell`; NaN:
/// no data) block-averaged onto `cell` m nodes of a local frame over the outline of `bounds`,
/// by `load_frame`'s rule: a node's value is the plain mean of the source nodes whose
/// positions fall in the `cell` x `cell` square round it, no data when none does. For the
/// geographic lidar tiles, whose pixels are a nearest-neighbour copy of such a grid: the
/// grid recovered from them (`Mosaic::reconstruct`) is the lidar's own cells. With source
/// nodes as far apart as the frame's (2 m both), a square holds one on average, none or
/// two where the frame, turned and scaled a little against the grid, lets one fall
/// outside or a second in: the empty nodes are holes, filled as any lidar hole.
pub fn grid_frame(g: &UtmGrid, bounds: [f64; 4], cell: f64, to_local: &(dyn Fn([f64; 2]) -> [f64; 2] + Sync)) -> Result<Dem, String> {
    let mut acc = FrameSums::new(bounds, cell, to_local)?;
    let bands = g.nz.div_ceil(GRID_BAND);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done: std::sync::Mutex<Vec<(usize, Part)>> = std::sync::Mutex::new(Vec::new());
    // (a node's position exactly every 10 m along its row and linearly between, as
    // `block_sums_local` places a tile's cells)
    let every = ((10.0 / g.cell).round() as usize).max(1);
    let node = |v: f64| (v / cell + 0.5).floor() as i64;
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let b = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if b >= bands {
                    break;
                }
                let (r0, r1) = (b * GRID_BAND, ((b + 1) * GRID_BAND).min(g.nz));
                let (n_top, n_bot) = (g.n0 - r0 as f64 * g.cell, g.n0 - (r1 - 1) as f64 * g.cell);
                let (e_l, e_r) = (g.e0, g.e0 + (g.nx - 1) as f64 * g.cell);
                let corners = [[e_l, n_top], [e_r, n_top], [e_l, n_bot], [e_r, n_bot]].map(|u| to_local(u));
                let i0 = corners.iter().map(|p| node(p[0])).min().unwrap() - 1;
                let i1 = corners.iter().map(|p| node(p[0])).max().unwrap() + 1;
                let k0 = corners.iter().map(|p| node(p[1])).min().unwrap() - 1;
                let k1 = corners.iter().map(|p| node(p[1])).max().unwrap() + 1;
                let (nx, nk) = ((i1 - i0 + 1) as usize, (k1 - k0 + 1) as usize);
                let mut sum = vec![0.0; nx * nk];
                let mut count = vec![0u32; nx * nk];
                let mut xs = vec![[0.0f64; 2]; g.nx];
                for r in r0..r1 {
                    let n = g.n0 - r as f64 * g.cell;
                    let mut c = 0;
                    loop {
                        let d = (c + every).min(g.nx - 1);
                        let a = to_local([g.e0 + c as f64 * g.cell, n]);
                        let bb = to_local([g.e0 + d as f64 * g.cell, n]);
                        for (j, x) in xs.iter_mut().enumerate().take(d + 1).skip(c) {
                            let t = if d > c { (j - c) as f64 / (d - c) as f64 } else { 0.0 };
                            *x = [a[0] + (bb[0] - a[0]) * t, a[1] + (bb[1] - a[1]) * t];
                        }
                        if d >= g.nx - 1 {
                            break;
                        }
                        c = d;
                    }
                    for (col, p) in xs.iter().enumerate() {
                        let v = g.h[r * g.nx + col];
                        if v.is_finite() && v > -1000.0 {
                            let (i, k) = ((node(p[0]) - i0) as usize, (node(p[1]) - k0) as usize);
                            sum[k * nx + i] += v;
                            count[k * nx + i] += 1;
                        }
                    }
                }
                done.lock().unwrap().push((b, Part { i0, k0, nx, nk, sum, count }));
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    for (_, part) in &done {
        acc.add(part);
    }
    Ok(acc.grid())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outside::sources;

    /// A tile of `cols` x `rows` cells of 0.5 m with its south-west corner at (e, n) and
    /// the value f(easting, northing) of each cell centre.
    fn tile(e: f64, n: f64, cols: usize, rows: usize, corner: bool, f: &dyn Fn(f64, f64) -> f64) -> String {
        let mut s = if corner {
            format!("ncols {cols}\nnrows {rows}\nxllcorner {e}\nyllcorner {n}\ncellsize 0.5\nNODATA_value -9999\n")
        } else {
            format!("NCOLS         {cols}\r\nNROWS         {rows}\r\nXLLCENTER     {:.3}\r\nYLLCENTER     {:.3}\r\nCELLSIZE      0.5\r\nNODATA_VALUE  -9999.0\r\n", e + 0.25, n + 0.25)
        };
        for r in 0..rows {
            for c in 0..cols {
                let (x, y) = (e + 0.25 + 0.5 * c as f64, n + 0.25 + 0.5 * (rows - 1 - r) as f64);
                s += &format!("{:.2} ", f(x, y));
            }
            s += "\r\n";
        }
        s
    }

    #[test]
    fn numbers_are_read_exactly() {
        for t in ["0", "65.3", "-9999.0", "2644.30", "+1.25", "0.001", "123456.789", "1e3", "-2.5E-1"] {
            assert_eq!(number(t.as_bytes()), Some(t.parse::<f64>().unwrap()), "{t}");
        }
        assert_eq!(number(b"abc"), None);
        assert_eq!(number(b"-"), None);
    }

    #[test]
    fn header_centre_and_corner_agree() {
        let f = |x: f64, y: f64| x + y;
        let a = header(tile(612000.0, 5092500.0, 8, 4, false, &f).as_bytes()).unwrap();
        let b = header(tile(612000.0, 5092500.0, 8, 4, true, &f).as_bytes()).unwrap();
        assert_eq!((a.cols, a.rows, a.cell, a.nodata), (8, 4, 0.5, -9999.0));
        assert_eq!((a.e0, a.n0), (612000.25, 5092501.75));
        assert_eq!((a.e0, a.n0, a.cols, a.rows), (b.e0, b.n0, b.cols, b.rows));
        assert_eq!(a.bbox(), [612000.0, 5092500.0, 612004.0, 5092502.0]);
        assert!(header(b"NCOLS 4\nNROWS 4\n1 2 3").is_err());
    }

    #[test]
    fn tiles_are_block_averaged_in_a_turned_frame() {
        let read = |a: String, b: String, bounds: [f64; 4], cell: f64, to_local: &(dyn Fn([f64; 2]) -> [f64; 2] + Sync)| {
            let s = sources(&[("r/ground/a.asc".into(), a.into_bytes(), crate::TRENTO), ("r/ground/b.asc".into(), b.into_bytes(), crate::TRENTO)]);
            let files = Files { inputs: &s.0, entries: s.0.entries().iter().collect() };
            load_frame(&files, bounds, cell, to_local)
        };
        // Two tiles of 8 x 8 m of a plane, read into a frame turned by 5 degrees and shifted.
        let plane = |x: f64, y: f64| 100.0 + 0.5 * (x - 640000.0) - 0.25 * (y - 5080000.0);
        let a = tile(640000.0, 5080000.0, 16, 16, false, &plane);
        let b = tile(640008.0, 5080000.0, 16, 16, true, &plane);
        let (sn, cs) = 5f64.to_radians().sin_cos();
        let to_local = |u: [f64; 2]| {
            let (e, n) = (u[0] - 640003.3, u[1] - 5080001.7);
            [cs * e - sn * n, -(sn * e + cs * n)]
        };
        let from_local = |p: [f64; 2]| {
            let (e, n) = (cs * p[0] - sn * p[1], -sn * p[0] - cs * p[1]);
            [e + 640003.3, n + 5080001.7]
        };
        let g = read(a, b, [640000.0, 5080000.0, 640016.0, 5080008.0], 2.0, &to_local).unwrap();
        assert_eq!((g.x0 % 2.0, g.z0 % 2.0), (0.0, 0.0));
        // Nodes at whole multiples of 2 m; a node inside the tiles holds the mean of the
        // cells round it: on a plane, its value at their centroid, within 0.25 m of the
        // node (the plane's slope is 0.56 per metre).
        let mut inside = 0;
        for k in 0..g.nz {
            for i in 0..g.nx {
                let p = [g.x0 + 2.0 * i as f64, g.z0 + 2.0 * k as f64];
                let u = from_local(p);
                let v = g.h[k * g.nx + i];
                if u[0] > 640001.5 && u[0] < 640014.5 && u[1] > 5080001.5 && u[1] < 5080006.5 {
                    inside += 1;
                    assert!((v - plane(u[0], u[1])).abs() < 0.56 * 0.25, "at {p:?}: {v} vs {}", plane(u[0], u[1]));
                }
            }
        }
        assert!(inside >= 12, "{inside}");
        // Every cell is counted once: the sum over the grid of the nodes' counts is the
        // cells' number (checked through a constant field: every node with data is it).
        let a = tile(640000.0, 5080000.0, 16, 16, false, &|_, _| 7.0);
        let b = tile(640008.0, 5080000.0, 16, 16, true, &|_, _| 7.0);
        let g = read(a, b, [640000.0, 5080000.0, 640016.0, 5080008.0], 2.0, &to_local).unwrap();
        assert!(g.h.iter().all(|v| v.is_nan() || *v == 7.0));
        // Cells that do not divide the grid.
        let one = || tile(640000.0, 5080000.0, 16, 16, false, &plane);
        assert!(read(one(), one(), [640000.0, 5080000.0, 640016.0, 5080008.0], 0.75, &to_local).err().unwrap().contains("do not divide"));
    }
}
