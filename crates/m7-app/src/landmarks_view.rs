//! The landmarks of the world shown (`landmarks`, `World::landmarks`): each part an entity of its own on its ground,
//! there while the chunk under its foot is shown (`world_view`), so that it comes and goes with its ground.
//!
//! They are not in the bricks' pictures, which keep one normal a triangle and are drawn from their front alone: a
//! landmark's bends are shaded by the normals of its file, and what its file says is seen from both sides is
//! (`landmark_models::Drawn`). A part's meshes are made once, in metres from its foot, however often it stands.

use crate::landmark_models::Drawn;
use crate::landmarks::Standing;
use crate::origin::Rebased;
use crate::world_view::WorldView;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

pub struct LandmarksPlugin;

impl Plugin for LandmarksPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LandmarksView>().add_systems(Update, show.after(crate::world_view::show).in_set(crate::Stage::View));
    }
}

/// A part of a landmark, or what of it is seen from both sides.
#[derive(Component)]
pub struct LandmarkEntity;

/// A thing by where it lies in memory: a part that stands, a model.
type Key = usize;

#[derive(Resource, Default)]
pub struct LandmarksView {
    /// The scene they are of.
    gen: Option<u32>,
    shown: HashMap<Key, Vec<Entity>>,
    /// By model and part: what is seen from its front alone, and what from both sides.
    meshes: HashMap<(Key, usize), [Option<Handle<Mesh>>; 2]>,
    materials: Option<[Handle<StandardMaterial>; 2]>,
}

/// The triangles of `d` that are seen from both sides (`both`), or the others, about the part's foot: x to the model's
/// east, y up, z to its south.
pub(crate) fn mesh_of(d: &Drawn, both: bool) -> Option<Mesh> {
    let corners = || d.double_sided.iter().enumerate().filter(|t| *t.1 == both).flat_map(|t| 3 * t.0..3 * t.0 + 3);
    let turned = |v: &[[f32; 3]]| -> Vec<[f32; 3]> { corners().map(|i| [v[i][0], v[i][1], -v[i][2]]).collect() };
    let colour = |i: usize| {
        let [r, g, b, a] = d.colours[i];
        Color::srgba(r, g, b, a).to_linear().to_f32_array()
    };
    let colours: Vec<[f32; 4]> = corners().map(colour).collect();
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, turned(&d.corners))
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, turned(&d.normals))
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours.clone());
    (!colours.is_empty()).then_some(mesh)
}

/// As the bricks' ground and houses are: colours at the corners, and how rough the world's things are. (A model's own
/// roughness is not carried.)
fn materials(m: &mut Assets<StandardMaterial>) -> [Handle<StandardMaterial>; 2] {
    let one = StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.9, ..default() };
    let both = StandardMaterial { double_sided: true, cull_mode: None, ..one.clone() };
    [m.add(one), m.add(both)]
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn show(mut commands: Commands, sim: Res<crate::SimRes>, world: Res<WorldView>, mut view: ResMut<LandmarksView>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let view = &mut *view;
    let gen = sim.0.world.as_ref().map(|_| sim.0.scene_gen);
    if view.gen != gen {
        for e in view.shown.drain().flat_map(|s| s.1) {
            commands.entity(e).despawn();
        }
        view.meshes.clear();
        view.gen = gen;
    }
    let Some(w) = &sim.0.world else { return };
    let all = w.landmarks();
    let there = |s: &Arc<Standing>| world.chunk_shown(w.frame.cell(s.at.foot[0], s.at.foot[2], crate::world_bake::CHUNK_LEVEL));
    let now: HashMap<Key, &Arc<Standing>> = all.iter().filter(|s| there(s)).map(|s| (Arc::as_ptr(s) as Key, s)).collect();
    view.shown.retain(|k, es| {
        let stays = now.contains_key(k);
        if !stays {
            es.iter().for_each(|e| commands.entity(*e).despawn());
        }
        stays
    });
    for (k, s) in now {
        if view.shown.contains_key(&k) {
            continue;
        }
        let mats = view.materials.get_or_insert_with(|| materials(&mut mats));
        let made = view.meshes.entry((Arc::as_ptr(&s.plan.model) as Key, s.plan.part)).or_insert_with(|| [false, true].map(|both| mesh_of(&s.part().near, both).map(|m| meshes.add(m))));
        let [x, y, z] = s.at.foot;
        let at = Transform::from_translation(crate::origin::to_render(x, y, z)).with_rotation(Quat::from_rotation_y(s.at.turn as f32));
        // (a landmark shades as the houses do: on this level, always, never or near alone)
        let casts = crate::stream::chunk_casts(crate::scenery_view::LAYER_BUILDINGS, crate::quality::current(), crate::sky::enabled());
        let one = |(mesh, mat): (&Option<Handle<Mesh>>, &Handle<StandardMaterial>)| {
            let mut e = commands.spawn((LandmarkEntity, Rebased, Mesh3d(mesh.clone()?), MeshMaterial3d(mat.clone()), at, crate::choice::Brick { casts }));
            if casts == crate::levels::Cast::Never {
                e.insert(bevy::light::NotShadowCaster);
            }
            Some(e.id())
        };
        let es = made.iter().zip(mats.iter()).filter_map(one).collect();
        view.shown.insert(k, es);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::landmarks::tests::country_with_mill;
    use crate::SimRes;
    use bevy::mesh::VertexAttributeValues;

    /// How long a test waits for chunks on a busy machine before it fails [s].
    const WAIT_S: u64 = 60;

    fn corners(m: &Mesh) -> Vec<[f32; 3]> {
        match m.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(p)) => p.clone(),
            _ => panic!("no corners"),
        }
    }

    #[test]
    fn a_surface_seen_from_both_sides_is_drawn_so() {
        let one = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0f32]];
        let d = Drawn { corners: [one, one].concat(), normals: vec![[0.0, 0.6, 0.8]; 6], colours: vec![[0.5, 0.25, 0.125, 1.0]; 6], double_sided: vec![false, true] };
        for both in [false, true] {
            let m = mesh_of(&d, both).unwrap();
            // (z runs to the south, and the triangle is as its file has it: the right-handed way round)
            assert_eq!(corners(&m), [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]]);
            let Some(VertexAttributeValues::Float32x3(n)) = m.attribute(Mesh::ATTRIBUTE_NORMAL) else { panic!() };
            assert_eq!(n[0], [0.0, 0.6, -0.8]);
            let Some(VertexAttributeValues::Float32x4(c)) = m.attribute(Mesh::ATTRIBUTE_COLOR) else { panic!() };
            assert!((c[0][0] - 0.2140).abs() < 1e-3, "{:?}: not linear", c[0]);
        }
        assert!(mesh_of(&Drawn { double_sided: vec![false; 2], ..d }, true).is_none());
        let mut all = Assets::<StandardMaterial>::default();
        let [one, both] = materials(&mut all).map(|h| all.get(&h).unwrap().clone());
        assert!(!one.double_sided && one.cull_mode.is_some() && both.double_sided && both.cull_mode.is_none());
    }

    /// The mill in the made-up country, by its first village: it is there with the chunk under it, where it stands, and
    /// goes with the scene.
    #[test]
    fn a_landmark_is_drawn_with_its_brick() {
        let root = country_with_mill("mill-drawn", [-760.0, 90.0], "Ground", &[]);
        let mut w = World::new();
        let mut sim = crate::road_bricks_tests::in_world(&root, None);
        sim.place(0, &crate::world_folders::VILLAGES[0].to_lowercase()).unwrap();
        crate::lot_brick::tests::settle(&mut sim);
        let world = sim.world.clone().unwrap();
        let [mill] = &world.landmarks()[..] else { panic!("the mill is not read") };
        w.insert_resource(SimRes(sim));
        w.init_resource::<Time>();
        w.init_resource::<WorldView>();
        w.init_resource::<LandmarksView>();
        w.init_resource::<Assets<Mesh>>();
        w.init_resource::<Assets<StandardMaterial>>();
        w.init_resource::<Assets<Image>>();
        w.init_resource::<crate::setts_view::Look>();
        w.init_resource::<crate::telemetry::Rewind>();
        let frame = |w: &mut World| {
            w.run_system_cached(crate::world_view::show).unwrap();
            w.run_system_cached(show).unwrap();
        };
        let there = |w: &mut World| w.query::<(&LandmarkEntity, &Mesh3d, &Transform)>().iter(w).map(|q| (q.1 .0.clone(), *q.2)).collect::<Vec<_>>();
        let chunk = world.frame.cell(mill.at.foot[0], mill.at.foot[2], crate::world_bake::CHUNK_LEVEL);
        let t0 = std::time::Instant::now();
        frame(&mut w);
        assert!(there(&mut w).is_empty(), "before its ground");
        while !w.resource::<WorldView>().chunk_shown(chunk) {
            assert!(t0.elapsed().as_secs() < WAIT_S && there(&mut w).is_empty());
            frame(&mut w);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let [(mesh, at)] = &there(&mut w)[..] else { panic!("one entity") };
        // Its corners in the world are the part's there.
        let drawn = corners(w.resource::<Assets<Mesh>>().get(mesh).unwrap());
        let want = crate::placed::triangles(mill.part(), &mill.at, false).corners;
        assert_eq!(drawn.len(), want.len());
        for (p, q) in drawn.iter().zip(want) {
            let p = crate::origin::to_world(at.transform_point(Vec3::from(*p)));
            assert!((0..3).all(|k| (p[k] - q[k]).abs() < 0.01), "{p:?} for {q:?}");
        }
        // A car is stopped by it, and the scene takes it away.
        w.resource_mut::<SimRes>().0.scene_gen += 1;
        frame(&mut w);
        assert!(there(&mut w).is_empty(), "after its scene");
        std::fs::remove_dir_all(root).unwrap();
    }
}
