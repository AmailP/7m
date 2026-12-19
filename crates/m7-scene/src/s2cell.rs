//! S2 cells (s2geometry.io): the tiling of the world scene.
//!
//! The unit sphere is projected onto the six faces of a cube; each face is split into four
//! cells, each of those into four, thirty times. A cell is `(face, level, i, j)`, with `i`
//! and `j` in `0 .. 2^level` along the face's two axes; its number (`S2CellId`) orders the
//! cells along a Hilbert curve, and its token is that number in hexadecimal without the
//! trailing zeros. Everything here is S2 as published (the quadratic projection, the face
//! axes, the numbering), checked against Google's library in the tests
//! (`tests/data/s2_reference.txt`, made by `tools/s2-reference/main.go`).
//!
//! A place's latitude and longitude are taken as the sphere's, as S2's users do (the
//! data is ETRS89, within a metre of WGS84).
//!
//! Only `+ - * /` and `sqrt` are used from a point to its cell, so every machine and the
//! browser give the same cell for the same point. [`xyz_of_latlon`] uses `sin` and `cos`:
//! the baker and the start-up only.

/// The finest level: leaf cells, about a centimetre.
pub const MAX_LEVEL: u8 = 30;
/// Leaf cells along a face's edge.
pub const MAX_SIZE: u32 = 1 << 30;

/// Hilbert curve: orientation bits.
const SWAP: u8 = 1;
const INVERT: u8 = 2;
/// For each orientation, the position (0..4) along the curve of child (i, j), indexed by
/// `i << 1 | j`.
const IJ_TO_POS: [[u8; 4]; 4] = [[0, 1, 3, 2], [0, 3, 1, 2], [2, 3, 1, 0], [2, 1, 3, 0]];
/// The inverse: for each orientation, `i << 1 | j` of the child at each position.
const POS_TO_IJ: [[u8; 4]; 4] = [[0, 1, 3, 2], [0, 2, 3, 1], [3, 2, 0, 1], [3, 1, 0, 2]];
/// How the orientation changes going into the child at each position.
const POS_TO_ORIENTATION: [u8; 4] = [SWAP, 0, 0, INVERT | SWAP];

/// The unit vector of a latitude and longitude [deg] (S2's `PointFromLatLng`).
pub fn xyz_of_latlon(lat: f64, lon: f64) -> [f64; 3] {
    let (phi, theta) = (lat.to_radians(), lon.to_radians());
    let c = phi.cos();
    [theta.cos() * c, theta.sin() * c, phi.sin()]
}

/// Latitude and longitude [deg] of a direction (any length).
pub fn latlon_of_xyz(p: [f64; 3]) -> [f64; 2] {
    [p[2].atan2(p[0].hypot(p[1])).to_degrees(), p[1].atan2(p[0]).to_degrees()]
}

/// The face a direction lies on (S2's `face`: the axis of the largest component, +3 when
/// it is negative; ties go as S2's do).
pub fn face_of(p: [f64; 3]) -> u8 {
    let a = [p[0].abs(), p[1].abs(), p[2].abs()];
    let axis = if a[0] > a[1] {
        if a[0] > a[2] { 0 } else { 2 }
    } else if a[1] > a[2] {
        1
    } else {
        2
    };
    if p[axis] < 0.0 { axis as u8 + 3 } else { axis as u8 }
}

/// (u, v) of a direction on a face it lies on (S2's `validFaceXYZToUV`).
#[inline]
pub fn face_uv(face: u8, p: [f64; 3]) -> [f64; 2] {
    let [x, y, z] = p;
    match face {
        0 => [y / x, z / x],
        1 => [-x / y, z / y],
        2 => [-x / z, -y / z],
        3 => [z / x, y / x],
        4 => [z / y, -x / y],
        _ => [-y / z, -x / z],
    }
}

/// A direction (not unit length) of (u, v) on a face (S2's `faceUVToXYZ`).
pub fn uv_xyz(face: u8, u: f64, v: f64) -> [f64; 3] {
    match face {
        0 => [1.0, u, v],
        1 => [-u, 1.0, v],
        2 => [-u, -v, 1.0],
        3 => [-1.0, -v, -u],
        4 => [v, -1.0, -u],
        _ => [v, u, -1.0],
    }
}

/// The quadratic projection, u in [-1, 1] to s in [0, 1].
#[inline]
pub fn uv_to_st(u: f64) -> f64 {
    if u >= 0.0 {
        0.5 * (1.0 + 3.0 * u).sqrt()
    } else {
        1.0 - 0.5 * (1.0 - 3.0 * u).sqrt()
    }
}

/// Its inverse.
#[inline]
pub fn st_to_uv(s: f64) -> f64 {
    if s >= 0.5 {
        (1.0 / 3.0) * (4.0 * s * s - 1.0)
    } else {
        (1.0 / 3.0) * (1.0 - 4.0 * (1.0 - s) * (1.0 - s))
    }
}

/// The leaf index of s (S2's `stToIJ`).
#[inline]
pub fn st_to_ij(s: f64) -> u32 {
    let v = (MAX_SIZE as f64 * s).floor();
    v.clamp(0.0, (MAX_SIZE - 1) as f64) as u32
}

/// (face, s, t) of a direction (any length).
#[inline]
pub fn face_st(p: [f64; 3]) -> (u8, f64, f64) {
    let f = face_of(p);
    let [u, v] = face_uv(f, p);
    (f, uv_to_st(u), uv_to_st(v))
}

/// An S2 cell: face 0..6, level 0..=30, and its position `i`, `j` in `0 .. 2^level`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Cell {
    pub face: u8,
    pub level: u8,
    pub i: u32,
    pub j: u32,
}

impl Cell {
    /// The cell of `level` holding direction `p` (any length).
    pub fn of_xyz(p: [f64; 3], level: u8) -> Cell {
        let (face, s, t) = face_st(p);
        Cell::leaf(face, st_to_ij(s), st_to_ij(t)).parent(level)
    }

    /// The cell of `level` holding a latitude and longitude [deg] (uses `sin`, `cos`).
    pub fn of_latlon(lat: f64, lon: f64, level: u8) -> Cell {
        Cell::of_xyz(xyz_of_latlon(lat, lon), level)
    }

    /// The leaf cell (i, j) of a face.
    pub fn leaf(face: u8, i: u32, j: u32) -> Cell {
        Cell { face, level: MAX_LEVEL, i, j }
    }

    /// Cells along a face's edge at this cell's level.
    #[inline]
    pub fn size(self) -> u32 {
        1 << self.level
    }

    /// The cell's 64-bit number (S2's `S2CellId`): three face bits, two bits per level of
    /// the Hilbert position, a marker bit, zeros.
    pub fn id(self) -> u64 {
        let mut orientation = self.face & SWAP;
        let mut pos: u64 = 0;
        for k in (0..self.level as u32).rev() {
            let ij = (((self.i >> k) & 1) << 1 | ((self.j >> k) & 1)) as usize;
            let p = IJ_TO_POS[orientation as usize][ij];
            pos = pos << 2 | p as u64;
            orientation ^= POS_TO_ORIENTATION[p as usize];
        }
        let l = self.level as u32;
        (self.face as u64) << 61 | pos << (61 - 2 * l) | 1u64 << (60 - 2 * l)
    }

    /// The cell of a number; None if it is not a valid cell number.
    pub fn from_id(id: u64) -> Option<Cell> {
        let face = (id >> 61) as u8;
        let tz = id.trailing_zeros();
        if face > 5 || id == 0 || tz % 2 != 0 || tz > 60 {
            return None;
        }
        let level = (30 - tz / 2) as u8;
        let mut orientation = face & SWAP;
        let (mut i, mut j) = (0u32, 0u32);
        for k in (0..level as u32).rev() {
            let p = ((id >> (tz + 1 + 2 * k)) & 3) as usize;
            let ij = POS_TO_IJ[orientation as usize][p];
            i = i << 1 | (ij >> 1) as u32;
            j = j << 1 | (ij & 1) as u32;
            orientation ^= POS_TO_ORIENTATION[p];
        }
        Some(Cell { face, level, i, j })
    }

    /// The number in hexadecimal without trailing zeros (S2's `ToToken`).
    pub fn token(self) -> String {
        let s = format!("{:016x}", self.id());
        s.trim_end_matches('0').to_string()
    }

    /// The cell of a token; None if it is not one.
    pub fn from_token(t: &str) -> Option<Cell> {
        if t.is_empty() || t.len() > 16 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let id = u64::from_str_radix(t, 16).ok()? << (4 * (16 - t.len()));
        Cell::from_id(id)
    }

    /// The cell of a coarser `level` holding this one (itself at its own level or finer).
    pub fn parent(self, level: u8) -> Cell {
        if level >= self.level {
            return self;
        }
        let d = self.level - level;
        Cell { face: self.face, level, i: self.i >> d, j: self.j >> d }
    }

    /// The descendant `levels` levels down at offset (di, dj) in `0 .. 2^levels`.
    pub fn child(self, di: u32, dj: u32, levels: u8) -> Cell {
        debug_assert!(di < 1 << levels && dj < 1 << levels);
        Cell { face: self.face, level: self.level + levels, i: self.i << levels | di, j: self.j << levels | dj }
    }

    /// All descendants `levels` down, row by row (`j`, then `i`).
    pub fn children(self, levels: u8) -> impl Iterator<Item = Cell> {
        let n = 1u32 << levels;
        (0..n).flat_map(move |dj| (0..n).map(move |di| self.child(di, dj, levels)))
    }

    /// Whether `other` is this cell or lies inside it.
    pub fn contains(self, other: Cell) -> bool {
        other.face == self.face && other.level >= self.level && other.parent(self.level) == self
    }

    /// The eight cells around it on the same face, in the order (-1, -1), (0, -1),
    /// (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1) of (di, dj); None beyond the
    /// face's edge (crossing to another face is not handled).
    pub fn neighbours(self) -> [Option<Cell>; 8] {
        let n = self.size() as i64;
        let mut out = [None; 8];
        let mut k = 0;
        for dj in -1i64..=1 {
            for di in -1i64..=1 {
                if di == 0 && dj == 0 {
                    continue;
                }
                let (i, j) = (self.i as i64 + di, self.j as i64 + dj);
                if (0..n).contains(&i) && (0..n).contains(&j) {
                    out[k] = Some(Cell { face: self.face, level: self.level, i: i as u32, j: j as u32 });
                }
                k += 1;
            }
        }
        out
    }

    /// Its (s, t) bounds: [s0, s1, t0, t1] (exact).
    pub fn st_bounds(self) -> [f64; 4] {
        let k = 1.0 / self.size() as f64;
        [self.i as f64 * k, (self.i + 1) as f64 * k, self.j as f64 * k, (self.j + 1) as f64 * k]
    }

    /// Its four corners as directions (not unit length), in the order (s0, t0), (s1, t0),
    /// (s1, t1), (s0, t1).
    pub fn corners_xyz(self) -> [[f64; 3]; 4] {
        let b = self.st_bounds();
        [(b[0], b[2]), (b[1], b[2]), (b[1], b[3]), (b[0], b[3])].map(|(s, t)| uv_xyz(self.face, st_to_uv(s), st_to_uv(t)))
    }
}

impl std::fmt::Display for Cell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{} ({}, {}) {}", self.face, self.level, self.i, self.j, self.token())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One line per point: latitude, longitude, the unit vector's bits as Google's library
    /// computed it, then `level:token` at nine levels.
    struct Ref {
        lat: f64,
        lon: f64,
        p: [f64; 3],
        cells: Vec<(u8, String)>,
    }

    fn reference() -> Vec<Ref> {
        include_str!("../tests/data/s2_reference.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .map(|l| {
                let w: Vec<&str> = l.split_whitespace().collect();
                let bits = |s: &str| f64::from_bits(u64::from_str_radix(s, 16).unwrap());
                Ref {
                    lat: w[0].parse().unwrap(),
                    lon: w[1].parse().unwrap(),
                    p: [bits(w[2]), bits(w[3]), bits(w[4])],
                    cells: w[5..]
                        .iter()
                        .map(|c| {
                            let (l, t) = c.split_once(':').unwrap();
                            (l.parse().unwrap(), t.to_string())
                        })
                        .collect(),
                }
            })
            .collect()
    }

    #[test]
    fn cells_and_tokens_are_googles() {
        let refs = reference();
        assert_eq!(refs.len(), 200);
        let mut leaf_differs = 0;
        for r in &refs {
            // From Google's own unit vector: every level, to the leaf.
            for (level, token) in &r.cells {
                let c = Cell::of_xyz(r.p, *level);
                assert_eq!(&c.token(), token, "({}, {}) level {level}", r.lat, r.lon);
                assert_eq!(Cell::from_token(token), Some(c));
                assert_eq!(Cell::from_id(c.id()), Some(c));
            }
            // From latitude and longitude: our sin and cos may differ from Go's in the last
            // bit, which moves a point by under a nanometre: the same cell at level 22,
            // unless the point lies on a cell's boundary within that (the cube's corners
            // among the points: there the face itself may tip).
            let p = xyz_of_latlon(r.lat, r.lon);
            if p != r.p {
                leaf_differs += 1;
            }
            let (_, s, t) = face_st(p);
            for (level, token) in r.cells.iter().filter(|c| c.0 <= 22) {
                let n = (1u64 << level) as f64;
                let edge = [s * n, t * n].iter().map(|v| (v - v.round()).abs()).fold(f64::INFINITY, f64::min) / n;
                if edge > 1e-12 {
                    assert_eq!(&Cell::of_latlon(r.lat, r.lon, *level).token(), token, "({}, {}) level {level}", r.lat, r.lon);
                }
            }
        }
        eprintln!("unit vectors differing from Go's in some bit: {leaf_differs} of {}", refs.len());
    }

    #[test]
    fn the_busa_and_the_face_edge() {
        // The plan's figures: the Busa's tile, middle and coarse cells on face 2; the face
        // edge 156 km south of Riva (face 2 north of it, face 0 south).
        let c = Cell::of_latlon(45.885, 10.842, 13);
        assert_eq!((c.face, c.i, c.j), (2, 147, 3097));
        assert_eq!((c.parent(9).i, c.parent(9).j), (9, 193));
        assert_eq!((c.parent(5).i, c.parent(5).j), (0, 12));
        assert_eq!(Cell::of_latlon(44.4843, 10.842, 13).face, 2);
        assert_eq!(Cell::of_latlon(44.4837, 10.842, 13).face, 0);
    }

    #[test]
    fn hierarchy() {
        let c = Cell::of_latlon(45.885, 10.842, 13);
        let kids: Vec<Cell> = c.children(2).collect();
        assert_eq!(kids.len(), 16);
        for k in &kids {
            assert_eq!(k.level, 15);
            assert_eq!(k.parent(13), c);
            assert!(c.contains(*k) && !k.contains(c));
        }
        // Four children fill the parent: their (s, t) bounds tile it exactly.
        let b = c.st_bounds();
        let area: f64 = c.children(1).map(|k| {
            let q = k.st_bounds();
            (q[1] - q[0]) * (q[3] - q[2])
        }).sum();
        assert_eq!(area, (b[1] - b[0]) * (b[3] - b[2]));
        // Numbers: a parent's lies between its children's (Hilbert order).
        let ids: Vec<u64> = c.children(1).map(|k| k.id()).collect();
        assert!(ids.iter().all(|&i| i > c.id() - (1u64 << (60 - 26)) && i < c.id() + (1u64 << (60 - 26))));
        // Every face cell and level 0 / 30 round-trip.
        for f in 0..6 {
            let fc = Cell { face: f, level: 0, i: 0, j: 0 };
            assert_eq!(Cell::from_id(fc.id()), Some(fc));
            assert_eq!(fc.token(), format!("{:x}", 2 * f + 1));
            let leaf = Cell::leaf(f, MAX_SIZE - 1, 12345);
            assert_eq!(Cell::from_id(leaf.id()), Some(leaf));
        }
        assert_eq!(Cell::from_id(0), None);
        assert_eq!(Cell::from_id(6u64 << 61 | 1 << 60), None);
        assert_eq!(Cell::from_id(1 << 59), None);
        assert_eq!(Cell::from_token("zz"), None);
    }

    #[test]
    fn neighbours_on_a_face() {
        let c = Cell { face: 2, level: 13, i: 147, j: 3097 };
        let n = c.neighbours();
        assert_eq!(n[0], Some(Cell { face: 2, level: 13, i: 146, j: 3096 }));
        assert_eq!(n[7], Some(Cell { face: 2, level: 13, i: 148, j: 3098 }));
        let corner = Cell { face: 2, level: 13, i: 0, j: 0 };
        assert_eq!(corner.neighbours().iter().filter(|x| x.is_some()).count(), 3);
    }

    #[test]
    fn projection_round_trips() {
        for k in 0..=1000 {
            let s = k as f64 / 1000.0;
            assert!((uv_to_st(st_to_uv(s)) - s).abs() < 1e-15, "{s}");
        }
        // A corner of a cell lies on the boundary of exactly the cells that share it.
        let c = Cell { face: 2, level: 13, i: 147, j: 3097 };
        let p = c.corners_xyz()[0];
        let (f, s, t) = face_st(p);
        assert_eq!(f, 2);
        assert!((s - c.st_bounds()[0]).abs() < 1e-15 && (t - c.st_bounds()[2]).abs() < 1e-15);
    }
}
