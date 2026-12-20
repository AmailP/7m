//! Pictures of the world scene from straight above, one for an S2 cell: the globe's map
//! (docs/superpowers/specs/2026-12-19-world-globe-design.md, 11). Made at bake time from
//! the world's own picture objects (`meshfile`), so the map shows what the game draws:
//! the ground's colours, roads, roofs, trees, the lakes.
//!
//! A picture is `size` by `size` pixels over the cell's own (s, t) square: column `i` is
//! s, row `j` is t, so a cell's four children are its four quarters and a picture of a
//! coarser cell is its children's put side by side ([`TopPicture::mosaic`]). On the globe
//! a cell's patch takes the picture with plain 0 to 1 coordinates. Pixels where nothing
//! is drawn are see-through.
//!
//! Drawing ([`Canvas`]): every triangle of an object's parts (a chunk's records are drawn
//! into its parts first, by the game: `m7-app`'s `world_bake::expand`) is put on the cell's (s, t) through the world
//! frame (`S2Frame::st`, plain arithmetic), and at each sample the highest one wins, as
//! seen from above. A triangle's colour is its corners', shaded by its slope against a
//! light from the north-west, 45 degrees up (the map makers' convention; level ground is
//! as the palette has it). Colours are shaded as stored (sRGB); a choice, for a map.
//!
//! The file (`M7TOP`, version 1): the cell, the size, the pixels (RGBA, each row as
//! differences from the pixel to its left, deflated), FNV-1a 64 of all before it. As every
//! object of the world it is named by that checksum, beside the objects of its level:
//! `<level>/<token>.<checksum>.top.m7p`. Which pictures there are, a list says
//! ([`TopList`]): one for each directory, of the pictures of the cells in it, under a fixed
//! name beside the directory, `5/<token>.top.m7l`.

use crate::format::fnv1a;
use crate::meshfile::{MeshObject, Part};
use crate::s2cell::Cell;
use crate::s2frame::S2Frame;

pub const MAGIC: &[u8; 8] = b"M7TOP\0\0\0";
pub const LIST_MAGIC: &[u8; 8] = b"M7TOPS\0\0";
pub const VERSION: u32 = 1;
/// A picture's side [pixels]: a tile's (about 1 km) at 2 m a pixel.
pub const SIZE: u32 = 512;
/// Samples along a pixel's side while drawing (their mean is the pixel).
pub const SAMPLES: u32 = 2;

/// The direction to the light (unit; x east, y up, z south): north-west, 45 degrees up.
const LIGHT: [f32; 3] = [-0.5, std::f32::consts::FRAC_1_SQRT_2, -0.5];
/// Level ground's brightness is 1: `AMBIENT + SUN`, the sun's share by the slope.
const AMBIENT: f32 = 0.58;
const SUN: f32 = 0.42;

/// A picture of a cell from above.
#[derive(Clone, Debug, PartialEq)]
pub struct TopPicture {
    pub cell: Cell,
    pub size: u32,
    /// `size * size` pixels, row by row (t, then s): red, green, blue (sRGB), alpha.
    pub rgba: Vec<u8>,
}

impl TopPicture {
    /// Whether nothing is drawn in it.
    pub fn is_empty(&self) -> bool {
        self.rgba.chunks_exact(4).all(|p| p[3] == 0)
    }

    /// The share of its pixels with something drawn.
    pub fn cover(&self) -> f64 {
        self.rgba.chunks_exact(4).filter(|p| p[3] > 0).count() as f64 / (self.size as f64 * self.size as f64)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        assert_eq!(self.rgba.len(), 4 * (self.size * self.size) as usize);
        let row = 4 * self.size as usize;
        let mut raw = self.rgba.clone();
        // (each pixel as its difference from the one to its left: deflates better)
        for r in raw.chunks_exact_mut(row) {
            for x in (4..row).rev() {
                r[x] = r[x].wrapping_sub(r[x - 4]);
            }
        }
        let z = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 8);
        let mut b = MAGIC.to_vec();
        b.extend_from_slice(&VERSION.to_le_bytes());
        b.push(self.cell.face);
        b.push(self.cell.level);
        b.extend_from_slice(&self.cell.i.to_le_bytes());
        b.extend_from_slice(&self.cell.j.to_le_bytes());
        b.extend_from_slice(&self.size.to_le_bytes());
        b.extend_from_slice(&(z.len() as u64).to_le_bytes());
        b.extend_from_slice(&z);
        let h = fnv1a(&b);
        b.extend_from_slice(&h.to_le_bytes());
        b
    }

    pub fn from_bytes(b: &[u8]) -> Result<TopPicture, String> {
        if b.len() < 8 + 4 + 10 + 4 + 8 + 8 || &b[..8] != MAGIC {
            return Err("not a 7m top picture".into());
        }
        let (body, tail) = b.split_at(b.len() - 8);
        if fnv1a(body) != u64::from_le_bytes(tail.try_into().unwrap()) {
            return Err("top picture checksum mismatch (damaged or truncated)".into());
        }
        let v = u32::from_le_bytes(body[8..12].try_into().unwrap());
        if v != VERSION {
            return Err(format!("top picture version {v}, this build reads {VERSION}"));
        }
        let cell = Cell { face: body[12], level: body[13], i: u32::from_le_bytes(body[14..18].try_into().unwrap()), j: u32::from_le_bytes(body[18..22].try_into().unwrap()) };
        let size = u32::from_le_bytes(body[22..26].try_into().unwrap());
        if size == 0 || size > 4096 {
            return Err("top picture: implausible size".into());
        }
        let zl = u64::from_le_bytes(body[26..34].try_into().unwrap()) as usize;
        if body.len() != 34 + zl {
            return Err("top picture: wrong length".into());
        }
        let want = 4 * (size as usize) * (size as usize);
        let mut rgba = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&body[34..], want).map_err(|e| format!("top picture: {e:?}"))?;
        if rgba.len() != want {
            return Err("top picture: wrong size".into());
        }
        let row = 4 * size as usize;
        for r in rgba.chunks_exact_mut(row) {
            for x in 4..row {
                r[x] = r[x].wrapping_add(r[x - 4]);
            }
        }
        Ok(TopPicture { cell, size, rgba })
    }

    /// A written picture's checksum (the file's trailer): what it is named and listed by.
    pub fn checksum(bytes: &[u8]) -> u64 {
        u64::from_le_bytes(bytes[bytes.len() - 8..].try_into().unwrap())
    }

    /// A picture's path under the format generation's folder:
    /// `<level>/<token>.<checksum>.top.m7p`.
    pub fn path(cell: Cell, sum: u64) -> String {
        format!("{}/{}.{sum:016x}.top.m7p", cell.level, cell.token())
    }

    /// The picture of a cell from its descendants' of one level: each made smaller (the
    /// mean of its pixels, see-through ones not counted) and put in its place. `size`
    /// must be a multiple of the cells along the parent's side.
    pub fn mosaic<'a>(parent: Cell, children: impl IntoIterator<Item = &'a TopPicture>, size: u32) -> TopPicture {
        let mut rgba = vec![0u8; 4 * (size * size) as usize];
        for c in children {
            assert!(parent.contains(c.cell) && c.cell.level > parent.level, "{} is not in {parent}", c.cell);
            let levels = c.cell.level - parent.level;
            let n = 1u32 << levels;
            assert!(size % n == 0 && c.size % (size / n) == 0, "sizes do not divide");
            let (side, k) = (size / n, (c.size / (size / n)) as usize);
            let (di, dj) = (c.cell.i - (parent.i << levels), c.cell.j - (parent.j << levels));
            for y in 0..side as usize {
                for x in 0..side as usize {
                    let (mut sum, mut seen) = ([0u32; 3], 0u32);
                    for yy in 0..k {
                        for xx in 0..k {
                            let p = 4 * ((y * k + yy) * c.size as usize + x * k + xx);
                            if c.rgba[p + 3] > 0 {
                                seen += 1;
                                for ch in 0..3 {
                                    sum[ch] += c.rgba[p + ch] as u32;
                                }
                            }
                        }
                    }
                    if seen > 0 {
                        let o = 4 * ((dj * side) as usize + y) * size as usize + 4 * ((di * side) as usize + x);
                        for ch in 0..3 {
                            rgba[o + ch] = ((sum[ch] + seen / 2) / seen) as u8;
                        }
                        rgba[o + 3] = ((255 * seen + (k * k) as u32 / 2) / (k * k) as u32) as u8;
                    }
                }
            }
        }
        TopPicture { cell: parent, size, rgba }
    }
}

/// The pictures of the cells in a directory's cell (level 5): each with its checksum.
#[derive(Clone, Debug, PartialEq)]
pub struct TopList {
    /// The directory's cell.
    pub cell: Cell,
    /// The pictured cells (finer than the directory's, in it), sorted, and their pictures'
    /// checksums.
    pub pictures: Vec<(Cell, u64)>,
}

impl TopList {
    /// `LIST_MAGIC`, version, the directory's cell, the count, then per picture its cell's
    /// level and position and its checksum; FNV-1a 64 of all before it.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = LIST_MAGIC.to_vec();
        b.extend_from_slice(&VERSION.to_le_bytes());
        b.push(self.cell.face);
        b.push(self.cell.level);
        b.extend_from_slice(&self.cell.i.to_le_bytes());
        b.extend_from_slice(&self.cell.j.to_le_bytes());
        b.extend_from_slice(&(self.pictures.len() as u32).to_le_bytes());
        for (c, sum) in &self.pictures {
            assert!(self.cell.contains(*c), "{c} is not in {}", self.cell);
            b.push(c.level);
            b.extend_from_slice(&c.i.to_le_bytes());
            b.extend_from_slice(&c.j.to_le_bytes());
            b.extend_from_slice(&sum.to_le_bytes());
        }
        let h = fnv1a(&b);
        b.extend_from_slice(&h.to_le_bytes());
        b
    }

    pub fn from_bytes(b: &[u8]) -> Result<TopList, String> {
        if b.len() < 8 + 4 + 10 + 4 + 8 || &b[..8] != LIST_MAGIC {
            return Err("not a 7m list of top pictures".into());
        }
        let (body, tail) = b.split_at(b.len() - 8);
        if fnv1a(body) != u64::from_le_bytes(tail.try_into().unwrap()) {
            return Err("list of top pictures: checksum mismatch (damaged or truncated)".into());
        }
        let v = u32::from_le_bytes(body[8..12].try_into().unwrap());
        if v != VERSION {
            return Err(format!("list of top pictures: version {v}, this build reads {VERSION}"));
        }
        let u32_at = |at: usize| u32::from_le_bytes(body[at..at + 4].try_into().unwrap());
        let cell = Cell { face: body[12], level: body[13], i: u32_at(14), j: u32_at(18) };
        let n = u32_at(22) as usize;
        if body.len() != 26 + 17 * n {
            return Err("list of top pictures: wrong length".into());
        }
        let mut pictures = Vec::with_capacity(n);
        for k in 0..n {
            let at = 26 + 17 * k;
            let c = Cell { face: cell.face, level: body[at], i: u32_at(at + 1), j: u32_at(at + 5) };
            if c.level <= cell.level || c.level > crate::s2cell::MAX_LEVEL || !cell.contains(c) {
                return Err("list of top pictures: a cell outside its directory".into());
            }
            pictures.push((c, u64::from_le_bytes(body[at + 9..at + 17].try_into().unwrap())));
        }
        Ok(TopList { cell, pictures })
    }

    /// A directory's list's path under the format generation's folder:
    /// `<level>/<token>.top.m7l`.
    pub fn path(cell: Cell) -> String {
        format!("{}/{}.top.m7l", cell.level, cell.token())
    }
}

/// A cell being drawn from above.
pub struct Canvas {
    cell: Cell,
    frame: S2Frame,
    size: u32,
    /// Samples along the side.
    n: usize,
    /// (s, t) of the cell's corner and the samples a unit of s or t.
    s0: f64,
    t0: f64,
    scale: f64,
    /// Per sample: the height of what is drawn (-inf: nothing) and its colour.
    top: Vec<f32>,
    colour: Vec<[u8; 3]>,
    /// Triangles drawn (at least one sample).
    pub drawn: usize,
}

impl Canvas {
    pub fn new(cell: Cell, frame: S2Frame, size: u32) -> Canvas {
        let n = (size * SAMPLES) as usize;
        let b = cell.st_bounds();
        Canvas { cell, frame, size, n, s0: b[0], t0: b[2], scale: n as f64 / (b[1] - b[0]), top: vec![f32::NEG_INFINITY; n * n], colour: vec![[0; 3]; n * n], drawn: 0 }
    }

    /// A place of the frame in samples from the cell's corner, if on the cell's face.
    #[inline]
    fn sample_of(&self, x: f64, z: f64) -> Option<[f32; 2]> {
        let (face, s, t) = self.frame.st(x, z);
        (face == self.cell.face).then(|| [((s - self.s0) * self.scale) as f32, ((t - self.t0) * self.scale) as f32])
    }

    /// The cell's box in the frame, grown by `m` metres: [x0, x1, z0, z1].
    fn reach(&self, m: f64) -> [f64; 4] {
        let b = self.frame.bbox(self.cell);
        [b[0] - m, b[1] + m, b[2] - m, b[3] + m]
    }

    /// Draw the triangles of an object's parts that `keep` says (by draw group).
    pub fn draw(&mut self, o: &MeshObject, keep: impl Fn(u8) -> bool) {
        let reach = self.reach(2.0);
        for p in o.parts.iter().filter(|p| keep(p.group)) {
            self.draw_part(o.reference, p, &reach);
        }
    }

    fn draw_part(&mut self, reference: [f64; 3], p: &Part, reach: &[f64; 4]) {
        let n = self.n as f32;
        for (t, tri) in p.pos.chunks_exact(3).enumerate() {
            // In the frame; outside the cell's box: not this cell's.
            let w = [0, 1, 2].map(|k| [reference[0] + tri[k][0] as f64, reference[1] + tri[k][1] as f64, reference[2] + tri[k][2] as f64]);
            if w.iter().all(|v| v[0] < reach[0]) || w.iter().all(|v| v[0] > reach[1]) || w.iter().all(|v| v[2] < reach[2]) || w.iter().all(|v| v[2] > reach[3]) {
                continue;
            }
            let (Some(a), Some(b), Some(c)) = (self.sample_of(w[0][0], w[0][2]), self.sample_of(w[1][0], w[1][2]), self.sample_of(w[2][0], w[2][2])) else {
                continue;
            };
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area.abs() < 1e-6 {
                continue; // (seen edge on: a wall, a skirt)
            }
            let (x0, x1) = (a[0].min(b[0]).min(c[0]).max(0.0), a[0].max(b[0]).max(c[0]).min(n));
            let (y0, y1) = (a[1].min(b[1]).min(c[1]).max(0.0), a[1].max(b[1]).max(c[1]).min(n));
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            // The slope's light: the face's normal, turned upwards if it faces down.
            let nq = p.nor[t];
            let mut nrm = [nq[0] as f32 / 32767.0, nq[1] as f32 / 32767.0, nq[2] as f32 / 32767.0];
            if nrm[1] < 0.0 {
                nrm = [-nrm[0], -nrm[1], -nrm[2]];
            }
            let lit = (nrm[0] * LIGHT[0] + nrm[1] * LIGHT[1] + nrm[2] * LIGHT[2]).max(0.0) / LIGHT[1];
            let shade = AMBIENT + SUN * lit;
            let col = [0, 1, 2].map(|k| p.col[3 * t + k]);
            let ys = [w[0][1] as f32, w[1][1] as f32, w[2][1] as f32];
            let inv = 1.0 / area;
            let mut any = false;
            // Samples whose middles are in the triangle.
            let last = self.n as isize - 1;
            let (px0, px1) = ((x0 - 0.5).ceil().max(0.0) as isize, ((x1 - 0.5).floor() as isize).min(last));
            let (py0, py1) = ((y0 - 0.5).ceil().max(0.0) as isize, ((y1 - 0.5).floor() as isize).min(last));
            for py in py0..=py1 {
                let sy = py as f32 + 0.5;
                for px in px0..=px1 {
                    let sx = px as f32 + 0.5;
                    let wa = ((b[0] - sx) * (c[1] - sy) - (b[1] - sy) * (c[0] - sx)) * inv;
                    let wb = ((c[0] - sx) * (a[1] - sy) - (c[1] - sy) * (a[0] - sx)) * inv;
                    let wc = 1.0 - wa - wb;
                    if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                        continue;
                    }
                    let y = wa * ys[0] + wb * ys[1] + wc * ys[2];
                    let at = py as usize * self.n + px as usize;
                    if y <= self.top[at] {
                        continue;
                    }
                    self.top[at] = y;
                    self.colour[at] = [0, 1, 2].map(|ch| ((wa * col[0][ch] as f32 + wb * col[1][ch] as f32 + wc * col[2][ch] as f32) * shade).clamp(0.0, 255.0) as u8);
                    any = true;
                }
            }
            if any {
                self.drawn += 1;
            }
        }
    }

    /// The picture: each pixel the mean of its samples with something drawn, as opaque as
    /// their share.
    pub fn finish(self) -> TopPicture {
        let (k, size) = (SAMPLES as usize, self.size as usize);
        let mut rgba = vec![0u8; 4 * size * size];
        for y in 0..size {
            for x in 0..size {
                let (mut sum, mut seen) = ([0u32; 3], 0u32);
                for yy in 0..k {
                    for xx in 0..k {
                        let at = (y * k + yy) * self.n + x * k + xx;
                        if self.top[at] > f32::NEG_INFINITY {
                            seen += 1;
                            for ch in 0..3 {
                                sum[ch] += self.colour[at][ch] as u32;
                            }
                        }
                    }
                }
                if seen > 0 {
                    let o = 4 * (y * size + x);
                    for ch in 0..3 {
                        rgba[o + ch] = ((sum[ch] + seen / 2) / seen) as u8;
                    }
                    rgba[o + 3] = ((255 * seen + (k * k) as u32 / 2) / (k * k) as u32) as u8;
                }
            }
        }
        TopPicture { cell: self.cell, size: self.size, rgba }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::Tangent;
    use crate::meshfile::{quantise_normal, Kind};

    fn busa() -> (S2Frame, Cell) {
        let f = S2Frame::of(&Tangent::new(45.885, 10.842));
        (f, f.cell(0.0, 0.0, 13))
    }

    /// An object with these triangles (frame metres, height second), each of one colour
    /// and normal.
    fn object(cell: Cell, tris: &[([[f64; 3]; 3], [u8; 3], [f32; 3])]) -> MeshObject {
        let reference = [1000.0, 0.0, -2000.0];
        let mut part = Part { group: 0, ..Default::default() };
        for (t, col, nor) in tris {
            for v in t {
                part.pos.push([(v[0] - reference[0]) as f32, v[1] as f32, (v[2] - reference[2]) as f32]);
                part.col.push([col[0], col[1], col[2], 255]);
            }
            part.nor.push(quantise_normal(*nor));
        }
        MeshObject { cell, kind: Kind::ChunkLow, reference, parts: vec![part], grids: Vec::new(), calls: Vec::new(), kids: Vec::new() }
    }

    /// Two triangles over a box of the frame.
    fn quad(b: [f64; 4], y: f64, col: [u8; 3], nor: [f32; 3]) -> [([[f64; 3]; 3], [u8; 3], [f32; 3]); 2] {
        let k = [[b[0], y, b[2]], [b[1], y, b[2]], [b[1], y, b[3]], [b[0], y, b[3]]];
        [([k[0], k[1], k[2]], col, nor), ([k[0], k[2], k[3]], col, nor)]
    }

    fn pixel(p: &TopPicture, f: &S2Frame, x: f64, z: f64) -> [u8; 4] {
        let b = p.cell.st_bounds();
        let (_, s, t) = f.st(x, z);
        let (i, j) = (((s - b[0]) / (b[1] - b[0]) * p.size as f64) as usize, ((t - b[2]) / (b[3] - b[2]) * p.size as f64) as usize);
        let o = 4 * (j * p.size as usize + i);
        [p.rgba[o], p.rgba[o + 1], p.rgba[o + 2], p.rgba[o + 3]]
    }

    #[test]
    fn the_highest_thing_is_seen_and_level_ground_keeps_its_colour() {
        let (f, cell) = busa();
        let bb = f.bbox(cell);
        let up = [0.0, 1.0, 0.0];
        // Ground over the whole cell's box, a roof over a 100 m square in its middle, and
        // something under the ground there.
        let mid = [(bb[0] + bb[1]) / 2.0, (bb[2] + bb[3]) / 2.0];
        let sq = [mid[0] - 50.0, mid[0] + 50.0, mid[1] - 50.0, mid[1] + 50.0];
        let mut tris = quad(bb, 70.0, [100, 150, 50], up).to_vec();
        tris.extend(quad(sq, 60.0, [255, 0, 255], up));
        tris.extend(quad(sq, 80.0, [200, 60, 40], up));
        let mut c = Canvas::new(cell, f, 128);
        c.draw(&object(cell, &tris), |_| true);
        assert_eq!(c.drawn, 4, "the square under the ground is not seen");
        let p = c.finish();
        assert_eq!(p.cover(), 1.0);
        assert_eq!(pixel(&p, &f, mid[0], mid[1]), [200, 60, 40, 255]);
        assert_eq!(pixel(&p, &f, mid[0] + 200.0, mid[1]), [100, 150, 50, 255]);
        // The roof is 100 m of a cell of about a kilometre: its share of the pixels.
        let roof = p.rgba.chunks_exact(4).filter(|q| q[0] == 200).count() as f64 / (128.0 * 128.0);
        let k = f.corners(cell);
        let cell_area = 0.5 * ((k[2][0] - k[0][0]) * (k[3][1] - k[1][1]) - (k[3][0] - k[1][0]) * (k[2][1] - k[0][1])).abs();
        assert!((roof - 10_000.0 / cell_area).abs() < 0.002, "{roof} of the pixels, {} of the cell", 10_000.0 / cell_area);
    }

    #[test]
    fn slopes_are_lit_from_the_north_west() {
        let (f, cell) = busa();
        let bb = f.bbox(cell);
        let mid = [(bb[0] + bb[1]) / 2.0, (bb[2] + bb[3]) / 2.0];
        let grey = [120, 120, 120];
        // Three squares: one sloping down to the north-west (facing the light), one level,
        // one sloping down to the south-east. (x east, z south: a normal leaning to -x, -z
        // faces north-west.)
        let lean = 0.5f32;
        let l = (1.0 + 2.0 * lean * lean).sqrt();
        let mut tris = Vec::new();
        for (dx, nor) in [(-300.0, [-lean / l, 1.0 / l, -lean / l]), (0.0, [0.0, 1.0, 0.0]), (300.0, [lean / l, 1.0 / l, lean / l])] {
            tris.extend(quad([mid[0] + dx - 50.0, mid[0] + dx + 50.0, mid[1] - 50.0, mid[1] + 50.0], 70.0, grey, nor));
        }
        let mut c = Canvas::new(cell, f, 128);
        c.draw(&object(cell, &tris), |_| true);
        let p = c.finish();
        let (lit, level, dark) = (pixel(&p, &f, mid[0] - 300.0, mid[1])[0], pixel(&p, &f, mid[0], mid[1])[0], pixel(&p, &f, mid[0] + 300.0, mid[1])[0]);
        assert_eq!(level, 120);
        assert!(lit > 130 && dark < 110 && dark >= (120.0 * AMBIENT) as u8, "{lit} {level} {dark}");
        // Outside the squares nothing is drawn; a group not kept is not drawn at all.
        assert_eq!(pixel(&p, &f, mid[0], mid[1] + 300.0)[3], 0);
        let mut c = Canvas::new(cell, f, 64);
        c.draw(&object(cell, &tris), |g| g != 0);
        assert!(c.finish().is_empty());
    }

    #[test]
    fn the_file_comes_back_and_a_parent_is_its_children_side_by_side() {
        let (f, cell) = busa();
        let bb = f.bbox(cell);
        let mut c = Canvas::new(cell, f, 64);
        c.draw(&object(cell, &quad([bb[0], (bb[0] + bb[1]) / 2.0, bb[2], bb[3]], 70.0, [10, 200, 30], [0.0, 1.0, 0.0])), |_| true);
        let p = c.finish();
        assert!(p.cover() > 0.3 && p.cover() < 0.7);
        let bytes = p.to_bytes();
        assert_eq!(TopPicture::from_bytes(&bytes).unwrap(), p);
        let mut bad = bytes.clone();
        bad[40] ^= 1;
        assert!(TopPicture::from_bytes(&bad).is_err());
        assert!(TopPicture::from_bytes(&bytes[..bytes.len() - 2]).is_err());
        assert_eq!(TopPicture::checksum(&bytes), fnv1a(&bytes[..bytes.len() - 8]));
        assert_eq!(TopPicture::path(cell, 0xabc), format!("13/{}.0000000000000abc.top.m7p", cell.token()));
        // The list of a directory's pictures comes back too, and says so when it is
        // damaged or names a cell that is not the directory's.
        let dir = cell.parent(5);
        let list = TopList { cell: dir, pictures: vec![(cell.parent(9), 7), (cell.parent(11), 8), (cell, TopPicture::checksum(&bytes))] };
        let lb = list.to_bytes();
        assert_eq!(TopList::from_bytes(&lb).unwrap(), list);
        assert_eq!(TopList::path(dir), format!("5/{}.top.m7l", dir.token()));
        let mut bad = lb.clone();
        bad[30] ^= 1;
        assert!(TopList::from_bytes(&bad).is_err());
        assert!(TopList::from_bytes(&lb[..lb.len() - 1]).is_err());
        assert!(TopList::from_bytes(&bytes).is_err());
        // Its mid cell's picture: this tile in its sixteenth, a quarter the size, the same
        // colour; the rest see-through.
        let mid = cell.parent(11);
        let m = TopPicture::mosaic(mid, [&p], 64);
        assert_eq!((m.cell, m.size), (mid, 64));
        assert!((m.cover() - p.cover() / 16.0).abs() < 0.01, "{} against {}", m.cover(), p.cover() / 16.0);
        let (di, dj) = (cell.i - (mid.i << 2), cell.j - (mid.j << 2));
        let seen: Vec<(usize, usize)> = (0..64 * 64).filter(|k| m.rgba[4 * k + 3] > 0).map(|k| (k % 64, k / 64)).collect();
        assert!(seen.iter().all(|&(x, y)| x as u32 / 16 == di && y as u32 / 16 == dj));
        let o = 4 * (seen[seen.len() / 2].1 * 64 + seen[seen.len() / 2].0);
        assert_eq!(&m.rgba[o..o + 3], &[10, 200, 30]);
    }
}
