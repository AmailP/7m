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

/// Until there is night lighting, the light and the sky go no darker than at this sun
/// elevation, the end of civil twilight [deg]: after dusk the scene stays drivable in a deep
/// blue. A stand-in, not the real night (manual: "Time of day").
pub const TWILIGHT_FLOOR_DEG: f64 = -6.0;

/// Reflected-light meter calibration: a meter makes the scene's average a mid grey of
/// 18 % (log2 0.18 = -2.47 stops below a luminance of one). (Camera practice: the K = 12.5
/// meter constant; the spike's hand-set exposures, EV100 14 at noon and 9.5 at dusk, were
/// the check.)
const METER_STOPS: f32 = -2.47;

/// The camera's base exposure [EV100]: the sunny-16 rule's daylight exposure (photographic
/// practice: f/16 at 1/ISO s in full sun is EV100 15; Bevy's `EV100_SUNLIGHT`). It scales
/// the light before the meter and the glow see it: a white surface in full sun comes out
/// within a stop or two of 1, the level the glow's firefly filter and Bevy's bloom are made
/// for, and the sun's disc (about 1.9e9 cd/m2 above the air) stays below the half-float
/// picture's limit (65 504; test `sun_disc_fits_the_half_float_picture`). At Bevy's
/// default, EV100 9.7, the disc overflowed it and the sky was above the filter's knee, so
/// the sun could not stand out. The meter (`AutoExposure`) corrects from here, so once it
/// has settled the lit scene, the sky and the sun look as at Bevy's default; unlit
/// materials (the tunnel lamps, the cup cabin's shift lamps) are not scaled by the
/// exposure and come out 5.3 stops brighter than at Bevy's default (still below their
/// painted-sky brightness at noon). The skid marks are drawn lit here (`effects.rs`).
const BASE_EV100: f32 = bevy::camera::Exposure::EV100_SUNLIGHT;

/// Bevy's default base exposure (`Exposure::default()`, the Blender value) [EV100], which
/// the meter's histogram range (-8 to +8 stops) was set around.
const BEVY_EV100: f32 = bevy::camera::Exposure::EV100_BLENDER;

/// The glow of bright light scattered in the eye or the lens (bloom): a fraction of every
/// pixel's light spread around it, energy-conserving and with no threshold, so only light
/// far brighter than its surroundings shows a halo: the sun, tens of thousands of times
/// brighter than a white wall, and its glints. An estimate, chosen by looking (0, 0.05 and
/// 0.1 compared at the sun and on the noon road): at 0.1 the sun reads as a sun, white road
/// lines and the car show no halo, and the picture darkens by about 5 % (the share of light
/// the glow moves). Bevy's `NATURAL` uses 0.15.
const GLOW: f32 = 0.1;

/// Whether this build and run can draw the real sky.
pub fn supported() -> bool {
    enabled_for(
        crate::world::hole_check(),
        cfg!(target_arch = "wasm32"),
        cfg!(target_os = "ios"),
    )
}

/// The painted sky asked for where the real one could be drawn: the `low` preset
/// (`quality::apply`, `set_painted`). Low is for old integrated graphics, whose frame is
/// bound by per-pixel work: the real sky costs every pixel an HDR target, the atmosphere's
/// sky and aerial perspective, its environment light, and the exposure meter, the bloom
/// and the tone mapping passes after it; the painted sky (the web and iPad builds' look)
/// is a dome, a fixed midday sun without shadows, the light it throws back, ambient light
/// and distance fog, in an 8-bit target.
static PAINTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Ask for the painted sky (`true`) or the real one where supported.
pub fn set_painted(painted: bool) {
    PAINTED.store(painted, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the real sky is drawn now: supported, and not switched off by the preset.
pub fn enabled() -> bool {
    supported() && !PAINTED.load(std::sync::atomic::Ordering::Relaxed)
}

/// `enabled`'s rule: not with the hole detector on (its magenta below the horizon is the
/// clear colour the atmosphere would cover), not in the browser (WebGL2 has no compute
/// shaders), not on iOS (no place for the time shift in the touch menu yet).
pub fn enabled_for(hole_check: u8, wasm: bool, ios: bool) -> bool {
    hole_check == 0 && !wasm && !ios
}

/// The place the sky is computed for: latitude, longitude [deg, east positive].
///
/// The default is no place: where no set of scene bricks says where the ground is, the sun
/// stands as over the zero of both, so that there is a day and a night (`is_known`).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub lat: f64,
    pub lon: f64,
}

impl Place {
    /// Whether it was read from a set.
    pub fn is_known(&self) -> bool {
        *self != Place::default()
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
        if !supported() {
            return;
        }
        // (The camera's dress and the atmosphere follow `enabled`: `world::switch_sky`.)
        app.add_plugins(bevy::post_process::auto_exposure::AutoExposurePlugin)
            .init_resource::<Place>()
            .insert_resource(WallClock(now_unix))
            .add_systems(
                Update,
                // (the place always: the drawer's time row reads it on `low` too)
                (follow_place, update_sun.run_if(enabled))
                    .chain()
                    .after(crate::Stage::View),
            );
    }
}

/// The atmosphere's entity (`dress`, `undress`).
#[derive(Component)]
pub struct Air;

/// Put the real sky on: the atmosphere and the 3D cameras' high dynamic range, sky
/// light, metered exposure and glow (`world::switch_sky`).
pub fn dress(
    commands: &mut Commands,
    cams: impl Iterator<Item = Entity>,
    media: &mut Assets<bevy::light::atmosphere::ScatteringMedium>,
    curves: &mut Assets<bevy::post_process::auto_exposure::AutoExposureCompensationCurve>,
) {
    // Earth's radius and air: Rayleigh and Mie scattering with 8 km and 1.2 km scale heights
    // (Bevy's `ScatteringMedium::earth`, after Hillaire 2020).
    let medium = media.add(bevy::light::atmosphere::ScatteringMedium::default());
    commands.spawn((Air, bevy::light::Atmosphere::earth(medium)));
    for cam in cams {
        dress_camera(commands, cam, curves);
    }
}

/// Take the real sky off again (`dress`): the cameras keep only what the painted sky uses.
pub fn undress(
    commands: &mut Commands,
    cams: impl Iterator<Item = Entity>,
    air: impl Iterator<Item = Entity>,
) {
    for e in air {
        commands.entity(e).despawn();
    }
    for cam in cams {
        commands.entity(cam).remove::<(
            bevy::camera::Hdr,
            bevy::pbr::AtmosphereSettings,
            bevy::light::AtmosphereEnvironmentMapLight,
            bevy::post_process::auto_exposure::AutoExposure,
            bevy::camera::Exposure,
            bevy::post_process::bloom::Bloom,
        )>();
    }
}

/// The atmosphere's entities (`world::switch_sky`).
pub type AirQuery<'w, 's> = Query<'w, 's, Entity, With<Air>>;

/// The scene's place: the world's area's; on the lot built in, where this run's set of bricks
/// has the lot stand (`about::lot`), and with no such set none.
pub fn follow_place(sim: Res<SimRes>, mut place: ResMut<Place>) {
    let p = place_of(sim.0.world.as_ref().map(|w| w.directory.origin_latlon), crate::about::lot);
    if *place != p {
        *place = p;
    }
}

fn place_of(world: Option<[f64; 2]>, lot: impl FnOnce() -> Option<[f64; 2]>) -> Place {
    world.or_else(lot).map_or_else(Place::default, |[lat, lon]| Place { lat, lon })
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

/// A 3D camera's part of the sky: high dynamic range, the atmosphere and its light on the
/// scene, the metered exposure, the glow round the sun (no distance fog: the atmosphere's
/// aerial perspective replaces it). The glow is drawn before the HUD, so its text and
/// panels never glow.
fn dress_camera(
    commands: &mut Commands,
    cam: Entity,
    curves: &mut Assets<bevy::post_process::auto_exposure::AutoExposureCompensationCurve>,
) {
    use bevy::post_process::auto_exposure::{AutoExposure, AutoExposureCompensationCurve};
    // (the meter's ranges move with the base exposure, so it meters as at Bevy's)
    let shift = BASE_EV100 - BEVY_EV100;
    let flat =
        AutoExposureCompensationCurve::from_curve(bevy::curve::cubic_splines::LinearSpline::new([
            Vec2::new(-16.0 - shift, METER_STOPS),
            Vec2::new(16.0 - shift, METER_STOPS),
        ]))
        .expect("a flat line is a valid curve");
    commands.entity(cam).remove::<DistanceFog>().insert((
        bevy::camera::Hdr,
        bevy::pbr::AtmosphereSettings::default(),
        bevy::light::AtmosphereEnvironmentMapLight::default(),
        bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
        AutoExposure {
            compensation_curve: curves.add(flat),
            range: (-8.0 - shift)..=(8.0 - shift),
            ..default()
        },
        bevy::camera::Exposure { ev100: BASE_EV100 },
        bevy::post_process::bloom::Bloom {
            intensity: GLOW,
            ..bevy::post_process::bloom::Bloom::NATURAL
        },
    ));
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

    /// The sun's disc above the air (all of `RAW_SUNLIGHT` over Bevy's half-degree disc),
    /// scaled by the base exposure, fits a half-float pixel (about 48 600 of 65 504; the air
    /// takes a quarter or more of it before it reaches the ground).
    #[test]
    fn sun_disc_fits_the_half_float_picture() {
        let half = bevy::light::SunDisk::EARTH.angular_size as f64 / 2.0;
        let solid = 2.0 * std::f64::consts::PI * (1.0 - half.cos());
        let nits = bevy::light::light_consts::lux::RAW_SUNLIGHT as f64 / solid;
        let px = nits * bevy::camera::Exposure { ev100: BASE_EV100 }.exposure() as f64;
        assert!(px < 65504.0, "{px}");
    }

    #[test]
    fn meter_range_set_round_bevys_base_exposure() {
        assert_eq!(BEVY_EV100, bevy::camera::Exposure::default().ev100);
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
        let at = Place { lat: 41.0, lon: 12.0 };
        world.insert_resource(at);
        world.spawn((DirectionalLight::default(), Transform::default()));
        let run = |w: &mut World| {
            let id = w.register_system(update_sun);
            w.run_system(id).unwrap();
        };
        run(&mut world);
        let want = Vec3::from_array(sun_dir(sun_position(noon, at.lat, at.lon)));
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

    /// The lot built in has the sun of the place its set gives it, another set's another; the
    /// world its own area's; with no set there is no place.
    #[test]
    fn the_lot_s_sun_is_that_of_its_set_s_place() {
        let of = |root: &std::path::Path| place_of(None, || crate::about::of(root).lot);
        let (here, elsewhere) = (of(crate::lot_brick::here()), of(crate::lot_brick::elsewhere()));
        assert!(here.is_known() && elsewhere.is_known() && here != elsewhere);
        let [lat, lon] = crate::about::of(crate::lot_brick::here()).lot.unwrap();
        assert_eq!(here, Place { lat, lon });
        // (built in and in the world the lot has one sun: the two places are within its length)
        let w = crate::lot_brick::open(crate::lot_brick::here()).directory.origin_latlon;
        assert!((w[0] - lat).abs() < 0.01 && (w[1] - lon).abs() < 0.01, "{w:?} for {lat}, {lon}");
        assert_eq!(place_of(Some([10.0, 20.0]), || Some([lat, lon])), Place { lat: 10.0, lon: 20.0 });
        assert!(!place_of(None, || None).is_known());
        // (as the game sets it, on the lot)
        let mut world = World::new();
        world.insert_resource(SimRes(crate::sim::Sim::new()));
        world.insert_resource(Place::default());
        let id = world.register_system(follow_place);
        world.run_system(id).unwrap();
        let [lat, lon] = crate::about::lot().unwrap();
        assert_eq!(*world.resource::<Place>(), Place { lat, lon });
    }
}
