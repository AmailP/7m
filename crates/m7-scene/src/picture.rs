//! The world scene's pictures in memory: the triangles of one S2 cell by draw group, as the game builds them
//! from a brick and draws them.
//!
//! Grids and calls are records of what the game draws with its own functions (`m7-app`'s
//! `road_view::GridPiece`, `road_view::Call`): a terrain piece's grid triangles (its corner, resolution, vertex
//! heights, and per triangle drawn its number and colour), and drawing calls that make many triangles from a few
//! numbers (trees, shrubs, masonry). Drawn, they are the same triangles, bit for bit. Grids are in draw group 0.
//!
//! Triangles are lists (no shared vertices): the flat-shaded picture has a normal per face. Positions are `f32`,
//! relative to the reference point; normals and colours are quantised (`i16`, in 1 / 32767, and `u8`, sRGB).

use crate::s2cell::Cell;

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
    /// The setts' pattern coordinates, three a triangle, in the setts' group of a picture the
    /// game builds from a brick; else none.
    pub uv: Vec<[f32; 2]>,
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
    /// Records drawn by the game: positions in them are world positions.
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
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A normal and a colour are stored in whole steps; a colour read back as a fraction is the same.
    #[test]
    fn normals_and_colours_in_steps() {
        assert_eq!(quantise_normal([1.0, -1.0, 0.5]), [32767, -32767, 16384]);
        for v in 0..=255u8 {
            assert_eq!(quantise_colour([v as f32 / 255.0; 4]), [v; 4]);
        }
    }
}
