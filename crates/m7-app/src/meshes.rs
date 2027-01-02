//! Flat-shaded mesh building from code (no asset files).

use bevy::asset::RenderAssetUsages;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;

thread_local! {
    static ORIGIN: std::cell::Cell<[f64; 2]> = const { std::cell::Cell::new([0.0, 0.0]) };
}

/// Where the meshes built on this thread are measured from (world x, z): (0, 0), the
/// world's origin, except inside [`with_origin`]. A builder casts a world point to f32 as
/// `p - origin()` (`road_view::v3`, `to_f32`) and reads one back as `p + origin()`
/// (`wx`, `wz`), so its f32 numbers stay small however far the place is from the frame's
/// centre: a scene brick's pictures are built from the brick's corner, up to 200 km from
/// the level-5 cell's centre (`world_bake::build_origin`).
pub fn origin() -> [f64; 2] {
    ORIGIN.with(|o| o.get())
}

/// Puts the origin before back when dropped (also when a panic is caught on the thread).
pub(crate) struct OriginBack([f64; 2]);

impl Drop for OriginBack {
    fn drop(&mut self) {
        ORIGIN.with(|c| c.set(self.0));
    }
}

/// The meshes built on this thread from here on are measured from `o` (a whole number of
/// metres, so the corner of a chunk is exact either way), until what this returns is
/// dropped.
#[must_use]
pub(crate) fn origin_from(o: [f64; 2]) -> OriginBack {
    OriginBack(ORIGIN.with(|c| c.replace(o)))
}

/// Run `f` with the meshes built on this thread measured from `o` ([`origin_from`]).
pub fn with_origin<R>(o: [f64; 2], f: impl FnOnce() -> R) -> R {
    let _back = origin_from(o);
    f()
}

/// World (x, z) as the f32 numbers of a mesh built on this thread ([`origin`]).
#[inline]
pub fn to_f32(x: f64, z: f64) -> [f32; 2] {
    let o = origin();
    [(x - o[0]) as f32, (z - o[1]) as f32]
}

/// A mesh's f32 x built on this thread, back in the world's f64 ([`origin`]).
#[inline]
pub fn wx(x: f32) -> f64 {
    // (from the world's origin, the number itself: -0 stays -0)
    match origin()[0] {
        0.0 => x as f64,
        o => x as f64 + o,
    }
}

/// A mesh's f32 z built on this thread, back in the world's f64 ([`origin`]).
#[inline]
pub fn wz(z: f32) -> f64 {
    // (from the world's origin, the number itself: -0 stays -0)
    match origin()[1] {
        0.0 => z as f64,
        o => z as f64 + o,
    }
}

/// Accumulates flat-shaded triangles (one normal per face, optional vertex colours).
#[derive(Default, Clone)]
pub struct MeshBuilder {
    pub pos: Vec<[f32; 3]>,
    pub nor: Vec<[f32; 3]>,
    pub col: Vec<[f32; 4]>,
    pub colour: [f32; 4],
    /// Texture coordinates, one per vertex, or none at all: only the setts' triangles
    /// carry them (`setts_view::place`).
    pub uv: Vec<[f32; 2]>,
    /// The triangles laid in setts met while building this mesh (`tri` in the colour
    /// `setts_view::LAID`): a mesh of their own, drawn with the setts' pattern
    /// (`road_view::LAYER_SETTS`, where `road_view::Tiles::into_layers` files them).
    pub setts: Option<Box<MeshBuilder>>,
    /// The vines' leaves met while building this mesh: a mesh of their own with a place on their picture for each corner
    /// (`leaves_view`), filed in `LAYER_LEAVES`.
    pub leaves: Option<Box<MeshBuilder>>,
}

/// A triangle whose doubled area, squared, is under this is left out [m⁴]: a twentieth of a square millimetre, and no way it faces.
pub(crate) const SLIVER: f32 = 1e-14;

impl MeshBuilder {
    pub fn new() -> Self {
        MeshBuilder {
            colour: [1.0; 4],
            ..Default::default()
        }
    }

    /// Takes over the triangles of `o` (placed setts with them).
    pub fn append(&mut self, o: MeshBuilder) {
        self.pos.extend(o.pos);
        self.nor.extend(o.nor);
        self.col.extend(o.col);
        self.uv.extend(o.uv);
    }

    /// Triangle; if `outside` is given the winding is flipped so the normal points away
    /// from it (robust for convex-ish pieces built by hand).
    pub fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, outside: Option<Vec3>) {
        let mut n = (b - a).cross(c - a);
        if n.length_squared() < SLIVER {
            return;
        }
        let (mut b, mut c) = (b, c);
        if let Some(o) = outside {
            let centre = (a + b + c) / 3.0;
            if n.dot(centre - o) < 0.0 {
                std::mem::swap(&mut b, &mut c);
                n = -n;
            }
        }
        let n = n.normalize();
        // (laid in setts, by its colour: into the setts' own mesh, placed on the paving
        // when the mesh is finished, `setts_view::place`)
        let (to, colour) = if self.colour == crate::setts_view::LAID {
            (&mut **self.setts.get_or_insert_with(|| Box::new(MeshBuilder::new())), crate::setts_view::PLAIN)
        } else {
            let colour = self.colour;
            (self, colour)
        };
        for p in [a, b, c] {
            to.pos.push(p.into());
            to.nor.push(n.into());
            to.col.push(colour);
        }
    }

    pub fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, outside: Option<Vec3>) {
        self.tri(a, b, c, outside);
        self.tri(a, c, d, outside);
    }

    /// Axis-aligned box with centre and half extents, optionally rotated.
    pub fn cuboid(&mut self, centre: Vec3, half: Vec3, rot: Quat) {
        let p =
            |x: f32, y: f32, z: f32| centre + rot * Vec3::new(x * half.x, y * half.y, z * half.z);
        let c = [
            p(-1., -1., -1.),
            p(1., -1., -1.),
            p(1., 1., -1.),
            p(-1., 1., -1.),
            p(-1., -1., 1.),
            p(1., -1., 1.),
            p(1., 1., 1.),
            p(-1., 1., 1.),
        ];
        for f in [
            [0, 1, 2, 3],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [3, 2, 6, 7],
            [0, 3, 7, 4],
            [1, 2, 6, 5],
        ] {
            self.quad(c[f[0]], c[f[1]], c[f[2]], c[f[3]], Some(centre));
        }
    }

    /// Square-section prism from `a` to `b` (no end caps), `h` = half size.
    pub fn prism(&mut self, a: Vec3, b: Vec3, h: f32) {
        let d = b - a;
        let len = d.length();
        if len < 1e-6 {
            return;
        }
        let dir = d / len;
        let helper = if dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let u = dir.cross(helper).normalize() * h;
        let v = dir.cross(u).normalize() * h;
        let corners = [u + v, -u + v, -u - v, u - v];
        let mid = (a + b) * 0.5;
        for k in 0..4 {
            let c0 = corners[k];
            let c1 = corners[(k + 1) % 4];
            let outside = mid;
            self.quad(a + c0, b + c0, b + c1, a + c1, Some(outside));
        }
    }

    /// Loft through rings of points (same count per ring); end caps fanned. Each ring is
    /// given as points in 3D; normals point away from the ring centre line.
    pub fn loft(&mut self, rings: &[Vec<Vec3>], cap_start: bool, cap_end: bool) {
        let centre = |r: &Vec<Vec3>| r.iter().copied().sum::<Vec3>() / r.len() as f32;
        for w in rings.windows(2) {
            let (r0, r1) = (&w[0], &w[1]);
            let c = (centre(r0) + centre(r1)) * 0.5;
            let n = r0.len();
            for i in 0..n {
                let j = (i + 1) % n;
                self.quad(r0[i], r1[i], r1[j], r0[j], Some(c));
            }
        }
        let caps = [
            (cap_start, 0usize, 1usize),
            (cap_end, rings.len() - 1, rings.len() - 2),
        ];
        for (on, idx, nb) in caps {
            if !on {
                continue;
            }
            let r = &rings[idx];
            let c = centre(r);
            // Outside reference: beyond the cap, away from the neighbouring ring.
            let away = c + (c - centre(&rings[nb]));
            let inside = c - (away - c);
            for i in 0..r.len() {
                let j = (i + 1) % r.len();
                self.tri(c, r[i], r[j], Some(inside));
            }
        }
    }

    /// A tiny triangle far below the ground: a valid stand-in for meshes filled later.
    pub fn placeholder() -> Mesh {
        let mut b = MeshBuilder::new();
        b.tri(
            Vec3::new(0.0, -50.0, 0.0),
            Vec3::new(0.01, -50.0, 0.0),
            Vec3::new(0.0, -50.0, 0.01),
            None,
        );
        b.build()
    }

    pub fn build(self) -> Mesh {
        // Palette colours are written in sRGB; vertex colours are linear.
        let col: Vec<[f32; 4]> = self
            .col
            .iter()
            .map(|c| {
                let l = Color::srgba(c[0], c[1], c[2], c[3]).to_linear();
                [l.red, l.green, l.blue, l.alpha]
            })
            .collect();
        let uv = (!self.uv.is_empty() && self.uv.len() == self.pos.len()).then_some(self.uv);
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col);
        match uv {
            Some(uv) => mesh.with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv),
            None => mesh,
        }
    }
}

/// Triangles `tris` of `b` as one indexed mesh: corners with the same position, colour
/// and normal share a vertex. With `smooth` (the cosine of a crease angle), each corner's
/// normal is first the area-weighted mean of the faces round its position within that
/// angle of its own face, over all of `b` (soft ground; a sharper edge stays sharp).
/// Returns the mesh and
/// its vertex count.
pub fn indexed(
    b: &MeshBuilder,
    tris: impl Iterator<Item = usize>,
    smooth: Option<f32>,
) -> (Mesh, usize) {
    use std::collections::HashMap;
    let tris: Vec<usize> = tris.collect();
    let key3 = |v: [f32; 3], q: f32| -> [i64; 3] { v.map(|x| (x * q).round() as i64) };
    // Face normals (unnormalised: area-weighted) round each position.
    let mut round: HashMap<[i64; 3], Vec<Vec3>> = HashMap::new();
    if smooth.is_some() {
        // (Over every triangle of `b`, so meshes cut from one builder meet with the same
        // normals.)
        for t in 0..b.pos.len() / 3 {
            let p: [Vec3; 3] = std::array::from_fn(|k| Vec3::from(b.pos[3 * t + k]));
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            for q in p {
                round.entry(key3(q.into(), 1e4)).or_default().push(n);
            }
        }
    }
    let mut map: HashMap<([i64; 3], [u32; 4], [i64; 3]), u32> = HashMap::new();
    let (mut pos, mut nor, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for &t in &tris {
        for k in 0..3 {
            let i = 3 * t + k;
            let own = Vec3::from(b.nor[i]);
            let n = match smooth {
                Some(cos) => {
                    let sum: Vec3 = round[&key3(b.pos[i], 1e4)]
                        .iter()
                        .filter(|m| m.normalize_or_zero().dot(own) >= cos)
                        .sum();
                    let n = sum.normalize_or_zero();
                    if n == Vec3::ZERO {
                        own
                    } else {
                        n
                    }
                }
                None => own,
            };
            let c = b.col[i];
            let key = (
                key3(b.pos[i], 1e4),
                c.map(f32::to_bits),
                key3(n.into(), 1e5),
            );
            let v = *map.entry(key).or_insert_with(|| {
                pos.push(b.pos[i]);
                nor.push(<[f32; 3]>::from(n));
                let l = Color::srgba(c[0], c[1], c[2], c[3]).to_linear();
                col.push([l.red, l.green, l.blue, l.alpha]);
                (pos.len() - 1) as u32
            });
            idx.push(v);
        }
    }
    let n = pos.len();
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
    .with_inserted_indices(bevy::mesh::Indices::U32(idx));
    (mesh, n)
}

/// Unit cylinder along +Y from y=0 to y=1, radius 1 (for rods scaled per frame).
pub fn unit_rod(segments: usize) -> Mesh {
    let mut b = MeshBuilder::new();
    let ring = |y: f32| -> Vec<Vec3> {
        (0..segments)
            .map(|k| {
                let a = k as f32 / segments as f32 * std::f32::consts::TAU;
                Vec3::new(a.cos(), y, a.sin())
            })
            .collect()
    };
    b.loft(&[ring(0.0), ring(1.0)], true, true);
    b.build()
}

/// Cylinder from `a` along `axis` (unit) of length `len`, radius `r`, appended to `b`.
pub fn cylinder(b: &mut MeshBuilder, a: Vec3, axis: Vec3, len: f32, r: f32, segs: usize) {
    let helper = if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = axis.cross(helper).normalize();
    let v = axis.cross(u).normalize();
    let ring = |c: Vec3| -> Vec<Vec3> {
        (0..segs)
            .map(|k| {
                let t = k as f32 / segs as f32 * std::f32::consts::TAU;
                c + (u * t.cos() + v * t.sin()) * r
            })
            .collect()
    };
    b.loft(&[ring(a), ring(a + axis * len)], true, true);
}

/// Sphere-ish (octahedral subdivision-free low poly: UV sphere with few segments).
pub fn ball(b: &mut MeshBuilder, c: Vec3, r: f32, scale: Vec3) {
    let (rings, segs) = (5, 8);
    let mut pts: Vec<Vec<Vec3>> = Vec::new();
    for i in 0..=rings {
        let phi = std::f32::consts::PI * i as f32 / rings as f32;
        let row = (0..segs)
            .map(|k| {
                let t = k as f32 / segs as f32 * std::f32::consts::TAU;
                c + Vec3::new(phi.sin() * t.cos(), phi.cos(), phi.sin() * t.sin()) * r * scale
            })
            .collect();
        pts.push(row);
    }
    for i in 0..rings {
        for k in 0..segs {
            let j = (k + 1) % segs;
            b.quad(pts[i][k], pts[i][j], pts[i + 1][j], pts[i + 1][k], Some(c));
        }
    }
}
