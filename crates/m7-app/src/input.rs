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
            (crate::wheel::track_raw, gather_input, crate::cars::options::save_on_change)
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
    mut audio: Option<ResMut<EngineAudio>>,
    capture: Res<crate::UiCapture>,
    mut scene_msg: ResMut<crate::control::ControlUi>,
    time: Res<Time>,
    mut exit: MessageWriter<AppExit>,
    mut rstick_held: Local<bool>,
    choice: Res<crate::cars::CarChoice>,
    // (One parameter for these: a system takes at most 16.)
    (
        touch,
        menu,
        (mut run_ask, mut start_ask, mut reset_ask),
        mut minimap,
        mut prompt,
        mut steer_held,
    ): (
        Res<crate::touch_view::TouchFrameRes>,
        Res<crate::touch_menu::TouchMenu>,
        (
            ResMut<crate::course_run::RestartAsk>,
            ResMut<crate::course_run::StartAsk>,
            ResMut<crate::course_run::ResetAsk>,
        ),
        ResMut<crate::minimap::MinimapMode>,
        ResMut<crate::name_prompt::NamePrompt>,
        // (Which way the wheel is turned for the prompt's picks: `wheel_picks`.)
        Local<i8>,
    ),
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
    // "Who's driving?" has every key and button (as note mode): no driving, no Esc quit,
    // no pause, no shortcut. The wheel is read for its picks, which the prompt takes (its
    // own system reads the controller and the keyboard).
    if prompt.is_open() {
        let wi = wheel.poll();
        let picks = crate::name_prompt::wheel_picks(&wi, &mut steer_held);
        prompt.queue(picks);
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
    let mut own_control = just(Action::CarControl);
    let mut start_run = just(Action::StartRun);
    let mut restart_run = just(Action::RestartRun);
    let mut map_toggle = just(Action::Minimap);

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
        // (On the touch layer Start is the controller's Menu button: it opens the touch
        // menu, `touch_menu`, whose Help row is the help.)
        help |= pad.just_pressed(GamepadButton::Start) && !touch.0.enabled;
        neutral |= pad.just_pressed(GamepadButton::RightThumb);
        // D-pad down: start the timed run (stopped in a start box).
        start_run |= pad.just_pressed(GamepadButton::DPadDown);
        // D-pad up: restart the timed run (circuit, yard, coast road).
        restart_run |= pad.just_pressed(GamepadButton::DPadUp);
        // D-pad left: the car's own control (the roof, the 4x4 lever), as X.
        own_control |= pad.just_pressed(GamepadButton::DPadLeft);
        // D-pad right: the minimap near / wide / off.
        map_toggle |= pad.just_pressed(GamepadButton::DPadRight);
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

    // Touch (iOS, `--touch`): steering and pedals while a finger holds them, over the pad;
    // keys still win. Linear, through the stick law and the analogue pedal path, with no
    // flick steering while a finger steers.
    let touch_steer =
        crate::touch::apply_to_raw(&touch.0, &mut r, key_left || key_right, key_thr || key_brk);
    if touch_steer {
        sim.0.shaper.flick = false;
    }
    if touch_steer || touch.0.throttle.is_some() || touch.0.brake.is_some() {
        active = "touch".to_string();
    }
    own_control |= touch.0.own_control;
    up |= touch.0.shift_up;
    down |= touch.0.shift_down;
    reset |= touch.0.reset;
    cam_next |= touch.0.camera;
    help |= touch.0.help;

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
        restart_run |= wi.pressed[Func::RestartRun.idx()];
        start_run |= wi.pressed[Func::StartRun.idx()];
        own_control |= wi.pressed[Func::CarControl.idx()];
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
        // (The car's own control keeps each car's way from before the two merged: a roof
        // opens and closes while paused, it is no part of the live car's motion; the 4x4
        // lever does not, as the shifts.)
        own_control &= crate::cars::has_sunroof(sim.0.kind);
    }
    if own_control {
        car_control(&mut sim.0, choice.persist);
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
        // On the Scrub Loop or the Test Yard: to a safe spot nearby (`course_run`).
        let c = sim.0.car.cg_position();
        if sim.0.road.is_none() && crate::course_run::in_a_place([c.x, c.z]) {
            reset_ask.0 = true;
        } else {
            sim.0.reset_in_place();
        }
    }
    if restart_run && !flags.paused {
        run_ask.0 = true;
    }
    // (Taken by `course_run`, which opens "Who's driving?" only standing in a start box.)
    if start_run && !flags.paused {
        start_ask.0 = true;
    }
    if just(Action::Restart) && !flags.paused {
        back_to_start(&mut sim.0);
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
    if just(Action::Engine) {
        next_engine(&mut sim.0);
    }
    if just(Action::Car) && !flags.paused {
        // Next car, where this one stands; the choice is saved for the next run.
        let next = sim.0.kind.next();
        if let Err(e) = choose_car(&mut sim.0, next, choice.persist) {
            warn!("{e}");
        }
    }
    if just(Action::NextScene) && !flags.paused {
        // Next scene: parking lot -> Tusa-Cefalù (those that are baked).
        let next = sim.0.scene.next();
        if let Err(e) = choose_scene(&mut sim.0, next) {
            scene_msg.toasts.push((e, scene_msg_now(&time) + 6.0));
        }
    }
    if just(Action::Aids) {
        sim.0.shaper.traction_aid = !sim.0.shaper.traction_aid;
    }
    if help {
        flags.help = !flags.help;
    }
    // (Not while the touch menu is open: it holds the pause until it closes.)
    if (just(Action::Pause) || touch.0.pause) && !menu.open {
        flags.paused = !flags.paused;
    }
    if just(Action::Mute) {
        engine_sound(audio.as_deref_mut());
    }
    if map_toggle {
        *minimap = minimap.next();
    }
    // (In a browser tab Esc does not end the game: the page would just go blank. iOS apps
    // do not quit themselves.)
    if crate::help::can_quit() && fixed(&[KeyCode::Escape]) {
        exit.write(AppExit::Success);
    }
}

fn scene_msg_now(time: &Time) -> f64 {
    time.elapsed_secs_f64()
}

/// Car `kind` where the old one stands, same heading, stopped (`Sim::change_car_in_place`),
/// its choice saved for the next run unless `persist` is off (tool runs). The same car
/// does nothing. The next-car key, the drawer's car row and the touch menu come here; an
/// error is the save's, the car is changed all the same.
pub(crate) fn choose_car(
    sim: &mut crate::sim::Sim,
    kind: crate::cars::CarKind,
    persist: bool,
) -> Result<(), String> {
    if sim.kind == kind {
        return Ok(());
    }
    sim.change_car_in_place(kind);
    info!("car: {}", kind.label());
    if persist {
        crate::cars::save_to(&crate::cars::file(), kind)?;
    }
    Ok(())
}

/// Scene `id`, the car at its start (`Sim::set_scene`). The next-scene key and the touch
/// menu come here; on an error (the scene not baked) nothing changes, it is logged and
/// returned for the caller to show.
pub(crate) fn choose_scene(
    sim: &mut crate::sim::Sim,
    id: crate::scene::SceneId,
) -> Result<(), String> {
    match sim.set_scene(id) {
        Ok(()) => {
            info!("scene: {}", id.label());
            Ok(())
        }
        Err(e) => {
            warn!("{e}");
            Err(e)
        }
    }
}

/// The car back at the scene's start and the cones put back (the restart key, the touch
/// menu).
pub(crate) fn back_to_start(sim: &mut crate::sim::Sim) {
    sim.reset_to_start();
    sim.reset_cones();
}

/// The engine key: the next of the car's engines (the roadster's 2.0 l <-> 1.6 l, the cup
/// hatchback's cup <-> free intake); a car with one engine is left as it is. A car that
/// keeps its engine saves it with its other options in game runs
/// (`cars::options::save_on_change`), and the swap is logged. The touch menu's engine row
/// comes here too.
pub(crate) fn next_engine(sim: &mut crate::sim::Sim) {
    if !sim.kind.engine_swap() {
        return;
    }
    let next = crate::cars::options::next_engine(sim.kind, sim.car.params().engine.id);
    if sim.set_engine(next).is_ok() && crate::cars::options::keeps_parts(sim.kind) {
        info!("engine: {}", sim.car.params().engine.name);
    }
}

/// The car's own control (its key, the gamepad's d-pad left, the wheel's button, the touch
/// layer's ROOF button): the roof if the car has one that opens (`open_close_sunroof`),
/// else the 4x4 lever (`Sim::toggle_transfer`); false, and nothing changed, on a car with
/// neither (`cars::has_own_control`).
pub(crate) fn car_control(sim: &mut crate::sim::Sim, persist: bool) -> bool {
    if crate::cars::has_sunroof(sim.kind) {
        return open_close_sunroof(sim, persist);
    }
    if !sim.kind.has_transfer() {
        return false;
    }
    sim.toggle_transfer();
    true
}

/// A roof that opens (the city car's fabric roof) opens or closes, saved with the car's
/// other options unless `persist` is off (a car without one: nothing happens, false).
pub(crate) fn open_close_sunroof(sim: &crate::sim::Sim, persist: bool) -> bool {
    if !crate::cars::toggle_sunroof(sim.kind) {
        return false;
    }
    let open = crate::cars::options::roof_open(sim.kind).unwrap_or(false);
    info!("sunroof: {}", if open { "open" } else { "closed" });
    if persist {
        if let Err(e) = crate::cars::options::save_now(sim.kind, sim) {
            warn!("{e}");
        }
    }
    true
}

/// The engine-sound key: the engine sound off or on again (no audio device: nothing).
/// The touch menu's sound row comes here too.
pub(crate) fn engine_sound(audio: Option<&mut EngineAudio>) {
    if let Some(a) = audio {
        a.muted = !a.muted;
    }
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
    // Road-wheel angle at full lock (`cars::CarDef::autodrive_full_lock`: on the roadster
    // rack travel scales the 24.7 deg of the base car; another car's from its steering
    // geometry).
    let full = match sim.kind.def().autodrive_full_lock {
        Some(f) => f(sim.car.params()),
        None => sim.car.info().full_lock_deg.abs().to_radians(),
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

static AUTODRIVE_REVERSE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `--autodrive-reverse`: the script backs the car straight up instead.
pub fn set_autodrive_reverse(on: bool) {
    AUTODRIVE_REVERSE.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// `--autodrive-reverse` (pictures of the reverse view): select reverse, one gear down at
/// a time once the car is still, then back straight up at a parking pace, the throttle and
/// brake on a simple speed loop. A picture tool, not a driver model: every figure below
/// is an estimate, set by eye on the roadster and the lot's asphalt.
fn autodrive_reverse(sim: &mut crate::sim::Sim) -> RawInput {
    // Target speed backwards [m/s] (a parking pace, about 5 km/h).
    const PACE: f64 = 1.5;
    // Held still for the gear changes: below this speed [m/s], a shift every 30 ticks
    // (0.5 s at 60 Hz, time for a change), on this much brake.
    const STILL: f64 = 0.2;
    const HOLD_BRAKE: f64 = 0.3;
    // Speed loop: throttle per m/s of error plus a base that keeps the car rolling at idle
    // load, brake per m/s over the pace, both capped to keep the start gentle.
    const THR_GAIN: f64 = 0.4;
    const THR_BASE: f64 = 0.15;
    const BRK_GAIN: f64 = 0.5;
    const CAP: f64 = 0.6;
    let (gear, speed) = (sim.car.telemetry().gear, sim.car.telemetry().speed);
    let mut r = RawInput {
        direct_pedals: true,
        ..Default::default()
    };
    if gear >= 0 {
        if speed.abs() < STILL && sim.ticks % 30 == 0 && !sim.shift_busy() {
            sim.queue_shift(false);
        }
        r.brake = HOLD_BRAKE;
        return r;
    }
    let err = -PACE - speed;
    if err < 0.0 {
        r.throttle = (-err * THR_GAIN + THR_BASE).clamp(0.0, CAP);
    } else {
        r.brake = (err * BRK_GAIN).clamp(0.0, CAP);
    }
    r
}

/// Scripted driving for `--autodrive` (demo / screenshots): pull away, take second, turn
/// in and hold a power slide on the throttle with opposite lock. Inputs go in directly,
/// like a steering wheel and pedals (no shaping, no aids). On a road scene: follow the
/// road instead (`autodrive_road`).
pub(crate) fn autodrive(sim: &mut crate::sim::Sim) -> RawInput {
    if AUTODRIVE_REVERSE.load(std::sync::atomic::Ordering::Relaxed) {
        return autodrive_reverse(sim);
    }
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

    /// `gather_input` in a bare world: the resources it reads, at their defaults, the
    /// choice not saved (`CarChoice.persist` off, as in tool runs).
    fn world(sim: crate::sim::Sim) -> bevy::prelude::World {
        use bevy::prelude::*;
        let mut w = World::new();
        w.insert_resource(ButtonInput::<KeyCode>::default());
        w.insert_resource(crate::wheel::WheelState::default());
        w.insert_resource(crate::RawInputRes::default());
        w.insert_resource(crate::SimRes(sim));
        w.insert_resource(crate::car_view::ViewSettings::default());
        w.insert_resource(crate::camera::CamState::default());
        w.insert_resource(crate::UiFlags {
            help: false,
            paused: false,
            autodrive: false,
            frozen: false,
        });
        w.insert_resource(crate::UiCapture::default());
        w.insert_resource(crate::control::ControlUi::default());
        w.insert_resource(Time::<()>::default());
        w.init_resource::<Messages<bevy::app::AppExit>>();
        w.insert_resource(crate::cars::CarChoice { persist: false });
        w.insert_resource(crate::touch_view::TouchFrameRes::default());
        w.init_resource::<crate::touch_menu::TouchMenu>();
        w.init_resource::<crate::course_run::RestartAsk>();
        w.init_resource::<crate::course_run::StartAsk>();
        w.init_resource::<crate::name_prompt::NamePrompt>();
        w.init_resource::<crate::course_run::ResetAsk>();
        w.init_resource::<crate::minimap::MinimapMode>();
        w
    }

    /// The name prompt holds every key: Esc does not quit, P does not pause or resume, X
    /// and O and H do nothing; the driving input is not read.
    #[test]
    fn nothing_acts_while_the_name_prompt_is_open() {
        use bevy::prelude::*;
        let mut w = world(crate::sim::Sim::new());
        w.resource_mut::<crate::UiFlags>().paused = false;
        w.resource_scope(|w, mut p: Mut<crate::name_prompt::NamePrompt>| {
            let mut f = w.resource_mut::<crate::UiFlags>();
            p.open(crate::courses::Place::Yard, None, &mut f);
        });
        let paused = w.resource::<crate::UiFlags>().paused;
        assert!(paused, "the prompt paused the game");
        for k in [
            KeyCode::Escape,
            KeyCode::KeyP,
            KeyCode::KeyX,
            KeyCode::KeyO,
            KeyCode::KeyH,
        ] {
            press(&mut w, k);
        }
        assert!(
            w.resource::<Messages<AppExit>>().is_empty(),
            "Esc does not quit"
        );
        assert_eq!(w.resource::<crate::UiFlags>().paused, paused);
        assert!(!w.resource::<crate::UiFlags>().help);
        assert_eq!(
            w.resource::<crate::SimRes>().0.kind,
            crate::sim::Sim::new().kind,
            "O did not change the car"
        );
        // Throttle held: no driving input.
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        {
            use bevy::ecs::system::RunSystemOnce;
            w.run_system_once(super::gather_input).unwrap();
        }
        assert_eq!(w.resource::<crate::RawInputRes>().0.throttle, 0.0);
        assert!(w.resource::<crate::name_prompt::NamePrompt>().is_open());
    }

    /// One frame with key `k` just pressed (its default binding).
    fn press(w: &mut bevy::prelude::World, k: bevy::prelude::KeyCode) {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::*;
        w.resource_mut::<ButtonInput<KeyCode>>().press(k);
        w.run_system_once(super::gather_input).unwrap();
        w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    }

    /// One frame with key `k` just pressed while the command modifier is held (Cmd-R on
    /// macOS, Ctrl-R elsewhere: back to the start).
    fn press_cmd(w: &mut bevy::prelude::World, k: bevy::prelude::KeyCode) {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::*;
        let cmd = crate::keymap::cmd_keys()[0];
        w.resource_mut::<ButtonInput<KeyCode>>().press(cmd);
        w.resource_mut::<ButtonInput<KeyCode>>().clear();
        w.resource_mut::<ButtonInput<KeyCode>>().press(k);
        w.run_system_once(super::gather_input).unwrap();
        w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    }

    /// The car away from the start, and a cone knocked over (moved 3 m up).
    fn moved() -> crate::sim::Sim {
        let mut sim = crate::sim::Sim::new();
        let (p, yaw) = sim.layout.spawn;
        sim.teleport([p[0] + 30.0, p[1] - 20.0], yaw + 1.0);
        sim.cones[0].x.y += 3.0;
        sim
    }

    fn at_start(sim: &crate::sim::Sim) -> bool {
        let (p, _) = sim.layout.spawn;
        let t = sim.car.chassis_pose().translation;
        (t.x - p[0]).hypot(t.z - p[1]) < 0.5
    }

    fn cones_back(sim: &crate::sim::Sim) -> bool {
        let fresh = crate::sim::Sim::new();
        sim.cones.len() == fresh.cones.len()
            && sim
                .cones
                .iter()
                .zip(&fresh.cones)
                .all(|(a, b)| (a.x - b.x).norm() < 1e-9)
    }

    // Characterisation of the G and back-to-the-start paths, written before they were moved
    // into `choose_scene` and `back_to_start` (they pin what the keys did; back to the
    // start was Backspace then, Cmd-R / Ctrl-R now).

    /// O: the next car where this one stands, facing the same way; the cones stay as they
    /// lie; back to the start (Cmd-R / Ctrl-R) still goes to the start.
    #[test]
    fn o_key_takes_the_next_car_in_place() {
        let mut w = world(moved());
        let before = w.resource::<crate::SimRes>().0.car.chassis_pose();
        press(&mut w, bevy::prelude::KeyCode::KeyO);
        let sim = &w.resource::<crate::SimRes>().0;
        assert_eq!(sim.kind, crate::cars::CarKind::Roadster.next());
        let after = sim.car.chassis_pose();
        let d = after.translation.vector - before.translation.vector;
        assert!(
            d.x.hypot(d.z) < 1e-6,
            "the new car stands where the old one stood"
        );
        // (The heading: the new car stands at its own rest pitch and roll.)
        let yaw = |q: &m7_physics::nalgebra::UnitQuaternion<f64>| {
            let f = q * m7_physics::nalgebra::Vector3::x();
            (-f.z).atan2(f.x)
        };
        let d = yaw(&after.rotation) - yaw(&before.rotation);
        assert!(d.sin().abs() < 1e-3 && d.cos() > 0.0, "same heading");
        assert!(!at_start(sim));
        assert!(!cones_back(sim), "the cones stay as they lie");
        press(&mut w, bevy::prelude::KeyCode::KeyO);
        let sim = &w.resource::<crate::SimRes>().0;
        assert_eq!(sim.kind, crate::cars::CarKind::Roadster.next().next());
        assert!(!at_start(sim));
        press_cmd(&mut w, bevy::prelude::KeyCode::KeyR);
        let sim = &w.resource::<crate::SimRes>().0;
        assert!(at_start(sim), "Cmd-R / Ctrl-R: back to the start");
        assert!(cones_back(sim));
    }

    #[test]
    fn o_g_and_back_to_the_start_hold_still_while_paused() {
        let mut w = world(moved());
        w.resource_mut::<crate::UiFlags>().paused = true;
        for k in [bevy::prelude::KeyCode::KeyO, bevy::prelude::KeyCode::KeyG] {
            press(&mut w, k);
        }
        press_cmd(&mut w, bevy::prelude::KeyCode::KeyR);
        let sim = &w.resource::<crate::SimRes>().0;
        assert_eq!(sim.kind, crate::cars::CarKind::Roadster);
        assert_eq!(sim.scene, SceneId::Lot);
        assert!(!at_start(sim));
        assert!(!cones_back(sim));
    }

    /// The pause key toggles the pause, but not while the touch menu is open (the game
    /// would run under it).
    #[test]
    fn pause_key_waits_for_the_touch_menu() {
        use bevy::prelude::{KeyCode, Mut};
        let mut w = world(crate::sim::Sim::new());
        press(&mut w, KeyCode::KeyP);
        assert!(w.resource::<crate::UiFlags>().paused);
        press(&mut w, KeyCode::KeyP);
        assert!(!w.resource::<crate::UiFlags>().paused);
        w.resource_scope(|w, mut m: Mut<crate::touch_menu::TouchMenu>| {
            m.open(&mut w.resource_mut::<crate::UiFlags>())
        });
        press(&mut w, KeyCode::KeyP);
        assert!(w.resource::<crate::UiFlags>().paused, "still paused");
        assert!(w.resource::<crate::touch_menu::TouchMenu>().open);
    }

    /// One frame with the controller's Start (Menu) button just pressed on a pad entity.
    fn press_start(w: &mut bevy::prelude::World) {
        press_pad(w, bevy::prelude::GamepadButton::Start);
    }

    /// One frame with a controller button just pressed on a pad entity.
    fn press_pad(w: &mut bevy::prelude::World, b: bevy::prelude::GamepadButton) {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::*;
        let mut pad = Gamepad::default();
        pad.digital_mut().press(b);
        let e = w.spawn(pad).id();
        w.run_system_once(super::gather_input).unwrap();
        w.despawn(e);
    }

    /// On the PC the controller's Start is the help; on the touch layer it is the touch
    /// menu's button (`touch_menu`), and the help is the menu's Help row.
    #[test]
    fn start_is_help_on_the_pc_only() {
        let mut w = world(crate::sim::Sim::new());
        press_start(&mut w);
        assert!(
            w.resource::<crate::UiFlags>().help,
            "PC: Start shows the help"
        );
        press_start(&mut w);
        assert!(!w.resource::<crate::UiFlags>().help);
        w.resource_mut::<crate::touch_view::TouchFrameRes>()
            .0
            .enabled = true;
        press_start(&mut w);
        assert!(
            !w.resource::<crate::UiFlags>().help,
            "touch layer: Start leaves the help alone"
        );
    }

    /// Cmd-R (Ctrl-R off Apple systems) puts the car and the cones back at the start,
    /// and is not also R's reset in place; Backspace does nothing now (outside a browser).
    #[test]
    fn cmd_r_puts_car_and_cones_back_at_the_start() {
        let mut w = world(moved());
        let resets = w.resource::<crate::SimRes>().0.resets;
        press(&mut w, bevy::prelude::KeyCode::Backspace);
        let sim = &w.resource::<crate::SimRes>().0;
        assert_eq!(sim.resets, resets, "Backspace: nothing");
        assert!(!at_start(sim));
        press_cmd(&mut w, bevy::prelude::KeyCode::KeyR);
        let sim = &w.resource::<crate::SimRes>().0;
        assert_eq!(sim.kind, crate::cars::CarKind::Roadster);
        assert!(at_start(sim));
        assert!(cones_back(sim));
        // One teleport: the start's, not also R's reset (which would count two).
        assert_eq!(sim.resets, resets.wrapping_add(1));
    }

    /// G goes to the next available scene (the road when it is baked, else the lot again)
    /// with no toast; loading the road takes a few seconds here when it is baked.
    #[test]
    fn g_key_takes_the_next_available_scene() {
        let mut w = world(moved());
        let want = SceneId::Lot.next();
        press(&mut w, bevy::prelude::KeyCode::KeyG);
        let sim = &w.resource::<crate::SimRes>().0;
        assert_eq!(sim.scene, want);
        assert!(at_start(sim));
        assert!(w.resource::<crate::control::ControlUi>().toasts.is_empty());
    }

    // Characterisation of the J, L, V and N paths, written before they were shared with
    // the touch layer (`open_close_sunroof`, `next_engine`, `engine_sound`; neutral is
    // `Sim::queue_neutral` as before): they pin what the keys did.

    fn sim_with(kind: crate::cars::CarKind) -> crate::sim::Sim {
        let mut sim = crate::sim::Sim::new();
        sim.set_car(kind);
        sim
    }

    fn lever(w: &bevy::prelude::World) -> bool {
        w.resource::<crate::SimRes>().0.car.transfer_engaged()
    }

    /// X and J are the car's own control: the hatchback 4x4's lever in and out, the city
    /// car's roof open and closed; the roadster has neither and nothing happens. While
    /// paused each keeps what it did before the merge: the roof works (J was not a replay
    /// key), the lever does not (the live car stays as it stopped).
    #[test]
    fn x_and_j_work_the_cars_own_control() {
        use crate::cars::{self, CarKind};
        use bevy::prelude::KeyCode;
        let _lock = cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let was = cars::city_sunroof_open();
        let mut w = world(sim_with(CarKind::Hatchback4x4));
        assert!(!lever(&w));
        press(&mut w, KeyCode::KeyX);
        assert!(lever(&w), "X: the lever in");
        press(&mut w, KeyCode::KeyJ);
        assert!(!lever(&w), "J: out again");
        assert_eq!(cars::city_sunroof_open(), was, "no roof on the hatchback");
        w.resource_mut::<crate::UiFlags>().paused = true;
        press(&mut w, KeyCode::KeyX);
        assert!(!lever(&w), "paused: the lever stays");
        let mut w = world(sim_with(CarKind::CityCar));
        press(&mut w, KeyCode::KeyX);
        assert_eq!(cars::city_sunroof_open(), !was, "X: the roof");
        press(&mut w, KeyCode::KeyJ);
        assert_eq!(cars::city_sunroof_open(), was, "J: back");
        w.resource_mut::<crate::UiFlags>().paused = true;
        press(&mut w, KeyCode::KeyJ);
        assert_eq!(
            cars::city_sunroof_open(),
            !was,
            "paused: the roof still works"
        );
        press(&mut w, KeyCode::KeyX);
        assert_eq!(cars::city_sunroof_open(), was);
        let mut w = world(sim_with(CarKind::Roadster));
        press(&mut w, KeyCode::KeyX);
        press(&mut w, KeyCode::KeyJ);
        assert_eq!(cars::city_sunroof_open(), was, "the roadster has no roof");
        assert!(!lever(&w), "nor a lever");
        assert!(w
            .resource::<crate::SimRes>()
            .0
            .car
            .params()
            .drive
            .transfer
            .is_none());
        cars::set_city_sunroof(was);
    }

    /// The gamepad's d-pad left and the touch layer's ROOF tap go the X key's way: the
    /// city car's roof, the hatchback 4x4's lever, nothing on the cup hatchback.
    #[test]
    fn d_pad_left_and_the_roof_tap_are_the_cars_own_control() {
        use crate::cars::{self, CarKind};
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::GamepadButton;
        let _lock = cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let was = cars::city_sunroof_open();
        let tap = |w: &mut bevy::prelude::World| {
            w.resource_mut::<crate::touch_view::TouchFrameRes>()
                .0
                .own_control = true;
            w.run_system_once(super::gather_input).unwrap();
            w.resource_mut::<crate::touch_view::TouchFrameRes>()
                .0
                .own_control = false;
        };
        let mut w = world(sim_with(CarKind::CityCar));
        press_pad(&mut w, GamepadButton::DPadLeft);
        assert_eq!(cars::city_sunroof_open(), !was);
        tap(&mut w);
        assert_eq!(cars::city_sunroof_open(), was);
        let mut w = world(sim_with(CarKind::Hatchback4x4));
        press_pad(&mut w, GamepadButton::DPadLeft);
        assert!(lever(&w), "d-pad left: the lever in");
        tap(&mut w);
        assert!(!lever(&w), "the tap: out");
        assert_eq!(cars::city_sunroof_open(), was);
        let mut w = world(sim_with(CarKind::CupHatchback));
        press_pad(&mut w, GamepadButton::DPadLeft);
        tap(&mut w);
        assert_eq!(cars::city_sunroof_open(), was, "no roof to open");
        cars::set_city_sunroof(was);
    }

    #[test]
    fn l_key_swaps_the_engine_on_two_engine_cars_only() {
        use crate::cars::CarKind;
        use bevy::prelude::KeyCode;
        let id = |w: &bevy::prelude::World| w.resource::<crate::SimRes>().0.car.params().engine.id;
        let mut w = world(sim_with(CarKind::Roadster));
        assert_eq!(id(&w), "2.0");
        press(&mut w, KeyCode::KeyL);
        assert_eq!(id(&w), "1.6");
        press(&mut w, KeyCode::KeyL);
        assert_eq!(id(&w), "2.0");
        let mut w = world(sim_with(CarKind::CupHatchback));
        press(&mut w, KeyCode::KeyL);
        assert_eq!(id(&w), "1.6f");
        press(&mut w, KeyCode::KeyL);
        assert_eq!(id(&w), "1.6c");
        let mut w = world(sim_with(CarKind::CityCar));
        let before = id(&w);
        press(&mut w, KeyCode::KeyL);
        assert_eq!(id(&w), before, "one engine: nothing to swap");
    }

    #[test]
    fn v_key_turns_the_engine_sound_off_and_on() {
        use bevy::prelude::KeyCode;
        let mut w = world(crate::sim::Sim::new());
        // (No audio device: the key does nothing, and nothing fails.)
        press(&mut w, KeyCode::KeyV);
        w.insert_resource(crate::audio::EngineAudio {
            params: Default::default(),
            muted: false,
        });
        press(&mut w, KeyCode::KeyV);
        assert!(w.resource::<crate::audio::EngineAudio>().muted);
        press(&mut w, KeyCode::KeyV);
        assert!(!w.resource::<crate::audio::EngineAudio>().muted);
    }

    /// U and the gamepad's D-pad right step the minimap through near, wide and off (it
    /// starts near), also while paused (it is part of the view).
    #[test]
    fn u_key_and_d_pad_right_step_the_minimap() {
        use crate::minimap::MinimapMode as M;
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::*;
        let mut w = world(crate::sim::Sim::new());
        let mode = |w: &World| *w.resource::<M>();
        assert_eq!(mode(&w), M::Near);
        press(&mut w, KeyCode::KeyU);
        assert_eq!(mode(&w), M::Wide);
        w.resource_mut::<crate::UiFlags>().paused = true;
        press(&mut w, KeyCode::KeyU);
        assert_eq!(mode(&w), M::Off);
        let mut pad = Gamepad::default();
        pad.digital_mut().press(GamepadButton::DPadRight);
        let e = w.spawn(pad).id();
        w.run_system_once(super::gather_input).unwrap();
        w.despawn(e);
        assert_eq!(mode(&w), M::Near);
    }

    #[test]
    fn n_key_takes_neutral_but_not_while_paused() {
        use bevy::prelude::KeyCode;
        // (The car starts in first.)
        let sim = crate::sim::Sim::new();
        assert_eq!(sim.car.gear(), 1);
        let mut w = world(sim);
        w.resource_mut::<crate::UiFlags>().paused = true;
        press(&mut w, KeyCode::KeyN);
        let tick = |w: &mut bevy::prelude::World| {
            let sim = &mut w.resource_mut::<crate::SimRes>().0;
            for _ in 0..200 {
                sim.tick(&Default::default());
            }
            sim.car.gear()
        };
        assert_eq!(tick(&mut w), 1, "paused: no neutral queued");
        w.resource_mut::<crate::UiFlags>().paused = false;
        press(&mut w, KeyCode::KeyN);
        assert_eq!(tick(&mut w), 0);
    }

    /// Y asks for the start (`course_run` opens the prompt standing in a box), Cmd-Y (Ctrl-Y
    /// off Apple systems) for the run's restart; neither while paused.
    #[test]
    fn y_asks_for_the_start_and_cmd_y_for_the_restart() {
        use crate::course_run::{RestartAsk, StartAsk};
        use bevy::prelude::KeyCode;
        let mut w = world(crate::sim::Sim::new());
        w.resource_mut::<crate::UiFlags>().paused = true;
        press(&mut w, KeyCode::KeyY);
        press_cmd(&mut w, KeyCode::KeyY);
        assert!(!w.resource::<StartAsk>().0, "paused: no start");
        assert!(!w.resource::<RestartAsk>().0, "paused: no restart");
        w.resource_mut::<crate::UiFlags>().paused = false;
        press(&mut w, KeyCode::KeyY);
        assert!(w.resource::<StartAsk>().0);
        assert!(!w.resource::<RestartAsk>().0, "Y alone is not the restart");
        w.resource_mut::<StartAsk>().0 = false;
        press_cmd(&mut w, KeyCode::KeyY);
        assert!(w.resource::<RestartAsk>().0);
        assert!(!w.resource::<StartAsk>().0, "Cmd-Y is not also the start");
    }

    /// The gamepad's d-pad down asks for the start (it was the 4x4 lever: the lever stays
    /// as it is); d-pad up is still the restart.
    #[test]
    fn d_pad_down_asks_for_the_start() {
        use crate::course_run::{RestartAsk, StartAsk};
        use bevy::prelude::GamepadButton;
        let mut w = world(sim_with(crate::cars::CarKind::Hatchback4x4));
        press_pad(&mut w, GamepadButton::DPadDown);
        assert!(w.resource::<StartAsk>().0);
        assert!(!lever(&w), "the lever unchanged");
        assert!(!w.resource::<RestartAsk>().0);
        press_pad(&mut w, GamepadButton::DPadUp);
        assert!(w.resource::<RestartAsk>().0);
        // Paused: no start.
        let mut w = world(crate::sim::Sim::new());
        w.resource_mut::<crate::UiFlags>().paused = true;
        press_pad(&mut w, GamepadButton::DPadDown);
        assert!(!w.resource::<StartAsk>().0);
    }

    /// A bound wheel's two buttons: "Start run" asks for the start, "Car's own control"
    /// works the hatchback 4x4's lever (both unbound until the driver binds them).
    #[test]
    fn the_wheels_start_and_own_control_buttons() {
        use crate::course_run::StartAsk;
        use crate::wheel::{Binding, Func, Source, WheelState};
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::*;
        let mut w = world(sim_with(crate::cars::CarKind::Hatchback4x4));
        let e = Entity::from_raw_u32(7).unwrap();
        let (start, own) = (GamepadButton::Other(65830), GamepadButton::Other(65831));
        {
            let mut ws = w.resource_mut::<WheelState>();
            ws.path = std::env::temp_dir().join("m7-unused.json");
            ws.connect(e, "W", None, None);
            assert!(ws
                .profiles
                .get("W")
                .is_none_or(|p| p.binds.iter().all(Option::is_none)));
            for (f, b) in [(Func::StartRun, start), (Func::CarControl, own)] {
                ws.bind(e, f, Binding::new(Source::Button(b), 0.0, 1.0, f), 0.0);
            }
        }
        let frame = |w: &mut World, b: GamepadButton, v: f32| {
            w.resource_mut::<WheelState>()
                .raw(e, Source::Button(b), v, 0.0);
            w.run_system_once(super::gather_input).unwrap();
        };
        frame(&mut w, start, 1.0);
        assert!(w.resource::<StartAsk>().0);
        assert!(!lever(&w));
        frame(&mut w, start, 0.0);
        frame(&mut w, own, 1.0);
        assert!(lever(&w), "the lever in");
    }

    /// End to end, as the player does it: stopped in the yard's start box, Y asks for the
    /// start; "Who's driving?" opens and pauses; its answer arms the run under the name;
    /// the cones come out over `CONE_FADE_S` while the game runs; driving off starts the
    /// clock. (The prompt's own egui system is stood in for by its `tick` and `pick`, as
    /// it calls them.)
    #[test]
    fn y_in_the_box_starts_a_timed_run() {
        use crate::course_run::{update_runs, Runs};
        use crate::courses::{Phase, Place, CONE_FADE_S};
        use crate::name_prompt::{NamePrompt, Pick};
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::*;
        let mut sim = crate::sim::Sim::new();
        let (p, yaw) = crate::test_yard::TestYard::shared().start("yard").unwrap();
        sim.teleport(p, yaw);
        let mut w = world(sim);
        let mut runs = Runs::for_tests();
        runs.last_name = Some("Anna".into());
        w.insert_resource(runs);
        let frame = |w: &mut World, raw: &crate::shaping::RawInput| {
            if !w.resource::<crate::UiFlags>().paused {
                w.resource_mut::<crate::SimRes>().0.tick(raw);
            }
            w.run_system_once(update_runs).unwrap();
        };
        let phase = |w: &World| w.resource::<Runs>().run.as_ref().map(|r| r.1.phase);
        let still = crate::shaping::RawInput::default();
        for _ in 0..2000 {
            frame(&mut w, &still);
            if phase(&w) == Some(Phase::Ready) {
                break;
            }
        }
        assert_eq!(phase(&w), Some(Phase::Ready), "standing in the box");
        // Y: the start asked for, the prompt open, the game paused.
        press(&mut w, KeyCode::KeyY);
        frame(&mut w, &still);
        assert!(w.resource::<NamePrompt>().is_open());
        assert_eq!(w.resource::<NamePrompt>().place(), Some(Place::Yard));
        assert!(w.resource::<crate::UiFlags>().paused);
        // The prompt's frames: the opening one takes nothing, then Confirm on the name
        // offered.
        let answer = w.resource_scope(|w, mut prompt: Mut<NamePrompt>| {
            let mut flags = w.resource_mut::<crate::UiFlags>();
            assert_eq!(prompt.pick(Pick::Confirm, &mut flags), None, "first frame");
            prompt.tick();
            prompt.pick(Pick::Confirm, &mut flags)
        });
        assert_eq!(answer, Some(Some("Anna".into())));
        assert!(!w.resource::<crate::UiFlags>().paused, "the prompt let go");
        assert!(crate::course_run::answer(
            &mut w.resource_mut::<Runs>(),
            answer.unwrap()
        ));
        // The cones come out, then the run is armed.
        let n = (CONE_FADE_S / crate::sim::DT).ceil() as usize + 2;
        for _ in 0..n {
            frame(&mut w, &still);
        }
        assert_eq!(phase(&w), Some(Phase::Armed));
        let out = w
            .resource::<crate::SimRes>()
            .0
            .cones_out
            .iter()
            .filter(|o| **o)
            .count();
        let lot = w.resource::<crate::SimRes>().0.layout.lot_cones;
        assert!(
            out > lot,
            "the yard's cones out ({out} with the lot's {lot})"
        );
        // Driven off: the clock runs, under the name.
        let go = crate::shaping::RawInput {
            throttle: 0.6,
            ..Default::default()
        };
        for _ in 0..3000 {
            frame(&mut w, &go);
            if phase(&w) == Some(Phase::Running) {
                break;
            }
        }
        assert_eq!(phase(&w), Some(Phase::Running), "timed");
        for _ in 0..1000 {
            frame(&mut w, &go);
        }
        let runs = w.resource::<Runs>();
        let run = &runs.run.as_ref().unwrap().1;
        assert!(run.total() > 0.5, "the clock ran: {}", run.total());
        assert_eq!(
            run.entrant.as_ref().and_then(|e| e.name.as_deref()),
            Some("Anna")
        );
    }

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
