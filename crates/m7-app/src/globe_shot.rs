//! The shot of a jump: one camera move from the globe down to the back of the car
//! (docs/superpowers/specs/2026-12-19-world-globe-design.md, 12).
//!
//! 1. **The car put down** (`Shot::Set`): the ground is in memory (`globe_ahead`), the car
//!    goes onto it and the view round it is drawn, the globe's camera standing still.
//! 2. **The dive** (`Shot::Dive`): the globe's own camera comes down at a steady rate (its
//!    height shrinking by the same factor every second) to [`DIVE_TO`] over the car,
//!    sliding over it on the way.
//! 3. **The descent** (`Shot::Descent`): the game's camera takes over from straight above
//!    the car, north up, at that height and with the globe's field of view, so the two
//!    pictures lie on each other, and the globe's fades out over [`FADE`] seconds while
//!    both keep coming down together. Then the game's camera alone tilts and turns round
//!    the car as it comes down, and ends on the camera the player has chosen (the chase
//!    camera behind the car, usually), where the shot ends and the game goes on.
//!
//! The game holds still throughout. [`pose`] is the descent's camera, a plain function of
//! time; [`fly`] puts it on the game's camera after the game's own camera system has run
//! (whose result is the shot's end). The clock and the globe's side are `globe::shot`.

use crate::camera::{CamState, MainCamera};
use crate::globe::{Globe, Shot};
use bevy::prelude::*;

/// The height the dive ends at and the descent starts from [km]: the chunks drawn round
/// the car (900 m) fill the view from there (40 degrees high, 16:9: 0.89 km to a corner).
pub const DIVE_TO: f64 = 1.2;
/// The dive's rate: the height shrinks by `e` to this power every second (9 times).
pub const DIVE_RATE: f64 = 2.2;
/// How fast the dive slides over its target: this share of what is left, per second.
pub const SLIDE_RATE: f64 = 4.0;
/// The descent's length [s] and how long the globe takes to fade into the game's view [s].
pub const DESCENT: f64 = 3.0;
pub const FADE: f64 = 0.45;
/// The camera starts to tilt and turn at this share of the descent and has done so by
/// that one: not before the globe has faded (`FADE / DESCENT` is 0.15).
const TILT: [f64; 2] = [0.2, 0.92];
/// From this share of the descent on the camera is eased onto the game's own exactly.
const ARRIVE_FROM: f64 = 0.6;
/// The globe's field of view (`globe::FOV`), which the descent starts with [rad].
pub const FOV: f32 = 40.0 * std::f32::consts::PI / 180.0;
/// Nearer than this to its end the camera is there [m]: from the seat, about to enter the
/// driver's head, which is then not drawn. ESTIMATE: a helmet is some 0.3 m across, the eye at
/// its front, and the near plane is a few centimetres ahead of the camera.
const THERE: f32 = 0.5;

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The camera's distance from the car [m] `t` seconds into the descent, from `DIVE_TO` to
/// `end` [m]: its logarithm runs on a cubic that starts at the rate `rate0` [1/s] (the
/// dive's, when the dive arrives moving; 0 from a wait) and ends at rest. So the zoom
/// neither stops nor jumps where the globe hands over.
pub fn distance(t: f64, rate0: f64, end: f64) -> f64 {
    let x = (t / DESCENT).clamp(0.0, 1.0);
    let (l0, l1) = ((DIVE_TO * 1000.0).ln(), end.max(0.1).ln());
    let h10 = x * x * x - 2.0 * x * x + x;
    let h01 = -2.0 * x * x * x + 3.0 * x * x;
    (l0 - rate0 * DESCENT * h10 - (l0 - l1) * h01).exp()
}

/// A camera: where, which way, how wide [rad].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub pos: Vec3,
    pub rot: Quat,
    pub fov: f32,
}

/// The descent's camera `t` seconds in. `car`: the point it looks at; `end`: the game's
/// own camera, where it arrives. Space is the game's (x east, y up, z south).
///
/// It starts straight above the car looking down, north up, and stays so while the globe
/// fades. Then its place swings on the arc from above to the end's side of the car, its
/// distance shrinking as [`distance`], looking at the car, its upright turning from north
/// to the end's; over the last part it is eased onto the end exactly.
pub fn pose(t: f64, rate0: f64, car: Vec3, end: Pose) -> Pose {
    let x = (t / DESCENT).clamp(0.0, 1.0);
    let v = end.pos - car;
    let d1 = v.length().max(0.5);
    let dir1 = (v / d1).normalize_or(Vec3::Y);
    let w = smoothstep(TILT[0], TILT[1], x) as f32;
    let dir = Quat::IDENTITY.slerp(Quat::from_rotation_arc(Vec3::Y, dir1), w) * Vec3::Y;
    let at = car + dir * distance(t, rate0, d1 as f64) as f32;
    let up = Vec3::NEG_Z.lerp(end.rot * Vec3::Y, w).normalize_or(Vec3::Y);
    let look = Transform::from_translation(at).looking_at(car, up).rotation;
    let b = smoothstep(ARRIVE_FROM, 1.0, x) as f32;
    Pose {
        pos: at.lerp(end.pos, b),
        rot: look.slerp(end.rot, b),
        fov: FOV + (end.fov - FOV) * w,
    }
}

/// How see-through the globe's picture is `t` seconds into the descent: 1 at first, 0
/// from `FADE` on.
pub fn globe_alpha(t: f64) -> f32 {
    (1.0 - smoothstep(0.0, FADE, t)) as f32
}

/// The descent on every view's camera: after the game's own camera system, whose camera is
/// the shot's end. A jump on the globe takes every player along, down to car 0's place. The
/// fog is thinned for the camera's height, as the top-down camera's.
pub fn fly(
    globe: Res<Globe>,
    sim: Res<crate::SimRes>,
    mut cams: Query<
        (
            &mut Transform,
            &mut Projection,
            Option<&mut DistanceFog>,
            &mut CamState,
        ),
        With<MainCamera>,
    >,
    fog_base: Option<Res<crate::world::FogBase>>,
) {
    let Some(Shot::Descent { t, rate0 }) = globe.shot else {
        for (.., mut st) in &mut cams {
            if st.on_the_way {
                st.on_the_way = false;
            }
        }
        return;
    };
    let car = crate::car_view::iso_to_transform(&sim.0.cars[0].car.chassis_pose()).translation
        + Vec3::Y * 0.5;
    for (mut tf, mut proj, fog, mut st) in &mut cams {
        let end = Pose {
            pos: tf.translation,
            rot: tf.rotation,
            fov: match &*proj {
                Projection::Perspective(p) => p.fov,
                _ => FOV,
            },
        };
        let p = pose(t, rate0, car, end);
        st.on_the_way = p.pos.distance(end.pos) > THERE;
        *tf = Transform {
            translation: p.pos,
            rotation: p.rot,
            scale: Vec3::ONE,
        };
        if let Projection::Perspective(pr) = &mut *proj {
            pr.fov = p.fov;
        }
        if let (Some(base), Some(mut f)) = (fog_base.as_ref(), fog) {
            f.falloff = base.falloff((p.pos.y - car.y).max(0.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far apart two cameras' directions are: the larger gap between where their
    /// forward and their up axes point (an angle between two nearly equal rotations is
    /// lost in 32-bit rounding).
    fn apart(a: Quat, b: Quat) -> f32 {
        (a * Vec3::NEG_Z)
            .distance(b * Vec3::NEG_Z)
            .max((a * Vec3::Y).distance(b * Vec3::Y))
    }

    /// A chase camera 6 m behind and 2 m above a car heading east, looking at it.
    fn chase(car: Vec3) -> Pose {
        let pos = car + Vec3::new(-6.0, 2.0, 0.0);
        Pose {
            pos,
            rot: Transform::from_translation(pos)
                .looking_at(car + Vec3::Y * 0.4, Vec3::Y)
                .rotation,
            fov: 62f32.to_radians(),
        }
    }

    #[test]
    fn the_distance_comes_down_without_a_stop_or_a_jump() {
        for rate0 in [0.0, DIVE_RATE] {
            // From the dive's height to the end, always nearer.
            assert!((distance(0.0, rate0, 6.3) - 1200.0).abs() < 1e-6);
            assert!((distance(DESCENT, rate0, 6.3) - 6.3).abs() < 1e-6);
            assert!((distance(DESCENT + 1.0, rate0, 6.3) - 6.3).abs() < 1e-6);
            let mut last = f64::INFINITY;
            for k in 0..=300 {
                let d = distance(DESCENT * k as f64 / 300.0, rate0, 6.3);
                assert!(d < last || k == 300 && d <= last, "{k}: {d} after {last}");
                last = d;
            }
            // It starts at the rate it is handed (the dive's: the same factor a second).
            let dt = 1e-4;
            let rate = (distance(0.0, rate0, 6.3) / distance(dt, rate0, 6.3)).ln() / dt;
            assert!((rate - rate0).abs() < 0.01, "{rate} for {rate0}");
        }
        // At the end it is at rest.
        let near_end = distance(DESCENT - 1e-3, DIVE_RATE, 6.3);
        assert!((near_end / 6.3).ln() < 1e-5);
    }

    #[test]
    fn it_starts_straight_above_north_up_and_ends_on_the_game_s_camera() {
        let car = Vec3::new(120.0, 70.0, -40.0);
        let end = chase(car);
        // While the globe fades: straight above, looking down, north (-z) up, east (+x)
        // right, the globe's field of view; only the height changes.
        for t in [0.0, 0.2, FADE, TILT[0] * DESCENT] {
            let p = pose(t, DIVE_RATE, car, end);
            let above = p.pos - car;
            assert!(above.x.abs() < 1e-3 && above.z.abs() < 1e-3, "{t}: {above}");
            assert!((above.y as f64 - distance(t, DIVE_RATE, 6.3246)).abs() < 0.05);
            assert!(
                (p.rot * Vec3::NEG_Z).distance(Vec3::NEG_Y) < 1e-4,
                "{t}: looks down"
            );
            assert!(
                (p.rot * Vec3::Y).distance(Vec3::NEG_Z) < 1e-4,
                "{t}: north is up"
            );
            assert!(
                (p.rot * Vec3::X).distance(Vec3::X) < 1e-4,
                "{t}: east is right"
            );
            assert_eq!(p.fov, FOV);
        }
        assert!(globe_alpha(0.0) == 1.0 && globe_alpha(FADE) == 0.0);
        assert!(globe_alpha(0.2) > 0.0 && globe_alpha(0.2) < 1.0);
        // At the end: the game's camera, exactly.
        let p = pose(DESCENT, DIVE_RATE, car, end);
        assert!(p.pos.distance(end.pos) < 1e-4);
        assert!(apart(p.rot, end.rot) < 1e-5);
        assert!((p.fov - end.fov).abs() < 1e-6);
    }

    /// Down into the cockpit: the view is not from the seat, so the driver's head is drawn
    /// (`car_view`), until the camera is at the eye; then it is, and after the shot.
    #[test]
    fn the_view_is_from_the_seat_only_once_the_camera_is_there() {
        use crate::camera::CamMode;
        let sim = crate::sim::Sim::with_settings(crate::controls::settings::Settings::fixture());
        let car = crate::car_view::iso_to_transform(&sim.cars[0].car.chassis_pose()).translation;
        let eye = Transform::from_translation(car + Vec3::new(0.1, 0.8, 0.3));
        let mut app = App::new();
        app.insert_resource(crate::SimRes(sim))
            .insert_resource(Globe::new(None, false, crate::world_fetch::Side::Local))
            .add_systems(Update, fly);
        let mut st = CamState::default();
        st.mode = CamMode::Cockpit;
        let cam = app
            .world_mut()
            .spawn((MainCamera, st, eye, Projection::default()))
            .id();
        let mut at = |shot: Option<Shot>| {
            app.world_mut().resource_mut::<Globe>().shot = shot;
            // (The game's own camera system puts the camera at the eye every frame.)
            *app.world_mut().get_mut::<Transform>(cam).unwrap() = eye;
            app.update();
            let e = app.world().entity(cam);
            let gap = e
                .get::<Transform>()
                .unwrap()
                .translation
                .distance(eye.translation);
            (e.get::<CamState>().unwrap().from_the_seat(), gap)
        };
        assert_eq!(at(None), (true, 0.0), "driving");
        for t in [0.0, 1.0, 2.0] {
            let (seat, gap) = at(Some(Shot::Descent { t, rate0: 0.0 }));
            assert!(!seat && gap > THERE, "{t}: {gap} m away");
        }
        let (seat, gap) = at(Some(Shot::Descent {
            t: DESCENT - 0.01,
            rate0: 0.0,
        }));
        assert!(seat && gap < 0.05, "arriving: {gap} m away");
        // A jump given up on the way: the game's camera is back at the eye.
        at(Some(Shot::Descent { t: 1.0, rate0: 0.0 }));
        assert_eq!(at(None), (true, 0.0), "after the shot");
    }

    #[test]
    fn the_way_down_is_smooth_and_keeps_the_car_in_view() {
        let car = Vec3::new(0.0, 65.0, 0.0);
        let end = chase(car);
        let steps = 600;
        let mut last = pose(0.0, DIVE_RATE, car, end);
        for k in 1..=steps {
            let t = DESCENT * k as f64 / steps as f64;
            let p = pose(t, DIVE_RATE, car, end);
            // Never under the car's height, never farther away than before.
            assert!(p.pos.y >= car.y, "{t}: under the ground");
            assert!(p.pos.distance(car) <= last.pos.distance(car) + 1e-3, "{t}");
            // The car is within 12 degrees of the middle of the picture, and the camera
            // turns by under 3 degrees a step (a 200th of a second).
            let to_car = (car - p.pos).normalize();
            let off = (p.rot * Vec3::NEG_Z).angle_between(to_car).to_degrees();
            assert!(off < 12.0, "{t}: the car is {off} degrees off the middle");
            let turn = p.rot.angle_between(last.rot).to_degrees();
            assert!(turn < 3.0, "{t}: turns {turn} degrees in a step");
            last = p;
        }
        // A camera in the car (a cockpit's) is an end as good as any.
        let inside = Pose {
            pos: car + Vec3::new(0.1, 0.4, 0.3),
            rot: Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
            fov: 75f32.to_radians(),
        };
        let p = pose(DESCENT, 0.0, car, inside);
        assert!(p.pos.distance(inside.pos) < 1e-4 && apart(p.rot, inside.rot) < 1e-5);
        assert!(pose(1.5, 0.0, car, inside).pos.is_finite());
    }
}
