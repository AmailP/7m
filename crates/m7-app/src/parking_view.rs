//! The drawing of the parked vehicles (`parking`, `pushed`): each kind's meshes once in every colour,
//! merged into the meshes of the chunk it stands in.

use crate::road_view::Tiles;
use crate::scene::RoadScene;
use crate::vehicle_kinds::{VehicleKind, PALETTE};
use crate::vehicles;
use bevy::prelude::*;

/// Mesh layer of the vehicles' painted bodies (its own draw group and material).
pub(crate) const LAYER_VEHICLES: u8 = 15;
/// Mesh layer of the vehicles' glass.
pub(crate) const LAYER_VEHICLE_GLASS: u8 = 16;

/// The mesh of a vehicle of `kind` in palette colour `colour`, in its local frame (every kind's in
/// every colour is built once).
pub(crate) fn mesh(kind: VehicleKind, colour: usize) -> &'static vehicles::VehicleMesh {
    static M: std::sync::OnceLock<Vec<vehicles::VehicleMesh>> = std::sync::OnceLock::new();
    let all = M.get_or_init(|| {
        VehicleKind::read()
            .flat_map(|k| (0..PALETTE.len()).map(move |c| vehicles::build(k, c)))
            .collect()
    });
    &all[kind.index() * PALETTE.len() + colour % PALETTE.len()]
}

/// A vehicle as `low` draws it: its body and its glass, in `vehicles::LOW_GLASS`, both into
/// one opaque mesh.
pub(crate) fn append_low(
    dst: &mut crate::meshes::MeshBuilder,
    vm: &vehicles::VehicleMesh,
    pos: Vec3,
    rot: Quat,
) {
    append(dst, &vm.body, pos, rot);
    let n = dst.col.len();
    append(dst, &vm.glass, pos, rot);
    dst.col[n..].fill(vehicles::LOW_GLASS);
}

/// `src` turned by `rot` and moved to `pos`, appended to `dst`.
pub(crate) fn append(
    dst: &mut crate::meshes::MeshBuilder,
    src: &crate::meshes::MeshBuilder,
    pos: Vec3,
    rot: Quat,
) {
    dst.pos.extend(
        src.pos
            .iter()
            .map(|p| (rot * Vec3::from(*p) + pos).to_array()),
    );
    dst.nor
        .extend(src.nor.iter().map(|n| (rot * Vec3::from(*n)).to_array()));
    dst.col.extend(src.col.iter().copied());
}

/// Draw the parked vehicles standing in the chunk `tiles` keeps: their bodies and glass
/// merged into the chunk's two vehicle layers; on `low` (`road_view::low_geometry`) the body
/// and its glass, opaque, in the buildings' layer instead (`append_low`: no draw call of
/// their own; `low` draws every opaque material flat, so the paint's and the glass's own
/// materials would add nothing there).
pub(crate) fn draw(tiles: &mut Tiles, road: &RoadScene) {
    let low = crate::road_view::low_geometry();
    for p in &road.parked {
        if !tiles.near(p.c[0], p.c[1], 0.0) {
            continue;
        }
        // (from the thread's build origin, as the chunk's other meshes)
        let pos = crate::road_view::v3(p.pos[0], p.pos[1], p.pos[2]);
        if low {
            let b = tiles.at(p.c[0], p.c[1], crate::scenery_view::LAYER_BUILDINGS);
            append_low(b, mesh(p.kind, p.colour), pos, p.rot);
            continue;
        }
        let vm = mesh(p.kind, p.colour);
        append(
            tiles.at(p.c[0], p.c[1], LAYER_VEHICLES),
            &vm.body,
            pos,
            p.rot,
        );
        append(
            tiles.at(p.c[0], p.c[1], LAYER_VEHICLE_GLASS),
            &vm.glass,
            pos,
            p.rot,
        );
    }
}
