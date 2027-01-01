//! The keys saved in `controls.json`, under `"keyboard"`: where the Keyboard tab kept them before
//! a player's keyboard file had them. They are read once (`move_over`): `controls.json` as it is
//! is copied to `controls-v1.json` (`-v1-2`, ... where that one has another text), the keys go
//! into `controls/keyboard.json` and the section is taken out. A keyboard file that has the
//! player's own keys already goes before them; one that
//! is refused is left for the player to mend, and until then the keys stay where they are and
//! are played from there (`waiting`).

use super::bindings;
use super::figures::KEYBOARD;
use super::settings;
use crate::controls::keymap::{bind_text, is_fixed, parse_bind, Bind, KeyMap, OFFERED};
use crate::paths;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// The name of the section.
const SECTION: &str = "keyboard";

/// `controls.json` under `config` with the section in it: the text and what it says.
fn with_section(config: &Path) -> Option<(String, Map<String, Value>)> {
    let text = crate::store::read_to_string(&paths::controls_file_in(config)).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let root = v.as_object().filter(|r| r.contains_key(SECTION))?.clone();
    Some((text, root))
}

/// The keys of `section`, read as the game that saved them would have (`KeyMap::from_json`), and
/// a line for each that cannot be played any more: a key of the globe's for the screenshot is
/// left out, and the screenshot has the game's key if it had no other and that one is free.
fn read(section: &Value) -> (KeyMap, Vec<String>) {
    let game = bindings::keyboard();
    let mut section = section.clone();
    let mut left_out = Vec::new();
    for f in OFFERED {
        let name = f.def().key;
        // (One of the keys that belong to the game gives its function the game's, as ever.)
        let refused = |k: &Value| {
            let k = k.as_str().and_then(parse_bind)?;
            (!is_fixed(k.key) && game.refuses(k, f)).then_some(k)
        };
        let Some(keys) = section.get_mut(name).and_then(Value::as_array_mut) else {
            continue;
        };
        let out: Vec<Bind> = keys.iter().filter_map(refused).collect();
        if out.is_empty() {
            continue;
        }
        keys.retain(|k| refused(k).is_none());
        let none = keys.is_empty();
        left_out.extend(out.into_iter().map(|k| (f, k)));
        let has = |g: &str, k: Bind| {
            let keys = section.get(g).and_then(Value::as_array);
            let mut keys = keys.into_iter().flatten().filter_map(Value::as_str);
            keys.any(|s| parse_bind(s) == Some(k))
        };
        let free = |k: &Bind| !OFFERED.iter().any(|g| has(g.def().key, *k));
        // (Without its entry a function has the game's keys, with an empty one none.)
        if none && f.defaults().iter().flatten().all(free) {
            if let Some(o) = section.as_object_mut() {
                o.remove(name);
            }
        }
    }
    let mut keys = KeyMap::from_json(&section);
    let mut said = Vec::new();
    for (f, k) in left_out {
        said.push(format!(
            "controls.json: {} is another of the game's own keys and is left out for \"{}\", \
             which has: {}",
            bind_text(k),
            f.def().title,
            keys.label(f)
        ));
    }
    if OFFERED.iter().any(|f| f.driving() && keys.count(*f) == 0) {
        keys = KeyMap::default();
        said.push(
            "controls.json: its keys leave a driving control without one: the game's are used"
                .into(),
        );
    }
    (keys, said)
}

/// The keys still saved in `controls.json` under `config`, if there are any.
pub(super) fn waiting(config: &Path) -> Option<KeyMap> {
    let (_, root) = with_section(config)?;
    Some(read(&root[SECTION]).0)
}

/// A copy of `controls.json` as it is, `text`, that has been read back the same: the one there
/// is already, else a new one under a name that is free. Where it is.
fn copy_kept(config: &Path, text: &str) -> Result<PathBuf, String> {
    crate::store::keep_copy(&paths::controls_before_file(config), text)
}

/// Moves the keys saved in `controls.json` under `config` to the player's keyboard file, once;
/// what there is to say of it.
pub(super) fn move_over(config: &Path) -> Vec<String> {
    let Some((text, mut root)) = with_section(config) else {
        return Vec::new();
    };
    let file = paths::keyboard_file(config);
    let own = KEYBOARD.read_own(config);
    // (Refused: `Kind::read_player` has said so, and that these keys are the ones played.)
    if matches!(own, Some(Err(_))) {
        return Vec::new();
    }
    let has_keys = own
        .and_then(Result::ok)
        .is_some_and(|own| own.keys.is_some());
    let kept = |e: String| format!("the keys stay in controls.json for now: {e}");
    let before = match copy_kept(config, &text) {
        Ok(copy) => copy,
        Err(e) => return vec![kept(e)],
    };
    let (keys, mut said) = read(&root[SECTION]);
    let done = if has_keys {
        said.clear();
        format!(
            "the keys in {} are the ones played; those in controls.json are taken out",
            file.display()
        )
    } else if keys.is_default() {
        "controls.json: the keys in it are the game's and are taken out".to_string()
    } else {
        if let Err(e) = settings::save_keys(config, &keys) {
            said.push(kept(e));
            return said;
        }
        format!(
            "the keys saved in controls.json are in {} now",
            file.display()
        )
    };
    said.push(format!("{done} (as it was: {})", before.display()));
    root.remove(SECTION);
    let controls = paths::controls_file_in(config);
    let text = format!("{:#}\n", Value::Object(root));
    if let Err(e) = crate::store::write_whole(&controls, &text) {
        said.push(format!("cannot write {}: {e}", controls.display()));
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::device_file::edited;
    use crate::controls::settings::player_keys;
    use crate::controls::Function;
    use bevy::prelude::KeyCode as K;
    use serde_json::json;

    /// A folder of its own for the test `name`, with `keys` saved in its `controls.json`.
    fn folder(name: &str, keys: Value) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("m7-saved-keys-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("controls")).unwrap();
        let v = json!({ "version": 1, "other_tool": [1, 2], "keyboard": keys });
        std::fs::write(paths::controls_file_in(&dir), v.to_string()).unwrap();
        dir
    }

    fn text(file: &Path) -> String {
        std::fs::read_to_string(file).unwrap()
    }

    /// The camera on Z beside C, saved as the Keyboard tab did.
    fn camera_on_z() -> (KeyMap, Value) {
        let mut keys = KeyMap::default();
        keys.take_over(Function::Camera, 1, K::KeyZ).unwrap();
        let v = keys.to_json();
        (keys, v)
    }

    /// Without a keyboard file: the keys are in one after the move, `controls.json` has the rest
    /// alone, and its copy is as it was. A second start moves nothing.
    #[test]
    fn saved_keys_are_moved_once() {
        let (keys, v) = camera_on_z();
        let dir = folder("once", v);
        let [controls, before] = [
            paths::controls_file_in(&dir),
            paths::controls_before_file(&dir),
        ];
        let was = text(&controls);
        assert_eq!(player_keys(&dir), keys, "played from there until they move");
        let said = move_over(&dir);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("keyboard.json now"), "{said:?}");
        assert!(said[0].contains("controls-v1.json"), "{said:?}");
        assert_eq!(player_keys(&dir), keys);
        assert_eq!(text(&before), was);
        let left: Value = serde_json::from_str(&text(&controls)).unwrap();
        assert_eq!(left, json!({ "version": 1, "other_tool": [1, 2] }));

        let files = [paths::keyboard_file(&dir), controls.clone(), before.clone()];
        let first = files.clone().map(|f| text(&f));
        assert_eq!(move_over(&dir), Vec::<String>::new());
        assert_eq!(files.map(|f| text(&f)), first);

        // Keys saved there again by an older game: the keyboard file's go before them. The
        // first copy stays as it is, and this text has one of its own, which the line names.
        let older = json!({ "version": 1, "keyboard": { "camera": ["KeyJ"] } });
        std::fs::write(&controls, older.to_string()).unwrap();
        let said = move_over(&dir);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("controls-v1-2.json"), "{said:?}");
        assert_eq!(player_keys(&dir), keys);
        assert_eq!(text(&before), was);
        let second = dir.join("controls-v1-2.json");
        assert_eq!(text(&second), older.to_string());
        assert!(!text(&controls).contains("keyboard"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A game that ends after the keyboard file is written and before the section is taken out:
    /// the next start has the same keys, takes the section out and makes no second copy. A copy
    /// cut short is no copy: another is made.
    #[test]
    fn a_move_cut_short_is_finished_at_the_next_start() {
        let (keys, v) = camera_on_z();
        let dir = folder("cut", v);
        let controls = paths::controls_file_in(&dir);
        let was = text(&controls);
        std::fs::write(paths::controls_before_file(&dir), &was[..20]).unwrap();
        move_over(&dir);
        let copy = dir.join("controls-v1-2.json");
        assert_eq!(text(&copy), was);
        let file = text(&paths::keyboard_file(&dir));

        std::fs::write(&controls, &was).unwrap();
        assert_eq!(move_over(&dir).len(), 1);
        assert_eq!(player_keys(&dir), keys);
        assert_eq!(text(&paths::keyboard_file(&dir)), file);
        assert!(!text(&controls).contains("keyboard"));
        assert!(!dir.join("controls-v1-3.json").exists());
        assert_eq!(move_over(&dir), Vec::<String>::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What `controls.json` has beside the keys, a wheel's bindings, the wheel's settings, the
    /// force's and the gamepad's curves, is as it was after the move, and read the same.
    #[test]
    fn the_controllers_sections_stay() {
        use crate::wheel::WheelState;
        let (_, keys) = camera_on_z();
        let dir = folder("sections", json!({}));
        let controls = paths::controls_file_in(&dir);
        let mut v = json!({
            "version": 1,
            "settings": {
                "wheel_range_deg": 1080.0, "full_lock_rotation_deg": 540.0,
                "brake_gamma": 1.5, "flick_steering": false,
            },
            "devices": { "A wheel": {
                "steer": { "source": "axis:LeftStickX", "rest": 0.0, "full": 1.0 },
                "shift_up": { "source": "button:Other(65828)", "rest": 0.0, "full": 1.0 },
            } },
            "ffb": { "046d:c24f": { "enabled": true, "confirmed": true, "invert": true } },
            "response": { "gamepad": { "steer": { "curve": 0.3 } }, "devices": {} },
        });
        let others = v.clone();
        v["keyboard"] = keys;
        std::fs::write(&controls, v.to_string()).unwrap();
        let before = WheelState::load(controls.clone()).to_json();
        move_over(&dir);
        let left: Value = serde_json::from_str(&text(&controls)).unwrap();
        assert_eq!(left, others);
        assert_eq!(WheelState::load(controls).to_json(), before);
        assert_eq!(before["settings"]["wheel_range_deg"], 1080.0);
        assert!(before["devices"].get("A wheel").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A keyboard file of the first revision has figures of the player's and the game's keys of
    /// its day: the figures stay, the keys are those of `controls.json`.
    #[test]
    fn saved_keys_go_before_the_first_revisions() {
        let (keys, v) = camera_on_z();
        let dir = folder("figures", v);
        let first = edited(KEYBOARD.text, |v| {
            v["revision"] = json!(1);
            v["name"] = json!("Mine");
            v["settings"]["steer"]["return_speed"] = json!(2);
            v["layouts"]["letters"]["camera"] = json!(["Digit1"]);
        });
        let file = paths::keyboard_file(&dir);
        std::fs::write(&file, first).unwrap();
        move_over(&dir);
        let own = KEYBOARD.read_own(&dir).unwrap().unwrap();
        assert_eq!(own.settings.steer.return_speed, 2.0);
        assert_eq!(own.keys, Some(keys));
        let v: Value = serde_json::from_str(&text(&file)).unwrap();
        assert_eq!((&v["name"], &v["revision"]), (&json!("Mine"), &json!(5)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The screenshot saved on a key of the globe's: that key is left out with a line, the game's
    /// stays, and the file written is read again.
    #[test]
    fn a_screenshot_on_the_globes_keys_has_the_games() {
        for (saved, minimap, want) in [
            (json!(["Home"]), json!(["KeyU"]), vec![K::KeyI]),
            (json!(["KeyZ", "Home"]), json!(["KeyU"]), vec![K::KeyZ]),
            // (The game's I is the minimap's by then: none.)
            (json!(["PageUp"]), json!(["KeyI"]), vec![]),
        ] {
            let mut v = KeyMap::default().to_json();
            v["screenshot"] = saved.clone();
            v["minimap"] = minimap.clone();
            v["camera"] = json!(["Digit1"]);
            let dir = folder("screenshot", v);
            let said = move_over(&dir);
            assert_eq!(said.len(), 2, "{said:?}");
            assert!(said[0].contains("screenshot"), "{said:?}");
            let own = KEYBOARD
                .read_own(&dir)
                .expect("a file")
                .expect("read again");
            let keys = own.keys.expect("the player's");
            let of = |f: Function| keys.keys(f).collect::<Vec<_>>();
            assert_eq!(of(Function::Screenshot), want, "{saved}");
            assert_eq!(json!(format!("{:?}", of(Function::Minimap)[0])), minimap[0]);
            assert_eq!(of(Function::Camera), [K::Digit1]);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Keys saved on the defaults of their day get today's before they move: here every one is
    /// the game's then, and no file is made of them.
    #[test]
    fn old_defaults_are_todays_before_the_move() {
        let mut v = KeyMap::default().to_json();
        v["back_to_start"] = json!(["Backspace"]);
        v["restart_run"] = json!(["KeyY"]);
        let dir = folder("old", v.clone());
        assert_eq!(move_over(&dir).len(), 1);
        assert_eq!(player_keys(&dir), KeyMap::default());
        assert!(!paths::keyboard_file(&dir).exists());
        assert!(paths::controls_before_file(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);

        v["camera"] = json!(["KeyZ"]);
        let dir = folder("old", v);
        move_over(&dir);
        let mut want = KeyMap::default();
        want.take_over(Function::Camera, 0, K::KeyZ).unwrap();
        assert_eq!(player_keys(&dir), want);
        assert!(paths::keyboard_file(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Beside a keyboard file that is refused nothing moves: the keys are played from
    /// `controls.json` until it is mended.
    #[test]
    fn a_refused_file_waits_to_be_mended() {
        let (keys, v) = camera_on_z();
        let dir = folder("refused", v);
        let file = paths::keyboard_file(&dir);
        std::fs::write(&file, "{").unwrap();
        let was = text(&paths::controls_file_in(&dir));
        // (One line for the two files: why, and what is played.)
        let said = KEYBOARD.read_player(&dir).1.expect("refused");
        assert!(said.contains("keyboard.json"), "{said}");
        assert!(said.contains("the keys saved in controls.json"), "{said}");
        assert_eq!(move_over(&dir), Vec::<String>::new());
        assert_eq!(player_keys(&dir), keys);
        assert_eq!(text(&file), "{");
        assert_eq!(text(&paths::controls_file_in(&dir)), was);
        assert!(!paths::controls_before_file(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
