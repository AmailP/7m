//! The landmarks of the world shown (`landmarks`, `World::landmarks`): the parts whose feet lie in one chunk are one mesh,
//! there while that chunk is shown (`world_view`), so that they come and go with their ground. (One mesh, since each is a
//! draw of its own, and `low` has few to spare: a castle of five parts took a view of it over its budget.)
//!
//! They are not in the bricks' pictures, which keep one normal a triangle and are drawn from their front alone: a
//! landmark's bends are shaded by the normals of its file, and what its file says is seen from both sides is
//! (`landmark_models::Drawn`).

use crate::landmarks::{chunk_of, Standing};
use crate::placed::Surface;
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

/// The parts of landmarks under one chunk, or what of them is seen from both sides.
#[derive(Component)]
pub struct LandmarkEntity;

#[derive(Resource, Default)]
pub struct LandmarksView {
    /// The scene they are of.
    gen: Option<u32>,
    /// By the chunk's id: the parts, and their entities.
    shown: HashMap<u64, (Vec<Arc<Standing>>, Vec<Entity>)>,
    materials: Option<[Handle<StandardMaterial>; 2]>,
}

/// The triangles of these parts that are seen from both sides (`both`), or the others, from the place `from` of the frame.
fn mesh_of(parts: &[Surface], from: [f64; 3], both: bool) -> Option<Mesh> {
    let corners = || parts.iter().flat_map(|d| d.double_sided.iter().enumerate().filter(|t| *t.1 == both).flat_map(|t| 3 * t.0..3 * t.0 + 3).map(move |i| (d, i)));
    let colour = |(d, i): (&Surface, usize)| {
        let [r, g, b, a] = d.colours[i];
        Color::srgba(r, g, b, a).to_linear().to_f32_array()
    };
    let place = |(d, i): (&Surface, usize)| [0, 1, 2].map(|k| (d.corners[i][k] - from[k]) as f32);
    let colours: Vec<[f32; 4]> = corners().map(colour).collect();
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, corners().map(place).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, corners().map(|(d, i)| d.normals[i]).collect::<Vec<_>>())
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
        for e in view.shown.drain().flat_map(|s| s.1 .1) {
            commands.entity(e).despawn();
        }
        view.gen = gen;
    }
    let Some(w) = &sim.0.world else { return };
    let all = w.landmarks();
    let mut now: HashMap<u64, Vec<Arc<Standing>>> = HashMap::new();
    for s in all {
        let c = chunk_of(&w.frame, &s.at);
        if world.chunk_shown(c) {
            now.entry(c.id()).or_default().push(s);
        }
    }
    let same = |a: &[Arc<Standing>], b: &[Arc<Standing>]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b));
    view.shown.retain(|c, (parts, es)| {
        let stays = now.get(c).is_some_and(|n| same(parts, n));
        if !stays {
            es.iter().for_each(|e| commands.entity(*e).despawn());
        }
        stays
    });
    for (c, parts) in now {
        if view.shown.contains_key(&c) {
            continue;
        }
        let mats = view.materials.get_or_insert_with(|| materials(&mut mats));
        let from = parts[0].at.foot;
        let drawn: Vec<Surface> = parts.iter().map(|s| crate::placed::triangles(s.part(), &s.at, false)).collect();
        let at = Transform::from_translation(crate::origin::to_render(from[0], from[1], from[2]));
        // (a landmark shades as the houses do: on this level, always, never or near alone)
        let casts = crate::stream::chunk_casts(crate::scenery_view::LAYER_BUILDINGS, crate::quality::current(), crate::sky::enabled());
        let one = |(both, mat): (bool, &Handle<StandardMaterial>)| {
            let mesh = meshes.add(mesh_of(&drawn, from, both)?);
            let mut e = commands.spawn((LandmarkEntity, Rebased, Mesh3d(mesh), MeshMaterial3d(mat.clone()), at, crate::choice::Brick { casts }));
            if casts == crate::levels::Cast::Never {
                e.insert(bevy::light::NotShadowCaster);
            }
            Some(e.id())
        };
        let es = [false, true].into_iter().zip(mats.iter()).filter_map(one).collect();
        view.shown.insert(c, (parts, es));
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
        let there = one.map(|p: [f32; 3]| [70_000.0 + p[0] as f64, 200.0 + p[1] as f64, p[2] as f64 - 13_000.0]);
        let d = Surface { corners: [there, there].concat(), normals: vec![[0.0, 0.6, 0.8]; 6], colours: vec![[0.5, 0.25, 0.125, 1.0]; 6], double_sided: vec![false, true] };
        for both in [false, true] {
            let m = mesh_of(std::slice::from_ref(&d), [70_000.0, 200.0, -13_000.0], both).unwrap();
            assert_eq!(corners(&m), one);
            let Some(VertexAttributeValues::Float32x3(n)) = m.attribute(Mesh::ATTRIBUTE_NORMAL) else { panic!() };
            assert_eq!(n[0], [0.0, 0.6, 0.8]);
            let Some(VertexAttributeValues::Float32x4(c)) = m.attribute(Mesh::ATTRIBUTE_COLOR) else { panic!() };
            assert!((c[0][0] - 0.2140).abs() < 1e-3, "{:?}: not linear", c[0]);
        }
        assert!(mesh_of(&[Surface { double_sided: vec![false; 2], ..d }], [0.0; 3], true).is_none());
        let mut all = Assets::<StandardMaterial>::default();
        let [one, both] = materials(&mut all).map(|h| all.get(&h).unwrap().clone());
        assert!(!one.double_sided && one.cull_mode.is_some() && both.double_sided && both.cull_mode.is_none());
    }

    /// Two mills in the made-up country, by its first village: they are there with the chunk under them, where they stand, as one
    /// mesh, and go with the scene.
    #[test]
    fn a_landmark_is_drawn_with_its_brick() {
        let root = country_with_mill("mill-drawn", [-760.0, 90.0], "Ground", &[]);
        // (and a second one 12 m beside it, turned another way: both feet are in one chunk)
        let places = [([-760.0, 90.0], 30.0), ([-748.0, 90.0], 75.0)].map(|(d, turn)| {
            let at = crate::landmarks::tests::latlon(d);
            format!("(label: \"a mill\", model: \"mill\", parts: [(node: \"walls\", at: ({:.9}, {:.9}), heading_deg: {turn:.1})])", at[0], at[1])
        });
        std::fs::write(root.join("overrides/open/mill.ron"), format!("(drawn_from: \"a test\", places: [{}])", places.join(", "))).unwrap();
        m7_scene::overrides::write_lists(&root.join("overrides")).unwrap();
        let mut w = World::new();
        let mut sim = crate::road_bricks_tests::in_world(&root, None);
        sim.place(0, &crate::world_folders::VILLAGES[0].to_lowercase()).unwrap();
        crate::lot_brick::tests::settle(&mut sim);
        let world = sim.world.clone().unwrap();
        let mills = world.landmarks();
        let [mill, other] = &mills[..] else { panic!("{} mills", mills.len()) };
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
        let chunk = chunk_of(&world.frame, &mill.at);
        let t0 = std::time::Instant::now();
        frame(&mut w);
        assert!(there(&mut w).is_empty(), "before its ground");
        while !w.resource::<WorldView>().chunk_shown(chunk) {
            assert!(t0.elapsed().as_secs() < WAIT_S && there(&mut w).is_empty());
            frame(&mut w);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(chunk_of(&world.frame, &other.at), chunk);
        let [(mesh, at)] = &there(&mut w)[..] else { panic!("{} entities", there(&mut w).len()) };
        // Its corners in the world are the parts' there.
        let drawn = corners(w.resource::<Assets<Mesh>>().get(mesh).unwrap());
        let want: Vec<_> = [mill, other].iter().flat_map(|m| crate::placed::triangles(m.part(), &m.at, false).corners).collect();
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
