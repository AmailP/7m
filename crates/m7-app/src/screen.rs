//! The window over the whole screen, and how large the scene is drawn: the player's two
//! choices, saved in `graphics.json` beside the quality's (`quality::save_setting`).
//!
//! The size of the scene is the cap every quality level has (`levels::Level::pixels`), under
//! which `camera::fit_view` draws the 3D views smaller and shows them enlarged under a HUD at
//! the window's own size. `auto` is the level's cap; a size chosen stands in its place on
//! every level.
//!
//! Full screen is the window without a frame over its screen, at the desktop's own
//! resolution: the screen's mode is not changed. The system's own button does the same, and
//! `window` takes the choice from it. A browser and iOS have their own full screen.

use crate::controls::{bindings, Function};
use crate::quality::{file, save_setting, saved_setting};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};

/// Whether this build has a window to put over the whole screen.
pub const CAN_FILL: bool = !cfg!(any(target_arch = "wasm32", target_os = "ios"));

/// How large the scene is drawn, at most.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SceneSize {
    /// As the quality level says.
    #[default]
    Auto,
    /// As many pixels as a 16:9 picture of so many lines has.
    Lines(u32),
    /// The window's own size.
    Full,
}

impl SceneSize {
    pub const ALL: [SceneSize; 7] = [
        SceneSize::Auto,
        SceneSize::Lines(720),
        SceneSize::Lines(1080),
        SceneSize::Lines(1440),
        SceneSize::Lines(1800),
        SceneSize::Lines(2160),
        SceneSize::Full,
    ];

    /// Its name on the command line, in the file and in the drawer.
    pub fn name(self) -> String {
        match self {
            SceneSize::Auto => "auto".into(),
            SceneSize::Lines(n) => n.to_string(),
            SceneSize::Full => "full".into(),
        }
    }

    pub fn parse(s: &str) -> Option<SceneSize> {
        let s = s.trim().to_lowercase();
        SceneSize::ALL.into_iter().find(|z| z.name() == s)
    }

    /// The most pixels the 3D views are drawn at together, where the level's cap is `level`.
    pub fn cap(self, level: Option<u64>) -> Option<u64> {
        match self {
            SceneSize::Auto => level,
            SceneSize::Lines(n) => Some(u64::from(n) * u64::from(n) * 16 / 9),
            SceneSize::Full => None,
        }
    }
}

/// `--full-screen`'s value.
pub fn on_off(v: &str) -> Option<bool> {
    match v.trim().to_lowercase().as_str() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

/// The player's choices for this run.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Screen {
    pub scene: SceneSize,
    /// The window is over the whole screen.
    pub full: bool,
    /// Changes are saved (not in tool runs, nor what the command line chose for this run).
    save_scene: bool,
    save_full: bool,
}

impl Screen {
    /// The choices for this run: `--resolution` and `--full-screen` (this run only), else the
    /// saved ones (not in tool runs). `--size` asks for a window. `picture`: an offscreen run,
    /// whose window stays small.
    pub fn from_args(args: &[String], tool_run: bool, picture: bool) -> Screen {
        Self::read(args, tool_run, picture, &file())
    }

    /// `from_args`, the choices saved in `file`.
    fn read(args: &[String], tool_run: bool, picture: bool, file: &std::path::Path) -> Screen {
        let saved = |key: &str| (!tool_run).then(|| saved_setting(file, key)).flatten();
        let scene = crate::cli::value(args, "--resolution").and_then(|v| SceneSize::parse(&v));
        let full = crate::cli::value(args, "--full-screen").and_then(|v| on_off(&v));
        let sized = crate::cli::value(args, "--size").map(|_| false);
        Screen {
            scene: scene
                .or_else(|| SceneSize::parse(&saved("scene_size")?))
                .unwrap_or_default(),
            full: CAN_FILL
                && !picture
                && full
                    .or(sized)
                    .or_else(|| on_off(&saved("full_screen")?))
                    .unwrap_or(false),
            save_scene: scene.is_none() && !tool_run,
            save_full: full.is_none() && sized.is_none() && !tool_run,
        }
    }

    pub fn choose_scene(&mut self, s: SceneSize) {
        self.scene = s;
        // (the frames of the change say nothing about the steady rate: the governor)
        crate::quality::CHANGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if self.save_scene {
            save_setting(&file(), "scene_size", &s.name());
        }
    }

    pub fn choose_full(&mut self, full: bool) {
        self.full = full;
        if self.save_full {
            save_setting(&file(), "full_screen", if full { "on" } else { "off" });
        }
    }

    /// The window's mode for the choice, over the screen it is on.
    fn mode(&self) -> WindowMode {
        if self.full {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        } else {
            WindowMode::Windowed
        }
    }
}

pub struct ScreenPlugin(pub Screen);

impl Plugin for ScreenPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.0.clone());
        if CAN_FILL {
            app.add_systems(Update, (key, window).chain().in_set(crate::Stage::Input));
        }
    }
}

/// The full-screen key. (Not in note mode, whose pins are places on the picture taken, nor
/// while a field or a card has the keys; on the globe too.)
fn key(
    keys: Res<ButtonInput<KeyCode>>,
    capture: Res<crate::UiCapture>,
    notes: Res<crate::notes::NoteMode>,
    wheel: Res<crate::wheel::WheelState>,
    mut screen: ResMut<Screen>,
) {
    if capture.keyboard || notes.holds() {
        return;
    }
    // (With the modifier held as one: not a Ctrl that is the player's handbrake, nor AltGr.)
    let with_cmd = wheel.keys.cmd_down(&keys) && !crate::keymap::alt_held(&keys);
    let fixed = bindings::keyboard().fixed(Function::FullScreen);
    if fixed.iter().any(|b| keys.just_pressed(b.key) && (!b.cmd || with_cmd)) {
        let full = !screen.full;
        screen.choose_full(full);
    }
}

/// How long the window has to be other than chosen before that is the player's doing [s]: a
/// change asked for takes a frame or two, on Wayland the desktop's answer (a choice, not
/// measured).
const SETTLED_S: f32 = 1.0;

/// Whether a window that `is` over the whole screen or not, other than chosen for `since` [s]
/// already, is a new choice.
fn chosen_outside(is: bool, chosen: bool, since: &mut f32, dt: f32) -> bool {
    // (one long frame is no second of waiting)
    *since = if is == chosen { 0.0 } else { *since + dt.min(0.1) };
    *since > SETTLED_S
}

/// The window as chosen; and where the window's own button (macOS's green one) changed it, the
/// choice as the window is.
///
/// The game's window is always made as a window and put over the screen from here: one made over
/// the whole screen is told no size to go back to.
fn window(
    time: Res<Time<Real>>,
    mut screen: ResMut<Screen>,
    mut window: Query<(Entity, &mut Window), With<PrimaryWindow>>,
    mut since: Local<f32>,
    _main_thread: bevy::ecs::system::NonSendMarker,
) {
    let Ok((e, mut w)) = window.single_mut() else {
        return;
    };
    let is = bevy::winit::WINIT_WINDOWS
        .with_borrow(|ww| ww.get_window(e).map(|w| w.fullscreen().is_some()));
    // (none yet, before the first frame)
    let Some(is) = is else {
        return;
    };
    if chosen_outside(is, screen.full, &mut since, time.delta_secs()) {
        *since = 0.0;
        screen.choose_full(is);
    }
    if (w.mode != WindowMode::Windowed) != screen.full {
        w.mode = screen.mode();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::view_size;
    use crate::quality::Preset;

    fn args(a: &[&str]) -> Vec<String> {
        std::iter::once("7m").chain(a.iter().copied()).map(String::from).collect()
    }

    #[test]
    fn a_size_is_a_cap_of_the_same_shape() {
        let big = UVec2::new(6016, 3384);
        let drawn = |s: SceneSize, p: Preset| view_size(big, s.cap(p.pixel_cap()));
        // (rounded down to whole pixels, so up to one short)
        let near = |a: UVec2, w: u32, h: u32| a.x.abs_diff(w) <= 1 && a.y.abs_diff(h) <= 1;
        assert!(near(drawn(SceneSize::Auto, Preset::High), 3200, 1800));
        assert!(near(drawn(SceneSize::Auto, Preset::Medium), 1920, 1080));
        for p in Preset::ALL {
            assert!(near(drawn(SceneSize::Lines(1440), p), 2560, 1440));
            assert_eq!(drawn(SceneSize::Full, p), big);
        }
        // The window the game opens, on a screen of two pixels a point, is drawn as it is.
        let window = UVec2::new(3200, 1800);
        assert_eq!(view_size(window, SceneSize::Auto.cap(Preset::High.pixel_cap())), window);
        assert_eq!(view_size(window, SceneSize::Lines(1800).cap(None)), window);
    }

    #[test]
    fn names_are_read_back() {
        for s in SceneSize::ALL {
            assert_eq!(SceneSize::parse(&s.name()), Some(s));
        }
        assert_eq!(SceneSize::parse("900"), None);
    }

    /// The command line for its run, else what was saved; tool runs read nothing saved, and a
    /// window size asks for a window.
    #[test]
    fn the_choices_of_a_run() {
        let f = std::env::temp_dir().join(format!("m7-screen-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&f);
        let read = |a: &[&str], tool: bool| {
            let s = Screen::read(&args(a), tool, false, &f);
            (s.scene, s.full, s.save_scene, s.save_full)
        };
        assert_eq!(read(&[], false), (SceneSize::Auto, false, true, true));
        save_setting(&f, "scene_size", "1440");
        save_setting(&f, "full_screen", "on");
        assert_eq!(read(&[], false), (SceneSize::Lines(1440), true, true, true));
        assert_eq!(read(&[], true), (SceneSize::Auto, false, false, false));
        assert_eq!(read(&["--size", "800x600"], false), (SceneSize::Lines(1440), false, true, false));
        let both = ["--resolution", "full", "--full-screen", "off"];
        assert_eq!(read(&both, false), (SceneSize::Full, false, false, false));
        assert!(read(&["--full-screen", "on"], true).1, "a bench over the whole screen");
        assert!(!Screen::read(&args(&["--full-screen", "on"]), true, true, &f).full);
        let _ = std::fs::remove_file(&f);
    }

    /// The key works while the game drives and over the globe, not while a field has the keys,
    /// nor in note mode; F alone, or with Alt, is the player's.
    #[test]
    fn the_key() {
        use bevy::ecs::system::RunSystemOnce;
        let cmd = crate::keymap::cmd_keys()[0];
        let pressed = |held: &[KeyCode], k: KeyCode, typing: bool| {
            let mut w = World::new();
            let mut keys = ButtonInput::<KeyCode>::default();
            held.iter().for_each(|h| keys.press(*h));
            keys.clear();
            keys.press(k);
            w.insert_resource(keys);
            w.insert_resource(crate::UiCapture { keyboard: typing, ..default() });
            w.insert_resource(crate::notes::NoteMode::default());
            w.insert_resource(crate::wheel::WheelState::default());
            w.insert_resource(Screen::default());
            w.run_system_once(key).unwrap();
            w.resource::<Screen>().full
        };
        assert!(pressed(&[], KeyCode::F11, false) && pressed(&[cmd], KeyCode::KeyF, false));
        assert!(!pressed(&[], KeyCode::F11, true));
        assert!(!pressed(&[], KeyCode::KeyF, false));
        assert!(!pressed(&[cmd, KeyCode::AltRight], KeyCode::KeyF, false));
    }

    #[test]
    fn the_systems_button_is_a_choice_once_the_window_has_settled() {
        let mut since = 0.0;
        // (the frames after the key, one of them long)
        assert!(!chosen_outside(false, true, &mut since, 5.0));
        assert!((0..30).all(|_| !chosen_outside(false, true, &mut since, 1.0 / 60.0)));
        assert!(!chosen_outside(true, true, &mut since, 1.0 / 60.0));
        assert_eq!(since, 0.0);
        assert!((0..240).any(|_| chosen_outside(true, false, &mut since, 1.0 / 60.0)));
    }
}
