//! Keyboard bindings: which physical keys (`KeyCode`, by position) give which function
//! (`controls::Function`), one in each layout of the keyboard. Edited in the setup drawer's
//! Keyboard tab and saved in the player's keyboard file (`controls/keyboard.json`,
//! `controls::settings::save_keys`), by key name: Bevy's `KeyCode` names such as `"KeyW"` or
//! `"ArrowUp"`.
//!
//! A binding may also ask for the command modifier held with its key (`Bind::cmd`): Cmd
//! on macOS and iOS, Ctrl on Windows and Linux, and in a browser the one of the platform
//! it runs on. It is saved as `"Mod+KeyR"`, so a keyboard file means the same on every
//! platform. While the command modifier is held, a plain key that some function also has
//! with the modifier does not fire (Cmd-R is back to the start, not also R's reset).
//!
//! The keys played (`KeyMap`) are the two layouts of the keyboard's file
//! (`assets/controls/keyboard.json`, `controls::bindings`) as the player has changed them: a
//! function's two keys are its key in each. The same file says which keys are fixed and cannot
//! be given to a function: H and F1 (help), every F key (F2 drawer, F3 telemetry, F12
//! screenshot), Tab (drawer) and Esc (quit; it also cancels a key capture). The telemetry
//! replay keys (Space, arrows, brackets, Home, End) are not remappable either, but a function
//! may share them: while replaying they work the replay and the one-shot functions on them hold
//! still (see `input`).

use crate::controls::actions::Reading;
use crate::controls::bindings::{self, Bindings, Layout, LAYOUTS};
use crate::controls::function::Kind;
use crate::controls::Function;
use bevy::prelude::*;
use serde_json::Value;

/// Keys per function: one in each layout of the keyboard.
pub const SLOTS: usize = LAYOUTS.len();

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
    /// (Read by `egui_copy`, for the panels, and by the globe, `globe::copy_place`.)
    pub fn copy_pressed(self, input: &ButtonInput<KeyCode>) -> bool {
        input.just_pressed(KeyCode::KeyC)
            && input.any_pressed(self.cmd_keys())
            && !input.any_pressed([KeyCode::AltLeft, KeyCode::AltRight])
    }
}

/// The keys the system and the game's panels use with the command modifier for editing:
/// select all, copy, cut, paste. With the modifier held they start no one-shot function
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

/// Whether the press of a key fixed for `f` is among the panels' own events of the frame, for a
/// card that reads them: they count the repeats of a held key too. (`Bindings::fixed_pressed` is
/// the same of the game's keyboard.)
pub fn fixed_typed(i: &bevy_egui::egui::InputState, f: Function) -> bool {
    let pressed = |b: &Bind| {
        let key = key_name(b.key).and_then(|n| bevy_egui::egui::Key::from_name(&n));
        key.is_some_and(|k| i.key_pressed(k)) && (!b.cmd || i.modifiers.command)
    };
    bindings::keyboard().fixed(f).iter().any(pressed)
}

/// Whether an Alt key is held (Ctrl and Alt together are AltGr on Windows and Linux, which types).
pub fn alt_held(input: &ButtonInput<KeyCode>) -> bool {
    input.any_pressed([KeyCode::AltLeft, KeyCode::AltRight])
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

/// How many functions the keyboard offers for change.
pub const NOFFERED: usize = 24;

/// The functions the keyboard offers for change (`function::KEYBOARD_GROUPS` has them as the
/// Keyboard tab shows them), in the order in which a key saved for two stays with the first.
pub const OFFERED: [Function; NOFFERED] = [
    Function::Throttle,
    Function::Brake,
    Function::SteerLeft,
    Function::SteerRight,
    Function::Handbrake,
    Function::ShiftUp,
    Function::ShiftDown,
    Function::Neutral,
    Function::Engine,
    Function::InputAids,
    Function::Reset,
    Function::BackToStart,
    Function::NextScene,
    Function::Camera,
    Function::Body,
    Function::EngineSound,
    Function::Pause,
    Function::Screenshot,
    Function::CarControl,
    Function::Car,
    Function::StartRun,
    Function::RestartRun,
    Function::Minimap,
    Function::Globe,
];

/// A function's keys on the keyboard.
impl Function {
    /// The default keys: the function's in each layout of the game's keyboard file.
    ///
    /// The file's choices that are not plain from it: back to the start is R's reset with the
    /// command modifier, the run's restart the start's Y with it, a restart being a start
    /// again. In a browser (the file's `web`) they have Backspace and Enter too, should the
    /// browser keep Cmd-R / Ctrl-R (page reload) or Cmd-Y / Ctrl-Y (history, redo) for itself;
    /// the game asks it not to (the canvas's key events are not passed on). Enter is a choice,
    /// assumed: it is free outside the name prompt (which takes every key while open) and a
    /// deliberate press, away from the driving keys. The car's own control has the 4x4 lever's
    /// X and the sunroof's J, the two it was merged from. The start's Y and the minimap's U
    /// were free, above the driving keys (M, for map, shifts down).
    pub fn defaults(self) -> [Option<Bind>; SLOTS] {
        LAYOUTS.map(|name| bindings::keyboard().layout(name)?.key(self))
    }

    /// Defaults this function had before (a saved file holding exactly these was saved with
    /// the defaults of its day and gets today's): back to the start was Backspace until
    /// it became Cmd-R / Ctrl-R; the run's restart was Y until the start took it.
    fn old_defaults(self) -> Option<[Option<Bind>; SLOTS]> {
        match self {
            Function::BackToStart => Some([Some(Bind::key(KeyCode::Backspace)), None]),
            Function::RestartRun => Some([Some(Bind::key(KeyCode::KeyY)), None]),
            _ => None,
        }
    }

    /// The entries this function was saved under before it had its own (`from_json` reads
    /// them when its own is missing): the car's own control was the 4x4 lever and the
    /// sunroof, one entry each.
    fn old_keys(self) -> &'static [&'static str] {
        match self {
            Function::CarControl => &["four_wheel_drive", "sunroof"],
            _ => &[],
        }
    }
}

/// Keys that belong to the game and cannot be given to a function: help (H, F1), every
/// F key, the drawer (Tab) and Esc (the file's `reserved` keys, and those `fixed` for a
/// function that acts always).
pub fn is_fixed(k: KeyCode) -> bool {
    bindings::keyboard().keeps(k)
}

/// The telemetry replay's own keys (fixed, used only while replaying).
pub fn is_replay_key(k: KeyCode) -> bool {
    bindings::keyboard().works_the_replay(k)
}

/// While paused (replaying), a key of function `a` that is also a replay key works the
/// replay only, except for Pause: it always pauses and resumes (so a Pause bound only to a
/// replay key still gets back to the live car).
pub fn skip_while_paused(paused: bool, a: Function, k: KeyCode) -> bool {
    paused && a != Function::Pause && is_replay_key(k)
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

/// The prefix of a binding with the command modifier in a file.
const MOD: &str = "Mod+";

/// A binding's name in a file: the key's name, `"Mod+"` before it with the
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

/// The keycap labels of the keys fixed for `f` ("H", "F1").
pub fn fixed_caps(f: Function) -> Vec<String> {
    let keys = bindings::keyboard().fixed(f).iter();
    keys.copied().map(bind_cap).collect()
}

/// The keys fixed for `f`, for a sentence: "H or F1".
pub fn fixed_label(f: Function) -> String {
    let keys = bindings::keyboard().fixed(f).iter();
    keys.copied()
        .map(bind_text)
        .collect::<Vec<_>>()
        .join(" or ")
}

/// The first key fixed for `f`, for a hint: "Enter" (empty: none is).
pub fn fixed_first(f: Function) -> String {
    let first = bindings::keyboard().fixed(f).first();
    first.copied().map(bind_text).unwrap_or_default()
}

/// Why a key cannot be given to a function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// H, F1, every F key, Tab, Esc (with the command modifier too): no function's
    /// (`Bindings::keeps`).
    Fixed(KeyCode),
    /// Fixed for a function that acts when the one it was to be given to does: the globe's keys,
    /// for the screenshot (`Bindings::holder`).
    Held {
        key: KeyCode,
        by: Function,
        to: Function,
    },
    /// A key without a stable name (cannot be saved).
    Unnamed,
    /// The key is the last one of a driving function.
    LastKey(Function),
}

impl Refusal {
    pub fn message(self) -> String {
        match self {
            Refusal::Fixed(k) => match bindings::keyboard().always_fixed(k) {
                Some(f) => format!("{} is fixed ({})", text_label(k), f.def().title),
                None => format!("{} is kept free", text_label(k)),
            },
            // (kept with the command modifier alone: Cmd-F)
            Refusal::Held { key, by, .. } if by.acts_always() => {
                format!("{} is fixed ({})", bind_text(Bind::cmd(key)), by.def().title)
            }
            Refusal::Held { key, by, to } => {
                let whose = if by.def().when.globe {
                    "the globe's".to_string()
                } else {
                    format!("fixed for \"{}\"", by.def().title)
                };
                let (key, to) = (text_label(key), to.def().title);
                format!("{key} is {whose}, and \"{to}\" works there too")
            }
            Refusal::Unnamed => "that key cannot be bound".into(),
            Refusal::LastKey(a) => format!("{} needs at least one key", a.def().title),
        }
    }
}

/// What a key press during a capture leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Bound (or it already was).
    Bound,
    /// The key belongs to another function: bind only after a confirming click
    /// (`take_over`), which takes it from that function.
    Conflict(Function),
}

/// The keys the game is played on: the keyboard's layouts, each with at most one key for a
/// function. A key stays in the layout it was given in, also as the function's only one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyMap {
    layouts: [Layout; SLOTS],
}

impl Default for KeyMap {
    fn default() -> Self {
        KeyMap::of(bindings::keyboard())
    }
}

impl KeyMap {
    /// The keys of a keyboard's file: the game's, or a player's, which has the same layouts.
    pub fn of(keyboard: &Bindings) -> KeyMap {
        let of = |name: &str| keyboard.layout(name).cloned();
        KeyMap {
            layouts: LAYOUTS.map(|name| of(name).expect("a layout of the game's")),
        }
    }

    /// The layouts, in slot order.
    pub fn layouts(&self) -> &[Layout; SLOTS] {
        &self.layouts
    }

    /// The map with the layouts whose name `keeps` alone; the others have no keys in it.
    pub fn only(&self, keeps: impl Fn(&str) -> bool) -> KeyMap {
        let mut map = self.clone();
        for layout in map.layouts.iter_mut().filter(|l| !keeps(&l.name)) {
            for f in OFFERED {
                layout.set(f, None);
            }
        }
        map
    }

    /// What `layout`, one of this map's, gives in the frame `input` is of: each function whose
    /// key is held, and each one-shot function whose key was pressed. The modifier's rules
    /// (`modifier_fits`) look at the keys of every layout: they share one keyboard. `paused`:
    /// the replay's keys work the replay only (`skip_while_paused`).
    pub fn read(&self, layout: &Layout, input: &ButtonInput<KeyCode>, paused: bool) -> Reading {
        let mut r = Reading::default();
        for f in OFFERED {
            let Some(b) = layout.key(f) else {
                continue;
            };
            r.held.insert_if(f, self.holds(input, b));
            // (The driving keys are positions, not presses.)
            let press = f.def().kind == Kind::Press && !skip_while_paused(paused, f, b.key);
            r.pressed.insert_if(f, press && self.fires(input, b));
        }
        r
    }

    /// A function's bindings, in slot order.
    pub fn bound(&self, a: Function) -> impl Iterator<Item = Bind> + '_ {
        self.layouts.iter().filter_map(move |l| l.key(a))
    }

    /// A function's slots: its key in each layout.
    pub fn binds(&self, a: Function) -> [Option<Bind>; SLOTS] {
        std::array::from_fn(|i| self.layouts[i].key(a))
    }

    /// A function's keys, in slot order (without their modifier; the tests' shorthand).
    #[cfg(test)]
    pub fn keys(&self, a: Function) -> impl Iterator<Item = KeyCode> + '_ {
        self.bound(a).map(|b| b.key)
    }

    pub fn count(&self, a: Function) -> usize {
        self.bound(a).count()
    }

    /// The last of a function's slots that has a key.
    pub fn last(&self, a: Function) -> Option<usize> {
        self.layouts.iter().rposition(|l| l.key(a).is_some())
    }

    /// Whether the modifier state lets binding `b` act: with the command modifier held
    /// for a `cmd` binding; for a plain one, unless the modifier is held and some function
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
    /// on its own to a function (a Ctrl handbrake) does not count, so holding it does not
    /// turn R into Ctrl-R.
    pub fn cmd_down(&self, input: &ButtonInput<KeyCode>) -> bool {
        cmd_keys()
            .into_iter()
            .any(|k| input.pressed(k) && self.owner(k).is_none())
    }

    /// Any of the function's keys held (with its modifier). (The game asks the driver, which
    /// goes by whose layout it is, `controls::driver`.)
    #[cfg(test)]
    pub fn pressed(&self, input: &ButtonInput<KeyCode>, a: Function) -> bool {
        self.bound(a).any(|b| self.holds(input, b))
    }

    /// Binding `b` held, with its modifier.
    fn holds(&self, input: &ButtonInput<KeyCode>, b: Bind) -> bool {
        input.pressed(b.key) && self.modifier_fits(input, b)
    }

    /// Binding `b` pressed this frame, with its modifier. A plain binding of an editing key
    /// (`EDIT_KEYS`) does not fire with the command modifier held: Cmd-C (Ctrl-C) copies
    /// selected text in the game's panels (`egui_copy`) and must not also switch the camera.
    /// Nor does one of a key the game keeps with the modifier (F: Cmd-F is the full screen).
    /// (Held functions, `holds`, are left alone: A still steers with Cmd held.)
    fn fires(&self, input: &ButtonInput<KeyCode>, b: Bind) -> bool {
        input.just_pressed(b.key)
            && self.modifier_fits(input, b)
            && !(!b.cmd
                && (EDIT_KEYS.contains(&b.key) || bindings::keyboard().fixed_with_cmd(b.key))
                && self.cmd_down(input))
    }

    /// Any of the function's keys pressed this frame (`fires`; `skip`: keys that do not
    /// count now). (The game asks the driver, as for `pressed`.)
    #[cfg(test)]
    pub fn just_pressed(
        &self,
        input: &ButtonInput<KeyCode>,
        a: Function,
        skip: impl Fn(KeyCode) -> bool,
    ) -> bool {
        self.bound(a).any(|b| !skip(b.key) && self.fires(input, b))
    }

    /// The function holding binding `b` (and its slot).
    pub fn owner(&self, b: impl Into<Bind>) -> Option<(Function, usize)> {
        let b = b.into();
        OFFERED.iter().find_map(|&a| {
            let slot = self.layouts.iter().position(|l| l.key(a) == Some(b))?;
            Some((a, slot))
        })
    }

    /// The keycap labels of a function ("up", "W", "Cmd+R").
    pub fn caps(&self, a: Function) -> Vec<String> {
        self.bound(a).map(bind_cap).collect()
    }

    /// The function's keys for a sentence: "R", "K or E", "Ctrl+R", "unbound".
    pub fn label(&self, a: Function) -> String {
        let v: Vec<String> = self.bound(a).map(bind_text).collect();
        if v.is_empty() {
            "unbound".into()
        } else {
            v.join(" or ")
        }
    }

    /// The first key's label, for a short hint such as "(P)" (`None` if unbound).
    pub fn first(&self, a: Function) -> Option<String> {
        self.bound(a).next().map(bind_text)
    }

    /// " (P)" with the function's first key, empty when it has none (button and HUD hints).
    pub fn hint(&self, a: Function) -> String {
        self.first(a).map(|k| format!(" ({k})")).unwrap_or_default()
    }

    /// Whether the replay should act on `k`: a replay key, not bound to Pause (Pause wins).
    pub fn replay_uses(&self, k: KeyCode) -> bool {
        is_replay_key(k) && !self.bound(Function::Pause).any(|x| x == Bind::key(k))
    }

    /// A key (with or without the command modifier) pressed while capturing `slot` of
    /// `a`. Refuses unnamed keys and those fixed for another function that acts when `a` does
    /// (`Bindings::refuses`). The function's own key from its other slot moves to this one. For
    /// a binding another function holds, asks for a confirmation (`Outcome::Conflict`) unless
    /// that is the other function's last driving key (refused).
    pub fn assign(
        &mut self,
        a: Function,
        slot: usize,
        k: impl Into<Bind>,
    ) -> Result<Outcome, Refusal> {
        let k = k.into();
        Self::allowed(k, a)?;
        if bind_name(k).is_none() || k.cmd && is_cmd_key_any(k.key) {
            return Err(Refusal::Unnamed);
        }
        match self.owner(k) {
            Some((o, _)) if o != a => {
                if o.driving() && self.count(o) == 1 {
                    Err(Refusal::LastKey(o))
                } else {
                    Ok(Outcome::Conflict(o))
                }
            }
            _ => {
                self.put(a, slot, k);
                Ok(Outcome::Bound)
            }
        }
    }

    /// The confirmed takeover: `k` leaves the function that had it and goes to `slot` of
    /// `a`. The same checks as `assign`.
    pub fn take_over(
        &mut self,
        a: Function,
        slot: usize,
        k: impl Into<Bind>,
    ) -> Result<(), Refusal> {
        let k = k.into();
        Self::allowed(k, a)?;
        if bind_name(k).is_none() || k.cmd && is_cmd_key_any(k.key) {
            return Err(Refusal::Unnamed);
        }
        if let Some((o, i)) = self.owner(k).filter(|(o, _)| *o != a) {
            if o.driving() && self.count(o) == 1 {
                return Err(Refusal::LastKey(o));
            }
            self.layouts[i].set(o, None);
        }
        self.put(a, slot, k);
        Ok(())
    }

    /// Whether the game's own keys leave `k` to `a` (`Bindings::refuses`).
    fn allowed(k: Bind, a: Function) -> Result<(), Refusal> {
        let keyboard = bindings::keyboard();
        if keyboard.keeps(k.key) {
            return Err(Refusal::Fixed(k.key));
        }
        match keyboard.holder(k, a) {
            Some(by) => Err(Refusal::Held {
                key: k.key,
                by,
                to: a,
            }),
            None => Ok(()),
        }
    }

    /// `k`, which no other function has, in `slot` of `a`, in place of the key there. One that
    /// `a` had in its other slot moves here.
    fn put(&mut self, a: Function, slot: usize, k: Bind) {
        for layout in &mut self.layouts {
            if layout.key(a) == Some(k) {
                layout.set(a, None);
            }
        }
        self.layouts[slot.min(SLOTS - 1)].set(a, Some(k));
    }

    /// Clear one slot; a driving function keeps its last key.
    pub fn clear(&mut self, a: Function, slot: usize) -> Result<(), Refusal> {
        let slot = slot.min(SLOTS - 1);
        if self.layouts[slot].key(a).is_none() {
            return Ok(());
        }
        if a.driving() && self.count(a) == 1 {
            return Err(Refusal::LastKey(a));
        }
        self.layouts[slot].set(a, None);
        Ok(())
    }

    pub fn is_default(&self) -> bool {
        *self == KeyMap::default()
    }

    /// The map as games before the keyboard file saved it in `controls.json`, for the tests of
    /// what is read from there: `{"throttle": ["ArrowUp", "KeyW"], "back_to_start":
    /// ["Mod+KeyR"], ...}`
    #[cfg(test)]
    pub fn to_json(&self) -> Value {
        let mut m = serde_json::Map::new();
        for a in OFFERED {
            let v: Vec<Value> = self
                .bound(a)
                .filter_map(bind_name)
                .map(Value::String)
                .collect();
            m.insert(a.def().key.into(), Value::Array(v));
        }
        Value::Object(m)
    }

    /// The keys saved in `controls.json` by a game before the keyboard file had them
    /// (`controls::saved_keys`). Per function: its saved keys, or its defaults when the entry
    /// is missing, is not a list of at most two known key names, names a fixed key, leaves a
    /// driving function without a key, or is exactly an earlier default (`old_defaults`:
    /// Backspace for back to the start, Y for the run's restart). A missing entry of a function
    /// that had others before (`old_keys`: the car's own control) takes theirs. A key saved for
    /// two functions stays with the first (in `OFFERED` order).
    pub fn from_json(v: &Value) -> KeyMap {
        let mut m = KeyMap::default();
        let parse = |a: Function| -> Option<[Option<Bind>; SLOTS]> {
            let old;
            let arr = match v.get(a.def().key) {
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
        for a in OFFERED {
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
                // Its saved keys went to an earlier function: its free defaults.
                b = a.defaults().map(|k| k.filter(|k| !taken.contains(k)));
            }
            taken.extend(b.iter().flatten());
            for (layout, k) in m.layouts.iter_mut().zip(b) {
                layout.set(a, k);
            }
        }
        m
    }
}

/// A map saved before function `a` had an entry of its own (`Function::old_keys`): the first
/// key of each old entry, in order, none twice (`None`: no old entry has a key, and `a`
/// gets its defaults).
fn carried_over(v: &Value, a: Function) -> Option<Vec<Value>> {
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
    use crate::controls::function::KEYBOARD_GROUPS;
    use serde_json::json;
    use KeyCode as K;

    #[test]
    fn defaults_are_the_approved_layout() {
        let m = KeyMap::default();
        // (Back to the start, the run's restart and the globe, with their modifier, below.)
        let want: [(Function, &[KeyCode]); NOFFERED - 3] = [
            (Function::Throttle, &[K::ArrowUp, K::KeyW]),
            (Function::Brake, &[K::ArrowDown, K::KeyS]),
            (Function::SteerLeft, &[K::ArrowLeft, K::KeyA]),
            (Function::SteerRight, &[K::ArrowRight, K::KeyD]),
            (Function::Handbrake, &[K::Space]),
            (Function::ShiftUp, &[K::KeyK, K::KeyE]),
            (Function::ShiftDown, &[K::KeyM, K::KeyQ]),
            (Function::Neutral, &[K::KeyN]),
            (Function::Reset, &[K::KeyR]),
            (Function::NextScene, &[K::KeyG]),
            (Function::Camera, &[K::KeyC]),
            (Function::Body, &[K::KeyB]),
            (Function::Pause, &[K::KeyP]),
            (Function::InputAids, &[K::KeyT]),
            (Function::Engine, &[K::KeyL]),
            (Function::EngineSound, &[K::KeyV]),
            (Function::Screenshot, &[K::KeyI]),
            (Function::CarControl, &[K::KeyX, K::KeyJ]),
            (Function::Car, &[K::KeyO]),
            (Function::StartRun, &[K::KeyY]),
            (Function::Minimap, &[K::KeyU]),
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
        assert_eq!(m.bound(Function::BackToStart).collect::<Vec<_>>(), restart);
        // The run's restart: Cmd-Y (Ctrl-Y off Apple systems), Y being the start's; in a
        // browser Enter too (the browser may keep Cmd-Y / Ctrl-Y for itself).
        let mut restart_run = vec![Bind::cmd(K::KeyY)];
        if cfg!(target_arch = "wasm32") {
            restart_run.push(Bind::key(K::Enter));
        }
        assert_eq!(
            m.bound(Function::RestartRun).collect::<Vec<_>>(),
            restart_run
        );
        // The globe: Cmd-G (Ctrl-G), G being the next place's; no key in a browser.
        let globe = if cfg!(target_arch = "wasm32") {
            vec![]
        } else {
            vec![Bind::cmd(K::KeyG)]
        };
        assert_eq!(m.bound(Function::Globe).collect::<Vec<_>>(), globe);
        // Every action once, no binding twice, no fixed key.
        let mut all: Vec<Bind> = OFFERED.iter().flat_map(|&a| m.bound(a)).collect();
        assert!(all.iter().all(|k| !is_fixed(k.key)));
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
        for (i, a) in Function::ALL.iter().enumerate() {
            assert_eq!(a.idx(), i);
        }
        let grouped: usize = KEYBOARD_GROUPS.iter().map(|g| g.1.len()).sum();
        assert_eq!(grouped, NOFFERED);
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
            m.bound(Function::CarControl).collect::<Vec<_>>(),
            vec![Bind::key(K::KeyZ), Bind::key(K::KeyJ)]
        );
        assert_eq!(
            m.bound(Function::StartRun).collect::<Vec<_>>(),
            vec![Bind::key(K::KeyY)]
        );
        assert_eq!(
            m.bound(Function::RestartRun).collect::<Vec<_>>(),
            vec![Bind::cmd(K::KeyY)]
        );
        let d = KeyMap::from_json(&json!({"four_wheel_drive": ["KeyX"], "sunroof": ["KeyJ"]}));
        assert_eq!(
            d.bound(Function::CarControl).collect::<Vec<_>>(),
            vec![Bind::key(K::KeyX), Bind::key(K::KeyJ)]
        );
        let s = KeyMap::from_json(&json!({"four_wheel_drive": ["KeyX"], "sunroof": ["KeyX"]}));
        assert_eq!(
            s.bound(Function::CarControl).collect::<Vec<_>>(),
            vec![Bind::key(K::KeyX)]
        );
        let custom = KeyMap::from_json(&json!({"restart_run": ["KeyZ"]}));
        assert_eq!(
            custom.bound(Function::RestartRun).collect::<Vec<_>>(),
            vec![Bind::key(K::KeyZ)]
        );
        // A map saved since: its own entry wins over the old ones.
        let new = KeyMap::from_json(
            &json!({"car_control": ["KeyZ"], "four_wheel_drive": ["KeyX"], "sunroof": ["KeyJ"]}),
        );
        assert_eq!(
            new.bound(Function::CarControl).collect::<Vec<_>>(),
            vec![Bind::key(K::KeyZ)]
        );
        // Saved and loaded again: the same map, under the new names only.
        let v = m.to_json();
        assert!(v.get("four_wheel_drive").is_none() && v.get("sunroof").is_none());
        assert_eq!(KeyMap::from_json(&v), m);
    }

    /// Every key with a name: fixed are these and no others, and so are the replay's.
    #[test]
    fn the_keys_the_game_keeps() {
        let function_key = |k: K| {
            let name = key_name(k).unwrap();
            let number = name.strip_prefix('F').and_then(|n| n.parse::<u32>().ok());
            number.is_some_and(|n| (1..=35).contains(&n))
        };
        assert_eq!(NAMED.iter().filter(|k| function_key(**k)).count(), 35);
        const REPLAY: [K; 9] = [
            K::Space,
            K::ArrowLeft,
            K::ArrowRight,
            K::ArrowUp,
            K::ArrowDown,
            K::BracketLeft,
            K::BracketRight,
            K::Home,
            K::End,
        ];
        for &k in NAMED {
            let kept = function_key(k) || [K::KeyH, K::Tab, K::Escape].contains(&k);
            assert_eq!(is_fixed(k), kept, "{k:?}");
            assert_eq!(is_replay_key(k), REPLAY.contains(&k), "{k:?}");
        }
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
        assert_eq!(m.label(Function::ShiftUp), "K or E");
        assert_eq!(m.first(Function::Pause).as_deref(), Some("P"));
        let c = cmd_name();
        assert_eq!(m.first(Function::BackToStart), Some(format!("{c}+R")));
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
        assert!(m.just_pressed(&input, Function::Reset, |_| false));
        assert!(!m.just_pressed(&input, Function::BackToStart, |_| false));
        input.release(K::KeyR);
        input.clear();
        input.press(cmd);
        input.clear();
        input.press(K::KeyR);
        assert!(m.just_pressed(&input, Function::BackToStart, |_| false));
        assert!(!m.just_pressed(&input, Function::Reset, |_| false));
        input.press(K::KeyO);
        assert!(m.just_pressed(&input, Function::Car, |_| false));
        assert!(m.pressed(&input, Function::BackToStart) && !m.pressed(&input, Function::Reset));
        // Cmd-Y / Ctrl-Y restarts the run, not Y's start.
        input.press(K::KeyY);
        assert!(m.just_pressed(&input, Function::RestartRun, |_| false));
        assert!(!m.just_pressed(&input, Function::StartRun, |_| false));
        // Cmd-C / Ctrl-C copies (`egui_copy`): not the camera, nor Cmd-V the sound nor
        // Cmd-X the car's own control; held A still steers.
        input.press(K::KeyC);
        input.press(K::KeyV);
        input.press(K::KeyX);
        input.press(K::KeyA);
        assert!(!m.just_pressed(&input, Function::Camera, |_| false));
        assert!(!m.just_pressed(&input, Function::EngineSound, |_| false));
        assert!(!m.just_pressed(&input, Function::CarControl, |_| false));
        assert!(m.pressed(&input, Function::SteerLeft));
        // The car's own control's second key is not an editing key: Cmd-J still works.
        input.press(K::KeyJ);
        assert!(m.just_pressed(&input, Function::CarControl, |_| false));
        // F is the player's to give, and Cmd-F (Ctrl-F) the full screen's alone.
        let mut own = KeyMap::default();
        own.take_over(Function::Camera, 0, K::KeyF).unwrap();
        assert!(own.take_over(Function::Car, 0, Bind::cmd(K::KeyF)).is_err());
        input.press(K::KeyF);
        assert!(!own.just_pressed(&input, Function::Camera, |_| false));
        let mut plain = ButtonInput::<KeyCode>::default();
        plain.press(K::KeyF);
        assert!(own.just_pressed(&plain, Function::Camera, |_| false));
        plain.press(K::KeyC);
        assert!(
            m.just_pressed(&plain, Function::Camera, |_| false),
            "C alone"
        );
        // The other platform's modifier is a plain key here.
        let other = if Platform::here() == Platform::Apple {
            K::ControlLeft
        } else {
            K::SuperLeft
        };
        let mut input = ButtonInput::<KeyCode>::default();
        input.press(other);
        input.press(K::KeyR);
        assert!(m.just_pressed(&input, Function::Reset, |_| false));
        assert!(!m.just_pressed(&input, Function::BackToStart, |_| false));
        // A Ctrl / Cmd key bound on its own (a Ctrl handbrake) is not the modifier: held,
        // R is still R.
        let mut h = KeyMap::default();
        h.take_over(Function::Handbrake, 1, cmd).unwrap();
        let mut input = ButtonInput::<KeyCode>::default();
        input.press(cmd);
        input.press(K::KeyR);
        assert!(h.just_pressed(&input, Function::Reset, |_| false));
        assert!(!h.just_pressed(&input, Function::BackToStart, |_| false));
        assert!(h.pressed(&input, Function::Handbrake));
        // A binding with the modifier is its own: R and Cmd-R do not conflict.
        let mut m = KeyMap::default();
        assert_eq!(
            m.owner(Bind::cmd(K::KeyR)),
            Some((Function::BackToStart, 0))
        );
        assert_eq!(m.owner(K::KeyR), Some((Function::Reset, 0)));
        assert_eq!(
            m.assign(Function::Camera, 1, Bind::cmd(K::KeyC)),
            Ok(Outcome::Bound)
        );
        assert_eq!(
            m.assign(Function::Camera, 1, Bind::cmd(K::Tab)),
            Err(Refusal::Fixed(K::Tab))
        );
        assert_eq!(
            m.assign(Function::Body, 1, Bind::cmd(K::ControlLeft)),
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
            m.bound(Function::BackToStart).collect::<Vec<_>>(),
            [Bind::key(K::Backspace), Bind::key(K::KeyZ)]
        );
        let m = KeyMap::from_json(&json!({"back_to_start": ["Mod+KeyZ"]}));
        assert_eq!(
            m.bound(Function::BackToStart).collect::<Vec<_>>(),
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
        m.take_over(Function::Camera, 1, K::ShiftRight).unwrap();
        m.clear(Function::ShiftDown, 1).unwrap();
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
            // (An action there no longer is, in a file saved by 0.3.0 or earlier: ignored.)
            "frame_flex": ["KeyF"],
        }));
        assert_eq!(m.keys(Function::Camera).collect::<Vec<_>>(), [K::KeyX]);
        assert_eq!(m.binds(Function::Body), Function::Body.defaults());
        assert_eq!(m.binds(Function::Pause), Function::Pause.defaults());
        assert_eq!(m.binds(Function::Reset), Function::Reset.defaults());
        assert_eq!(m.binds(Function::Throttle), Function::Throttle.defaults());
        assert_eq!(m.count(Function::EngineSound), 0);
        assert!(OFFERED.iter().all(|&f| m.keys(f).all(|k| k != K::KeyF)));

        // A key saved twice stays with the first action (in `OFFERED` order).
        let m = KeyMap::from_json(&json!({
            "throttle": ["ArrowUp"],
            "brake": ["KeyW"],
            "camera": ["KeyW", "KeyC"],
        }));
        assert_eq!(m.keys(Function::Throttle).collect::<Vec<_>>(), [K::ArrowUp]);
        assert_eq!(m.keys(Function::Brake).collect::<Vec<_>>(), [K::KeyW]);
        assert_eq!(m.binds(Function::Camera), [None, Some(K::KeyC.into())]);
        // A driving action whose saved key went to an earlier one gets its free defaults.
        let m = KeyMap::from_json(&json!({"brake": ["KeyW"]}));
        assert_eq!(
            m.keys(Function::Throttle).collect::<Vec<_>>(),
            [K::ArrowUp, K::KeyW]
        );
        assert_eq!(
            m.keys(Function::Brake).collect::<Vec<_>>(),
            [K::ArrowDown, K::KeyS]
        );
    }

    #[test]
    fn conflict_takeover() {
        let mut m = KeyMap::default();
        // C is the camera's: ask first, change nothing.
        assert_eq!(
            m.assign(Function::Body, 1, K::KeyC),
            Ok(Outcome::Conflict(Function::Camera))
        );
        assert_eq!(m, KeyMap::default());
        // Confirmed: the camera loses it.
        m.take_over(Function::Body, 1, K::KeyC).unwrap();
        assert_eq!(
            m.keys(Function::Body).collect::<Vec<_>>(),
            [K::KeyB, K::KeyC]
        );
        assert_eq!(m.count(Function::Camera), 0);
        // A free key binds at once, in the layout it is given in, the other one empty.
        assert_eq!(m.assign(Function::Camera, 1, K::KeyZ), Ok(Outcome::Bound));
        assert_eq!(m.binds(Function::Camera), [None, Some(K::KeyZ.into())]);
        // Its own key again: nothing to do in the same slot, in the other one it moves there.
        assert_eq!(m.assign(Function::Camera, 1, K::KeyZ), Ok(Outcome::Bound));
        assert_eq!(m.binds(Function::Camera), [None, Some(K::KeyZ.into())]);
        assert_eq!(m.assign(Function::Camera, 0, K::KeyZ), Ok(Outcome::Bound));
        assert_eq!(m.binds(Function::Camera), [Some(K::KeyZ.into()), None]);
        assert_eq!(m.take_over(Function::Camera, 1, K::KeyZ), Ok(()));
        assert_eq!(m.binds(Function::Camera), [None, Some(K::KeyZ.into())]);
        // A driving action's second key can be taken; it keeps the other.
        m.take_over(Function::Camera, 1, K::KeyW).unwrap();
        assert_eq!(m.keys(Function::Throttle).collect::<Vec<_>>(), [K::ArrowUp]);
        // ... but not its last one.
        assert_eq!(
            m.assign(Function::Camera, 1, K::ArrowUp),
            Err(Refusal::LastKey(Function::Throttle))
        );
        assert_eq!(
            m.take_over(Function::Camera, 1, K::ArrowUp),
            Err(Refusal::LastKey(Function::Throttle))
        );
        assert_eq!(m.count(Function::Throttle), 1);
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
            assert_eq!(m.assign(Function::Camera, 0, k), Err(Refusal::Fixed(k)));
            assert_eq!(m.take_over(Function::Camera, 0, k), Err(Refusal::Fixed(k)));
        }
        // The globe's keys are the screenshot's no more than H is: it is taken there too. The
        // camera, which the globe has none of, may have them.
        for k in [
            K::Home,
            K::PageUp,
            K::PageDown,
            K::Enter,
            K::ArrowUp,
            K::ArrowLeft,
        ] {
            let shot = Function::Screenshot;
            // (With the command modifier too: the globe acts on Home then as well.)
            for bind in [Bind::key(k), Bind::cmd(k)] {
                for refused in [
                    m.assign(shot, 0, bind).map(|_| ()),
                    m.take_over(shot, 1, bind),
                ] {
                    let Err(Refusal::Held { key, by, to }) = refused else {
                        panic!("{bind:?}: {refused:?}");
                    };
                    assert_eq!((key, to), (k, shot));
                    assert!(by.def().when.globe, "{by:?}");
                }
            }
        }
        for (k, said) in [
            (K::Tab, "Tab is fixed (setup drawer)"),
            (K::F1, "F1 is fixed (help)"),
            (K::F24, "F24 is kept free"),
        ] {
            assert_eq!(Refusal::Fixed(k).message(), said);
        }
        let mut other = m.clone();
        let bound = other.assign(Function::Camera, 1, K::Home);
        assert_eq!(bound, Ok(Outcome::Bound));
        assert_eq!(
            m.assign(
                Function::Camera,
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
            Function::Throttle,
            Function::Brake,
            Function::SteerLeft,
            Function::SteerRight,
        ] {
            assert_eq!(m.clear(a, 1), Ok(()));
            assert_eq!(m.clear(a, 0), Err(Refusal::LastKey(a)));
            assert_eq!(m.count(a), 1);
        }
        // A driving function's only key can be in either layout: it moves between its own.
        let mut other = m.clone();
        let up = Function::Throttle;
        for (slot, k, want) in [
            (
                1,
                K::KeyW,
                [Some(Bind::key(K::ArrowUp)), Some(Bind::key(K::KeyW))],
            ),
            (0, K::KeyW, [Some(Bind::key(K::KeyW)), None]),
            (1, K::KeyW, [None, Some(Bind::key(K::KeyW))]),
        ] {
            assert_eq!(other.assign(up, slot, k), Ok(Outcome::Bound));
            assert_eq!(other.binds(up), want);
        }
        assert_eq!(other.clear(up, 1), Err(Refusal::LastKey(up)));
        // Extras may be left without a key; clearing one leaves the other in its layout.
        assert_eq!(m.clear(Function::ShiftUp, 0), Ok(()));
        assert_eq!(m.binds(Function::ShiftUp), [None, Some(K::KeyE.into())]);
        assert_eq!(m.clear(Function::ShiftUp, 1), Ok(()));
        assert_eq!(m.count(Function::ShiftUp), 0);
        assert_eq!(m.clear(Function::Handbrake, 0), Ok(()));
        assert_eq!(m.label(Function::Handbrake), "unbound");
    }

    #[test]
    fn replay_keys() {
        for k in [K::Space, K::ArrowUp, K::BracketRight, K::Home, K::End] {
            assert!(is_replay_key(k));
        }
        assert!(!is_replay_key(K::KeyW));
        // While paused a one-shot action on a replay key holds still ...
        assert!(skip_while_paused(true, Function::Camera, K::Home));
        assert!(!skip_while_paused(false, Function::Camera, K::Home));
        assert!(!skip_while_paused(true, Function::Camera, K::KeyC));
        let m = KeyMap::default();
        assert!(m.replay_uses(K::Space) && m.replay_uses(K::Home));
        assert_eq!(m.hint(Function::Pause), " (P)");
    }

    #[test]
    fn pause_on_a_replay_key_still_resumes() {
        // Pause bound only to Space: it fires while paused, and the replay leaves Space
        // alone (no play / pause toggle on the same press).
        let mut m = KeyMap::default();
        m.clear(Function::Handbrake, 0).unwrap();
        assert_eq!(m.assign(Function::Pause, 0, K::Space), Ok(Outcome::Bound));
        assert_eq!(m.keys(Function::Pause).collect::<Vec<_>>(), [K::Space]);
        assert!(!skip_while_paused(true, Function::Pause, K::Space));
        assert!(!m.replay_uses(K::Space));
        assert!(m.replay_uses(K::Home));
        let mut input = ButtonInput::<KeyCode>::default();
        input.press(K::Space);
        let paused = true;
        assert!(
            m.just_pressed(&input, Function::Pause, |k| skip_while_paused(
                paused,
                Function::Pause,
                k
            ))
        );
        assert_eq!(m.hint(Function::Pause), " (Space)");
    }

    /// The cards that read the panels' events know each of their fixed keys there.
    #[test]
    fn the_cards_keys_have_a_name_in_the_panels() {
        for f in [Function::Accept, Function::Back, Function::Screenshot] {
            let keys = bindings::keyboard().fixed(f);
            assert!(!keys.is_empty(), "{f:?}");
            for b in keys {
                let name = key_name(b.key).unwrap();
                assert!(
                    bevy_egui::egui::Key::from_name(&name).is_some(),
                    "{f:?}: {name}"
                );
            }
        }
    }

    fn set(fs: &[Function]) -> crate::controls::function::FunctionSet {
        let mut s = crate::controls::function::FunctionSet::default();
        for f in fs {
            s.insert(*f);
        }
        s
    }

    /// The keyboard with `held` down and then `pressed` in this frame.
    fn board(held: &[KeyCode], pressed: &[KeyCode]) -> ButtonInput<KeyCode> {
        let mut input = ButtonInput::<KeyCode>::default();
        for k in held {
            input.press(*k);
        }
        input.clear();
        for k in pressed {
            input.press(*k);
        }
        input
    }

    /// A layout gives the functions of its own keys: held, and pressed once for the one-shot
    /// ones.
    #[test]
    fn a_layout_is_read_by_its_own_keys() {
        let m = KeyMap::default();
        let [arrows, letters] = m.layouts();
        // The arrows' throttle (up) held and shift up (K) pressed; the letters' brake (S).
        let input = board(&[K::ArrowUp, K::KeyS], &[K::KeyK]);
        let a = m.read(arrows, &input, false);
        assert_eq!(a.held, set(&[Function::Throttle, Function::ShiftUp]));
        assert_eq!(a.pressed, set(&[Function::ShiftUp]));
        let l = m.read(letters, &input, false);
        assert_eq!(l.held, set(&[Function::Brake]));
        assert!(l.pressed.is_empty());
        let both = a.merged(l);
        let held = [Function::Throttle, Function::ShiftUp, Function::Brake];
        assert_eq!(both.held, set(&held));
        // A driving key is no press, in its first frame either.
        let r = m.read(arrows, &board(&[], &[K::ArrowUp]), false);
        assert_eq!(r.held, set(&[Function::Throttle]));
        assert!(r.pressed.is_empty());
    }

    /// The modifier's rules look at both layouts' keys, whichever is read.
    #[test]
    fn a_layout_is_read_with_the_modifiers_of_all() {
        let cmd = cmd_keys()[0];
        let read = |m: &KeyMap, slot: usize, held: &[KeyCode], pressed: &[KeyCode]| {
            m.read(&m.layouts()[slot], &board(held, pressed), false)
        };
        let m = KeyMap::default();
        // Cmd-R is back to the start alone; Cmd-C no camera.
        let r = read(&m, 0, &[cmd], &[K::KeyR]);
        assert_eq!(r.pressed, set(&[Function::BackToStart]));
        assert!(read(&m, 0, &[cmd], &[K::KeyC]).pressed.is_empty());
        // The letters' E with the modifier, given to the arrows' layout: the letters' own plain
        // E holds still while the modifier is held.
        let mut m = KeyMap::default();
        m.take_over(Function::Minimap, 0, Bind::cmd(K::KeyE))
            .unwrap();
        assert!(read(&m, 1, &[cmd], &[K::KeyE]).pressed.is_empty());
        let r = read(&m, 0, &[cmd], &[K::KeyE]);
        assert_eq!(r.pressed, set(&[Function::Minimap]));
        let r = read(&m, 1, &[], &[K::KeyE]);
        assert_eq!(r.pressed, set(&[Function::ShiftUp]));
        // The modifier key bound by itself in the letters' layout is a key there and no
        // modifier in the arrows'.
        let mut m = KeyMap::default();
        m.take_over(Function::Handbrake, 1, cmd).unwrap();
        assert_eq!(read(&m, 1, &[cmd], &[]).held, set(&[Function::Handbrake]));
        let r = read(&m, 0, &[cmd], &[K::KeyR]);
        assert_eq!(r.pressed, set(&[Function::Reset]));
    }

    /// Paused, a one-shot function on a replay key holds still, all but Pause.
    #[test]
    fn a_layout_is_read_beside_the_replay() {
        let mut m = KeyMap::default();
        m.take_over(Function::Camera, 0, K::Home).unwrap();
        m.take_over(Function::Pause, 0, K::End).unwrap();
        let input = board(&[], &[K::Home, K::End]);
        let arrows = &m.layouts()[0];
        let live = m.read(arrows, &input, false).pressed;
        assert_eq!(live, set(&[Function::Camera, Function::Pause]));
        let paused = m.read(arrows, &input, true).pressed;
        assert_eq!(paused, set(&[Function::Pause]));
    }
}
