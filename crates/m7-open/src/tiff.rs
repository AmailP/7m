//! GeoTIFF files, whoever wrote them: the numbers of a band, and what the file says of where they
//! lie and what they are ([`Head`]). TIFF and BigTIFF, either byte order, strips or tiles, bands
//! together or apart, whole numbers and floating-point ones of 8 to 64 bits (the
//! door lets heights of 16 and more in); stored as they are or by PackBits, LZW, deflate or
//! Zstandard, with any of the predictors.
//!
//! The `tiff` crate reads them; their blocks are unpacked here first, each from its own bytes and no
//! others ([`unpack`]). (The crate has Zstandard through a C library alone, refuses right LZW blocks
//! that lack their end's mark, and reads a deflate block that is cut short on into the next one.)
//! Every file goes to it under a header of our own, which says "numbers, stored as they are" and
//! nothing of colours ([`band`]).

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use tiff::decoder::{ifd::Value, Decoder, DecodingResult, Limits};
use tiff::tags::{ByteOrder, Tag};

/// The numbers of the compressions (deflate has an old one too).
const STORED: u64 = 1;
const LZW: u64 = 5;
const DEFLATE: [u64; 2] = [8, 32_946];
const PACKBITS: u64 = 32_773;
const ZSTD: u64 = 50_000;
/// The most pixels a file has, and bytes a block (16,384 pixels each way; a damaged header can
/// claim any number).
const MOST: usize = 1 << 28;
const MOST_BYTES: usize = 1 << 31;

/// What a file says of itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    pub width: usize,
    pub height: usize,
    pub bands: usize,
    /// Whether its numbers are floating-point ones of 32 bits, as which its no-data value is
    /// then to be read too.
    pub single: bool,
    /// Where the middle of the pixel (column, row) lies: x = p0 + p1 column + p2 row, y = p3 + p4
    /// column + p5 row, in the units of its coordinates.
    pub place: Option<[f64; 6]>,
    /// The keys of its coordinates that are numbers of a register (GeoTIFF's GeoKeys).
    pub keys: BTreeMap<u16, u16>,
    /// The number that stands for none, as it is stored.
    pub nodata: Option<f64>,
    items: Vec<Item>,
}

/// A remark in the file about all its bands or one of them (GDAL's `Item`s).
#[derive(Clone, Debug, PartialEq)]
struct Item {
    band: Option<usize>,
    role: String,
    text: String,
}

impl Head {
    /// What the file says of a band (from 1) under this role: `scale`, `offset`, `unittype`.
    pub fn says(&self, band: usize, role: &str) -> Option<&str> {
        self.items.iter().find(|i| i.role == role && i.band.is_none_or(|b| b + 1 == band)).map(|i| i.text.as_str())
    }
}

type Reader<'a> = Decoder<Cursor<&'a [u8]>>;

fn reader(bytes: &[u8]) -> Result<Reader<'_>, String> {
    let mut l = Limits::default();
    // (a tag's values stand in the file)
    (l.ifd_value_size, l.decoding_buffer_size, l.intermediate_buffer_size) = (bytes.len(), MOST_BYTES, MOST_BYTES);
    Ok(Decoder::new(Cursor::new(bytes)).map_err(|e| format!("tiff: {e}"))?.with_limits(l))
}

fn tag<T>(d: &mut Reader, n: u16, of: fn(Value) -> tiff::TiffResult<T>) -> Result<Option<T>, String> {
    d.find_tag(Tag::from_u16_exhaustive(n)).and_then(|v| v.map(of).transpose()).map_err(|e| format!("tiff: tag {n}: {e}"))
}

fn number(d: &mut Reader, n: u16, else_: u64) -> Result<u64, String> {
    Ok(tag(d, n, Value::into_u64)?.unwrap_or(else_))
}

/// A number written as text.
fn read(t: &str) -> Result<f64, String> {
    t.trim_matches(|c: char| c.is_whitespace() || c == '\0').parse().map_err(|_| format!("tiff: '{t}' is no number"))
}

/// The items of GDAL's metadata: `<Item name="..." sample="0" role="scale">0.01</Item>`.
fn items(xml: &str) -> Result<Vec<Item>, String> {
    let mut out = Vec::new();
    for i in xml.split("<Item").skip(1) {
        let Some((head, rest)) = i.split_once('>') else { return Err("tiff: metadata cut short".into()) };
        let say = |k: &str| head.split_once(&format!(" {k}=\"")).and_then(|(_, v)| v.split_once('"')).map(|v| v.0);
        let band = say("sample").map(|s| s.parse().map_err(|_| format!("tiff: metadata of sample '{s}'"))).transpose()?;
        if let (Some(role), Some((text, _))) = (say("role"), rest.split_once("</Item>")) {
            out.push(Item { band, role: role.into(), text: text.trim().into() });
        }
    }
    Ok(out)
}

/// Where its pixels lie: by a matrix (tag 34264), or by a pixel's size and a tie point (33550,
/// 33922). `half`: they name the corner of a pixel, not its middle.
fn place(d: &mut Reader, half: bool) -> Result<Option<[f64; 6]>, String> {
    let (m, size, tie) = (tag(d, 34264, Value::into_f64_vec)?, tag(d, 33550, Value::into_f64_vec)?, tag(d, 33922, Value::into_f64_vec)?);
    let p = match (m.as_deref(), size.as_deref(), tie.as_deref()) {
        (Some(m), None, None) if m.len() == 16 => {
            // (its third row is the heights': they are to be as they are)
            if m[8..11] != [0.0; 3] && m[8..11] != [0.0, 0.0, 1.0] || m[11] != 0.0 {
                return Err("tiff: a matrix that moves the heights too".into());
            }
            [m[3], m[0], m[1], m[7], m[4], m[5]]
        }
        (None, Some(&[x, y, ref z @ ..]), Some(&[i, j, _, e, n, up])) => {
            // (a size below zero is read as one above by some programs and as a turn by others)
            if x <= 0.0 || y <= 0.0 {
                return Err("tiff: a pixel size that is not above zero".into());
            }
            if z.iter().any(|z| *z != 0.0 && *z != 1.0) || up != 0.0 {
                return Err("tiff: a pixel size or a tie point that moves the heights too".into());
            }
            [e - i * x, x, 0.0, n + j * y, 0.0, -y]
        }
        (None, None, None) => return Ok(None),
        _ => return Err("tiff: neither one matrix nor one pixel size and one tie point say where its pixels lie".into()),
    };
    let h = if half { 0.5 } else { 0.0 };
    let p = [p[0] + h * (p[1] + p[2]), p[1], p[2], p[3] + h * (p[4] + p[5]), p[4], p[5]];
    if !p.iter().all(|v| v.is_finite()) || p[1] * p[5] == p[2] * p[4] {
        return Err("tiff: pixels without a size".into());
    }
    Ok(Some(p))
}

/// What a file says of itself, none of its numbers read.
pub fn head(bytes: &[u8]) -> Result<Head, String> {
    let d = &mut reader(bytes)?;
    let (width, height) = d.dimensions().map_err(|e| format!("tiff: {e}"))?;
    let mut keys = BTreeMap::new();
    if let Some(k) = tag(d, 34735, Value::into_u16_vec)? {
        for k in k.chunks_exact(4).skip(1) {
            // (key, where its value stands: 0 is here, how many, the value)
            if k[1] == 0 {
                keys.insert(k[0], k[3]);
            }
        }
    }
    // (1025, what a pixel is: 1 an area, whose corner the file places, as where it does not say;
    // 2 a point, whose middle)
    let place = place(d, keys.get(&1025) != Some(&2))?;
    let nodata = tag(d, 42113, Value::into_string)?.map(|t| read(&t)).transpose()?;
    let items = tag(d, 42112, Value::into_string)?.map_or(Ok(Vec::new()), |x| items(&x))?;
    let bands = number(d, 277, 1)? as usize;
    if tag(d, 338, Value::into_u64_vec)?.is_some_and(|e| e.iter().any(|e| [1, 2].contains(e))) {
        return Err("tiff: a band says how much its pixels count, which this baker does not read: have it written as no-data".into());
    }
    let single = (tag(d, 258, Value::into_u64_vec)?.and_then(|b| b.first().copied()), tag(d, 339, Value::into_u64_vec)?.and_then(|b| b.first().copied())) == (Some(32), Some(3));
    // Smaller copies of it may follow; a mask says what of it holds, which nothing here reads.
    while d.more_images() {
        d.next_image().map_err(|e| format!("tiff: {e}"))?;
        if number(d, 254, 0)? & 4 != 0 {
            return Err("tiff: a mask beside the numbers, which this baker does not read: have it written as no-data".into());
        }
    }
    Ok(Head { width: width as usize, height: height as usize, bands, single, place, keys, nodata, items })
}

/// A whole number in `n` bytes, in the file's order.
fn put(out: &mut Vec<u8>, le: bool, v: u64, n: usize) {
    let b = v.to_le_bytes();
    if le {
        out.extend(&b[..n]);
    } else {
        out.extend(b[..n].iter().rev());
    }
}

/// The first `whole` bytes that a block holds, or what there is of them, after those in `out`.
fn unpack(pack: u64, b: &[u8], out: &mut Vec<u8>, whole: usize) -> Result<(), String> {
    match pack {
        STORED => out.extend(&b[..b.len().min(whole)]),
        LZW => lzw(b, out, whole)?,
        PACKBITS => packbits(b, out, whole)?,
        ZSTD => {
            let z = ruzstd::decoding::StreamingDecoder::new(b).map_err(|e| format!("tiff: zstd: {e}"))?;
            z.take(whole as u64).read_to_end(out).map_err(|e| format!("tiff: zstd: {e}"))?;
        }
        p if DEFLATE.contains(&p) => {
            flate2::read::ZlibDecoder::new(b).take(whole as u64).read_to_end(out).map_err(|e| format!("tiff: deflate: {e}"))?;
        }
        p => return Err(format!("tiff: compression {p}, which this baker does not read")),
    }
    Ok(())
}

/// PackBits: a byte n, then n + 1 bytes as they are, or one byte 257 - n times; 128 is nothing.
fn packbits(b: &[u8], out: &mut Vec<u8>, whole: usize) -> Result<(), String> {
    let (end, mut at) = (out.len() + whole, 0);
    while out.len() < end && at < b.len() {
        let n = b[at] as usize;
        let (to, times) = if n < 128 { (at + 2 + n, 1) } else { (at + 2, 257 - n) };
        if n == 128 {
            at += 1;
            continue;
        }
        let run = b.get(at + 1..to).ok_or("tiff: packbits: a block cut short")?;
        (0..times).for_each(|_| out.extend(run));
        at = to;
    }
    out.truncate(end);
    Ok(())
}

/// LZW. (A block may end without the code that says so.)
fn lzw(b: &[u8], out: &mut Vec<u8>, whole: usize) -> Result<(), String> {
    // (a block begins with the code that clears the table, 9 bits of 100000000; the first writers'
    // had their bits the other way round)
    if b[0] != 0x80 {
        return Err("tiff: lzw: a block that does not begin as one".into());
    }
    let mut d = weezl::decode::Decoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8);
    let (end, mut at, mut read) = (out.len() + whole, out.len(), 0);
    while at < end {
        // (room for a little at a time: a damaged header can claim any size)
        out.resize((at + (1 << 16)).min(end), 0);
        let r = d.decode_bytes(&b[read..], &mut out[at..]);
        (read, at) = (read + r.consumed_in, at + r.consumed_out);
        match r.status {
            Ok(weezl::LzwStatus::Ok) => {}
            Ok(_) => break,
            Err(e) => return Err(format!("tiff: lzw: {e}")),
        }
    }
    out.truncate(at);
    Ok(())
}

/// The numbers of a band (from 1), row by row from the first, as they are stored; NaN in a block
/// the file leaves out.
pub fn band(bytes: &[u8], band: usize) -> Result<Vec<f64>, String> {
    let d = &mut reader(bytes)?;
    let (width, height) = d.dimensions().map(|d| (d.0 as usize, d.1 as usize)).map_err(|e| format!("tiff: {e}"))?;
    let bands = number(d, 277, 1)? as usize;
    if width.checked_mul(height).is_none_or(|n| n > MOST) || bands > u16::MAX as usize {
        return Err(format!("tiff: {width} by {height} pixels of {bands} bands: too many"));
    }
    if !(1..=bands).contains(&band) {
        return Err(format!("tiff: no band {band}, it has {bands}"));
    }
    let bits = tag(d, 258, Value::into_u64_vec)?.and_then(|b| b.first().copied()).unwrap_or(1);
    if ![8, 16, 32, 64].contains(&bits) {
        return Err(format!("tiff: numbers of {bits} bits"));
    }
    let format = tag(d, 339, Value::into_u64_vec)?.and_then(|f| f.first().copied()).unwrap_or(1);
    let (pack, predictor) = (number(d, 259, STORED)?, number(d, 317, 1)?);
    if [STORED, PACKBITS].contains(&pack) && predictor != 1 {
        return Err("tiff: differences (a predictor) in blocks that have none by the format: programs read them in two ways".into());
    }
    if number(d, 266, 1)? != 1 {
        return Err("tiff: bytes with their bits in reverse".into());
    }
    let apart = number(d, 284, 1)? == 2;
    let tiled = tag(d, 322, Value::into_u64)?.is_some();
    // Its blocks: how wide and high they are, where they begin and how long they are.
    let (w, h, tags) = if tiled { (number(d, 322, 0)? as usize, number(d, 323, 0)? as usize, [324, 325]) } else { (width, number(d, 278, height as u64)?.min(height as u64) as usize, [273, 279]) };
    let mut of = |n: u16| tag(d, n, Value::into_u64_vec)?.ok_or(format!("tiff: no tag {n}"));
    let (from, long) = (of(tags[0])?, of(tags[1])?);
    let (across, down) = (width.div_ceil(w.max(1)), height.div_ceil(h.max(1)));
    let each = across * down;
    if w == 0 || h == 0 || from.len() != each * if apart { bands } else { 1 } || long.len() != from.len() {
        return Err("tiff: its blocks do not cover it".into());
    }
    let first = if apart { (band - 1) * each } else { 0 };
    let per = if apart { 1 } else { bands };
    let full = w.checked_mul(h).and_then(|n| n.checked_mul(per * bits as usize / 8)).filter(|n| *n <= MOST_BYTES).ok_or("tiff: blocks too large")?;

    // The same blocks of this band under a header of our own, a BigTIFF's.
    let le = matches!(d.byte_order(), ByteOrder::LittleEndian);
    let mut out: Vec<u8> = if le { b"II".to_vec() } else { b"MM".to_vec() };
    for (v, n) in [(43, 2), (8, 2), (0, 2), (0, 8)] {
        put(&mut out, le, v, n);
    }
    let (mut at, mut sizes) = (Vec::new(), Vec::new());
    for n in first..first + each {
        let (a, l) = (from[n] as usize, long[n] as usize);
        // (the last strip ends with the picture, a tile never does)
        let whole = if tiled { full } else { full / h * h.min(height - (n - first) * h) };
        at.push(out.len() as u64);
        if a > 0 || l > 0 {
            let b = a.checked_add(l).and_then(|e| bytes.get(a..e)).filter(|b| a > 0 && !b.is_empty()).ok_or("tiff: a block of nothing or past the file's end")?;
            unpack(pack, b, &mut out, whole)?;
            if out.len() - (at[at.len() - 1] as usize) < whole {
                return Err("tiff: a block shorter than its numbers".into());
            }
        }
        let size = out.len() - at[at.len() - 1] as usize;
        sizes.push(size as u64);
    }
    let lists = [&at, &sizes].map(|l| {
        let a = out.len() as u64;
        l.iter().for_each(|v| put(&mut out, le, *v, 8));
        a
    });
    let every = |n: u64| (per as u64, vec![n; per]);
    let one = |n: usize| (1, vec![n as u64]);
    // (tag, the bytes of a value, how many, the values or where they stand)
    let mut entries = vec![(256, 4, one(width)), (257, 4, one(height)), (258, 2, every(bits)), (259, 2, one(STORED as usize)), (262, 2, one(1)), (277, 2, one(per)), (317, 2, one(predictor as usize)), (339, 2, every(format))];
    let list = |k: usize| (each as u64, vec![if each == 1 { [&at, &sizes][k][0] } else { lists[k] }]);
    entries.push((tags[0], 8, list(0)));
    entries.push((tags[1], 8, list(1)));
    entries.extend(if tiled { vec![(322, 4, one(w)), (323, 4, one(h))] } else { vec![(278, 4, one(h))] });
    entries.sort_by_key(|e| e.0);
    // (values that do not fit in their entry stand before the directory)
    for (_, size, (n, v)) in entries.iter_mut().filter(|e| e.1 == 2 && e.2 .0 > 4) {
        let a = out.len() as u64;
        v.iter().for_each(|v| put(&mut out, le, *v, *size));
        (*n, *v) = (per as u64, vec![a]);
    }
    let dir = out.len() as u64;
    let mut start = Vec::new();
    put(&mut start, le, dir, 8);
    out[8..16].copy_from_slice(&start);
    put(&mut out, le, entries.len() as u64, 8);
    for (t, size, (n, v)) in entries {
        put(&mut out, le, t as u64, 2);
        put(&mut out, le, match size { 2 => 3, 4 => 4, _ => 16 }, 2);
        put(&mut out, le, n, 8);
        let to = out.len() + 8;
        let inside = n as usize * size <= 8;
        v.iter().for_each(|v| put(&mut out, le, *v, if inside { size } else { 8 }));
        out.resize(to, 0);
    }
    put(&mut out, le, 0, 8);

    let d = &mut reader(&out)?;
    let mut all = vec![f64::NAN; width * height];
    let skip = if apart { 0 } else { band - 1 };
    for n in 0..each {
        if sizes[n] == 0 {
            continue;
        }
        let (bw, _) = d.chunk_data_dimensions(n as u32);
        let (x, y) = (n % across * w, n / across * h);
        let mut lay = |v: &mut dyn Iterator<Item = f64>| {
            for (m, v) in v.enumerate().filter(|(m, _)| m % per == skip) {
                let (col, row) = (m / per % bw as usize, m / per / bw as usize);
                all[(y + row) * width + x + col] = v;
            }
        };
        match d.read_chunk(n as u32).map_err(|e| format!("tiff: {e}"))? {
            DecodingResult::U8(v) => lay(&mut v.into_iter().map(f64::from)),
            DecodingResult::U16(v) => lay(&mut v.into_iter().map(f64::from)),
            DecodingResult::U32(v) => lay(&mut v.into_iter().map(f64::from)),
            DecodingResult::U64(v) => lay(&mut v.into_iter().map(|v| v as f64)),
            DecodingResult::I8(v) => lay(&mut v.into_iter().map(f64::from)),
            DecodingResult::I16(v) => lay(&mut v.into_iter().map(f64::from)),
            DecodingResult::I32(v) => lay(&mut v.into_iter().map(f64::from)),
            DecodingResult::I64(v) => lay(&mut v.into_iter().map(|v| v as f64)),
            DecodingResult::F16(v) => lay(&mut v.into_iter().map(f64::from)),
            DecodingResult::F32(v) => lay(&mut v.into_iter().map(f64::from)),
            DecodingResult::F64(v) => lay(&mut v.into_iter()),
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outside::{file, geotiff, tagged};

    #[test]
    fn a_photos_colours_are_read_band_by_band() {
        let b = file("photo");
        let h = head(&b).unwrap();
        assert_eq!((h.width, h.height, h.bands, h.nodata), (20, 10, 3, None));
        for n in 0..3 {
            assert_eq!(band(&b, n + 1).unwrap(), (0..200).map(|v| ((v + 50 * n) % 256) as f64).collect::<Vec<_>>());
        }
        assert!(band(&b, 4).unwrap_err().contains("no band 4"));
    }

    #[test]
    fn a_file_names_the_corners_of_its_pixels_or_their_middles() {
        // The first pixel's middle, half a metre in from the corner that GDAL's gdalinfo gives for
        // either file: 693546.719, 5097116.384.
        for (name, point) in [("plain", Some(&1)), ("middles", Some(&2))] {
            let h = head(&file(name)).unwrap();
            assert_eq!(h.keys.get(&1025), point);
            let p = h.place.unwrap();
            assert!((p[0] - 693_547.219).abs() < 1e-3 && (p[3] - 5_097_115.884).abs() < 1e-3, "{name}: {p:?}");
        }
    }

    #[test]
    fn a_block_gives_its_own_bytes_or_is_short() {
        let all: Vec<u8> = (0..9000u32).map(|n| (n * n / 700 % 251) as u8).collect();
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut z, &all).unwrap();
        let runs: Vec<u8> = all.chunks(100).flat_map(|c| [&[c.len() as u8 - 1][..], c].concat()).collect();
        let l = weezl::encode::Encoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8).encode(&all).unwrap();
        for (pack, b) in [(STORED, all.clone()), (LZW, l.clone()), (DEFLATE[0], z.finish().unwrap()), (PACKBITS, runs)] {
            let mut out = vec![7];
            unpack(pack, &b, &mut out, all.len()).unwrap();
            assert!(out[0] == 7 && out[1..] == all, "{pack}");
            // Cut anywhere: an error, or no more than there is, and that right.
            for n in 1..b.len() {
                let mut out = Vec::new();
                if unpack(pack, &b[..n], &mut out, all.len()).is_ok() {
                    assert!(out == all[..out.len()] && (out.len() < all.len() || n + 8 > b.len()), "{pack}: {n} of {}", b.len());
                }
            }
        }
        // An LZW block may lack its end's mark.
        let mut out = Vec::new();
        unpack(LZW, &l[..l.len() - 1], &mut out, all.len()).unwrap();
        assert_eq!(out, all);
        assert!(unpack(LZW, &[0, 1, 2, 3], &mut out, 5).unwrap_err().contains("does not begin as one"));
        let mut out = Vec::new();
        unpack(PACKBITS, &[128, 254, 9, 1, 4, 5], &mut out, 10).unwrap();
        assert_eq!(out, [9, 9, 9, 4, 5]);
        assert!(unpack(7, &[1], &mut out, 5).unwrap_err().contains("compression 7"));
    }

    #[test]
    fn a_deflate_block_measured_short_is_an_error() {
        // (the bytes after it are there, and would go on being read)
        for name in ["f64-deflate-p3-tiles", "i32-deflate-p2-bigtiff"] {
            let b = file(name);
            let all = band(&b, 1).unwrap();
            let long = tag(&mut reader(&b).unwrap(), if name.contains("tiles") { 325 } else { 279 }, Value::into_u64_vec).unwrap().unwrap();
            // Its first block's length, wherever it stands in the file, made shorter.
            let n = long[0];
            let wide = if name.contains("bigtiff") { 8 } else { 4 };
            let mut tried = 0;
            for at in (0..b.len() - wide).filter(|&at| b[at..at + 2] == (n as u16).to_le_bytes()) {
                let mut c = b.clone();
                c[at..at + 2].copy_from_slice(&(n as u16 / 2).to_le_bytes());
                match head(&c).and_then(|_| band(&c, 1)) {
                    Ok(v) => assert!(v.iter().zip(&all).all(|(a, b)| a == b), "{name}: {at}"),
                    Err(_) => tried += 1,
                }
            }
            assert!(tried > 0, "{name}");
        }
    }

    #[test]
    fn what_this_baker_does_not_read_is_refused() {
        let geo = |tag: u16, value: &[f64]| tagged(&[(tag, 12, value.len(), value.iter().flat_map(|v| v.to_le_bytes()).collect())]);
        let short = |tag: u16, v: u16| tagged(&[(tag, 3, 1, v.to_le_bytes().to_vec())]);
        assert!(head(&tagged(&[])).is_ok() && band(&tagged(&[]), 1).is_ok());
        assert!(head(&short(338, 1)).unwrap_err().contains("how much its pixels count"));
        assert!(head(&short(338, 2)).unwrap_err().contains("how much its pixels count"));
        assert!(head(&short(338, 0)).is_ok());
        assert!(band(&short(266, 2), 1).unwrap_err().contains("in reverse"));
        assert!(band(&short(317, 2), 1).unwrap_err().contains("a predictor"));
        for size in [[-2.0, 1.0, 0.0], [2.0, -1.0, 0.0], [0.0, 1.0, 0.0]] {
            assert!(head(&geo(33550, &size)).unwrap_err().contains("not above zero"), "{size:?}");
        }
        assert!(head(&geo(33550, &[2.0, 1.0, 5.0])).unwrap_err().contains("moves the heights"));
        assert!(head(&geo(33922, &[0.0, 0.0, 0.0, 10.0, 20.0, 3.0])).unwrap_err().contains("moves the heights"));
        let mut m = [0.0; 16];
        (m[0], m[3], m[5], m[7], m[10], m[15]) = (2.0, 10.0, -1.0, 20.0, 1.0, 1.0);
        let turned = |m: [f64; 16]| {
            let b = m.iter().flat_map(|v| v.to_le_bytes()).collect();
            tagged(&[(34264, 12, 16, b), (33550, 0, 0, Vec::new()), (33922, 0, 0, Vec::new())])
        };
        assert_eq!(head(&turned(m)).unwrap().place, head(&tagged(&[])).unwrap().place);
        for (n, v) in [(8, 0.1), (9, 0.1), (11, 4.0)] {
            let mut m = m;
            m[n] = v;
            assert!(head(&turned(m)).unwrap_err().contains("moves the heights"), "{n}");
        }
        let packed = |pack: u16, predictor: u16, block: &[u8]| {
            let mut b = tagged(&[(259, 3, 1, pack.to_le_bytes().to_vec()), (317, 3, 1, predictor.to_le_bytes().to_vec()), (279, 4, 1, (block.len() as u32).to_le_bytes().to_vec())]);
            b[8..8 + block.len()].copy_from_slice(block);
            band(&b, 1)
        };
        assert!(packed(32_773, 2, &[233, 0]).unwrap_err().contains("a predictor"));
        assert_eq!(packed(32_773, 1, &[233, 0]).unwrap(), [0.0; 6]);
        // Blocks that are there and hold nothing: LZW's marks for clear and end; a run cut short.
        assert!(packed(5, 1, &[0x80, 0x40, 0x40]).unwrap_err().contains("shorter than its numbers"));
        assert!(packed(32_773, 1, &[23, 1, 2]).unwrap_err().contains("cut short"));
        // A second picture that is a mask of the first.
        let mut b = tagged(&[]);
        let (dir, second) = (u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize, tagged(&[(254, 4, 1, 4u32.to_le_bytes().to_vec())]));
        let from = u32::from_le_bytes(second[4..8].try_into().unwrap()) as usize;
        let (next, at) = (dir + 2 + 12 * u16::from_le_bytes([b[dir], b[dir + 1]]) as usize, b.len() as u32);
        b[next..next + 4].copy_from_slice(&at.to_le_bytes());
        b.extend(&second[from..]);
        assert!(head(&b).unwrap_err().contains("a mask"));
    }

    #[test]
    fn a_file_cut_short_or_in_disorder_is_an_error() {
        let b = geotiff(3, 2, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], [2.0, 1.0], [10.0, 20.0], 25832);
        assert_eq!(band(&b, 1).unwrap(), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(head(&b).unwrap().place, Some([11.0, 2.0, 0.0, 19.5, 0.0, -1.0]));
        for n in [0, 4, 7, 20, 60, b.len() - 100] {
            assert!(head(&b[..n]).is_err(), "{n}");
        }
        let with = |tag: u16, value: u32| {
            let mut c = b.clone();
            let at = (b.len() - 184..b.len()).find(|&n| b[n..n + 2] == tag.to_le_bytes() && b[n + 8..].len() > 4).unwrap();
            c[at + 8..at + 12].copy_from_slice(&value.to_le_bytes());
            c
        };
        assert!(band(&with(273, 1_000_000), 1).unwrap_err().contains("past the file's end"));
        assert!(band(&with(279, 8), 1).is_err(), "a block shorter than its numbers");
        assert!(band(&with(259, 7), 1).is_err(), "a compression it does not read");
        assert!(band(&with(258, 12), 1).unwrap_err().contains("12 bits"));
        for (tag, value, says) in [(256, 4_000_000_000, "tiff: "), (257, 4_000_000_000, "tiff: "), (277, 60_000, "tiff: ")] {
            assert!(band(&with(tag, value), 1).unwrap_err().contains(says), "{tag}");
        }
        // Any one byte of its directory wrong: an error or numbers, and never the end of the program.
        for n in b.len() - 190..b.len() {
            for v in [0, 1, 0x7f, 0xff] {
                let mut c = b.clone();
                c[n] = v;
                let _ = (head(&c), band(&c, 1));
            }
        }
        // A block that the file leaves out, by both its numbers, has no heights; one is not enough.
        assert!(band(&with(279, 0), 1).is_err() && band(&with(273, 0), 1).is_err());
        let mut none = with(279, 0);
        let at = (b.len() - 184..b.len()).find(|&n| b[n..n + 2] == 273u16.to_le_bytes()).unwrap();
        none[at + 8..at + 12].fill(0);
        assert!(band(&none, 1).unwrap().iter().all(|v| v.is_nan()));
    }

    #[test]
    fn a_scale_is_the_bands_it_is_given_for() {
        let i = items("<GDALMetadata>\n  <Item name=\"OFFSET\" sample=\"1\" role=\"offset\">5</Item>\n  <Item name=\"A\">b</Item>\n  <Item name=\"SCALE\" role=\"scale\">0.01</Item>\n</GDALMetadata>").unwrap();
        let h = Head { width: 1, height: 1, bands: 2, single: false, place: None, keys: BTreeMap::new(), nodata: None, items: i };
        assert_eq!((h.says(1, "scale"), h.says(2, "scale"), h.says(1, "offset"), h.says(2, "offset")), (Some("0.01"), Some("0.01"), None, Some("5")));
    }
}
