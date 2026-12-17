//! The sky of the real day (desktop builds): the sun placed for the shown time at the
//! scene's latitude and longitude (`solar`, `sky_clock`), and Bevy's atmosphere (Hillaire
//! 2020: scattering computed on the GPU) colouring the sky, the sunlight and the far
//! terrain from it. The exposure follows the scene as a camera's light meter does.
//!
//! The browser build, iOS and the hole detector keep the painted midday dome, fill light,
//! ambient light and fog of `world.rs` (`enabled()` false).

use crate::sky_clock::{now_unix, SkyClock};
use crate::solar::{sun_dir, sun_position, SunPos};
use crate::SimRes;
use bevy::prelude::*;

/// Where the parking lot is (it has no map of its own): the tusa-cefalu scene's origin,
/// `origin_latlon` of the baked scene (scenes-2) [deg].
pub const LOT_PLACE: [f64; 2] = [38.02, 14.137];

/// Until there is night lighting, the light and the sky go no darker than at this sun
/// elevation, the end of civil twilight [deg]: after dusk the scene stays drivable in a deep
/// blue. A stand-in, not the real night (manual: "Time of day").
pub const TWILIGHT_FLOOR_DEG: f64 = -6.0;

/// Reflected-light meter calibration: a meter makes the scene's average a mid grey of
/// 18 % (log2 0.18 = -2.47 stops below a luminance of one). (Camera practice: the K = 12.5
/// meter constant; the spike's hand-set exposures, EV100 14 at noon and 9.5 at dusk, were
/// the check.)
const METER_STOPS: f32 = -2.47;

/// Whether this build and run use the real sky.
pub fn enabled() -> bool {
    enabled_for(
        crate::world::hole_check(),
        cfg!(target_arch = "wasm32"),
        cfg!(target_os = "ios"),
    )
}

/// `enabled`'s rule: not with the hole detector on (its magenta below the horizon is the
/// clear colour the atmosphere would cover), not in the browser (WebGL2 has no compute
/// shaders), not on iOS (no place for the time shift in the touch menu yet).
pub fn enabled_for(hole_check: u8, wasm: bool, ios: bool) -> bool {
    hole_check == 0 && !wasm && !ios
}

/// The place the sky is computed for: latitude, longitude [deg, east positive].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub lat: f64,
    pub lon: f64,
}

impl Default for Place {
    fn default() -> Self {
        Place {
            lat: LOT_PLACE[0],
            lon: LOT_PLACE[1],
        }
    }
}

/// The sun the light and the sky use: the true one, its elevation held at the twilight
/// floor after dusk (the azimuth stays true).
pub fn lit_sun(p: SunPos) -> SunPos {
    SunPos {
        elevation_deg: p.elevation_deg.max(TWILIGHT_FLOOR_DEG),
        azimuth_deg: p.azimuth_deg,
    }
}

/// The wall clock as the sky reads it (a resource so tests can set it).
#[derive(Resource, Clone, Copy)]
pub struct WallClock(pub fn() -> f64);

pub struct SkyPlugin;

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        if !enabled() {
            return;
        }
        app.add_plugins(bevy::post_process::auto_exposure::AutoExposurePlugin)
            .init_resource::<Place>()
            .insert_resource(WallClock(now_unix))
            .add_systems(Startup, spawn_atmosphere)
            .add_systems(
                Update,
                (follow_place, update_sun, dress_camera, dress_overlays)
                    .chain()
                    .after(crate::Stage::View),
            );
    }
}

fn spawn_atmosphere(
    mut commands: Commands,
    mut media: ResMut<Assets<bevy::light::atmosphere::ScatteringMedium>>,
) {
    // Earth's radius and air: Rayleigh and Mie scattering with 8 km and 1.2 km scale heights
    // (Bevy's `ScatteringMedium::earth`, after Hillaire 2020).
    let medium = media.add(bevy::light::atmosphere::ScatteringMedium::default());
    commands.spawn(bevy::light::Atmosphere::earth(medium));
}

/// The scene's place: the road scene's map origin, the lot's `LOT_PLACE`.
pub fn follow_place(sim: Res<SimRes>, mut place: ResMut<Place>) {
    let p = match &sim.0.road {
        Some(road) => Place {
            lat: road.scene.origin_latlon[0],
            lon: road.scene.origin_latlon[1],
        },
        None => Place::default(),
    };
    if *place != p {
        *place = p;
    }
}

/// Point the sun (the shadow-casting light) from where the sun stands at the shown time.
pub fn update_sun(
    clock: Res<SkyClock>,
    wall: Res<WallClock>,
    place: Res<Place>,
    mut suns: Query<&mut Transform, (With<DirectionalLight>, Without<crate::world::SkyFill>)>,
) {
    let p = lit_sun(sun_position(clock.shown((wall.0)()), place.lat, place.lon));
    let d = Vec3::from_array(sun_dir(p));
    for mut t in &mut suns {
        let want = Transform::default().looking_to(-d, Vec3::Y);
        if t.rotation != want.rotation {
            t.rotation = want.rotation;
        }
    }
}

/// The 3D camera's part of the sky: high dynamic range, the atmosphere and its light on the
/// scene, the metered exposure (no distance fog: the atmosphere's aerial perspective
/// replaces it).
fn dress_camera(
    mut commands: Commands,
    cams: Query<Entity, Added<crate::camera::MainCamera>>,
    mut curves: ResMut<Assets<bevy::post_process::auto_exposure::AutoExposureCompensationCurve>>,
) {
    use bevy::post_process::auto_exposure::{AutoExposure, AutoExposureCompensationCurve};
    for cam in &cams {
        let flat = AutoExposureCompensationCurve::from_curve(
            bevy::curve::cubic_splines::LinearSpline::new([
                Vec2::new(-16.0, METER_STOPS),
                Vec2::new(16.0, METER_STOPS),
            ]),
        )
        .expect("a flat line is a valid curve");
        commands.entity(cam).remove::<DistanceFog>().insert((
            bevy::camera::Hdr,
            bevy::pbr::AtmosphereSettings::default(),
            bevy::light::AtmosphereEnvironmentMapLight::default(),
            bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
            AutoExposure {
                compensation_curve: curves.add(flat),
                ..default()
            },
        ));
    }
}

/// The HUD's and the panels' cameras draw in high dynamic range too: cameras on one
/// target share their picture only when they agree on it, and at full quality the 3D
/// camera draws straight into the window under them. (Otherwise the overlays keep their
/// own picture, never cleared, over a black scene.)
#[allow(clippy::type_complexity)]
fn dress_overlays(
    mut commands: Commands,
    cams: Query<
        Entity,
        (
            Or<(With<crate::camera::HudCamera>, With<bevy_egui::PrimaryEguiContext>)>,
            Without<bevy::camera::Hdr>,
        ),
    >,
) {
    for cam in &cams {
        commands.entity(cam).insert(bevy::camera::Hdr);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solar::unix_from_local;

    #[test]
    fn floor_keeps_azimuth() {
        let p = lit_sun(SunPos {
            elevation_deg: -40.0,
            azimuth_deg: 10.0,
        });
        assert_eq!(p.elevation_deg, -6.0);
        assert_eq!(p.azimuth_deg, 10.0);
        let q = lit_sun(SunPos {
            elevation_deg: 20.0,
            azimuth_deg: 180.0,
        });
        assert_eq!(q.elevation_deg, 20.0);
    }

    #[test]
    fn hole_check_and_platforms_disable_the_atmosphere() {
        assert!(enabled_for(0, false, false));
        assert!(!enabled_for(1, false, false));
        assert!(!enabled_for(3, false, false));
        assert!(!enabled_for(0, true, false));
        assert!(!enabled_for(0, false, true));
    }

    fn forward(world: &mut World) -> Vec3 {
        let mut q = world.query_filtered::<&Transform, With<DirectionalLight>>();
        q.single(world).unwrap().forward().as_vec3()
    }

    #[test]
    fn sun_follows_the_clock_and_the_place() {
        let noon = unix_from_local(2026, 12, 17, 12, 6);
        let mut world = World::new();
        world.insert_resource(SkyClock::tool_run(Some(noon)));
        world.insert_resource(WallClock(|| 0.0));
        world.insert_resource(Place::default());
        world.spawn((DirectionalLight::default(), Transform::default()));
        let mut run = |w: &mut World| {
            let id = w.register_system(update_sun);
            w.run_system(id).unwrap();
        };
        run(&mut world);
        let want = Vec3::from_array(sun_dir(sun_position(noon, LOT_PLACE[0], LOT_PLACE[1])));
        assert!((forward(&mut world) + want).length() < 1e-4);
        // 02:00: the sun far below, held at the twilight floor (true azimuth)
        world.insert_resource(SkyClock::tool_run(Some(unix_from_local(
            2026, 12, 17, 2, 0,
        ))));
        run(&mut world);
        let f = forward(&mut world);
        assert!(f.is_finite());
        assert!((f.y - (6f32).to_radians().sin()).abs() < 1e-4, "{f:?}");
        // another place, another sun
        world.insert_resource(SkyClock::tool_run(Some(noon)));
        world.insert_resource(Place {
            lat: 45.0,
            lon: 7.0,
        });
        run(&mut world);
        assert!((forward(&mut world) + want).length() > 1e-3);
    }
}
