//! Keyboard / gamepad → `RawInput` (the shaping itself lives in `shaping`, at the physics
//! rate), plus the app toggles (camera, flex, body mode, help, reset, pause).

use crate::audio::EngineAudio;
use crate::camera::CamState;
use crate::car_view::{ViewSettings, FLEX_STEPS};
use crate::keymap::Action;
use crate::shaping::{RawInput, KEY_BRAKE};
use crate::{RawInputRes, SimRes, UiFlags};
use bevy::app::AppExit;
use bevy::prelude::*;

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (crate::wheel::track_raw, gather_input, crate::cars::save_cup_options_on_change)
                .chain()
                .in_set(crate::Stage::Input),
        );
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
    mut scene_msg: ResMut<crate::control::ControlUi>,
    time: Res<Time>,
    mut exit: MessageWriter<AppExit>,
    mut rstick_held: Local<bool>,
    choice: Res<crate::cars::CarChoice>,
) {
    // Note mode: no driving, no shifts or resets queued, no toggles (the keys type the
    // notes); the wheel is still read so no button press is left over for afterwards.
    // Flick steering switch (Controller tab, `controls.json`).
    if sim.0.shaper.flick != wheel.settings.flick_steer {
        sim.0.shaper.flick = wheel.settings.flick_steer;
    }
    if flags.frozen {
        let _ = wheel.poll();
        return;
    }
    if flags.autodrive {
        raw.0 = autodrive(&mut sim.0);
        return;
    }
    // While a drawer text field has the keyboard (or the Keyboard tab is waiting for a key),
    // keys type text instead of driving.
    let kb = !capture.keyboard;
    let km = wheel.keys.clone();
    let held = |a: Action| kb && km.pressed(&keys, a);
    // Paused (replaying): the replay's own keys (Space, arrows, brackets, Home, End) work
    // the replay only, so a one-shot action that shares one of them holds still; Pause is
    // the exception (and the replay then leaves its key alone, see `telemetry`).
    let paused = flags.paused;
    // (Pause always fires, so it can end the replay whatever its key.)
    let just = |a: Action| {
        kb && km.just_pressed(&keys, a, |k| crate::keymap::skip_while_paused(paused, a, k))
    };
    let fixed = |ks: &[KeyCode]| kb && ks.iter().any(|k| keys.just_pressed(*k));

    let mut r = RawInput::default();
    // The bound keys (Keyboard tab; by default the arrows and W A S D) drive.
    let key_left = held(Action::SteerLeft);
    let key_right = held(Action::SteerRight);
    let key_thr = held(Action::Throttle);
    let key_brk = held(Action::Brake);
    r.steer = (key_right as i32 - key_left as i32) as f64;
    r.throttle = if key_thr { 1.0 } else { 0.0 };
    r.brake = if key_brk { KEY_BRAKE } else { 0.0 };
    r.handbrake = if held(Action::Handbrake) { 1.0 } else { 0.0 };

    let mut up = just(Action::ShiftUp);
    let mut down = just(Action::ShiftDown);
    let mut reset = just(Action::Reset);
    let mut cam_next = just(Action::Camera);
    // (Fixed keys.)
    let mut help = fixed(&[KeyCode::KeyH, KeyCode::F1]);
    let mut neutral = just(Action::Neutral);
    let mut lever = just(Action::Transfer);

    // Plain gamepad: the most recently used one that is not a bound wheel (none while binding).
    let pad_e = wheel
        .pick_pad(gamepads.iter().map(|(e, _)| e))
        .filter(|_| wheel.capture.is_none());
    let pad = pad_e.and_then(|e| gamepads.get(e).ok()).map(|(_, p)| p);
    let mut active = if pad.is_some() {
        "pad".to_string()
    } else {
        "keyboard".to_string()
    };
    let mut live_pad = [0.0; 3];
    if let Some(pad) = pad {
        let sx = deadzone(pad.get(GamepadAxis::LeftStickX).unwrap_or(0.0), 0.08);
        let thr = pad.get(GamepadButton::RightTrigger2).unwrap_or(0.0);
        let brk = pad.get(GamepadButton::LeftTrigger2).unwrap_or(0.0);
        live_pad = [
            sx as f64,
            (thr as f64).clamp(0.0, 1.0),
            (brk as f64).clamp(0.0, 1.0),
        ];
        // Response curves (Controller tab; progressive by default: half stick asks for a
        // quarter, full lock only at the end), before the stick law / pedal smoothing.
        use crate::response::Control;
        let resp = wheel.response.gamepad;
        if !key_left && !key_right {
            r.steer = resp.get(Control::Steer).apply_signed(live_pad[0]);
            r.stick_travel = Some(live_pad[0]);
            r.analog_steer = true;
        }
        if !key_thr && !key_brk && (thr > 0.02 || brk > 0.02 || r.analog_steer) {
            r.throttle = resp.get(Control::Throttle).apply(live_pad[1]);
            r.brake = resp.get(Control::Brake).apply(live_pad[2]);
            r.analog_pedals = true;
        }
        // Xbox layout: B (East) shifts up, A (South) shifts down, X (West) is the handbrake.
        if pad.pressed(GamepadButton::West) {
            r.handbrake = 1.0;
        }
        up |=
            pad.just_pressed(GamepadButton::East) || pad.just_pressed(GamepadButton::RightTrigger);
        down |=
            pad.just_pressed(GamepadButton::South) || pad.just_pressed(GamepadButton::LeftTrigger);
        cam_next |= pad.just_pressed(GamepadButton::North);
        reset |= pad.just_pressed(GamepadButton::Select);
        help |= pad.just_pressed(GamepadButton::Start);
        neutral |= pad.just_pressed(GamepadButton::RightThumb);
        // D-pad down: the 4x4 lever (the D-pad has nothing else).
        lever |= pad.just_pressed(GamepadButton::DPadDown);
        // Right stick up / down: one shift per push (past 60 %, re-armed under 30 %).
        let ry = pad.get(GamepadAxis::RightStickY).unwrap_or(0.0);
        if !*rstick_held && ry.abs() > 0.6 {
            *rstick_held = true;
            up |= ry > 0.0;
            down |= ry < 0.0;
        } else if ry.abs() < 0.3 {
            *rstick_held = false;
        }
    }

    if wheel.live_pad != live_pad {
        wheel.live_pad = live_pad;
    }

    // Bound wheel / pedals: they win for the functions they bind (keys still override while
    // held), with no shaping and no aids (only their response curve, linear by default).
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
        neutral = false;
        reset = false;
        lever = false;
    }
    if lever {
        // (A car without a transfer ignores it.)
        sim.0.toggle_transfer();
    }
    if neutral {
        sim.0.queue_neutral();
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
    if just(Action::Restart) && !flags.paused {
        sim.0.reset_to_start();
        sim.0.reset_cones();
    }
    if cam_next {
        cam.mode = cam.mode.next();
    }
    if just(Action::Flex) {
        view.flex_idx = (view.flex_idx + 1) % FLEX_STEPS.len();
    }
    if just(Action::Body) {
        view.body_mode = view.body_mode.next();
    }
    if just(Action::Engine) && sim.0.kind == crate::cars::CarKind::CupHatchback {
        // The cup hatchback: cup <-> free intake, saved with its other options.
        // (Saved by `cars::save_cup_options_on_change`.)
        let next = if sim.0.cup_engine == "1.6c" { "1.6f" } else { "1.6c" };
        if sim.0.set_cup_engine(next).is_ok() {
            info!("engine: {}", sim.0.car.params().engine.name);
        }
    } else if just(Action::Engine) && sim.0.kind.engine_swap() {
        // Engine swap: 2.0 l <-> 1.6 l (the roadster; the city car and the hatchback 4x4
        // have one engine).
        use m7_physics::engine::EngineParams;
        let next = if sim.0.car.params().engine.id == "2.0" {
            EngineParams::i4_1600()
        } else {
            EngineParams::i4_2000()
        };
        sim.0.car.set_engine(next);
    }
    if just(Action::Car) && !flags.paused {
        // Next car, rebuilt at the scene's start; the choice is saved for the next run.
        let next = sim.0.kind.next();
        sim.0.set_car(next);
        info!("car: {}", next.label());
        if choice.persist {
            if let Err(e) = crate::cars::save_to(&crate::cars::file(), next) {
                warn!("{e}");
            }
        }
    }
    if just(Action::Sunroof) && crate::cars::toggle_sunroof(sim.0.kind) {
        // The city car's fabric roof (the other cars have none: nothing happens); saved
        // with its other options.
        let o = crate::cars::city_options_now(sim.0.shift_assist);
        info!("sunroof: {}", if o.sunroof_open { "open" } else { "closed" });
        if choice.persist {
            if let Err(e) = crate::cars::save_options_to(&crate::cars::file(), o) {
                warn!("{e}");
            }
        }
    }
    if just(Action::NextScene) && !flags.paused {
        // Next scene: parking lot -> Tusa-Cefalù (those that are baked).
        let next = sim.0.scene.next();
        match sim.0.set_scene(next) {
            Ok(()) => info!("scene: {}", next.label()),
            Err(e) => {
                warn!("{e}");
                scene_msg.toasts.push((e, scene_msg_now(&time) + 6.0));
            }
        }
    }
    if just(Action::Aids) {
        sim.0.shaper.traction_aid = !sim.0.shaper.traction_aid;
    }
    if help {
        flags.help = !flags.help;
    }
    if just(Action::Pause) {
        flags.paused = !flags.paused;
    }
    if just(Action::Mute) {
        if let Some(mut a) = audio {
            a.muted = !a.muted;
        }
    }
    // (In a browser tab Esc does not end the game: the page would just go blank.)
    if !cfg!(target_arch = "wasm32") && fixed(&[KeyCode::Escape]) {
        exit.write(AppExit::Success);
    }
}

fn scene_msg_now(time: &Time) -> f64 {
    time.elapsed_secs_f64()
}

/// Autodrive target speed on a road scene [km/h] (f64 bits; `--bench-speed`).
static AUTODRIVE_KMH: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0x4049_0000_0000_0000);

pub fn set_autodrive_kmh(kmh: f64) {
    AUTODRIVE_KMH.store(
        kmh.clamp(5.0, 250.0).to_bits(),
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// `--autodrive` on a road scene: follow the right-hand lane centre at about 50 km/h
/// (pure pursuit on the road samples), slowing for tight bends.
fn autodrive_road(sim: &mut crate::sim::Sim, road: &crate::scene::RoadScene) -> RawInput {
    let t = &road.terrain;
    let tl = *sim.car.telemetry();
    let pose = sim.car.chassis_pose();
    let f = pose.rotation * m7_physics::nalgebra::Vector3::x();
    let yaw = (-f.z).atan2(f.x);
    let cg = sim.car.cg_position();
    let mut r = RawInput {
        direct_steer: true,
        direct_pedals: true,
        ..Default::default()
    };
    // Follow the main road (road 0).
    let ri = 0;
    let Some((s, _, ryaw)) = t.nearest_on(ri, cg.x, cg.z) else {
        return r;
    };
    let dir = if (yaw - ryaw).cos() >= 0.0 { 1.0 } else { -1.0 };
    let ss = t.samples(ri);
    let lane = |s: f64| {
        let i = (s.round().max(0.0) as usize).min(ss.len() - 1);
        dir * crate::scene::lane_offset(&ss[i]).max(1.5)
    };
    let v = tl.speed;
    let look = (0.9 * v).max(7.0);
    let (tp, _, _) = t.road_point(ri, s + dir * look, lane(s + dir * look));
    let fh = [f.x, f.z];
    let fl = fh[0].hypot(fh[1]).max(1e-9);
    let fh = [fh[0] / fl, fh[1] / fl];
    let rel = [tp[0] - cg.x, tp[1] - cg.z];
    let right = [-fh[1], fh[0]];
    let alpha = (rel[0] * right[0] + rel[1] * right[1]).atan2(rel[0] * fh[0] + rel[1] * fh[1]);
    let wb = sim.car.params().wheelbase;
    let delta = (2.0 * wb * alpha.sin() / look).atan();
    // Road-wheel angle at full lock (rack travel scales the 24.7 deg of the base car;
    // another car's from its steering geometry).
    let full = if sim.kind == crate::cars::CarKind::Roadster {
        (24.7 * sim.car.params().steering.rack_travel / 0.050).to_radians()
    } else {
        sim.car.info().full_lock_deg.abs().to_radians()
    };
    r.steer = (delta / full).clamp(-1.0, 1.0);
    // Target speed: 50 km/h, less where the road ahead bends tightly (lateral 0.6 g).
    let mut kmax: f64 = 0.0;
    for k in 0..8 {
        let sa = s + dir * (5.0 + 6.0 * k as f64);
        let (_, y0, _) = t.road_point(ri, sa, 0.0);
        let (_, y1, _) = t.road_point(ri, sa + 3.0, 0.0);
        let dyaw = ((y1 - y0 + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI)
            / 3.0;
        kmax = kmax.max(dyaw.abs());
    }
    // Stop short of the end barriers.
    let open: Vec<f64> = [
        ss.iter()
            .find(|q| q.flags & m7_scene::format::flags::CLOSED == 0),
        ss.iter()
            .rev()
            .find(|q| q.flags & m7_scene::format::flags::CLOSED == 0),
    ]
    .iter()
    .map(|q| q.map_or(s, |q| q.s))
    .collect();
    let to_end = if dir > 0.0 { open[1] - s } else { s - open[0] };
    let v_end = (2.0 * 4.0 * (to_end - 25.0).max(0.0)).sqrt();
    let kmh = f64::from_bits(AUTODRIVE_KMH.load(std::sync::atomic::Ordering::Relaxed));
    let v_set = (kmh / 3.6f64)
        .min((0.6 * 9.81 / kmax.max(1e-4)).sqrt())
        .min(v_end);
    let e = v_set - v;
    r.throttle = (0.2 + 0.25 * e).clamp(0.0, 1.0);
    r.brake = (-0.25 * e - 0.2).clamp(0.0, 1.0);
    // Inside the stopping distance (25 m before the barrier): no throttle at all, brake to
    // a stop and hold it there (the throttle offset above would otherwise creep on).
    if v_end <= 0.0 {
        r.throttle = 0.0;
        r.brake = r.brake.max(0.6);
        r.handbrake = if v < 0.5 { 1.0 } else { 0.0 };
    }
    // One shift at a time, at most one a second.
    use std::sync::atomic::{AtomicU64, Ordering};
    static LAST_SHIFT: AtomicU64 = AtomicU64::new(0);
    let gear = tl.gear;
    let last = LAST_SHIFT.load(Ordering::Relaxed);
    // Up at 5500 rpm (500 under a lower limiter), up to the top gear.
    let up_rpm = 5500f64.min(sim.car.params().engine.limiter_rpm - 500.0);
    let top = sim.car.params().driveline.ratios.len() as i32;
    if sim.ticks.saturating_sub(last) > 1000 || last > sim.ticks {
        let shift = if gear <= 0 || (tl.rpm > up_rpm && gear < top) {
            Some(true)
        } else if tl.rpm < 1800.0 && gear > 1 {
            Some(false)
        } else {
            None
        };
        if let Some(up) = shift {
            sim.queue_shift(up);
            LAST_SHIFT.store(sim.ticks, Ordering::Relaxed);
        }
    }
    r
}

/// The lane (its centre line's z) when the car started the run in the lot's training area
/// (decided on the first ticks of a run: a car that drives into the area from the lot
/// keeps the lot's script).
fn area_lane(sim: &crate::sim::Sim) -> Option<f64> {
    use std::sync::atomic::{AtomicU64, Ordering};
    // NaN: not in the area. Process-wide, like the lot script's state (the game's systems
    // run on any thread): tests that drive it in parallel can disturb each other.
    static LANE: AtomicU64 = AtomicU64::new(0x7ff8_0000_0000_0000);
    if sim.ticks < 100 {
        let p = sim.car.cg_position();
        let lane = if crate::training::Area::covers(p.x, p.z) {
            p.z
        } else {
            f64::NAN
        };
        LANE.store(lane.to_bits(), Ordering::Relaxed);
    }
    let lane = f64::from_bits(LANE.load(Ordering::Relaxed));
    lane.is_finite().then_some(lane)
}

/// `--autodrive` from a start point of the training area (`--at gravel`, ...): west down
/// the lane at up to 8 m/s (feathering the throttle against wheelspin, as a driver on
/// soft ground would) for 5 s, then 4 s weaving 3 m either side of the centre line on
/// the throttle (the tyres slide), then the brakes hard, then held still. For pictures
/// of the marks and recordings of the ground's sound on every surface.
fn autodrive_area(sim: &mut crate::sim::Sim, lane: f64) -> RawInput {
    use std::sync::atomic::{AtomicU64, Ordering};
    static FEATHER: AtomicU64 = AtomicU64::new(0);
    let (gear, speed) = (sim.car.telemetry().gear, sim.car.telemetry().speed);
    if gear == 1 && speed > 6.0 {
        sim.queue_shift(true);
    }
    let t = sim.car.telemetry();
    let time = sim.ticks as f64 * crate::sim::DT;
    let p = sim.car.params();
    let rim = (0..4)
        .map(|k| {
            let r = if k < 2 {
                p.tyre_front.radius
            } else {
                p.tyre_rear.radius
            };
            t.wheels[k].spin_speed * r
        })
        .fold(f64::MIN, f64::max);
    let v = t.speed.max(0.0);
    let mut feather = f64::from_bits(FEATHER.load(Ordering::Relaxed));
    if sim.ticks < 100 {
        feather = 1.0;
    }
    // The fastest rim at most 25 % (plus 0.3 m/s) ahead of the car.
    feather = (feather + (1.25 * v + 0.3 - rim) * 2.0 * crate::sim::DT).clamp(0.2, 1.0);
    FEATHER.store(feather.to_bits(), Ordering::Relaxed);
    let cg = sim.car.cg_position();
    let aim_z = if (5.0..9.0).contains(&time) {
        lane + 3.0 * (std::f64::consts::TAU * (time - 5.0) / 2.0).sin()
    } else {
        lane
    };
    let local = sim
        .car
        .chassis_pose()
        .inverse_transform_point(&m7_physics::nalgebra::Point3::new(cg.x - 12.0, 0.0, aim_z));
    let steer = (3.0 * local.z.atan2(local.x.max(0.1))).clamp(-1.0, 1.0);
    let (throttle, brake) = if time < 9.0 {
        let want = if time < 5.0 { 8.0 } else { 10.0 };
        (((want - v) * 0.5 + 0.3).clamp(0.0, 1.0).min(feather), 0.0)
    } else {
        (0.0, 0.9)
    };
    RawInput {
        steer,
        throttle,
        brake,
        direct_pedals: true,
        ..Default::default()
    }
}

/// Scripted driving for `--autodrive` (demo / screenshots): pull away, take second, turn
/// in and hold a power slide on the throttle with opposite lock. Inputs go in directly,
/// like a steering wheel and pedals (no shaping, no aids). On a road scene: follow the
/// road instead (`autodrive_road`).
pub(crate) fn autodrive(sim: &mut crate::sim::Sim) -> RawInput {
    if let Some(road) = sim.road.clone() {
        return autodrive_road(sim, &road);
    }
    if let Some(lane) = area_lane(sim) {
        return autodrive_area(sim, lane);
    }
    let (gear, speed) = (sim.car.telemetry().gear, sim.car.telemetry().speed);
    if gear == 1 && speed > 8.0 {
        sim.queue_shift(true);
    }
    let t = sim.car.telemetry();
    let time = sim.ticks as f64 * crate::sim::DT;
    let mut r = RawInput {
        direct_steer: true,
        direct_pedals: true,
        ..Default::default()
    };
    // Rear slip angle, signed so that a slide in a right-hand turn is positive.
    let slide = 0.5 * (t.wheels[2].alpha + t.wheels[3].alpha).to_degrees();
    // Slide rate (deg/s) from the previous call, so opposite lock leads the slide.
    use std::sync::atomic::{AtomicU64, Ordering};
    static PREV: AtomicU64 = AtomicU64::new(0);
    static RATE: AtomicU64 = AtomicU64::new(0);
    let prev = f64::from_bits(PREV.swap(slide.to_bits(), Ordering::Relaxed));
    static TICK: AtomicU64 = AtomicU64::new(0);
    let dticks = sim
        .ticks
        .saturating_sub(TICK.swap(sim.ticks, Ordering::Relaxed))
        .max(1);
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
        eprintln!(
            "auto t={time:.1} v={:.0}km/h g{} slide={slide:.0} steer={:.2} thr={:.2}",
            t.speed * 3.6,
            t.gear,
            r.steer,
            r.throttle
        );
    }
    r
}

#[cfg(test)]
mod tests {
    use crate::scene::SceneId;

    #[test]
    fn pad_curve_is_progressive() {
        // The gamepad's default response on all three controls.
        use crate::response::{Control, ResponseSet};
        let resp = ResponseSet::default().gamepad;
        for c in Control::ALL {
            let pad = resp.get(c);
            assert!((pad.apply_signed(-0.5) + pad.apply(0.5)).abs() < 1e-12);
            assert_eq!(pad.apply_signed(0.0), 0.0);
            assert_eq!(pad.apply(0.0), 0.0);
            assert!((pad.apply(1.0) - 1.0).abs() < 1e-12);
            assert!((pad.apply(0.5) - 0.2403).abs() < 1e-3);
            assert!((pad.apply(0.75) - 0.5137).abs() < 1e-3);
            let mut last = 0.0;
            for i in 1..=100 {
                let y = pad.apply(i as f64 / 100.0);
                assert!(y > last && y <= i as f64 / 100.0 + 1e-12);
                last = y;
            }
        }
    }

    /// `--autodrive` over the whole 29 km of `tusa-cefalu`, each way: no wheel leaves the
    /// asphalt (paint counts), nothing is hit (rails, walls, parapets, kerbs, signs,
    /// buildings). About 35 min of simulated time each way; a few minutes of real time.
    /// Skipped without the baked scene:
    /// `cargo test --release -p m7-app autodrive_both_ways_on_tusa_cefalu -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn autodrive_both_ways_on_tusa_cefalu() {
        autodrive_both_ways(SceneId::TusaCefalu, 3_500_000, 28_000.0);
    }

    fn autodrive_both_ways(id: SceneId, max_ticks: usize, min_len: f64) {
        let mut sim = crate::sim::Sim::new();
        if let Err(e) = sim.set_scene(id) {
            eprintln!("{} not baked ({e}): autodrive test skipped", id.key());
            return;
        }
        let t_start = std::time::Instant::now();
        let road = sim.road.clone().unwrap();
        let t = road.terrain.clone();
        let ss = t.samples(0);
        let open: Vec<f64> = ss
            .iter()
            .filter(|q| q.flags & m7_scene::format::flags::CLOSED == 0)
            .map(|q| q.s)
            .collect();
        let (a, b) = (open[0] + 20.0, open[open.len() - 1] - 20.0);
        for (name, s0, flip) in [("eastbound", a, false), ("westbound", b, true)] {
            let (p, yaw, _) = t.road_point(0, s0, 0.0);
            let yaw = if flip {
                yaw + std::f64::consts::PI
            } else {
                yaw
            };
            let (p, y, lvl) = sim.road_reset_point(p, yaw).unwrap();
            sim.teleport_level(p, y, lvl);
            let (mut peak, mut off, mut lo, mut hi) =
                (0.0f64, 0usize, f64::INFINITY, f64::NEG_INFINITY);
            for k in 0..max_ticks {
                let raw = super::autodrive_road(&mut sim, &road);
                sim.tick(&raw);
                assert!(sim.car_is_finite(), "{name}: NaN");
                if k > 3000 {
                    if sim.stats.force > peak {
                        let cg = sim.car.cg_position();
                        if sim.stats.force > 1.0 && peak <= 1.0 {
                            eprintln!("  {name}: first contact at ({:.1}, {:.1}, {:.1}) road position {:?}, speed {:.1}", cg.x, cg.y, cg.z, sim.road_position(), sim.car.telemetry().speed);
                        }
                        peak = sim.stats.force;
                    }
                    for w in &sim.car.telemetry().wheels {
                        if w.fz > 10.0 {
                            let (srf, _) =
                                t.surface_near(w.contact.x, w.contact.z, w.contact.y + 0.3);
                            if !matches!(srf, m7_scene::Surface::Asphalt | m7_scene::Surface::Paint)
                            {
                                off += 1;
                            }
                        }
                    }
                }
                let cg = sim.car.cg_position();
                if let Some((s, _, _)) = t.nearest_on(0, cg.x, cg.z) {
                    lo = lo.min(s);
                    hi = hi.max(s);
                    // The lap ends where autodrive stops for the end barrier.
                    if (!flip && s > b + 30.0) || (flip && s < a - 30.0) {
                        panic!("{name}: ran on to s = {s:.0} m (barrier zone)");
                    }
                }
                if k > 20_000 && sim.car.telemetry().speed < 0.05 {
                    // Stopped: it must hold short of the barrier for 5 s.
                    let s_stop = t
                        .nearest_on(0, sim.car.cg_position().x, sim.car.cg_position().z)
                        .map_or(0.0, |o| o.0);
                    for _ in 0..5000 {
                        let raw = super::autodrive_road(&mut sim, &road);
                        sim.tick(&raw);
                    }
                    let s_hold = t
                        .nearest_on(0, sim.car.cg_position().x, sim.car.cg_position().z)
                        .map_or(0.0, |o| o.0);
                    let barrier = if flip { open[0] } else { open[open.len() - 1] };
                    eprintln!("  {name}: stopped at s {s_stop:.1} m, {:.1} m short of the barrier; after 5 s at {s_hold:.1} m (speed {:.2} m/s)", (barrier - s_stop).abs(), sim.car.telemetry().speed);
                    assert!(
                        (s_hold - s_stop).abs() < 0.3,
                        "{name}: creeps on after stopping ({s_stop:.1} -> {s_hold:.1})"
                    );
                    assert!(
                        (barrier - s_hold).abs() > 5.0,
                        "{name}: stopped too close to the barrier"
                    );
                    break;
                }
            }
            eprintln!("autodrive {name}: covered s {lo:.0} .. {hi:.0} m, peak contact force {peak:.0} N, wheel-ticks off the asphalt {off} ({:.0} s real time so far)", t_start.elapsed().as_secs_f64());
            assert!(
                hi - lo > min_len,
                "{name}: stopped early at {lo:.0} .. {hi:.0}"
            );
            assert!(peak < 1.0, "{name}: hit something ({peak:.0} N)");
            assert_eq!(off, 0, "{name}: wheels off the asphalt");
        }
    }
}
