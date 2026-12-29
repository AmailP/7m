//! From dusk to night: what the light, the sky and the exposure do once the sun is down.
//!
//! The day's systems (`sky.rs`, `world.rs`) set the day; `dress` lays the night over it, in
//! PostUpdate, by one figure, the sun's true height (`Dusk`). Under the real sky nothing here
//! acts until the end of civil twilight, 6 degrees down: from there the sunlight dies and the
//! exposure opens, at 9 degrees the scene's one sun becomes the moon, and at 12, the end of
//! nautical twilight, the last of the twilight's own light is gone and it is night. The painted sky (`low`) is midday until the sun
//! sets and goes to the same night over the 12 degrees after it.
//!
//! The moon is a stand-in: always up, always in one place. No stars.

use crate::sky_clock::SkyClock;
use crate::views::{SceneLit, SceneSun};
use crate::world::SkyFill;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::post_process::auto_exposure::AutoExposure;
use bevy::prelude::*;

/// The sun's heights [deg] at which the real sky's night begins to come, the sun gives way to
/// the moon, and it is night: the ends of civil and nautical twilight, and halfway.
pub const DUSK_DEG: f32 = -6.0;
pub const SUN_GONE_DEG: f32 = -9.0;
pub const NIGHT_DEG: f32 = -12.0;

/// The sun's height [deg] below which writing on the sky is light on a dark ground. In pictures
/// the darkest part of either sky still gave the dark writing a contrast of 3.5 there, and 1.8 at
/// nearly 6 degrees down.
const INK_DEG: f32 = -2.0;

/// The moon's light [lux]: a typical full moon gives 0.05 to 0.1, the brightest 0.32 (Kyba,
/// Mohar and Posch 2017, "How bright is moonlight?"); its colour and where its light goes,
/// assumed.
const MOON_LUX: f32 = 0.1;
const MOON_COLOUR: LinearRgba = LinearRgba::rgb(0.477, 0.638, 1.0);
pub const MOON_TO: Vec3 = Vec3::new(0.5, -0.62, 0.6);
/// The night sky's glow on the scene [cd/m2]: a fifth of the moon's light, spread over the
/// sky, as a clear day's sky gives about a fifth of the sun's (estimate).
const NIGHT_AMBIENT: f32 = 0.2 * MOON_LUX / std::f32::consts::PI;
/// The sky's glow on the scene at the end of civil twilight [cd/m2]: about 3.2 lux on open ground
/// (0.3 foot-candle: National Academies, nap.edu/read/1037, chapter 3, which gives under 0.03 lux
/// at the end of nautical twilight, where `NIGHT_AMBIENT` stands for 0.02). It comes in as the
/// real sky's light goes with the sun's (`Dusk::glow`).
const TWILIGHT_AMBIENT: f32 = 3.2 / std::f32::consts::PI;
/// The night's exposure [EV100], fixed, one for the whole picture. Exposure tables (ANSI
/// PH2.7) give 5 for traffic at night and -3 to -2 for a land under the full moon; between
/// them, it is where a halogen low beam at its real strength looks as in the picture chosen by
/// eye.
const NIGHT_EV100: f32 = -0.4;
/// The painted sky's share of its midday colours at night, and its fog (by eye).
const DOME_NIGHT: LinearRgba = LinearRgba::rgb(0.004, 0.005, 0.009);
const FOG_NIGHT: LinearRgba = LinearRgba::rgb(0.0015, 0.0022, 0.0045);
/// What is left of the sun's strength where the moon takes its place: under the real sky, where
/// the sky it lights is about as bright as the moon's (measured in pictures); under the painted
/// one, next to nothing (assumed).
const SUN_FADED: f32 = 4e-3;
const FILL_FADED: f32 = 1e-4;

/// How far down the sun is at the shown time and place.
#[derive(Resource, Clone, Copy, PartialEq, Debug)]
pub struct Dusk {
    /// The sun's true height [deg].
    pub sun_deg: f32,
}

impl Default for Dusk {
    fn default() -> Self {
        Dusk { sun_deg: 90.0 }
    }
}

impl Dusk {
    /// How much of the night there is: 0 by day, 1 at night.
    pub fn night(self) -> f32 {
        self.night_under(!crate::sky::enabled())
    }

    fn night_under(self, painted: bool) -> f32 {
        let from = if painted { 0.0 } else { DUSK_DEG };
        ((from - self.sun_deg) / (from - NIGHT_DEG)).clamp(0.0, 1.0)
    }

    /// The moon has the sun's place.
    pub fn moon(self) -> bool {
        self.sun_deg < SUN_GONE_DEG
    }

    /// Dark writing on the sky begins to fade into it.
    pub fn dark_sky(self) -> bool {
        self.sun_deg < INK_DEG
    }

    /// The light of the scene's one sun under the real sky [lux] and its colour.
    fn sun(self) -> (f32, LinearRgba) {
        if !self.moon() {
            let lux = bevy::light::light_consts::lux::RAW_SUNLIGHT;
            return (lux * SUN_FADED.powf(self.sun_gone()), LinearRgba::WHITE);
        }
        (MOON_LUX, MOON_COLOUR)
    }

    /// How far the real sky's sun is on its way out: 0 at the end of civil twilight, 1 where the
    /// moon takes its place.
    fn sun_gone(self) -> f32 {
        ((DUSK_DEG - self.sun_deg) / (DUSK_DEG - SUN_GONE_DEG)).clamp(0.0, 1.0)
    }

    /// How far the exposure has opened by then: slowly at first, or the picture would get brighter
    /// as the sun goes, and all the way when the moon comes.
    fn opened(self) -> f32 {
        self.sun_gone().powf(1.5)
    }

    /// The sky's glow on the scene under the real sky [cd/m2].
    fn glow(self) -> f32 {
        fade(TWILIGHT_AMBIENT, NIGHT_AMBIENT, self.night_under(false)) * self.sun_gone()
    }

    /// How many stops the meter opens the picture past the camera's base exposure now, about.
    /// What is drawn at its own colour whatever the light (a lamp's lit face) is made that much
    /// darker, to look the same at noon and at dusk. (Estimates: a sunlit scene is EV100 14,
    /// one at sunset 10; at the end of civil twilight the meter stands at its limit.)
    pub fn meter_opens(self) -> f32 {
        if !crate::sky::enabled() {
            return 0.0;
        }
        let limit = crate::sky::metered(0.0).0 - crate::sky::METER_STOPS;
        let e = self.sun_deg;
        let stands = if e <= DUSK_DEG {
            lerp(limit, NIGHT_EV100, self.opened())
        } else if e <= 0.0 {
            lerp(10.0, limit, e / DUSK_DEG)
        } else {
            lerp(10.0, 14.0, (e / 10.0).min(1.0))
        };
        self.base_ev100() - stands
    }

    /// The camera's base exposure under the real sky [EV100].
    fn base_ev100(self) -> f32 {
        lerp(crate::sky::BASE_EV100, NIGHT_EV100, self.opened())
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// From `a` to `b` by equal shares, as the eye takes light.
fn fade(a: f32, b: f32, t: f32) -> f32 {
    a * (b / a).powf(t)
}

fn fade_colour(a: LinearRgba, b: LinearRgba, t: f32) -> Color {
    Color::LinearRgba(LinearRgba::rgb(
        fade(a.red, b.red, t),
        fade(a.green, b.green, t),
        fade(a.blue, b.blue, t),
    ))
}

pub struct DuskPlugin;

impl Plugin for DuskPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Dusk>();
        // (The browser and the iPad have no clock: midday always.)
        if !crate::sky::supported() {
            return;
        }
        app.add_systems(
            Update,
            // (Before the HUD's stage, where the shadows and the top bar go by it.)
            find.after(crate::sky::follow_place)
                .before(crate::sky::update_sun)
                .before(crate::Stage::Hud),
        )
        .add_systems(
            PostUpdate,
            dress
                .before(crate::views::light_flat)
                .before(TransformSystems::Propagate),
        );
    }
}

pub(crate) fn find(
    clock: Res<SkyClock>,
    wall: Res<crate::sky::WallClock>,
    place: Res<crate::sky::Place>,
    mut dusk: ResMut<Dusk>,
) {
    let sun = crate::solar::sun_position(clock.shown((wall.0)()), place.lat, place.lon);
    dusk.set_if_neq(Dusk {
        sun_deg: sun.elevation_deg as f32,
    });
}

/// The dusk and the night over what the day's systems set, every frame there is any, and once
/// more when it has gone (its figures at no night are the day's).
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn dress(
    mut commands: Commands,
    dusk: Res<Dusk>,
    mut on: Local<bool>,
    mut suns: Query<(&mut DirectionalLight, &mut Transform), With<SceneSun>>,
    mut fills: Query<&mut DirectionalLight, (With<SkyFill>, Without<SceneSun>)>,
    domes: Query<&MeshMaterial3d<StandardMaterial>, With<crate::world::SkyDome>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cams: Query<
        (
            Entity,
            Option<&mut bevy::camera::Exposure>,
            Option<&mut AutoExposure>,
            Option<&mut DistanceFog>,
            &Tonemapping,
        ),
        With<SceneLit>,
    >,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut clear: ResMut<ClearColor>,
) {
    use crate::world as day;
    let painted = !crate::sky::enabled();
    let n = dusk.night();
    let was = std::mem::replace(&mut *on, n > 0.0);
    if !*on && !was {
        return;
    }
    for (mut light, mut at) in &mut suns {
        let (lux, colour) = if painted {
            let to = day::PAINTED_SUN_DIR.lerp(MOON_TO, n);
            at.rotation = Transform::default().looking_to(to, Vec3::Y).rotation;
            (
                fade(day::PAINTED_SUN_LUX, MOON_LUX, n),
                fade_colour(day::PAINTED_SUN_COLOUR.to_linear(), MOON_COLOUR, n),
            )
        } else {
            let (lux, colour) = dusk.sun();
            (lux, colour.into())
        };
        light.illuminance = lux;
        light.color = colour;
    }
    let ev100 = if painted {
        lerp(crate::sky::BEVY_EV100, NIGHT_EV100, n)
    } else {
        dusk.base_ev100()
    };
    for (cam, exposure, meter, fog, tones) in &mut cams {
        match exposure {
            Some(mut e) => e.ev100 = ev100,
            None => {
                commands
                    .entity(cam)
                    .insert(bevy::camera::Exposure { ev100 });
            }
        }
        if let Some(mut m) = meter {
            let (lo, hi) = crate::sky::metered(0.0);
            // (Where the meter asks for no change of the night's exposure.)
            let still = NIGHT_EV100 + crate::sky::METER_STOPS;
            let open = if painted { n } else { dusk.opened() };
            // (A range has to have a width: a twentieth of a stop.)
            let hi = lerp(hi, still + 0.05, open) - ev100;
            m.range = (lerp(lo, still, open) - ev100)..=hi;
        }
        if let Some(mut f) = fog {
            f.color = fade_colour(day::srgb(day::HORIZON).to_linear(), FOG_NIGHT, n);
        }
        // (`low` has no tone mapping by day, `world::set_sky`; by night its lamps need it.)
        let want = if *on {
            Tonemapping::TonyMcMapface
        } else {
            Tonemapping::None
        };
        if painted && *tones != want {
            commands.entity(cam).insert(want);
        }
    }
    if !painted {
        ambient.brightness = dusk.glow();
        return;
    }
    for mut light in &mut fills {
        light.illuminance = day::FILL_LUX * FILL_FADED.powf(n) * (1.0 - n);
    }
    ambient.brightness = fade(day::PAINTED_AMBIENT, NIGHT_AMBIENT, n);
    clear.0 = fade_colour(day::srgb(day::HORIZON).to_linear(), FOG_NIGHT, n);
    let dome = fade_colour(LinearRgba::WHITE, DOME_NIGHT, n);
    for m in &domes {
        if materials.get(&m.0).is_some_and(|m| m.base_color != dome) {
            if let Some(mut m) = materials.get_mut(&m.0) {
                m.base_color = dome;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(sun_deg: f32) -> Dusk {
        Dusk { sun_deg }
    }

    /// The day is the day's own to the end of civil twilight, and the way from there to where the
    /// moon comes has no jump: over a fiftieth of a degree the light changes by no more than a
    /// tenth and the exposure by no more than a fifth of a stop.
    #[test]
    fn the_night_comes_without_a_jump() {
        let day = bevy::light::light_consts::lux::RAW_SUNLIGHT;
        for e in [60.0, 0.0, DUSK_DEG] {
            assert_eq!(at(e).night_under(false), 0.0, "{e}");
            assert_eq!(at(e).sun(), (day, LinearRgba::WHITE), "{e}");
            assert_eq!(at(e).base_ev100(), crate::sky::BASE_EV100);
            assert_eq!(at(e).glow(), 0.0);
        }
        assert_eq!(at(1.0).night_under(true), 0.0);
        for painted in [false, true] {
            assert_eq!(at(NIGHT_DEG).night_under(painted), 1.0);
            assert_eq!(at(-60.0).night_under(painted), 1.0);
        }
        assert_eq!(at(NIGHT_DEG).sun(), (MOON_LUX, MOON_COLOUR));
        assert!((at(NIGHT_DEG).base_ev100() - NIGHT_EV100).abs() < 1e-5);
        for k in 0..700 {
            let (a, b) = (at(-k as f32 * 0.02), at(-(k + 1) as f32 * 0.02));
            assert!((a.base_ev100() - b.base_ev100()).abs() < 0.21);
            if a.sun_deg >= SUN_GONE_DEG && b.sun_deg >= SUN_GONE_DEG {
                assert!(b.sun().0 > 0.9 * a.sun().0, "{a:?}");
            }
        }
        assert!(at(SUN_GONE_DEG).sun().0 <= day * SUN_FADED * 1.001);
    }

    /// From where the sun gives way on, no dusk is darker than the night: the moon and the
    /// exposure are the night's, the sky's glow is the night's or brighter.
    #[test]
    fn no_dusk_is_darker_than_the_night() {
        for k in 1..=300 {
            let d = at(SUN_GONE_DEG - k as f32 * 0.01);
            assert_eq!(d.sun(), (MOON_LUX, MOON_COLOUR), "{d:?}");
            assert!((d.base_ev100() - NIGHT_EV100).abs() < 1e-5, "{d:?}");
            assert!(d.glow() >= NIGHT_AMBIENT * 0.999, "{d:?}");
        }
        assert!((at(NIGHT_DEG).glow() / NIGHT_AMBIENT - 1.0).abs() < 1e-3);
    }

    /// What is drawn unlit is held back as far as the meter opens: not at all at night, when it
    /// stands still.
    #[test]
    fn the_meter_is_still_at_night() {
        assert!(at(NIGHT_DEG).meter_opens().abs() < 1e-4);
        assert!((at(40.0).meter_opens() - 1.0).abs() < 1e-4);
        assert!(at(DUSK_DEG).meter_opens() > 9.0);
    }
}
