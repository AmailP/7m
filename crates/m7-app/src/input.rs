//! Keyboard / gamepad → `RawInput` (the shaping itself lives in `shaping`, at the physics
//! rate), plus the app toggles (camera, flex, body mode, help, reset, pause).

use crate::audio::EngineAudio;
use crate::camera::CamState;
use crate::car_view::{ViewSettings, FLEX_STEPS};
use crate::shaping::{RawInput, KEY_BRAKE};
use crate::{RawInputRes, SimRes, UiFlags};
use bevy::app::AppExit;
use bevy::prelude::*;

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (crate::wheel::track_raw, gather_input).chain().in_set(crate::Stage::Input));
    }
}

fn deadzone(v: f32, dz: f32) -> f32 {
    if v.abs() < dz {
        0.0
    } else {
        (v - dz * v.signum()) / (1.0 - dz)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn gather_input(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<(Entity, &Gamepad)>,
    mut wheel: ResMut<crate::wheel::WheelState>,
    mut raw: ResMut<RawInputRes>,
    mut sim: ResMut<SimRes>,
    mut view: ResMut<ViewSettings>,
    mut cam: ResMut<CamState>,
    mut flags: ResMut<UiFlags>,
    audio: Option<ResMut<EngineAudio>>,
    capture: Res<crate::UiCapture>,
    mut exit: MessageWriter<AppExit>,
) {
    if flags.autodrive {
        raw.0 = autodrive(&mut sim.0);
        return;
    }
    // While a drawer text field has the keyboard, keys type text instead of driving.
    let kb = !capture.keyboard;
    let any = |ks: &[KeyCode]| kb && ks.iter().any(|k| keys.pressed(*k));
    let just = |ks: &[KeyCode]| kb && ks.iter().any(|k| keys.just_pressed(*k));

    let mut r = RawInput::default();
    let key_left = any(&[KeyCode::ArrowLeft, KeyCode::KeyA]);
    let key_right = any(&[KeyCode::ArrowRight, KeyCode::KeyD]);
    let key_thr = any(&[KeyCode::ArrowUp, KeyCode::KeyW]);
    let key_brk = any(&[KeyCode::ArrowDown, KeyCode::KeyS]);
    r.steer = (key_right as i32 - key_left as i32) as f64;
    r.throttle = if key_thr { 1.0 } else { 0.0 };
    r.brake = if key_brk { KEY_BRAKE } else { 0.0 };
    r.handbrake = if any(&[KeyCode::Space]) { 1.0 } else { 0.0 };

    let mut up = just(&[KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let mut down = just(&[KeyCode::KeyQ, KeyCode::ControlLeft, KeyCode::ControlRight]);
    let mut reset = just(&[KeyCode::KeyR]);
    let mut cam_next = just(&[KeyCode::KeyC]);
    let mut help = just(&[KeyCode::KeyH, KeyCode::F1]);

    // Plain gamepad: the most recently used one that is not a bound wheel (none while binding).
    let pad_e = wheel.pick_pad(gamepads.iter().map(|(e, _)| e)).filter(|_| wheel.capture.is_none());
    let pad = pad_e.and_then(|e| gamepads.get(e).ok()).map(|(_, p)| p);
    let mut active = if pad.is_some() { "pad".to_string() } else { "keyboard".to_string() };
    if let Some(pad) = pad {
        let sx = deadzone(pad.get(GamepadAxis::LeftStickX).unwrap_or(0.0), 0.08);
        let thr = pad.get(GamepadButton::RightTrigger2).unwrap_or(0.0);
        let brk = pad.get(GamepadButton::LeftTrigger2).unwrap_or(0.0);
        if !key_left && !key_right {
            // Mild response curve: fine control near centre, full lock at the end.
            let s = 0.4 * sx + 0.6 * sx * sx * sx;
            r.steer = s as f64;
            r.analog_steer = true;
        }
        if !key_thr && !key_brk && (thr > 0.02 || brk > 0.02 || r.analog_steer) {
            r.throttle = thr as f64;
            r.brake = brk as f64;
            r.analog_pedals = true;
        }
        // Xbox layout: B (East) shifts up, A (South) shifts down, X (West) is the handbrake.
        if pad.pressed(GamepadButton::West) {
            r.handbrake = 1.0;
        }
        up |= pad.just_pressed(GamepadButton::East) || pad.just_pressed(GamepadButton::RightTrigger);
        down |= pad.just_pressed(GamepadButton::South) || pad.just_pressed(GamepadButton::LeftTrigger);
        cam_next |= pad.just_pressed(GamepadButton::North);
        reset |= pad.just_pressed(GamepadButton::Select);
        help |= pad.just_pressed(GamepadButton::Start);
    }

    // Bound wheel / pedals: they win for the functions they bind (keys still override while
    // held), with no shaping and no aids.
    let wi = wheel.poll();
    if let Some(s) = wi.steer {
        if !key_left && !key_right {
            r.steer = s;
            r.direct_steer = true;
            r.analog_steer = false;
        }
    }
    if (wi.throttle.is_some() || wi.brake.is_some()) && !key_thr && !key_brk {
        r.throttle = wi.throttle.unwrap_or(0.0);
        r.brake = wi.brake.unwrap_or(0.0);
        r.direct_pedals = true;
        r.analog_pedals = false;
    }
    r.clutch = wi.clutch.unwrap_or(0.0);
    {
        use crate::wheel::Func;
        if wi.held[Func::Handbrake.idx()] {
            r.handbrake = 1.0;
        }
        up |= wi.pressed[Func::ShiftUp.idx()];
        down |= wi.pressed[Func::ShiftDown.idx()];
        reset |= wi.pressed[Func::Reset.idx()];
        cam_next |= wi.pressed[Func::Camera.idx()];
    }
    if let Some(name) = &wi.device {
        let short: String = name.chars().take(28).collect();
        active = format!("wheel ({short})");
    }
    if wheel.active != active {
        wheel.active = active;
    }
    raw.0 = r;

    // Paused (replaying): the live car stays exactly as it stopped, so no shifts or
    // resets are queued; the arrow keys and Space drive the replay instead.
    if flags.paused {
        up = false;
        down = false;
        reset = false;
    }
    if up {
        sim.0.queue_shift(true);
    }
    if down {
        sim.0.queue_shift(false);
    }
    if reset {
        sim.0.reset_in_place();
    }
    if just(&[KeyCode::Backspace]) && !flags.paused {
        sim.0.reset_to_start();
        sim.0.reset_cones();
    }
    if cam_next {
        cam.mode = cam.mode.next();
    }
    if just(&[KeyCode::KeyF]) {
        view.flex_idx = (view.flex_idx + 1) % FLEX_STEPS.len();
    }
    if just(&[KeyCode::KeyB]) {
        view.body_mode = view.body_mode.next();
    }
    if just(&[KeyCode::KeyE]) {
        // Engine swap: 2.0 l <-> 1.6 l.
        use m7_physics::engine::EngineParams;
        let next = if sim.0.car.params().engine.id == "2.0" {
            EngineParams::i4_1600()
        } else {
            EngineParams::i4_2000()
        };
        sim.0.car.set_engine(next);
    }
    if just(&[KeyCode::KeyT]) {
        sim.0.shaper.traction_aid = !sim.0.shaper.traction_aid;
    }
    if help {
        flags.help = !flags.help;
    }
    if just(&[KeyCode::KeyP]) {
        flags.paused = !flags.paused;
    }
    if just(&[KeyCode::KeyM]) {
        if let Some(mut a) = audio {
            a.muted = !a.muted;
        }
    }
    if just(&[KeyCode::Escape]) {
        exit.write(AppExit::Success);
    }
}

/// Scripted driving for `--autodrive` (demo / screenshots): pull away, take second, turn
/// in and hold a power slide on the throttle with opposite lock. Inputs go in directly,
/// like a steering wheel and pedals (no shaping, no aids).
fn autodrive(sim: &mut crate::sim::Sim) -> RawInput {
    let (gear, speed) = (sim.car.telemetry().gear, sim.car.telemetry().speed);
    if gear == 1 && speed > 8.0 {
        sim.queue_shift(true);
    }
    let t = sim.car.telemetry();
    let time = sim.ticks as f64 * crate::sim::DT;
    let mut r = RawInput { direct_steer: true, direct_pedals: true, ..Default::default() };
    // Rear slip angle, signed so that a slide in a right-hand turn is positive.
    let slide = 0.5 * (t.wheels[2].alpha + t.wheels[3].alpha).to_degrees();
    // Slide rate (deg/s) from the previous call, so opposite lock leads the slide.
    use std::sync::atomic::{AtomicU64, Ordering};
    static PREV: AtomicU64 = AtomicU64::new(0);
    static RATE: AtomicU64 = AtomicU64::new(0);
    let prev = f64::from_bits(PREV.swap(slide.to_bits(), Ordering::Relaxed));
    static TICK: AtomicU64 = AtomicU64::new(0);
    let dticks = sim.ticks.saturating_sub(TICK.swap(sim.ticks, Ordering::Relaxed)).max(1);
    let raw_rate = ((slide - prev) / (dticks as f64 * crate::sim::DT)).clamp(-200.0, 200.0);
    let rate = f64::from_bits(RATE.load(Ordering::Relaxed)) * 0.8 + raw_rate * 0.2;
    RATE.store(rate.to_bits(), Ordering::Relaxed);
    if time < 2.4 {
        r.throttle = if t.speed < 8.5 { 0.7 } else { 0.1 };
    } else {
        let lead = slide + 0.25 * rate;
        r.steer = (0.75 - 0.055 * (lead - 4.0).max(0.0)).clamp(-0.9, 0.75);
        r.throttle = (0.55 + 0.04 * (26.0 - lead)).clamp(0.2, 1.0);
    }
    if std::env::var_os("M7_TRACE").is_some() && sim.ticks % 100 == 0 {
        eprintln!("auto t={time:.1} v={:.0}km/h g{} slide={slide:.0} steer={:.2} thr={:.2}", t.speed * 3.6, t.gear, r.steer, r.throttle);
    }
    r
}
