//! The world scene's picture objects (docs/superpowers/specs/2026-12-19-world-scene-design.md,
//! 9.2): finished triangles of one S2 cell, by draw group, read without computing any
//! geometry.
//!
//! ```text
//! "M7MESH\0\0", u32 version 1
//! u8 face, u8 level, u32 i, u32 j          the cell
//! u8 kind                                  0 chunk at low geometry, 1 chunk at full, 2 mid, 3 far
//! f64 x, y, z                              the reference point the positions are relative to
//! u32 parts
//!   each: u8 group, u32 triangles, u32 ranges, u64 deflated length, then deflated:
//!         positions (9 x f32 a triangle), normals (3 x i16 a triangle, the face's, in
//!         1 / 32767), colours (3 x 4 x u8 a triangle, sRGB, alpha last), ranges
//!         (u32 first triangle, u32 count, u64 the cell's id: the patches of a mid or far
//!         object)
//! u32 grids, u64 deflated length, then deflated (version 2):
//!         per grid f64 ax, az, res, u8 n, u32 triangles, u32 skirts; then every grid's
//!         (n + 1)^2 heights (f32), every triangle's number (u16), every triangle's colour
//!         (4 x u8), every skirt's segment (u16), every skirt's depth (f32)
//! u32 calls, u64 deflated length, then deflated (version 2):
//!         per call u8 group, u8 kind, u8 words; then every call's words (u32)
//! u32 children, u64 each: their checksums row by row (0: no such child; mid and far)
//! u64 FNV-1a 64 of everything before it
//! ```
//!
//! Grids and calls (version 2) are records of what the game draws with its own functions
//! (`m7-app`'s `road_view::GridPiece`, `road_view::Call`): a terrain piece's grid
//! triangles (its corner, resolution, vertex heights, and per triangle drawn its number
//! and colour), and drawing calls that make many triangles from a few numbers (trees,
//! shrubs, masonry). Drawn, they are the triangles the bake would have stored, the same
//! bits; stored so, the Busa's chunks are a fraction of the size. Grids are in draw group 0.
//!
//! Triangles are lists (no shared vertices): the flat-shaded picture has a normal per face.
//! Positions are `f32`, relative to the reference point as the game draws them; normals and
//! colours are quantised (`i16` and `u8`: the colours as the game's palette writes them,
//! in sRGB; a step of 1 / 255).

use crate::format::fnv1a;
use crate::s2cell::Cell;

pub const MAGIC: &[u8; 8] = b"M7MESH\0\0";
pub const VERSION: u32 = 2;

/// What an object is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    ChunkLow = 0,
    ChunkFull = 1,
    Mid = 2,
    Far = 3,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::ChunkLow => "low",
            Kind::ChunkFull => "full",
            Kind::Mid => "mid",
            Kind::Far => "far",
        }
    }
    fn from_u8(v: u8) -> Option<Kind> {
        [Kind::ChunkLow, Kind::ChunkFull, Kind::Mid, Kind::Far].into_iter().find(|k| *k as u8 == v)
    }
}

/// A draw group's triangles.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Part {
    pub group: u8,
    /// Three corners a triangle, relative to the object's reference point.
    pub pos: Vec<[f32; 3]>,
    /// One a triangle.
    pub nor: Vec<[i16; 3]>,
    /// Three a triangle (sRGB, alpha).
    pub col: Vec<[u8; 4]>,
    /// (first triangle, count, cell id) of each patch (mid and far objects).
    pub ranges: Vec<(u32, u32, u64)>,
}

impl Part {
    pub fn triangles(&self) -> usize {
        self.pos.len() / 3
    }
}

/// A terrain piece's grid triangles (see the module text): its corner (world), the grid's
/// cell [m] and cells a side, the (n + 1)^2 vertex heights row by row, per triangle drawn
/// its number and colour (sRGB), and per skirt quad along its edges its segment and depth.
#[derive(Clone, Debug, PartialEq)]
pub struct GridRec {
    pub ax: f64,
    pub az: f64,
    pub res: f64,
    pub n: u8,
    pub hs: Vec<f32>,
    pub tris: Vec<(u16, [u8; 4])>,
    pub skirts: Vec<(u16, f32)>,
}

/// A drawing call: its draw group, its kind and its arguments as 32-bit words (the game's
/// `road_view::Call`).
#[derive(Clone, Debug, PartialEq)]
pub struct CallRec {
    pub group: u8,
    pub kind: u8,
    pub words: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeshObject {
    pub cell: Cell,
    pub kind: Kind,
    pub reference: [f64; 3],
    pub parts: Vec<Part>,
    /// Records drawn by the game (version 2): positions in them are world positions.
    pub grids: Vec<GridRec>,
    pub calls: Vec<CallRec>,
    /// Its children's checksums, row by row (0: no such child): a mid object's tiles, a
    /// far object's mids. Empty for a chunk.
    pub kids: Vec<u64>,
}

/// A unit normal as stored.
pub fn quantise_normal(n: [f32; 3]) -> [i16; 3] {
    n.map(|v| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16)
}

/// An sRGB colour in [0, 1] as stored.
pub fn quantise_colour(c: [f32; 4]) -> [u8; 4] {
    c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

impl MeshObject {
    pub fn triangles(&self) -> usize {
        self.parts.iter().map(Part::triangles).sum()
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = MAGIC.to_vec();
        b.extend_from_slice(&VERSION.to_le_bytes());
        b.push(self.cell.face);
        b.push(self.cell.level);
        b.extend_from_slice(&self.cell.i.to_le_bytes());
        b.extend_from_slice(&self.cell.j.to_le_bytes());
        b.push(self.kind as u8);
        for v in self.reference {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&(self.parts.len() as u32).to_le_bytes());
        for p in &self.parts {
            assert!(p.pos.len() == 3 * p.nor.len() && p.col.len() == p.pos.len(), "a part's arrays disagree");
            let mut raw = Vec::with_capacity(p.pos.len() * 16 + p.nor.len() * 6);
            for v in &p.pos {
                for c in v {
                    raw.extend_from_slice(&c.to_le_bytes());
                }
            }
            for n in &p.nor {
                for c in n {
                    raw.extend_from_slice(&c.to_le_bytes());
                }
            }
            for c in &p.col {
                raw.extend_from_slice(c);
            }
            for r in &p.ranges {
                raw.extend_from_slice(&r.0.to_le_bytes());
                raw.extend_from_slice(&r.1.to_le_bytes());
                raw.extend_from_slice(&r.2.to_le_bytes());
            }
            let z = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
            b.push(p.group);
            b.extend_from_slice(&(p.nor.len() as u32).to_le_bytes());
            b.extend_from_slice(&(p.ranges.len() as u32).to_le_bytes());
            b.extend_from_slice(&(z.len() as u64).to_le_bytes());
            b.extend_from_slice(&z);
        }
        // Grids: headers, then the columns.
        let mut g = Vec::new();
        for r in &self.grids {
            assert_eq!(r.hs.len(), (r.n as usize + 1) * (r.n as usize + 1), "a grid's heights");
            for v in [r.ax, r.az, r.res] {
                g.extend_from_slice(&v.to_le_bytes());
            }
            g.push(r.n);
            g.extend_from_slice(&(r.tris.len() as u32).to_le_bytes());
            g.extend_from_slice(&(r.skirts.len() as u32).to_le_bytes());
        }
        for r in &self.grids {
            for h in &r.hs {
                g.extend_from_slice(&h.to_le_bytes());
            }
        }
        for r in &self.grids {
            for t in &r.tris {
                g.extend_from_slice(&t.0.to_le_bytes());
            }
        }
        for r in &self.grids {
            for t in &r.tris {
                g.extend_from_slice(&t.1);
            }
        }
        for r in &self.grids {
            for k in &r.skirts {
                g.extend_from_slice(&k.0.to_le_bytes());
            }
        }
        for r in &self.grids {
            for k in &r.skirts {
                g.extend_from_slice(&k.1.to_le_bytes());
            }
        }
        let z = miniz_oxide::deflate::compress_to_vec_zlib(&g, 6);
        b.extend_from_slice(&(self.grids.len() as u32).to_le_bytes());
        b.extend_from_slice(&(z.len() as u64).to_le_bytes());
        b.extend_from_slice(&z);
        // Calls: headers, then the words.
        let mut c = Vec::new();
        for r in &self.calls {
            assert!(r.words.len() < 256, "a call's words");
            c.extend_from_slice(&[r.group, r.kind, r.words.len() as u8]);
        }
        for r in &self.calls {
            for w in &r.words {
                c.extend_from_slice(&w.to_le_bytes());
            }
        }
        let z = miniz_oxide::deflate::compress_to_vec_zlib(&c, 6);
        b.extend_from_slice(&(self.calls.len() as u32).to_le_bytes());
        b.extend_from_slice(&(z.len() as u64).to_le_bytes());
        b.extend_from_slice(&z);
        b.extend_from_slice(&(self.kids.len() as u32).to_le_bytes());
        for k in &self.kids {
            b.extend_from_slice(&k.to_le_bytes());
        }
        let h = fnv1a(&b);
        b.extend_from_slice(&h.to_le_bytes());
        b
    }

    /// Its checksum (the file's trailer; the name its parent lists it by).
    pub fn checksum(bytes: &[u8]) -> u64 {
        u64::from_le_bytes(bytes[bytes.len() - 8..].try_into().unwrap())
    }

    pub fn from_bytes(b: &[u8]) -> Result<MeshObject, String> {
        if b.len() < 8 + 4 + 8 || &b[..8] != MAGIC {
            return Err("not a 7m picture object".into());
        }
        let (body, tail) = b.split_at(b.len() - 8);
        if fnv1a(body) != u64::from_le_bytes(tail.try_into().unwrap()) {
            return Err("picture object checksum mismatch (damaged or truncated)".into());
        }
        let mut at = 8;
        let mut take = |n: usize| -> Result<&[u8], String> {
            let s = body.get(at..at + n).ok_or("picture object truncated")?;
            at += n;
            Ok(s)
        };
        let v = u32::from_le_bytes(take(4)?.try_into().unwrap());
        if v != VERSION {
            return Err(format!("picture object version {v}, this build reads {VERSION}"));
        }
        let h = take(10)?;
        let cell = Cell { face: h[0], level: h[1], i: u32::from_le_bytes(h[2..6].try_into().unwrap()), j: u32::from_le_bytes(h[6..10].try_into().unwrap()) };
        let kind = Kind::from_u8(take(1)?[0]).ok_or("picture object: unknown kind")?;
        let mut reference = [0.0; 3];
        for r in reference.iter_mut() {
            *r = f64::from_le_bytes(take(8)?.try_into().unwrap());
        }
        let n = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        if n > 256 {
            return Err("picture object: implausible part count".into());
        }
        let mut parts = Vec::with_capacity(n);
        for _ in 0..n {
            let group = take(1)?[0];
            let tris = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
            let nr = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
            let zl = u64::from_le_bytes(take(8)?.try_into().unwrap()) as usize;
            let want = tris * (36 + 6 + 12) + nr * 16;
            let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(take(zl)?, want).map_err(|e| format!("picture object: {e:?}"))?;
            if raw.len() != want {
                return Err("picture object: a part's size is wrong".into());
            }
            let (pb, rest) = raw.split_at(tris * 36);
            let (nb, rest) = rest.split_at(tris * 6);
            let (cb, rb) = rest.split_at(tris * 12);
            let f = |c: &[u8]| f32::from_le_bytes(c.try_into().unwrap());
            let pos = pb.chunks_exact(12).map(|c| [f(&c[0..4]), f(&c[4..8]), f(&c[8..12])]).collect();
            let i = |c: &[u8]| i16::from_le_bytes(c.try_into().unwrap());
            let nor = nb.chunks_exact(6).map(|c| [i(&c[0..2]), i(&c[2..4]), i(&c[4..6])]).collect();
            let col = cb.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
            let ranges = rb.chunks_exact(16).map(|c| (u32::from_le_bytes(c[0..4].try_into().unwrap()), u32::from_le_bytes(c[4..8].try_into().unwrap()), u64::from_le_bytes(c[8..16].try_into().unwrap()))).collect();
            parts.push(Part { group, pos, nor, col, ranges });
        }
        let inflate = |z: &[u8]| miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(z, 1 << 30).map_err(|e| format!("picture object: {e:?}"));
        // Grids.
        let ng = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        let zl = u64::from_le_bytes(take(8)?.try_into().unwrap()) as usize;
        let g = inflate(take(zl)?)?;
        let mut grids = Vec::with_capacity(ng);
        {
            let mut at = 0usize;
            let mut rd = |n: usize| -> Result<&[u8], String> {
                let s = g.get(at..at + n).ok_or("picture object: grids truncated")?;
                at += n;
                Ok(s)
            };
            let mut heads = Vec::with_capacity(ng);
            for _ in 0..ng {
                let f = |b: &[u8]| f64::from_le_bytes(b.try_into().unwrap());
                let (ax, az, res) = (f(rd(8)?), f(rd(8)?), f(rd(8)?));
                let n = rd(1)?[0];
                let nt = u32::from_le_bytes(rd(4)?.try_into().unwrap()) as usize;
                let ns = u32::from_le_bytes(rd(4)?.try_into().unwrap()) as usize;
                heads.push((ax, az, res, n, nt, ns));
            }
            let mut hs: Vec<Vec<f32>> = Vec::with_capacity(ng);
            for h in &heads {
                let m = (h.3 as usize + 1) * (h.3 as usize + 1);
                hs.push(rd(4 * m)?.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect());
            }
            let mut idx: Vec<Vec<u16>> = Vec::with_capacity(ng);
            for h in &heads {
                idx.push(rd(2 * h.4)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect());
            }
            let mut cols: Vec<Vec<[u8; 4]>> = Vec::with_capacity(ng);
            for h in &heads {
                cols.push(rd(4 * h.4)?.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect());
            }
            let mut segs: Vec<Vec<u16>> = Vec::with_capacity(ng);
            for h in &heads {
                segs.push(rd(2 * h.5)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect());
            }
            for (k, h) in heads.iter().enumerate() {
                let depths: Vec<f32> = rd(4 * h.5)?.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
                grids.push(GridRec {
                    ax: h.0,
                    az: h.1,
                    res: h.2,
                    n: h.3,
                    hs: std::mem::take(&mut hs[k]),
                    tris: idx[k].iter().copied().zip(std::mem::take(&mut cols[k])).collect(),
                    skirts: segs[k].iter().copied().zip(depths).collect(),
                });
            }
            if at != g.len() {
                return Err("picture object: grids' size is wrong".into());
            }
        }
        // Calls.
        let nc = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        let zl = u64::from_le_bytes(take(8)?.try_into().unwrap()) as usize;
        let c = inflate(take(zl)?)?;
        let mut calls = Vec::with_capacity(nc);
        {
            let heads = c.get(..3 * nc).ok_or("picture object: calls truncated")?;
            let mut at = 3 * nc;
            for h in heads.chunks_exact(3) {
                let n = h[2] as usize;
                let w = c.get(at..at + 4 * n).ok_or("picture object: calls truncated")?;
                at += 4 * n;
                calls.push(CallRec { group: h[0], kind: h[1], words: w.chunks_exact(4).map(|q| u32::from_le_bytes(q.try_into().unwrap())).collect() });
            }
            if at != c.len() {
                return Err("picture object: calls' size is wrong".into());
            }
        }
        let nk = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        if nk > 1 << 16 {
            return Err("picture object: implausible child count".into());
        }
        let kids = (0..nk).map(|_| take(8).map(|c| u64::from_le_bytes(c.try_into().unwrap()))).collect::<Result<Vec<_>, _>>()?;
        if at != body.len() {
            return Err("picture object: trailing data".into());
        }
        Ok(MeshObject { cell, kind, reference, parts, grids, calls, kids })
    }

    /// Its path under the format generation's folder:
    /// `<level>/<token>.<checksum>.<kind>.m7m` (`bytes`: `to_bytes`).
    pub fn path(&self, bytes: &[u8]) -> String {
        format!("{}/{}.{:016x}.{}.m7m", self.cell.level, self.cell.token(), u64::from_le_bytes(bytes[bytes.len() - 8..].try_into().unwrap()), self.kind.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let o = MeshObject {
            cell: Cell { face: 2, level: 15, i: 591, j: 12388 },
            kind: Kind::ChunkFull,
            reference: [-512.0, 0.0, 256.0],
            parts: vec![
                Part { group: 0, pos: vec![[0.0, 1.0, 2.0], [3.5, -4.0, 5.25], [6.0, 7.0, 8.0]], nor: vec![quantise_normal([0.0, 1.0, 0.0])], col: vec![[1, 2, 3, 255], [4, 5, 6, 255], [7, 8, 9, 128]], ranges: vec![] },
                Part { group: 4, pos: vec![], nor: vec![], col: vec![], ranges: vec![(0, 0, 77)] },
            ],
            grids: vec![GridRec { ax: 32.0, az: -64.0, res: 16.0, n: 2, hs: (0..9).map(|v| v as f32 * 0.5).collect(), tris: vec![(0, [1, 2, 3, 255]), (7, [9, 9, 9, 255])], skirts: vec![(1, 3.5), (5, 2.25)] }],
            calls: vec![CallRec { group: 3, kind: 0, words: vec![1, 2, 3, 4, 5, 6] }, CallRec { group: 14, kind: 3, words: (0..26).collect() }],
            kids: vec![0, 5, 0x1234_5678_9abc_def0],
        };
        let b = o.to_bytes();
        assert_eq!(MeshObject::from_bytes(&b).unwrap(), o);
        assert!(MeshObject::from_bytes(&b[..b.len() - 1]).is_err());
        assert_eq!(o.path(&b), format!("15/{}.{:016x}.full.m7m", o.cell.token(), u64::from_le_bytes(b[b.len() - 8..].try_into().unwrap())));
        assert_eq!(quantise_normal([1.0, -1.0, 0.5]), [32767, -32767, 16384]);
        // A colour stored in 1 / 255 and read back as a fraction comes back the same.
        for v in 0..=255u8 {
            assert_eq!(quantise_colour([v as f32 / 255.0; 4]), [v; 4]);
        }
    }
}
