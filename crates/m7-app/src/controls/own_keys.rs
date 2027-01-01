//! The keys of a player's keyboard file as text: the file is brought to the game of the day when
//! it is read (`GameFile::bring_up`) and gets the keys played when it is saved
//! (`GameFile::write`). What the bindings of a file mean is `bindings`'s.
//!
//! A player's file is whole: its figures, its two layouts, and `fixed`, `reserved` and `variants`
//! as the game's of the day it was written. The layouts are the player's from the game's revision
//! `OWN_SINCE` on; a file made from an earlier one has the game's of its day copied in, which
//! nobody chose, and is read as having none.

use super::bindings::{Bindings, Layout, RETIRED};
use super::function::{Function, KEYBOARD_GROUPS};
use crate::controls::keymap::{bind_name, parse_bind, text_label, Bind, KeyMap};
use serde_json::{json, Value};

/// The first `revision` whose player's files have the player's own layouts.
const OWN_SINCE: f64 = 2.0;

/// Whether the layouts of `v`, a player's file, are the player's own.
pub fn are_own(v: &Value) -> bool {
    v.get("layouts").is_some_and(|l| !l.is_null()) && v["revision"].as_f64() >= Some(OWN_SINCE)
}

/// The game's own file of a keyboard, by which a player's is read and written.
pub struct GameFile {
    /// Those of `variant`.
    pub bindings: Bindings,
    pub file: Value,
    /// The variant that holds.
    pub variant: Option<&'static str>,
}

/// What was done to a player's file, in words.
#[derive(Debug, Default, PartialEq)]
pub struct Changes {
    /// The fields taken from the game's file.
    pub added: Vec<String>,
    /// A sentence for each key that is the game's own now, and for each function there no
    /// longer is.
    pub left_out: Vec<String>,
}

/// A key taken out of a player's file.
struct Lost {
    at: String,
    /// The layout it was in; none for a variant's.
    layout: Option<String>,
    function: Function,
    key: Bind,
}

impl GameFile {
    /// Brings `v`, a player's file, to this game's day, if its layouts are the player's own:
    ///
    /// - a function the game no longer has (`RETIRED`) is left out, its key free;
    /// - made from an earlier revision, a key that is the game's own now (fixed or reserved) is
    ///   left out, and its function gets the game's key if that one is free;
    /// - a function no layout names is one the file is older than: it gets the game's key if
    ///   that one is free, else none;
    /// - `fixed`, `reserved` and `variants` that are missing are the game's.
    ///
    /// A file of this revision that has a key of the game's own is left as it is, for the check
    /// to refuse.
    pub fn bring_up(&self, v: &mut Value) -> Changes {
        let mut changes = Changes::default();
        let layouts = &self.bindings.layouts;
        // (A layout that is missing, or none at all, is the check's to tell of.)
        if !are_own(v) || !layouts.iter().all(|l| v["layouts"][&l.name].is_object()) {
            return changes;
        }
        changes.left_out = retire(v);
        if v["revision"].as_f64() < self.file["revision"].as_f64() {
            for lost in self.leave_out(v) {
                let (f, mut given) = (lost.function, Vec::new());
                if let Some(name) = &lost.layout {
                    given = self.give(v, f, |l| l == name);
                    if !bound(&v["layouts"]).iter().any(|b| b.1 == f) {
                        given = self.give(v, f, |_| true);
                    }
                }
                let now = match given.first() {
                    Some((_, k)) => format!("; \"{}\" has {}", f.def().key, named(*k)),
                    None => String::new(),
                };
                changes.left_out.push(format!(
                    "{}: {} is a key of the game's own now and is left out{now}",
                    lost.at,
                    named(lost.key)
                ));
            }
        }
        for &f in KEYBOARD_GROUPS.iter().flat_map(|g| g.1.iter()) {
            let key = f.def().key;
            let has = |l: &Layout| v["layouts"][&l.name].get(key).is_some();
            if layouts.iter().any(has) {
                continue;
            }
            let given = self.give(v, f, |_| true);
            if given.is_empty() {
                let first = &layouts[0].name;
                v["layouts"][first][key] = json!([]);
                changes.added.push(format!(
                    "layouts.{first}.{key} (no key: the game's is taken)"
                ));
            }
            changes.added.extend(given.into_iter().map(|g| g.0));
        }
        for section in ["fixed", "reserved", "variants"] {
            if v.get(section).is_none_or(Value::is_null) {
                v[section] = self.file[section].clone();
                changes.added.push(section.to_string());
                if section == "variants" {
                    thin_out(v);
                }
            }
        }
        if changes != Changes::default() {
            for section in ["fixed", "reserved", "revision"] {
                v[section] = self.file[section].clone();
            }
        }
        changes
    }

    /// Puts `keys`, those played, into `v`, a player's file that is read or the game's, with the
    /// game's `fixed`, `reserved` and revision.
    ///
    /// The variant that holds in this build has them too, where it stands in place of a layout:
    /// so a key changed in a browser is the one of the next start there. The entries of another
    /// variant stay the player's, or the game's where the player had none, but for a key the
    /// layouts give to something else now.
    pub fn write(&self, v: &mut Value, keys: &KeyMap) {
        if !are_own(v) || !v["variants"].is_object() {
            v["variants"] = self.file["variants"].clone();
        }
        let played = self.bindings.with_layouts(keys.layouts());
        if let Value::Object(sections) = played.to_json() {
            for (name, section) in sections {
                v[name.as_str()] = section;
            }
        }
        v["revision"] = self.file["revision"].clone();
        let here = self.variant.map(|n| format!("/variants/{n}/layouts"));
        let here = here.and_then(|at| v.pointer_mut(&at));
        for (l, entries) in here.and_then(Value::as_object_mut).into_iter().flatten() {
            for (name, key) in entries.as_object_mut().into_iter().flatten() {
                let layout = played.layout(l);
                let k = Function::from_key(name).and_then(|f| layout?.key(f));
                *key = k.map_or(json!([]), |k| json!([named(k)]));
            }
        }
        thin_out(v);
    }

    /// Takes the keys that are the game's own out of `v`'s layouts and variants. A variant's entry
    /// left without a key goes with it: the layout's own then stands.
    fn leave_out(&self, v: &mut Value) -> Vec<Lost> {
        let mut lost = Vec::new();
        for (l, layout) in objects(v.get_mut("layouts")) {
            for (name, keys) in objects(Some(layout)) {
                let at = format!("layouts.{l}.{name}");
                self.take_out(name, keys, at, Some(l), &mut lost);
            }
        }
        for (variant, of) in objects(v.get_mut("variants")) {
            for (l, layout) in objects(of.get_mut("layouts")) {
                let Some(layout) = layout.as_object_mut() else {
                    continue;
                };
                layout.retain(|name, keys| {
                    let at = format!("variants.{variant}.layouts.{l}.{name}");
                    let before = lost.len();
                    self.take_out(name, keys, at, None, &mut lost);
                    lost.len() == before || keys.as_array().is_some_and(|k| !k.is_empty())
                });
            }
        }
        lost
    }

    /// Takes those of `keys`, the ones of the function called `name`, that are the game's own out
    /// of them, to `lost`.
    fn take_out(
        &self,
        name: &str,
        keys: &mut Value,
        at: String,
        layout: Option<&String>,
        lost: &mut Vec<Lost>,
    ) {
        let (Some(function), Some(keys)) = (Function::from_key(name), keys.as_array_mut()) else {
            return;
        };
        keys.retain(|k| {
            let key = k.as_str().and_then(parse_bind);
            let refused = key.filter(|k| self.bindings.refuses(*k, function));
            if let Some(key) = refused {
                lost.push(Lost {
                    at: at.clone(),
                    layout: layout.cloned(),
                    function,
                    key,
                });
            }
            refused.is_none()
        });
    }

    /// Gives `f` the game's key in each of `v`'s layouts `which` holds for, where the game has
    /// one and it is free. Where, and the key.
    fn give(
        &self,
        v: &mut Value,
        f: Function,
        which: impl Fn(&str) -> bool,
    ) -> Vec<(String, Bind)> {
        let mut given = Vec::new();
        for l in self.bindings.layouts.iter().filter(|l| which(&l.name)) {
            let Some(k) = l.key(f) else {
                continue;
            };
            let mut all = bound(&v["layouts"]);
            for (_, of) in v["variants"].as_object().into_iter().flatten() {
                all.extend(bound(&of["layouts"]));
            }
            if all.iter().any(|(_, g, b)| clash(f, k, *g, *b)) {
                continue;
            }
            let key = f.def().key;
            v["layouts"][&l.name][key] = json!([named(k)]);
            given.push((format!("layouts.{}.{key}", l.name), k));
        }
        given
    }
}

/// Takes the functions the game no longer has out of `v`'s layouts and variants; a sentence for
/// each entry.
fn retire(v: &mut Value) -> Vec<String> {
    let mut said = Vec::new();
    let mut out_of = |layouts: Option<&mut Value>, at: &str| {
        for (l, layout) in objects(layouts) {
            for name in RETIRED {
                if layout
                    .as_object_mut()
                    .and_then(|l| l.remove(name))
                    .is_some()
                {
                    said.push(format!(
                        "{at}.{l}.{name}: the game no longer has this and it is left out"
                    ));
                }
            }
        }
    };
    out_of(v.get_mut("layouts"), "layouts");
    for (variant, of) in objects(v.get_mut("variants")) {
        out_of(
            of.get_mut("layouts"),
            &format!("variants.{variant}.layouts"),
        );
    }
    said
}

/// Whether `f` and `g`, each with a key, cannot both have it: the same key for two that act at
/// the same time, or for one function twice.
fn clash(f: Function, k: Bind, g: Function, b: Bind) -> bool {
    k == b && (f == g || !f.shares_a_control_with(g))
}

/// A key as files name it.
fn named(k: Bind) -> String {
    bind_name(k).unwrap_or_else(|| text_label(k.key))
}

/// The entries of an object, none of anything else.
fn objects(v: Option<&mut Value>) -> impl Iterator<Item = (&String, &mut Value)> {
    v.and_then(Value::as_object_mut).into_iter().flatten()
}

/// Every key the object `layouts` gives: the layout's name, the function and the key.
fn bound(layouts: &Value) -> Vec<(String, Function, Bind)> {
    let mut out = Vec::new();
    for (l, layout) in layouts.as_object().into_iter().flatten() {
        for (name, keys) in layout.as_object().into_iter().flatten() {
            if let Some(f) = Function::from_key(name) {
                out.extend(keys_of(keys).into_iter().map(|k| (l.clone(), f, k)));
            }
        }
    }
    out
}

/// The keys of the list `v`.
fn keys_of(v: &Value) -> Vec<Bind> {
    let keys = v.as_array().into_iter().flatten();
    keys.filter_map(|k| parse_bind(k.as_str()?)).collect()
}

/// Takes the entries of `v`'s variants out whose key the layouts give to something else.
fn thin_out(v: &mut Value) {
    let layouts = bound(&v["layouts"]);
    for (_, of) in objects(v.get_mut("variants")) {
        for (l, layout) in objects(of.get_mut("layouts")) {
            let stays = |name: &String, keys: &mut Value| {
                let Some(f) = Function::from_key(name) else {
                    return true;
                };
                // (The key it stands in place of is not in its way.)
                let mut others = layouts.iter().filter(|o| !(o.0 == *l && o.1 == f));
                let keys = keys_of(keys);
                !others.any(|(_, g, b)| keys.iter().any(|k| clash(f, *k, *g, *b)))
            };
            if let Some(layout) = layout.as_object_mut() {
                layout.retain(stays);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::device_file::{edited, DeviceFile};
    use crate::controls::figures::KEYBOARD;
    use crate::controls::shaping::KeySettings;
    use crate::controls::keymap::Outcome;
    use bevy::prelude::KeyCode as K;

    /// The game's file `text` in a build with `variant`.
    fn game(text: &str, variant: Option<&'static str>) -> GameFile {
        let file = DeviceFile::open("game.json", text, "keyboard").unwrap();
        GameFile {
            bindings: Bindings::read(&file, variant).unwrap(),
            file: serde_json::from_str(text).unwrap(),
            variant,
        }
    }

    /// The keys of the file `v` read by `game`.
    fn read(v: &Value, game: &GameFile) -> KeyMap {
        let text = v.to_string();
        let file = DeviceFile::open("mine.json", &text, "keyboard").unwrap();
        let own = Bindings::read_own(&file, game.variant, &game.bindings);
        KeyMap::of(&own.unwrap_or_else(|e| panic!("{e}\n{v:#}")))
    }

    fn json_of(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    /// Keys written are read back the same, in this build's variant and in the other: a key
    /// changed in a browser, one of the variant's own there, is still there at the next start.
    #[test]
    fn keys_written_are_read_back_in_each_build() {
        for variant in [None, Some("web")] {
            let game = game(KEYBOARD.text, variant);
            let mut keys = KeyMap::of(&game.bindings);
            // (Back to the start and the restart are the ones the variant has: another key, and
            // none; Backspace goes to the camera; a function's only key is in the letters.)
            let z = keys.take_over(Function::BackToStart, 1, K::KeyZ);
            assert_eq!(z, Ok(()));
            keys.clear(Function::RestartRun, 1).unwrap();
            let back = keys.assign(Function::Camera, 1, K::Backspace);
            assert_eq!(back, Ok(Outcome::Bound));
            keys.clear(Function::ShiftUp, 0).unwrap();
            keys.clear(Function::Minimap, 0).unwrap();
            let mut v = game.file.clone();
            game.write(&mut v, &keys);
            assert_eq!(read(&v, &game), keys, "{variant:?}");
            // Whole: the game's other sections, and each function named.
            for section in ["fixed", "revision", "settings"] {
                assert_eq!(v[section], game.file[section], "{section}");
            }
            assert_eq!(v["reserved"], game.file["reserved"]);
            assert_eq!(v["layouts"]["arrows"]["minimap"], json!([]));
            assert_eq!(v["layouts"]["letters"]["shift_up"], json!(["KeyE"]));
            assert_eq!(game.bring_up(&mut v.clone()), Changes::default());
            // Written once more, over itself: the same.
            let mut again = v.clone();
            game.write(&mut again, &keys);
            assert_eq!(again, v);
        }
    }

    /// The browser's own keys, given to something else on a system of its own, are out of the
    /// variant: the file is good in every build.
    #[test]
    fn another_variants_keys_give_way() {
        let here = game(KEYBOARD.text, None);
        let mut keys = KeyMap::of(&here.bindings);
        let enter = keys.assign(Function::Camera, 1, K::Enter);
        assert_eq!(enter, Ok(Outcome::Bound));
        let mut v = here.file.clone();
        here.write(&mut v, &keys);
        let web = &v["variants"]["web"]["layouts"]["letters"];
        assert_eq!(web, &json!({ "back_to_start": ["Backspace"] }));
        assert_eq!(read(&v, &here), keys);
        let there = read(&v, &game(KEYBOARD.text, Some("web")));
        assert_eq!(there.binds(Function::RestartRun)[1], None);
        assert_eq!(there.binds(Function::Camera)[1], Some(K::Enter.into()));
    }

    /// A player's file from before a function: it has the game's key where that is free, none
    /// where it is not; sections that are missing are the game's.
    #[test]
    fn a_function_newer_than_the_file_gets_its_key_if_it_is_free() {
        let game = game(KEYBOARD.text, None);
        let older = |edit: &dyn Fn(&mut Value)| {
            let mut v = game.file.clone();
            let arrows = v["layouts"]["arrows"].as_object_mut().unwrap();
            arrows.remove("minimap").expect("the game's U");
            edit(&mut v);
            let changes = game.bring_up(&mut v);
            assert_eq!(changes.left_out, Vec::<String>::new());
            (read(&v, &game), changes.added)
        };
        let (keys, added) = older(&|_| ());
        assert_eq!(keys, KeyMap::of(&game.bindings));
        assert_eq!(added, ["layouts.arrows.minimap"]);

        let (keys, added) = older(&|v| v["layouts"]["letters"]["camera"] = json!(["KeyU"]));
        assert_eq!(keys.count(Function::Minimap), 0);
        assert_eq!(keys.binds(Function::Camera)[1], Some(K::KeyU.into()));
        assert_eq!(added.len(), 1, "{added:?}");
        assert!(added[0].starts_with("layouts.arrows.minimap (no key"));

        // (Enter is the camera's, so the browser's restart is not taken with the variants.)
        let (_, added) = older(&|v| {
            for section in ["fixed", "reserved", "variants"] {
                v.as_object_mut().unwrap().remove(section).unwrap();
            }
            v["layouts"]["letters"]["camera"] = json!(["Enter"]);
        });
        let all = ["layouts.arrows.minimap", "fixed", "reserved", "variants"];
        assert_eq!(added, all);
    }

    /// A file of the second revision, from before the course map and the lights: its keys stay the
    /// player's, the map has Cmd-F and the lights F, each unless the player gave it to something
    /// else, and the file is of today's revision.
    #[test]
    fn a_file_from_before_the_course_map_gets_its_key() {
        let game = game(KEYBOARD.text, None);
        for (minimap, map, lights) in [("KeyU", 1, 1), ("KeyF", 1, 0), ("Mod+KeyF", 0, 1)] {
            let mut v = game.file.clone();
            v["revision"] = json!(2);
            let new = ["lights", "signal_left", "signal_right", "course_map"];
            let arrows = v["layouts"]["arrows"].as_object_mut().unwrap();
            for f in new {
                arrows.remove(f).unwrap();
            }
            v["layouts"]["arrows"]["camera"] = json!(["KeyZ"]);
            v["layouts"]["arrows"]["minimap"] = json!([minimap]);
            let maps = |k: &String| k.starts_with("map_");
            v["fixed"].as_object_mut().unwrap().retain(|k, _| !maps(k));
            let changes = game.bring_up(&mut v);
            assert_eq!((changes.added.len(), changes.left_out.len()), (4, 0), "{changes:?}");
            for f in new {
                let of = format!("layouts.arrows.{f}");
                assert!(changes.added.iter().any(|a| a.starts_with(&of)), "{changes:?}");
            }
            let keys = read(&v, &game);
            assert_eq!(keys.count(Function::CourseMap), map);
            assert_eq!(keys.count(Function::Lights), lights);
            assert_eq!(keys.binds(Function::Camera)[0], Some(K::KeyZ.into()));
            assert_eq!((&v["revision"], &v["fixed"]), (&json!(5), &game.file["fixed"]));
        }
    }

    /// A file saved while the game had the frame flex view: its entry is left out, wherever it
    /// is and with or without a key, and every other key stays the player's.
    #[test]
    fn a_function_the_game_no_longer_has_is_left_out() {
        let game = game(KEYBOARD.text, None);
        let mut keys = KeyMap::of(&game.bindings);
        keys.take_over(Function::Camera, 0, K::KeyZ).unwrap();
        for flex in [json!(["KeyF"]), json!([])] {
            let mut v = game.file.clone();
            game.write(&mut v, &keys);
            let want = v.clone();
            v["layouts"]["arrows"]["frame_flex"] = flex.clone();
            v["variants"]["web"]["layouts"]["letters"]["frame_flex"] = flex;
            // (As it is, the file reads the same: the entry is no mistake.)
            assert_eq!(read(&v, &game), keys);

            let changes = game.bring_up(&mut v);
            assert_eq!(changes.added, Vec::<String>::new());
            assert_eq!(changes.left_out.len(), 2, "{changes:?}");
            assert!(changes.left_out[0].starts_with("layouts.arrows.frame_flex"));
            assert_eq!(v, want);
            assert_eq!(read(&v, &game), keys);
            assert_eq!(game.bring_up(&mut v), Changes::default());
        }
        assert!(RETIRED.iter().all(|k| Function::from_key(k).is_none()));
        // A file with a mistake besides is refused for the mistake.
        let mut v = game.file.clone();
        v["layouts"]["arrows"]["frame_flex"] = json!(["KeyF"]);
        v["layouts"]["arrows"]["camera"] = json!(["KeyG"]);
        let text = v.to_string();
        let file = DeviceFile::open("mine.json", &text, "keyboard").unwrap();
        let e = Bindings::read_own(&file, None, &game.bindings).unwrap_err();
        assert!(!e.to_string().contains("frame_flex"), "{e}");
        assert!(e.field.starts_with("layouts.arrows."), "{e}");
    }

    /// A key a later game keeps for itself: it alone is left out of a file from before, with a
    /// line; its function has the game's key there if that one is free; every other key and
    /// the figures stay. In a file of that game's own day the same key refuses the file.
    #[test]
    fn a_key_a_later_game_fixes_is_left_out() {
        let today = game(KEYBOARD.text, None);
        let mut keys = KeyMap::of(&today.bindings);
        // The camera on Z in place of C, and the letters' minimap on 1.
        keys.take_over(Function::Camera, 0, K::KeyZ).unwrap();
        keys.take_over(Function::Minimap, 1, K::Digit1).unwrap();
        let mut mine = today.file.clone();
        mine["settings"]["steer"]["return_speed"] = json!(2);
        today.write(&mut mine, &keys);

        let later = edited(KEYBOARD.text, |v| {
            v["revision"] = json!(6);
            v["fixed"]["help"] = json!(["KeyH", "F1", "KeyZ"]);
        });
        let later = game(&later, None);
        let mut v = mine.clone();
        let changes = later.bring_up(&mut v);
        assert_eq!(changes.added, Vec::<String>::new());
        let said = &changes.left_out;
        assert_eq!(said.len(), 1, "{said:?}");
        for word in ["layouts.arrows.camera: KeyZ", "\"camera\" has KeyC"] {
            assert!(said[0].contains(word), "{word}: {said:?}");
        }
        let mut want = keys.clone();
        want.take_over(Function::Camera, 0, K::KeyC).unwrap();
        assert_eq!(read(&v, &later), want);
        assert_eq!(v["revision"], json!(6));
        let figures = |v: &Value| KeySettings::from_text("mine.json", &v.to_string()).unwrap();
        assert_eq!(figures(&v), figures(&mine));
        assert_eq!(figures(&v).steer.return_speed, 2.0);

        // The game's C is the horn's, say: the camera has none.
        keys.take_over(Function::EngineSound, 1, K::KeyC).unwrap();
        let mut v = mine.clone();
        today.write(&mut v, &keys);
        let changes = later.bring_up(&mut v);
        assert_eq!(read(&v, &later).count(Function::Camera), 0);
        assert!(changes.left_out[0].ends_with("left out"), "{changes:?}");

        // Written by that later game's day, it is the player's mistake.
        let mut v = mine.clone();
        v["revision"] = json!(6);
        assert_eq!(later.bring_up(&mut v), Changes::default());
        let text = v.to_string();
        let file = DeviceFile::open("mine.json", &text, "keyboard").unwrap();
        let e = Bindings::read_own(&file, None, &later.bindings).unwrap_err();
        assert_eq!(e.field, "layouts.arrows.camera[0]");
    }

    /// A key the later game fixes that the variant holds too: out of both, in every build.
    #[test]
    fn a_key_left_out_is_out_of_the_variants_too() {
        let later = edited(KEYBOARD.text, |v| {
            v["revision"] = json!(6);
            v["reserved"] = json!(["F4-F10", "F13-F35", "Semicolon"]);
        });
        for variant in [None, Some("web")] {
            let today = game(KEYBOARD.text, variant);
            let mut keys = KeyMap::of(&today.bindings);
            keys.take_over(Function::BackToStart, 1, K::Semicolon).unwrap();
            let mut v = today.file.clone();
            today.write(&mut v, &keys);
            let later = game(&later, variant);
            let changes = later.bring_up(&mut v);
            assert!(!changes.left_out.is_empty());
            let own = read(&v, &later).binds(Function::BackToStart)[1];
            assert_ne!(own, Some(K::Semicolon.into()));
        }
    }

    /// The layouts of a file made from the first revision are the game's of its day, not the
    /// player's: nothing is added to it.
    #[test]
    fn the_first_revisions_layouts_are_not_the_players() {
        let mut v = json_of(&edited(KEYBOARD.text, |v| v["revision"] = json!(1)));
        assert!(!are_own(&v));
        v["layouts"]["arrows"].as_object_mut().unwrap().clear();
        let before = v.clone();
        let game = game(KEYBOARD.text, None);
        assert_eq!(game.bring_up(&mut v), Changes::default());
        assert_eq!(v, before);
        assert!(are_own(&game.file));
    }
}
