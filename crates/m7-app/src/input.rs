//! The player's devices → their seat, once a drawn frame (`gather_input`; the shaping itself
//! lives in `controls::shaping`, at the physics rate), and what the functions asked for do
//! (`act`: the shifts, camera, body mode, help, reset, pause). Also the scripted
//! driver (`autodrive`).

use m7_scene::roads::{Roads, Stretch, Which, AROUND};
use crate::audio::EngineAudio;
use crate::camera::CamState;
use crate::car_view::ViewSettings;
use crate::controls::actions::Reading;
use crate::controls::driver::read_keyboard;
use crate::controls::figures::{FigureGroup, GROUPS};
use crate::controls::function::{FunctionSet, Kind};
use crate::controls::players::players;
use crate::controls::settings::Settings;
use crate::controls::shaping::RawInput;
use crate::controls::{bindings, DeviceKind, Function, Seat, Source};
use crate::wheel::Func;
use crate::{SimRes, UiFlags};
use bevy::prelude::*;
use std::collections::BTreeMap;

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Seat>()
            .init_resource::<FiguresUnsaved>()
            .init_resource::<crate::globe_jump::Going>()
            .init_resource::<crate::globe::Ask>()
            .add_systems(Last, save_figures_on_exit.in_set(bevy::app::OnAppExitSystems))
            .add_systems(
                Update,
                (
                    crate::wheel::track_raw,
                    gather_input,
                    act,
                    crate::globe_jump::arrive,
                    crate::cars::options::save_on_change,
                    save_figures_on_change,
                )
                    .chain()
                    .in_set(crate::Stage::Input),
            );
    }
}

/// The figures as last looked at, and the kinds whose figures have changed with the change not
/// yet saved, by their word (`FigureGroup::word`), with when each last did [s of the game's
/// clock].
#[derive(Resource, Default)]
struct FiguresUnsaved {
    seen: Option<Settings>,
    since: BTreeMap<&'static str, f64>,
}

impl FiguresUnsaved {
    /// Looks at the figures: the kinds changed since the last look are unsaved from `now`.
    fn look(&mut self, set: Settings, now: f64) {
        if let Some(before) = self.seen.replace(set) {
            for g in GROUPS.iter().filter(|g| g.differs(&before, &set)) {
                self.since.insert(g.word(), now);
            }
        }
    }
}

/// How long a kind's figures rest after a change before they are saved [s].
const SAVE_AFTER: f64 = 0.5;

/// Saves the figures of each kind of device, and the aids', with the player's files when they
/// have changed, however that was (the drawer, the control channel), and rested: that kind's
/// file alone. Tool runs save nothing.
fn save_figures_on_change(
    sim: Res<SimRes>,
    choice: Option<Res<crate::cars::CarChoice>>,
    time: Res<Time>,
    mut unsaved: ResMut<FiguresUnsaved>,
    mut ui: Option<ResMut<crate::control::ControlUi>>,
) {
    let now = time.elapsed_secs_f64();
    unsaved.look(*sim.0.cars[0].controller.hands().settings(), now);
    for g in GROUPS {
        if unsaved.since.get(g.word()).is_some_and(|t| now - t >= SAVE_AFTER) {
            unsaved.since.remove(g.word());
            let said = save_figures_now(*g, &sim, choice.as_deref());
            if let (Some(said), Some(ui)) = (said, ui.as_mut()) {
                ui.toasts.push((said, now + SAVED_SECS));
            }
        }
    }
}

/// A change not yet at rest is saved when the game is left by Esc or by closing its window,
/// so leaving right after a change keeps it: also one made in this very frame, after the
/// look above. (In the set the engine runs after its own systems that ask to leave; a quit
/// from the system's menu ends the game with no frame after it, and is not seen here.)
fn save_figures_on_exit(
    sim: Res<SimRes>,
    choice: Option<Res<crate::cars::CarChoice>>,
    mut leaving: MessageReader<AppExit>,
    mut unsaved: ResMut<FiguresUnsaved>,
) {
    if leaving.read().next().is_some() {
        unsaved.look(*sim.0.cars[0].controller.hands().settings(), 0.0);
        let left = std::mem::take(&mut unsaved.since);
        for g in GROUPS.iter().filter(|g| left.contains_key(g.word())) {
            if let Some(said) = save_figures_now(*g, &sim, choice.as_deref()) {
                info!("{said}");
            }
        }
    }
}

/// How long the line of a save that kept a refused file aside stays [s].
const SAVED_SECS: f64 = 8.0;

/// The driven car's figures of a kind written to the player's file, in a game run only. What the
/// player is told: that their file was refused and where it is kept.
fn save_figures_now(
    g: &dyn FigureGroup,
    sim: &SimRes,
    choice: Option<&crate::cars::CarChoice>,
) -> Option<String> {
    if !choice.is_some_and(|c| c.persist) {
        return None;
    }
    let set = sim.0.cars[0].controller.hands().settings();
    match g.save(&crate::paths::dirs().config, set) {
        Ok(kept) => kept.map(|to| {
            let (title, to) = (g.title(), to.display());
            format!("{title}: saved; your file with a mistake in it is kept as {to}")
        }),
        Err(e) => {
            warn!("saving the figures of {}: {e}", g.title());
            None
        }
    }
}

pub(crate) fn deadzone(v: f32, dz: f32) -> f32 {
    if v.abs() < dz {
        0.0
    } else {
        (v - dz * v.signum()) / (1.0 - dz)
    }
}

/// An input of a plain gamepad, as its built-in map uses it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PadIn {
    /// A stick's axis as a position.
    Stick(GamepadAxis),
    /// A trigger's travel as a position.
    Trigger(GamepadButton),
    Button(GamepadButton),
    /// A push of a stick past 60 % as one press (re-armed under 30 %): up or right when
    /// `true`, down or left otherwise.
    Push(GamepadAxis, bool),
}

impl PadIn {
    /// The raw input it reads, as the Controller tab's raw list names it.
    pub(crate) fn source(self) -> crate::wheel::Source {
        match self {
            PadIn::Stick(a) | PadIn::Push(a, _) => crate::wheel::Source::Axis(a),
            PadIn::Trigger(b) | PadIn::Button(b) => crate::wheel::Source::Button(b),
        }
    }

    /// Its name on the screen.
    pub(crate) fn label(self) -> String {
        match self {
            PadIn::Push(_, up) => {
                let across = matches!(self, PadIn::Push(GamepadAxis::LeftStickX | GamepadAxis::RightStickX, _));
                let way = match (across, up) {
                    (true, true) => "right",
                    (true, false) => "left",
                    (false, true) => "up",
                    (false, false) => "down",
                };
                format!("{} {way}", self.source().label())
            }
            _ => self.source().label(),
        }
    }

    /// Whether a raw value of its input has it on (a position: moved off its rest).
    pub(crate) fn on(self, v: f32) -> bool {
        match self {
            PadIn::Push(_, up) => v.abs() > 0.6 && (v > 0.0) == up,
            PadIn::Button(_) => v > 0.5,
            PadIn::Stick(_) | PadIn::Trigger(_) => v.abs() > 0.02,
        }
    }

    /// How far it is moved, 0..1, for a function that is held: a button whole, a stick's push
    /// and a trigger by their travel past the rest.
    pub(crate) fn travel(self, pad: &Gamepad) -> f64 {
        // (A little over the steering's deadzone, 0.08: here a drift would turn the earth for
        // as long as the globe is open. A choice.)
        let past = |v: Option<f32>| deadzone(v.unwrap_or(0.0), 0.12) as f64;
        match self {
            PadIn::Stick(a) => past(pad.get(a)).abs(),
            PadIn::Push(a, up) => (past(pad.get(a)) * if up { 1.0 } else { -1.0 }).max(0.0),
            PadIn::Trigger(b) => past(pad.get(b)),
            PadIn::Button(b) => pad.pressed(b) as i32 as f64,
        }
    }

    /// Whether it is a button that went down in this frame.
    pub(crate) fn pressed(self, pad: &Gamepad) -> bool {
        matches!(self, PadIn::Button(b) if pad.just_pressed(b))
    }

    /// Let go: a stick near its middle (a worn one's rest is some way off it), a trigger near its
    /// top (choices).
    fn at_rest(self, pad: &Gamepad) -> bool {
        match self {
            PadIn::Stick(a) => pad.get(a).unwrap_or(0.0).abs() < 0.25,
            PadIn::Push(a, _) => pad.get(a).unwrap_or(0.0).abs() < 0.3,
            PadIn::Trigger(b) => pad.get(b).unwrap_or(0.0) < 0.1,
            PadIn::Button(b) => !pad.pressed(b),
        }
    }

    /// How far it is pressed or pushed (0..1; a stick's position -1..1), a stick's rest taken
    /// off as for the steering: what flies the course map.
    pub(crate) fn amount(self, pad: &Gamepad) -> f64 {
        let axis = |a: GamepadAxis| f64::from(deadzone(pad.get(a).unwrap_or(0.0), 0.08));
        match self {
            PadIn::Button(b) => f64::from(u8::from(pad.pressed(b))),
            PadIn::Trigger(b) => f64::from(pad.get(b).unwrap_or(0.0)).clamp(0.0, 1.0),
            PadIn::Stick(a) => axis(a),
            PadIn::Push(a, up) => (if up { axis(a) } else { -axis(a) }).max(0.0),
        }
    }
}

/// Under an overlay that holds the game still (`UiFlags::frozen`), what was held for the car and
/// what was pressed for the overlay. Held without a break since before, an input acts at once when
/// the game goes on (the driver never let go of the brake); one that was at rest at any moment
/// under the overlay does nothing for the car until it is released.
#[derive(Default)]
pub(crate) struct StillHeld {
    /// Held for the car.
    keys: Vec<KeyCode>,
    pad: Vec<PadIn>,
    wheel: Vec<Func>,
    /// To be released first.
    wait_keys: Vec<KeyCode>,
    wait_pad: Vec<PadIn>,
    wait_wheel: Vec<Func>,
}

impl StillHeld {
    /// Once a frame, whether the game holds still in it or not. (Of a wheel its buttons: the rim
    /// and the pedals are where they are.)
    fn look(
        &mut self,
        frozen: bool,
        keys: &ButtonInput<KeyCode>,
        pad: Option<&Gamepad>,
        wheel: &crate::wheel::WheelInput,
    ) {
        let held = |i: &PadIn| pad.is_some_and(|p| !i.at_rest(p));
        let on: Vec<PadIn> = PAD_MAP.iter().map(|m| m.0).filter(held).collect();
        let down: Vec<KeyCode> = keys.get_pressed().copied().collect();
        fn sort<T: PartialEq + Copy>(frozen: bool, now: &[T], car: &mut Vec<T>, wait: &mut Vec<T>) {
            let but = |of: &[T]| now.iter().filter(|i| !of.contains(i)).copied().collect();
            if frozen {
                car.retain(|i| now.contains(i));
                *wait = but(car);
            } else {
                wait.retain(|i| now.contains(i));
                *car = but(wait);
            }
        }
        sort(frozen, &down, &mut self.keys, &mut self.wait_keys);
        sort(frozen, &on, &mut self.pad, &mut self.wait_pad);
        let turned = |f: &Func| wheel.held[f.idx()];
        let on: Vec<Func> = Func::ALL.into_iter().filter(turned).collect();
        sort(frozen, &on, &mut self.wheel, &mut self.wait_wheel);
    }

    /// The keyboard without the keys that wait (none: nothing waits).
    fn keys_for_the_car(&self, keys: &ButtonInput<KeyCode>) -> Option<ButtonInput<KeyCode>> {
        if self.wait_keys.is_empty() {
            return None;
        }
        let mut k = keys.clone();
        k.reset_all();
        for key in keys.get_pressed().filter(|k| !self.wait_keys.contains(k)) {
            k.press(*key);
        }
        Some(k)
    }
}

/// What a plain gamepad gives, the whole of its built-in map (Xbox layout: A is South, B
/// East, X West, Y North): `gather_input` drives by it and the Controller tab lists it.
pub(crate) const PAD_MAP: [(PadIn, Function); 19] = [
    (PadIn::Stick(GamepadAxis::LeftStickX), Function::Steer),
    (PadIn::Trigger(GamepadButton::RightTrigger2), Function::Throttle),
    (PadIn::Trigger(GamepadButton::LeftTrigger2), Function::Brake),
    (PadIn::Button(GamepadButton::East), Function::ShiftUp),
    (PadIn::Button(GamepadButton::RightTrigger), Function::ShiftUp),
    (PadIn::Button(GamepadButton::South), Function::ShiftDown),
    (PadIn::Button(GamepadButton::LeftTrigger), Function::ShiftDown),
    (PadIn::Button(GamepadButton::West), Function::Handbrake),
    (PadIn::Button(GamepadButton::North), Function::Camera),
    (PadIn::Button(GamepadButton::Select), Function::Reset),
    (PadIn::Button(GamepadButton::Start), Function::Help),
    (PadIn::Button(GamepadButton::RightThumb), Function::Neutral),
    // Start the timed run (stopped in a start box).
    (PadIn::Button(GamepadButton::DPadDown), Function::StartRun),
    // Restart the timed run (circuit, yard, a race).
    (PadIn::Button(GamepadButton::DPadUp), Function::RestartRun),
    // The car's own control (the roof, the 4x4 lever), as X.
    (PadIn::Button(GamepadButton::DPadLeft), Function::CarControl),
    // The minimap near / wide / off.
    (PadIn::Button(GamepadButton::DPadRight), Function::Minimap),
    // Right stick up / down: one shift per push.
    (PadIn::Push(GamepadAxis::RightStickY, true), Function::ShiftUp),
    (PadIn::Push(GamepadAxis::RightStickY, false), Function::ShiftDown),
    // The course map, in a start box before the start (`course_run::before_the_start`).
    (PadIn::Button(GamepadButton::LeftThumb), Function::CourseMap),
];

/// What the same gamepad gives while the course map is open, which reads it itself
/// (`course_map`); a stick's push there is as far as it goes (`PadIn::amount`). B leaves by
/// `esc`'s one rule.
pub(crate) const MAP_PAD: [(PadIn, Function); 19] = [
    (PadIn::Push(GamepadAxis::LeftStickY, true), Function::MapForward),
    (PadIn::Push(GamepadAxis::LeftStickY, false), Function::MapBack),
    (PadIn::Push(GamepadAxis::LeftStickX, false), Function::MapLeft),
    (PadIn::Push(GamepadAxis::LeftStickX, true), Function::MapRight),
    (PadIn::Trigger(GamepadButton::RightTrigger2), Function::MapUp),
    (PadIn::Trigger(GamepadButton::LeftTrigger2), Function::MapDown),
    (PadIn::Push(GamepadAxis::RightStickX, false), Function::MapTurnLeft),
    (PadIn::Push(GamepadAxis::RightStickX, true), Function::MapTurnRight),
    (PadIn::Push(GamepadAxis::RightStickY, true), Function::MapPitchUp),
    (PadIn::Push(GamepadAxis::RightStickY, false), Function::MapPitchDown),
    (PadIn::Button(GamepadButton::LeftTrigger), Function::MapRollLeft),
    (PadIn::Button(GamepadButton::RightTrigger), Function::MapRollRight),
    (PadIn::Button(GamepadButton::RightThumb), Function::MapLevel),
    (PadIn::Button(GamepadButton::DPadLeft), Function::MapPrevLine),
    (PadIn::Button(GamepadButton::DPadRight), Function::MapNextLine),
    (PadIn::Button(GamepadButton::DPadUp), Function::MapFirst),
    (PadIn::Button(GamepadButton::DPadDown), Function::MapLast),
    (PadIn::Button(GamepadButton::South), Function::MapNote),
    (PadIn::Button(GamepadButton::East), Function::Back),
];

/// The same gamepad on the globe, where none of the rows above acts (`globe::Hands`).
pub(crate) const PAD_GLOBE: [(PadIn, Function); 12] = [
    (PadIn::Push(GamepadAxis::LeftStickX, false), Function::GlobePanWest),
    (PadIn::Push(GamepadAxis::LeftStickX, true), Function::GlobePanEast),
    (PadIn::Push(GamepadAxis::LeftStickY, true), Function::GlobePanNorth),
    (PadIn::Push(GamepadAxis::LeftStickY, false), Function::GlobePanSouth),
    (PadIn::Button(GamepadButton::DPadLeft), Function::GlobePanWest),
    (PadIn::Button(GamepadButton::DPadRight), Function::GlobePanEast),
    (PadIn::Button(GamepadButton::DPadUp), Function::GlobePanNorth),
    (PadIn::Button(GamepadButton::DPadDown), Function::GlobePanSouth),
    (PadIn::Trigger(GamepadButton::RightTrigger2), Function::GlobeIn),
    (PadIn::Trigger(GamepadButton::LeftTrigger2), Function::GlobeOut),
    (PadIn::Button(GamepadButton::South), Function::GlobeDrive),
    (PadIn::Button(GamepadButton::East), Function::Back),
];

/// Reads the player's devices into their seat: the positions asked for, what gave them, and
/// the functions pressed and held. What a function does is `act`'s, right after.
#[allow(clippy::too_many_arguments)]
pub(crate) fn gather_input(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<(Entity, &Gamepad)>,
    mut wheel: ResMut<crate::wheel::WheelState>,
    mut seat: ResMut<Seat>,
    mut sim: ResMut<SimRes>,
    flags: Res<UiFlags>,
    capture: Res<crate::UiCapture>,
    (mut rstick_held, mut still): (Local<bool>, Local<StillHeld>),
    touch: Res<crate::touch_view::TouchFrameRes>,
    (mut prompt, pane, quit, runs): (
        ResMut<crate::name_prompt::NamePrompt>,
        Res<crate::records_pane::RecordsPane>,
        Res<crate::esc::QuitCard>,
        Res<crate::course_run::Runs>,
    ),
    // (Which way the wheel is turned for the prompt's picks: `wheel_picks`.)
    mut steer_held: Local<i8>,
    // (The frames gathered so far, for `--keys`.)
    mut frame_no: Local<u64>,
    mut globe: Option<ResMut<crate::globe::Hands>>,
) {
    let asked = seat.begin_frame();
    // Flick steering switch (Controller tab, `controls.json`).
    asked.flick = wheel.settings.flick_steer;
    // Paused (replaying): `act` holds still what would move the live car.
    asked.live = !flags.paused;
    // A tool run's presses (`--keys`), as if their keys were pressed in this frame (put
    // with the keyboard's, below).
    *frame_no += 1;
    let mut scripted = FunctionSet::default();
    for &(at, f) in SCRIPTED.get().map_or(&[][..], |v| &v[..]) {
        scripted.insert_if(f, at == *frame_no);
    }
    let said = |how: &str| {
        for f in scripted.iter() {
            info!("--keys: {} {how} at frame {}", f.def().key, *frame_no);
        }
    };
    if let Some(h) = &mut globe {
        **h = Default::default();
    }
    // Plain gamepad: the most recently used one that is not a bound wheel (none while binding).
    let pad_e = wheel
        .pick_pad(gamepads.iter().map(|(e, _)| e))
        .filter(|_| wheel.capture.is_none());
    let pad = pad_e.and_then(|e| gamepads.get(e).ok()).map(|(_, p)| p);
    // (Read once a frame whatever has the controls, so no button press is left over for
    // afterwards.)
    let wi = wheel.poll();
    still.look(flags.frozen, &keys, pad, &wi);
    // Note mode: no driving, no shifts or resets queued, no toggles (the keys type the
    // notes). (On the globe, which holds the game too, the controllers work the globe.)
    if flags.frozen {
        if let Some(h) = &mut globe {
            **h = crate::globe::Hands::read(pad, &wi);
        }
        // (A stick off its middle when the game goes on is a push already made.)
        let ry = pad.and_then(|p| p.get(GamepadAxis::RightStickY));
        *rstick_held = ry.is_some_and(|v| v.abs() >= 0.3);
        said("dropped (the game holds the keys)");
        return;
    }
    // "Who's driving?" has every key and button (as note mode): no driving, no Esc quit,
    // no pause, no shortcut. The wheel is read for its picks, which the prompt takes (its
    // own system reads the controller and the keyboard).
    if prompt.is_open() {
        let picks = crate::name_prompt::wheel_picks(&wi, &mut steer_held);
        prompt.queue(picks);
        said("dropped (the game holds the keys)");
        return;
    }
    // The records pane and the quit card have them too (their own systems read the
    // controller and the keys).
    if pane.is_open() || quit.open {
        said("dropped (the game holds the keys)");
        return;
    }
    if flags.autodrive {
        asked.raw = autodrive(&mut sim.0);
        asked.from = Source::default();
        asked.pressed = scripted;
        said("pressed");
        return;
    }
    // While a drawer text field has the keyboard (or the Keyboard tab is waiting for a key),
    // keys type text instead of driving.
    let kb = !capture.keyboard;
    // Paused (replaying): the replay's own keys (Space, arrows, brackets, Home, End) work
    // the replay only, so a one-shot function that shares one of them holds still; Pause is
    // the exception, so it can end the replay whatever its key (and the replay then leaves
    // its key alone, see `telemetry`).
    let paused = !asked.live;
    let read = if kb {
        let given = read_keyboard(&wheel.keys, players(), &keys, paused);
        // (One car, and player 1 drives it.)
        let mut read = given.seat(1).merged(given.shared);
        if let Some(k) = still.keys_for_the_car(&keys) {
            let car = read_keyboard(&wheel.keys, players(), &k, paused);
            let car = car.seat(1).merged(car.shared).held;
            read.held = read.held.minus(read.held.minus(car));
        }
        read
    } else {
        Reading::default()
    };
    let fixed = |f: Function| kb && bindings::keyboard().fixed_pressed(&keys, f);
    // (The driving keys are positions, not presses.)
    let one_shot = |f: Function| f.def().kind == Kind::Press;

    let mut r = RawInput::default();
    // The bound keys (Keyboard tab; by default the arrows and W A S D) drive.
    let key_left = read.held.contains(Function::SteerLeft);
    let key_right = read.held.contains(Function::SteerRight);
    let key_thr = read.held.contains(Function::Throttle);
    let key_brk = read.held.contains(Function::Brake);
    r.steer = (key_right as i32 - key_left as i32) as f64;
    // (The pedal keys press as far as the settings of the hands they go to say.)
    let feel = &sim.0.cars[0].controller.hands().settings().keys;
    let pressed = |key: bool, full: f64| if key { full } else { 0.0 };
    r.throttle = pressed(key_thr, feel.throttle.full_press);
    r.brake = pressed(key_brk, feel.brake.full_press);
    asked.from = Source {
        steer: Some(DeviceKind::Keyboard),
        pedals: Some(DeviceKind::Keyboard),
    };

    asked.held = read.held;
    asked.pressed = read.pressed.union(scripted);
    said("pressed");
    // (Fixed keys.)
    asked
        .pressed
        .insert_if(Function::Help, fixed(Function::Help));
    // (Esc keeps its fixed place in the function table, so no binding can take it; what it
    // does is `esc`'s one rule, read there.)
    asked
        .pressed
        .insert_if(Function::Quit, fixed(Function::Quit));

    let mut active = if pad.is_some() {
        "pad".to_string()
    } else {
        "keyboard".to_string()
    };
    let mut live_pad = [0.0; 3];
    if let Some(pad) = pad {
        // (The positions of the map's sticks and triggers; nothing mapped reads 0.)
        let at = |f: Function| {
            let live = PAD_MAP.iter().filter(|(i, _)| !still.wait_pad.contains(i));
            let found = live.into_iter().find_map(|(i, g)| match i {
                PadIn::Stick(a) if *g == f => Some(pad.get(*a)),
                PadIn::Trigger(b) if *g == f => Some(pad.get(*b)),
                _ => None,
            });
            found.flatten().unwrap_or(0.0)
        };
        let sx = deadzone(at(Function::Steer), 0.08);
        let thr = at(Function::Throttle);
        let brk = at(Function::Brake);
        live_pad = [
            sx as f64,
            (thr as f64).clamp(0.0, 1.0),
            (brk as f64).clamp(0.0, 1.0),
        ];
        // Response curves (Controller tab; progressive by default: half stick asks for a
        // quarter, full lock only at the end), before the stick law / pedal smoothing.
        use crate::controls::shaping::curve::Control;
        let resp = wheel.response.gamepad;
        if !key_left && !key_right {
            r.steer = resp.get(Control::Steer).apply_signed(live_pad[0]);
            r.stick_travel = Some(live_pad[0]);
            r.analog_steer = true;
            asked.from.steer = Some(DeviceKind::Controller);
        }
        if !key_thr && !key_brk && (thr > 0.02 || brk > 0.02 || r.analog_steer) {
            r.throttle = resp.get(Control::Throttle).apply(live_pad[1]);
            r.brake = resp.get(Control::Brake).apply(live_pad[2]);
            r.analog_pedals = true;
            asked.from.pedals = Some(DeviceKind::Controller);
        }
        // A stick's pushes: one press per push (past 60 %, re-armed under 30 %).
        let pushed = PAD_MAP.iter().find_map(|(i, _)| match i {
            PadIn::Push(..) if still.wait_pad.contains(i) => None,
            PadIn::Push(a, _) => Some(pad.get(*a).unwrap_or(0.0)),
            _ => None,
        });
        let ry = pushed.unwrap_or(0.0);
        let push = !*rstick_held && ry.abs() > 0.6;
        if push {
            *rstick_held = true;
        } else if ry.abs() < 0.3 {
            *rstick_held = false;
        }
        for (i, f) in PAD_MAP {
            if still.wait_pad.contains(&i) {
                continue;
            }
            match i {
                PadIn::Button(b) => {
                    // (On the touch layer Start is the controller's Menu button: it opens
                    // the touch menu, `touch_menu`, whose Help row is the help.)
                    if b == GamepadButton::Start && touch.0.enabled {
                        continue;
                    }
                    // (A thumb may press the steering stick while driving: the map opens from
                    // a gamepad in a start box alone, before the start; not under a replay, a
                    // card or a menu, which pause the game. And standing past the finish of a try of a race
                    // being made, whose next step is there.)
                    let ready = !paused && (crate::course_run::before_the_start(&runs) || crate::course_run::try_is_over(&runs));
                    if f == Function::CourseMap && !ready {
                        continue;
                    }
                    asked.held.insert_if(f, pad.pressed(b));
                    asked
                        .pressed
                        .insert_if(f, one_shot(f) && pad.just_pressed(b));
                }
                PadIn::Push(_, up) => asked.pressed.insert_if(f, push && (ry > 0.0) == up),
                PadIn::Stick(_) | PadIn::Trigger(_) => {}
            }
        }
    }

    // Touch (iOS, `--touch`): steering and pedals while a finger holds them, over the pad;
    // keys still win. Linear, through the stick law and the analogue pedal path, with no
    // flick steering while a finger steers.
    let touch_steer =
        crate::touch::apply_to_raw(&touch.0, &mut r, key_left || key_right, key_thr || key_brk);
    let touch_pedals = touch.0.throttle.is_some() || touch.0.brake.is_some();
    if touch_steer {
        asked.flick = false;
        asked.from.steer = Some(DeviceKind::Touch);
    }
    if touch_pedals && !key_thr && !key_brk {
        asked.from.pedals = Some(DeviceKind::Touch);
    }
    if touch_steer || touch_pedals {
        active = "touch".to_string();
    }
    asked.held.insert_if(Function::Handbrake, touch.0.handbrake);
    for (f, on) in [
        (Function::CarControl, touch.0.own_control),
        (Function::ShiftUp, touch.0.shift_up),
        (Function::ShiftDown, touch.0.shift_down),
        (Function::Reset, touch.0.reset),
        (Function::Camera, touch.0.camera),
        (Function::Help, touch.0.help),
        (Function::Pause, touch.0.pause),
    ] {
        asked.pressed.insert_if(f, on);
    }

    if wheel.live_pad != live_pad {
        wheel.live_pad = live_pad;
    }

    // Bound wheel / pedals: they win for the functions they bind (keys still override while
    // held), with no shaping and no aids (only their response curve, linear by default).
    if let Some(s) = wi.steer {
        if !key_left && !key_right {
            r.steer = s;
            r.direct_steer = true;
            r.analog_steer = false;
            asked.from.steer = Some(DeviceKind::Wheel);
        }
    }
    if (wi.throttle.is_some() || wi.brake.is_some()) && !key_thr && !key_brk {
        r.throttle = wi.throttle.unwrap_or(0.0);
        r.brake = wi.brake.unwrap_or(0.0);
        r.direct_pedals = true;
        r.analog_pedals = false;
        asked.from.pedals = Some(DeviceKind::Wheel);
    }
    r.clutch = wi.clutch.unwrap_or(0.0);
    for w in Func::ALL {
        let f = Function::from(w);
        // (The globe's: read above, while it is open.)
        if !f.def().when.driving {
            continue;
        }
        asked.held.insert_if(f, wi.held[w.idx()] && !still.wait_wheel.contains(&w));
        asked
            .pressed
            .insert_if(f, one_shot(f) && wi.pressed[w.idx()]);
    }
    // Its D-pad does what a gamepad's does, a direction bound to something else apart.
    for (f, now) in wi.dpad.given(&PAD_MAP, |f| f.def().when.driving) {
        asked.pressed.insert_if(f, one_shot(f) && now);
    }
    // (On or off, whichever device holds it.)
    if asked.held.contains(Function::Handbrake) {
        r.handbrake = 1.0;
    }
    if let Some(name) = &wi.device {
        let short: String = name.chars().take(28).collect();
        active = format!("wheel ({short})");
    }
    if wheel.active != active {
        wheel.active = active;
    }
    asked.raw = r;
}

/// What the functions pressed this frame do, whatever device gave them (`gather_input`,
/// just before, filled the seat). Those of the drawer, the replay, the cards and the
/// screenshot are their own modules'.
#[allow(clippy::too_many_arguments)]
pub(crate) fn act(
    seat: Res<Seat>,
    mut sim: ResMut<SimRes>,
    mut view: ResMut<ViewSettings>,
    // (Player 1's view and map: the keys act on the first, `views::ViewId::FIRST`.)
    mut views: Query<(&crate::views::ViewId, &mut CamState)>,
    mut maps: Query<(&crate::views::ViewId, &mut crate::minimap::MinimapMode)>,
    mut flags: ResMut<UiFlags>,
    mut audio: Option<ResMut<EngineAudio>>,
    mut scene_msg: ResMut<crate::control::ControlUi>,
    time: Res<Time>,
    choice: Res<crate::cars::CarChoice>,
    menu: Res<crate::touch_menu::TouchMenu>,
    runs: Res<crate::course_run::Runs>,
    mut going: ResMut<crate::globe_jump::Going>,
    // (One parameter for these: a system takes at most 16.)
    (mut run_ask, mut start_ask, mut reset_ask, mut globe_ask): (
        ResMut<crate::course_run::RestartAsk>,
        ResMut<crate::course_run::StartAsk>,
        ResMut<crate::course_run::ResetAsk>,
        ResMut<crate::globe::Ask>,
    ),
) {
    let asked = seat.frame();
    if sim.0.aids.flick != asked.flick {
        sim.0.aids.flick = asked.flick;
    }
    if asked.pressed.is_empty() {
        return;
    }
    let pressed = |f: Function| asked.pressed.contains(f);
    // Paused (replaying): the live car stays exactly as it stopped, so no shifts or
    // resets are queued; the arrow keys and Space drive the replay instead.
    // (As the frame's input was read: `Actions::live`.)
    let live = asked.live;
    // (The car's own control keeps each car's way from before the two merged: a roof
    // opens and closes while paused, it is no part of the live car's motion; the 4x4
    // lever does not, as the shifts.)
    if pressed(Function::CarControl) && (live || crate::cars::has_sunroof(sim.0.cars[0].kind)) {
        if let Some(said) = car_control(&mut sim.0, choice.persist) {
            scene_msg.toast(said, scene_msg_now(&time) + 4.0);
        }
    }
    if pressed(Function::Neutral) && live {
        sim.0.cars[0].queue_neutral();
    }
    if pressed(Function::ShiftUp) && live {
        sim.0.cars[0].queue_shift(true);
    }
    if pressed(Function::ShiftDown) && live {
        sim.0.cars[0].queue_shift(false);
    }
    if pressed(Function::Reset) && live {
        // On the Scrub Loop or the Test Yard: to a safe spot nearby (`course_run`).
        let c = sim.0.cars[0].car.cg_position();
        if sim.0.lot_point(c.x, c.z).is_some_and(crate::course_run::in_a_place) {
            reset_ask.0 = true;
        } else {
            sim.0.reset_in_place(0);
        }
    }
    if pressed(Function::RestartRun) && live {
        run_ask.0 = true;
    }
    // (Taken by `course_run`, which opens "Who's driving?" only standing in a start box.)
    if pressed(Function::StartRun) && live {
        start_ask.0 = true;
    }
    if pressed(Function::BackToStart) && live {
        back_to_start(&mut sim.0);
    }
    let first = crate::views::ViewId::FIRST;
    if pressed(Function::Camera) {
        if let Some((_, mut cam)) = views.iter_mut().find(|v| *v.0 == first) {
            cam.mode = cam.mode.next();
        }
    }
    if pressed(Function::Body) {
        view.body_mode = view.body_mode.next();
    }
    if pressed(Function::Lights) {
        sim.0.cars[0].lamps.step();
    }
    if pressed(Function::SignalLeft) {
        sim.0.cars[0].lamps.push(crate::lamps::Side::Left);
    }
    if pressed(Function::SignalRight) {
        sim.0.cars[0].lamps.push(crate::lamps::Side::Right);
    }
    if pressed(Function::Engine) {
        next_engine(&mut sim.0);
    }
    if pressed(Function::Car) && live {
        // Next car, where this one stands; the choice is saved for the next run.
        let next = sim.0.cars[0].kind.next();
        if let Err(e) = choose_car(&mut sim.0, next, choice.persist) {
            warn!("{e}");
        }
    }
    if pressed(Function::NextScene) && live {
        let said = match next_scene(&mut sim.0, &runs, &mut going) {
            Ok(None) => None,
            Ok(Some(place)) => Some((crate::hud::ascii(&place), 3.0, false)),
            Err(e) => Some((e, 6.0, true)),
        };
        if let Some((text, seconds, failed)) = said {
            if failed {
                warn!("G: {text}");
            } else {
                info!("G: {text}");
            }
            scene_msg.toast(text, scene_msg_now(&time) + seconds);
        }
    }
    // (The open globe reads its key itself, `globe::toggle`: the game holds still under it.)
    if pressed(Function::Globe) && live {
        if let Err(e) = globe_ask.open(&runs) {
            scene_msg.toast(e, scene_msg_now(&time) + 6.0);
        }
    }
    if pressed(Function::InputAids) {
        sim.0.aids.traction = !sim.0.aids.traction;
    }
    if pressed(Function::Help) {
        flags.help = !flags.help;
    }
    // (Not while the touch menu is open: it holds the pause until it closes.)
    if pressed(Function::Pause) && !menu.open {
        flags.paused = !flags.paused;
    }
    if pressed(Function::EngineSound) {
        engine_sound(audio.as_deref_mut());
    }
    if pressed(Function::Minimap) {
        if let Some((_, mut minimap)) = maps.iter_mut().find(|v| *v.0 == first) {
            minimap.step();
        }
    }
    // (Quit, Esc: `esc`, the one rule for what Esc closes and when it asks to quit.)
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
    if sim.cars[0].kind == kind {
        return Ok(());
    }
    sim.change_car_in_place(0, kind);
    info!("car: {}", kind.label());
    if persist {
        crate::cars::save_to(&crate::cars::file(), kind)?;
    }
    Ok(())
}

/// Scene `id`, the car at its start (`Sim::set_scene`). The next-scene key, the touch menu
/// and a Go to another scene (`course_run::go`) come here. During a timed run nothing
/// changes, and why is returned for the caller to show (`course_run::scene_held`); on an
/// error (the scene not baked) nothing changes either, it is logged and returned.
pub(crate) fn choose_scene(
    sim: &mut crate::sim::Sim,
    runs: &crate::course_run::Runs,
    id: crate::scene::SceneId,
) -> Result<(), String> {
    if let Some(why) = crate::course_run::scene_held(runs) {
        return Err(crate::course_run::held_text(runs, why));
    }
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

/// The next-place key (`next_scene` in the keyboard file): in a scene of bricks the next place, whose name is returned (in
/// another area of the folder: what the screen says while it opens, `going`); else
/// the next scene: the parking lot, then the world where this run has one to open; without one
/// the lot stays as it is and why is returned. During a timed run neither (`choose_scene`'s
/// rule and words).
pub(crate) fn next_scene(
    sim: &mut crate::sim::Sim,
    runs: &crate::course_run::Runs,
    going: &mut crate::globe_jump::Going,
) -> Result<Option<String>, String> {
    if let Some(why) = crate::course_run::scene_held(runs) {
        return Err(crate::course_run::held_text(runs, why));
    }
    if going.pending() {
        return Ok(None);
    }
    if let Some(stop) = crate::globe_jump::next_stop(sim) {
        if sim.world.as_ref().is_some_and(|w| w.area != stop.area) {
            return Ok(Some(going.ask(sim, stop)));
        }
        return crate::globe_jump::go_to(sim, &stop).map(Some);
    }
    let next = sim.scene.next();
    if next == sim.scene {
        return Err(crate::world_fetch::no_world());
    }
    choose_scene(sim, runs, next).map(|_| None)
}

/// The car back at the scene's start, the cones and the parked cars that were pushed put back (the restart key, the touch
/// menu).
pub(crate) fn back_to_start(sim: &mut crate::sim::Sim) {
    sim.reset_to_start(0);
    sim.reset_cones();
    sim.reset_parked();
}

/// The engine key: the next of the car's engines (the roadster's 2.0 l <-> 1.6 l, the cup
/// hatchback's cup <-> free intake); a car with one engine is left as it is. A car that
/// keeps its engine saves it with its other options in game runs
/// (`cars::options::save_on_change`), and the swap is logged. The touch menu's engine row
/// comes here too.
pub(crate) fn next_engine(sim: &mut crate::sim::Sim) {
    if !sim.cars[0].kind.engine_swap() {
        return;
    }
    let next =
        crate::cars::options::next_engine(sim.cars[0].kind, &sim.cars[0].car.params().engine.id);
    if sim.cars[0].set_engine(next).is_ok() && crate::cars::options::keeps_parts(sim.cars[0].kind) {
        info!("engine: {}", sim.cars[0].car.params().engine.name);
    }
}

/// The car's own control (its key, the gamepad's d-pad left, the wheel's button, the touch
/// layer's ROOF button): the roof if the car has one that opens (`open_close_sunroof`),
/// else the 4x4 lever (`transfer_lever::step`); nothing on a car with neither
/// (`cars::has_own_control`). What the driver is told, where there is something to tell.
pub(crate) fn car_control(sim: &mut crate::sim::Sim, persist: bool) -> Option<String> {
    if crate::cars::has_sunroof(sim.cars[0].kind) {
        open_close_sunroof(sim, persist);
        return None;
    }
    crate::transfer_lever::step(&mut sim.cars[0])
}

/// A roof that opens (the city car's fabric roof) opens or closes, saved with the car's
/// other options unless `persist` is off (a car without one: nothing happens, false).
pub(crate) fn open_close_sunroof(sim: &crate::sim::Sim, persist: bool) -> bool {
    if !crate::cars::toggle_sunroof(sim.cars[0].kind) {
        return false;
    }
    let open = crate::cars::options::roof_open(sim.cars[0].kind).unwrap_or(false);
    info!("sunroof: {}", if open { "open" } else { "closed" });
    if persist {
        if let Err(e) = crate::cars::options::save_now(sim.cars[0].kind, &sim.cars[0]) {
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

/// The road the road autodriver follows, by name (`--bench-road`; none: the main road,
/// road 0).
static AUTODRIVE_ROAD: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub fn set_autodrive_road(name: &str) {
    let _ = AUTODRIVE_ROAD.set(name.to_string());
}

/// The road the autodriver follows, at `p`: the scene's route, or the road `--bench-road`
/// names, the nearest of that name, else of the one name that holds it ("Ruggero": Corso
/// Ruggero). It is looked up once and kept by its number. A name the scene does not have
/// (on scene bricks: near the car), or a part of more than one name, stops the run: a
/// bench on another road than the one asked for would measure the wrong place. (`read`:
/// whether the ground round the car is read as far as a name is looked for.)
fn autodrive_street(roads: &dyn Roads, p: [f64; 2], read: bool) -> Option<Stretch> {
    static KEPT: std::sync::Mutex<Option<u32>> = std::sync::Mutex::new(None);
    let on = |which| roads.street_at(p[0], p[1], f64::INFINITY, which);
    let Some(name) = AUTODRIVE_ROAD.get() else {
        // (as far as scene bricks have their ground round the car)
        return roads.street_at(p[0], p[1], AROUND, Which::Route);
    };
    let mut kept = KEPT.lock().unwrap();
    if let Some(o) = kept.and_then(|id| on(Which::Road(id))) {
        return Some(o);
    }
    if kept.is_some() && roads.parts_near(p[0], p[1], AROUND).iter().all(|t| t.scene().roads.iter().all(|r| !r.name.contains(name.as_str()))) {
        // (driven on it before, and none of its ground is here)
        return None;
    }
    if !read {
        return None;
    }
    let parts = roads.parts_near(p[0], p[1], f64::INFINITY);
    let all = parts.iter().flat_map(|t| t.scene().roads.iter());
    let mut names: Vec<&str> = all.map(|r| r.name.as_str()).filter(|n| n.contains(name.as_str())).collect();
    names.sort_unstable();
    names.dedup();
    let full = match names.as_slice() {
        v if v.contains(&name.as_str()) => name.as_str(),
        [one] => one,
        [] => {
            eprintln!("--bench-road: this scene has no road named '{name}'");
            std::process::exit(1);
        }
        many => {
            eprintln!("--bench-road: '{name}' is in more than one road's name: {}", many.join(", "));
            std::process::exit(1);
        }
    };
    let o = on(Which::Named(full))?;
    *kept = Some(o.whole().id);
    Some(o)
}

/// The presses of `--keys`: (frame, function), set once at the start.
static SCRIPTED: std::sync::OnceLock<Vec<(u64, Function)>> = std::sync::OnceLock::new();

/// `--keys FRAME:FUNCTION,...`: the functions (by their names in files, `next_scene`,
/// `back_to_start`, ...) pressed in those frames of the run (counted from its first), as
/// a key of theirs would press them.
pub fn keys_of(spec: &str) -> Result<Vec<(u64, Function)>, String> {
    spec.split(',')
        .map(|one| {
            let (at, name) = one
                .trim()
                .split_once(':')
                .ok_or(format!("{one}: not FRAME:FUNCTION"))?;
            let at: u64 = at
                .trim()
                .parse()
                .map_err(|_| format!("{one}: {at} is not a frame number"))?;
            let f = Function::from_key(name.trim()).ok_or(format!("{one}: no function {name}"))?;
            Ok((at, f))
        })
        .collect()
}

/// Sets the presses of `--keys` (`keys_of`).
pub fn set_keys(spec: &str) -> Result<(), String> {
    let _ = SCRIPTED.set(keys_of(spec)?);
    Ok(())
}

pub fn set_autodrive_kmh(kmh: f64) {
    AUTODRIVE_KMH.store(
        kmh.clamp(5.0, 250.0).to_bits(),
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// `--autodrive` on a road scene: follow the right-hand lane centre of the main road (or
/// of the road `--bench-road` names) at about 50 km/h (pure pursuit on the road samples),
/// slowing for tight bends.
fn autodrive_road(sim: &mut crate::sim::Sim) -> RawInput {
    let tl = *sim.cars[0].car.telemetry();
    let pose = sim.cars[0].car.chassis_pose();
    let f = pose.rotation * m7_physics::nalgebra::Vector3::x();
    let yaw = (-f.z).atan2(f.x);
    let cg = sim.cars[0].car.cg_position();
    let mut r = RawInput {
        direct_steer: true,
        direct_pedals: true,
        ..Default::default()
    };
    let p = [cg.x, cg.z];
    let read = sim.world.as_ref().is_none_or(|w| w.ready_within(p, crate::globe_jump::ROAD_REACH));
    let Some(on) = sim.roads().and_then(|r| autodrive_street(r, p, read)) else {
        return r;
    };
    let ((t, ri), s) = (on.on_part(), on.s);
    let dir = if (yaw - on.yaw).cos() >= 0.0 { 1.0 } else { -1.0 };
    let lane = |s: f64| dir * crate::scene::lane_offset(on.section(s)).max(1.5);
    let v = tl.speed;
    let look = (0.9 * v).max(7.0);
    let (tp, _, _) = t.road_point(ri, s + dir * look, lane(s + dir * look));
    let fh = [f.x, f.z];
    let fl = fh[0].hypot(fh[1]).max(1e-9);
    let fh = [fh[0] / fl, fh[1] / fl];
    let rel = [tp[0] - cg.x, tp[1] - cg.z];
    let right = [-fh[1], fh[0]];
    let alpha = (rel[0] * right[0] + rel[1] * right[1]).atan2(rel[0] * fh[0] + rel[1] * fh[1]);
    let wb = sim.cars[0].car.params().wheelbase;
    let delta = (2.0 * wb * alpha.sin() / look).atan();
    // Road-wheel angle at full lock.
    let full = sim.cars[0].kind.autodrive_full_lock(&sim.cars[0].car);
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
    let open = on.open_ends();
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
    let up_rpm = 5500f64.min(sim.cars[0].car.params().engine.limiter_rpm - 500.0);
    let top = sim.cars[0].car.params().driveline.ratios.len() as i32;
    if sim.ticks.saturating_sub(last) > 1000 || last > sim.ticks {
        let shift = if gear <= 0 || (tl.rpm > up_rpm && gear < top) {
            Some(true)
        } else if tl.rpm < 1800.0 && gear > 1 {
            Some(false)
        } else {
            None
        };
        if let Some(up) = shift {
            sim.cars[0].queue_shift(up);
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
    // run on any thread): tests that drive it hold `the_script`.
    static LANE: AtomicU64 = AtomicU64::new(0x7ff8_0000_0000_0000);
    if sim.ticks < 100 {
        let p = sim.cars[0].car.cg_position();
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
    let mut feather = f64::from_bits(FEATHER.load(Ordering::Relaxed));
    let raw = soft_ground(sim, lane, &mut feather);
    FEATHER.store(feather.to_bits(), Ordering::Relaxed);
    raw
}

/// One tick of that script (`sim.ticks` counted from its start) along z = `lane`;
/// `feather`: how much throttle the wheelspin leaves, the caller's between ticks.
pub(crate) fn soft_ground(sim: &mut crate::sim::Sim, lane: f64, feather: &mut f64) -> RawInput {
    let (gear, speed) = (
        sim.cars[0].car.telemetry().gear,
        sim.cars[0].car.telemetry().speed,
    );
    if gear == 1 && speed > 6.0 {
        sim.cars[0].queue_shift(true);
    }
    let t = sim.cars[0].car.telemetry();
    let time = sim.ticks as f64 * crate::sim::DT;
    let p = sim.cars[0].car.params();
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
    if sim.ticks < 100 {
        *feather = 1.0;
    }
    // The fastest rim at most 25 % (plus 0.3 m/s) ahead of the car.
    *feather = (*feather + (1.25 * v + 0.3 - rim) * 2.0 * crate::sim::DT).clamp(0.2, 1.0);
    let cg = sim.cars[0].car.cg_position();
    let aim_z = if (5.0..9.0).contains(&time) {
        lane + 3.0 * (std::f64::consts::TAU * (time - 5.0) / 2.0).sin()
    } else {
        lane
    };
    let local = sim.cars[0]
        .car
        .chassis_pose()
        .inverse_transform_point(&m7_physics::nalgebra::Point3::new(cg.x - 12.0, 0.0, aim_z));
    let steer = (3.0 * local.z.atan2(local.x.max(0.1))).clamp(-1.0, 1.0);
    let (throttle, brake) = if time < 9.0 {
        let want = if time < 5.0 { 8.0 } else { 10.0 };
        (((want - v) * 0.5 + 0.3).clamp(0.0, 1.0).min(*feather), 0.0)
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
    let (gear, speed) = (
        sim.cars[0].car.telemetry().gear,
        sim.cars[0].car.telemetry().speed,
    );
    let mut r = RawInput {
        direct_pedals: true,
        ..Default::default()
    };
    if gear >= 0 {
        if speed.abs() < STILL && sim.ticks % 30 == 0 && !sim.cars[0].shift_busy() {
            sim.cars[0].queue_shift(false);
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

/// Held by a test for as long as it drives on `autodrive` in the lot: the script's state is
/// the process's, and two tests that drive it at the same time disturb each other.
#[cfg(test)]
pub(crate) fn the_script() -> std::sync::MutexGuard<'static, ()> {
    static SCRIPT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    SCRIPT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Scripted driving for `--autodrive` (demo / screenshots): pull away, take second, turn
/// in and hold a power slide on the throttle with opposite lock. Inputs go in directly,
/// like a steering wheel and pedals (no shaping, no aids). On a road scene: follow the
/// road instead (`autodrive_road`).
pub(crate) fn autodrive(sim: &mut crate::sim::Sim) -> RawInput {
    if AUTODRIVE_REVERSE.load(std::sync::atomic::Ordering::Relaxed) {
        return autodrive_reverse(sim);
    }
    if sim.roads().is_some() {
        // (scene bricks: the car is still to be put where it was asked for)
        return if sim.world_place.is_some() { RawInput::default() } else { autodrive_road(sim) };
    }
    if let Some(lane) = area_lane(sim) {
        return autodrive_area(sim, lane);
    }
    let (gear, speed) = (
        sim.cars[0].car.telemetry().gear,
        sim.cars[0].car.telemetry().speed,
    );
    if gear == 1 && speed > 8.0 {
        sim.cars[0].queue_shift(true);
    }
    let t = sim.cars[0].car.telemetry();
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
    /// What was pressed while the game held still does nothing when it goes on until it has been
    /// released once: keys, buttons, the triggers, the sticks and their pushes. What was held all
    /// along, from before, acts at once; what was not held is as ever.
    #[test]
    fn what_was_pressed_for_an_overlay_waits_for_its_release() {
        use crate::controls::{actions::Actions, Function, Seat};
        use bevy::prelude::*;
        let app = |keys: &[Function], pad: Gamepad| {
            let mut w = world(crate::sim::Sim::new());
            let pad = w.spawn(pad).id();
            let mut sys = IntoSystem::into_system(super::gather_input);
            sys.initialize(&mut w);
            let down: Vec<KeyCode> = keys
                .iter()
                .map(|f| f.defaults().into_iter().flatten().next().unwrap().key)
                .collect();
            (w, pad, sys, down)
        };
        type Sys = Box<dyn System<In = (), Out = ()>>;
        let frame = |w: &mut World, sys: &mut Sys, frozen: bool| -> Actions {
            w.resource_mut::<crate::UiFlags>().frozen = frozen;
            sys.run((), w).unwrap();
            let got = *w.resource::<Seat>().frame();
            // (A press is a press for one frame.)
            w.resource_mut::<ButtonInput<KeyCode>>().clear();
            got
        };
        let still = |a: &Actions| {
            let r = &a.raw;
            [r.steer, r.throttle, r.brake, r.handbrake] == [0.0; 4]
                && a.held.is_empty()
                && a.pressed.is_empty()
        };
        // Everything of the pad held, and three keys.
        let mut all = Gamepad::default();
        for a in [GamepadAxis::LeftStickX, GamepadAxis::RightStickY] {
            all.analog_mut().set(a, 1.0);
        }
        for b in [GamepadButton::RightTrigger2, GamepadButton::LeftTrigger2] {
            all.analog_mut().set(b, 1.0);
        }
        for b in [GamepadButton::West, GamepadButton::East] {
            all.digital_mut().press(b);
        }
        let held = [Function::Throttle, Function::SteerRight, Function::CourseMap];
        let (mut w, pad, sys, down) = app(&held, all);
        let mut sys: Sys = Box::new(sys);
        for k in &down {
            w.resource_mut::<ButtonInput<KeyCode>>().press(*k);
        }
        for _ in 0..2 {
            assert!(still(&frame(&mut w, &mut sys, true)));
        }
        for _ in 0..3 {
            let a = frame(&mut w, &mut sys, false);
            assert!(still(&a), "{a:?}");
        }
        // The throttle key let go and pressed again is the throttle; the others wait on.
        w.resource_mut::<ButtonInput<KeyCode>>().release(down[0]);
        assert!(still(&frame(&mut w, &mut sys, false)));
        w.resource_mut::<ButtonInput<KeyCode>>().press(down[0]);
        let a = frame(&mut w, &mut sys, false);
        assert!(a.raw.throttle > 0.0 && a.raw.steer == 0.0);
        w.resource_mut::<ButtonInput<KeyCode>>().release_all();
        // So the pad's trigger, and the stick's push.
        let set = |w: &mut World, v: f32| {
            let mut p = w.get_mut::<Gamepad>(pad).unwrap();
            p.analog_mut().set(GamepadButton::RightTrigger2, v);
            p.analog_mut().set(GamepadAxis::RightStickY, v);
        };
        set(&mut w, 0.0);
        assert!(still(&frame(&mut w, &mut sys, false)));
        set(&mut w, 1.0);
        let a = frame(&mut w, &mut sys, false);
        assert!(a.raw.throttle > 0.0 && a.raw.brake == 0.0 && a.raw.steer == 0.0);
        assert!(a.pressed.contains(Function::ShiftUp), "{a:?}");
        // Pressed first after the game came back: at once. Nothing held: as if never still.
        let (mut w, _, sys, down) = app(&[Function::Throttle], Gamepad::default());
        let mut sys: Sys = Box::new(sys);
        frame(&mut w, &mut sys, true);
        w.resource_mut::<ButtonInput<KeyCode>>().press(down[0]);
        assert!(frame(&mut w, &mut sys, false).raw.throttle > 0.0);

        // Held for the car from before, all along (the note's keys typed meanwhile): it acts in
        // the first frame, as it did in the last.
        let mut car = Gamepad::default();
        car.analog_mut().set(GamepadButton::LeftTrigger2, 0.8);
        car.analog_mut().set(GamepadAxis::LeftStickX, 0.6);
        car.analog_mut().set(GamepadAxis::RightStickY, 1.0);
        let (mut w, pad, sys, down) = app(&[Function::Brake, Function::Throttle], car);
        let mut sys: Sys = Box::new(sys);
        w.resource_mut::<ButtonInput<KeyCode>>().press(down[0]);
        let before = frame(&mut w, &mut sys, false);
        assert!(before.raw.brake > 0.0);
        assert!(before.pressed.contains(Function::ShiftUp));
        frame(&mut w, &mut sys, true);
        w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyN);
        w.resource_mut::<ButtonInput<KeyCode>>().press(down[1]);
        frame(&mut w, &mut sys, true);
        let a = frame(&mut w, &mut sys, false);
        assert_eq!(a.raw.brake, before.raw.brake);
        assert_eq!(a.raw.throttle, 0.0, "pressed for the overlay");
        assert!(a.pressed.is_empty(), "one shift a push: {a:?}");
        w.resource_mut::<ButtonInput<KeyCode>>().release_all();
        // The keys up: the pad's own brake and stick, held all along too.
        let a = frame(&mut w, &mut sys, false);
        assert!(a.raw.brake > 0.0 && a.raw.steer != 0.0, "{a:?}");
        // Under the next overlay the stick is at rest for one frame, then flies the map; it comes
        // back near its rest, not to it, and waits; the brake never let go is still a brake.
        let stick = |w: &mut World, v: f32| {
            let mut p = w.get_mut::<Gamepad>(pad).unwrap();
            p.analog_mut().set(GamepadAxis::LeftStickX, v);
        };
        for v in [0.0, 1.0] {
            stick(&mut w, v);
            frame(&mut w, &mut sys, true);
        }
        for v in [1.0, 0.3, 0.8] {
            stick(&mut w, v);
            let a = frame(&mut w, &mut sys, false);
            assert!(a.raw.steer == 0.0 && a.raw.brake > 0.0, "{v}: {a:?}");
        }
        // The shift stick, short of a push for the car and pushed on for the map: no shift.
        let push = |w: &mut World, v: f32| {
            let mut p = w.get_mut::<Gamepad>(pad).unwrap();
            p.analog_mut().set(GamepadAxis::RightStickY, v);
        };
        for (v, frozen) in [(0.0, false), (0.5, false), (0.5, true), (1.0, true), (1.0, false)] {
            push(&mut w, v);
            let a = frame(&mut w, &mut sys, frozen);
            assert!(a.pressed.is_empty(), "{v} {frozen}: {a:?}");
        }
        // (Waiting through a second overlay, it waits on.)
        frame(&mut w, &mut sys, true);
        assert_eq!(frame(&mut w, &mut sys, false).raw.steer, 0.0);
        stick(&mut w, 0.0);
        frame(&mut w, &mut sys, false);
        stick(&mut w, 0.8);
        assert!(frame(&mut w, &mut sys, false).raw.steer != 0.0);
    }

    /// So a wheel's buttons: the handbrake pulled under the overlay waits, held all along it is
    /// still a handbrake; the rim and the pedals are where they are, always.
    #[test]
    fn a_wheels_buttons_wait_and_its_rim_does_not() {
        use crate::controls::Seat;
        use crate::wheel::{Binding, Func, Profile, Source};
        use bevy::prelude::*;
        let mut w = world(crate::sim::Sim::new());
        let e = w.spawn_empty().id();
        let button = |n: u32| Source::Button(GamepadButton::Other((1 << 16) | n));
        let axis = |n: u32| Source::Axis(GamepadAxis::Other((3 << 16) | n));
        let mut p = Profile::default();
        for (f, s) in [
            (Func::Steer, axis(0)),
            (Func::Throttle, axis(2)),
            (Func::Handbrake, button(0x120)),
            (Func::ShiftUp, button(0x121)),
            // (The same button on the globe.)
            (Func::GlobeDrive, button(0x121)),
        ] {
            p.binds[f.idx()] = Some(Binding::new(s, 0.0, 1.0, f));
        }
        let mut wheel = w.resource_mut::<crate::wheel::WheelState>();
        wheel.connect(e, "A wheel", None, None);
        wheel.profiles.insert("A wheel".into(), p);
        let mut sys = IntoSystem::into_system(super::gather_input);
        sys.initialize(&mut w);
        let mut frame = |frozen: bool, set: &[(Source, f32)]| {
            for (s, v) in set {
                w.resource_mut::<crate::wheel::WheelState>().raw(e, *s, *v, 0.0);
            }
            w.resource_mut::<crate::UiFlags>().frozen = frozen;
            sys.run((), &mut w).unwrap();
            *w.resource::<Seat>().frame()
        };
        let (rim, pedal) = ((axis(0), 0.5), (axis(2), 1.0));
        let (brake, shift) = (button(0x120), button(0x121));
        // Held all along: at once, and one shift for one press.
        let a = frame(false, &[(brake, 1.0), (shift, 1.0)]);
        assert_eq!(a.raw.handbrake, 1.0);
        assert!(a.pressed.contains(super::Function::ShiftUp));
        frame(true, &[]);
        let a = frame(false, &[]);
        assert!(a.raw.handbrake == 1.0 && a.pressed.is_empty(), "{a:?}");
        // Let go and pulled again under the overlay: it waits, with the rim and the pedal, turned
        // and pressed there too, at once where they are.
        frame(true, &[(brake, 0.0), (shift, 0.0)]);
        frame(true, &[(brake, 1.0), (shift, 1.0), rim, pedal]);
        for _ in 0..2 {
            let a = frame(false, &[]);
            assert!(a.raw.handbrake == 0.0 && a.pressed.is_empty(), "{a:?}");
            assert!(a.held.is_empty(), "{a:?}");
            assert!(a.raw.steer != 0.0 && a.raw.throttle > 0.0, "{a:?}");
        }
        frame(false, &[(brake, 0.0), (shift, 0.0)]);
        let a = frame(false, &[(brake, 1.0), (shift, 1.0)]);
        assert_eq!(a.raw.handbrake, 1.0);
        assert!(a.pressed.contains(super::Function::ShiftUp));
    }

    /// The left stick's click asks for the map in a start box; not there under a pause (a
    /// replay, a card, the touch menu).
    #[test]
    fn a_pause_keeps_the_pad_off_the_map() {
        use crate::controls::{Function, Seat};
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::*;
        let mut sim = crate::sim::Sim::new();
        sim.place(0, "yard").unwrap();
        let mut w = world(sim);
        for _ in 0..2000 {
            w.resource_mut::<crate::SimRes>()
                .0
                .tick(&Default::default());
            w.run_system_once(crate::course_run::update_runs).unwrap();
            if crate::course_run::before_the_start(w.resource()) {
                break;
            }
        }
        let mut pad = Gamepad::default();
        pad.digital_mut().press(GamepadButton::LeftThumb);
        w.spawn(pad);
        let asks = |w: &mut World| {
            w.run_system_once(super::gather_input).unwrap();
            let a = w.resource::<Seat>().frame();
            a.pressed.contains(Function::CourseMap)
        };
        assert!(asks(&mut w));
        w.resource_mut::<crate::UiFlags>().paused = true;
        assert!(!asks(&mut w));
        w.resource_mut::<crate::UiFlags>().paused = false;
        w.resource_scope(|w, mut menu: Mut<crate::touch_menu::TouchMenu>| {
            menu.open(&mut w.resource_mut::<crate::UiFlags>());
        });
        assert!(!asks(&mut w));
    }

    /// `--keys`: frames and the functions' names in files; a wrong one is said.
    #[test]
    fn keys_are_frames_and_function_names() {
        use crate::controls::Function;
        assert_eq!(
            super::keys_of("300:next_scene, 900:back_to_start").unwrap(),
            vec![(300, Function::NextScene), (900, Function::BackToStart)]
        );
        for bad in ["300", "x:next_scene", "300:no_such", ""] {
            assert!(super::keys_of(bad).is_err(), "{bad}");
        }
    }

    use crate::scene::SceneId;

    /// One frame's input: the devices read, then what was asked for done.
    fn run_input(w: &mut bevy::prelude::World) {
        use bevy::ecs::system::RunSystemOnce;
        w.run_system_once(super::gather_input).unwrap();
        w.run_system_once(super::act).unwrap();
    }

    /// `gather_input` and `act` in a bare world: the resources they read, at their defaults,
    /// the choice not saved (`CarChoice.persist` off, as in tool runs).
    fn world(sim: crate::sim::Sim) -> bevy::prelude::World {
        use bevy::prelude::*;
        let mut w = World::new();
        w.insert_resource(ButtonInput::<KeyCode>::default());
        w.insert_resource(crate::wheel::WheelState::default());
        w.init_resource::<crate::controls::Seat>();
        w.insert_resource(crate::SimRes(sim));
        w.insert_resource(crate::car_view::ViewSettings::default());
        w.spawn(crate::camera::MainCamera);
        w.spawn((
            crate::minimap::MinimapMode::default(),
            crate::views::ViewId::FIRST,
        ));
        w.insert_resource(crate::UiFlags {
            help: false,
            paused: false,
            autodrive: false,
            frozen: false,
            waiting: false,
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
        w.init_resource::<crate::globe_jump::Going>();
        w.init_resource::<crate::globe::Ask>();
        w.init_resource::<crate::name_prompt::NamePrompt>();
        w.init_resource::<crate::records_pane::RecordsPane>();
        w.init_resource::<crate::esc::QuitCard>();
        w.init_resource::<crate::course_run::ResetAsk>();
        w.insert_resource(crate::course_run::Runs::for_tests());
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
            w.resource::<crate::SimRes>().0.cars[0].kind,
            crate::sim::Sim::new().cars[0].kind,
            "O did not change the car"
        );
        // Throttle held: no driving input.
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        run_input(&mut w);
        assert_eq!(
            w.resource::<crate::controls::Seat>().frame().raw.throttle,
            0.0
        );
        assert!(w.resource::<crate::name_prompt::NamePrompt>().is_open());
    }

    /// One frame with key `k` just pressed (its default binding).
    fn press(w: &mut bevy::prelude::World, k: bevy::prelude::KeyCode) {
        use bevy::prelude::*;
        w.resource_mut::<ButtonInput<KeyCode>>().press(k);
        run_input(w);
        w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    }

    /// One frame with key `k` just pressed while the command modifier is held (Cmd-R on
    /// macOS, Ctrl-R elsewhere: back to the start).
    fn press_cmd(w: &mut bevy::prelude::World, k: bevy::prelude::KeyCode) {
        use bevy::prelude::*;
        let cmd = crate::keymap::cmd_keys()[0];
        w.resource_mut::<ButtonInput<KeyCode>>().press(cmd);
        w.resource_mut::<ButtonInput<KeyCode>>().clear();
        w.resource_mut::<ButtonInput<KeyCode>>().press(k);
        run_input(w);
        w.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    }

    /// Cmd-G asks for the globe and leaves the scene; during a timed run it says why not, as
    /// G does.
    #[test]
    fn the_globe_s_key_asks_for_it() {
        use bevy::prelude::*;
        let mut w = world(crate::sim::Sim::new());
        let scene = w.resource::<crate::SimRes>().0.scene;
        press_cmd(&mut w, KeyCode::KeyG);
        assert_ne!(*w.resource::<crate::globe::Ask>(), Default::default());
        assert_eq!(w.resource::<crate::SimRes>().0.scene, scene);
        w.insert_resource(crate::globe::Ask::default());
        w.resource_mut::<crate::course_run::Runs>().card_up = true;
        press_cmd(&mut w, KeyCode::KeyG);
        assert_eq!(*w.resource::<crate::globe::Ask>(), Default::default());
        assert_eq!(w.resource::<crate::control::ControlUi>().toasts.len(), 1);
    }

    /// The car away from the start, and a cone knocked over (moved 3 m up).
    fn moved() -> crate::sim::Sim {
        let mut sim = crate::sim::Sim::new();
        let (p, yaw) = sim.layout.spawn;
        sim.teleport(0, [p[0] + 30.0, p[1] - 20.0], yaw + 1.0);
        sim.cones[0].x.y += 3.0;
        sim
    }

    fn at_start(sim: &crate::sim::Sim) -> bool {
        let (p, _) = sim.layout.spawn;
        let t = sim.cars[0].car.chassis_pose().translation;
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
        let before = w.resource::<crate::SimRes>().0.cars[0].car.chassis_pose();
        press(&mut w, bevy::prelude::KeyCode::KeyO);
        let sim = &w.resource::<crate::SimRes>().0;
        assert_eq!(sim.cars[0].kind, crate::cars::CarKind::Scheggia.next());
        let after = sim.cars[0].car.chassis_pose();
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
        assert_eq!(
            sim.cars[0].kind,
            crate::cars::CarKind::Scheggia.next().next()
        );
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
        assert_eq!(sim.cars[0].kind, crate::cars::CarKind::Scheggia);
        assert_eq!(sim.scene, SceneId::Lot);
        assert!(!at_start(sim));
        assert!(!cones_back(sim));
    }

    /// How far a pedal key presses is what the car's own hands were given, whichever set that is.
    #[test]
    fn the_pedal_keys_press_as_far_as_the_hands_settings_say() {
        use bevy::prelude::{ButtonInput, KeyCode};
        let mut mine = crate::controls::settings::Settings::fixture();
        mine.keys.throttle.full_press = 0.6;
        mine.keys.brake.full_press = 0.4;
        let mut w = world(crate::sim::Sim::with_settings(mine));
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowDown);
        run_input(&mut w);
        let raw = w.resource::<crate::controls::Seat>().frame().raw;
        assert_eq!((raw.throttle, raw.brake), (0.0, 0.4));
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        run_input(&mut w);
        let raw = w.resource::<crate::controls::Seat>().frame().raw;
        assert_eq!((raw.throttle, raw.brake), (0.6, 0.4));
    }

    /// A kind's figures are saved once they have rested, in a game run only, and no other
    /// kind's with them. (The tests' user folder is a private one, `paths`.)
    #[test]
    fn changed_figures_are_saved_after_a_rest() {
        use crate::controls::figures::{find, GROUPS};
        use bevy::prelude::Time;
        let config = &crate::paths::dirs().config;
        for (name, first, then) in [
            ("keyboard.brake.full_press", 0.4, 0.5),
            ("controller.stick.full_stick_corner", 1.4, 1.5),
        ] {
            let (g, i) = find(name).unwrap();
            let file = g.file(config);
            for persist in [false, true] {
                let mut w = world(crate::sim::Sim::new());
                w.insert_resource(crate::cars::CarChoice { persist });
                w.init_resource::<super::FiguresUnsaved>();
                let save = w.register_system(super::save_figures_on_change);
                w.run_system(save).unwrap();
                let mut mine = crate::controls::settings::Settings::fixture();
                g.set(&mut mine, &[(i, first)]).unwrap();
                w.resource_mut::<crate::SimRes>().0.set_settings(mine);
                w.run_system(save).unwrap();
                assert!(!file.exists(), "{name}: not yet at rest");
                w.resource_mut::<Time>()
                    .advance_by(std::time::Duration::from_secs(1));
                w.run_system(save).unwrap();
                assert_eq!(file.exists(), persist, "{name}");
                // A change still fresh when the game is left is saved at once.
                let _ = std::fs::remove_file(&file);
                g.set(&mut mine, &[(i, then)]).unwrap();
                w.resource_mut::<crate::SimRes>().0.set_settings(mine);
                w.run_system(save).unwrap();
                let leave = w.register_system(super::save_figures_on_exit);
                w.run_system(leave).unwrap();
                assert!(!file.exists(), "{name}: nobody asked to leave");
                w.write_message(bevy::app::AppExit::Success);
                w.run_system(leave).unwrap();
                assert_eq!(file.exists(), persist, "{name}");
                // So is one made in the frame the game is left in, after the frame's look.
                let _ = std::fs::remove_file(&file);
                g.set(&mut mine, &[(i, first)]).unwrap();
                w.resource_mut::<crate::SimRes>().0.set_settings(mine);
                w.write_message(bevy::app::AppExit::Success);
                w.run_system(leave).unwrap();
                assert_eq!(file.exists(), persist, "{name}: changed while leaving");
                for other in GROUPS.iter().filter(|o| o.word() != g.word()) {
                    assert!(!other.file(config).exists(), "{name}: {}", other.word());
                }
            }
            let _ = std::fs::remove_file(&file);
        }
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
        use bevy::prelude::*;
        let mut pad = Gamepad::default();
        pad.digital_mut().press(b);
        let e = w.spawn(pad).id();
        run_input(w);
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
        let resets = w.resource::<crate::SimRes>().0.cars[0].resets;
        press(&mut w, bevy::prelude::KeyCode::Backspace);
        let sim = &w.resource::<crate::SimRes>().0;
        assert_eq!(sim.cars[0].resets, resets, "Backspace: nothing");
        assert!(!at_start(sim));
        press_cmd(&mut w, bevy::prelude::KeyCode::KeyR);
        let sim = &w.resource::<crate::SimRes>().0;
        assert_eq!(sim.cars[0].kind, crate::cars::CarKind::Scheggia);
        assert!(at_start(sim));
        assert!(cones_back(sim));
        // One teleport: the start's, not also R's reset (which would count two).
        assert_eq!(sim.cars[0].resets, resets.wrapping_add(1));
    }

    /// G goes to the world where there is one to open, with no toast; without one the lot
    /// stays as it is and a toast says why. (Another test may open a world meanwhile.)
    #[test]
    fn g_key_takes_the_next_available_scene() {
        let mut w = world(moved());
        let gen = w.resource::<crate::SimRes>().0.scene_gen;
        press(&mut w, bevy::prelude::KeyCode::KeyG);
        let sim = &w.resource::<crate::SimRes>().0;
        let toasts = &w.resource::<crate::control::ControlUi>().toasts;
        if sim.scene == SceneId::World {
            assert!(at_start(sim));
            assert!(toasts.is_empty());
        } else {
            assert_eq!((sim.scene, sim.scene_gen), (SceneId::Lot, gen));
            assert_eq!(toasts.len(), 1);
            assert_eq!(toasts[0].0, crate::world_fetch::no_world());
        }
    }

    /// G during a timed run: the scene and the run stay, and a toast says why and the way
    /// out, one however often G is pressed, its time running from the last press; back to the start (Cmd-R / Ctrl-R) ends the run, and G changes the scene again.
    #[test]
    fn g_key_waits_for_a_timed_run() {
        use crate::course_run::{arm_here, held_text, update_runs, Held, Runs};
        use crate::courses::Phase;
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::KeyCode;
        let mut sim = crate::sim::Sim::new();
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        sim.teleport(0, p, yaw);
        sim.tick(&Default::default());
        let mut runs = Runs::for_tests();
        arm_here(&mut runs, &mut sim);
        let gen = sim.scene_gen;
        let mut w = world(sim);
        w.insert_resource(runs);
        press(&mut w, KeyCode::KeyG);
        let sim = &w.resource::<crate::SimRes>().0;
        assert_eq!((sim.scene, sim.scene_gen), (SceneId::Lot, gen));
        let runs = w.resource::<Runs>();
        assert_eq!(runs.run.as_ref().map(|r| r.1.phase), Some(Phase::Armed));
        let toasts = &w.resource::<crate::control::ControlUi>().toasts;
        assert_eq!(toasts.len(), 1);
        assert_eq!(toasts[0].0, held_text(runs, Held::Run));
        let until = toasts[0].1;
        w.resource_mut::<bevy::prelude::Time>()
            .advance_by(std::time::Duration::from_secs(1));
        press(&mut w, KeyCode::KeyG);
        let toasts = &w.resource::<crate::control::ControlUi>().toasts;
        assert_eq!(toasts.len(), 1, "the same line");
        assert!((toasts[0].1 - until - 1.0).abs() < 1e-9, "a second longer");
        press_cmd(&mut w, KeyCode::KeyR);
        w.resource_mut::<crate::SimRes>()
            .0
            .tick(&Default::default());
        w.run_system_once(update_runs).unwrap();
        assert!(w.resource::<Runs>().run.is_none(), "ended");
        press(&mut w, KeyCode::KeyG);
        let toasts = &w.resource::<crate::control::ControlUi>().toasts;
        if w.resource::<crate::SimRes>().0.scene_gen == gen {
            assert_eq!(toasts.last().unwrap().0, crate::world_fetch::no_world(), "no world here");
        } else {
            assert_eq!(toasts.len(), 1);
        }
    }

    // Characterisation of the J, L, V and N paths, written before they were shared with
    // the touch layer (`open_close_sunroof`, `next_engine`, `engine_sound`; neutral is
    // `SimCar::queue_neutral` as before): they pin what the keys did.

    fn sim_with(kind: crate::cars::CarKind) -> crate::sim::Sim {
        let mut sim = crate::sim::Sim::new();
        sim.set_car(0, kind);
        sim
    }

    fn lever(w: &bevy::prelude::World) -> bool {
        w.resource::<crate::SimRes>().0.cars[0]
            .car
            .transfer_engaged()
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
        let was = cars::piera_sunroof_open();
        let mut w = world(sim_with(CarKind::Camoscio));
        assert!(!lever(&w));
        press(&mut w, KeyCode::KeyX);
        assert!(lever(&w), "X: the lever in");
        press(&mut w, KeyCode::KeyJ);
        assert!(!lever(&w), "J: out again");
        assert_eq!(cars::piera_sunroof_open(), was, "no roof on il Camoscio");
        w.resource_mut::<crate::UiFlags>().paused = true;
        press(&mut w, KeyCode::KeyX);
        assert!(!lever(&w), "paused: the lever stays");
        let mut w = world(sim_with(CarKind::Piera));
        press(&mut w, KeyCode::KeyX);
        assert_eq!(cars::piera_sunroof_open(), !was, "X: the roof");
        press(&mut w, KeyCode::KeyJ);
        assert_eq!(cars::piera_sunroof_open(), was, "J: back");
        w.resource_mut::<crate::UiFlags>().paused = true;
        press(&mut w, KeyCode::KeyJ);
        assert_eq!(
            cars::piera_sunroof_open(),
            !was,
            "paused: the roof still works"
        );
        press(&mut w, KeyCode::KeyX);
        assert_eq!(cars::piera_sunroof_open(), was);
        let mut w = world(sim_with(CarKind::Scheggia));
        press(&mut w, KeyCode::KeyX);
        press(&mut w, KeyCode::KeyJ);
        assert_eq!(cars::piera_sunroof_open(), was, "la Scheggia has no roof");
        assert!(!lever(&w), "nor a lever");
        assert!(w.resource::<crate::SimRes>().0.cars[0]
            .car
            .params()
            .drive
            .transfer
            .is_none());
        cars::set_piera_sunroof(was);
    }

    /// A lever with a low range: the key steps through its three places at rest; at speed the
    /// step from 4WD goes back to 2WD and the driver is told why.
    #[test]
    fn x_steps_a_lever_with_a_low_range() {
        use bevy::prelude::KeyCode;
        use m7_physics::TransferPlace::{self, High2, High4, Low4};
        fn place(w: &bevy::prelude::World) -> TransferPlace {
            w.resource::<crate::SimRes>().0.cars[0].car.transfer_place()
        }
        let said = |w: &bevy::prelude::World| w.resource::<crate::control::ControlUi>().toasts.len();
        let mut w = world(crate::transfer_lever::tests::low_range_sim());
        for want in [High4, Low4, High2, High4] {
            press(&mut w, KeyCode::KeyX);
            assert_eq!((place(&w), said(&w)), (want, 0));
        }
        for _ in 0..4000 {
            let raw = crate::controls::shaping::RawInput { throttle: 1.0, ..Default::default() };
            w.resource_mut::<crate::SimRes>().0.tick(&raw);
        }
        press(&mut w, KeyCode::KeyX);
        assert_eq!((place(&w), said(&w)), (High2, 1));
    }

    /// The gamepad's d-pad left and the touch layer's ROOF tap go the X key's way: the
    /// city car's roof, the hatchback 4x4's lever, nothing on the cup hatchback.
    #[test]
    fn d_pad_left_and_the_roof_tap_are_the_cars_own_control() {
        use crate::cars::{self, CarKind};
        use bevy::prelude::GamepadButton;
        let _lock = cars::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let was = cars::piera_sunroof_open();
        let tap = |w: &mut bevy::prelude::World| {
            w.resource_mut::<crate::touch_view::TouchFrameRes>()
                .0
                .own_control = true;
            run_input(w);
            w.resource_mut::<crate::touch_view::TouchFrameRes>()
                .0
                .own_control = false;
        };
        let mut w = world(sim_with(CarKind::Piera));
        press_pad(&mut w, GamepadButton::DPadLeft);
        assert_eq!(cars::piera_sunroof_open(), !was);
        tap(&mut w);
        assert_eq!(cars::piera_sunroof_open(), was);
        let mut w = world(sim_with(CarKind::Camoscio));
        press_pad(&mut w, GamepadButton::DPadLeft);
        assert!(lever(&w), "d-pad left: the lever in");
        tap(&mut w);
        assert!(!lever(&w), "the tap: out");
        assert_eq!(cars::piera_sunroof_open(), was);
        let mut w = world(sim_with(CarKind::Peperina));
        press_pad(&mut w, GamepadButton::DPadLeft);
        tap(&mut w);
        assert_eq!(cars::piera_sunroof_open(), was, "no roof to open");
        cars::set_piera_sunroof(was);
    }

    #[test]
    fn l_key_swaps_the_engine_on_two_engine_cars_only() {
        use crate::cars::CarKind;
        use bevy::prelude::KeyCode;
        let id = |w: &bevy::prelude::World| {
            w.resource::<crate::SimRes>().0.cars[0]
                .car
                .params()
                .engine
                .id
                .clone()
        };
        let mut w = world(sim_with(CarKind::Scheggia));
        assert_eq!(id(&w), "2.0");
        press(&mut w, KeyCode::KeyL);
        assert_eq!(id(&w), "1.6");
        press(&mut w, KeyCode::KeyL);
        assert_eq!(id(&w), "2.0");
        let mut w = world(sim_with(CarKind::Peperina));
        press(&mut w, KeyCode::KeyL);
        assert_eq!(id(&w), "1.6f");
        press(&mut w, KeyCode::KeyL);
        assert_eq!(id(&w), "1.6c");
        let mut w = world(sim_with(CarKind::Piera));
        let before = id(&w);
        press(&mut w, KeyCode::KeyL);
        assert_eq!(id(&w), before, "one engine: nothing to swap");
    }

    /// T switches the traction aid, the player's (`Sim::aids`), off and on again; also while
    /// paused.
    #[test]
    fn t_key_switches_the_traction_aid() {
        use bevy::prelude::KeyCode;
        let aid = |w: &bevy::prelude::World| w.resource::<crate::SimRes>().0.aids.traction;
        let mut w = world(crate::sim::Sim::new());
        assert!(aid(&w), "on for a new player");
        press(&mut w, KeyCode::KeyT);
        assert!(!aid(&w));
        w.resource_mut::<crate::UiFlags>().paused = true;
        press(&mut w, KeyCode::KeyT);
        assert!(aid(&w));
    }

    /// The lamps are off until the driver switches them, F takes them round, also while
    /// paused; the comma and the period push the signal's stalk; another car in its place
    /// keeps all of it.
    #[test]
    fn f_comma_and_period_work_the_lamps() {
        use crate::lamps::{Side, Switches};
        use bevy::prelude::KeyCode;
        let of = crate::lamp_file::Flash { hz: 1.5, lit: 0.5 };
        let lamps = |w: &bevy::prelude::World| w.resource::<crate::SimRes>().0.cars[0].lamps;
        let mut w = world(crate::sim::Sim::new());
        assert_eq!(lamps(&w), Switches::default());
        assert!(!lamps(&w).on);
        for want in ["low", "high", "off"] {
            press(&mut w, KeyCode::KeyF);
            assert_eq!(lamps(&w), Switches::parse(want).unwrap(), "{want}");
        }
        w.resource_mut::<crate::UiFlags>().paused = true;
        press(&mut w, KeyCode::KeyF);
        w.resource_mut::<crate::UiFlags>().paused = false;
        assert!(lamps(&w).on && !lamps(&w).high);
        press(&mut w, KeyCode::Comma);
        assert!(lamps(&w).flash(Side::Left, of) && !lamps(&w).flash(Side::Right, of));
        press(&mut w, KeyCode::Period);
        assert!(lamps(&w).flash(Side::Right, of) && !lamps(&w).flash(Side::Left, of));
        let was = lamps(&w);
        press(&mut w, KeyCode::KeyO);
        assert_eq!(lamps(&w), was);
        press(&mut w, KeyCode::Period);
        assert!(!lamps(&w).flash(Side::Right, of) && lamps(&w).on);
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
        use bevy::prelude::*;
        let mut w = world(crate::sim::Sim::new());
        let mode = |w: &mut World| *w.query::<&M>().single(w).unwrap();
        let near = M::default();
        let [mut wide, mut off] = [near; 2];
        wide.step();
        off.step();
        off.step();
        assert_eq!(mode(&mut w), near);
        press(&mut w, KeyCode::KeyU);
        assert_eq!(mode(&mut w), wide);
        w.resource_mut::<crate::UiFlags>().paused = true;
        press(&mut w, KeyCode::KeyU);
        assert_eq!(mode(&mut w), off);
        let mut pad = Gamepad::default();
        pad.digital_mut().press(GamepadButton::DPadRight);
        let e = w.spawn(pad).id();
        run_input(&mut w);
        w.despawn(e);
        assert_eq!(mode(&mut w), near);
    }

    #[test]
    fn n_key_takes_neutral_but_not_while_paused() {
        use bevy::prelude::KeyCode;
        // (The car starts in first.)
        let sim = crate::sim::Sim::new();
        assert_eq!(sim.cars[0].car.gear(), 1);
        let mut w = world(sim);
        w.resource_mut::<crate::UiFlags>().paused = true;
        press(&mut w, KeyCode::KeyN);
        let tick = |w: &mut bevy::prelude::World| {
            let sim = &mut w.resource_mut::<crate::SimRes>().0;
            for _ in 0..200 {
                sim.tick(&Default::default());
            }
            sim.cars[0].car.gear()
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

    /// A wheel's D-pad drives as a gamepad's, beside its own buttons.
    #[test]
    fn a_wheels_d_pad_starts_and_restarts() {
        use crate::course_run::{RestartAsk, StartAsk};
        use crate::wheel::{Binding, Func, Source, WheelState};
        use bevy::prelude::{Entity, GamepadAxis, GamepadButton};
        let mut w = world(sim_with(crate::cars::CarKind::Camoscio));
        let e = Entity::from_raw_u32(900).unwrap();
        let hat = |w: &mut bevy::prelude::World, b, v| {
            w.resource_mut::<WheelState>().raw(e, Source::Button(b), v, 0.0);
            run_input(w);
        };
        {
            let mut wheel = w.resource_mut::<WheelState>();
            wheel.connect(e, "W", None, None);
            let steer = Source::Axis(GamepadAxis::LeftStickX);
            wheel.bind(e, Func::Steer, Binding::new(steer, 0.0, 1.0, Func::Steer), 0.0);
        }
        hat(&mut w, GamepadButton::DPadDown, 1.0);
        assert!(w.resource::<StartAsk>().0 && !w.resource::<RestartAsk>().0);
        hat(&mut w, GamepadButton::DPadDown, 0.0);
        hat(&mut w, GamepadButton::DPadUp, 1.0);
        assert!(w.resource::<RestartAsk>().0);
        hat(&mut w, GamepadButton::DPadUp, 0.0);
        hat(&mut w, GamepadButton::DPadLeft, 1.0);
        assert!(lever(&w), "the lever in");
        run_input(&mut w);
        assert!(lever(&w), "held: once");
    }

    /// The gamepad's d-pad down asks for the start (it was the 4x4 lever: the lever stays
    /// as it is); d-pad up is still the restart.
    #[test]
    fn d_pad_down_asks_for_the_start() {
        use crate::course_run::{RestartAsk, StartAsk};
        use bevy::prelude::GamepadButton;
        let mut w = world(sim_with(crate::cars::CarKind::Camoscio));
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

    /// The built-in map both ways: each of its rows, alone on a pad, gives its function; an
    /// input of a pad that is in no row gives nothing. (The Controller tab lists the same
    /// rows, `drawer::pad_map_rows`.)
    #[test]
    fn a_plain_gamepad_gives_what_its_map_says_and_nothing_else() {
        use super::{PadIn, PAD_MAP};
        use crate::controls::{Function, Seat};
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::*;
        let asked_at = |start: &str, set: &dyn Fn(&mut Gamepad)| {
            let mut sim = crate::sim::Sim::new();
            if start != "lot" {
                sim.place(0, start).unwrap();
            }
            let mut w = world(sim);
            // (Until the car stands there.)
            for _ in 0..2000 {
                w.resource_mut::<crate::SimRes>().0.tick(&Default::default());
                w.run_system_once(crate::course_run::update_runs).unwrap();
                let runs = w.resource::<crate::course_run::Runs>();
                if start == "lot" || crate::course_run::before_the_start(runs) {
                    break;
                }
            }
            let mut pad = Gamepad::default();
            set(&mut pad);
            w.spawn(pad);
            w.run_system_once(super::gather_input).unwrap();
            *w.resource::<Seat>().frame()
        };
        let asked = |set: &dyn Fn(&mut Gamepad)| asked_at("lot", set);
        let moved = |a: &crate::controls::actions::Actions| {
            a.raw.steer != 0.0 || a.raw.throttle != 0.0 || a.raw.brake != 0.0
        };
        for (i, f) in PAD_MAP {
            let a = match i {
                PadIn::Stick(x) => asked(&|p| {
                    p.analog_mut().set(x, 1.0);
                }),
                PadIn::Trigger(b) => asked(&|p| {
                    p.analog_mut().set(b, 1.0);
                }),
                // (In a start box alone.)
                PadIn::Button(b) if f == Function::CourseMap => {
                    let press = |p: &mut Gamepad| p.digital_mut().press(b);
                    let out = asked(&press);
                    assert!(out.held.is_empty() && out.pressed.is_empty());
                    asked_at("yard", &press)
                }
                PadIn::Button(b) => asked(&|p| p.digital_mut().press(b)),
                PadIn::Push(x, up) => {
                    asked(&|p| {
                        p.analog_mut().set(x, if up { 1.0 } else { -1.0 });
                    })
                }
            };
            let got = match f {
                Function::Steer => a.raw.steer > 0.0,
                Function::Throttle => a.raw.throttle > 0.0 && a.raw.brake == 0.0,
                Function::Brake => a.raw.brake > 0.0 && a.raw.throttle == 0.0,
                _ => a.held.contains(f) || a.pressed.contains(f),
            };
            assert!(got, "{i:?} gives {f:?}");
        }
        let mapped = |s: crate::wheel::Source| PAD_MAP.iter().any(|(i, _)| i.source() == s);
        for b in GamepadButton::all() {
            if !mapped(crate::wheel::Source::Button(b)) {
                let a = asked(&|p| {
                    p.digital_mut().press(b);
                    p.analog_mut().set(b, 1.0);
                });
                assert!(a.held.is_empty() && a.pressed.is_empty() && !moved(&a), "{b:?}");
            }
        }
        for x in GamepadAxis::all() {
            if !mapped(crate::wheel::Source::Axis(x)) {
                let a = asked(&|p| {
                    p.analog_mut().set(x, 1.0);
                });
                assert!(a.held.is_empty() && a.pressed.is_empty() && !moved(&a), "{x:?}");
            }
        }
    }

    /// Every row of the globe's map acts there, none of them twice on one input; and a frame
    /// on the globe (which holds the game) gives them to it and asks nothing of the car.
    #[test]
    fn a_gamepad_on_the_globe_moves_no_car() {
        use super::{PadIn, PAD_GLOBE};
        use crate::controls::Seat;
        use crate::globe::Hands;
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::*;
        for (n, (i, f)) in PAD_GLOBE.iter().enumerate() {
            assert!(f.def().when.globe, "{f:?}");
            assert!(!PAD_GLOBE[n + 1..].iter().any(|(j, _)| i == j), "{i:?} twice");
        }
        for frozen in [true, false] {
            let mut w = world(crate::sim::Sim::new());
            w.init_resource::<Hands>();
            w.resource_mut::<crate::UiFlags>().frozen = frozen;
            let mut pad = Gamepad::default();
            pad.digital_mut().press(GamepadButton::East);
            pad.analog_mut().set(GamepadButton::RightTrigger2, 1.0);
            assert!(PadIn::Trigger(GamepadButton::RightTrigger2).travel(&pad) == 1.0);
            w.spawn(pad);
            w.run_system_once(super::gather_input).unwrap();
            let a = *w.resource::<Seat>().frame();
            assert_eq!(w.resource::<Hands>().back, frozen);
            assert_eq!(a.pressed.is_empty() && a.raw.throttle == 0.0, frozen);
        }
        // Over several frames: what the globe was worked with waits for its release, the brake
        // held since before is a brake at once.
        let mut w = world(crate::sim::Sim::new());
        w.init_resource::<Hands>();
        let mut pad = Gamepad::default();
        pad.analog_mut().set(GamepadButton::LeftTrigger2, 0.8);
        let pad = w.spawn(pad).id();
        let mut sys = IntoSystem::into_system(super::gather_input);
        sys.initialize(&mut w);
        let mut frame = |frozen: bool, down: bool| {
            let mut p = w.get_mut::<Gamepad>(pad).unwrap();
            p.analog_mut().set(GamepadButton::RightTrigger2, if down { 1.0 } else { 0.0 });
            for b in [GamepadButton::East, GamepadButton::South] {
                if down {
                    p.digital_mut().press(b);
                } else {
                    p.digital_mut().release(b);
                }
            }
            w.resource_mut::<crate::UiFlags>().frozen = frozen;
            sys.run((), &mut w).unwrap();
            (*w.resource::<Seat>().frame(), w.resource::<Hands>().back)
        };
        assert!(frame(false, false).0.raw.brake > 0.0);
        assert!(!frame(true, false).1);
        assert!(frame(true, true).1);
        for _ in 0..2 {
            let (a, back) = frame(false, true);
            assert!(a.raw.brake > 0.0 && a.raw.throttle == 0.0, "{a:?}");
            assert!(a.pressed.is_empty() && !back, "{a:?}");
        }
        frame(false, false);
        assert!(frame(false, true).0.raw.throttle > 0.0);
    }

    /// A bound wheel's two buttons: "Start run" asks for the start, "Car's own control"
    /// works the hatchback 4x4's lever (both unbound until the driver binds them).
    #[test]
    fn the_wheels_start_and_own_control_buttons() {
        use crate::course_run::StartAsk;
        use crate::wheel::{Binding, Func, Source, WheelState};
        use bevy::prelude::*;
        let mut w = world(sim_with(crate::cars::CarKind::Camoscio));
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
            run_input(w);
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
        let (p, yaw) = crate::challenges::lot_start("yard").unwrap();
        sim.teleport(0, p, yaw);
        let mut w = world(sim);
        let mut runs = Runs::for_tests();
        runs.last_name = Some("Anna".into());
        w.insert_resource(runs);
        let frame = |w: &mut World, raw: &crate::controls::shaping::RawInput| {
            if !w.resource::<crate::UiFlags>().paused {
                w.resource_mut::<crate::SimRes>().0.tick(raw);
            }
            w.run_system_once(update_runs).unwrap();
        };
        let phase = |w: &World| w.resource::<Runs>().run.as_ref().map(|r| r.1.phase);
        let still = crate::controls::shaping::RawInput::default();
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
        let go = crate::controls::shaping::RawInput {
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

    /// A press is the game's for one drawn frame, also when no physics step runs in it: seen
    /// once, done once, and over in the next frame while the key is still down.
    #[test]
    fn a_press_is_seen_once_with_no_steps() {
        use crate::controls::{Function, Seat};
        use bevy::prelude::*;
        let mut w = world(crate::sim::Sim::new());
        // (No time has passed: no step.)
        let steps = |w: &mut World| {
            let raw = w.resource::<Seat>().frame().raw;
            w.resource_mut::<crate::SimRes>().0.advance(0.0, &raw)
        };
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyU);
        run_input(&mut w);
        assert_eq!(steps(&mut w), 0);
        let a = *w.resource::<Seat>().frame();
        assert!(a.pressed.contains(Function::Minimap));
        assert!(a.held.contains(Function::Minimap));
        let after = *w
            .query::<&crate::minimap::MinimapMode>()
            .single(&w)
            .unwrap();
        assert_ne!(after, crate::minimap::MinimapMode::default(), "done");
        // The next frame, the key still down (the engine clears its edges between two).
        w.resource_mut::<ButtonInput<KeyCode>>().clear();
        run_input(&mut w);
        assert_eq!(steps(&mut w), 0);
        let a = *w.resource::<Seat>().frame();
        assert!(a.pressed.is_empty(), "{:?}", a.pressed);
        assert!(a.held.contains(Function::Minimap));
        let still = *w
            .query::<&crate::minimap::MinimapMode>()
            .single(&w)
            .unwrap();
        assert_eq!(still, after, "not done again");
    }

    /// The seat names the kind of device that steers and works the pedals: a finger over a
    /// controller, a held key over both. While a finger steers there is no flick steering.
    #[test]
    fn the_seat_names_what_steers() {
        use crate::controls::{DeviceKind, Seat, Source};
        use bevy::prelude::*;
        let from = |w: &World| w.resource::<Seat>().frame().from;
        let both = |k: DeviceKind| Source {
            steer: Some(k),
            pedals: Some(k),
        };
        let flick = |w: &World| w.resource::<crate::SimRes>().0.aids.flick;
        let mut w = world(crate::sim::Sim::new());
        assert_eq!(from(&w), Source::default());
        run_input(&mut w);
        assert_eq!(from(&w), both(DeviceKind::Keyboard));
        w.spawn(Gamepad::default());
        run_input(&mut w);
        assert_eq!(from(&w), both(DeviceKind::Controller));
        assert!(flick(&w));
        {
            let mut t = w.resource_mut::<crate::touch_view::TouchFrameRes>();
            t.0.steer = Some(0.5);
            t.0.throttle = Some(0.3);
        }
        run_input(&mut w);
        assert_eq!(from(&w), both(DeviceKind::Touch));
        assert!(!flick(&w), "a finger steers");
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowLeft);
        run_input(&mut w);
        assert_eq!(from(&w).steer, Some(DeviceKind::Keyboard));
        assert_eq!(from(&w).pedals, Some(DeviceKind::Touch));
        assert!(flick(&w), "a key steers: the player's setting again");
    }

    /// A bound wheel steers directly, and the seat says so (the force feedback's gate asks
    /// it); a held steering key takes over.
    #[test]
    fn the_seat_names_a_bound_wheel() {
        use crate::controls::{DeviceKind, Seat};
        use crate::wheel::{Binding, Func, Source, WheelState};
        use bevy::prelude::*;
        let mut w = world(crate::sim::Sim::new());
        let e = Entity::from_raw_u32(7).unwrap();
        let rim = Source::Axis(GamepadAxis::Other(65536));
        {
            let mut ws = w.resource_mut::<WheelState>();
            ws.path = std::env::temp_dir().join("m7-unused.json");
            ws.connect(e, "W", None, None);
            ws.bind(
                e,
                Func::Steer,
                Binding::new(rim, 0.0, 1.0, Func::Steer),
                0.0,
            );
            ws.raw(e, rim, 0.3, 0.0);
        }
        run_input(&mut w);
        let a = *w.resource::<Seat>().frame();
        assert_eq!(a.from.steer, Some(DeviceKind::Wheel));
        assert_eq!(a.from.pedals, Some(DeviceKind::Keyboard));
        assert!(a.raw.direct_steer && a.raw.steer > 0.0);
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowLeft);
        run_input(&mut w);
        let a = *w.resource::<Seat>().frame();
        assert_eq!(a.from.steer, Some(DeviceKind::Keyboard));
        assert!(!a.raw.direct_steer);
    }

    #[test]
    fn pad_curve_is_progressive() {
        // The gamepad's default response on all three controls.
        use crate::controls::shaping::curve::{Control, ResponseSet};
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

    /// `--autodrive` along the made-up country's main road, 2 km over a bridge and through a
    /// tunnel, each way: no wheel leaves the asphalt (paint counts), nothing is hit (rails,
    /// walls, parapets, the bore), and the car stops short of the road's end and stays there.
    #[test]
    fn autodrive_both_ways_through_a_world() {
        use m7_scene::roads::Which;
        let _script = super::the_script();
        let m = crate::made::middle(crate::made::cell());
        for (name, x, yaw) in [("east", -960.0, 0.0), ("west", 960.0, std::f64::consts::PI)] {
            let mut sim = crate::road_bricks_tests::in_world(crate::world_folders::country(), None);
            // (on the right of the way it goes)
            let z = if yaw == 0.0 { 1.75 } else { -1.75 };
            for _ in 0..2 {
                sim.teleport_level(0, [m[0] + x, m[1] + z], yaw, 30.0);
                crate::lot_brick::settle(&mut sim);
            }
            let from = sim.cars[0].car.cg_position();
            let (mut peak, mut off, mut held) = (0.0f64, 0, 0);
            for _ in 0..240_000 {
                let raw = super::autodrive(&mut sim);
                sim.advance(crate::sim::DT, &raw);
                peak = peak.max(sim.cars[0].stats.force);
                let tel = sim.cars[0].car.telemetry();
                let w = sim.world.as_ref().unwrap();
                let on = |c: &m7_physics::nalgebra::Point3<f64>| {
                    let t = w.terrain.tile_at(c.x, c.z).expect("the ground under the car");
                    matches!(t.terrain.surface_near(c.x, c.z, c.y + 0.3).0, m7_scene::Surface::Asphalt | m7_scene::Surface::Paint)
                };
                off += tel.wheels.iter().filter(|q| q.fz > 10.0 && !on(&q.contact)).count();
                let gone = (sim.cars[0].car.cg_position() - from).norm();
                held = if gone > 1000.0 && tel.speed < 0.05 { held + 1 } else { 0 };
                if held == 5000 {
                    break;
                }
            }
            let p = sim.cars[0].car.cg_position();
            let on = sim.roads().unwrap().street_at(p.x, p.z, 20.0, Which::Any).expect("on the road");
            let left = if yaw == 0.0 { on.open_ends()[1] - on.s } else { on.s - on.open_ends()[0] };
            println!("{name}: {:.0} m driven, {left:.1} m short of the end; peak force {peak:.0} N, {off} wheel ticks off the asphalt", (p - from).norm());
            assert!(held == 5000 && (5.0..40.0).contains(&left), "{name}: {left:.1} m before the end, still for {held} ticks");
            assert!((p - from).norm() > 1850.0, "{name}");
            assert!(peak < 1.0 && off == 0, "{name}: {peak:.0} N, {off} wheel ticks off the asphalt");
        }
    }
}
