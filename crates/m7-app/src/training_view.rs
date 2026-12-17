//! The training area on screen (`training`): the yard, every piece drawn as exactly the
//! triangles the physics uses (steep faces in a darker concrete), the painted labels on
//! the yard before each lane and a sign on the lot's asphalt in front of the gate.

use crate::meshes::MeshBuilder;
use crate::scenery_view::{glyph, text_cols};
use crate::training::{Area, Look, Piece, AREA_HALF_Z, AREA_X, GATE_Z, WALL_X};
use bevy::prelude::*;

const YARD: [f32; 4] = [0.58, 0.53, 0.45, 1.0];
const WALL: [f32; 4] = [0.50, 0.50, 0.48, 1.0];
const PAINT: [f32; 4] = [0.97, 0.97, 0.93, 1.0];
/// Paint over the ground [m] (as the lot's markings).
const PAINT_Y: f32 = 0.004;

pub fn colour(look: Look) -> [f32; 4] {
    match look {
        Look::Asphalt => [0.24, 0.25, 0.30, 1.0],
        Look::Gravel => [0.47, 0.47, 0.46, 1.0],
        Look::Loam => [0.30, 0.56, 0.20, 1.0],
        Look::WetSand => [0.60, 0.52, 0.36, 1.0],
        Look::Windrow => [0.66, 0.57, 0.42, 1.0],
        Look::DrySand => [0.92, 0.82, 0.58, 1.0],
        Look::Clay => [0.56, 0.38, 0.27, 1.0],
        Look::Mud => [0.36, 0.27, 0.18, 1.0],
        Look::DeepMud => [0.24, 0.17, 0.11, 1.0],
        Look::Concrete => [0.74, 0.73, 0.70, 1.0],
        // The circuit's and the yard's: wet asphalt and wet gravel darker than dry, the
        // scrub the lot's grass outside the walls, logs a weathered wood.
        Look::WetAsphalt => [0.16, 0.17, 0.21, 1.0],
        Look::WetGravel => [0.33, 0.33, 0.31, 1.0],
        Look::Scrub => [0.36, 0.66, 0.25, 1.0],
        Look::Wood => [0.42, 0.29, 0.17, 1.0],
    }
}

/// Every triangle of a piece, as the physics has them (`Piece::height`).
pub fn piece(b: &mut MeshBuilder, p: &Piece) {
    let base = colour(p.look);
    // Steep faces: concrete walls darker, soil walls a darker soil.
    let wall = if p.look == Look::Concrete {
        WALL
    } else {
        [base[0] * 0.75, base[1] * 0.75, base[2] * 0.75, 1.0]
    };
    let v = |i: usize, k: usize| {
        let w = p.world(p.xs[i], p.zs[k]);
        Vec3::new(w[0] as f32, p.node(i, k) as f32, w[1] as f32)
    };
    for i in 0..p.xs.len() - 1 {
        for k in 0..p.zs.len() - 1 {
            let (a, c) = (v(i, k), v(i + 1, k + 1));
            for t in [[a, v(i + 1, k), c], [a, c, v(i, k + 1)]] {
                let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
                // Steeper than 60°: a wall face.
                b.colour = if n.y.abs() < 0.5 { wall } else { base };
                let mid = (t[0] + t[1] + t[2]) / 3.0;
                b.tri(t[0], t[1], t[2], Some(mid - Vec3::Y));
            }
        }
    }
}

/// The yard: the area less the pieces' rectangles (cells between all their edges), and
/// the floor of the gate.
fn yard(b: &mut MeshBuilder, area: &Area) {
    let mut xs = vec![AREA_X[0], AREA_X[1]];
    let mut zs = vec![-AREA_HALF_Z, AREA_HALF_Z];
    for p in &area.pieces {
        let r = p.rect();
        xs.extend([r[0], r[1]]);
        zs.extend([r[2], r[3]]);
    }
    for v in [&mut xs, &mut zs] {
        v.sort_by(f64::total_cmp);
        v.dedup();
    }
    b.colour = YARD;
    let quad = |b: &mut MeshBuilder, x0: f64, x1: f64, z0: f64, z1: f64| {
        let (x0, x1, z0, z1) = (x0 as f32, x1 as f32, z0 as f32, z1 as f32);
        b.quad(
            Vec3::new(x0, 0.0, z0),
            Vec3::new(x1, 0.0, z0),
            Vec3::new(x1, 0.0, z1),
            Vec3::new(x0, 0.0, z1),
            Some(Vec3::new(0.5 * (x0 + x1), -1.0, 0.5 * (z0 + z1))),
        );
    };
    for k in 0..zs.len() - 1 {
        // Runs of free cells along x, one quad each.
        let zm = 0.5 * (zs[k] + zs[k + 1]);
        let mut run: Option<f64> = None;
        for i in 0..xs.len() - 1 {
            let xm = 0.5 * (xs[i] + xs[i + 1]);
            let taken = area.pieces.iter().any(|p| {
                let r = p.rect();
                xm > r[0] && xm < r[1] && zm > r[2] && zm < r[3]
            });
            match (taken, run) {
                (false, None) => run = Some(xs[i]),
                (true, Some(x0)) => {
                    quad(b, x0, xs[i], zs[k], zs[k + 1]);
                    run = None;
                }
                _ => {}
            }
        }
        if let Some(x0) = run {
            quad(b, x0, *xs.last().unwrap(), zs[k], zs[k + 1]);
        }
    }
    // The gate's floor, under the wall line.
    quad(b, AREA_X[1], WALL_X, GATE_Z[0], GATE_Z[1]);
    // A turned piece: its bounding box less its outline, a triangle at each corner of
    // the box (between the outline's two corners on the box's sides there).
    for p in area.pieces.iter().filter(|p| p.turn.is_some()) {
        let r = p.rect();
        let c = p.corners();
        let pick =
            |f: &dyn Fn(&[f64; 2]) -> f64| *c.iter().max_by(|a, b| f(a).total_cmp(&f(b))).unwrap();
        let (east, west) = (pick(&|q| q[0]), pick(&|q| -q[0]));
        let (south, north) = (pick(&|q| q[1]), pick(&|q| -q[1]));
        let v = |q: [f64; 2]| Vec3::new(q[0] as f32, 0.0, q[1] as f32);
        for (corner, a, d) in [
            ([r[1], r[3]], east, south),
            ([r[1], r[2]], east, north),
            ([r[0], r[3]], west, south),
            ([r[0], r[2]], west, north),
        ] {
            let o = v(corner);
            b.tri(o, v(a), v(d), Some(o - Vec3::Y));
        }
    }
}

/// Lettering lying on the ground, read by a driver heading `fwd` (unit, on the ground):
/// centred at `c`, pixels `px` m.
pub fn ground_text(b: &mut MeshBuilder, c: Vec3, fwd: Vec3, s: &str, px: f32) {
    let right = fwd.cross(Vec3::Y);
    let cols = text_cols(s) as f32;
    let origin = c - right * (0.5 * cols * px) - fwd * (3.5 * px);
    for (ci, ch) in s.chars().enumerate() {
        let Some(g) = glyph(ch) else { continue };
        for (row, bits) in g.iter().enumerate() {
            for col in 0..5 {
                if bits & (0x10 >> col) == 0 {
                    continue;
                }
                let x = (ci * 6 + col) as f32 * px;
                let y = (6 - row) as f32 * px;
                let p = origin + right * x + fwd * y;
                b.quad(
                    p,
                    p + right * px,
                    p + right * px + fwd * px,
                    p + fwd * px,
                    Some(p - Vec3::Y),
                );
            }
        }
    }
}

/// A painted arrow on the ground pointing along `fwd`, `len` m long.
pub fn ground_arrow(b: &mut MeshBuilder, c: Vec3, fwd: Vec3, len: f32) {
    let right = fwd.cross(Vec3::Y);
    let (w, head) = (0.25 * len / 4.0, 0.35 * len);
    let tail = c - fwd * (0.5 * len);
    let neck = c + fwd * (0.5 * len - head);
    let tip = c + fwd * (0.5 * len);
    let o = Some(c - Vec3::Y);
    b.quad(
        tail - right * w,
        neck - right * w,
        neck + right * w,
        tail + right * w,
        o,
    );
    b.tri(neck - right * (2.5 * w), tip, neck + right * (2.5 * w), o);
}

/// All of the area's ground, the labels and the gate's sign, in one mesh.
pub fn build(b: &mut MeshBuilder, area: &Area) {
    yard(b, area);
    for p in &area.pieces {
        piece(b, p);
    }
    b.colour = PAINT;
    let west = Vec3::new(-1.0, 0.0, 0.0);
    for p in &area.pieces {
        let r = p.rect();
        let width = if p.kind == crate::training::Kind::Ramp {
            (crate::training::RAMP_PITCH - 1.0) as f32
        } else {
            ((r[3] - r[2]) as f32).min(12.0)
        };
        let px = ((width - 1.0) / text_cols(p.label) as f32).min(0.22);
        let u = p.start_u as f32 + 2.0;
        ground_text(
            b,
            Vec3::new(WALL_X as f32 - u, PAINT_Y, p.centre_z as f32),
            west,
            p.label,
            px,
        );
    }
    // On the lot's asphalt before the gate: where it leads.
    ground_text(
        b,
        Vec3::new(WALL_X as f32 + 7.0, PAINT_Y, 0.0),
        west,
        "OFF-ROAD",
        0.2,
    );
    ground_arrow(b, Vec3::new(WALL_X as f32 + 3.0, PAINT_Y, 0.0), west, 4.0);
    // At the gate, inside the area, clear of the `offroad` start: the way back.
    ground_text(
        b,
        Vec3::new(WALL_X as f32 - 2.5, PAINT_Y, 0.0),
        -west,
        "PARKING",
        0.2,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area_mesh_size() {
        let mut b = MeshBuilder::new();
        build(&mut b, &Area::new());
        let tris = b.pos.len() / 3;
        println!("training area mesh: {tris} triangles");
        assert!(tris > 1000 && tris < 40_000, "{tris}");
    }
}
