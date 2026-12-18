//! Keyboard bindings: which physical keys (`KeyCode`, by position) do what, up to two keys
//! per action. Edited in the setup drawer's Keyboard tab and saved in `controls.json`
//! under `"keyboard"` (with the controller bindings, see `wheel`), by key name: Bevy's
//! `KeyCode` names such as `"KeyW"` or `"ArrowUp"`.
//!
//! A binding may also ask for the command modifier held with its key (`Bind::cmd`): Cmd
//! on macOS and iOS, Ctrl on Windows and Linux, and in a browser the one of the platform
//! it runs on. It is saved as `"Mod+KeyR"`, so a `controls.json` means the same on every
//! platform. While the command modifier is held, a plain key that some action also has
//! with the modifier does not fire (Cmd-R is back to the start, not also R's reset).
//!
//! Some keys are fixed and cannot be given to an action: H and F1 (help), every F key
//! (F2 drawer, F3 telemetry, F12 screenshot), Tab (drawer) and Esc (quit; it also cancels
//! a key capture). The telemetry replay keys (Space, arrows, brackets, Home, End) are not
//! remappable either, but an action may share them: while replaying they work the replay
//! and the one-shot actions on them hold still (see `input`).

use bevy::prelude::*;
use serde_json::{Map, Value};

/// Keys per action.
pub const SLOTS: usize = 2;

/// One binding: a key, alone or with the command modifier held (`cmd_keys`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Bind {
    pub key: KeyCode,
    pub cmd: bool,
}

impl Bind {
    /// The key alone.
    pub const fn key(key: KeyCode) -> Bind {
        Bind { key, cmd: false }
    }

    /// The key with the command modifier.
    pub const fn cmd(key: KeyCode) -> Bind {
        Bind { key, cmd: true }
    }
}

impl From<KeyCode> for Bind {
    fn from(key: KeyCode) -> Bind {
        Bind::key(key)
    }
}

/// The platform as far as the command modifier goes: Cmd (the Super key) on Apple
/// systems, Ctrl on Windows and Linux. The copy key and the plain-key rule while it is
/// held (`EDIT_KEYS`) follow the same choice, so the modifier that makes Cmd-R / Ctrl-R
/// is the one that copies. (Ctrl on macOS and the Windows / Super key elsewhere are no
/// modifier for the game: held, a plain key does what it does alone, as before.)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    /// macOS, iOS, and a browser on an Apple system.
    Apple,
    /// Windows, and a browser on Windows.
    Windows,
    /// Linux and the other systems, and any other browser.
    Linux,
}

impl Platform {
    /// The platform the game runs on (in a browser, from its user agent).
    pub fn here() -> Platform {
        #[cfg(target_arch = "wasm32")]
        {
            static HERE: std::sync::OnceLock<Platform> = std::sync::OnceLock::new();
            *HERE.get_or_init(|| {
                let ua = web_sys::window()
                    .and_then(|w| w.navigator().user_agent().ok())
                    .unwrap_or_default();
                if ["Mac", "iPhone", "iPad"].iter().any(|n| ua.contains(n)) {
                    Platform::Apple
                } else if ua.contains("Windows") {
                    Platform::Windows
                } else {
                    Platform::Linux
                }
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if cfg!(any(target_os = "macos", target_os = "ios")) {
                Platform::Apple
            } else if cfg!(windows) {
                Platform::Windows
            } else {
                Platform::Linux
            }
        }
    }

    /// The command modifier's two keys (left and right).
    pub fn cmd_keys(self) -> [KeyCode; 2] {
        match self {
            Platform::Apple => [KeyCode::SuperLeft, KeyCode::SuperRight],
            Platform::Windows | Platform::Linux => [KeyCode::ControlLeft, KeyCode::ControlRight],
        }
    }

    /// The command modifier's name: "Cmd" or "Ctrl".
    pub fn cmd_name(self) -> &'static str {
        match self {
            Platform::Apple => "Cmd",
            Platform::Windows | Platform::Linux => "Ctrl",
        }
    }

    /// The copy key's name as the player reads it: "Cmd+C" or "Ctrl+C".
    pub fn copy_key(self) -> String {
        format!("{}+C", self.cmd_name())
    }

    /// Whether `input` holds the copy key this frame: C pressed now with the command
    /// modifier held and no Alt (Ctrl+Alt is AltGr on Windows and Linux, which types).
    /// (Read by `egui_copy`, which the web build leaves out.)
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn copy_pressed(self, input: &ButtonInput<KeyCode>) -> bool {
        input.just_pressed(KeyCode::KeyC)
            && input.any_pressed(self.cmd_keys())
            && !input.any_pressed([KeyCode::AltLeft, KeyCode::AltRight])
    }
}

/// The keys the system and the game's panels use with the command modifier for editing:
/// select all, copy, cut, paste. With the modifier held they start no one-shot action
/// bound to the key alone (`KeyMap::just_pressed`).
pub const EDIT_KEYS: [KeyCode; 4] = [KeyCode::KeyA, KeyCode::KeyC, KeyCode::KeyX, KeyCode::KeyV];

/// The two keys of the command modifier here (left and right).
pub fn cmd_keys() -> [KeyCode; 2] {
    Platform::here().cmd_keys()
}

/// The command modifier's name here: "Cmd" or "Ctrl".
pub fn cmd_name() -> &'static str {
    Platform::here().cmd_name()
}

/// Whether `k` is one of the command modifier's keys here.
pub fn is_cmd_key(k: KeyCode) -> bool {
    cmd_keys().contains(&k)
}

/// Whether the command modifier is held.
pub fn cmd_held(input: &ButtonInput<KeyCode>) -> bool {
    input.any_pressed(cmd_keys())
}

/// In a browser on an Apple system: a key pressed while Cmd is held is let go when Cmd
/// is. Browsers there often send no key-up for a key released while Cmd is down, so R
/// would stay held after Cmd-R and the next Cmd-R or R would not count as a press. (Runs
/// after Bevy's keyboard input; the native macOS build gets its key-ups from winit.)
#[cfg(target_arch = "wasm32")]
pub fn release_cmd_chords(mut input: ResMut<ButtonInput<KeyCode>>, mut held: Local<Vec<KeyCode>>) {
    if Platform::here() != Platform::Apple {
        return;
    }
    if cmd_held(&input) {
        let new: Vec<KeyCode> = input
            .get_just_pressed()
            .copied()
            .filter(|k| !is_cmd_key(*k))
            .collect();
        held.extend(new);
    } else {
        for k in held.drain(..) {
            input.release(k);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Throttle,
    Brake,
    SteerLeft,
    SteerRight,
    Handbrake,
    ShiftUp,
    ShiftDown,
    Neutral,
    Engine,
    Aids,
    Reset,
    Restart,
    NextScene,
    Camera,
    Flex,
    Body,
    Mute,
    Pause,
    Screenshot,
    /// The car's own control (`input::car_control`): the roof on a car with one that
    /// opens (the city car), else the 4x4 lever (the hatchback 4x4); nothing on the others.
    CarControl,
    /// The next car.
    Car,
    /// The timed run's start: with the car stopped in a start box, "Who's driving?"
    /// (`course_run::StartAsk`).
    StartRun,
    /// The timed run on the circuit or in the yard: back to its start, cones up, clock
    /// cleared (`course_run`).
    RestartRun,
    /// The minimap (`minimap`): near, wide, off.
    Minimap,
}

pub const NACT: usize = 24;

/// How the Keyboard tab groups the actions (as the help screen does).
pub const GROUPS: [(&str, &[Action]); 4] = [
    (
        "Drive",
        &[
            Action::Throttle,
            Action::Brake,
            Action::SteerLeft,
            Action::SteerRight,
            Action::Handbrake,
            Action::ShiftUp,
            Action::ShiftDown,
            Action::Neutral,
            Action::Engine,
            Action::CarControl,
            Action::Aids,
        ],
    ),
    (
        "Car & scene",
        &[
            Action::Car,
            Action::StartRun,
            Action::Reset,
            Action::Restart,
            Action::RestartRun,
            Action::NextScene,
        ],
    ),
    (
        "View",
        &[
            Action::Camera,
            Action::Flex,
            Action::Body,
            Action::Mute,
            Action::Minimap,
        ],
    ),
    ("Pause & tools", &[Action::Pause, Action::Screenshot]),
];

impl Action {
    pub const ALL: [Action; NACT] = [
        Action::Throttle,
        Action::Brake,
        Action::SteerLeft,
        Action::SteerRight,
        Action::Handbrake,
        Action::ShiftUp,
        Action::ShiftDown,
        Action::Neutral,
        Action::Engine,
        Action::Aids,
        Action::Reset,
        Action::Restart,
        Action::NextScene,
        Action::Camera,
        Action::Flex,
        Action::Body,
        Action::Mute,
        Action::Pause,
        Action::Screenshot,
        Action::CarControl,
        Action::Car,
        Action::StartRun,
        Action::RestartRun,
        Action::Minimap,
    ];

    pub fn idx(self) -> usize {
        self as usize
    }

    /// The name in `controls.json`.
    pub fn key(self) -> &'static str {
        match self {
            Action::Throttle => "throttle",
            Action::Brake => "brake",
            Action::SteerLeft => "steer_left",
            Action::SteerRight => "steer_right",
            Action::Handbrake => "handbrake",
            Action::ShiftUp => "shift_up",
            Action::ShiftDown => "shift_down",
            Action::Neutral => "neutral",
            Action::Engine => "engine",
            Action::Aids => "input_aids",
            Action::Reset => "reset",
            Action::Restart => "back_to_start",
            Action::NextScene => "next_scene",
            Action::Camera => "camera",
            Action::Flex => "frame_flex",
            Action::Body => "body",
            Action::Mute => "engine_sound",
            Action::Pause => "pause",
            Action::Screenshot => "screenshot",
            Action::CarControl => "car_control",
            Action::Car => "car",
            Action::StartRun => "start_run",
            Action::RestartRun => "restart_run",
            Action::Minimap => "minimap",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Action::Throttle => "throttle",
            Action::Brake => "brake",
            Action::SteerLeft => "steer left",
            Action::SteerRight => "steer right",
            Action::Handbrake => "handbrake",
            Action::ShiftUp => "shift up",
            Action::ShiftDown => "shift down",
            Action::Neutral => "neutral",
            Action::Engine => "engine 2.0 l / 1.6 l",
            Action::Aids => "input aids on / off",
            Action::Reset => "reset the car",
            Action::Restart => "back to the start",
            Action::NextScene => "next scene",
            Action::Camera => "camera",
            Action::Flex => "frame flex",
            Action::Body => "body view",
            Action::Mute => "engine sound on / off",
            Action::Pause => "pause / replay",
            Action::Screenshot => "screenshot + notes",
            Action::CarControl => "car's own control (roof, 4x4 lever)",
            Action::Car => "next car",
            Action::StartRun => "start the run (stopped in the start box)",
            Action::RestartRun => "restart the run (circuit, yard, coast road)",
            Action::Minimap => "minimap near / wide / off",
        }
    }

    /// Driving controls: they always keep at least one key.
    pub fn driving(self) -> bool {
        matches!(
            self,
            Action::Throttle | Action::Brake | Action::SteerLeft | Action::SteerRight
        )
    }

    /// The default keys.
    pub fn defaults(self) -> [Option<Bind>; SLOTS] {
        use KeyCode as K;
        if self == Action::Restart {
            // Cmd-R (Ctrl-R off Apple systems): R's reset with the modifier. In a browser
            // also Backspace, should the browser keep Cmd-R / Ctrl-R (page reload) for
            // itself; the game asks it not to (the canvas's key events are not passed on).
            let web = cfg!(target_arch = "wasm32").then_some(Bind::key(K::Backspace));
            return [Some(Bind::cmd(K::KeyR)), web];
        }
        if self == Action::RestartRun {
            // Cmd-Y (Ctrl-Y off Apple systems): the start's Y with the modifier, a restart
            // being a start again. (It was Y alone until the start had a key.) In a browser
            // also Enter, should the browser keep Cmd-Y / Ctrl-Y (history, redo) for
            // itself. Design choice, assumed: Enter is free outside the name prompt
            // (which takes every key while open) and a deliberate press, away from the
            // driving keys; Backspace is back to the start's there.
            let web = cfg!(target_arch = "wasm32").then_some(Bind::key(K::Enter));
            return [Some(Bind::cmd(K::KeyY)), web];
        }
        let (a, b) = match self {
            Action::Throttle => (K::ArrowUp, Some(K::KeyW)),
            Action::Brake => (K::ArrowDown, Some(K::KeyS)),
            Action::SteerLeft => (K::ArrowLeft, Some(K::KeyA)),
            Action::SteerRight => (K::ArrowRight, Some(K::KeyD)),
            Action::Handbrake => (K::Space, None),
            Action::ShiftUp => (K::KeyK, Some(K::KeyE)),
            Action::ShiftDown => (K::KeyM, Some(K::KeyQ)),
            Action::Neutral => (K::KeyN, None),
            Action::Engine => (K::KeyL, None),
            Action::Aids => (K::KeyT, None),
            Action::Reset => (K::KeyR, None),
            Action::Restart | Action::RestartRun => unreachable!("above"),
            Action::NextScene => (K::KeyG, None),
            Action::Camera => (K::KeyC, None),
            Action::Flex => (K::KeyF, None),
            Action::Body => (K::KeyB, None),
            Action::Mute => (K::KeyV, None),
            Action::Pause => (K::KeyP, None),
            Action::Screenshot => (K::KeyI, None),
            // X: the 4x4 lever's key before the merge; J the sunroof's, kept as a second.
            Action::CarControl => (K::KeyX, Some(K::KeyJ)),
            // O: the other car.
            Action::Car => (K::KeyO, None),
            // Y: free, by T and U above the driving keys (the run's restart's until the
            // start had a key).
            Action::StartRun => (K::KeyY, None),
            // U: free, beside Y (M, map, is the shift-down key).
            Action::Minimap => (K::KeyU, None),
        };
        [Some(Bind::key(a)), b.map(Bind::key)]
    }

    /// Defaults this action had before (a saved file holding exactly these was saved with
    /// the defaults of its day and gets today's): back to the start was Backspace until
    /// it became Cmd-R / Ctrl-R; the run's restart was Y until the start took it.
    fn old_defaults(self) -> Option<[Option<Bind>; SLOTS]> {
        match self {
            Action::Restart => Some([Some(Bind::key(KeyCode::Backspace)), None]),
            Action::RestartRun => Some([Some(Bind::key(KeyCode::KeyY)), None]),
            _ => None,
        }
    }

    /// The entries this action was saved under before it had its own (`from_json` reads
    /// them when its own is missing): the car's own control was the 4x4 lever and the
    /// sunroof, one action each.
    fn old_keys(self) -> &'static [&'static str] {
        match self {
            Action::CarControl => &["four_wheel_drive", "sunroof"],
            _ => &[],
        }
    }
}

/// Keys that belong to the game and cannot be given to an action: help (H, F1), every
/// F key, the drawer (Tab) and Esc.
pub fn is_fixed(k: KeyCode) -> bool {
    use KeyCode as K;
    matches!(
        k,
        K::KeyH
            | K::Tab
            | K::Escape
            | K::F1
            | K::F2
            | K::F3
            | K::F4
            | K::F5
            | K::F6
            | K::F7
            | K::F8
            | K::F9
            | K::F10
            | K::F11
            | K::F12
            | K::F13
            | K::F14
            | K::F15
            | K::F16
            | K::F17
            | K::F18
            | K::F19
            | K::F20
            | K::F21
            | K::F22
            | K::F23
            | K::F24
            | K::F25
            | K::F26
            | K::F27
            | K::F28
            | K::F29
            | K::F30
            | K::F31
            | K::F32
            | K::F33
            | K::F34
            | K::F35
    )
}

/// The telemetry replay's own keys (fixed, used only while replaying).
pub const REPLAY_KEYS: [KeyCode; 9] = [
    KeyCode::Space,
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
    KeyCode::ArrowUp,
    KeyCode::ArrowDown,
    KeyCode::BracketLeft,
    KeyCode::BracketRight,
    KeyCode::Home,
    KeyCode::End,
];

pub fn is_replay_key(k: KeyCode) -> bool {
    REPLAY_KEYS.contains(&k)
}

/// While paused (replaying), a key of action `a` that is also a replay key works the
/// replay only, except for Pause: it always pauses and resumes (so a Pause bound only to a
/// replay key still gets back to the live car).
pub fn skip_while_paused(paused: bool, a: Action, k: KeyCode) -> bool {
    paused && a != Action::Pause && is_replay_key(k)
}

/// Every key that has a stable name (all but `Unidentified`).
const NAMED: &[KeyCode] = {
    use KeyCode::*;
    &[
        Backquote,
        Backslash,
        BracketLeft,
        BracketRight,
        Comma,
        Digit0,
        Digit1,
        Digit2,
        Digit3,
        Digit4,
        Digit5,
        Digit6,
        Digit7,
        Digit8,
        Digit9,
        Equal,
        IntlBackslash,
        IntlRo,
        IntlYen,
        KeyA,
        KeyB,
        KeyC,
        KeyD,
        KeyE,
        KeyF,
        KeyG,
        KeyH,
        KeyI,
        KeyJ,
        KeyK,
        KeyL,
        KeyM,
        KeyN,
        KeyO,
        KeyP,
        KeyQ,
        KeyR,
        KeyS,
        KeyT,
        KeyU,
        KeyV,
        KeyW,
        KeyX,
        KeyY,
        KeyZ,
        Minus,
        Period,
        Quote,
        Semicolon,
        Slash,
        AltLeft,
        AltRight,
        Backspace,
        CapsLock,
        ContextMenu,
        ControlLeft,
        ControlRight,
        Enter,
        SuperLeft,
        SuperRight,
        ShiftLeft,
        ShiftRight,
        Space,
        Tab,
        Convert,
        KanaMode,
        Lang1,
        Lang2,
        Lang3,
        Lang4,
        Lang5,
        NonConvert,
        Delete,
        End,
        Help,
        Home,
        Insert,
        PageDown,
        PageUp,
        ArrowDown,
        ArrowLeft,
        ArrowRight,
        ArrowUp,
        NumLock,
        Numpad0,
        Numpad1,
        Numpad2,
        Numpad3,
        Numpad4,
        Numpad5,
        Numpad6,
        Numpad7,
        Numpad8,
        Numpad9,
        NumpadAdd,
        NumpadBackspace,
        NumpadClear,
        NumpadClearEntry,
        NumpadComma,
        NumpadDecimal,
        NumpadDivide,
        NumpadEnter,
        NumpadEqual,
        NumpadHash,
        NumpadMemoryAdd,
        NumpadMemoryClear,
        NumpadMemoryRecall,
        NumpadMemoryStore,
        NumpadMemorySubtract,
        NumpadMultiply,
        NumpadParenLeft,
        NumpadParenRight,
        NumpadStar,
        NumpadSubtract,
        Escape,
        Fn,
        FnLock,
        PrintScreen,
        ScrollLock,
        Pause,
        BrowserBack,
        BrowserFavorites,
        BrowserForward,
        BrowserHome,
        BrowserRefresh,
        BrowserSearch,
        BrowserStop,
        Eject,
        LaunchApp1,
        LaunchApp2,
        LaunchMail,
        MediaPlayPause,
        MediaSelect,
        MediaStop,
        MediaTrackNext,
        MediaTrackPrevious,
        Power,
        Sleep,
        AudioVolumeDown,
        AudioVolumeMute,
        AudioVolumeUp,
        WakeUp,
        Meta,
        Hyper,
        Turbo,
        Abort,
        Resume,
        Suspend,
        Again,
        Copy,
        Cut,
        Find,
        Open,
        Paste,
        Props,
        Select,
        Undo,
        Hiragana,
        Katakana,
        F1,
        F2,
        F3,
        F4,
        F5,
        F6,
        F7,
        F8,
        F9,
        F10,
        F11,
        F12,
        F13,
        F14,
        F15,
        F16,
        F17,
        F18,
        F19,
        F20,
        F21,
        F22,
        F23,
        F24,
        F25,
        F26,
        F27,
        F28,
        F29,
        F30,
        F31,
        F32,
        F33,
        F34,
        F35,
    ]
};

/// The stable name of a key (its `KeyCode` name), `None` for an unidentified key.
pub fn key_name(k: KeyCode) -> Option<String> {
    NAMED.contains(&k).then(|| format!("{k:?}"))
}

pub fn parse_key(s: &str) -> Option<KeyCode> {
    NAMED.iter().copied().find(|k| format!("{k:?}") == s)
}

/// The prefix of a binding with the command modifier in `controls.json`.
const MOD: &str = "Mod+";

/// A binding's name in `controls.json`: the key's name, `"Mod+"` before it with the
/// command modifier.
pub fn bind_name(b: Bind) -> Option<String> {
    key_name(b.key).map(|n| if b.cmd { format!("{MOD}{n}") } else { n })
}

pub fn parse_bind(s: &str) -> Option<Bind> {
    match s.strip_prefix(MOD) {
        Some(n) => parse_key(n).filter(|k| !is_cmd_key_any(*k)).map(Bind::cmd),
        None => parse_key(s).map(Bind::key),
    }
}

/// A Ctrl or Cmd (Super) key, on any platform (no binding puts the modifier on one).
fn is_cmd_key_any(k: KeyCode) -> bool {
    use KeyCode as K;
    matches!(
        k,
        K::ControlLeft | K::ControlRight | K::SuperLeft | K::SuperRight
    )
}

/// A binding's keycap label: the key's (`cap_label`), "Cmd+" or "Ctrl+" before it with
/// the command modifier.
pub fn bind_cap(b: Bind) -> String {
    with_cmd(b, cap_label(b.key))
}

/// A binding's name for a sentence: the key's (`text_label`), "Cmd+" or "Ctrl+" before
/// it with the command modifier.
pub fn bind_text(b: Bind) -> String {
    with_cmd(b, text_label(b.key))
}

fn with_cmd(b: Bind, s: String) -> String {
    if b.cmd {
        format!("{}+{s}", cmd_name())
    } else {
        s
    }
}

// Arrow keys as keycap labels: the help card and the drawer draw them as triangles (the
// HUD font has no arrow glyphs).
pub const CAP_UP: &str = "up";
pub const CAP_DOWN: &str = "down";
pub const CAP_LEFT: &str = "left";
pub const CAP_RIGHT: &str = "right";

/// The label on a keycap: the letter for a letter key, arrows as `CAP_*` (drawn as
/// triangles), "Space", "R Shift" and so on.
pub fn cap_label(k: KeyCode) -> String {
    use KeyCode as K;
    let s = match k {
        K::ArrowUp => CAP_UP,
        K::ArrowDown => CAP_DOWN,
        K::ArrowLeft => CAP_LEFT,
        K::ArrowRight => CAP_RIGHT,
        _ => return text_label(k),
    };
    s.to_string()
}

/// A key's name for a sentence ("Up arrow", "R Shift", "W").
pub fn text_label(k: KeyCode) -> String {
    use KeyCode as K;
    let cmd = if cfg!(any(target_os = "macos", target_os = "ios")) {
        "Cmd"
    } else {
        "Super"
    };
    let s: &str = match k {
        K::ArrowUp => "Up arrow",
        K::ArrowDown => "Down arrow",
        K::ArrowLeft => "Left arrow",
        K::ArrowRight => "Right arrow",
        K::ShiftLeft => "L Shift",
        K::ShiftRight => "R Shift",
        K::ControlLeft => "L Ctrl",
        K::ControlRight => "R Ctrl",
        K::AltLeft => "L Alt",
        K::AltRight => "R Alt",
        K::SuperLeft => return format!("L {cmd}"),
        K::SuperRight => return format!("R {cmd}"),
        K::Escape => "Esc",
        K::Backquote => "`",
        K::Backslash => "\\",
        K::IntlBackslash => "Intl \\",
        K::BracketLeft => "[",
        K::BracketRight => "]",
        K::Comma => ",",
        K::Equal => "=",
        K::Minus => "-",
        K::Period => ".",
        K::Quote => "'",
        K::Semicolon => ";",
        K::Slash => "/",
        K::PageUp => "PgUp",
        K::PageDown => "PgDn",
        K::Delete => "Del",
        K::Insert => "Ins",
        K::CapsLock => "Caps",
        K::ContextMenu => "Menu",
        K::NumpadAdd => "Num +",
        K::NumpadSubtract => "Num -",
        K::NumpadMultiply => "Num *",
        K::NumpadDivide => "Num /",
        K::NumpadDecimal => "Num .",
        K::NumpadEnter => "Num Enter",
        K::NumpadEqual => "Num =",
        _ => {
            let n = format!("{k:?}");
            if let Some(c) = n.strip_prefix("Key") {
                return c.to_string();
            }
            if let Some(d) = n.strip_prefix("Digit") {
                return d.to_string();
            }
            if let Some(d) = n.strip_prefix("Numpad").filter(|d| d.len() == 1) {
                return format!("Num {d}");
            }
            if n.starts_with("Unidentified") {
                return "?".into();
            }
            return n;
        }
    };
    s.to_string()
}

/// Why a key cannot be given to an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// H, F1, every F key, Tab, Esc (with the command modifier too).
    Fixed(KeyCode),
    /// A key without a stable name (cannot be saved).
    Unnamed,
    /// The key is the last one of a driving action.
    LastKey(Action),
}

impl Refusal {
    pub fn message(self) -> String {
        match self {
            Refusal::Fixed(k) => format!("{} is fixed (help, drawer, panels, quit)", text_label(k)),
            Refusal::Unnamed => "that key cannot be bound".into(),
            Refusal::LastKey(a) => format!("{} needs at least one key", a.title()),
        }
    }
}

/// What a key press during a capture leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Bound (or it already was).
    Bound,
    /// The key belongs to another action: bind only after a confirming click
    /// (`take_over`), which takes it from that action.
    Conflict(Action),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyMap {
    pub binds: [[Option<Bind>; SLOTS]; NACT],
}

impl Default for KeyMap {
    fn default() -> Self {
        KeyMap {
            binds: Action::ALL.map(|a| a.defaults()),
        }
    }
}

impl KeyMap {
    /// An action's bindings, in slot order.
    pub fn bound(&self, a: Action) -> impl Iterator<Item = Bind> + '_ {
        self.binds[a.idx()].iter().flatten().copied()
    }

    /// An action's keys, in slot order (without their modifier; the tests' shorthand).
    #[cfg(test)]
    pub fn keys(&self, a: Action) -> impl Iterator<Item = KeyCode> + '_ {
        self.bound(a).map(|b| b.key)
    }

    pub fn count(&self, a: Action) -> usize {
        self.bound(a).count()
    }

    /// Whether the modifier state lets binding `b` act: with the command modifier held
    /// for a `cmd` binding; for a plain one, unless the modifier is held and some action
    /// has the same key with it (so Cmd-R does not also fire R).
    fn modifier_fits(&self, input: &ButtonInput<KeyCode>, b: Bind) -> bool {
        let held = self.cmd_down(input);
        if b.cmd {
            held
        } else {
            !(held && self.owner(Bind::cmd(b.key)).is_some())
        }
    }

    /// Whether the command modifier is held as a modifier: a Ctrl or Cmd key that is bound
    /// on its own to an action (a Ctrl handbrake) does not count, so holding it does not
    /// turn R into Ctrl-R.
    fn cmd_down(&self, input: &ButtonInput<KeyCode>) -> bool {
        cmd_keys()
            .into_iter()
            .any(|k| input.pressed(k) && self.owner(k).is_none())
    }

    /// Any of the action's keys held (with its modifier).
    pub fn pressed(&self, input: &ButtonInput<KeyCode>, a: Action) -> bool {
        self.bound(a)
            .any(|b| input.pressed(b.key) && self.modifier_fits(input, b))
    }

    /// Any of the action's keys pressed this frame, with its modifier (`skip`: keys that
    /// do not count now). A plain binding of an editing key (`EDIT_KEYS`) does not fire
    /// with the command modifier held: Cmd-C (Ctrl-C) copies selected text in the game's
    /// panels (`egui_copy`) and must not also switch the camera. (Held actions, `pressed`,
    /// are left alone: A still steers with Cmd held.)
    pub fn just_pressed(
        &self,
        input: &ButtonInput<KeyCode>,
        a: Action,
        skip: impl Fn(KeyCode) -> bool,
    ) -> bool {
        let cmd = self.cmd_down(input);
        self.bound(a).any(|b| {
            input.just_pressed(b.key)
                && !skip(b.key)
                && self.modifier_fits(input, b)
                && !(cmd && !b.cmd && EDIT_KEYS.contains(&b.key))
        })
    }

    /// The action holding binding `b` (and its slot).
    pub fn owner(&self, b: impl Into<Bind>) -> Option<(Action, usize)> {
        let b = b.into();
        Action::ALL.iter().find_map(|&a| {
            self.binds[a.idx()]
                .iter()
                .position(|s| *s == Some(b))
                .map(|i| (a, i))
        })
    }

    /// The keycap labels of an action ("up", "W", "Cmd+R").
    pub fn caps(&self, a: Action) -> Vec<String> {
        self.bound(a).map(bind_cap).collect()
    }

    /// The action's keys for a sentence: "R", "K or E", "Ctrl+R", "unbound".
    pub fn label(&self, a: Action) -> String {
        let v: Vec<String> = self.bound(a).map(bind_text).collect();
        if v.is_empty() {
            "unbound".into()
        } else {
            v.join(" or ")
        }
    }

    /// The first key's label, for a short hint such as "(P)" (`None` if unbound).
    pub fn first(&self, a: Action) -> Option<String> {
        self.bound(a).next().map(bind_text)
    }

    /// " (P)" with the action's first key, empty when it has none (button and HUD hints).
    pub fn hint(&self, a: Action) -> String {
        self.first(a).map(|k| format!(" ({k})")).unwrap_or_default()
    }

    /// Whether the replay should act on `k`: a replay key, not bound to Pause (Pause wins).
    pub fn replay_uses(&self, k: KeyCode) -> bool {
        is_replay_key(k) && !self.bound(Action::Pause).any(|x| x == Bind::key(k))
    }

    /// Move a key in slot 1 to an empty slot 0.
    fn compact(&mut self, a: Action) {
        let b = &mut self.binds[a.idx()];
        if b[0].is_none() {
            b.swap(0, 1);
        }
    }

    /// A key (with or without the command modifier) pressed while capturing `slot` of
    /// `a`. Refuses fixed and unnamed keys and, for a binding another action holds, asks
    /// for a confirmation (`Outcome::Conflict`) unless that is the other action's last
    /// driving key (refused).
    pub fn assign(
        &mut self,
        a: Action,
        slot: usize,
        k: impl Into<Bind>,
    ) -> Result<Outcome, Refusal> {
        let k = k.into();
        if is_fixed(k.key) {
            return Err(Refusal::Fixed(k.key));
        }
        if bind_name(k).is_none() || k.cmd && is_cmd_key_any(k.key) {
            return Err(Refusal::Unnamed);
        }
        match self.owner(k) {
            Some((o, _)) if o == a => Ok(Outcome::Bound),
            Some((o, _)) => {
                if o.driving() && self.count(o) == 1 {
                    Err(Refusal::LastKey(o))
                } else {
                    Ok(Outcome::Conflict(o))
                }
            }
            None => {
                self.binds[a.idx()][slot.min(SLOTS - 1)] = Some(k);
                self.compact(a);
                Ok(Outcome::Bound)
            }
        }
    }

    /// The confirmed takeover: `k` leaves the action that had it and goes to `slot` of
    /// `a`. The same checks as `assign`.
    pub fn take_over(&mut self, a: Action, slot: usize, k: impl Into<Bind>) -> Result<(), Refusal> {
        let k = k.into();
        if is_fixed(k.key) {
            return Err(Refusal::Fixed(k.key));
        }
        if bind_name(k).is_none() || k.cmd && is_cmd_key_any(k.key) {
            return Err(Refusal::Unnamed);
        }
        if let Some((o, i)) = self.owner(k) {
            if o == a {
                return Ok(());
            }
            if o.driving() && self.count(o) == 1 {
                return Err(Refusal::LastKey(o));
            }
            self.binds[o.idx()][i] = None;
            self.compact(o);
        }
        self.binds[a.idx()][slot.min(SLOTS - 1)] = Some(k);
        self.compact(a);
        Ok(())
    }

    /// Clear one slot; a driving action keeps its last key.
    pub fn clear(&mut self, a: Action, slot: usize) -> Result<(), Refusal> {
        let slot = slot.min(SLOTS - 1);
        if self.binds[a.idx()][slot].is_none() {
            return Ok(());
        }
        if a.driving() && self.count(a) == 1 {
            return Err(Refusal::LastKey(a));
        }
        self.binds[a.idx()][slot] = None;
        self.compact(a);
        Ok(())
    }

    pub fn is_default(&self) -> bool {
        *self == KeyMap::default()
    }

    /// `{"throttle": ["ArrowUp", "KeyW"], "back_to_start": ["Mod+KeyR"], ...}`
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        for a in Action::ALL {
            let v: Vec<Value> = self
                .bound(a)
                .filter_map(bind_name)
                .map(Value::String)
                .collect();
            m.insert(a.key().into(), Value::Array(v));
        }
        Value::Object(m)
    }

    /// Per action: its saved keys, or its defaults when the entry is missing, is not a
    /// list of at most two known key names, names a fixed key, leaves a driving action
    /// without a key, or is exactly an earlier default (`old_defaults`: Backspace for back
    /// to the start, Y for the run's restart). A missing entry of an action that had
    /// others before (`old_keys`: the car's own control) takes theirs. A key saved for two
    /// actions stays with the first (in `Action::ALL` order).
    pub fn from_json(v: &Value) -> KeyMap {
        let mut m = KeyMap::default();
        let parse = |a: Action| -> Option<[Option<Bind>; SLOTS]> {
            let old;
            let arr = match v.get(a.key()) {
                Some(x) => x.as_array()?,
                None => {
                    old = carried_over(v, a)?;
                    &old
                }
            };
            if arr.len() > SLOTS {
                return None;
            }
            let mut out = [None; SLOTS];
            for (i, x) in arr.iter().enumerate() {
                let k = parse_bind(x.as_str()?)?;
                if is_fixed(k.key) {
                    return None;
                }
                out[i] = Some(k);
            }
            if a.driving() && out.iter().all(|k| k.is_none()) {
                return None;
            }
            if a.old_defaults() == Some(out) {
                return None;
            }
            Some(out)
        };
        let mut taken: Vec<Bind> = Vec::new();
        for a in Action::ALL {
            let mut b = parse(a).unwrap_or_else(|| a.defaults());
            if b[0] == b[1] {
                b[1] = None;
            }
            for s in b.iter_mut() {
                if s.is_some_and(|k| taken.contains(&k)) {
                    *s = None;
                }
            }
            if a.driving() && b.iter().all(|k| k.is_none()) {
                // Its saved keys went to an earlier action: its free defaults.
                b = a.defaults().map(|k| k.filter(|k| !taken.contains(k)));
            }
            taken.extend(b.iter().flatten());
            m.binds[a.idx()] = b;
            m.compact(a);
        }
        m
    }
}

/// A map saved before action `a` had an entry of its own (`Action::old_keys`): the first
/// key of each old entry, in order, none twice (`None`: no old entry has a key, and `a`
/// gets its defaults).
fn carried_over(v: &Value, a: Action) -> Option<Vec<Value>> {
    let mut out: Vec<Value> = Vec::new();
    for k in a.old_keys() {
        let first = v.get(*k).and_then(|x| x.as_array()).and_then(|x| x.first());
        if let Some(b) = first.filter(|b| !out.contains(b)) {
            out.push(b.clone());
        }
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use KeyCode as K;

    #[test]
    fn defaults_are_the_approved_layout() {
        let m = KeyMap::default();
        // (Back to the start and the run's restart, with their modifier, below.)
        let want: [(Action, &[KeyCode]); NACT - 2] = [
            (Action::Throttle, &[K::ArrowUp, K::KeyW]),
            (Action::Brake, &[K::ArrowDown, K::KeyS]),
            (Action::SteerLeft, &[K::ArrowLeft, K::KeyA]),
            (Action::SteerRight, &[K::ArrowRight, K::KeyD]),
            (Action::Handbrake, &[K::Space]),
            (Action::ShiftUp, &[K::KeyK, K::KeyE]),
            (Action::ShiftDown, &[K::KeyM, K::KeyQ]),
            (Action::Neutral, &[K::KeyN]),
            (Action::Reset, &[K::KeyR]),
            (Action::NextScene, &[K::KeyG]),
            (Action::Camera, &[K::KeyC]),
            (Action::Body, &[K::KeyB]),
            (Action::Flex, &[K::KeyF]),
            (Action::Pause, &[K::KeyP]),
            (Action::Aids, &[K::KeyT]),
            (Action::Engine, &[K::KeyL]),
            (Action::Mute, &[K::KeyV]),
            (Action::Screenshot, &[K::KeyI]),
            (Action::CarControl, &[K::KeyX, K::KeyJ]),
            (Action::Car, &[K::KeyO]),
            (Action::StartRun, &[K::KeyY]),
            (Action::Minimap, &[K::KeyU]),
        ];
        for (a, ks) in want {
            assert_eq!(
                m.bound(a).collect::<Vec<_>>(),
                ks.iter().map(|&k| Bind::key(k)).collect::<Vec<_>>(),
                "{a:?}"
            );
        }
        // Back to the start: Cmd-R (Ctrl-R off Apple systems); in a browser Backspace too.
        let mut restart = vec![Bind::cmd(K::KeyR)];
        if cfg!(target_arch = "wasm32") {
            restart.push(Bind::key(K::Backspace));
        }
        assert_eq!(m.bound(Action::Restart).collect::<Vec<_>>(), restart);
        // The run's restart: Cmd-Y (Ctrl-Y off Apple systems), Y being the start's; in a
        // browser Enter too (the browser may keep Cmd-Y / Ctrl-Y for itself).
        let mut restart_run = vec![Bind::cmd(K::KeyY)];
        if cfg!(target_arch = "wasm32") {
            restart_run.push(Bind::key(K::Enter));
        }
        assert_eq!(
            m.bound(Action::RestartRun).collect::<Vec<_>>(),
            restart_run
        );
        // Every action once, no binding twice, no fixed key.
        let mut all: Vec<Bind> = Action::ALL.iter().flat_map(|&a| m.bound(a)).collect();
        assert!(all.iter().all(|k| !is_fixed(k.key)));
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
        for (i, a) in Action::ALL.iter().enumerate() {
            assert_eq!(a.idx(), i);
        }
        let grouped: usize = GROUPS.iter().map(|g| g.1.len()).sum();
        assert_eq!(grouped, NACT);
    }

    /// A map saved before the two car-specific actions merged: the 4x4 lever's first key
    /// then the sunroof's become the car's own control (one of each, no key twice); the
    /// run's restart saved on its old default Y gets Cmd-Y, leaving Y to the start; a
    /// restart the driver moved keeps its key.
    #[test]
    fn old_saved_keys_carry_over_to_the_merged_control() {
        let m = KeyMap::from_json(
            &json!({"four_wheel_drive": ["KeyZ"], "sunroof": ["KeyJ"], "restart_run": ["KeyY"]}),
        );
        assert_eq!(
            m.bound(Action::CarControl).collect::<Vec<_>>(),
            vec![Bind::key(K::KeyZ), Bind::key(K::KeyJ)]
        );
        assert_eq!(
            m.bound(Action::StartRun).collect::<Vec<_>>(),
            vec![Bind::key(K::KeyY)]
        );
        assert_eq!(
            m.bound(Action::RestartRun).collect::<Vec<_>>(),
            vec![Bind::cmd(K::KeyY)]
        );
        let d = KeyMap::from_json(&json!({"four_wheel_drive": ["KeyX"], "sunroof": ["KeyJ"]}));
        assert_eq!(
            d.bound(Action::CarControl).collect::<Vec<_>>(),
            vec![Bind::key(K::KeyX), Bind::key(K::KeyJ)]
        );
        let s = KeyMap::from_json(&json!({"four_wheel_drive": ["KeyX"], "sunroof": ["KeyX"]}));
        assert_eq!(
            s.bound(Action::CarControl).collect::<Vec<_>>(),
            vec![Bind::key(K::KeyX)]
        );
        let custom = KeyMap::from_json(&json!({"restart_run": ["KeyZ"]}));
        assert_eq!(
            custom.bound(Action::RestartRun).collect::<Vec<_>>(),
            vec![Bind::key(K::KeyZ)]
        );
        // A map saved since: its own entry wins over the old ones.
        let new = KeyMap::from_json(
            &json!({"car_control": ["KeyZ"], "four_wheel_drive": ["KeyX"], "sunroof": ["KeyJ"]}),
        );
        assert_eq!(
            new.bound(Action::CarControl).collect::<Vec<_>>(),
            vec![Bind::key(K::KeyZ)]
        );
        // Saved and loaded again: the same map, under the new names only.
        let v = m.to_json();
        assert!(v.get("four_wheel_drive").is_none() && v.get("sunroof").is_none());
        assert_eq!(KeyMap::from_json(&v), m);
    }

    #[test]
    fn names_and_labels() {
        for &k in NAMED {
            assert_eq!(parse_key(&key_name(k).unwrap()), Some(k));
        }
        assert_eq!(key_name(K::KeyW).as_deref(), Some("KeyW"));
        assert_eq!(parse_key("Bogus"), None);
        assert_eq!(cap_label(K::KeyW), "W");
        assert_eq!(cap_label(K::ArrowUp), CAP_UP);
        assert_eq!(cap_label(K::Space), "Space");
        assert_eq!(cap_label(K::ShiftRight), "R Shift");
        assert_eq!(cap_label(K::Digit7), "7");
        assert_eq!(cap_label(K::Numpad7), "Num 7");
        assert_eq!(cap_label(K::BracketLeft), "[");
        assert_eq!(text_label(K::ArrowUp), "Up arrow");
        let m = KeyMap::default();
        assert_eq!(m.label(Action::ShiftUp), "K or E");
        assert_eq!(m.first(Action::Pause).as_deref(), Some("P"));
        let c = cmd_name();
        assert_eq!(m.first(Action::Restart), Some(format!("{c}+R")));
        assert_eq!(bind_cap(Bind::cmd(K::ArrowUp)), format!("{c}+{CAP_UP}"));
        assert_eq!(bind_name(Bind::cmd(K::KeyR)).as_deref(), Some("Mod+KeyR"));
        assert_eq!(parse_bind("Mod+KeyR"), Some(Bind::cmd(K::KeyR)));
        assert_eq!(parse_bind("KeyR"), Some(Bind::key(K::KeyR)));
        assert_eq!(parse_bind("Mod+ControlLeft"), None);
        assert_eq!(parse_bind("Mod+Bogus"), None);
    }

    /// The command modifier, its name and the copy key on each platform, by argument.
    #[test]
    fn the_modifier_per_platform() {
        use Platform::*;
        assert_eq!(Apple.cmd_keys(), [K::SuperLeft, K::SuperRight]);
        assert_eq!(Windows.cmd_keys(), [K::ControlLeft, K::ControlRight]);
        assert_eq!(Linux.cmd_keys(), [K::ControlLeft, K::ControlRight]);
        assert_eq!(
            [Apple.copy_key(), Windows.copy_key(), Linux.copy_key()],
            ["Cmd+C", "Ctrl+C", "Ctrl+C"]
        );
        let chord = |mods: &[KeyCode]| {
            let mut i = ButtonInput::<KeyCode>::default();
            for &k in mods {
                i.press(k);
            }
            i.clear();
            i.press(K::KeyC);
            i
        };
        for p in [Apple, Windows, Linux] {
            let own = p.cmd_keys();
            let other = if p == Apple {
                K::ControlLeft
            } else {
                K::SuperLeft
            };
            assert!(p.copy_pressed(&chord(&[own[0]])), "{p:?} left");
            assert!(p.copy_pressed(&chord(&[own[1]])), "{p:?} right");
            assert!(!p.copy_pressed(&chord(&[other])), "{p:?}: the other key");
            assert!(!p.copy_pressed(&chord(&[])), "{p:?}: C alone");
            assert!(
                !p.copy_pressed(&chord(&[own[0], K::AltRight])),
                "{p:?}: with Alt (AltGr)"
            );
            // Held, not pressed again: one copy per press.
            let mut held = chord(&[own[0]]);
            held.clear();
            assert!(!p.copy_pressed(&held), "{p:?}: held");
        }
        assert_eq!(cmd_name(), Platform::here().cmd_name());
        assert_eq!(cmd_keys(), Platform::here().cmd_keys());
    }

    /// Cmd-R / Ctrl-R is back to the start and not R's reset; R alone is the reset; the
    /// modifier held with a key no action has with it leaves that key alone.
    #[test]
    fn the_command_modifier() {
        let m = KeyMap::default();
        let cmd = cmd_keys()[1];
        let mut input = ButtonInput::<KeyCode>::default();
        input.press(K::KeyR);
        assert!(m.just_pressed(&input, Action::Reset, |_| false));
        assert!(!m.just_pressed(&input, Action::Restart, |_| false));
        input.release(K::KeyR);
        input.clear();
        input.press(cmd);
        input.clear();
        input.press(K::KeyR);
        assert!(m.just_pressed(&input, Action::Restart, |_| false));
        assert!(!m.just_pressed(&input, Action::Reset, |_| false));
        input.press(K::KeyO);
        assert!(m.just_pressed(&input, Action::Car, |_| false));
        assert!(m.pressed(&input, Action::Restart) && !m.pressed(&input, Action::Reset));
        // Cmd-Y / Ctrl-Y restarts the run, not Y's start.
        input.press(K::KeyY);
        assert!(m.just_pressed(&input, Action::RestartRun, |_| false));
        assert!(!m.just_pressed(&input, Action::StartRun, |_| false));
        // Cmd-C / Ctrl-C copies (`egui_copy`): not the camera, nor Cmd-V the sound nor
        // Cmd-X the car's own control; held A still steers.
        input.press(K::KeyC);
        input.press(K::KeyV);
        input.press(K::KeyX);
        input.press(K::KeyA);
        assert!(!m.just_pressed(&input, Action::Camera, |_| false));
        assert!(!m.just_pressed(&input, Action::Mute, |_| false));
        assert!(!m.just_pressed(&input, Action::CarControl, |_| false));
        assert!(m.pressed(&input, Action::SteerLeft));
        // The car's own control's second key is not an editing key: Cmd-J still works.
        input.press(K::KeyJ);
        assert!(m.just_pressed(&input, Action::CarControl, |_| false));
        let mut plain = ButtonInput::<KeyCode>::default();
        plain.press(K::KeyC);
        assert!(m.just_pressed(&plain, Action::Camera, |_| false), "C alone");
        // The other platform's modifier is a plain key here.
        let other = if Platform::here() == Platform::Apple {
            K::ControlLeft
        } else {
            K::SuperLeft
        };
        let mut input = ButtonInput::<KeyCode>::default();
        input.press(other);
        input.press(K::KeyR);
        assert!(m.just_pressed(&input, Action::Reset, |_| false));
        assert!(!m.just_pressed(&input, Action::Restart, |_| false));
        // A Ctrl / Cmd key bound on its own (a Ctrl handbrake) is not the modifier: held,
        // R is still R.
        let mut h = KeyMap::default();
        h.take_over(Action::Handbrake, 1, cmd).unwrap();
        let mut input = ButtonInput::<KeyCode>::default();
        input.press(cmd);
        input.press(K::KeyR);
        assert!(h.just_pressed(&input, Action::Reset, |_| false));
        assert!(!h.just_pressed(&input, Action::Restart, |_| false));
        assert!(h.pressed(&input, Action::Handbrake));
        // A binding with the modifier is its own: R and Cmd-R do not conflict.
        let mut m = KeyMap::default();
        assert_eq!(m.owner(Bind::cmd(K::KeyR)), Some((Action::Restart, 0)));
        assert_eq!(m.owner(K::KeyR), Some((Action::Reset, 0)));
        assert_eq!(
            m.assign(Action::Camera, 1, Bind::cmd(K::KeyC)),
            Ok(Outcome::Bound)
        );
        assert_eq!(
            m.assign(Action::Camera, 1, Bind::cmd(K::Tab)),
            Err(Refusal::Fixed(K::Tab))
        );
        assert_eq!(
            m.assign(Action::Body, 1, Bind::cmd(K::ControlLeft)),
            Err(Refusal::Unnamed)
        );
    }

    /// A saved file from before: back to the start saved as Backspace (then its default)
    /// gets today's default; any other choice is kept, and a saved Cmd-R loads.
    #[test]
    fn old_backspace_default_moves_to_the_new_one() {
        let m = KeyMap::from_json(&json!({"back_to_start": ["Backspace"], "reset": ["KeyR"]}));
        assert_eq!(m, KeyMap::default());
        let m = KeyMap::from_json(&json!({"back_to_start": ["Backspace", "KeyZ"]}));
        assert_eq!(
            m.bound(Action::Restart).collect::<Vec<_>>(),
            [Bind::key(K::Backspace), Bind::key(K::KeyZ)]
        );
        let m = KeyMap::from_json(&json!({"back_to_start": ["Mod+KeyZ"]}));
        assert_eq!(
            m.bound(Action::Restart).collect::<Vec<_>>(),
            [Bind::cmd(K::KeyZ)]
        );
        assert_eq!(
            KeyMap::from_json(&KeyMap::default().to_json()),
            KeyMap::default()
        );
        assert_eq!(
            KeyMap::default().to_json()["back_to_start"][0],
            json!("Mod+KeyR")
        );
    }

    #[test]
    fn json_round_trip_and_fallbacks() {
        let mut m = KeyMap::default();
        m.take_over(Action::Camera, 1, K::ShiftRight).unwrap();
        m.clear(Action::ShiftDown, 1).unwrap();
        let j = m.to_json();
        assert_eq!(j["throttle"], json!(["ArrowUp", "KeyW"]));
        assert_eq!(j["camera"], json!(["KeyC", "ShiftRight"]));
        assert_eq!(j["shift_down"], json!(["KeyM"]));
        assert_eq!(KeyMap::from_json(&j), m);

        // Missing section or entries: defaults. Bad names, fixed keys, too many keys, a
        // driving action left empty: that action's defaults; the others are kept.
        assert_eq!(KeyMap::from_json(&json!({})), KeyMap::default());
        assert_eq!(KeyMap::from_json(&Value::Null), KeyMap::default());
        let m = KeyMap::from_json(&json!({
            "camera": ["KeyX"],
            "body": ["NoSuchKey"],
            "pause": ["F5"],
            "reset": ["KeyR", "KeyG", "KeyJ"],
            "throttle": [],
            "engine_sound": [],
            "flex": "KeyF",
        }));
        assert_eq!(m.keys(Action::Camera).collect::<Vec<_>>(), [K::KeyX]);
        assert_eq!(m.binds[Action::Body.idx()], Action::Body.defaults());
        assert_eq!(m.binds[Action::Pause.idx()], Action::Pause.defaults());
        assert_eq!(m.binds[Action::Reset.idx()], Action::Reset.defaults());
        assert_eq!(m.binds[Action::Throttle.idx()], Action::Throttle.defaults());
        assert_eq!(m.count(Action::Mute), 0);
        assert_eq!(m.binds[Action::Flex.idx()], Action::Flex.defaults());

        // A key saved twice stays with the first action (in `Action::ALL` order).
        let m = KeyMap::from_json(&json!({
            "throttle": ["ArrowUp"],
            "brake": ["KeyW"],
            "camera": ["KeyW", "KeyC"],
        }));
        assert_eq!(m.keys(Action::Throttle).collect::<Vec<_>>(), [K::ArrowUp]);
        assert_eq!(m.keys(Action::Brake).collect::<Vec<_>>(), [K::KeyW]);
        assert_eq!(m.keys(Action::Camera).collect::<Vec<_>>(), [K::KeyC]);
        // A driving action whose saved key went to an earlier one gets its free defaults.
        let m = KeyMap::from_json(&json!({"brake": ["KeyW"]}));
        assert_eq!(
            m.keys(Action::Throttle).collect::<Vec<_>>(),
            [K::ArrowUp, K::KeyW]
        );
        assert_eq!(
            m.keys(Action::Brake).collect::<Vec<_>>(),
            [K::ArrowDown, K::KeyS]
        );
    }

    #[test]
    fn conflict_takeover() {
        let mut m = KeyMap::default();
        // C is the camera's: ask first, change nothing.
        assert_eq!(
            m.assign(Action::Body, 1, K::KeyC),
            Ok(Outcome::Conflict(Action::Camera))
        );
        assert_eq!(m, KeyMap::default());
        // Confirmed: the camera loses it.
        m.take_over(Action::Body, 1, K::KeyC).unwrap();
        assert_eq!(m.keys(Action::Body).collect::<Vec<_>>(), [K::KeyB, K::KeyC]);
        assert_eq!(m.count(Action::Camera), 0);
        // A free key binds at once; into slot 1 of an empty action it lands in slot 0.
        assert_eq!(m.assign(Action::Camera, 1, K::KeyZ), Ok(Outcome::Bound));
        assert_eq!(m.binds[Action::Camera.idx()], [Some(K::KeyZ.into()), None]);
        // Its own key again: nothing to do.
        assert_eq!(m.assign(Action::Camera, 0, K::KeyZ), Ok(Outcome::Bound));
        // A driving action's second key can be taken; it keeps the other.
        m.take_over(Action::Camera, 1, K::KeyW).unwrap();
        assert_eq!(m.keys(Action::Throttle).collect::<Vec<_>>(), [K::ArrowUp]);
        // ... but not its last one.
        assert_eq!(
            m.assign(Action::Camera, 1, K::ArrowUp),
            Err(Refusal::LastKey(Action::Throttle))
        );
        assert_eq!(
            m.take_over(Action::Camera, 1, K::ArrowUp),
            Err(Refusal::LastKey(Action::Throttle))
        );
        assert_eq!(m.count(Action::Throttle), 1);
    }

    #[test]
    fn fixed_keys_refused() {
        let mut m = KeyMap::default();
        for k in [
            K::KeyH,
            K::F1,
            K::F2,
            K::F3,
            K::F12,
            K::F24,
            K::Tab,
            K::Escape,
        ] {
            assert_eq!(m.assign(Action::Camera, 0, k), Err(Refusal::Fixed(k)));
            assert_eq!(m.take_over(Action::Camera, 0, k), Err(Refusal::Fixed(k)));
        }
        assert_eq!(
            m.assign(
                Action::Camera,
                0,
                K::Unidentified(bevy::input::keyboard::NativeKeyCode::Unidentified)
            ),
            Err(Refusal::Unnamed)
        );
        assert_eq!(m, KeyMap::default());
    }

    #[test]
    fn last_key_protection() {
        let mut m = KeyMap::default();
        for a in [
            Action::Throttle,
            Action::Brake,
            Action::SteerLeft,
            Action::SteerRight,
        ] {
            assert_eq!(m.clear(a, 1), Ok(()));
            assert_eq!(m.clear(a, 0), Err(Refusal::LastKey(a)));
            assert_eq!(m.count(a), 1);
        }
        // Extras may be left without a key; clearing slot 0 moves slot 1 up.
        assert_eq!(m.clear(Action::ShiftUp, 0), Ok(()));
        assert_eq!(m.binds[Action::ShiftUp.idx()], [Some(K::KeyE.into()), None]);
        assert_eq!(m.clear(Action::ShiftUp, 0), Ok(()));
        assert_eq!(m.count(Action::ShiftUp), 0);
        assert_eq!(m.clear(Action::Handbrake, 0), Ok(()));
        assert_eq!(m.label(Action::Handbrake), "unbound");
    }

    #[test]
    fn replay_keys() {
        for k in [K::Space, K::ArrowUp, K::BracketRight, K::Home, K::End] {
            assert!(is_replay_key(k));
        }
        assert!(!is_replay_key(K::KeyW));
        // While paused a one-shot action on a replay key holds still ...
        assert!(skip_while_paused(true, Action::Camera, K::Home));
        assert!(!skip_while_paused(false, Action::Camera, K::Home));
        assert!(!skip_while_paused(true, Action::Camera, K::KeyC));
        let m = KeyMap::default();
        assert!(m.replay_uses(K::Space) && m.replay_uses(K::Home));
        assert_eq!(m.hint(Action::Pause), " (P)");
    }

    #[test]
    fn pause_on_a_replay_key_still_resumes() {
        // Pause bound only to Space: it fires while paused, and the replay leaves Space
        // alone (no play / pause toggle on the same press).
        let mut m = KeyMap::default();
        m.clear(Action::Handbrake, 0).unwrap();
        assert_eq!(m.assign(Action::Pause, 0, K::Space), Ok(Outcome::Bound));
        assert_eq!(m.keys(Action::Pause).collect::<Vec<_>>(), [K::Space]);
        assert!(!skip_while_paused(true, Action::Pause, K::Space));
        assert!(!m.replay_uses(K::Space));
        assert!(m.replay_uses(K::Home));
        let mut input = ButtonInput::<KeyCode>::default();
        input.press(K::Space);
        let paused = true;
        assert!(m.just_pressed(&input, Action::Pause, |k| skip_while_paused(
            paused,
            Action::Pause,
            k
        )));
        assert_eq!(m.hint(Action::Pause), " (Space)");
    }
}
