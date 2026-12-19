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
//! u32 children, u64 each: their checksums row by row (0: no such child; mid and far)
//! u64 FNV-1a 64 of everything before it
//! ```
//!
//! Triangles are lists (no shared vertices): the flat-shaded picture has a normal per face.
//! Positions are `f32`, relative to the reference point as the game draws them; normals and
//! colours are quantised (`i16` and `u8`: the colours as the game's palette writes them,
//! in sRGB; a step of 1 / 255).

use crate::format::fnv1a;
use crate::s2cell::Cell;

pub const MAGIC: &[u8; 8] = b"M7MESH\0\0";
pub const VERSION: u32 = 1;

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

#[derive(Clone, Debug, PartialEq)]
pub struct MeshObject {
    pub cell: Cell,
    pub kind: Kind,
    pub reference: [f64; 3],
    pub parts: Vec<Part>,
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
        let nk = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
        if nk > 1 << 16 {
            return Err("picture object: implausible child count".into());
        }
        let kids = (0..nk).map(|_| take(8).map(|c| u64::from_le_bytes(c.try_into().unwrap()))).collect::<Result<Vec<_>, _>>()?;
        if at != body.len() {
            return Err("picture object: trailing data".into());
        }
        Ok(MeshObject { cell, kind, reference, parts, kids })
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
            kids: vec![0, 5, 0x1234_5678_9abc_def0],
        };
        let b = o.to_bytes();
        assert_eq!(MeshObject::from_bytes(&b).unwrap(), o);
        assert!(MeshObject::from_bytes(&b[..b.len() - 1]).is_err());
        assert_eq!(o.path(&b), format!("15/{}.{:016x}.full.m7m", o.cell.token(), u64::from_le_bytes(b[b.len() - 8..].try_into().unwrap())));
        assert_eq!(quantise_normal([1.0, -1.0, 0.5]), [32767, -32767, 16384]);
    }
}
