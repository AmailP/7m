//! Steering wheels, pedals and any other controller bound through raw gamepad events.
//!
//! Wheels report their axes and buttons differently per OS and driver (on Linux the G29's
//! hid-lg4ff driver gives ABS_X wheel, ABS_Y clutch, ABS_Z throttle, ABS_RZ brake with the
//! pedals resting at one end, and buttons gilrs does not know, which arrive as `Other(n)`).
//! So nothing here guesses from axis names, but for the wheels known by `default_profile`: the Controller tab of the setup drawer captures
//! the axis that moves most (or the next button) for each function, with its rest and full
//! positions, and the bindings are saved per device name in `controls.json` (see `paths`).
//!
//! A bound wheel bypasses all input shaping: wheel angle maps 1:1 to steering (scaled by
//! the wheel range over the rotation for full lock), pedals map linearly (brake with an
//! optional gamma), clutch pedal straight to `Controls::clutch`. The per-device response
//! curve (`response`, linear with full output by default) is applied to steering, throttle
//! and brake on top.

use bevy::input::gamepad::{
    GamepadAxis, GamepadButton, GamepadConnection, GamepadConnectionEvent,
    RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent,
};
use crate::arrival::{Arrival, Awaited, News, Stage, Unplugged, UNPLUGGED};
use crate::controls::Function;
use crate::controls::function::FunctionSet;
use crate::gamepad::PadIn;
use bevy::prelude::*;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// A raw input element of a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Axis(GamepadAxis),
    Button(GamepadButton),
}

impl Source {
    /// Stable text form for the bindings file, e.g. `axis:LeftZ`, `button:Other(65828)`.
    pub fn key(&self) -> String {
        match self {
            Source::Axis(a) => format!("axis:{a:?}"),
            Source::Button(b) => format!("button:{b:?}"),
        }
    }

    pub fn parse(s: &str) -> Option<Source> {
        let (kind, name) = s.split_once(':')?;
        let other = name
            .strip_prefix("Other(")
            .and_then(|x| x.strip_suffix(')'))
            .and_then(|x| x.parse::<u32>().ok());
        match kind {
            "axis" => match other {
                Some(n) => Some(Source::Axis(GamepadAxis::Other(n))),
                None => GamepadAxis::all()
                    .into_iter()
                    .find(|a| format!("{a:?}") == name)
                    .map(Source::Axis),
            },
            "button" => match other {
                Some(n) => Some(Source::Button(GamepadButton::Other(n))),
                None => GamepadButton::all()
                    .into_iter()
                    .find(|b| format!("{b:?}") == name)
                    .map(Source::Button),
            },
            _ => None,
        }
    }

    /// Short label for the UI; Linux evdev codes are decoded (`Other(65828)` = key 0x124).
    pub fn label(&self) -> String {
        let other = |n: u32, kind: &str| {
            let (ty, code) = (n >> 16, n & 0xffff);
            if ty > 0 && ty < 0x20 {
                format!("{kind} 0x{code:03x}")
            } else {
                format!("{kind} #{n}")
            }
        };
        match self {
            Source::Axis(GamepadAxis::Other(n)) => other(*n, "axis"),
            Source::Button(GamepadButton::Other(n)) => other(*n, "btn"),
            Source::Axis(a) => format!("{a:?}"),
            Source::Button(b) => format!("{b:?}"),
        }
    }

    pub fn is_button(&self) -> bool {
        matches!(self, Source::Button(_))
    }
}

/// Driving functions a device can bind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Func {
    Steer,
    Throttle,
    Brake,
    Clutch,
    ShiftUp,
    ShiftDown,
    Handbrake,
    Reset,
    Camera,
    /// The timed run's restart (circuit, yard, coast road); unbound until the driver binds it.
    RestartRun,
    /// The timed run's start, stopped in a start box (and the name prompt's Confirm,
    /// `name_prompt::wheel_picks`); unbound until the driver binds it.
    StartRun,
    /// The car's own control (`input::car_control`: the roof, the 4x4 lever); unbound
    /// until the driver binds it.
    CarControl,
    // On the globe (`globe::Hands`).
    GlobePanWest,
    GlobePanEast,
    GlobePanNorth,
    GlobePanSouth,
    GlobeIn,
    GlobeOut,
    GlobeDrive,
    /// Closes the globe.
    Back,
}

pub const NFUNC: usize = 20;

impl Func {
    pub const ALL: [Func; NFUNC] = [
        Func::Steer,
        Func::Throttle,
        Func::Brake,
        Func::Clutch,
        Func::ShiftUp,
        Func::ShiftDown,
        Func::Handbrake,
        Func::Reset,
        Func::Camera,
        Func::RestartRun,
        Func::StartRun,
        Func::CarControl,
        Func::GlobePanWest,
        Func::GlobePanEast,
        Func::GlobePanNorth,
        Func::GlobePanSouth,
        Func::GlobeIn,
        Func::GlobeOut,
        Func::GlobeDrive,
        Func::Back,
    ];

    pub fn idx(self) -> usize {
        Func::ALL.iter().position(|f| *f == self).unwrap()
    }

    pub fn key(self) -> &'static str {
        match self {
            Func::Steer => "steer",
            Func::Throttle => "throttle",
            Func::Brake => "brake",
            Func::Clutch => "clutch",
            Func::ShiftUp => "shift_up",
            Func::ShiftDown => "shift_down",
            Func::Handbrake => "handbrake",
            Func::Reset => "reset",
            Func::Camera => "camera",
            Func::RestartRun => "restart_run",
            Func::StartRun => "start_run",
            Func::CarControl => "car_control",
            Func::GlobePanWest => "globe_pan_west",
            Func::GlobePanEast => "globe_pan_east",
            Func::GlobePanNorth => "globe_pan_north",
            Func::GlobePanSouth => "globe_pan_south",
            Func::GlobeIn => "globe_in",
            Func::GlobeOut => "globe_out",
            Func::GlobeDrive => "globe_drive",
            Func::Back => "back",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Func::Steer => "Steering",
            Func::Throttle => "Throttle",
            Func::Brake => "Brake",
            Func::Clutch => "Clutch",
            Func::ShiftUp => "Shift up",
            Func::ShiftDown => "Shift down",
            Func::Handbrake => "Handbrake",
            Func::Reset => "Reset car",
            Func::Camera => "Camera",
            Func::RestartRun => "Restart run",
            Func::StartRun => "Start run",
            Func::CarControl => "Car's own control",
            Func::GlobePanWest => "Globe: west",
            Func::GlobePanEast => "Globe: east",
            Func::GlobePanNorth => "Globe: north",
            Func::GlobePanSouth => "Globe: south",
            Func::GlobeIn => "Globe: closer",
            Func::GlobeOut => "Globe: farther",
            Func::GlobeDrive => "Globe: drive",
            Func::Back => "Globe: close",
        }
    }

    /// Analogue functions capture an axis with its range; the others the next button.
    pub fn analog(self) -> bool {
        matches!(
            self,
            Func::Steer | Func::Throttle | Func::Brake | Func::Clutch
        )
    }

    /// Steering is two-sided (−1..1 around the rest position); everything else 0..1.
    pub fn bipolar(self) -> bool {
        self == Func::Steer
    }

    /// The function whose control this one has while nothing is said of its own: the paddles
    /// zoom, and "Start run" chooses, as it does on a card (`name_prompt::wheel_picks`).
    fn follows(self) -> Option<Func> {
        match self {
            Func::GlobeIn => Some(Func::ShiftUp),
            Func::GlobeOut => Some(Func::ShiftDown),
            Func::GlobeDrive => Some(Func::StartRun),
            _ => None,
        }
    }

    pub fn prompt(self) -> &'static str {
        match self {
            Func::Steer => "Centre the wheel, turn it fully RIGHT, then back to centre.",
            Func::Throttle | Func::Brake | Func::Clutch => {
                "Release the pedal, press it fully, then release."
            }
            _ => "Press the button (or pedal / lever) for this function.",
        }
    }
}

/// How one function reads one source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Binding {
    pub source: Source,
    /// Raw value at rest (pedal released, wheel centred).
    pub rest: f32,
    /// Raw value fully pressed (steering: turned fully right).
    pub full: f32,
    pub invert: bool,
    /// Fraction of travel ignored at rest (pedals also at the full end).
    pub deadzone: f32,
    /// Guessed profile: take the rest position from the first value seen (pedals that
    /// rest at either end of their range), then clear.
    pub auto_rest: bool,
}

impl Binding {
    pub fn new(source: Source, rest: f32, full: f32, func: Func) -> Binding {
        let deadzone = if func.analog() && !func.bipolar() {
            0.02
        } else {
            0.0
        };
        Binding {
            source,
            rest,
            full,
            invert: false,
            deadzone,
            auto_rest: false,
        }
    }

    /// Normalised position: 0..1 from rest to full, or −1..1 when `bipolar` (positive
    /// towards `full`). `raw` is `None` until the source has reported (released).
    pub fn value(&self, raw: Option<f32>, bipolar: bool) -> f32 {
        let Some(v) = raw else { return 0.0 };
        let span = self.full - self.rest;
        if span.abs() < 1e-3 || !v.is_finite() {
            return 0.0;
        }
        let n = (v - self.rest) / span;
        let dz = self.deadzone.clamp(0.0, 0.45);
        if bipolar {
            let n = n.clamp(-1.0, 1.0);
            let n = if self.invert { -n } else { n };
            n.signum() * ((n.abs() - dz) / (1.0 - dz)).max(0.0)
        } else {
            let n = n.clamp(0.0, 1.0);
            let n = if self.invert { 1.0 - n } else { n };
            ((n - dz) / (1.0 - 2.0 * dz)).clamp(0.0, 1.0)
        }
    }

    /// Resolve `auto_rest` from the first value: a pedal at rest sits at one end.
    fn learn_rest(&mut self, v: f32) {
        if !self.auto_rest {
            return;
        }
        self.auto_rest = false;
        if self.source.is_button() {
            self.rest = 0.0;
            self.full = 1.0;
        } else if v.abs() > 0.5 {
            self.rest = v.signum();
            self.full = -self.rest;
        }
    }

    fn to_json(&self) -> Value {
        json!({"source": self.source.key(), "rest": self.rest, "full": self.full, "invert": self.invert,
               "deadzone": self.deadzone, "auto_rest": self.auto_rest})
    }

    fn from_json(v: &Value) -> Option<Binding> {
        let f = |k: &str, d: f32| {
            v.get(k)
                .and_then(|x| x.as_f64())
                .map(|x| x as f32)
                .unwrap_or(d)
        };
        Some(Binding {
            source: Source::parse(v.get("source")?.as_str()?)?,
            rest: f("rest", 0.0),
            full: f("full", 1.0),
            invert: v.get("invert").and_then(|x| x.as_bool()).unwrap_or(false),
            deadzone: f("deadzone", 0.0),
            auto_rest: v
                .get("auto_rest")
                .and_then(|x| x.as_bool())
                .unwrap_or(false),
        })
    }
}

/// Bindings of one device model (keyed by device name).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub binds: [Option<Binding>; NFUNC],
    /// The functions the player has bound or unbound: the others may follow another's control
    /// (`Func::follows`) or have the known wheel's (`known_globe`).
    said: [bool; NFUNC],
    /// Built-in guess, not saved until edited.
    pub guessed: bool,
}

impl Profile {
    pub fn get(&self, f: Func) -> Option<&Binding> {
        let own = self.binds[f.idx()].as_ref();
        let followed = f.follows().filter(|_| !self.said[f.idx()]);
        // (a control bound to another function that acts at the same time is that one's)
        let taken = |s: Source| {
            Func::ALL.into_iter().any(|o| self.binds[o.idx()].is_some_and(|b| b.source == s) && !Function::from(o).shares_a_control_with(f.into()))
        };
        own.or_else(|| self.binds[followed?.idx()].as_ref().filter(|b| !taken(b.source)))
    }

    /// Whether what `get` gives for `f` is the player's own, not built in.
    fn chosen(&self, f: Func) -> bool {
        let of = if self.binds[f.idx()].is_some() { Some(f) } else { f.follows() };
        self.said[f.idx()] || of.is_some_and(|o| self.said[o.idx()])
    }

    pub fn is_empty(&self) -> bool {
        self.binds.iter().all(|b| b.is_none())
    }

    /// Bind `f`, unbinding the same source from any other function that acts at the same time.
    pub fn set(&mut self, f: Func, b: Binding) {
        for o in Func::ALL {
            let same = self.binds[o.idx()].is_some_and(|x| x.source == b.source);
            if same && !Function::from(o).shares_a_control_with(f.into()) {
                self.clear(o);
            }
        }
        self.binds[f.idx()] = Some(b);
        self.said[f.idx()] = true;
        self.guessed = false;
    }

    /// Unbind `f`, for good.
    pub fn clear(&mut self, f: Func) {
        self.binds[f.idx()] = None;
        self.said[f.idx()] = true;
        self.guessed = false;
    }

    fn to_json(&self) -> Value {
        let mut m = Map::new();
        for f in Func::ALL {
            match self.binds[f.idx()] {
                Some(b) => {
                    let mut b = b.to_json();
                    // (So that it still gives way to the player's own on another device.)
                    if !self.said[f.idx()] {
                        b["built_in"] = json!(true);
                    }
                    m.insert(f.key().into(), b);
                }
                // (Unbound, where silence would give it a control again.)
                None if self.said[f.idx()] && !Function::from(f).def().when.driving => {
                    _ = m.insert(f.key().into(), Value::Null)
                }
                None => {}
            }
        }
        Value::Object(m)
    }

    fn from_json(v: &Value) -> Profile {
        let mut p = Profile::default();
        for f in Func::ALL {
            p.binds[f.idx()] = v.get(f.key()).and_then(Binding::from_json);
            p.said[f.idx()] = v.get(f.key()).is_some_and(|b| b["built_in"] != true);
        }
        p
    }
}

/// Whether a device's name is a wheel's. The reader has nothing but the name to tell a
/// wheel from a gamepad before it is bound, and this is the one place that decides it:
/// `pick_pad` and `shows_the_pad_map` go by it.
fn named_like_a_wheel(name: &str) -> bool {
    let n = name.to_lowercase();
    [
        "wheel",
        "racing",
        "driving force",
        "g29",
        "g92",
        "t300",
        "t150",
        "fanatec",
    ]
    .iter()
    .any(|k| n.contains(k))
}

/// What a known wheel's own buttons do on the globe until the player says otherwise: on a G29
/// cross drives to the crosshair's place, circle closes (the d-pad turns the earth as every
/// wheel's does, `Dpad`). Basis: on the Mac the press log of 21 December 2026
/// (`controls-from-data` design note). On Linux cross as in `default_profile`, circle by the
/// same usual order: assumed, not tried with a wheel. Elsewhere none is known. (The d-pad's way
/// to the game is read in the readers' code on every system, not yet seen on a wheel.)
fn known_globe(name: &str) -> &'static [(Func, GamepadButton)] {
    let lower = name.to_lowercase();
    if !(lower.contains("g29") || lower.contains("driving force")) {
        return &[];
    }
    if cfg!(target_os = "macos") {
        &[
            (Func::GlobeDrive, GamepadButton::South),
            (Func::Back, GamepadButton::Other(589827)),
        ]
    } else if cfg!(target_os = "linux") {
        &[
            (Func::GlobeDrive, GamepadButton::Other((1 << 16) | 0x120)),
            (Func::Back, GamepadButton::Other((1 << 16) | 0x122)),
        ]
    } else {
        &[]
    }
}

/// What a wheel the game knows is bound to until the player binds it: a G29's rim, pedals,
/// paddles, handbrake, camera and reset on macOS, a guess for the family on Linux. On Windows how the reader names a G29's
/// controls is not known: it is bound by hand there. `key`: its USB id, "046d:c24f".
pub fn default_profile(name: &str, key: Option<&str>) -> Option<Profile> {
    if cfg!(target_os = "macos") {
        (key == Some("046d:c24f")).then(g29_on_macos)
    } else if cfg!(target_os = "linux") {
        guess_on_linux(name)
    } else {
        None
    }
}

/// A G29 on macOS. Basis: the bindings the owner made by hand on a Mac and has driven with (read
/// 29 December 2026), the pedals' ends with them. By the USB id alone: before the switch to its
/// native mode the wheel has another (046d:c294) and numbers its controls another way.
///
/// Reset is on share, the wheel's 9th button, as on Linux. The owner's file has it as `Other(589833)`,
/// saved in a trial with another numbering (`controls-from-data` design note); gilrs-core 0.6.8
/// names that button `LeftTrigger2`, and so it arrived when the owner tried it (29 December 2026).
fn g29_on_macos() -> Profile {
    let axis = |a: GamepadAxis, rest: f32, full: f32, f: Func| {
        (f, Binding::new(Source::Axis(a), rest, full, f))
    };
    let button = |b: GamepadButton, f: Func| (f, Binding::new(Source::Button(b), 0.0, 1.0, f));
    let mut p = Profile {
        guessed: true,
        ..Default::default()
    };
    for (f, b) in [
        axis(GamepadAxis::LeftStickX, 0.0, 1.0, Func::Steer),
        axis(GamepadAxis::RightStickX, 1.0, -0.9921875, Func::Throttle),
        axis(GamepadAxis::RightStickY, -1.0, 0.9921875, Func::Brake),
        axis(GamepadAxis::LeftStickY, -1.0, 0.9921875, Func::Clutch),
        // (The wheel's 5th and 6th buttons.)
        button(GamepadButton::North, Func::ShiftUp),
        button(GamepadButton::Other(0x9_0006), Func::ShiftDown),
        // (Square, triangle and share: its 2nd, 4th and 9th.)
        button(GamepadButton::East, Func::Handbrake),
        button(GamepadButton::West, Func::Camera),
        button(GamepadButton::LeftTrigger2, Func::Reset),
    ] {
        p.binds[f.idx()] = Some(b);
    }
    p
}

/// Built-in best guess for a Logitech G29 / Driving Force on Linux (hid-lg4ff, no SDL
/// mapping in gilrs): ABS_X wheel, ABS_Y clutch, ABS_Z throttle, ABS_RZ brake (pedal rest
/// ends learnt from the first value), joystick buttons 0x120.. by their usual order:
/// 4 right paddle, 5 left paddle, 0 cross, 8 share, 9 options. The wizard is the real path.
fn guess_on_linux(name: &str) -> Option<Profile> {
    let lower = name.to_lowercase();
    if !(lower.contains("g29") || lower.contains("driving force")) {
        return None;
    }
    let key = |code: u32| Source::Button(GamepadButton::Other((1 << 16) | code));
    let mut p = Profile::default();
    let pedal = |s: GamepadAxis, f: Func| Binding {
        auto_rest: true,
        ..Binding::new(Source::Axis(s), 1.0, -1.0, f)
    };
    p.binds[Func::Steer.idx()] = Some(Binding::new(
        Source::Axis(GamepadAxis::LeftStickX),
        0.0,
        1.0,
        Func::Steer,
    ));
    p.binds[Func::Throttle.idx()] = Some(pedal(GamepadAxis::LeftZ, Func::Throttle));
    p.binds[Func::Brake.idx()] = Some(pedal(GamepadAxis::RightZ, Func::Brake));
    p.binds[Func::Clutch.idx()] = Some(pedal(GamepadAxis::LeftStickY, Func::Clutch));
    p.binds[Func::ShiftUp.idx()] = Some(Binding::new(key(0x124), 0.0, 1.0, Func::ShiftUp));
    p.binds[Func::ShiftDown.idx()] = Some(Binding::new(key(0x125), 0.0, 1.0, Func::ShiftDown));
    p.binds[Func::Handbrake.idx()] = Some(Binding::new(key(0x120), 0.0, 1.0, Func::Handbrake));
    p.binds[Func::Reset.idx()] = Some(Binding::new(key(0x128), 0.0, 1.0, Func::Reset));
    p.binds[Func::Camera.idx()] = Some(Binding::new(key(0x129), 0.0, 1.0, Func::Camera));
    p.guessed = true;
    Some(p)
}

/// Wheel settings (saved with the bindings).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelSettings {
    /// Hardware rotation range of the wheel, lock to lock [deg] (G29: 900).
    pub range_deg: f32,
    /// Wheel rotation for the car's full lock, lock to lock [deg] (this car: ~1.7 turns).
    pub lock_deg: f32,
    /// Brake pedal curve exponent (1 = linear).
    pub brake_gamma: f32,
}

impl Default for WheelSettings {
    fn default() -> Self {
        WheelSettings {
            range_deg: 900.0,
            lock_deg: 612.0,
            brake_gamma: 1.0,
        }
    }
}

/// The settings a wheel the game knows starts with, until the player has their own.
pub struct WheelDefaults {
    pub settings: WheelSettings,
    pub force: crate::ffb::FfbSettings,
    pub response: crate::controls::shaping::curve::Response,
}

/// The defaults of the wheel with the USB id `key` ("046d:c24f"), if it has some of its own.
///
/// The G29's are what the owner raced it with, saved on 28 December 2026. Two are the same feel
/// in other figures: rotation and lock were both saved as 1080 deg on a wheel that turns 900, so
/// its speed read 1.2 times too high; at 900 the damping is 0.021 x 1080 / 900. (The friction
/// in the standstill centring sees that speed too and is up to 0.005 of the motor lighter.) The
/// brake's gamma and its curve act one after the other: half the pedal asks for 0.41 of the brake.
///
/// Not under 046d:c294, a G29's id until it is switched to its native mode: the maker's older
/// wheel has that id, and so have the G25, G27, Driving Force GT and Pro before their switch
/// (Linux's `hid-lg4ff.c`, read 29 December 2026, which gives it 270 deg of rotation).
pub fn defaults_of(key: &str) -> Option<WheelDefaults> {
    use crate::controls::shaping::curve::{Curve, Response};
    let curve = |curve: f64| Curve { max: 1.0, curve };
    (key == "046d:c24f").then(|| WheelDefaults {
        settings: WheelSettings {
            range_deg: 900.0,
            lock_deg: 900.0,
            brake_gamma: 0.65,
            ..Default::default()
        },
        force: crate::ffb::FfbSettings {
            strength: 0.46,
            limit: 0.86,
            damping: 0.0252,
            min_force: 0.07,
            rumble_on: true,
            slide_rumble: 0.12,
            centring_on: true,
            centring: 0.084,
            ..Default::default()
        },
        // (Steering, throttle, brake.)
        response: Response {
            curves: [Curve::LINEAR, curve(0.33), curve(0.42)],
        },
    })
}

/// Wheel position (−1..1 of half the hardware range) to steering fraction, 1:1 in angle:
/// `axis * range / lock`, clamped at full lock.
pub fn wheel_to_steer(axis: f32, s: &WheelSettings) -> f64 {
    (axis as f64 * s.range_deg as f64 / (s.lock_deg as f64).max(1.0)).clamp(-1.0, 1.0)
}

/// A connected (or previously seen) device and the raw values it has reported.
#[derive(Clone, Debug)]
pub struct Device {
    pub entity: Entity,
    pub name: String,
    /// Its USB id ("046d:c24f"), if the system tells it.
    pub key: Option<String>,
    pub connected: bool,
    /// Last raw value per source, in order of first report.
    pub values: Vec<(Source, f32)>,
    /// Time of the last deliberate input (button press or clear axis movement) [s].
    pub last_input: f64,
    /// Between being plugged in and driving (`arrival`).
    pub arrival: Arrival,
}

impl Device {
    pub fn value(&self, s: Source) -> Option<f32> {
        self.values.iter().find(|(x, _)| *x == s).map(|(_, v)| *v)
    }

    /// One of the wheels that may turn by themselves: by its name, or by its USB id.
    fn is_a_wheel(&self) -> bool {
        named_like_a_wheel(&self.name) || self.key.as_deref().is_some_and(crate::ffb::knows)
    }

    /// Plugged in, and what it reports is the driver's hand.
    fn drives(&self) -> bool {
        self.connected && self.arrival.stage == Stage::Drives
    }
}

/// An armed "bind" button: watches every source of every device until one is chosen.
#[derive(Clone, Debug)]
pub struct Capture {
    pub func: Func,
    pub started: f64,
    /// Values known when the capture was armed (rest positions).
    baseline: Vec<(Entity, Source, f32)>,
    /// Per source: rest, value at the largest excursion, the excursion.
    track: Vec<(Entity, Source, f32, f32, f32)>,
}

/// Smallest excursion (raw units, axes span −1..1) that counts as "moved" for an axis.
const MIN_AXIS_MOVE: f32 = 0.3;
const CAPTURE_TIMEOUT: f64 = 20.0;

/// Result of feeding a capture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CaptureDone {
    Bound(Entity, Binding),
}

impl Capture {
    pub fn new(func: Func, devices: &[Device], now: f64) -> Capture {
        let baseline = devices
            .iter()
            .flat_map(|d| d.values.iter().map(move |(s, v)| (d.entity, *s, *v)))
            .collect();
        Capture {
            func,
            started: now,
            baseline,
            track: Vec::new(),
        }
    }

    /// Rest position of a source that never reported before the capture: buttons rest at
    /// 0, axes at the end (pedals) or centre nearest the first value.
    fn guess_rest(s: Source, first: f32) -> f32 {
        if s.is_button() {
            0.0
        } else if first > 0.5 {
            1.0
        } else if first < -0.5 {
            -1.0
        } else {
            0.0
        }
    }

    /// Feed one raw value; returns the binding once the gesture is complete.
    pub fn feed(&mut self, e: Entity, s: Source, v: f32) -> Option<CaptureDone> {
        let i = match self.track.iter().position(|t| t.0 == e && t.1 == s) {
            Some(i) => i,
            None => {
                let rest = self
                    .baseline
                    .iter()
                    .find(|b| b.0 == e && b.1 == s)
                    .map(|b| b.2)
                    .unwrap_or_else(|| Self::guess_rest(s, v));
                self.track.push((e, s, rest, rest, 0.0));
                self.track.len() - 1
            }
        };
        let t = &mut self.track[i];
        let mv = (v - t.2).abs();
        if mv > t.4 {
            t.3 = v;
            t.4 = mv;
        }
        let (rest, peak, peak_mv) = (t.2, t.3, t.4);
        let min_move = if s.is_button() { 0.5 } else { MIN_AXIS_MOVE };
        if !self.func.analog() {
            // Digital: the first button press (or an axis pushed past half range).
            let thresh = if s.is_button() { 0.5 } else { 1.0 };
            if mv >= thresh {
                return Some(CaptureDone::Bound(e, Binding::new(s, rest, v, self.func)));
            }
            return None;
        }
        // Analogue: done when the source that moved most is released again.
        let best = self
            .track
            .iter()
            .enumerate()
            .max_by(|a, b| a.1 .4.total_cmp(&b.1 .4))
            .map(|x| x.0)?;
        if best == i && peak_mv >= min_move && mv < 0.35 * peak_mv {
            return Some(CaptureDone::Bound(
                e,
                Binding::new(s, rest, peak, self.func),
            ));
        }
        None
    }

    /// The source moving most so far (for the UI).
    pub fn leading(&self) -> Option<(Entity, Source, f32)> {
        self.track
            .iter()
            .max_by(|a, b| a.4.total_cmp(&b.4))
            .filter(|t| t.4 > 0.05)
            .map(|t| (t.0, t.1, t.4))
    }
}

/// The D-pad's directions, by the names every device's come under.
const DPAD: [GamepadButton; 4] = [
    GamepadButton::DPadUp,
    GamepadButton::DPadDown,
    GamepadButton::DPadLeft,
    GamepadButton::DPadRight,
];

/// The D-pad of the bound devices in a frame. It does what a gamepad's does, by the gamepad's own
/// tables (`gamepad::PAD_MAP`, `gamepad::MAP_PAD`, `gamepad::PAD_GLOBE`, the name prompt's picks). A
/// direction the player has bound gives its binding alone, where that binding acts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dpad([Direction; 4]);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Direction {
    held: bool,
    pressed: bool,
    bound: FunctionSet,
}

impl Dpad {
    /// Whether `b` is a direction held in this frame, and if so whether it went down in it.
    /// `acts`: which functions a binding gives where this is asked.
    pub fn on(&self, b: GamepadButton, acts: impl Fn(Function) -> bool) -> Option<bool> {
        let d = &self.0[DPAD.iter().position(|x| *x == b)?];
        (d.held && !d.bound.iter().any(acts)).then_some(d.pressed)
    }

    /// The functions a gamepad's `map` gives the directions held, with whether each went down now.
    pub fn given<'a>(
        &'a self,
        map: &'a [(PadIn, Function)],
        acts: impl Fn(Function) -> bool + Copy + 'a,
    ) -> impl Iterator<Item = (Function, bool)> + 'a {
        map.iter().filter_map(move |(i, f)| match i {
            PadIn::Button(b) => self.on(*b, acts).map(|now| (*f, now)),
            _ => None,
        })
    }
}

/// Inputs from bound devices this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WheelInput {
    pub steer: Option<f64>,
    pub throttle: Option<f64>,
    pub brake: Option<f64>,
    pub clutch: Option<f64>,
    /// Digital functions held / pressed this frame (edge), indexed by `Func::idx`.
    pub held: [bool; NFUNC],
    pub pressed: [bool; NFUNC],
    pub dpad: Dpad,
    /// Name of the device providing steering or pedals.
    pub device: Option<String>,
}

#[derive(Resource)]
pub struct WheelState {
    pub devices: Vec<Device>,
    pub profiles: BTreeMap<String, Profile>,
    pub settings: WheelSettings,
    /// The rotations and the gamma are the player's, saved or set in the drawer: no wheel's
    /// defaults take their place.
    own_settings: bool,
    pub capture: Option<Capture>,
    pub path: PathBuf,
    /// Unsaved change since this time.
    pub dirty_at: Option<f64>,
    /// `--pad-debug`: log connections, raw axis changes and buttons.
    pub debug: bool,
    /// Device whose raw values the Controller tab shows.
    pub ui_device: Option<Entity>,
    /// Last wizard message (text, error).
    pub message: Option<(String, bool)>,
    /// Active input device for the HUD.
    pub active: String,
    /// Force-feedback settings per wheel ("046d:c24f"), saved with the bindings.
    pub ffb: BTreeMap<String, crate::ffb::FfbSettings>,
    /// HUD suffix (" FFB on" / " FFB off", as the switch is; empty without an FFB wheel or while it does not steer).
    pub ffb_label: String,
    /// Response curves of the bound devices, saved with the bindings.
    pub response: crate::controls::shaping::curve::ResponseSet,
    /// What came and went, for the player (`arrival::tell`).
    pub news: Vec<News>,
    /// The controller that drove was unplugged; back again, it drives once it is ready.
    pub awaited: Option<Awaited>,
    /// A key steers, accelerates or brakes (`input::gather_input`), and when one last did [s].
    pub key_drives: bool,
    pub keys_drove: f64,
    /// A controller began to drive in this frame.
    taken_over: bool,
    /// Counts the wheels plugged in and out while the game runs: the force's writer opens the
    /// wheel anew at each (`ffb`).
    pub arrivals: u32,
    /// Counts the ranges the wheel was given (`ffb::writer::Ffb::ranges`).
    pub ranges: u32,
    /// The device the Response section edits (`None`: the one in use).
    pub response_pick: Option<String>,
    /// Bound-device travel before the response curve per control (steering as a fraction of
    /// full lock), with the device name.
    pub live_wheel: [Option<(String, f64)>; 3],
    /// The gamepad's stick (-1..1) and its throttle's and brake's trigger (0..1) as they are now, for
    /// the drawer's page; None without one.
    pub live_pad: Option<[f64; 3]>,
    /// The keyboard's keys (the drawer's Keyboard tab); saved in the player's keyboard file, not
    /// here (`controls::settings::save_keys`).
    pub keys: crate::keymap::KeyMap,
    /// The D-pad as last read (`poll`), for what reads the devices itself.
    pub dpad: Dpad,
    prev_held: [bool; NFUNC],
    debug_logged: Vec<(Entity, Source, f32)>,
}

impl Default for WheelState {
    fn default() -> Self {
        WheelState {
            devices: Vec::new(),
            profiles: BTreeMap::new(),
            settings: WheelSettings::default(),
            own_settings: false,
            capture: None,
            path: crate::paths::controls_file(),
            dirty_at: None,
            debug: false,
            ui_device: None,
            message: None,
            active: "keyboard".into(),
            ffb: BTreeMap::new(),
            ffb_label: String::new(),
            news: Vec::new(),
            awaited: None,
            key_drives: false,
            keys_drove: f64::NEG_INFINITY,
            taken_over: false,
            arrivals: 0,
            ranges: 0,
            response: Default::default(),
            response_pick: None,
            live_wheel: Default::default(),
            live_pad: None,
            keys: Default::default(),
            dpad: Dpad::default(),
            prev_held: [false; NFUNC],
            debug_logged: Vec::new(),
        }
    }
}

impl WheelState {
    /// Load `path` (missing file = no bindings yet).
    pub fn load(path: PathBuf) -> WheelState {
        let mut w = WheelState {
            path,
            ..Default::default()
        };
        match crate::store::read_to_string(&w.path) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(v) => w.apply_json(&v),
                Err(e) => warn!("{}: {e}; ignoring it", w.path.display()),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => warn!("{}: {e}", w.path.display()),
        }
        w
    }

    /// What a run starts on: the controllers' bindings of `path`, and `keys` as the ones played.
    fn at_start(path: PathBuf, keys: crate::keymap::KeyMap) -> WheelState {
        WheelState {
            keys,
            ..WheelState::load(path)
        }
    }

    fn apply_json(&mut self, v: &Value) {
        if let Some(s) = v.get("settings") {
            let ours = ["wheel_range_deg", "full_lock_rotation_deg", "brake_gamma"];
            self.own_settings = ours.iter().any(|k| s.get(k).is_some());
            let d = WheelSettings::default();
            let f = |k: &str, d: f32| {
                s.get(k)
                    .and_then(|x| x.as_f64())
                    .map(|x| x as f32)
                    .unwrap_or(d)
            };
            self.settings = WheelSettings {
                range_deg: f("wheel_range_deg", d.range_deg),
                lock_deg: f("full_lock_rotation_deg", d.lock_deg),
                brake_gamma: f("brake_gamma", d.brake_gamma),
            };
        }
        if let Some(m) = v.get("ffb").and_then(|d| d.as_object()) {
            for (k, x) in m {
                self.ffb
                    .insert(k.clone(), crate::ffb::FfbSettings::from_json(x));
            }
        }
        if let Some(devs) = v.get("devices").and_then(|d| d.as_object()) {
            for (name, p) in devs {
                self.profiles.insert(name.clone(), Profile::from_json(p));
            }
        }
        if let Some(r) = v.get("response") {
            self.response = crate::controls::shaping::curve::ResponseSet::from_json(r);
        }
    }

    pub fn to_json(&self) -> Value {
        let mut devs = Map::new();
        for (name, p) in &self.profiles {
            if !p.guessed {
                devs.insert(name.clone(), p.to_json());
            }
        }
        let mut settings = json!({});
        let mut response = self.response.clone();
        // (Defaults are not saved: they are one wheel's, and may be tuned. Beside settings of the
        // player's own a wheel's curves are, or they would be read as linear: `connect`.)
        if self.own_settings {
            for (name, r) in &self.response.defaults {
                response.devices.entry(name.clone()).or_insert(*r);
            }
            settings["wheel_range_deg"] = json!(self.settings.range_deg);
            settings["full_lock_rotation_deg"] = json!(self.settings.lock_deg);
            settings["brake_gamma"] = json!(self.settings.brake_gamma);
        }
        json!({
            "version": 1,
            "settings": settings,
            "devices": devs,
            "ffb": self.ffb.iter().map(|(k, f)| (k.clone(), f.to_json())).collect::<Map<String, Value>>(),
            "response": response.to_json(),
        })
    }

    pub fn save(&mut self) -> Result<(), String> {
        self.dirty_at = None;
        // Keep anything else in the file (other tools' keys); replace only ours.
        let before = crate::store::read_to_string(&self.path).ok();
        let read = before
            .as_deref()
            .and_then(|t| serde_json::from_str::<Value>(t).ok())
            .and_then(|v| v.as_object().cloned());
        // A file that cannot be read is replaced whole, and may hold what a player set up by
        // hand (keys of an earlier version too): it is kept beside the new one first.
        if let (Some(text), None) = (&before, &read) {
            let aside = self.path.with_file_name(match self.path.file_stem() {
                Some(stem) => format!("{}-unread.json", stem.to_string_lossy()),
                None => "controls-unread.json".into(),
            });
            let kept = crate::store::keep_copy(&aside, text)?;
            warn!(
                "{} could not be read and is replaced; as it was: {}",
                self.path.display(),
                kept.display()
            );
        }
        let mut root = read.unwrap_or_default();
        if let Value::Object(ours) = self.to_json() {
            root.extend(ours);
        }
        let text = serde_json::to_string_pretty(&Value::Object(root)).map_err(|e| e.to_string())?;
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            crate::store::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        crate::store::write_whole(&self.path, &(text + "\n"))
            .map_err(|e| format!("{}: {e}", self.path.display()))
    }

    /// The player's own rotations and gamma, from the drawer. The gamma stops following the device
    /// that brakes, so only that device's curves still belong beside it.
    pub fn set_own_settings(&mut self, s: WheelSettings) {
        self.settings = s;
        if !self.own_settings {
            let brakes = self.providing(Func::Brake).map(|d| d.name.clone());
            let kept = |name: &String, _: &mut _| Some(name) == brakes.as_ref();
            self.response.defaults.retain(kept);
        }
        self.own_settings = true;
    }

    /// Settings that are not the player's are the defaults of the devices driven: the rotations of
    /// the one that steers, the gamma of the one that brakes (its curve is that device's too).
    fn follow_defaults(&mut self) {
        if self.own_settings {
            return;
        }
        let of = |f| {
            let known = self
                .providing(f)
                .and_then(|d| defaults_of(d.key.as_deref()?));
            known.map_or_else(WheelSettings::default, |d| d.settings)
        };
        self.settings = WheelSettings {
            brake_gamma: of(Func::Brake).brake_gamma,
            ..of(Func::Steer)
        };
    }

    /// The force settings of the wheel `key`: the player's, or its defaults.
    pub fn force_of(&mut self, key: &str) -> &mut crate::ffb::FfbSettings {
        self.ffb
            .entry(key.to_string())
            .or_insert_with(|| defaults_of(key).map(|d| d.force).unwrap_or_default())
    }

    pub fn mark_dirty(&mut self, now: f64) {
        self.dirty_at = Some(now);
    }

    pub fn device(&self, e: Entity) -> Option<&Device> {
        self.devices.iter().find(|d| d.entity == e)
    }

    /// Profile for a device name: saved, else the built-in guess (added on connect).
    pub fn profile(&self, name: &str) -> Option<&Profile> {
        self.profiles.get(name).filter(|p| !p.is_empty())
    }

    /// Whether a connected device has bindings (it is then not used as a plain gamepad).
    pub fn is_bound(&self, e: Entity) -> bool {
        self.device(e)
            .is_some_and(|d| d.connected && self.profile(&d.name).is_some())
    }

    /// Whether a device is a gamepad to the reader, driven by its built-in map
    /// (`gamepad::PAD_MAP`) and shown with it: no bindings of its own, and not named like a
    /// wheel. (A wheel without bindings is read by that map only while no gamepad is
    /// there, `pick_pad`; it is shown with its rows to bind, the way to make it a wheel.)
    pub fn shows_the_pad_map(&self, name: &str) -> bool {
        self.profile(name).is_none() && !named_like_a_wheel(name)
    }

    /// Which unbound gamepad plays the "pad" role: the one used most recently, and never a
    /// device named like a wheel while a real pad is there (an unbound wheel would
    /// otherwise steal the role from the pad).
    pub fn pick_pad(&self, candidates: impl Iterator<Item = Entity>) -> Option<Entity> {
        let wheel_like = |e: Entity| self.device(e).is_some_and(|d| named_like_a_wheel(&d.name));
        let last = |e: Entity| self.device(e).map(|d| d.last_input).unwrap_or(-1.0);
        let drives = |e: Entity| self.device(e).is_none_or(Device::drives);
        candidates.filter(|e| !self.is_bound(*e) && drives(*e)).max_by(|a, b| {
            (!wheel_like(*a), last(*a))
                .partial_cmp(&(!wheel_like(*b), last(*b)))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    }

    pub fn connect(&mut self, e: Entity, name: &str, vendor: Option<u16>, product: Option<u16>) {
        if self.debug {
            info!(
                "pad-debug: connected {e}: \"{name}\" vendor {:04x?} product {:04x?}",
                vendor, product
            );
        }
        let ids = vendor.zip(product);
        let key = ids.map(|(v, p)| format!("{v:04x}:{p:04x}"));
        // The curves go with the gamma: beside a gamma of the player's own, a wheel without saved
        // curves stays linear, as it was when that file was written.
        match key.as_deref().and_then(defaults_of) {
            None if !self.own_settings => _ = self.response.defaults.remove(name),
            Some(d) if !self.own_settings || self.response.devices.contains_key(name) => {
                self.response.defaults.insert(name.to_string(), d.response);
            }
            _ => {}
        }
        let built_in = default_profile(name, key.as_deref());
        match self.devices.iter_mut().find(|d| d.entity == e) {
            Some(d) => {
                d.connected = true;
                d.name = name.to_string();
                d.key = key;
            }
            None => self.devices.push(Device {
                entity: e,
                name: name.to_string(),
                key,
                connected: true,
                values: Vec::new(),
                last_input: -1.0,
                arrival: Arrival::default(),
            }),
        }
        if !self.profiles.contains_key(name) {
            if let Some(p) = built_in {
                let tab = crate::keymap::fixed_label(crate::controls::Function::ControllerTab);
                info!("controller \"{name}\": using the built-in bindings (rebind in the drawer's Controller tab, {tab})");
                self.profiles.insert(name.to_string(), p);
            }
        } else {
            info!(
                "controller \"{name}\": bindings loaded from {}",
                self.path.display()
            );
        }
        // (Only beside bindings of its own: alone they would make it a wheel that cannot steer.)
        if let Some(p) = self.profiles.get_mut(name).filter(|p| !p.is_empty()) {
            for &(f, b) in known_globe(name) {
                if !p.said[f.idx()] && p.binds[f.idx()].is_none() {
                    p.binds[f.idx()] = Some(Binding::new(Source::Button(b), 0.0, 1.0, f));
                }
            }
        }
        if let Some(p) = self.profile(name).filter(|_| self.debug) {
            for f in Func::ALL {
                if let Some(b) = p.get(f) {
                    info!("pad-debug: \"{name}\" {} is on {}", f.key(), b.source.key());
                }
            }
        }
        if self.ui_device.is_none() {
            self.ui_device = Some(e);
        }
    }

    /// A device just connected may be a wheel that turns by itself: nothing it reports counts until
    /// it is ready. `mid_game`: it was not there as the game started.
    pub fn arrives(&mut self, e: Entity, now: f64, mid_game: bool) {
        let drives_next = !mid_game || self.awaited.is_some();
        if let Some(a) = &mut self.awaited {
            a.back = Some(e);
        }
        let Some(d) = self.devices.iter_mut().find(|d| d.entity == e) else {
            return;
        };
        if !d.is_a_wheel() {
            if self.awaited.is_some() {
                self.news.push(News::Ready { drives: true });
            }
            return;
        }
        d.arrival = Arrival::new(now, mid_game, drives_next);
        if mid_game {
            self.arrivals = self.arrivals.wrapping_add(1);
            self.news.push(News::Found);
        }
    }

    /// Once a frame: the arrivals under way.
    pub fn step_arrivals(&mut self, now: f64) {
        for d in self.devices.iter_mut().filter(|d| d.connected) {
            if d.arrival.used() {
                continue;
            }
            let profile = self.profiles.get_mut(&d.name).filter(|p| !p.is_empty());
            let bound = |f: Func| Some(profile.as_ref()?.get(f)?.source);
            let steer = bound(Func::Steer).unwrap_or(Source::Axis(GamepadAxis::LeftStickX));
            let axes: Vec<Source> = Func::ALL.into_iter().filter_map(bound).collect();
            let before = d.arrival.stage;
            if before == Stage::Drives {
                d.arrival.note_use(self.ranges, &d.values, steer, &axes);
                continue;
            }
            // (The button that it takes over with, or one that is held, is no press for the game.)
            let changed = d.arrival.step(now, self.ranges, &d.values, steer, &axes);
            self.taken_over |= changed && d.arrival.stage == Stage::Drives;
            if !changed || before != Stage::GettingReady {
                continue;
            }
            // (Its pedals are at rest now, whatever they reported before.)
            for b in profile.into_iter().flat_map(|p| p.binds.iter_mut().flatten()) {
                if let Some((_, v)) = d.values.iter().find(|(s, _)| *s == b.source) {
                    b.learn_rest(*v);
                }
            }
            if d.arrival.mid_game() {
                let drives = d.arrival.stage == Stage::Drives;
                self.news.push(News::Ready { drives });
            }
        }
    }

    /// Whether the device `e` drives, as far as it is concerned.
    pub fn drives(&self, e: Entity) -> bool {
        self.device(e).is_some_and(Device::drives)
    }

    /// The player goes on without the controller that was unplugged: back again, it waits to be used.
    pub fn goes_on_without(&mut self) {
        self.awaited = None;
        for d in &mut self.devices {
            d.arrival.waits_to_be_used();
        }
    }

    /// Whether the wheel with the USB id `key` may be set up: it no longer turns by itself. One that
    /// is not among the devices (`steers_with`) is given the longest time there is, unless it was there
    /// as the game started; `open_s`: how long the writer has had it.
    pub fn may_be_set_up(&self, key: &str, from_the_start: bool, open_s: f64) -> bool {
        let is_it = |d: &&Device| d.connected && d.key.as_deref() == Some(key);
        match self.devices.iter().find(is_it) {
            Some(d) => d.arrival.stage != Stage::GettingReady,
            None => from_the_start || open_s >= crate::arrival::LONGEST_S,
        }
    }

    /// Whether the steering has reported where it is. Until then it reads as the middle.
    pub fn steering_is_known(&self) -> bool {
        self.bound(Func::Steer).is_some_and(|(d, b)| d.value(b.source).is_some())
    }

    /// The device is gone, and with it all it reported: nothing is held, pressed or turned by it.
    #[cfg(test)]
    pub fn disconnect(&mut self, e: Entity) {
        self.gone(e, None);
    }

    /// The same while the game runs, at `now`: the player is told, and the car may have lost its driver.
    pub fn gone(&mut self, e: Entity, now: Option<f64>) {
        let bound = self.is_bound(e);
        let wheel_steers = self.bound(Func::Steer).is_some();
        let Some(d) = self.devices.iter_mut().find(|d| d.entity == e) else {
            return;
        };
        let was = d.arrival.stage;
        let last = d.last_input;
        let used = d.arrival.used();
        d.connected = false;
        d.values.clear();
        d.last_input = -1.0;
        if self.debug {
            info!("pad-debug: disconnected {e}: \"{}\"", d.name);
        }
        let Some(now) = now else { return };
        let wheel = d.is_a_wheel();
        if let Some(a) = self.awaited.as_mut().filter(|a| a.back == Some(e)) {
            a.back = None;
        }
        let profile = self.profiles.get(&d.name);
        let analog = |f: &Func| profile.is_some_and(|p| p.get(*f).is_some());
        let drove = was == Stage::Drives
            && now - self.keys_drove > crate::arrival::KEYS_S
            && if bound {
                // (Not one that only lies there while the player drives with the keys.)
                used && [Func::Steer, Func::Throttle, Func::Brake].iter().any(analog)
            } else {
                !wheel_steers && crate::arrival::in_hand(last, now)
            };
        if wheel {
            self.arrivals = self.arrivals.wrapping_add(1);
        }
        // (One that goes while it gets ready changes its mode and comes back at once.)
        if was != Stage::GettingReady {
            self.news.push(News::Gone);
        }
        if drove && UNPLUGGED == Unplugged::Pauses {
            // (Perhaps the second one in the same pause.)
            self.awaited = Some(Awaited { back: None, ..self.awaited.unwrap_or_default() });
        }
    }

    /// One raw value from a device: store it, feed an armed capture, learn guessed rests.
    pub fn raw(&mut self, e: Entity, s: Source, v: f32, now: f64) {
        let Some(d) = self.devices.iter_mut().find(|d| d.entity == e) else {
            return;
        };
        let first = d.value(s).is_none();
        let ready = d.arrival.stage != Stage::GettingReady;
        let moved = match d.value(s) {
            _ if s.is_button() => v > 0.5,
            Some(old) => (v - old).abs() > 0.05,
            None => false,
        };
        if moved {
            d.last_input = now;
        }
        match d.values.iter_mut().find(|(x, _)| *x == s) {
            Some(slot) => slot.1 = v,
            None => d.values.push((s, v)),
        }
        let name = d.name.clone();
        if self.debug {
            let last = self.debug_logged.iter_mut().find(|x| x.0 == e && x.1 == s);
            let log = match (&s, last) {
                (Source::Button(_), _) => true,
                (_, Some(l)) if (v - l.2).abs() <= 0.1 => false,
                (_, Some(l)) => {
                    l.2 = v;
                    true
                }
                (_, None) => {
                    self.debug_logged.push((e, s, v));
                    true
                }
            };
            if log {
                info!(
                    "pad-debug: \"{name}\" {} [{}] = {v:+.3}",
                    s.label(),
                    s.key()
                );
            }
        }
        if first && ready {
            if let Some(p) = self.profiles.get_mut(&name) {
                for b in p.binds.iter_mut().flatten() {
                    if b.source == s {
                        b.learn_rest(v);
                    }
                }
            }
        }
        // (The rim's own turning is not the control the player shows.)
        if let Some(cap) = self.capture.as_mut().filter(|_| ready) {
            if let Some(CaptureDone::Bound(dev, b)) = cap.feed(e, s, v) {
                let func = cap.func;
                self.capture = None;
                self.bind(dev, func, b, now);
                // (The press that is bound is not a press for the game too.)
                if let Some(i) = DPAD.iter().position(|d| Source::Button(*d) == b.source) {
                    self.dpad.0[i].held = true;
                }
            }
        }
    }

    pub fn bind(&mut self, dev: Entity, func: Func, b: Binding, now: f64) {
        let Some(name) = self.device(dev).map(|d| d.name.clone()) else {
            return;
        };
        self.profiles.entry(name.clone()).or_default().set(func, b);
        let range = if func.analog() {
            format!(" ({:+.2} -> {:+.2})", b.rest, b.full)
        } else {
            String::new()
        };
        self.message = Some((
            format!("{}: {} on {}{range}", func.title(), b.source.label(), name),
            false,
        ));
        info!(
            "controller \"{name}\": {} bound to {} [{}]{range}",
            func.key(),
            b.source.label(),
            b.source.key()
        );
        self.ui_device = Some(dev);
        self.mark_dirty(now);
    }

    pub fn unbind(&mut self, dev: Entity, func: Func, now: f64) {
        let Some(name) = self.device(dev).map(|d| d.name.clone()) else {
            return;
        };
        if let Some(p) = self.profiles.get_mut(&name) {
            p.clear(func);
        }
        self.mark_dirty(now);
    }

    /// Bound, connected devices that provide steering, throttle or brake.
    pub fn driving_devices(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for d in self.devices.iter().filter(|d| d.connected) {
            let drives = self.profile(&d.name).is_some_and(|p| {
                [Func::Steer, Func::Throttle, Func::Brake]
                    .iter()
                    .any(|f| p.get(*f).is_some())
            });
            if drives && !v.contains(&d.name) {
                v.push(d.name.clone());
            }
        }
        v
    }

    /// The connected device that drives and that `f` is read from, and its binding: the first that the player has
    /// bound it on, else the first where it is built in.
    pub fn bound(&self, f: Func) -> Option<(&Device, &Binding)> {
        let on = |chosen: bool| {
            self.devices.iter().filter(|d| d.drives()).find_map(|d| {
                let p = self.profile(&d.name).filter(|p| p.chosen(f) == chosen)?;
                Some((d, p.get(f)?))
            })
        };
        on(true).or_else(|| on(false))
    }

    fn providing(&self, f: Func) -> Option<&Device> {
        self.bound(f).map(|(d, _)| d)
    }

    /// Whether the wheel with the USB id `key` is the one that steers. It is not while another
    /// device does: its motor would turn a rim that nobody holds. Only when that wheel is not
    /// among the devices, a device that is not named like a wheel may be it, as a layer such as
    /// Steam's shows it. (Whether such a layer can show both at once was not checked: the force
    /// is then off, and the Controller tab says why.)
    pub fn steers_with(&self, key: &str) -> bool {
        let is_it = |d: &Device| d.key.as_deref() == Some(key);
        let there = self.devices.iter().any(|d| d.connected && is_it(d));
        self.providing(Func::Steer).is_some_and(|d| {
            is_it(d) || (!there && (d.key.is_none() || !named_like_a_wheel(&d.name)))
        })
    }

    /// Why the wheel with the USB id `key` gets no force though it is switched on, if so.
    pub fn no_force_because(&self, key: &str) -> Option<&'static str> {
        let it = self.devices.iter().find(|d| d.connected && d.key.as_deref() == Some(key));
        if self.steers_with(key) {
            None
        } else if it.is_some_and(|d| d.arrival.stage == Stage::GettingReady) {
            Some("no force yet: the wheel finds its middle")
        } else if it.is_some_and(|d| d.arrival.stage == Stage::Ready) {
            Some("no force yet: turn the wheel or press a pedal to drive with it")
        } else if self.providing(Func::Steer).is_some() {
            Some("no force: another device steers")
        } else {
            Some("no force yet: bind this wheel's steering, above")
        }
    }

    /// The bound device whose response the Controller tab edits: the user's pick while it is still
    /// there, else the one that steers, else the first driven with.
    pub fn response_target(&self) -> Option<String> {
        let devs = self.driving_devices();
        let picked = self.response_pick.clone().filter(|n| devs.contains(n));
        let steers = || self.providing(Func::Steer).map(|d| d.name.clone());
        picked.or_else(steers).or_else(|| devs.first().cloned())
    }

    pub fn start_capture(&mut self, func: Func, now: f64) {
        self.capture = Some(Capture::new(func, &self.devices, now));
        self.message = Some((format!("{}: {}", func.title(), func.prompt()), false));
    }

    /// Time out an armed capture; save pending changes after a short rest.
    pub fn housekeeping(&mut self, now: f64) {
        if self
            .capture
            .as_ref()
            .is_some_and(|c| now - c.started > CAPTURE_TIMEOUT)
        {
            self.capture = None;
            self.message = Some(("bind timed out: nothing moved enough".into(), true));
        }
        if self.dirty_at.is_some_and(|t| now - t > 0.5) {
            match self.save() {
                Ok(()) => info!("controller bindings saved to {}", self.path.display()),
                Err(e) => {
                    warn!("saving controller bindings: {e}");
                    self.message = Some((format!("save failed: {e}"), true));
                }
            }
        }
    }

    /// Read every bound function from the connected devices (first device binding a
    /// function wins). Nothing is reported while a bind capture is armed.
    pub fn poll(&mut self) -> WheelInput {
        use crate::controls::shaping::curve::Control;
        let mut out = WheelInput::default();
        self.follow_defaults();
        self.live_wheel = Default::default();
        // (Read while binding too: what is held then is not pressed after it.)
        self.dpad = self.read_dpad();
        if self.capture.is_some() {
            self.prev_held = [false; NFUNC];
            return out;
        }
        for f in Func::ALL {
            let found = self
                .bound(f)
                .map(|(d, b)| (d.name.clone(), b.value(d.value(b.source), f.bipolar())));
            let Some((name, v)) = found else { continue };
            // Travel before the response curve, and the control it shapes.
            let (x, ctl) = match f {
                Func::Steer => (wheel_to_steer(v, &self.settings), Some(Control::Steer)),
                Func::Throttle => (v as f64, Some(Control::Throttle)),
                Func::Brake => (
                    (v as f64).powf(self.settings.brake_gamma.clamp(0.2, 5.0) as f64),
                    Some(Control::Brake),
                ),
                _ => (v as f64, None),
            };
            if let Some(c) = ctl {
                let curve = self.response.device(&name).get(c);
                self.live_wheel[c.idx()] = Some((name.clone(), x));
                let y = if c == Control::Steer {
                    curve.apply_signed(x)
                } else {
                    curve.apply(x)
                };
                match c {
                    Control::Steer => out.steer = Some(y),
                    Control::Throttle => out.throttle = Some(y),
                    Control::Brake => out.brake = Some(y),
                }
            }
            match f {
                Func::Steer | Func::Throttle | Func::Brake => {}
                Func::Clutch => out.clutch = Some(x),
                _ => out.held[f.idx()] = v > 0.5,
            }
            if f.analog() && out.device.is_none() {
                out.device = Some(name);
            }
        }
        if std::mem::take(&mut self.taken_over) {
            self.prev_held = out.held;
            self.dpad.0.iter_mut().for_each(|d| d.pressed = false);
        }
        for i in 0..NFUNC {
            out.pressed[i] = out.held[i] && !self.prev_held[i];
        }
        self.prev_held = out.held;
        out.dpad = self.dpad;
        out
    }

    /// (Not in a browser: there a wheel's 13th to 16th buttons come under the D-pad's names, and
    /// its D-pad as an axis.)
    fn read_dpad(&self) -> Dpad {
        let mut now = Dpad::default();
        if cfg!(target_arch = "wasm32") {
            return now;
        }
        for d in self.devices.iter().filter(|d| d.drives()) {
            let Some(p) = self.profile(&d.name) else { continue };
            for (i, dir) in now.0.iter_mut().enumerate() {
                let source = Source::Button(DPAD[i]);
                if d.value(source).is_none_or(|v| v <= 0.5) {
                    continue;
                }
                dir.held = true;
                for f in Func::ALL {
                    let on_it = p.get(f).is_some_and(|b| b.source == source);
                    dir.bound.insert_if(Function::from(f), on_it);
                }
            }
        }
        for (dir, before) in now.0.iter_mut().zip(self.dpad.0) {
            dir.pressed = dir.held && !before.held;
        }
        now
    }
}

pub struct WheelPlugin {
    pub debug: bool,
    /// `--demo-wheel`: a simulated bound wheel (layout checks without hardware; nothing is
    /// saved unless edited).
    pub demo: bool,
}

impl Plugin for WheelPlugin {
    fn build(&self, app: &mut App) {
        let keys = crate::controls::settings::keys();
        let mut w = WheelState::at_start(crate::paths::controls_file(), keys);
        w.debug = self.debug;
        if self.demo {
            let e = Entity::from_raw_u32(1_000_000).expect("valid index");
            let name = "Demo Wheel (simulated)";
            w.connect(e, name, None, None);
            let mut p = Profile::default();
            let ax = |n: u32| Source::Axis(GamepadAxis::Other((3 << 16) | n));
            let key = |n: u32| Source::Button(GamepadButton::Other((1 << 16) | n));
            p.binds[Func::Steer.idx()] = Some(Binding::new(ax(0), 0.0, 1.0, Func::Steer));
            p.binds[Func::Throttle.idx()] = Some(Binding::new(ax(2), 1.0, -1.0, Func::Throttle));
            p.binds[Func::Brake.idx()] = Some(Binding::new(ax(5), 1.0, -1.0, Func::Brake));
            p.binds[Func::ShiftUp.idx()] = Some(Binding::new(key(0x124), 0.0, 1.0, Func::ShiftUp));
            p.binds[Func::ShiftDown.idx()] =
                Some(Binding::new(key(0x125), 0.0, 1.0, Func::ShiftDown));
            p.guessed = true;
            w.profiles.insert(name.into(), p);
            for (s, v) in [
                (ax(0), 0.08),
                (ax(1), -1.0),
                (ax(2), 0.2),
                (ax(5), 1.0),
                (key(0x120), 1.0),
            ] {
                w.raw(e, s, v, 0.0);
            }
        }
        app.insert_resource(w);
    }
}

/// Raw device events → `WheelState` (runs before the input gathering).
pub fn track_raw(
    mut w: ResMut<WheelState>,
    mut conn: MessageReader<GamepadConnectionEvent>,
    mut axes: MessageReader<RawGamepadAxisChangedEvent>,
    mut buttons: MessageReader<RawGamepadButtonChangedEvent>,
    ffb: Option<Res<crate::ffb::FfbRes>>,
    time: Res<Time>,
    mut running: Local<bool>,
) {
    let now = time.elapsed_secs_f64();
    // (What is there as the game starts is reported before its first frame.)
    let mid_game = std::mem::replace(&mut *running, true);
    for c in conn.read() {
        match &c.connection {
            GamepadConnection::Connected {
                name,
                vendor_id,
                product_id,
            } => {
                w.connect(c.gamepad, name, *vendor_id, *product_id);
                w.arrives(c.gamepad, now, mid_game);
            }
            GamepadConnection::Disconnected => w.gone(c.gamepad, Some(now)),
        }
    }
    for a in axes.read() {
        w.raw(a.gamepad, Source::Axis(a.axis), a.value, now);
    }
    for b in buttons.read() {
        w.raw(b.gamepad, Source::Button(b.button), b.value, now);
    }
    // (After the reports: one that is already in a new range's scale then finds that range counted.)
    if let Some(f) = ffb.as_ref().and_then(|f| f.ffb.as_ref()) {
        w.ranges = f.ranges();
    }
    if w.key_drives {
        w.keys_drove = now;
    }
    w.step_arrivals(now);
    w.housekeeping(now);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(b: GamepadButton, f: Func) -> Binding {
        Binding::new(Source::Button(b), 0.0, 1.0, f)
    }

    /// One control may have a function of the driving and one of the globe, not two of the
    /// globe. Until the globe's are bound the paddles zoom and "Start run" drives there; one
    /// that is unbound stays so, in the file too.
    #[test]
    fn the_globes_functions_share_the_drivings_controls() {
        use GamepadButton as G;
        let mut p = Profile::default();
        for (f, b) in [(Func::ShiftUp, G::North), (Func::ShiftDown, G::West), (Func::StartRun, G::Start)] {
            p.set(f, button(b, f));
        }
        let of = |p: &Profile, f: Func| p.get(f).map(|b| b.source);
        assert_eq!(of(&p, Func::GlobeIn), Some(Source::Button(G::North)));
        assert_eq!(of(&p, Func::GlobeOut), Some(Source::Button(G::West)));
        assert_eq!(of(&p, Func::GlobeDrive), Some(Source::Button(G::Start)));
        assert_eq!(of(&p, Func::Back), None);
        assert_eq!(p.to_json().as_object().unwrap().len(), 3, "what is followed is not written");

        p.set(Func::GlobePanEast, button(G::North, Func::GlobePanEast));
        assert_eq!(of(&p, Func::ShiftUp), Some(Source::Button(G::North)), "the paddle still shifts");
        assert_eq!(of(&p, Func::GlobeIn), None, "and turns the earth, not both");
        p.set(Func::GlobePanWest, button(G::North, Func::GlobePanWest));
        assert_eq!(of(&p, Func::GlobePanEast), None, "two of the globe's");
        p.clear(Func::GlobeIn);
        assert_eq!(of(&p, Func::GlobeIn), None);
        let back = Profile::from_json(&p.to_json());
        assert_eq!(back, Profile { guessed: p.guessed, said: back.said, ..p.clone() });
        assert_eq!(of(&back, Func::GlobeIn), None, "unbound, and saved so");
        assert_eq!(of(&back, Func::GlobePanEast), None);
        assert_eq!(of(&back, Func::GlobeOut), Some(Source::Button(G::West)));
    }

    /// A G29 whose bindings were saved before the globe had any gets its own buttons there, its
    /// saved ones as they were; one the player unbound stays unbound. With nothing bound it is
    /// no wheel yet, and gets none.
    #[test]
    fn a_known_wheel_has_its_buttons_on_the_globe() {
        let name = "G29 Driving Force Racing Wheel";
        let e = Entity::from_raw_u32(7).unwrap();
        let mut saved = Profile::default();
        let steer = Source::Axis(GamepadAxis::LeftStickX);
        saved.set(Func::Steer, Binding::new(steer, 0.0, 1.0, Func::Steer));
        let connected = |p: &Profile| {
            let mut w = WheelState::default();
            w.apply_json(&json!({"devices": {name: p.to_json()}}));
            w.connect(e, name, None, None);
            w.profiles.remove(name).unwrap()
        };
        let known = known_globe(name);
        assert_eq!(known.is_empty(), !cfg!(any(target_os = "macos", target_os = "linux")));
        let p = connected(&saved);
        assert_eq!(p.get(Func::Steer), saved.get(Func::Steer));
        for &(f, b) in known {
            assert_eq!(p.get(f).map(|b| b.source), Some(Source::Button(b)), "{f:?}");
            saved.clear(f);
            assert_eq!(connected(&saved).get(f), None, "{f:?} unbound");
        }
        assert!(known_globe("Some Wheel").is_empty());
        if default_profile(name, None).is_none() {
            let mut w = WheelState::default();
            w.connect(e, name, None, None);
            assert!(w.profile(name).is_none() && !w.is_bound(e));
        }
    }

    fn dev(w: &mut WheelState, n: u32, name: &str) -> Entity {
        let e = Entity::from_raw_u32(n).unwrap();
        w.connect(e, name, None, None);
        e
    }

    /// The start and the car's own control are buttons a wheel can bind, under their own
    /// names in `controls.json`, unbound in a new profile; every function once.
    #[test]
    fn start_and_own_control_are_wheel_functions() {
        assert_eq!(Func::ALL.len(), 20);
        for (f, key, title) in [
            (Func::StartRun, "start_run", "Start run"),
            (Func::CarControl, "car_control", "Car's own control"),
        ] {
            assert_eq!((f.key(), f.title()), (key, title));
            assert!(!f.analog());
            assert!(Profile::default().get(f).is_none());
        }
        for (i, f) in Func::ALL.iter().enumerate() {
            assert_eq!(f.idx(), i);
            assert_eq!(Func::ALL.iter().filter(|g| g.key() == f.key()).count(), 1);
        }
    }

    #[test]
    fn source_text_round_trip() {
        for s in [
            Source::Axis(GamepadAxis::LeftZ),
            Source::Axis(GamepadAxis::Other(196613)),
            Source::Button(GamepadButton::South),
            Source::Button(GamepadButton::Other(65828)),
        ] {
            assert_eq!(Source::parse(&s.key()), Some(s), "{}", s.key());
        }
        assert_eq!(
            Source::Button(GamepadButton::Other(65828)).label(),
            "btn 0x124"
        );
        assert_eq!(Source::parse("axis:Nope"), None);
    }

    #[test]
    fn normalisation_range_invert_deadzone() {
        // Pedal resting at +1, pressed towards −1 (hid-lg4ff style).
        let mut b = Binding::new(Source::Axis(GamepadAxis::LeftZ), 1.0, -1.0, Func::Throttle);
        b.deadzone = 0.0;
        assert_eq!(b.value(None, false), 0.0, "never reported = released");
        assert_eq!(b.value(Some(1.0), false), 0.0);
        assert!((b.value(Some(0.0), false) - 0.5).abs() < 1e-6);
        assert_eq!(b.value(Some(-1.0), false), 1.0);
        assert_eq!(b.value(Some(1.2), false), 0.0, "clamped beyond rest");
        b.invert = true;
        assert_eq!(b.value(Some(-1.0), false), 0.0);
        assert_eq!(b.value(Some(1.0), false), 1.0);
        b.invert = false;
        // Deadzone at both ends of a pedal.
        b.deadzone = 0.05;
        assert_eq!(
            b.value(Some(0.95), false),
            0.0,
            "2.5 % pressed is inside the deadzone"
        );
        assert_eq!(
            b.value(Some(-0.95), false),
            1.0,
            "97.5 % pressed reads full"
        );
        assert!((b.value(Some(0.0), false) - 0.5).abs() < 1e-6);
        // Steering: centred at 0.02, full right at 1.0; symmetric, deadzone around centre.
        let mut s = Binding::new(Source::Axis(GamepadAxis::LeftStickX), 0.0, 1.0, Func::Steer);
        assert_eq!(s.value(Some(-0.5), true), -0.5);
        assert_eq!(s.value(Some(-1.5), true), -1.0);
        s.invert = true;
        assert_eq!(s.value(Some(0.25), true), -0.25);
        s.invert = false;
        s.deadzone = 0.1;
        assert_eq!(s.value(Some(0.05), true), 0.0);
        assert!((s.value(Some(0.55), true) - 0.5).abs() < 1e-6);
        // Degenerate range reads zero.
        assert_eq!(
            Binding::new(Source::Axis(GamepadAxis::LeftZ), 0.3, 0.3, Func::Brake)
                .value(Some(1.0), false),
            0.0
        );
    }

    #[test]
    fn capture_pedal_resting_at_end() {
        let mut w = WheelState {
            path: std::env::temp_dir().join("m7-unused.json"),
            ..Default::default()
        };
        let e = dev(&mut w, 7, "Some Wheel");
        // Wheel jitter already known; the brake pedal has never reported (rests at +1).
        w.raw(e, Source::Axis(GamepadAxis::LeftStickX), 0.01, 0.0);
        w.start_capture(Func::Brake, 1.0);
        w.raw(e, Source::Axis(GamepadAxis::LeftStickX), 0.05, 1.1); // small wheel nudge
        for v in [0.97, 0.6, 0.0, -0.7, -0.98, -0.99, -0.5, 0.3, 0.8] {
            w.raw(e, Source::Axis(GamepadAxis::RightZ), v, 1.2);
        }
        assert!(w.capture.is_none(), "released: capture finished");
        let b = *w.profile("Some Wheel").unwrap().get(Func::Brake).unwrap();
        assert_eq!(b.source, Source::Axis(GamepadAxis::RightZ));
        assert_eq!((b.rest, b.full), (1.0, -0.99));
        assert!(b.deadzone > 0.0);
        assert!(w.dirty_at.is_some());
        // Reads 0 at rest, 1 fully pressed.
        assert_eq!(b.value(Some(1.0), false), 0.0);
        assert_eq!(b.value(Some(-0.99), false), 1.0);
    }

    #[test]
    fn capture_steering_and_button_and_timeout() {
        let mut w = WheelState {
            path: std::env::temp_dir().join("m7-unused.json"),
            ..Default::default()
        };
        let e = dev(&mut w, 3, "Wheel");
        let x = Source::Axis(GamepadAxis::Other(196608));
        w.raw(e, x, -0.01, 0.0);
        w.start_capture(Func::Steer, 0.5);
        for v in [0.1, 0.4, 0.9, 1.0, 0.7, 0.2] {
            w.raw(e, x, v, 0.6);
        }
        assert!(w.capture.is_none());
        let s = *w.profile("Wheel").unwrap().get(Func::Steer).unwrap();
        assert_eq!((s.source, s.rest, s.full), (x, -0.01, 1.0));
        // Digital: next button press, even an unknown evdev code.
        w.start_capture(Func::ShiftUp, 1.0);
        let paddle = Source::Button(GamepadButton::Other(65828));
        w.raw(e, Source::Axis(GamepadAxis::Other(196608)), 0.1, 1.1); // no
        assert!(w.capture.is_some());
        w.raw(e, paddle, 1.0, 1.2);
        assert!(w.capture.is_none());
        assert_eq!(
            w.profile("Wheel")
                .unwrap()
                .get(Func::ShiftUp)
                .unwrap()
                .source,
            paddle
        );
        // Same source rebound to another function moves there.
        w.start_capture(Func::Camera, 2.0);
        w.raw(e, paddle, 0.0, 2.1);
        w.raw(e, paddle, 1.0, 2.2);
        let p = w.profile("Wheel").unwrap();
        assert!(p.get(Func::ShiftUp).is_none() && p.get(Func::Camera).is_some());
        // Nothing moves: times out.
        w.start_capture(Func::Clutch, 3.0);
        w.raw(e, x, 0.0, 3.1);
        w.dirty_at = None;
        w.housekeeping(3.0 + CAPTURE_TIMEOUT + 0.1);
        assert!(w.capture.is_none() && w.message.as_ref().unwrap().1);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_kept_before_it_is_replaced() {
        let dir = std::env::temp_dir().join(format!("m7-controls-unread-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("controls.json");
        let broken = "{ \"keyboard\": { \"throttle\": [\"KeyI\"] },";
        std::fs::write(&path, broken).unwrap();
        let mut w = WheelState::load(path.clone());
        w.save().unwrap();
        let aside = dir.join("controls-unread.json");
        assert_eq!(std::fs::read_to_string(&aside).unwrap(), broken);
        assert!(serde_json::from_str::<Value>(&std::fs::read_to_string(&path).unwrap()).is_ok());
        // The same text again makes no second copy; another one gets a name of its own.
        std::fs::write(&path, broken).unwrap();
        w.save().unwrap();
        assert!(!dir.join("controls-unread-2.json").exists());
        std::fs::write(&path, "not json").unwrap();
        w.save().unwrap();
        let second = std::fs::read_to_string(dir.join("controls-unread-2.json")).unwrap();
        assert_eq!(second, "not json");
        assert_eq!(std::fs::read_to_string(&aside).unwrap(), broken);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn profile_save_load_round_trip() {
        let path =
            std::env::temp_dir().join(format!("m7-controls-test-{}.json", std::process::id()));
        let mut w = WheelState {
            path: path.clone(),
            ..Default::default()
        };
        w.own_settings = true;
        w.settings = WheelSettings {
            range_deg: 1080.0,
            lock_deg: 540.0,
            brake_gamma: 1.6,
        };
        let e = dev(&mut w, 1, "Fancy Wheel \"Pro\"");
        let mut b = Binding::new(
            Source::Axis(GamepadAxis::Other(196610)),
            1.0,
            -0.98,
            Func::Throttle,
        );
        b.invert = true;
        b.deadzone = 0.07;
        w.bind(e, Func::Throttle, b, 0.0);
        w.bind(
            e,
            Func::ShiftDown,
            Binding::new(
                Source::Button(GamepadButton::Other(65829)),
                0.0,
                1.0,
                Func::ShiftDown,
            ),
            0.0,
        );
        // A guessed profile is not saved.
        w.profiles.insert(
            "Guess".into(),
            Profile {
                guessed: true,
                ..Profile::default()
            },
        );
        w.ffb.insert(
            "046d:c24f".into(),
            crate::ffb::FfbSettings {
                confirmed: true,
                enabled: true,
                invert: true,
                ..Default::default()
            },
        );
        // Foreign keys in the file survive a save.
        std::fs::write(&path, r#"{"other_tool": {"x": 1}, "version": 1}"#).unwrap();
        w.save().unwrap();
        let raw: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["other_tool"]["x"], 1);
        let l = WheelState::load(path.clone());
        assert_eq!(l.ffb, w.ffb);
        assert_eq!(l.settings, w.settings);
        assert_eq!(
            l.profiles.get("Fancy Wheel \"Pro\""),
            w.profiles.get("Fancy Wheel \"Pro\"")
        );
        assert!(!l.profiles.contains_key("Guess"));
        // Missing / broken files load as empty.
        std::fs::write(&path, "{ not json").unwrap();
        assert!(WheelState::load(path.clone()).profiles.is_empty());
        let _ = std::fs::remove_file(&path);
        assert!(WheelState::load(path).profiles.is_empty());
    }

    /// The keys are not `controls.json`'s: a section an older game saved there is let be (it is
    /// read once, `controls::saved_keys`), and the ones changed are not written.
    #[test]
    fn the_keys_are_not_in_controls_file() {
        use crate::controls::Function;
        use crate::keymap::KeyMap;
        let path =
            std::env::temp_dir().join(format!("m7-controls-keys-{}.json", std::process::id()));
        let old = r#"{"version": 1, "settings": {"wheel_range_deg": 1080.0}, "devices": {}, "other_tool": [1, 2]}"#;
        std::fs::write(&path, old).unwrap();
        let mut w = WheelState::load(path.clone());
        assert_eq!(w.keys, KeyMap::default());
        assert_eq!(w.settings.range_deg, 1080.0);
        w.keys
            .take_over(Function::Camera, 1, KeyCode::ShiftRight)
            .unwrap();
        w.save().unwrap();
        let read = |path: &PathBuf| -> Value {
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
        };
        let mut raw = read(&path);
        assert_eq!(raw["other_tool"], json!([1, 2]));
        assert_eq!(raw["settings"]["wheel_range_deg"], 1080.0);
        assert_eq!(raw.get("keyboard"), None);
        raw["keyboard"] = json!({ "camera": ["KeyZ"] });
        std::fs::write(&path, raw.to_string()).unwrap();
        let mut mine = KeyMap::default();
        mine.take_over(Function::Camera, 1, KeyCode::KeyJ).unwrap();
        let mut w = WheelState::at_start(path.clone(), mine.clone());
        assert_eq!(
            w.keys, mine,
            "the keys the run is given are the ones played"
        );
        assert_eq!(w.settings.range_deg, 1080.0);
        w.save().unwrap();
        assert_eq!(read(&path)["keyboard"], json!({ "camera": ["KeyZ"] }));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn response_in_controls_file() {
        use crate::controls::shaping::curve::{Control, Response, ResponseSet};
        let path =
            std::env::temp_dir().join(format!("m7-controls-response-{}.json", std::process::id()));
        // An old file loads with the defaults and keeps its other keys.
        let old = r#"{"version": 1, "settings": {"wheel_range_deg": 1080.0}, "devices": {}, "other_tool": [1, 2]}"#;
        std::fs::write(&path, old).unwrap();
        let mut w = WheelState::load(path.clone());
        assert_eq!(w.response, ResponseSet::default());
        assert_eq!(w.settings.range_deg, 1080.0);
        // Edit, save, reload.
        let mut r = Response::LINEAR;
        r.get_mut(Control::Brake).curve = 0.25;
        w.response.set("Some Wheel", r);
        w.save().unwrap();
        let raw: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["other_tool"], json!([1, 2]));
        let l = WheelState::load(path.clone());
        assert_eq!(l.response, w.response);
        assert_eq!(l.settings, w.settings);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn bound_wheel_response_defaults_linear_and_applies() {
        use crate::controls::shaping::curve::{Control, Curve};
        let mut w = WheelState {
            path: std::env::temp_dir().join("m7-unused.json"),
            ..Default::default()
        };
        let e = dev(&mut w, 11, "Wheel W");
        let ax = |a| Source::Axis(a);
        w.bind(
            e,
            Func::Steer,
            Binding::new(ax(GamepadAxis::LeftStickX), 0.0, 1.0, Func::Steer),
            0.0,
        );
        let mut thr = Binding::new(ax(GamepadAxis::LeftZ), 1.0, -1.0, Func::Throttle);
        thr.deadzone = 0.0;
        w.bind(e, Func::Throttle, thr, 0.0);
        assert_eq!(w.response_target().as_deref(), Some("Wheel W"));
        assert_eq!(
            w.response.device("Wheel W").get(Control::Steer),
            Curve::LINEAR
        );
        w.raw(e, ax(GamepadAxis::LeftStickX), -0.34, 0.0);
        w.raw(e, ax(GamepadAxis::LeftZ), 0.0, 0.0);
        let i = w.poll();
        assert!((i.steer.unwrap() + 0.5).abs() < 1e-6, "linear by default");
        assert!((i.throttle.unwrap() - 0.5).abs() < 1e-6);
        // Edited: progressive steering mirrored, throttle capped.
        let mut r = w.response.device("Wheel W");
        r.get_mut(Control::Steer).curve = 0.5;
        r.get_mut(Control::Throttle).max = 0.6;
        w.response.set("Wheel W", r);
        let i = w.poll();
        assert!((i.steer.unwrap() + 0.2403).abs() < 1e-3);
        assert!((i.throttle.unwrap() - 0.3).abs() < 1e-6);
        let (n, x) = w.live_wheel[Control::Steer.idx()].clone().unwrap();
        assert!(
            n == "Wheel W" && (x + 0.5).abs() < 1e-6,
            "travel before the curve"
        );
        // Unplugged: nothing to edit.
        w.disconnect(e);
        assert_eq!(w.response_target(), None);
    }

    #[test]
    fn pad_role_prefers_real_pad_and_recent_use() {
        let mut w = WheelState::default();
        // A wheel without built-in bindings: on Linux and macOS a G29 gets its own
        // (`default_profile`), so it would be bound and never offered the pad role.
        let g = dev(&mut w, 1, "Some Racing Wheel");
        let x = dev(&mut w, 2, "Xbox Series Controller");
        let y = dev(&mut w, 3, "Other Pad");
        assert_eq!(
            w.pick_pad([g, x].into_iter()),
            Some(x),
            "unbound wheel never steals the pad role"
        );
        assert_eq!(
            w.pick_pad([g].into_iter()),
            Some(g),
            "but works as a pad when alone"
        );
        // What the Controller tab lists: the built-in map for the gamepads, the rows to
        // bind (and so the wizard) for a new wheel, also while it is alone.
        assert!(w.shows_the_pad_map("Xbox Series Controller") && w.shows_the_pad_map("Other Pad"));
        assert!(!w.shows_the_pad_map("Some Racing Wheel"), "a new wheel keeps its bind rows");
        w.raw(y, Source::Button(GamepadButton::South), 1.0, 5.0);
        assert_eq!(
            w.pick_pad([g, x, y].into_iter()),
            Some(y),
            "most recently used pad"
        );
        w.bind(
            y,
            Func::Steer,
            Binding::new(Source::Axis(GamepadAxis::LeftStickX), 0.0, 1.0, Func::Steer),
            6.0,
        );
        assert_eq!(
            w.pick_pad([g, x, y].into_iter()),
            Some(x),
            "bound devices are not pads"
        );
        assert!(!w.shows_the_pad_map("Other Pad"), "nor shown as one");
    }

    /// A G29 with its rim and pedals bound, on `w`.
    fn g29(w: &mut WheelState) -> Entity {
        let e = Entity::from_raw_u32(29).unwrap();
        w.connect(e, "A G29", Some(0x046d), Some(0xc24f));
        rim_and_brake(w, e);
        e
    }

    fn rim_and_brake(w: &mut WheelState, e: Entity) {
        let rim = Source::Axis(GamepadAxis::LeftStickX);
        let brake = Source::Axis(GamepadAxis::RightZ);
        for (f, s) in [(Func::Steer, rim), (Func::Brake, brake)] {
            w.bind(e, f, Binding::new(s, 0.0, 1.0, f), 0.0);
            w.raw(e, s, 0.5, 0.0);
        }
    }

    fn unsaved() -> WheelState {
        WheelState {
            path: std::env::temp_dir().join("m7-unused.json"),
            ..Default::default()
        }
    }

    /// A G29 plugged into a Mac for the first time drives with nothing bound by hand, and gets the
    /// force; a player's own bindings go before it, and the wheel's other mode is not guessed.
    #[test]
    fn a_g29_drives_on_a_mac_with_nothing_bound() {
        let name = "G29 Driving Force Racing Wheel";
        let e = Entity::from_raw_u32(80).unwrap();
        let mut w = unsaved();
        w.profiles.insert(name.into(), g29_on_macos());
        w.connect(e, name, Some(0x046d), Some(0xc24f));
        let at_rest = w.poll();
        assert_eq!((at_rest.throttle, at_rest.brake), (Some(0.0), Some(0.0)), "nothing reported");
        let axes = |w: &mut WheelState, to: [f32; 4]| {
            use GamepadAxis::{LeftStickX, LeftStickY, RightStickX, RightStickY};
            for (a, v) in [LeftStickX, RightStickX, RightStickY, LeftStickY].into_iter().zip(to) {
                w.raw(e, Source::Axis(a), v, 0.0);
            }
        };
        axes(&mut w, [0.0, 1.0, -1.0, -1.0]);
        let i = w.poll();
        assert_eq!((i.steer, i.throttle, i.brake, i.clutch), (Some(0.0), Some(0.0), Some(0.0), Some(0.0)));
        axes(&mut w, [1.0, -1.0, 1.0, 1.0]);
        let i = w.poll();
        assert_eq!((i.steer, i.throttle, i.brake, i.clutch), (Some(1.0), Some(1.0), Some(1.0), Some(1.0)));
        for (b, f) in [
            (GamepadButton::North, Func::ShiftUp),
            (GamepadButton::Other(589830), Func::ShiftDown),
            (GamepadButton::East, Func::Handbrake),
            (GamepadButton::West, Func::Camera),
            (GamepadButton::LeftTrigger2, Func::Reset),
        ] {
            w.raw(e, Source::Button(b), 1.0, 0.0);
            assert!(w.poll().pressed[f.idx()], "{f:?}");
        }
        // One control, one function, but for those that never act at the same time.
        let on = |f: Func| g29_on_macos().binds[f.idx()].map(|b| b.source);
        for (i, a) in Func::ALL.into_iter().enumerate() {
            for b in Func::ALL.into_iter().skip(i + 1) {
                assert!(on(a).is_none() || on(a) != on(b), "{a:?} and {b:?}");
            }
            for g in [GamepadButton::South, GamepadButton::Other(589827)] {
                assert_ne!(on(a), Some(Source::Button(g)), "the globe's");
            }
        }
        assert!(w.steers_with("046d:c24f"));

        let built_in = |key| default_profile(name, key);
        if cfg!(target_os = "macos") {
            assert_eq!(built_in(Some("046d:c24f")), Some(g29_on_macos()));
            assert!(built_in(Some("046d:c294")).is_none() && built_in(None).is_none());
        }
        let mut own = Profile::default();
        let x = Source::Axis(GamepadAxis::RightZ);
        own.binds[Func::Steer.idx()] = Some(Binding::new(x, 0.0, 1.0, Func::Steer));
        let mut w = unsaved();
        w.profiles.insert(name.into(), own);
        w.connect(e, name, Some(0x046d), Some(0xc24f));
        let p = w.profile(name).unwrap();
        assert_eq!(p.get(Func::Steer).map(|b| b.source), Some(x));
        assert!(p.get(Func::Throttle).is_none());
    }

    /// The force goes to the wheel that steers, and to no other wheel beside it.
    #[test]
    fn the_force_is_for_the_wheel_that_steers() {
        let steers = |name: &str, ids: Option<(u16, u16)>, bound: bool| {
            let mut w = unsaved();
            let e = Entity::from_raw_u32(77).unwrap();
            w.connect(e, name, ids.map(|i| i.0), ids.map(|i| i.1));
            if bound {
                let x = Source::Axis(GamepadAxis::LeftStickX);
                w.bind(e, Func::Steer, Binding::new(x, 0.0, 1.0, Func::Steer), 0.0);
            }
            w.steers_with("046d:c24f")
        };
        let g29 = Some((0x046d, 0xc24f));
        assert!(steers("G29 Driving Force Racing Wheel", g29, true));
        assert!(steers("G29 Driving Force Racing Wheel", None, true));
        assert!(steers("Steam Virtual Gamepad", Some((0x28de, 0x11ff)), true));
        assert!(!steers("Another Racing Wheel", Some((0x0eb7, 0x0001)), true));
        assert_eq!(
            steers("G29 Driving Force Racing Wheel", g29, false),
            default_profile("G29 Driving Force Racing Wheel", Some("046d:c24f")).is_some(),
            "not bound by hand: only where the game binds it itself"
        );
        // Both plugged in, and the car steered with the other: a pad, or a wheel by any name.
        let x = Source::Axis(GamepadAxis::LeftStickX);
        for (name, product) in [("Some Pad", Some(1)), ("Another Racing Wheel", Some(1)), ("A Rim", None)] {
            for g29_first in [true, false] {
                let mut w = unsaved();
                let (other, wheel) = (Entity::from_raw_u32(78).unwrap(), Entity::from_raw_u32(79).unwrap());
                let plug = |w: &mut WheelState, g29: bool| {
                    if g29 {
                        // (Built in, on every system.)
                        w.profiles.insert("A G29".into(), g29_on_macos());
                        w.connect(wheel, "A G29", Some(0x046d), Some(0xc24f));
                    } else {
                        w.profiles.entry(name.into()).or_default().set(Func::Steer, Binding::new(x, 0.0, 1.0, Func::Steer));
                        w.connect(other, name, product.map(|_| 0x0eb7), product);
                    }
                };
                plug(&mut w, g29_first);
                plug(&mut w, !g29_first);
                assert_eq!(w.no_force_because("046d:c24f"), Some("no force: another device steers"), "{name}");
                assert_eq!(w.bound(Func::Throttle).map(|b| b.0.name.as_str()), Some("A G29"));
            }
        }
    }

    /// The G29 drives on its own defaults and any other wheel on the general ones, also after it.
    /// The rotations, the gamma and the curves are not written as the player's; the force is, as
    /// every wheel's, once anything is saved.
    #[test]
    fn a_g29_has_defaults_of_its_own() {
        let mut w = unsaved();
        let e = g29(&mut w);
        let i = w.poll();
        assert_eq!(i.steer, Some(0.5), "straight, over the whole of its travel");
        // Half the pedal: 0.5^0.65 = 0.637, and the curve makes that 0.41.
        assert!((i.brake.unwrap() - 0.410).abs() < 0.002, "{:?}", i.brake);
        assert_eq!((w.settings.range_deg, w.settings.lock_deg), (900.0, 900.0));
        let force = *w.force_of("046d:c24f");
        assert!(force.enabled && !force.invert, "on from the first start");
        assert_eq!((force.strength, force.limit), (0.46, 0.86));
        assert_eq!((force.damping, force.min_force), (0.0252, 0.07));
        assert_eq!((force.centring, force.slide_rumble), (0.084, 0.12));
        assert!(force.centring_on && force.rumble_on);
        let saved = w.to_json();
        assert_eq!(saved["settings"], json!({}));
        assert_eq!(saved["response"]["devices"], json!({}));

        // (The same name under the id a G29 shares with other wheels: `defaults_of`.)
        for (n, name, product) in [(30, "Another wheel", 1), (31, "A G29", 0xc294)] {
            w.disconnect(e);
            let other = Entity::from_raw_u32(n).unwrap();
            w.connect(other, name, Some(0x046d), Some(product));
            rim_and_brake(&mut w, other);
            let i = w.poll();
            assert_eq!(w.settings, WheelSettings::default(), "{name}");
            assert!((i.steer.unwrap() - 0.5 * 900.0 / 612.0).abs() < 1e-6);
            assert_eq!(i.brake, Some(0.5), "{name}");
            w.disconnect(other);
        }
        assert_eq!(*w.force_of("046d:c294"), Default::default());
    }

    /// The brake's gamma and its curve are of one device: the pedals', whatever steers.
    #[test]
    fn pedals_of_another_maker_keep_their_own_brake() {
        let rim = Source::Axis(GamepadAxis::LeftStickX);
        let brake = Source::Axis(GamepadAxis::RightZ);
        for (steers, brakes, asks) in [(0xc24f, 1, 0.5), (1, 0xc24f, 0.410)] {
            let mut w = unsaved();
            let devices = [
                (40, steers, Func::Steer, rim),
                (41, brakes, Func::Brake, brake),
            ];
            for (n, product, f, s) in devices {
                let e = Entity::from_raw_u32(n).unwrap();
                w.connect(e, &format!("Device {n}"), Some(0x046d), Some(product));
                w.bind(e, f, Binding::new(s, 0.0, 1.0, f), 0.0);
                w.raw(e, s, 0.5, 0.0);
            }
            let i = w.poll();
            assert!((i.brake.unwrap() - asks).abs() < 0.002, "{:?}", i.brake);
            let lock = if steers == 1 { 612.0 } else { 900.0 };
            assert_eq!(w.settings.lock_deg, lock);
        }
    }

    /// Another maker's pedals beside a G29 whose own are built in: bound by the player, they are
    /// the ones, also after a restart and once the G29's bindings are in the file.
    #[test]
    fn what_the_player_binds_goes_before_what_is_built_in() {
        let brake = Source::Axis(GamepadAxis::RightZ);
        let plug = |w: &mut WheelState| {
            if !w.profiles.contains_key("A G29") {
                w.profiles.insert("A G29".into(), g29_on_macos());
            }
            w.connect(Entity::from_raw_u32(50).unwrap(), "A G29", Some(0x046d), Some(0xc24f));
            w.connect(Entity::from_raw_u32(51).unwrap(), "Pedals", Some(1), Some(1));
        };
        let mut w = unsaved();
        plug(&mut w);
        let [g29, pedals] = [50, 51].map(|n| Entity::from_raw_u32(n).unwrap());
        let restarted = |w: &WheelState| {
            let mut again = unsaved();
            again.apply_json(&w.to_json());
            plug(&mut again);
            again
        };
        let start = Source::Button(GamepadButton::Start);
        w.bind(g29, Func::StartRun, Binding::new(start, 0.0, 1.0, Func::StartRun), 0.0);
        // (The pedals bound at once, or only after the G29's bindings were saved and read.)
        for mut w in [restarted(&w), w] {
            w.bind(pedals, Func::Brake, Binding::new(brake, 0.0, 1.0, Func::Brake), 0.0);
            for mut w in [restarted(&w), w] {
                let on = |w: &WheelState, f| w.bound(f).map(|b| b.0.name.clone());
                assert_eq!(on(&w, Func::Brake).as_deref(), Some("Pedals"));
                for f in [Func::Steer, Func::Throttle, Func::StartRun] {
                    assert_eq!(on(&w, f).as_deref(), Some("A G29"), "{f:?}");
                }
                w.disconnect(pedals);
                assert_eq!(on(&w, Func::Brake).as_deref(), Some("A G29"), "its own again");
            }
        }
    }

    /// What a player has saved or changed goes before the G29's defaults.
    #[test]
    fn saved_settings_go_before_a_wheels_defaults() {
        let mut w = unsaved();
        w.apply_json(&json!({
            "settings": { "wheel_range_deg": 900.0, "full_lock_rotation_deg": 612.0,
                "brake_gamma": 1.0, "flick_steering": true },
            "ffb": { "046d:c24f": { "car_strength": 0.2, "damping_abs": 0.01 } },
            // (As every version before the G29's defaults wrote it: a wheel's curves are in the
            // file only once they were moved.)
            "response": { "devices": {} },
        }));
        g29(&mut w);
        let i = w.poll();
        assert_eq!(w.settings, WheelSettings::default());
        // (No curve of the G29's beside the player's gamma.)
        assert_eq!(i.brake, Some(0.5));
        assert_eq!(w.force_of("046d:c24f").damping, 0.01);
        assert_eq!(w.to_json()["settings"]["full_lock_rotation_deg"], 612.0);

        let mut w = unsaved();
        let e = g29(&mut w);
        w.poll();
        w.set_own_settings(WheelSettings {
            lock_deg: 540.0,
            ..w.settings
        });
        let brake = w.poll().brake;
        assert!((brake.unwrap() - 0.410).abs() < 0.002, "{brake:?}");
        // (Back under its other id, then its own.)
        for product in [0xc294, 0xc24f] {
            w.connect(e, "A G29", Some(0x046d), Some(product));
            assert_eq!(w.poll().brake, brake);
        }
        assert_eq!(w.settings.lock_deg, 540.0);
        let v = w.to_json();
        assert_eq!(v["settings"]["full_lock_rotation_deg"], 540.0);
        let mut again = unsaved();
        again.apply_json(&v);
        g29(&mut again);
        assert_eq!(again.poll().brake, brake, "the G29's curves stay");
        assert_eq!(again.settings, w.settings);
    }

    /// A lock set before the brake is bound, or on another wheel, comes with the general gamma: the
    /// G29's curves do not join it, neither in this run nor from the file.
    #[test]
    fn a_g29s_curves_never_stand_beside_another_gamma() {
        let own = WheelSettings {
            lock_deg: 540.0,
            ..Default::default()
        };
        for connected_first in [true, false] {
            let mut w = unsaved();
            if connected_first {
                let e = Entity::from_raw_u32(29).unwrap();
                w.connect(e, "A G29", Some(0x046d), Some(0xc24f));
                // (Not bound yet, on any system.)
                w.profiles.insert("A G29".into(), Profile::default());
            }
            w.poll();
            w.set_own_settings(own);
            g29(&mut w);
            assert_eq!(w.poll().brake, Some(0.5));
            let mut again = unsaved();
            again.apply_json(&w.to_json());
            g29(&mut again);
            assert_eq!(again.poll().brake, Some(0.5));
            assert_eq!(again.settings, own);
        }
        // Bound, and only the lock changed from what it has: its gamma stays, with its curves.
        let mut w = unsaved();
        g29(&mut w);
        w.poll();
        let lock = WheelSettings { lock_deg: 540.0, ..w.settings };
        w.set_own_settings(lock);
        assert!((w.poll().brake.unwrap() - 0.410).abs() < 0.002);
    }

    /// The G29's defaults steer and damp as the figures the owner had saved: 1080 deg for both
    /// rotations and 0.021.
    #[test]
    fn the_g29s_defaults_are_the_saved_feel() {
        let d = defaults_of("046d:c24f").unwrap();
        let raced = WheelSettings {
            range_deg: 1080.0,
            lock_deg: 1080.0,
            ..d.settings
        };
        for x in [-1.0, -0.3, 0.0, 0.125, 0.8] {
            assert_eq!(wheel_to_steer(x, &d.settings), wheel_to_steer(x, &raced));
        }
        // (The damping's force at a steering speed is damping x speed x half the lock.)
        let force = |damping: f32, s: &WheelSettings| damping * s.lock_deg / 2.0;
        assert!((force(d.force.damping, &d.settings) / force(0.021, &raced) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn wheel_angle_to_steer() {
        let s = WheelSettings::default();
        // 900° wheel, 612° lock to lock: full lock at 306° = 0.68 of the axis.
        assert_eq!(wheel_to_steer(0.0, &s), 0.0);
        assert!((wheel_to_steer(0.34, &s) - 0.5).abs() < 1e-6);
        assert_eq!(wheel_to_steer(0.68, &s), 1.0);
        assert_eq!(wheel_to_steer(-1.0, &s), -1.0);
        // 1:1 in angle: 90° of wheel = 90/306 of lock.
        assert!((wheel_to_steer(90.0 / 450.0, &s) - 90.0 / 306.0).abs() < 1e-6);
    }

    /// A bound wheel's D-pad has the rows of the gamepad's maps; a direction the player has bound
    /// gives its binding alone, and only where that acts.
    #[test]
    fn a_wheels_d_pad_is_a_gamepads() {
        use crate::gamepad::{MAP_PAD, PAD_GLOBE, PAD_MAP};
        let mut w = WheelState::default();
        let e = dev(&mut w, 9, "W");
        let hat = |w: &mut WheelState, b, v| w.raw(e, Source::Button(b), v, 0.0);
        let driving = |f: Function| f.def().when.driving;
        hat(&mut w, GamepadButton::DPadUp, 1.0);
        assert_eq!(w.poll().dpad.given(&PAD_MAP, driving).count(), 0, "not bound: a gamepad's part");
        hat(&mut w, GamepadButton::DPadUp, 0.0);
        let steer = Source::Axis(GamepadAxis::LeftStickX);
        w.bind(e, Func::Steer, Binding::new(steer, 0.0, 1.0, Func::Steer), 0.0);
        let rows = [
            (GamepadButton::DPadDown, Function::StartRun, Function::MapLast, Function::GlobePanSouth),
            (GamepadButton::DPadUp, Function::RestartRun, Function::MapFirst, Function::GlobePanNorth),
            (GamepadButton::DPadLeft, Function::CarControl, Function::MapPrevLine, Function::GlobePanWest),
            (GamepadButton::DPadRight, Function::Minimap, Function::MapNextLine, Function::GlobePanEast),
        ];
        let all = |d: Dpad, map: &[(PadIn, Function)]| d.given(map, driving).collect::<Vec<_>>();
        for (b, drive, map, globe) in rows {
            hat(&mut w, b, 1.0);
            let d = w.poll().dpad;
            assert_eq!(all(d, &PAD_MAP), [(drive, true)]);
            assert_eq!(all(d, &MAP_PAD), [(map, true)]);
            assert_eq!(all(d, &PAD_GLOBE), [(globe, true)]);
            assert_eq!(all(w.poll().dpad, &PAD_MAP), [(drive, false)], "held: one press");
            hat(&mut w, b, 0.0);
            assert_eq!(all(w.poll().dpad, &PAD_MAP), []);
        }
        // Bound to the camera: that alone while driving, the earth still on the globe.
        let up = Source::Button(GamepadButton::DPadUp);
        w.start_capture(Func::Camera, 0.0);
        hat(&mut w, GamepadButton::DPadUp, 1.0);
        assert!(w.capture.is_none() && w.profile("W").unwrap().get(Func::Camera).unwrap().source == up);
        let i = w.poll();
        assert_eq!(all(i.dpad, &PAD_MAP), []);
        let on_globe = |f: Function| PAD_GLOBE.iter().any(|r| r.1 == f);
        assert!(i.dpad.given(&PAD_GLOBE, on_globe).any(|g| g.0 == Function::GlobePanNorth));
        // Bound to what does not act while driving: the press that binds it restarts nothing, the
        // next one does.
        hat(&mut w, GamepadButton::DPadUp, 0.0);
        w.poll();
        w.unbind(e, Func::Camera, 0.0);
        w.start_capture(Func::GlobeIn, 0.0);
        hat(&mut w, GamepadButton::DPadUp, 1.0);
        let restart = |now| [(Function::RestartRun, now)];
        assert!(w.capture.is_none());
        assert_eq!(all(w.poll().dpad, &PAD_MAP), restart(false));
        hat(&mut w, GamepadButton::DPadUp, 0.0);
        w.poll();
        hat(&mut w, GamepadButton::DPadUp, 1.0);
        assert_eq!(all(w.poll().dpad, &PAD_MAP), restart(true));
        // Another wheel's directions are its own, and one held as it is unplugged is let go.
        w.disconnect(e);
        assert_eq!(all(w.poll().dpad, &PAD_MAP), []);
        w.connect(e, "W", None, None);
        assert_eq!(all(w.poll().dpad, &PAD_MAP), []);
        let other = dev(&mut w, 10, "Another");
        let on = |b| Binding::new(Source::Button(b), 0.0, 1.0, Func::Handbrake);
        w.bind(other, Func::Handbrake, on(GamepadButton::DPadUp), 0.0);
        hat(&mut w, GamepadButton::DPadUp, 1.0);
        assert_eq!(all(w.poll().dpad, &PAD_MAP), restart(true));
    }

    #[test]
    fn poll_maps_bound_functions_and_edges() {
        let mut w = WheelState {
            path: std::env::temp_dir().join("m7-unused.json"),
            ..Default::default()
        };
        w.settings.brake_gamma = 2.0;
        w.own_settings = true;
        let e = dev(&mut w, 9, "W");
        let ax = |a| Source::Axis(a);
        w.bind(
            e,
            Func::Steer,
            Binding::new(ax(GamepadAxis::LeftStickX), 0.0, 1.0, Func::Steer),
            0.0,
        );
        let mut brk = Binding::new(ax(GamepadAxis::RightZ), 1.0, -1.0, Func::Brake);
        brk.deadzone = 0.0;
        w.bind(e, Func::Brake, brk, 0.0);
        w.bind(
            e,
            Func::ShiftUp,
            Binding::new(
                Source::Button(GamepadButton::Other(65828)),
                0.0,
                1.0,
                Func::ShiftUp,
            ),
            0.0,
        );
        w.raw(e, ax(GamepadAxis::LeftStickX), 0.34, 0.0);
        w.raw(e, ax(GamepadAxis::RightZ), 0.0, 0.0);
        w.raw(e, Source::Button(GamepadButton::Other(65828)), 1.0, 0.0);
        let i = w.poll();
        assert!((i.steer.unwrap() - 0.5).abs() < 1e-6);
        assert!(
            (i.brake.unwrap() - 0.25).abs() < 1e-6,
            "half pedal, gamma 2"
        );
        assert_eq!(i.throttle, None);
        assert!(i.pressed[Func::ShiftUp.idx()] && i.held[Func::ShiftUp.idx()]);
        assert_eq!(i.device.as_deref(), Some("W"));
        assert!(!w.poll().pressed[Func::ShiftUp.idx()], "edge only once");
        assert!(w.is_bound(e));
        w.disconnect(e);
        assert!(!w.is_bound(e) && w.poll().steer.is_none());
    }

    #[test]
    fn guessed_profile_learns_pedal_rest() {
        let mut p = default_profile("Logitech G29 Driving Force Racing Wheel", None);
        if !cfg!(target_os = "linux") {
            assert!(p.is_none());
            // Exercise the same logic with the Linux profile built by hand.
            let mut b = Binding {
                auto_rest: true,
                ..Binding::new(Source::Axis(GamepadAxis::LeftZ), 1.0, -1.0, Func::Throttle)
            };
            b.learn_rest(-0.99);
            assert_eq!((b.rest, b.full, b.auto_rest), (-1.0, 1.0, false));
            p = Some(Profile::default());
        }
        let mut w = WheelState::default();
        w.profiles.insert("G".into(), {
            let mut q = p.unwrap();
            q.binds[Func::Clutch.idx()] = Some(Binding {
                auto_rest: true,
                ..Binding::new(
                    Source::Axis(GamepadAxis::LeftStickY),
                    1.0,
                    -1.0,
                    Func::Clutch,
                )
            });
            q
        });
        let e = dev(&mut w, 2, "G");
        // Clutch rests at −1 (Y reversed by gilrs): learnt from the first report.
        w.raw(e, Source::Axis(GamepadAxis::LeftStickY), -1.0, 0.0);
        let c = *w.profile("G").unwrap().get(Func::Clutch).unwrap();
        assert_eq!((c.rest, c.full, c.auto_rest), (-1.0, 1.0, false));
        assert_eq!(w.poll().clutch, Some(0.0));
        w.raw(e, Source::Axis(GamepadAxis::LeftStickY), 1.0, 0.0);
        assert_eq!(w.poll().clutch, Some(1.0));
    }
}
