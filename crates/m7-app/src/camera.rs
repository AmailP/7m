//! Cameras: smoothed chase, cockpit (driver's eyes, right-hand seat), mouse orbit, and
//! top-down. One Bevy camera whose transform is driven by the selected mode.

use crate::car_view::iso_to_transform;
use crate::SimRes;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CamState>()
            .add_systems(Startup, spawn_camera)
            .add_systems(Update, update_camera.in_set(crate::Stage::Camera));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CamMode {
    #[default]
    Chase,
    Cockpit,
    Orbit,
    TopDown,
}

impl CamMode {
    pub fn next(self) -> Self {
        match self {
            CamMode::Chase => CamMode::Cockpit,
            CamMode::Cockpit => CamMode::Orbit,
            CamMode::Orbit => CamMode::TopDown,
            CamMode::TopDown => CamMode::Chase,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            CamMode::Chase => "chase",
            CamMode::Cockpit => "cockpit",
            CamMode::Orbit => "orbit",
            CamMode::TopDown => "top-down",
        }
    }
}

#[derive(Resource)]
pub struct CamState {
    pub mode: CamMode,
    orbit_yaw: f32,
    orbit_pitch: f32,
    orbit_dist: f32,
    /// Smoothed chase heading (unit, horizontal) and camera position.
    chase_dir: Vec3,
    chase_pos: Vec3,
    initialised: bool,
}

impl Default for CamState {
    fn default() -> Self {
        CamState {
            mode: CamMode::Chase,
            orbit_yaw: 2.4,
            orbit_pitch: 0.35,
            orbit_dist: 6.5,
            chase_dir: Vec3::X,
            chase_pos: Vec3::ZERO,
            initialised: false,
        }
    }
}

#[derive(Component)]
pub struct MainCamera;

/// When set (screenshot mode), the camera renders into this offscreen image instead of
/// the window, so captures work even when the display is asleep or locked.
#[derive(Resource, Clone)]
pub struct OffscreenTarget(pub Handle<Image>);

fn spawn_camera(mut commands: Commands, offscreen: Option<Res<OffscreenTarget>>) {
    let mut e = commands.spawn((
        MainCamera,
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection { fov: 60f32.to_radians(), near: 0.05, far: 1500.0, ..default() }),
        Transform::from_xyz(-88.0, 2.5, 0.0).looking_at(Vec3::new(-80.0, 0.5, 0.0), Vec3::Y),
        DistanceFog {
            color: Color::srgba(0.62, 0.82, 0.95, 1.0),
            falloff: FogFalloff::Linear { start: 160.0, end: 520.0 },
            ..default()
        },
        IsDefaultUiCamera,
    ));
    if let Some(t) = &offscreen {
        e.insert(bevy::camera::RenderTarget::Image(t.0.clone().into()));
    }
    // egui overlay: its own camera over the whole target, drawn after the 3D view (whose
    // viewport ends above the telemetry panel).
    let mut ui = commands.spawn((
        Camera2d,
        Camera { order: 1, clear_color: ClearColorConfig::None, ..default() },
        bevy_egui::PrimaryEguiContext,
    ));
    if let Some(t) = &offscreen {
        ui.insert(bevy::camera::RenderTarget::Image(t.0.clone().into()));
    }
}

/// Horizontal speed [m/s] below which the chase camera follows the heading, and above
/// which it follows the direction of travel (blended in between).
const TRAVEL_FROM: f32 = 3.5;
const TRAVEL_FULL: f32 = 5.0;

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn yaw_of(d: Vec3) -> f32 {
    d.z.atan2(d.x)
}

fn dir_of(yaw: f32) -> Vec3 {
    Vec3::new(yaw.cos(), 0.0, yaw.sin())
}

fn wrap(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    (a + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI
}

/// Where the chase camera wants to look (unit, horizontal): the car's horizontal velocity
/// direction above ~4-5 m/s, the heading `flat_fwd` below that, and back to the heading
/// when the car is travelling backwards (reversing, or a spin past ~90 deg). Blended by
/// angle, so the target moves continuously as speed or slip change.
pub fn chase_target_dir(flat_fwd: Vec3, vel_h: Vec3) -> Vec3 {
    let speed = vel_h.length();
    if !speed.is_finite() || speed < 1e-3 {
        return flat_fwd;
    }
    let beta = wrap(yaw_of(vel_h) - yaw_of(flat_fwd));
    // cos(beta) >= 0.3 (slip up to ~72 deg): full travel; <= -0.3 (beyond ~107 deg): heading.
    let w = smoothstep(TRAVEL_FROM, TRAVEL_FULL, speed) * smoothstep(-0.3, 0.3, beta.cos());
    dir_of(yaw_of(flat_fwd) + w * beta)
}

/// Turn `cur` towards `target` by the fraction `k` of the angle between them (no
/// shortcut through zero length, so even a 180 deg change turns smoothly).
pub fn ease_dir(cur: Vec3, target: Vec3, k: f32) -> Vec3 {
    let (a, b) = (yaw_of(cur), yaw_of(target));
    if !a.is_finite() || !b.is_finite() {
        return target;
    }
    dir_of(a + wrap(b - a) * k.clamp(0.0, 1.0))
}

/// Ground height under a camera position (kerbs, islands, platform).
fn ground_at(sim: &crate::sim::Sim, p: Vec3) -> f32 {
    use m7_physics::Terrain;
    sim.terrain.height(p.x as f64, p.z as f64) as f32
}

fn update_camera(
    time: Res<Time>,
    sim: Res<SimRes>,
    mut st: ResMut<CamState>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    capture: Res<crate::UiCapture>,
    rewind: Res<crate::telemetry::Rewind>,
    mut q: Query<(&mut Transform, &mut Projection), With<MainCamera>>,
) {
    let Ok((mut cam, mut proj)) = q.single_mut() else { return };
    let dt = time.delta_secs().min(0.1);
    // The replayed car while paused, else the live one.
    let (car, vel) = match rewind.shown() {
        Some(v) => (Transform { translation: v.chassis.p, rotation: v.chassis.q, scale: Vec3::ONE }, v.vel),
        None => {
            let v = sim.0.car.velocity();
            (iso_to_transform(&sim.0.car.chassis_pose()), Vec3::new(v.x as f32, v.y as f32, v.z as f32))
        }
    };
    let car_pos = car.translation;
    let fwd = car.rotation * Vec3::X;
    let flat_fwd = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or(Vec3::X);

    // Re-initialise (no easing) at start and when the shown car jumps: scrubbing, frame
    // steps, entering / leaving replay.
    if !st.initialised || rewind.snap_camera {
        st.chase_dir = chase_target_dir(flat_fwd, Vec3::new(vel.x, 0.0, vel.z));
        st.chase_pos = car_pos - st.chase_dir * 6.0 + Vec3::Y * 2.1;
        st.initialised = true;
    }

    // Orbit controls are live in every mode so switching to orbit keeps the last view.
    // Mouse over / dragging in the setup drawer does not move the camera.
    if !capture.pointer && (buttons.pressed(MouseButton::Left) || buttons.pressed(MouseButton::Right)) {
        st.orbit_yaw -= motion.delta.x * 0.006;
        st.orbit_pitch = (st.orbit_pitch + motion.delta.y * 0.004).clamp(-0.05, 1.45);
    }
    if !capture.pointer && scroll.delta.y != 0.0 {
        st.orbit_dist = (st.orbit_dist * (1.0 - scroll.delta.y * 0.08)).clamp(2.5, 60.0);
    }

    let fov: f32 = match st.mode {
        CamMode::Chase => {
            // Look along the direction of travel (heading when slow or going backwards),
            // smoothed: body slip shows as the car angled on screen.
            let target = chase_target_dir(flat_fwd, Vec3::new(vel.x, 0.0, vel.z));
            let k_dir = 1.0 - (-dt * 3.0).exp();
            st.chase_dir = ease_dir(st.chase_dir, target, k_dir);
            let target = car_pos - st.chase_dir * 6.0 + Vec3::Y * 2.1;
            let k_pos = 1.0 - (-dt * 8.0).exp();
            st.chase_pos = st.chase_pos.lerp(target, k_pos);
            let ground = ground_at(&sim.0, st.chase_pos);
            st.chase_pos.y = st.chase_pos.y.max(ground + 0.4);
            *cam = Transform::from_translation(st.chase_pos).looking_at(car_pos + Vec3::Y * 0.7 + st.chase_dir * 2.0, Vec3::Y);
            62.0
        }
        CamMode::Cockpit => {
            // Driver's eyes, right-hand seat (+Z), inside the helmet (back faces culled).
            let eye = car.transform_point(Vec3::new(-0.27, 0.97, 0.24));
            let look = car.rotation * Quat::from_rotation_z(-0.08);
            *cam = Transform { translation: eye, rotation: look * Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2), scale: Vec3::ONE };
            75.0
        }
        CamMode::Orbit => {
            let (y, p, d) = (st.orbit_yaw, st.orbit_pitch, st.orbit_dist);
            let offset = Vec3::new(y.cos() * p.cos(), p.sin(), -y.sin() * p.cos()) * d;
            let target = car_pos + Vec3::Y * 0.5;
            let mut pos = target + offset;
            pos.y = pos.y.max(ground_at(&sim.0, pos) + 0.25);
            *cam = Transform::from_translation(pos).looking_at(target, Vec3::Y);
            55.0
        }
        CamMode::TopDown => {
            let pos = car_pos + Vec3::new(0.0, 45.0, 0.0);
            *cam = Transform::from_translation(pos).looking_at(car_pos, Vec3::X);
            50.0
        }
    };
    if let Projection::Perspective(p) = &mut *proj {
        p.fov = fov.to_radians();
    }
    // Keep the chase camera warm while in other modes so switching back is smooth.
    if st.mode != CamMode::Chase {
        st.chase_dir = flat_fwd;
        st.chase_pos = car_pos - flat_fwd * 6.0 + Vec3::Y * 2.1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn chase_direction_blend() {
        let fwd = Vec3::X;
        let slip = |deg: f32, v: f32| {
            let d = dir_of(deg.to_radians());
            chase_target_dir(fwd, d * v)
        };
        // Fast, 20 deg slip: looks along the velocity.
        assert!(close(slip(20.0, 15.0), dir_of(20f32.to_radians())));
        assert!(close(slip(-30.0, 15.0), dir_of(-30f32.to_radians())));
        // Slow: heading.
        assert!(close(slip(20.0, 3.0), fwd));
        // Stationary or NaN: heading.
        assert!(close(chase_target_dir(fwd, Vec3::ZERO), fwd));
        assert!(close(chase_target_dir(fwd, Vec3::NAN), fwd));
        // In between: partly.
        let mid = yaw_of(slip(20.0, 4.25)).to_degrees();
        assert!(mid > 5.0 && mid < 15.0, "{mid}");
        // Reversing (velocity behind the car): heading.
        assert!(close(slip(180.0, 4.0), fwd));
        assert!(close(slip(175.0, 15.0), fwd));
        // Continuous in slip angle and speed (no jumps as a spin goes round).
        let mut last = slip(-179.0, 15.0);
        for i in -1790..=1790 {
            let d = slip(i as f32 / 10.0, 15.0);
            assert!((d - last).length() < 0.05, "jump at {} deg", i as f32 / 10.0);
            last = d;
        }
        let mut last = slip(40.0, 0.0);
        for i in 0..=200 {
            let d = slip(40.0, i as f32 * 0.05);
            assert!((d - last).length() < 0.05, "jump at {} m/s", i as f32 * 0.05);
            last = d;
        }
    }

    #[test]
    fn easing_turns_smoothly_even_when_opposite() {
        let d = ease_dir(Vec3::X, -Vec3::X, 0.1);
        assert!((d.length() - 1.0).abs() < 1e-5 && d.y == 0.0);
        assert!((yaw_of(d).abs() - 0.1 * std::f32::consts::PI).abs() < 1e-4);
        // Shortest way round across +-180.
        let a = dir_of(170f32.to_radians());
        let b = dir_of(-170f32.to_radians());
        let d = ease_dir(a, b, 0.5);
        assert!(close(d, -Vec3::X), "{d:?}");
        assert!(close(ease_dir(a, b, 1.0), b));
        assert!(close(ease_dir(a, b, 0.0), a));
    }
}
