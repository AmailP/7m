//! Flat-shaded mesh building from code (no asset files).

use bevy::asset::RenderAssetUsages;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;

/// Accumulates flat-shaded triangles (one normal per face, optional vertex colours).
#[derive(Default)]
pub struct MeshBuilder {
    pub pos: Vec<[f32; 3]>,
    pub nor: Vec<[f32; 3]>,
    pub col: Vec<[f32; 4]>,
    pub colour: [f32; 4],
}

impl MeshBuilder {
    pub fn new() -> Self {
        MeshBuilder {
            colour: [1.0; 4],
            ..Default::default()
        }
    }

    /// Triangle; if `outside` is given the winding is flipped so the normal points away
    /// from it (robust for convex-ish pieces built by hand).
    pub fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, outside: Option<Vec3>) {
        let mut n = (b - a).cross(c - a);
        if n.length_squared() < 1e-14 {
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
        for p in [a, b, c] {
            self.pos.push(p.into());
            self.nor.push(n.into());
            self.col.push(self.colour);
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
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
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

/// Ring of `n` points in the YZ plane at `x`, an octagon-ish section with half width `hw`,
/// from `y0` to `y1`, with chamfer `ch` on the corners.
pub fn section(x: f32, hw: f32, y0: f32, y1: f32, ch: f32) -> Vec<Vec3> {
    let ch = ch.min(hw * 0.9).min((y1 - y0) * 0.45);
    vec![
        Vec3::new(x, y0, -hw + ch),
        Vec3::new(x, y0, hw - ch),
        Vec3::new(x, y0 + ch, hw),
        Vec3::new(x, y1 - ch, hw),
        Vec3::new(x, y1, hw - ch),
        Vec3::new(x, y1, -hw + ch),
        Vec3::new(x, y1 - ch, -hw),
        Vec3::new(x, y0 + ch, -hw),
    ]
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

/// Arc mudguard appended to `b`: around an axis parallel to Z through `centre`.
pub fn arc_into(
    b: &mut MeshBuilder,
    centre: Vec3,
    r: f32,
    w: f32,
    t: f32,
    a0: f32,
    a1: f32,
    segs: usize,
) {
    let pt = |a: f32, rr: f32, z: f32| centre + Vec3::new(rr * a.cos(), rr * a.sin(), z);
    let hz = w * 0.5;
    for k in 0..segs {
        let u0 = a0 + (a1 - a0) * k as f32 / segs as f32;
        let u1 = a0 + (a1 - a0) * (k + 1) as f32 / segs as f32;
        let um = 0.5 * (u0 + u1);
        let (ro, ri) = (r + t, r);
        let far = pt(um, r * 4.0, 0.0);
        let mid = pt(um, r + 0.5 * t, 0.0);
        b.quad(
            pt(u0, ro, -hz),
            pt(u1, ro, -hz),
            pt(u1, ro, hz),
            pt(u0, ro, hz),
            Some(centre),
        );
        b.quad(
            pt(u0, ri, -hz),
            pt(u1, ri, -hz),
            pt(u1, ri, hz),
            pt(u0, ri, hz),
            Some(far),
        );
        b.quad(
            pt(u0, ri, hz),
            pt(u1, ri, hz),
            pt(u1, ro, hz),
            pt(u0, ro, hz),
            Some(mid - Vec3::Z),
        );
        b.quad(
            pt(u0, ri, -hz),
            pt(u1, ri, -hz),
            pt(u1, ro, -hz),
            pt(u0, ro, -hz),
            Some(mid + Vec3::Z),
        );
    }
}
