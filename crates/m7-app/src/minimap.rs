//! The minimap: each player's view (`views`) from straight above their car, its heading up,
//! in flat light, in a small picture in their HUD (`hud`, which lays the car's arrow over
//! it, `instruments` the compass, `start_arrow` the starts' dots). U or the D-pad's right
//! steps it for the session: near, wide, off. It is off on the touch layer, whose buttons
//! hold its corner, and for cameras that do not go with the car, and is not built for the
//! hole detector.

use crate::camera::{shown_car, MainCamera};
use crate::views::{spawn_view, Follows, Light, Picture, Place, Profile, ViewId, Views};
use bevy::camera::ScalingMode;
use bevy::prelude::*;

/// The ground shown from edge to edge [m] (choices): near, the next bend or two of the
/// coast road; wide, the road ahead and the hills about it; off.
const SPANS: [Option<f32>; 3] = [Some(400.0), Some(1200.0), None];
/// The view's height over the car [m]: low, since the distances to which details are drawn
/// count from it. It draws 1500 m above itself too, so that a higher hill is whole, and as
/// far below the car, down to the sea from any road.
const HEIGHT: f32 = 300.0;
const REACH: f32 = 1500.0;
/// Redrawn 20 times a second (a choice: the car moves under 2 px between two at 200 km/h).
const PROFILE: Profile = Profile {
    light: Light::Flat,
    place: Place::Picture { rate: Some(20.0) },
};

/// What a player's minimap shows: a place in `SPANS`.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct MinimapMode(usize);

impl MinimapMode {
    /// On to the next: near, wide, off, and round.
    pub fn step(&mut self) {
        self.0 = (self.0 + 1) % SPANS.len();
    }
}

pub struct MinimapPlugin;

impl Plugin for MinimapPlugin {
    fn build(&self, app: &mut App) {
        if crate::world::hole_check() == 0 {
            app.add_systems(PreStartup, spawn.after(crate::camera::spawn_views))
                .add_systems(
                    Update,
                    look.in_set(crate::Stage::Camera)
                        .before(crate::views::draw_pictures),
                );
        }
    }
}

fn spawn(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    players: Query<(&ViewId, &Follows), With<MainCamera>>,
) {
    for (id, follows) in &players {
        let (_, mut map) = spawn_view(&mut commands, &mut images, (*id, *follows), PROFILE);
        map.insert(MinimapMode::default());
    }
}

/// Every map looks down on its car, at its mode's span.
fn look(
    (sim, rewind): (Res<crate::SimRes>, Res<crate::replay::Rewind>),
    touch: Option<Res<crate::touch_view::TouchMode>>,
    players: Views,
    mut maps: Query<(&ViewId, &Follows, &MinimapMode, &mut Picture)>,
) {
    let touch = touch.is_some_and(|t| t.enabled);
    for (id, follows, mode, mut map) in &mut maps {
        let span = SPANS[mode.0].filter(|_| !touch && players.with_car(*id));
        map.show = span.map(|span| {
            let (car, _) = shown_car(&sim.0, &rewind, follows.car);
            (above(&car), lens(span))
        });
    }
}

/// Straight above the car `car`, its heading up.
fn above(car: &Transform) -> Transform {
    let heading = (car.rotation * Vec3::X).with_y(0.0).normalize_or(Vec3::X);
    Transform::from_translation(car.translation + Vec3::Y * HEIGHT)
        .looking_at(car.translation, heading)
}

fn lens(span: f32) -> Projection {
    Projection::Orthographic(OrthographicProjection {
        near: -REACH,
        far: HEIGHT + REACH,
        scaling_mode: ScalingMode::FixedVertical {
            viewport_height: span,
        },
        ..OrthographicProjection::default_3d()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Straight above the car, its heading up the picture and its right to the right.
    #[test]
    fn the_map_is_heading_up_over_the_car() {
        for deg in [0.0f32, 37.0, 90.0, 180.0, -120.0] {
            let yaw = Quat::from_rotation_y(deg.to_radians());
            let car = Transform::from_xyz(10.0, 5.0, -3.0)
                .with_rotation(yaw * Quat::from_rotation_z(0.1));
            let at = above(&car);
            assert!((at.translation - (car.translation + Vec3::Y * HEIGHT)).length() < 1e-3);
            assert!((at.forward().as_vec3() - Vec3::NEG_Y).length() < 1e-5);
            assert!((at.up().as_vec3() - yaw * Vec3::X).length() < 1e-4, "{deg}");
            assert!(
                (at.right().as_vec3() - yaw * Vec3::Z).length() < 1e-4,
                "{deg}"
            );
        }
    }

    /// Every player's map looks from above their car at its own mode's span, and the third
    /// step is off.
    #[test]
    fn every_player_has_a_map_with_a_mode_of_its_own() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        w.init_resource::<Assets<Image>>();
        w.insert_resource(crate::SimRes(crate::sim::Sim::new()));
        w.insert_resource(crate::replay::Rewind::default());
        let n = crate::views::MAX;
        for k in 0..n {
            w.spawn((MainCamera, ViewId(k)));
        }
        w.run_system_once(spawn).unwrap();
        for (v, mut m) in w.query::<(&ViewId, &mut MinimapMode)>().iter_mut(&mut w) {
            (0..v.0).for_each(|_| m.step());
        }
        w.run_system_once(look).unwrap();
        let mut maps = w.query::<(&ViewId, &Picture)>();
        assert_eq!(maps.iter(&w).count(), n);
        for (v, map) in maps.iter(&w) {
            let across = map.show.as_ref().map(|(_, lens)| match lens {
                Projection::Orthographic(OrthographicProjection {
                    scaling_mode: ScalingMode::FixedVertical { viewport_height },
                    ..
                }) => *viewport_height,
                other => panic!("{other:?}"),
            });
            assert_eq!(across, [Some(400.0), Some(1200.0), None][v.0 % 3], "{v:?}");
        }
        // Not with a camera that stands still, nor on the touch layer.
        for mut cam in w.query::<&mut crate::camera::CamState>().iter_mut(&mut w) {
            cam.car_eye = Some((Vec3::ZERO, Vec3::X, 60.0));
        }
        w.run_system_once(look).unwrap();
        assert!(maps.iter(&w).all(|(_, map)| map.show.is_none()));
    }
}
