//! Projected raster tiles in the ESRI ASCII grid format (`*.asc`), e.g. the Autonomous
//! Province of Trento's lidar terrain and surface models (0.5 m cells, 1000 x 1000 cell
//! tiles of 500 x 500 m, ETRS89 / UTM 32N): a text header (`NCOLS`, `NROWS`, `XLLCENTER`
//! or `XLLCORNER`, `YLLCENTER` or `YLLCORNER`, `CELLSIZE`, `NODATA_VALUE`) and then the
//! rows from north to south.
//!
//! The tiles are brought onto a coarser grid of `cell` metres by block averaging: the
//! plane is cut into `cell` x `cell` blocks whose edges are at multiples of `cell` (in the
//! tiles' own coordinates), a block's node is its centre and its value the mean of the
//! source cells whose centres lie in it and carry data (no data when none does). With
//! 0.5 m cells and a 2 m grid that is the mean of 16 cells. A SIMPLIFICATION: a plain
//! mean, with no weighting and no filter against outliers.

use crate::mosaic::UtmGrid;
use std::path::Path;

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
    file: String,
}

fn block_sums(bytes: &[u8], h: &Header, cell: f64, file: &str) -> Result<Part, String> {
    let bb = h.bbox();
    let (i0, k0) = ((bb[0] / cell).floor() as i64, (bb[1] / cell).floor() as i64);
    let (i1, k1) = (((bb[2] / cell).ceil() as i64).max(i0 + 1), ((bb[3] / cell).ceil() as i64).max(k0 + 1));
    let (nx, nk) = ((i1 - i0) as usize, (k1 - k0) as usize);
    let mut sum = vec![0.0; nx * nk];
    let mut count = vec![0u32; nx * nk];
    // The block column of every source column, once.
    let col_block: Vec<usize> = (0..h.cols).map(|c| (((h.e0 + c as f64 * h.cell) / cell).floor() as i64 - i0) as usize).collect();
    let mut at = h.data_at;
    for r in 0..h.rows {
        let kb = ((((h.n0 - r as f64 * h.cell) / cell).floor() as i64 - k0) as usize) * nx;
        for &ib in &col_block {
            let t = token(bytes, &mut at).ok_or(format!("{file}: ends in row {r} of {}", h.rows))?;
            let v = number(t).ok_or(format!("{file}: not a number in row {r}: {}", String::from_utf8_lossy(t)))?;
            // (the no-data value, and like the geographic tiles anything at or below -1000)
            if v != h.nodata && v > -1000.0 && v.is_finite() {
                sum[kb + ib] += v;
                count[kb + ib] += 1;
            }
        }
    }
    Ok(Part { i0, k0, nx, nk, sum, count, file: file.to_string() })
}

/// The tiles of `dir` (every `*.asc`) overlapping `bounds` = [e_min, n_min, e_max, n_max],
/// block-averaged onto a grid of `cell` metres (see the module text): the grid's nodes are
/// the block centres inside the bounds. Returns the grid and the files read, sorted.
pub fn load(dir: &Path, bounds: [f64; 4], cell: f64) -> Result<(UtmGrid, Vec<String>), String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut paths: Vec<std::path::PathBuf> =
        rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("asc"))).collect();
    paths.sort();
    if paths.is_empty() {
        return Err(format!("{}: no ASCII grid tiles (*.asc)", dir.display()));
    }
    // Tiles in parallel (each is independent), merged in file order: the result does not
    // depend on the number of threads.
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done: std::sync::Mutex<Vec<(usize, Result<Option<Part>, String>)>> = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let j = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(p) = paths.get(j) else { break };
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let r = (|| {
                    use std::io::Read;
                    // The header alone first: most tiles of a folder may lie outside.
                    let mut f = std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
                    let mut head = vec![0u8; 512];
                    let n = f.read(&mut head).map_err(|e| format!("{}: {e}", p.display()))?;
                    head.truncate(n);
                    let h = header(&head).map_err(|e| format!("{}: {e}", p.display()))?;
                    let b = h.bbox();
                    if b[2] <= bounds[0] || b[0] >= bounds[2] || b[3] <= bounds[1] || b[1] >= bounds[3] {
                        return Ok(None);
                    }
                    if (cell / h.cell).round() < 1.0 || ((cell / h.cell).round() * h.cell - cell).abs() > 1e-6 {
                        return Err(format!("{}: {} m cells do not divide the scene's {} m grid", p.display(), h.cell, cell));
                    }
                    let mut bytes = head;
                    f.read_to_end(&mut bytes).map_err(|e| format!("{}: {e}", p.display()))?;
                    block_sums(&bytes, &h, cell, &name).map(Some)
                })();
                done.lock().unwrap().push((j, r));
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    let (ib0, ib1) = ((bounds[0] / cell).ceil() as i64, (bounds[2] / cell).floor() as i64);
    let (kb0, kb1) = ((bounds[1] / cell).ceil() as i64, (bounds[3] / cell).floor() as i64);
    if ib1 <= ib0 || kb1 <= kb0 {
        return Err("ASCII grid tiles: the window is smaller than a cell".into());
    }
    // Blocks ib0 .. ib1 - 1 lie inside the bounds; row 0 of the grid is the northmost.
    let (nx, nz) = ((ib1 - ib0) as usize, (kb1 - kb0) as usize);
    let mut sum = vec![0.0f64; nx * nz];
    let mut count = vec![0u32; nx * nz];
    let mut files = Vec::new();
    for (_, r) in done {
        let Some(part) = r? else { continue };
        for k in 0..part.nk {
            let kg = part.k0 + k as i64;
            if kg < kb0 || kg >= kb1 {
                continue;
            }
            let row = (kb1 - 1 - kg) as usize;
            for i in 0..part.nx {
                let ig = part.i0 + i as i64;
                if ig < ib0 || ig >= ib1 {
                    continue;
                }
                let (src, dst) = (k * part.nx + i, row * nx + (ig - ib0) as usize);
                sum[dst] += part.sum[src];
                count[dst] += part.count[src];
            }
        }
        files.push(part.file);
    }
    if files.is_empty() {
        return Err(format!("{}: no tile covers the window (E {:.0}..{:.0}, N {:.0}..{:.0})", dir.display(), bounds[0], bounds[2], bounds[1], bounds[3]));
    }
    let h: Vec<f64> = sum.iter().zip(&count).map(|(s, &c)| if c > 0 { s / c as f64 } else { f64::NAN }).collect();
    let grid = UtmGrid { e0: (ib0 as f64 + 0.5) * cell, n0: (kb1 as f64 - 0.5) * cell, cell, nx, nz, h, filled: 0 };
    Ok((grid, files))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn tiles_are_block_averaged_onto_the_grid() {
        let dir = std::env::temp_dir().join(format!("m7-ascgrid-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A plane (its block means are its values at the block centres), over two tiles
        // side by side with a hole of no data in the second one.
        let plane = |x: f64, y: f64| 100.0 + 0.5 * (x - 640000.0) - 0.25 * (y - 5080000.0);
        let holed = |x: f64, y: f64| if x > 640012.0 && y > 5080004.0 { -9999.0 } else { plane(x, y) };
        std::fs::write(dir.join("a_DTM.asc"), tile(640000.0, 5080000.0, 16, 16, false, &plane)).unwrap();
        std::fs::write(dir.join("b_DTM.asc"), tile(640008.0, 5080000.0, 16, 16, true, &holed)).unwrap();
        std::fs::write(dir.join("far_DTM.asc"), tile(700000.0, 5080000.0, 4, 4, false, &plane)).unwrap();
        let (g, files) = load(&dir, [640000.0, 5080000.0, 640016.0, 5080008.0], 2.0).unwrap();
        assert_eq!(files, ["a_DTM.asc", "b_DTM.asc"]);
        assert_eq!((g.nx, g.nz, g.cell), (8, 4, 2.0));
        assert_eq!((g.e0, g.n0), (640001.0, 5080007.0));
        for k in 0..g.nz {
            for i in 0..g.nx {
                let (e, n) = (g.e0 + 2.0 * i as f64, g.n0 - 2.0 * k as f64);
                let v = g.h[k * g.nx + i];
                if e > 640012.0 && n > 5080004.0 {
                    assert!(v.is_nan(), "hole at {e} {n}: {v}");
                } else {
                    assert!((v - plane(e, n)).abs() < 1e-9, "at {e} {n}: {v} vs {}", plane(e, n));
                }
            }
        }
        // A window off the tiles, and cells that do not divide the grid.
        assert!(load(&dir, [650000.0, 5080000.0, 650016.0, 5080008.0], 2.0).is_err());
        assert!(load(&dir, [640000.0, 5080000.0, 640016.0, 5080008.0], 0.75).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
