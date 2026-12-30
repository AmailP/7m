//! A file of the overrides (`overrides`) that changes while the game runs is read again: in the folder of
//! the set that is driven, or in the one given with `--overrides DIR`. A zip and an address do not
//! change under a run. Native builds only.
//!
//! Once a second the names, the sizes and the modification times of the folder's files are compared
//! with those of the last reading. What reads is taken in, and the chunks shown are read again, each staying until
//! the new one is there (`world_view`, by `overrides::generation`); the ground from far is built again only where its
//! colours changed (`Pictures::renew`). That holds for the trees' models and for the ground's colours by area: a place, its
//! model, what goes for it or a kind of ground is read at the next start (`overrides::late`). A file that does not read keeps what is there and is said
//! once: it is tried again when the folder changes again.

use crate::{overrides, SimRes};
use bevy::prelude::*;

pub fn install(app: &mut App) {
    app.init_resource::<Watch>().add_systems(Update, watch);
}

#[derive(Resource, Default)]
pub(crate) struct Watch {
    next_look: f64,
}

pub(crate) fn watch(mut w: ResMut<Watch>, sim: Res<SimRes>, time: Res<Time<Real>>) {
    let now = time.elapsed_secs_f64();
    let Some(world) = sim.0.world.as_ref().filter(|_| now >= w.next_look) else {
        return;
    };
    w.next_look = now + 1.0;
    let Some(folder) = overrides::folder_of(&world.root) else {
        return;
    };
    if !overrides::changed(&world.root) {
        return;
    }
    for f in overrides::late(&world.root) {
        info!("overrides: {f} changed: read at the next start");
    }
    match overrides::look_again(&world.root) {
        Ok(true) => info!("overrides: {} changed: read again", folder.display()),
        Ok(false) => {}
        Err(e) => warn!(
            "overrides: {}: {e}: what was read of it before stays",
            folder.display()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overrides::tests::{round_model, wooded};
    use crate::world_view::{ViewEntity, WorldView};
    use bevy::mesh::VertexAttributeValues;

    /// How long a test waits for chunks on a busy machine before it fails [s].
    const WAIT_S: u64 = 60;

    /// A model changed under a world whose car stands still: the chunks shown are read again and have the new one, and
    /// each stays shown until then; a file that breaks after that changes nothing.
    #[test]
    fn a_changed_model_is_drawn_while_the_game_runs() {
        let root = wooded("watched");
        round_model(&root, [0.8, 0.0, 0.8, 1.0]);
        let mut w = World::new();
        // (at the village by the road, among the trees)
        let mut sim = crate::road_bricks_tests::in_world(&root, None);
        sim.place(0, &crate::world_folders::VILLAGES[0].to_lowercase())
            .unwrap();
        let t0 = std::time::Instant::now();
        while sim.world_place.is_some() || sim.world_hold {
            assert!(
                t0.elapsed().as_secs() < WAIT_S,
                "the ground there was not read"
            );
            sim.advance(0.0, &Default::default());
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        w.insert_resource(SimRes(sim));
        w.init_resource::<Time>();
        w.init_resource::<Time<Real>>();
        w.init_resource::<WorldView>();
        w.init_resource::<Watch>();
        w.init_resource::<Assets<Mesh>>();
        w.init_resource::<Assets<StandardMaterial>>();
        w.init_resource::<Assets<Image>>();
        w.init_resource::<crate::setts_view::Look>();
        w.init_resource::<crate::telemetry::Rewind>();
        // Whether a corner is of the first model's colour, or of the second's.
        let red = |c: &[f32; 4]| c[0] > 0.3 && c[1] == 0.0 && c[0] == c[2];
        let blue = |c: &[f32; 4]| c[2] > 0.3 && c[0] == 0.0 && c[1] == 0.0;
        let count = |w: &mut World, of: &dyn Fn(&[f32; 4]) -> bool| -> usize {
            let shown: Vec<Handle<Mesh>> = w
                .query_filtered::<&Mesh3d, With<ViewEntity>>()
                .iter(w)
                .map(|m| m.0.clone())
                .collect();
            let meshes = w.resource::<Assets<Mesh>>();
            let colours = shown.iter().filter_map(|h| {
                match meshes.get(h)?.attribute(Mesh::ATTRIBUTE_COLOR) {
                    Some(VertexAttributeValues::Float32x4(c)) => {
                        Some(c.iter().filter(|c| of(c)).count())
                    }
                    _ => None,
                }
            });
            colours.sum()
        };
        let until = |w: &mut World, what: &str, done: &dyn Fn(&mut World) -> bool| {
            let t0 = std::time::Instant::now();
            while !done(w) {
                assert!(
                    t0.elapsed().as_secs() < WAIT_S,
                    "{what}: {} chunks shown",
                    w.resource::<WorldView>().shown()
                );
                w.run_system_cached(crate::world_view::show).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        };
        until(&mut w, "the first model is not drawn", &|w| {
            count(w, &red) > 0
        });
        assert_eq!(count(&mut w, &blue), 0);
        // (a second goes by between two looks)
        let look = |w: &mut World| {
            w.resource_mut::<Time<Real>>()
                .update_with_duration(std::time::Duration::from_millis(1100));
            w.run_system_cached(watch).unwrap();
        };
        let drawn = |w: &World| w.resource::<WorldView>().shown();
        // (another test's set may change meanwhile: the count is every set's)
        let before = overrides::generation();
        look(&mut w);
        w.run_system_cached(crate::world_view::show).unwrap();
        assert!(
            drawn(&w) > 0 || overrides::generation() != before,
            "nothing changed, and the chunks went"
        );
        // (all that is to be shown is, before the model changes)
        until(&mut w, "the chunks are not all shown", &|w| {
            w.resource::<WorldView>().all_shown()
        });
        let all = drawn(&w);
        round_model(&root, [0.0, 0.0, 0.8, 1.0]);
        look(&mut w);
        until(&mut w, "the second model is not drawn", &|w| {
            assert_eq!(drawn(w), all, "a chunk went before the new one was there");
            count(w, &blue) > 0 && count(w, &red) == 0
        });
        std::fs::write(root.join("overrides/ours/models/round.glb"), "no model").unwrap();
        look(&mut w);
        w.run_system_cached(crate::world_view::show).unwrap();
        until(&mut w, "a broken file took the model away", &|w| {
            count(w, &blue) > 0
        });
        assert_eq!(count(&mut w, &red), 0);
        std::fs::remove_dir_all(root).unwrap();
    }
}
