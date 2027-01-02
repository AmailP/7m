//! What the chunks of the world's picture share (`world_view`): the draw groups their layers are
//! merged into, how far each is drawn and whether it casts a shadow, and the bricks of a cut chunk,
//! uploaded a few a frame and shown together.

use crate::meshes::MeshBuilder;
use crate::place::Place;
use crate::pushed_view::Holds;
use crate::road_view;
use bevy::prelude::*;

pub const MAX_JOBS: usize = 6;

/// Entities of cut chunks shown, for `--bench`'s frame trace (read and reset by the bench).
pub static SHOWN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Counted up when a cut chunk is shown (the governor leaves those frames out).
pub static ACTIVITY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A chunk's bricks and the larger places round them, uploaded a few a frame and shown
/// together: until then the views draw the chunk whole (`choice`).
#[derive(Default)]
pub(crate) struct Cut {
    pub parts: Vec<(Entity, Place)>,
    /// Built, not uploaded yet.
    pub waiting: Vec<(Place, u8, Mesh, usize)>,
    /// The parked cars in each of them (none: not said).
    pub holds: Vec<Holds>,
    pub shown: bool,
}

impl Cut {
    pub fn of(waiting: Vec<(Place, u8, Mesh, usize)>) -> Cut {
        Cut { waiting, ..default() }
    }

    /// Uploads parts with `spawn` while `budget` triangles last, and shows them all after the
    /// last one.
    pub fn advance(&mut self, commands: &mut Commands, budget: &mut usize, mut spawn: impl FnMut(&mut Commands, u8, Mesh, usize) -> Vec<Entity>) {
        while *budget > 0 {
            let Some((place, group, m, n)) = self.waiting.pop() else { break };
            // (as long as `waiting` was, or empty)
            let holds = self.holds.pop().filter(|h| !h.0.is_empty());
            *budget = budget.saturating_sub(n);
            for e in spawn(commands, group, m, n) {
                if let Some(h) = &holds {
                    commands.entity(e).insert(h.clone());
                }
                self.parts.push((e, place.clone()));
            }
        }
        if self.waiting.is_empty() && !self.shown {
            self.shown = true;
            SHOWN.fetch_add(self.parts.len() as u64, std::sync::atomic::Ordering::Relaxed);
            ACTIVITY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            for (e, p) in &self.parts {
                commands.entity(*e).insert((p.clone(), Visibility::Inherited));
            }
        }
    }
}

/// How far beyond the near detail's reach a chunk is cut in bricks [m]: 3 s at 50 m/s, to
/// build and upload them before they are wanted. An assumed figure. Dropped 100 m farther.
pub(crate) const CUT_AHEAD: f64 = 150.0;
pub(crate) const CUT_KEPT: f64 = CUT_AHEAD + 100.0;

pub struct StreamPlugin;

impl Plugin for StreamPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<crate::setts_view::Look>().add_systems(Update, crate::rails_view::bend_rails.in_set(crate::Stage::View));
    }
}

// ---------------------------------------------------------------------------------------
// Draw groups

/// The draw group of a chunk's entity (see `layer_group`).
#[derive(Component, Clone, Copy, Debug)]
pub struct ChunkGroup(pub u8);

/// Chunk layers drawn as one mesh: layers that share the material, the visibility range
/// and whether they cast shadows. The group is named after its first layer.
/// 0: terrain (shadow under the real sky); 7: junction surfaces and paint (no shadow; on
/// `low`, which has no shadows, drawn with the terrain in group 0, no draw of its own);
/// 12: the shallow-water band (alpha-blended over the sea plane, no shadow);
/// 1: road surfaces (shadow on `high`: bridge decks); 2: barriers, railway, structures,
/// scenery; 21: guard rails (drawn and casting as 2; made again when one is bent,
/// `rails_view`); 18: minor roads (no shadow); 19: minor roads on the earth behind
/// walls (no shadow, the walls' range); 3: trees; 4: buildings and walls;
/// 6: props; 11: lights; 15, 16: parked vehicles' bodies and glass (`parking_view`).
pub fn layer_group(layer: u8) -> u8 {
    use crate::{junction_view as j, road_view as r, scenery_view as sc, structures_view as st};
    match layer {
        0 => 0,
        // (the paving lies on the ground it shades: in a group of its own so that it casts
        // nothing, `chunk_casts`; on `low`, without shadows, merged with the terrain)
        j::LAYER_JUNCTION | j::LAYER_JPAINT if r::low_geometry() => 0,
        j::LAYER_JUNCTION | j::LAYER_JPAINT => j::LAYER_JUNCTION,
        1 => 1,
        2 | st::LAYER_STRUCTURES | st::LAYER_SCENERY => 2,
        sc::LAYER_BUILDINGS | sc::LAYER_WALLS => sc::LAYER_BUILDINGS,
        r::LAYER_THIN => 2,
        // (`r::LAYER_RAILS`: a group of its own, the mesh `rails_view` makes again)
        other => other,
    }
}

/// One mesh per draw group (layers in a group are concatenated, triangle order kept);
/// meshes of a chunk live only in the render world (no CPU copy kept).
pub fn merge_groups(list: Vec<(u8, Mesh, usize)>) -> Vec<(u8, Mesh, usize)> {
    let mut out: Vec<(u8, Mesh, usize)> = Vec::new();
    for (layer, m, n) in list {
        let g = layer_group(layer);
        // (an indexed mesh only with indexed ones: `Mesh::merge` keeps the indices only
        // where both have them)
        let indexed = m.indices().is_some();
        match out
            .iter_mut()
            .find(|o| o.0 == g && o.1.indices().is_some() == indexed)
        {
            Some(o) => {
                if o.1.merge(&m).is_ok() {
                    o.2 += n;
                } else {
                    out.push((g, m, n));
                }
            }
            None => out.push((g, m, n)),
        }
    }
    for o in &mut out {
        o.1.asset_usage = bevy::asset::RenderAssetUsages::RENDER_WORLD;
    }
    out
}

/// What a draw group's material is made of (`world_view`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Surface {
    Ground,
    Lamp,
    Paint,
    Glass,
    Water,
    Setts,
    /// The vines' leaves (`leaves_view`).
    Leaves,
}

pub(crate) fn surface(group: u8) -> Surface {
    match group {
        crate::structures_view::LAYER_LIGHTS => Surface::Lamp,
        crate::parking_view::LAYER_VEHICLES => Surface::Paint,
        crate::parking_view::LAYER_VEHICLE_GLASS => Surface::Glass,
        road_view::LAYER_WATER => Surface::Water,
        road_view::LAYER_SETTS => Surface::Setts,
        crate::leaves_view::LAYER_LEAVES => Surface::Leaves,
        _ => Surface::Ground,
    }
}

/// The meshes of a place in a cut chunk, in as few as its rules allow: draw groups of one
/// material that cast their shadows alike under either sky and are drawn as far (a near brick
/// is never seen from its groups' ranges) are one mesh, named after its first group.
/// The guard rails are left out: a chunk has them once, beside its bricks (`rails_view`), so a
/// bend is made once whatever details the views draw the place in.
pub(crate) fn merge_place(p: &Place, list: Vec<(u8, Mesh, usize)>, preset: crate::quality::Preset) -> Vec<(u8, Mesh, usize)> {
    let mid = p.detail == crate::place::Detail::Mid;
    // (as far from a camera as a near brick can be drawn: across it, and behind the car)
    let across = (p.area[1] - p.area[0]).hypot(p.area[3] - p.area[2]);
    let most = preset.level().near.map_or(0.0, |r| r as f64) + crate::choice::HYSTERESIS + across + 20.0;
    let kind = |g: u8| {
        let range = preset.range(g).filter(|r| mid || (*r as f64) < most).map(f32::to_bits);
        (surface(g), range, [false, true].map(|sky| chunk_casts(g, preset, sky)))
    };
    let mut out: Vec<(u8, Mesh, usize)> = Vec::new();
    for (g, m, n) in road_view::with_low(mid, || merge_groups(list)) {
        if g == road_view::LAYER_RAILS {
            continue;
        }
        if let Some(o) = out.iter_mut().find(|o| kind(o.0) == kind(g)) {
            if o.1.merge(&m).is_ok() {
                // (named after one drawn to any distance, if there is one)
                if preset.range(o.0).is_some() && preset.range(g).is_none() {
                    o.0 = g;
                }
                o.2 += n;
                continue;
            }
        }
        out.push((g, m, n));
    }
    out
}

/// Visibility range and shadow casting of a chunk entity of draw group `group` under
/// `preset`.
pub fn style_chunk_entity(
    e: &mut EntityCommands,
    group: u8,
    preset: crate::quality::Preset,
) {
    match preset.range(group) {
        Some(r) => {
            // The engine culls by the distance to the centre of the entity's own box (`use_aabb`),
            // but its shader fades by the distance to where the entity stands, height and all
            // (bevy_pbr 0.20, `mesh.wesl`): that is near the chunk's middle
            // (`world_view::centre`). The 180 m added is about half a chunk's diagonal (181 m);
            // where the ground of one chunk climbs by hundreds of metres, its foot and its top are
            // farther from there and fade sooner: by 90 m at the worst place measured beside the
            // Busa's roads (a chunk that climbs 353 m), by more where one climbs higher.
            // (WebGL2 cannot draw a faded range: the pipeline fails validation and the page
            // stops. There it is a hard cut at the band's middle.)
            let fade = if cfg!(target_arch = "wasm32") { 210.0..210.0 } else { 180.0..240.0 };
            e.insert(bevy::camera::visibility::VisibilityRange {
                start_margin: 0.0..0.0,
                end_margin: (r + fade.start)..(r + fade.end),
                use_aabb: true,
            });
        }
        None => {
            e.remove::<bevy::camera::visibility::VisibilityRange>();
        }
    }
    let casts = chunk_casts(group, preset, crate::sky::enabled());
    e.insert(crate::choice::Brick { casts });
    if casts != crate::levels::Cast::Never {
        e.remove::<bevy::light::NotShadowCaster>();
    } else {
        e.insert(bevy::light::NotShadowCaster);
    }
}

/// When a chunk entity of draw group `group` casts the sun's shadow: the rule of its kind in
/// the settings file (`levels::Casters`); never on a level without shadows. Why the file's
/// values are what they are:
///
/// Under the painted sky (web, iPad) the sun stands high over the coast all day: the ground
/// (terrain, water) shades nothing a player sees, and the road casts only on `high`, for
/// the bridge decks over the ground below. Under the real sky (`sky.rs`) the December sun
/// stands about 29 degrees up at noon, 11 at 15:30 and 7 at 16:00 (`solar`, on the coast
/// road), so a slope turned away from it, a bank beside the road or a ridge kilometres
/// away puts the road, the car and the trees in its shade: there the terrain and the road
/// cast on every preset that has shadows. The cascades still end at the preset's
/// shadow distance (`quality::Preset::shadow`), so what stands beyond it is drawn in the
/// sun, but anything toward the sun, at any distance, shades what stands within it (Bevy
/// draws a caster in front of a cascade at the cascade's near plane). Never cast: water,
/// lamps, the verge's tufts and posts (small, many), the masonry faces (the plain wall
/// face 2 cm behind them casts the wall's shadow), the minor roads' strip (12 mm on the
/// terrain or the earth behind a wall, which casts its shadow) and the junction surfaces
/// with their paint (`junction_view`): paving on the ground it shades, whose only casting
/// faces are the kerbs' 15 cm sides, the islands' edges, the cut faces where a retaining
/// wall crosses a patch and the skirt under the verge's outer edge (below the ground). In Cefalù's old town, nearly all paving, they were 4.4 to 5.7 M
/// of the 7.7 to 8.9 M shadow triangles at `high` (three street views, counted offscreen
/// on 2026-12-20); the walls themselves (group 4) still cast.
pub(crate) fn chunk_casts(group: u8, preset: crate::quality::Preset, real_sky: bool) -> crate::levels::Cast {
    use crate::{levels::Cast, parking_view as p, road_view as r, scenery_view as s};
    let Some(c) = preset.shadow_under(real_sky).map(|s| s.casts) else {
        return Cast::Never;
    };
    match group {
        0 => c.ground,
        1 => c.roads,
        3 | crate::leaves_view::LAYER_LEAVES => c.trees,
        s::LAYER_BUILDINGS | s::LAYER_WALLS => c.buildings,
        s::LAYER_PROPS => c.props,
        p::LAYER_VEHICLES | p::LAYER_VEHICLE_GLASS => c.parked,
        r::LAYER_WATER
        | r::LAYER_SETTS
        | crate::structures_view::LAYER_LIGHTS
        | r::LAYER_VERGE
        | r::LAYER_MINOR
        | r::LAYER_MINOR_EARTH
        | crate::junction_view::LAYER_JUNCTION
        | s::LAYER_MASONRY => Cast::Never,
        _ => c.structures,
    }
}

/// Base colour of far ground outside the scene's land cover: the class the baker gives land
/// nothing maps (`Cover::unmapped`), its mean over a footprint of half-width `r`: the code's, which decides, and the
/// one shown where `tint`'s areas lie.
pub(crate) fn far_base(x: f64, z: f64, y: f32, slope: f32, r: f64, tint: &road_view::Tint) -> ([f32; 4], [f32; 4]) {
    use m7_scene::Cover;
    let here = Cover::unmapped(y as f64, slope as f64, x, z);
    if matches!(here, Cover::Rock | Cover::Sand) {
        return (road_view::cover_rgb(here), road_view::shown(tint, here)); // (of the height and slope alone)
    }
    let (mut acc, mut seen) = ([0f32; 4], [0f32; 4]);
    for dk in [-1.0, 0.0, 1.0] {
        for di in [-1.0, 0.0, 1.0] {
            let c = Cover::unmapped(y as f64, slope as f64, x + di * r, z + dk * r);
            let (c, s) = (road_view::cover_rgb(c), road_view::shown(tint, c));
            for j in 0..4 {
                acc[j] += c[j] / 9.0;
                seen[j] += s[j] / 9.0;
            }
        }
    }
    (acc, seen)
}

/// The riverbed sculpture (`roof::SCULPTURE`): two flat upright slabs a few metres apart
/// along the footprint's long axis, the rear one white (a big rounded outline), the front
/// one black (three interlocking rounded shapes, the white showing between them) with two
/// white strokes, on a low concrete base; both faces of each slab drawn.
// (kept for models placed by data)
#[allow(dead_code)]
fn sculpture(b: &mut MeshBuilder, bd: &m7_scene::format::Building, centre: [f64; 2], v: &dyn Fn(f64, f64, f64) -> Vec3) {
    let p = &bd.pts;
    let c = [(p[0][0] + p[1][0] + p[2][0] + p[3][0]) / 4.0, (p[0][1] + p[1][1] + p[2][1] + p[3][1]) / 4.0];
    let (e0, e1) = ([p[1][0] - p[0][0], p[1][1] - p[0][1]], [p[2][0] - p[1][0], p[2][1] - p[1][1]]);
    let (along, across) = if e0[0].hypot(e0[1]) >= e1[0].hypot(e1[1]) { (e0, e1) } else { (e1, e0) };
    let la = along[0].hypot(along[1]).max(1e-9);
    let lc = across[0].hypot(across[1]).max(1e-9);
    let u = [along[0] / la, along[1] / la];
    // (w points inland, +z: the black slab, at -w, faces the coast road)
    let w = if across[1] >= 0.0 { [across[0] / lc, across[1] / lc] } else { [-across[0] / lc, -across[1] / lc] };
    let drop = ((c[0] - centre[0]).powi(2) + (c[1] - centre[1]).powi(2)) / (2.0 * crate::world_view::EARTH_R);
    let y0 = bd.floor - drop;
    let h = bd.height;
    // (u, v) on a slab `off` metres along `w` from the centre -> world.
    let pt = |a: f64, y: f64, off: f64| v(c[0] + a * u[0] + off * w[0], y0 + y, c[1] + a * u[1] + off * w[1]);
    let both = |b: &mut MeshBuilder, poly: &[(f64, f64)], off: f64| {
        let ctr = poly.iter().fold((0.0, 0.0), |s, q| (s.0 + q.0, s.1 + q.1));
        let ctr = (ctr.0 / poly.len() as f64, ctr.1 / poly.len() as f64);
        for side in [-1.0, 1.0] {
            let behind = pt(ctr.0, ctr.1, off - side);
            for i in 0..poly.len() {
                let (q0, q1) = (poly[i], poly[(i + 1) % poly.len()]);
                b.tri(pt(ctr.0, ctr.1, off), pt(q0.0, q0.1, off), pt(q1.0, q1.1, off), Some(behind));
            }
        }
    };
    let ellipse = |cx: f64, cy: f64, rx: f64, ry: f64, n: usize, sq: f64| -> Vec<(f64, f64)> {
        (0..n)
            .map(|i| {
                let a = i as f64 / n as f64 * std::f64::consts::TAU;
                let (ca, sa) = (a.cos(), a.sin());
                (cx + rx * ca.signum() * ca.abs().powf(sq), cy + ry * sa.signum() * sa.abs().powf(sq))
            })
            .collect()
    };
    let half = 0.5 * la;
    let gap = (0.5 * lc).clamp(0.8, 2.0);
    // Base.
    b.colour = [0.62, 0.61, 0.58, 1.0];
    let base_c = v(c[0], y0 - 0.5, c[1]);
    let yaw = (-u[1]).atan2(u[0]);
    b.cuboid(base_c, Vec3::new((half + 0.5) as f32, 1.0, (gap + 0.8) as f32), Quat::from_rotation_y(yaw as f32));
    // Rear: white rounded outline.
    b.colour = [0.92, 0.92, 0.89, 1.0];
    both(b, &ellipse(0.0, 0.52 * h + 0.5, 0.95 * half, 0.48 * h, 16, 0.7), gap);
    // Front: black interlocking lobes.
    b.colour = [0.07, 0.07, 0.08, 1.0];
    both(b, &ellipse(-0.25 * half, 0.30 * h, 0.55 * half, 0.24 * h, 10, 0.8), -gap);
    both(b, &ellipse(0.22 * half, 0.56 * h, 0.58 * half, 0.22 * h, 10, 0.8), -gap);
    both(b, &ellipse(-0.18 * half, 0.80 * h, 0.42 * half, 0.15 * h, 10, 0.8), -gap);
    // White strokes on the black.
    b.colour = [0.92, 0.92, 0.89, 1.0];
    let stroke = |b: &mut MeshBuilder, a0: (f64, f64), a1: (f64, f64)| {
        let (dx, dy) = (a1.0 - a0.0, a1.1 - a0.1);
        let l = dx.hypot(dy).max(1e-9);
        let (nx, ny) = (-dy / l * 0.35, dx / l * 0.35);
        let poly = [(a0.0 + nx, a0.1 + ny), (a1.0 + nx, a1.1 + ny), (a1.0 - nx, a1.1 - ny), (a0.0 - nx, a0.1 - ny)];
        both(b, &poly, -gap - 0.08);
    };
    stroke(b, (-0.55 * half, 0.22 * h), (0.05 * half, 0.42 * h));
    stroke(b, (-0.05 * half, 0.62 * h), (0.6 * half, 0.5 * h));
}

/// A three-sided pyramid over `bd`'s triangle, apex `height` over its floor above the
/// centroid; weathered steel, a thin dark slit up one edge.
// (kept for models placed by data)
#[allow(dead_code)]
fn pyramid(b: &mut MeshBuilder, bd: &m7_scene::format::Building, centre: [f64; 2], v: &dyn Fn(f64, f64, f64) -> Vec3) {
    let c = [
        (bd.pts[0][0] + bd.pts[1][0] + bd.pts[2][0]) / 3.0,
        (bd.pts[0][1] + bd.pts[1][1] + bd.pts[2][1]) / 3.0,
    ];
    let d2 = (c[0] - centre[0]).powi(2) + (c[1] - centre[1]).powi(2);
    let drop = d2 / (2.0 * crate::world_view::EARTH_R);
    let (y0, apex_h) = (bd.floor - drop, bd.height);
    let sink = 15.0;
    // (the footprint's corners pushed out along the faces to `sink` below the floor)
    let k = 1.0 + sink / apex_h;
    let foot: Vec<Vec3> = bd
        .pts
        .iter()
        .map(|p| v(c[0] + k * (p[0] - c[0]), y0 - sink, c[1] + k * (p[1] - c[1])))
        .collect();
    let apex = v(c[0], y0 + apex_h, c[1]);
    let inside = v(c[0], y0 + 0.25 * apex_h, c[1]);
    let steel = [0.40, 0.21, 0.12, 1.0];
    for i in 0..3 {
        let (p, q) = (foot[i], foot[(i + 1) % 3]);
        b.colour = road_view::shade(steel, [1.0, 0.86, 1.12][i]);
        b.tri(p, q, apex, Some(inside));
    }
    // The slit: a dark sliver along the first corner's edge, a hair outside the faces.
    let e = foot[0];
    let out = (e - inside).with_y(0.0).normalize_or_zero() * 0.06;
    let at = |f: f32| e + (apex - e) * f + out;
    let side = (foot[1] - foot[0]).normalize_or_zero() * 0.35;
    b.colour = [0.08, 0.06, 0.05, 1.0];
    let (p0, p1) = (at(0.58), at(0.93));
    b.tri(p0 - side, p0 + side, p1, Some(inside));
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
