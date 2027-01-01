//! The sets of figures there are to drive on, and who drives on which:
//!
//! - a normal run on `settings()`: for each kind of device and for the aids the player's own
//!   file, if it found one at its start, else the game's;
//! - `--replay` and the runs that take pictures or measure on the game's (`built_in`);
//! - the self-test and every test's scripted driver on a frozen copy (`fixture`), so what they
//!   print and assert stays the same when the game's figures are tuned; `--where` and the
//!   model exports, which build a car and drive nothing, take it too.
//!
//! Whoever builds a car says which (`Sim::with_settings`, `SimCar::new`), and the car's
//! controller keeps it until it is given another (`Sim::set_settings`: a figure tuned while
//! driving). A normal run saves a kind's figures when they change. Every kind goes the same way,
//! through its description (`figures::Kind`).
//!
//! The keys played are the player's too (`keys`): those of their keyboard file, which has the
//! figures and the keys and is written whole by one writer (`Kind::save_player`), whichever of
//! the two changed. The file the player makes is checked as the game's is, and one that is
//! refused is used for neither.

use super::figures::{Kind, GROUPS, KEYBOARD};
use super::players::Players;
use super::saved_keys;
use super::shaping::traction::AidSettings;
use super::shaping::wheel::WheelFeel;
use super::shaping::{ControllerSettings, KeySettings};
use m7_files::data_file::FileError;
use crate::keymap::KeyMap;
use m7_files::paths;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Every figure of the shaping: each kind of device's and the aids'. (The touch layer has none
/// of its own: its steering and pedals drive on the controller's; its handbrake pressed with
/// no pedal held follows the keyboard's rates, as any handbrake with no analogue pedals.)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub keys: KeySettings,
    pub controller: ControllerSettings,
    pub wheel: WheelFeel,
    pub aids: AidSettings,
}

/// The frozen files, one of each kind: the game's as they were on 23 December 2026 (the controller's:
/// on 30 December, with its laws), on which the scripted drivers' results were recorded. Their figures are never edited: a figure is tuned in
/// the game's file. (Their keys are the game's, and follow it: no scripted driver presses one. A
/// field new in the game's file is added here too, with the value that changes nothing.)
pub(super) const KEYBOARD_FIXTURE: &str =
    include_str!("../../../assets/controls/fixtures/keyboard.json");
pub(super) const CONTROLLER_FIXTURE: &str =
    include_str!("../../../assets/controls/fixtures/controller.json");
pub(super) const WHEEL_FIXTURE: &str =
    include_str!("../../../assets/controls/fixtures/wheel.json");
pub(super) const AIDS_FIXTURE: &str =
    include_str!("../../../assets/controls/fixtures/aids.json");

/// The settings with the player's own files, put here once by `load_player`.
static PLAYER: OnceLock<Settings> = OnceLock::new();

/// The keys of a normal run, put here once by `load_player`.
static KEYS: OnceLock<KeyMap> = OnceLock::new();

/// The keys a run starts on: the player's, or without `load_player` the game's.
pub fn keys() -> KeyMap {
    KEYS.get().cloned().unwrap_or_default()
}

/// A normal run's settings (without `load_player`: the game's).
pub fn settings() -> Settings {
    PLAYER.get().copied().unwrap_or_else(Settings::built_in)
}

/// Reads the player's own files (`paths::keyboard_file` and the ones after it). For the start
/// of a normal run alone, before a car is built (a car starts on the settings it is built with):
/// the self-test, the tests and the tool runs never call it. A refused file is reported and
/// the game's stay in use in its place; one that lacks a figure is completed. The file of who
/// has which layout (`players`) goes with them, and the keys an older game saved in
/// `controls.json` are moved to the keyboard's file (`saved_keys`).
pub fn load_player() {
    let config = &paths::dirs().config;
    let (settings, mut said) = Settings::with_player(config);
    said.extend(saved_keys::move_over(config));
    said.extend(Players::take(config));
    for line in said {
        eprintln!("7m: {line}");
    }
    let _ = PLAYER.set(settings);
    let _ = KEYS.set(player_keys(config));
}

/// The player's keys under `config`: those of their keyboard file, else those still saved in
/// `controls.json` (`saved_keys::waiting`), else the game's.
pub fn player_keys(config: &Path) -> KeyMap {
    let own = KEYBOARD.read_own(config).and_then(Result::ok);
    let own = own.and_then(|own| own.keys);
    own.or_else(|| saved_keys::waiting(config))
        .unwrap_or_default()
}

/// Saves `keys`, those played now, in the player's keyboard file under `config`. Where the copy
/// of a refused file is, if it took the place of one.
pub fn save_keys(config: &Path, keys: &KeyMap) -> Result<Option<PathBuf>, String> {
    KEYBOARD.save_player(config, None, Some(keys))
}

impl Settings {
    /// The game's own.
    pub fn built_in() -> Settings {
        Settings {
            keys: *KeySettings::built_in(),
            controller: *ControllerSettings::built_in(),
            wheel: *WheelFeel::built_in(),
            aids: *AidSettings::built_in(),
        }
    }

    /// The frozen ones, which the self-test and the tests' scripted drivers drive on.
    pub fn fixture() -> Settings {
        static FIXTURE: OnceLock<Settings> = OnceLock::new();
        let read = || Settings::read_fixture().unwrap_or_else(|e| panic!("{e}"));
        *FIXTURE.get_or_init(read)
    }

    fn read_fixture() -> Result<Settings, FileError> {
        const DIR: &str = "assets/controls/fixtures";
        Ok(Settings {
            keys: KeySettings::from_text(&format!("{DIR}/keyboard.json"), KEYBOARD_FIXTURE)?,
            controller: ControllerSettings::from_text(
                &format!("{DIR}/controller.json"),
                CONTROLLER_FIXTURE,
            )?,
            wheel: WheelFeel::from_text(&format!("{DIR}/wheel.json"), WHEEL_FIXTURE)?,
            aids: AidSettings::from_text(&format!("{DIR}/aids.json"), AIDS_FIXTURE)?,
        })
    }

    /// The game's, with each of the player's files under `config` that is there in place of
    /// the game's of its kind; and a line for each that is refused or completed.
    fn with_player(config: &Path) -> (Settings, Vec<String>) {
        let mut s = Settings::built_in();
        let said = GROUPS
            .iter()
            .filter_map(|g| g.load(config, &mut s))
            .collect();
        (s, said)
    }
}

/// What a player's file of a kind is to this game.
pub(super) struct Own<S> {
    pub settings: S,
    /// None when the file has no keys of the player's.
    pub keys: Option<KeyMap>,
    /// The file as it is, or brought to this game's day.
    text: String,
    /// What was done to it, if anything was (`Kind::completed`).
    changed: Option<String>,
}

/// The player's own file of a kind.
impl<S: Copy + Default + PartialEq + 'static> Kind<S> {
    /// The player's file under `config`, or why it is refused; None without one.
    pub(super) fn read_own(&self, config: &Path) -> Option<Result<Own<S>, String>> {
        let file = (self.file)(config);
        if !m7_files::store::exists(&file) {
            return None;
        }
        let name = file.display().to_string();
        let text = m7_files::store::read_to_string(&file);
        let text = text.map_err(|e| format!("cannot read {name}: {e}"));
        Some(text.and_then(|text| self.understood(&name, text)))
    }

    /// The player's file `name`, which holds `text`: brought to this game's day where it is
    /// older than it and nothing else is wrong with it.
    fn understood(&self, name: &str, text: String) -> Result<Own<S>, String> {
        if let Some((whole, done)) = self.completed(&text) {
            if let Ok((settings, keys)) = self.read_whole(name, &whole) {
                return Ok(Own {
                    settings,
                    keys,
                    text: whole,
                    changed: Some(done),
                });
            }
        }
        let read = self.read_whole(name, &text);
        let (settings, keys) = read.map_err(|e| e.to_string())?;
        Ok(Own {
            settings,
            keys,
            text,
            changed: None,
        })
    }

    /// What the player's file under `config` holds; None without one, or when it is refused.
    /// And what there is to say of it: refused and why, or what was done to bring it to this
    /// game's day. It is then written back, and holds for the run even where it cannot be.
    pub(super) fn read_player(&self, config: &Path) -> (Option<S>, Option<String>) {
        let own = match self.read_own(config) {
            None => return (None, None),
            Some(Err(e)) => {
                let used = if !self.has_keys() {
                    "the game's own figures are used in its place"
                } else if saved_keys::waiting(config).is_some() {
                    "until it is mended the game's own figures are used in its place, and the \
                     keys saved in controls.json"
                } else {
                    "the game's own figures and keys are used in its place"
                };
                return (None, Some(format!("{e} ({used})")));
            }
            Some(Ok(own)) => own,
        };
        let file = (self.file)(config);
        let said = own.changed.map(|done| {
            let said = format!("{}: {done}", file.display());
            match m7_files::store::write_whole(&file, &own.text) {
                Ok(()) => said,
                Err(e) => format!("{said} (for this run: the file cannot be written: {e})"),
            }
        });
        (Some(own.settings), said)
    }

    /// Saves the player's file under `config`, whole: the one way it is written while the game
    /// runs. `s`: its figures, `keys`: its keys; what is not given stays as the player has it,
    /// else as the game's. A file that is refused is copied aside first; the game's own figures
    /// and keys are not written where there is no file. Nothing is written that would be
    /// refused when it is read. Where the copy of a refused file is.
    pub(super) fn save_player(
        &self,
        config: &Path,
        s: Option<&S>,
        keys: Option<&KeyMap>,
    ) -> Result<Option<PathBuf>, String> {
        let file = (self.file)(config);
        let name = file.display().to_string();
        let mut refused = None;
        let mut own = None;
        let there = m7_files::store::exists(&file);
        if there {
            let text = m7_files::store::read_to_string(&file)
                .map_err(|e| format!("cannot read {name}: {e}"))?;
            match self.understood(&name, text.clone()) {
                Ok(read) => own = Some(read),
                Err(_) => refused = Some(text),
            }
        }
        let s = s.or(own.as_ref().map(|o| &o.settings));
        let s = *s.unwrap_or(self.game());
        let mut mine = keys.cloned();
        if mine.is_none() && self.has_keys() {
            mine = own.as_ref().and_then(|o| o.keys.clone());
            mine = mine.or_else(|| saved_keys::waiting(config));
        }
        let mine = mine.unwrap_or_default();
        if !there && s == *self.game() && mine.is_default() {
            return Ok(None);
        }
        let own = own.as_ref().map(|o| o.text.as_str());
        let text = self.with_keys(self.to_text(own, &s), &mine);
        if let Err(e) = self.read_whole(&name, &text) {
            return Err(format!("it would not be read again: {e}"));
        }
        let kept = match refused {
            Some(text) => Some(copy_aside(&file, &text)?),
            None => None,
        };
        let dir = file.parent().unwrap_or(config);
        m7_files::store::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        m7_files::store::write_whole(&file, &text).map_err(|e| format!("cannot write {name}: {e}"))?;
        Ok(kept)
    }

    /// The player's figures given up, so the next run is on the game's: their file under
    /// `config` is copied, then taken away, or written with the game's figures when it has keys
    /// of the player's. Where the copy is; None without a file, or with one that has nothing but
    /// keys.
    pub(super) fn move_player_aside(&self, config: &Path) -> Result<Option<PathBuf>, String> {
        let file = (self.file)(config);
        if !m7_files::store::exists(&file) {
            return Ok(None);
        }
        let name = file.display().to_string();
        let text =
            m7_files::store::read_to_string(&file).map_err(|e| format!("cannot read {name}: {e}"))?;
        let own = self.understood(&name, text.clone()).ok();
        let keyed = own.filter(|o| o.keys.as_ref().is_some_and(|k| !k.is_default()));
        if keyed.as_ref().is_some_and(|o| o.settings == *self.game()) {
            return Ok(None);
        }
        let to = copy_aside(&file, &text)?;
        if keyed.is_some() {
            self.save_player(config, Some(self.game()), None)?;
        } else {
            m7_files::store::remove(&file).map_err(|e| format!("cannot take {name} away: {e}"))?;
        }
        Ok(Some(to))
    }
}

/// A copy of the player's `file`, which holds `text`, beside it under a name that is free:
/// `keyboard.json.before-reset-DATE`. Where it is.
fn copy_aside(file: &Path, text: &str) -> Result<PathBuf, String> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let name = format!("{name}.before-reset-{}", m7_files::clock::now_stamp().0);
    let mut to = file.with_file_name(&name);
    let mut n = 1;
    while m7_files::store::exists(&to) {
        n += 1;
        to = file.with_file_name(format!("{name}-{n}"));
    }
    m7_files::store::write_whole(&to, text)
        .map_err(|e| format!("cannot write {}: {e}", to.display()))?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_file::edited;
    use crate::figures::{self, AIDS, CONTROLLER, KEYBOARD, WHEEL};
    use crate::Function;
    use bevy_input::keyboard::KeyCode;
    use serde_json::{json, Value};
    use std::collections::BTreeSet;

    /// The game's files are whole and in range (their figures are free to change), and are
    /// what a run without the player's files drives on.
    #[test]
    fn the_games_files_are_read() {
        assert_eq!(settings(), Settings::built_in());
    }

    /// The path of every value in `v` (`settings.brake.press_speed`), to `out`.
    fn fields(v: &Value, at: &str, out: &mut BTreeSet<String>) {
        match v.as_object() {
            Some(o) => {
                for (k, v) in o {
                    fields(v, &format!("{at}.{k}"), out);
                }
            }
            None => {
                out.insert(at.to_string());
            }
        }
    }

    /// A figure added to one of the game's files is added to the frozen one, and the other way
    /// round: the same fields in both, whatever their values.
    #[test]
    fn a_fixture_has_its_games_fields() {
        for (name, game, frozen) in [
            ("keyboard.json", KEYBOARD.text, KEYBOARD_FIXTURE),
            ("controller.json", CONTROLLER.text, CONTROLLER_FIXTURE),
            ("wheel.json", WHEEL.text, WHEEL_FIXTURE),
            ("aids.json", AIDS.text, AIDS_FIXTURE),
        ] {
            let [game, frozen] = [game, frozen].map(|text| {
                let v: Value = serde_json::from_str(text).unwrap();
                let mut out = BTreeSet::new();
                fields(&v, "", &mut out);
                out
            });
            assert!(game.len() > 4, "{name}: more than its header: {game:?}");
            let apart: Vec<_> = game.symmetric_difference(&frozen).collect();
            assert!(apart.is_empty(), "{name}: in one file only: {apart:?}");
        }
    }

    /// A keyboard's file saved while the game had the frame flex view, with a key of the
    /// player's own: every key is played, the entry is out of the file after the first start,
    /// and that is said once.
    #[test]
    fn a_players_file_with_a_function_the_game_no_longer_has() {
        let dir = std::env::temp_dir().join(format!("m7-retired-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("controls")).unwrap();
        let mut keys = KeyMap::default();
        keys.take_over(Function::Camera, 1, KeyCode::KeyZ).unwrap();
        save_keys(&dir, &keys).unwrap();
        let file = paths::keyboard_file(&dir);
        let saved = std::fs::read_to_string(&file).unwrap();
        let old = edited(&saved, |v| {
            v["layouts"]["arrows"]["frame_flex"] = json!(["KeyF"]);
        });
        std::fs::write(&file, old).unwrap();
        let (_, said) = Settings::with_player(&dir);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("layouts.arrows.frame_flex"), "{said:?}");
        assert_eq!(player_keys(&dir), keys);
        let now = std::fs::read_to_string(&file).unwrap();
        assert!(!now.contains("frame_flex"), "{now}");
        assert_eq!(Settings::with_player(&dir).1, Vec::<String>::new());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A keyboard's file from before a figure: it takes that one from the game's, keeps the
    /// rest, is written back whole and said once. Refused for another reason, it is left alone.
    #[test]
    fn a_players_file_missing_a_figure_is_completed() {
        let dir = std::env::temp_dir().join(format!("m7-key-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("controls")).unwrap();
        let file = paths::keyboard_file(&dir);
        let old = edited(KEYBOARD.text, |v| {
            v["settings"]["steer"]["return_speed"] = json!(2);
            let throttle = v["settings"]["throttle"].as_object_mut().unwrap();
            throttle.remove("full_press").unwrap();
        });
        std::fs::write(&file, &old).unwrap();
        let mut mine = Settings::built_in();
        mine.keys.steer.return_speed = 2.0;
        // Where it cannot be written, the run has the figures all the same.
        let free = std::fs::metadata(&file).unwrap().permissions();
        let mut locked = free.clone();
        locked.set_readonly(true);
        std::fs::set_permissions(&file, locked).unwrap();
        let (read, said) = Settings::with_player(&dir);
        assert_eq!((read, said.len()), (mine, 1), "{said:?}");
        std::fs::set_permissions(&file, free).unwrap();
        std::fs::write(&file, &old).unwrap();
        let (_, said) = Settings::with_player(&dir);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].ends_with(": throttle.full_press"), "{said:?}");
        assert_eq!(Settings::with_player(&dir), (mine, Vec::new()));

        let older = edited(&old, |v| v["format"] = json!(1));
        std::fs::write(&file, &older).unwrap();
        let (read, said) = Settings::with_player(&dir);
        assert_eq!((read, said.len()), (Settings::built_in(), 1));
        assert!(
            said[0].contains("format: ") && said[0].contains("older"),
            "{said:?}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), older);

        // Another kind's goes the same way, each told of on its own.
        let old = edited(CONTROLLER.text, |v| {
            v["settings"]["steering"]["least"] = json!(40);
            let brake = v["settings"]["brake"].as_object_mut().unwrap();
            brake.remove("curve").unwrap();
        });
        std::fs::write(paths::controller_file(&dir), &old).unwrap();
        let mut mine = Settings::built_in();
        mine.controller.stick.least = 40.0;
        let (read, said) = Settings::with_player(&dir);
        assert_eq!((read, said.len()), (mine, 2), "{said:?}");
        assert!(said[1].ends_with(": brake.curve"), "{said:?}");
        assert_eq!(Settings::with_player(&dir), (mine, said[..1].to_vec()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A keyboard's file from before the bindings is read as it is; one whose bindings break a
    /// rule is refused whole, with its name, line and field.
    #[test]
    fn a_players_bindings_are_checked() {
        let dir = std::env::temp_dir().join(format!("m7-key-bindings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("controls")).unwrap();
        let file = paths::keyboard_file(&dir);
        let old = edited(KEYBOARD.text, |v| {
            v["settings"]["steer"]["return_speed"] = json!(2);
            v.as_object_mut().unwrap().remove("layouts").unwrap();
        });
        std::fs::write(&file, &old).unwrap();
        let mut mine = Settings::built_in();
        mine.keys.steer.return_speed = 2.0;
        assert_eq!(Settings::with_player(&dir), (mine, Vec::new()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), old);

        let clash = edited(KEYBOARD.text, |v| {
            v["settings"]["steer"]["return_speed"] = json!(2);
            v["layouts"]["letters"]["camera"] = json!(["F12"]);
        });
        std::fs::write(&file, &clash).unwrap();
        let (read, said) = Settings::with_player(&dir);
        assert_eq!((read, said.len()), (Settings::built_in(), 1), "{said:?}");
        // (The other F12 of the file, the screenshot's fixed one, is in a section before.)
        let lines: Vec<&str> = clash.lines().collect();
        let line = 1 + lines.iter().rposition(|l| l.contains("\"F12\"")).unwrap();
        let at = format!("keyboard.json:{line}: layouts.letters.camera[0]: F12");
        assert!(said[0].contains(&at), "{at}: {said:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Figures saved are the next run's, and no other kind's file is written. The game's own
    /// make no file, and a refused file is kept beside the new one.
    #[test]
    fn figures_are_saved_whole() {
        for (word, name, x) in [
            ("keyboard", "steer.reach_halves_at", 61.5),
            ("controller", "steering.from", 71.3),
        ] {
            let (g, i) = figures::find(&format!("{word}.{name}")).unwrap();
            let dir = std::env::temp_dir().join(format!("m7-{word}-save-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let game = Settings::built_in();
            let mut mine = game;
            g.save(&dir, &mine).unwrap();
            assert!(!dir.exists(), "the game's figures: nothing to save");
            g.set(&mut mine, &[(i, x)]).unwrap();
            assert_ne!(mine, game);
            g.save(&dir, &mine).unwrap();
            assert_eq!(Settings::with_player(&dir), (mine, Vec::new()));
            for other in GROUPS.iter().filter(|o| o.word() != word) {
                assert!(!other.file(&dir).exists(), "{}", other.word());
            }

            let file = g.file(&dir);
            std::fs::write(&file, "broken").unwrap();
            let kept = g.save(&dir, &mine).unwrap().expect("a copy of it");
            assert_eq!(Settings::with_player(&dir), (mine, Vec::new()));
            let beside = m7_files::store::list(file.parent().unwrap());
            let aside: Vec<_> = beside.iter().filter(|p| **p != file).collect();
            assert_eq!(aside, [&kept], "{beside:?}");
            let name = aside[0].file_name().unwrap().to_string_lossy();
            assert!(
                name.starts_with(&format!("{word}.json.before-reset-")),
                "{name}"
            );
            assert_eq!(std::fs::read_to_string(aside[0]).unwrap(), "broken");

            // Moved aside: the file as it was under another name, and none in use.
            let text = std::fs::read_to_string(&file).unwrap();
            let to = g.move_aside(&dir).unwrap().expect("there was one");
            assert_eq!(std::fs::read_to_string(to).unwrap(), text);
            assert_eq!(Settings::with_player(&dir), (game, Vec::new()));
            assert_eq!(g.move_aside(&dir), Ok(None));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// The keys and the figures of a keyboard are one file: each is saved over the other's, the
    /// figures are reset without the keys, and a refused file is kept beside the new one.
    #[test]
    fn keys_and_figures_are_one_file() {
        use crate::Function;
        use bevy_input::keyboard::KeyCode as K;
        let dir = std::env::temp_dir().join(format!("m7-keys-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (game, mut keys) = (Settings::built_in(), KeyMap::default());
        save_keys(&dir, &keys).unwrap();
        assert!(!dir.exists(), "the game's keys: nothing to save");
        assert_eq!(player_keys(&dir), keys);

        // (A function's only key in the letters, one without a key.)
        keys.clear(Function::ShiftUp, 0).unwrap();
        keys.clear(Function::Minimap, 0).unwrap();
        keys.take_over(Function::Camera, 1, K::KeyZ).unwrap();
        save_keys(&dir, &keys).unwrap();
        assert_eq!(player_keys(&dir), keys);
        assert_eq!(Settings::with_player(&dir), (game, Vec::new()));

        let (g, i) = figures::find("keyboard.steer.return_speed").unwrap();
        let mut mine = game;
        g.set(&mut mine, &[(i, 2.0)]).unwrap();
        g.save(&dir, &mine).unwrap();
        assert_eq!(player_keys(&dir), keys);
        assert_eq!(Settings::with_player(&dir), (mine, Vec::new()));
        // Whole: every section the game's file has.
        let file = paths::keyboard_file(&dir);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let whole: Value = serde_json::from_str(KEYBOARD.text).unwrap();
        for section in whole.as_object().unwrap().keys() {
            assert!(v.get(section).is_some(), "{section}");
        }
        keys.take_over(Function::Body, 1, K::KeyU).unwrap();
        save_keys(&dir, &keys).unwrap();
        assert_eq!(player_keys(&dir), keys);
        assert_eq!(Settings::with_player(&dir), (mine, Vec::new()));

        let to = g
            .move_aside(&dir)
            .unwrap()
            .expect("figures of the player's");
        assert!(to.exists());
        assert_eq!(player_keys(&dir), keys);
        assert_eq!(Settings::with_player(&dir), (game, Vec::new()));
        assert_eq!(g.move_aside(&dir), Ok(None), "nothing but keys");
        // The keys back to the game's too: no key of the player's is left in it.
        save_keys(&dir, &KeyMap::default()).unwrap();
        assert_eq!(player_keys(&dir), KeyMap::default());

        std::fs::write(&file, "broken").unwrap();
        assert_eq!(player_keys(&dir), KeyMap::default());
        save_keys(&dir, &keys).unwrap();
        assert_eq!(player_keys(&dir), keys);
        let beside = m7_files::store::list(file.parent().unwrap());
        let kept = |p: &PathBuf| std::fs::read_to_string(p).unwrap() == "broken";
        assert_eq!(beside.iter().filter(|p| kept(p)).count(), 1, "{beside:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A keyboard's file from before a function gets its key, is written back whole and said
    /// once; its other keys and its figures stay.
    #[test]
    fn a_players_file_missing_a_function_is_completed() {
        use crate::Function;
        use bevy_input::keyboard::KeyCode as K;
        let dir = std::env::temp_dir().join(format!("m7-key-newer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("controls")).unwrap();
        let old = edited(KEYBOARD.text, |v| {
            v["settings"]["steer"]["return_speed"] = json!(2);
            let arrows = v["layouts"]["arrows"].as_object_mut().unwrap();
            arrows.remove("minimap").unwrap();
            arrows.insert("camera".into(), json!(["KeyZ"]));
        });
        std::fs::write(paths::keyboard_file(&dir), old).unwrap();
        let mut mine = Settings::built_in();
        mine.keys.steer.return_speed = 2.0;
        let (read, said) = Settings::with_player(&dir);
        assert_eq!((read, said.len()), (mine, 1), "{said:?}");
        assert!(said[0].ends_with(": layouts.arrows.minimap"), "{said:?}");
        assert_eq!(Settings::with_player(&dir), (mine, Vec::new()));
        let mut keys = KeyMap::default();
        keys.take_over(Function::Camera, 0, K::KeyZ).unwrap();
        assert_eq!(player_keys(&dir), keys);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The player's files: none, one, all four, and one refused with its name while the others
    /// are read. (`with_player` alone: nothing is put in use here.)
    #[test]
    fn a_players_files() {
        let dir = std::env::temp_dir().join(format!("m7-device-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("controls")).unwrap();
        std::fs::create_dir_all(dir.join("wheels")).unwrap();
        let game = Settings::built_in();
        assert_eq!(Settings::with_player(&dir), (game, Vec::new()));

        let write = |file: &str, text: String| std::fs::write(dir.join(file), text).unwrap();
        let keys = |press: f64| {
            edited(KEYBOARD.text, |v| {
                v["settings"]["brake"]["full_press"] = json!(press)
            })
        };
        write("controls/keyboard.json", keys(0.5));
        let mut mine = game;
        mine.keys.brake.full_press = 0.5;
        assert_eq!(Settings::with_player(&dir), (mine, Vec::new()));

        write(
            "controls/controller.json",
            edited(CONTROLLER.text, |v| {
                v["settings"]["brake"]["curve"] = json!(40)
            }),
        );
        write(
            "wheels/wheel.json",
            edited(WHEEL.text, |v| {
                v["settings"]["handbrake"]["pull_speed"] = json!(5)
            }),
        );
        write(
            "controls/aids.json",
            edited(AIDS.text, |v| {
                v["settings"]["traction"]["acts_above_slip"] = json!(0.2)
            }),
        );
        mine.controller.brake.curve = 40.0;
        mine.wheel.handbrake.rise = 5.0;
        mine.aids.traction.slip = 0.2;
        assert_eq!(Settings::with_player(&dir), (mine, Vec::new()));

        write("controls/keyboard.json", keys(2.0));
        mine.keys = game.keys;
        let (read, refused) = Settings::with_player(&dir);
        assert_eq!(read, mine, "the others are read");
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(
            refused[0].contains("keyboard.json:")
                && refused[0].contains("settings.brake.full_press"),
            "the file, line and field: {}",
            refused[0]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
