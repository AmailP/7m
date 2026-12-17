//! The training area on screen (`training`): the yard and every piece drawn as exactly the
//! surface the physics uses, each ground with its own look (`ground_look`: the steep faces
//! in a darker shade), the painted labels on the yard before each lane and a sign on the
//! lot's asphalt in front of the gate.

use crate::meshes::MeshBuilder;
use crate::scenery_view::{glyph, text_cols};
use crate::training::{Area, Piece, WALL_X};
use bevy::prelude::*;

const PAINT: [f32; 4] = [0.97, 0.97, 0.93, 1.0];
/// Paint over the ground [m] (as the lot's markings).
const PAINT_Y: f32 = 0.004;

/// Every triangle of a piece as the physics has them, cut fine and coloured with its
/// look's grain (`ground_look::place_piece`); for the circuit and the yard.
pub fn piece(b: &mut MeshBuilder, p: &Piece, coarse: bool) {
    crate::ground_look::place_piece(b, p, coarse);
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

/// All of the area's ground, the labels and the gate's sign: the flat ground (the yard
/// and the flat strips) as the returned indexed mesh, the rest into `b`.
/// `coarse`: the `low` preset's lighter geometry (`ground_look::area_ground`).
pub fn build(b: &mut MeshBuilder, area: &Area, coarse: bool) -> crate::ground_look::FlatMesh {
    let flat = crate::ground_look::area_ground(b, area, coarse);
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
    flat
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area_mesh_size() {
        let mut b = MeshBuilder::new();
        let flat = build(&mut b, &Area::new(), false);
        let tris = b.pos.len() / 3;
        println!(
            "training area mesh: {tris} triangles, flat ground {} triangles",
            flat.triangles()
        );
        // (About 1.5 times the 99 000 measured.)
        assert!(tris > 1000 && tris < 150_000, "{tris}");
    }
}
