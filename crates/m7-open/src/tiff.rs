//! A tiny reader for single-band 32-bit float TIFF rasters (tiled or stripped, either byte
//! order; uncompressed, or deflate with no / the floating-point predictor), plus the
//! GeoTIFF pixel size / tie point. Enough for the DEMs; anything else is reported as
//! unsupported.

#[derive(Clone, Debug)]
pub struct Raster {
    pub width: usize,
    pub height: usize,
    /// Row-major, row 0 first (north for a north-up GeoTIFF).
    pub data: Vec<f32>,
    /// Map coordinates of the top-left corner of pixel (0, 0) (GeoTIFF tie point), if given.
    pub origin: Option<[f64; 2]>,
    /// Pixel size in map units (x, y), if given.
    pub pixel: Option<[f64; 2]>,
    /// GDAL nodata value, if given.
    pub nodata: Option<f64>,
    /// GeoTIFF raster type (GeoKey 1025): true = PixelIsPoint (the tie point is the centre
    /// of pixel (0, 0)), false = PixelIsArea (its top-left corner; the default).
    pub pixel_is_point: bool,
    /// GeoTIFF projected coordinate system (GeoKey 3072, an EPSG code such as 32632 for
    /// WGS 84 / UTM zone 32N), if given.
    pub epsg: Option<u32>,
}

impl Raster {
    pub fn get(&self, col: usize, row: usize) -> f32 {
        self.data[row * self.width + col]
    }
}

struct Cursor<'a> {
    b: &'a [u8],
    le: bool,
}

impl Cursor<'_> {
    fn u16(&self, at: usize) -> Result<u16, String> {
        let s = self.b.get(at..at + 2).ok_or("tiff: truncated")?;
        let a = [s[0], s[1]];
        Ok(if self.le { u16::from_le_bytes(a) } else { u16::from_be_bytes(a) })
    }
    fn u32(&self, at: usize) -> Result<u32, String> {
        let s = self.b.get(at..at + 4).ok_or("tiff: truncated")?;
        let a = [s[0], s[1], s[2], s[3]];
        Ok(if self.le { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) })
    }
    fn f32(&self, at: usize) -> Result<f32, String> {
        Ok(f32::from_bits(self.u32(at)?))
    }
    fn f64(&self, at: usize) -> Result<f64, String> {
        let s = self.b.get(at..at + 8).ok_or("tiff: truncated")?;
        let mut a = [0u8; 8];
        a.copy_from_slice(s);
        Ok(if self.le { f64::from_le_bytes(a) } else { f64::from_be_bytes(a) })
    }
}

/// One IFD entry: values decoded to f64 (integers and reals) or raw bytes (ASCII).
struct Entry {
    tag: u16,
    nums: Vec<f64>,
    text: Vec<u8>,
}

fn type_size(t: u16) -> usize {
    match t {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        5 | 10 | 12 => 8,
        _ => 0,
    }
}

fn read_entry(c: &Cursor, at: usize) -> Result<Entry, String> {
    let tag = c.u16(at)?;
    let typ = c.u16(at + 2)?;
    let count = c.u32(at + 4)? as usize;
    let size = type_size(typ);
    let total = size.checked_mul(count).ok_or("tiff: bad count")?;
    let data = if total <= 4 { at + 8 } else { c.u32(at + 8)? as usize };
    if size == 0 || c.b.len() < data + total {
        return Ok(Entry { tag, nums: Vec::new(), text: Vec::new() });
    }
    let mut nums = Vec::new();
    let mut text = Vec::new();
    for i in 0..count {
        let p = data + i * size;
        match typ {
            1 | 7 => nums.push(c.b[p] as f64),
            2 => text.push(c.b[p]),
            3 => nums.push(c.u16(p)? as f64),
            4 => nums.push(c.u32(p)? as f64),
            8 => nums.push(c.u16(p)? as i16 as f64),
            9 => nums.push(c.u32(p)? as i32 as f64),
            11 => nums.push(c.f32(p)? as f64),
            12 => nums.push(c.f64(p)?),
            5 => nums.push(c.u32(p)? as f64 / c.u32(p + 4)?.max(1) as f64),
            _ => {}
        }
    }
    Ok(Entry { tag, nums, text })
}

/// Parse a TIFF file's bytes.
pub fn read_f32(bytes: &[u8]) -> Result<Raster, String> {
    let le = match bytes.get(0..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return Err("tiff: not a TIFF file".into()),
    };
    let c = Cursor { b: bytes, le };
    if c.u16(2)? != 42 {
        return Err("tiff: BigTIFF or bad magic (unsupported)".into());
    }
    let ifd = c.u32(4)? as usize;
    let n = c.u16(ifd)? as usize;
    let mut entries = Vec::with_capacity(n);
    for i in 0..n {
        entries.push(read_entry(&c, ifd + 2 + 12 * i)?);
    }
    let get = |tag: u16| entries.iter().find(|e| e.tag == tag);
    let one = |tag: u16, def: Option<f64>| -> Result<f64, String> {
        get(tag).and_then(|e| e.nums.first().copied()).or(def).ok_or(format!("tiff: missing tag {tag}"))
    };
    let width = one(256, None)? as usize;
    let height = one(257, None)? as usize;
    let bits = one(258, Some(1.0))?;
    let compression = one(259, Some(1.0))?;
    let spp = one(277, Some(1.0))?;
    let format = one(339, Some(1.0))?;
    let planar = one(284, Some(1.0))?;
    let predictor = one(317, Some(1.0))?;
    let deflate = compression == 8.0 || compression == 32946.0;
    if bits != 32.0 || format != 3.0 || spp != 1.0 || !(compression == 1.0 || deflate) || planar != 1.0 || !(predictor == 1.0 || (deflate && predictor == 3.0)) {
        return Err(format!(
            "tiff: only single-band float32, uncompressed or deflate (predictor none / floating point), is supported (bits {bits}, format {format}, samples {spp}, compression {compression}, predictor {predictor})"
        ));
    }
    let nodata = get(42113).and_then(|e| {
        let s: String = e.text.iter().take_while(|&&b| b != 0).map(|&b| b as char).collect();
        s.trim().parse::<f64>().ok()
    });
    let pixel = get(33550).filter(|e| e.nums.len() >= 2).map(|e| [e.nums[0], e.nums[1]]);
    let origin = get(33922).filter(|e| e.nums.len() >= 6).map(|e| [e.nums[3] - e.nums[0] * pixel.map_or(0.0, |p| p[0]), e.nums[4] + e.nums[1] * pixel.map_or(0.0, |p| p[1])]);

    // GeoKey directory: header (4 shorts), then (key, location, count, value) entries.
    let pixel_is_point = get(34735)
        .map(|e| e.nums.chunks(4).skip(1).any(|k| k.len() == 4 && k[0] == 1025.0 && k[1] == 0.0 && k[3] == 2.0))
        .unwrap_or(false);
    let epsg = get(34735).and_then(|e| e.nums.chunks(4).skip(1).find(|k| k.len() == 4 && k[0] == 3072.0 && k[1] == 0.0).map(|k| k[3] as u32));
    let mut data = vec![f32::NAN; width * height];
    // Blocks: tiles (322/323/324/325) or strips (278/273/279). Offset 0 = sparse (nodata).
    let (bw, bh, offs, counts) = if let (Some(tw), Some(th)) = (get(322), get(323)) {
        let tw = tw.nums.first().copied().unwrap_or(0.0) as usize;
        let th = th.nums.first().copied().unwrap_or(0.0) as usize;
        (tw, th, get(324).map(|e| e.nums.clone()).unwrap_or_default(), get(325).map(|e| e.nums.clone()).unwrap_or_default())
    } else {
        let rps = one(278, Some(height as f64))? as usize;
        (width, rps.min(height).max(1), get(273).map(|e| e.nums.clone()).unwrap_or_default(), get(279).map(|e| e.nums.clone()).unwrap_or_default())
    };
    if bw == 0 || bh == 0 {
        return Err("tiff: bad block size".into());
    }
    let across = width.div_ceil(bw);
    let down = height.div_ceil(bh);
    if offs.len() < across * down {
        return Err(format!("tiff: {} block offsets, expected {}", offs.len(), across * down));
    }
    let fill = nodata.unwrap_or(f64::NAN) as f32;
    for by in 0..down {
        for bx in 0..across {
            let k = by * across + bx;
            let off = offs[k] as usize;
            let len = counts.get(k).copied().unwrap_or(0.0) as usize;
            if deflate {
                if off == 0 || len == 0 {
                    continue;
                }
                let raw = bytes.get(off..off + len).ok_or("tiff: block past the end")?;
                let mut un = miniz_oxide::inflate::decompress_to_vec_zlib(raw).map_err(|e| format!("tiff: deflate: {e:?}"))?;
                let row_bytes = bw * 4;
                if un.len() < row_bytes * bh {
                    return Err("tiff: short deflate block".into());
                }
                for r in 0..bh {
                    let rowb = &mut un[r * row_bytes..(r + 1) * row_bytes];
                    let vals: Vec<f32> = if predictor == 3.0 {
                        // Floating-point predictor: byte differences along the row, then the
                        // bytes of each value split into planes, most significant first.
                        for i in 1..row_bytes {
                            rowb[i] = rowb[i].wrapping_add(rowb[i - 1]);
                        }
                        (0..bw).map(|i| f32::from_be_bytes([rowb[i], rowb[bw + i], rowb[2 * bw + i], rowb[3 * bw + i]])).collect()
                    } else {
                        rowb.chunks_exact(4).map(|q| if le { f32::from_le_bytes([q[0], q[1], q[2], q[3]]) } else { f32::from_be_bytes([q[0], q[1], q[2], q[3]]) }).collect()
                    };
                    let row = by * bh + r;
                    if row >= height {
                        break;
                    }
                    for (col_in, v) in vals.into_iter().enumerate() {
                        let col = bx * bw + col_in;
                        if col < width {
                            data[row * width + col] = v;
                        }
                    }
                }
                continue;
            }
            for r in 0..bh {
                let row = by * bh + r;
                if row >= height {
                    break;
                }
                for col_in in 0..bw {
                    let col = bx * bw + col_in;
                    if col >= width {
                        break;
                    }
                    let p = off + (r * bw + col_in) * 4;
                    data[row * width + col] = if off == 0 || p + 4 > off + len { fill } else { c.f32(p)? };
                }
            }
        }
    }
    Ok(Raster { width, height, data, origin, pixel, nodata, pixel_is_point, epsg })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A tiny tiled little-endian float TIFF (5 x 3 pixels, 4 x 2 tiles: two tiles across,
    /// two down, the last tile sparse) with GeoTIFF pixel size, tie point and nodata.
    pub fn synthetic(le: bool) -> Vec<u8> {
        let (w, h, tw, th) = (5u32, 3u32, 4u32, 2u32);
        let mut out: Vec<u8> = Vec::new();
        let u16b = |v: u16| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        let u32b = |v: u32| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        out.extend_from_slice(if le { b"II" } else { b"MM" });
        out.extend_from_slice(&u16b(42));
        out.extend_from_slice(&u32b(0)); // IFD offset, patched below
        // Tile data: 3 stored tiles of 4x2 floats; value = 10 * row + col (+0.5).
        let mut offsets = Vec::new();
        for (tx, ty) in [(0u32, 0u32), (1, 0), (0, 1)] {
            offsets.push(out.len() as u32);
            for r in 0..th {
                for c in 0..tw {
                    let (row, col) = (ty * th + r, tx * tw + c);
                    let v = 10.0 * row as f32 + col as f32 + 0.5;
                    out.extend_from_slice(&u32b(v.to_bits()));
                }
            }
        }
        offsets.push(0); // sparse
        let pix_at = out.len() as u32;
        for v in [2.0f64, 2.0, 0.0] {
            out.extend_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        }
        let tie_at = out.len() as u32;
        for v in [0.0f64, 0.0, 0.0, 1000.0, 5000.0, 0.0] {
            out.extend_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
        }
        let off_at = out.len() as u32;
        for o in &offsets {
            out.extend_from_slice(&u32b(*o));
        }
        let cnt_at = out.len() as u32;
        for o in &offsets {
            out.extend_from_slice(&u32b(if *o == 0 { 0 } else { tw * th * 4 }));
        }
        let nodata_at = out.len() as u32;
        out.extend_from_slice(b"-9999\0");
        if out.len() % 2 == 1 {
            out.push(0);
        }
        let ifd = out.len() as u32;
        let p = &mut out;
        p[4..8].copy_from_slice(&u32b(ifd));
        let entries: Vec<(u16, u16, u32, [u8; 4])> = vec![
            (256, 3, 1, pad2(u16b(w as u16))),
            (257, 3, 1, pad2(u16b(h as u16))),
            (258, 3, 1, pad2(u16b(32))),
            (259, 3, 1, pad2(u16b(1))),
            (277, 3, 1, pad2(u16b(1))),
            (322, 3, 1, pad2(u16b(tw as u16))),
            (323, 3, 1, pad2(u16b(th as u16))),
            (324, 4, 4, u32b(off_at)),
            (325, 4, 4, u32b(cnt_at)),
            (339, 3, 1, pad2(u16b(3))),
            (33550, 12, 3, u32b(pix_at)),
            (33922, 12, 6, u32b(tie_at)),
            (42113, 2, 6, u32b(nodata_at)),
        ];
        p.extend_from_slice(&u16b(entries.len() as u16));
        for (tag, typ, cnt, val) in entries {
            p.extend_from_slice(&u16b(tag));
            p.extend_from_slice(&u16b(typ));
            p.extend_from_slice(&u32b(cnt));
            p.extend_from_slice(&val);
        }
        p.extend_from_slice(&u32b(0));
        out
    }

    fn pad2(b: [u8; 2]) -> [u8; 4] {
        [b[0], b[1], 0, 0]
    }

    /// A little-endian float GeoTIFF of one strip: `w` x `h` pixels `data` (row 0 north),
    /// pixel size `px` (x, y) and the north-west corner of pixel (0, 0) at `corner` (x, y):
    /// a geographic tile as the national lidar's, for tests.
    pub fn geotiff(w: usize, h: usize, data: &[f32], px: [f64; 2], corner: [f64; 2]) -> Vec<u8> {
        geotiff_keys(w, h, data, px, corner, &[])
    }

    /// [`geotiff`] with a GeoKey directory holding `keys` (key, location 0, count 1, value):
    /// a projected model's (1025 raster type, 3072 projected coordinate system), for tests.
    pub fn geotiff_keys(w: usize, h: usize, data: &[f32], px: [f64; 2], corner: [f64; 2], keys: &[[u16; 2]]) -> Vec<u8> {
        assert_eq!(data.len(), w * h);
        let mut out: Vec<u8> = b"II".to_vec();
        out.extend_from_slice(&42u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        let data_at = out.len() as u32;
        for v in data {
            out.extend_from_slice(&v.to_le_bytes());
        }
        let pix_at = out.len() as u32;
        for v in [px[0], px[1], 0.0] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        let tie_at = out.len() as u32;
        for v in [0.0, 0.0, 0.0, corner[0], corner[1], 0.0] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        let keys_at = out.len() as u32;
        if !keys.is_empty() {
            for v in [1u16, 1, 0, keys.len() as u16] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            for k in keys {
                for v in [k[0], 0, 1, k[1]] {
                    out.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        let nodata_at = out.len() as u32;
        out.extend_from_slice(b"-9999\0");
        if out.len() % 2 == 1 {
            out.push(0);
        }
        let ifd = out.len() as u32;
        out[4..8].copy_from_slice(&ifd.to_le_bytes());
        let short = |v: u16| pad2(v.to_le_bytes());
        let mut entries: Vec<(u16, u16, u32, [u8; 4])> = vec![
            (256, 4, 1, (w as u32).to_le_bytes()),
            (257, 4, 1, (h as u32).to_le_bytes()),
            (258, 3, 1, short(32)),
            (259, 3, 1, short(1)),
            (273, 4, 1, data_at.to_le_bytes()),
            (277, 3, 1, short(1)),
            (278, 4, 1, (h as u32).to_le_bytes()),
            (279, 4, 1, ((w * h * 4) as u32).to_le_bytes()),
            (339, 3, 1, short(3)),
            (33550, 12, 3, pix_at.to_le_bytes()),
            (33922, 12, 6, tie_at.to_le_bytes()),
            (42113, 2, 6, nodata_at.to_le_bytes()),
        ];
        if !keys.is_empty() {
            entries.insert(entries.len() - 1, (34735, 3, 4 * (keys.len() as u32 + 1), keys_at.to_le_bytes()));
        }
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        for (tag, typ, cnt, val) in entries {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&typ.to_le_bytes());
            out.extend_from_slice(&cnt.to_le_bytes());
            out.extend_from_slice(&val);
        }
        out.extend_from_slice(&0u32.to_le_bytes());
        out
    }

    #[test]
    fn reads_tiny_tiled_float_tiff() {
        for le in [true, false] {
            let r = read_f32(&synthetic(le)).expect("parse");
            assert_eq!((r.width, r.height), (5, 3));
            assert_eq!(r.get(0, 0), 0.5);
            assert_eq!(r.get(4, 0), 4.5, "second tile across");
            assert_eq!(r.get(3, 1), 13.5);
            assert_eq!(r.get(2, 2), 22.5, "second tile row");
            assert_eq!(r.get(4, 2), -9999.0, "sparse tile = nodata");
            assert_eq!(r.nodata, Some(-9999.0));
            assert_eq!(r.pixel, Some([2.0, 2.0]));
            assert_eq!(r.origin, Some([1000.0, 5000.0]));
        }
        assert!(read_f32(b"not a tiff").is_err());
    }
}
