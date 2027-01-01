//! The bindings of a device's file in memory: which of its keys gives which function
//! (`function::Function`), in its layouts and fixed, and which keys are kept free. The form
//! is every device's; the keyboard's file is the one that has it now.
//!
//! - `layouts`: named sets of bindings, each a player's or several one player's (together
//!   they hold every driving key; one alone need not). A function has a
//!   list of keys, none or one of them; one that is not named has none.
//! - `fixed`: more keys of a function, not offered for change.
//! - `reserved`: keys kept free, one by one or a run of function keys (`"F4-F11"`).
//! - `variants`: what differs in one build. While a variant holds, its entry stands in place
//!   of the file's of the same layout and function (`variants.web.layouts.letters.reset`).
//!
//! A file is checked when it is read (`Bindings::check`), as it is by itself and with each of
//! its variants, whatever the build: a key gives one function, unless the two never act at the
//! same time. The fixed keys and the kept ones are those of the game's own file: a player's is
//! read with them in place of its own (`Bindings::read_own`).
//!
//! A key goes by its name in files (`keymap::bind_name`: `"KeyR"`, `"Mod+KeyR"`).

use super::device_file::DeviceFile;
use super::figures;
use super::function::{Function, Kind, KEYBOARD_GROUPS, NFUNCTION};
use crate::data_file::{field_name, join, key, path, FileError, Reader, Seg};
use crate::controls::keymap::{bind_name, cmd_held, parse_bind, parse_key, Bind};
use bevy::prelude::{ButtonInput, KeyCode};
use serde_json::{json, Map, Value};
use std::sync::OnceLock;

/// The variant of the files that holds in this build.
pub const VARIANT: Option<&str> = if cfg!(target_arch = "wasm32") {
    Some("web")
} else {
    None
};

/// Functions the game no longer has whose keys are in files players have saved: their entries
/// are passed over here, so that a file is refused for its real mistakes alone, and taken out
/// of a player's file when it is brought up to date (`GameFile::bring_up`). (`frame_flex` drew
/// the frame's bending enlarged.)
pub(super) const RETIRED: [&str; 1] = ["frame_flex"];

/// The layouts of a keyboard, by their names: the columns of the Keyboard tab.
pub const LAYOUTS: [&str; 2] = ["arrows", "letters"];

/// The game's own keyboard.
pub fn keyboard() -> &'static Bindings {
    static KEYBOARD: OnceLock<Bindings> = OnceLock::new();
    KEYBOARD.get_or_init(|| figures::KEYBOARD.read_game_bindings())
}

/// A named set of bindings: at most one key for a function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub name: String,
    /// By the function's place in the table.
    keys: [Option<Bind>; NFUNCTION],
}

impl Layout {
    pub fn key(&self, f: Function) -> Option<Bind> {
        self.keys[f.idx()]
    }

    /// Gives `f` the key `k` in place of the one it has, or none.
    pub fn set(&mut self, f: Function, k: Option<Bind>) {
        self.keys[f.idx()] = k;
    }
}

/// The bindings of a device's file.
#[derive(Clone, Debug, PartialEq)]
pub struct Bindings {
    /// In the file's order.
    pub layouts: Vec<Layout>,
    /// In the table's order.
    fixed: Vec<(Function, Vec<Bind>)>,
    /// Each as it is written, and the keys it stands for.
    reserved: Vec<(String, Vec<KeyCode>)>,
}

/// A function's keys as the file has them, and where.
struct Entry {
    at: Vec<Seg>,
    function: Function,
    keys: Vec<Bind>,
}

impl Entry {
    /// Where its key `i` is.
    fn key_at(&self, i: usize) -> Vec<Seg> {
        join(&self.at, Seg::Idx(i))
    }
}

/// A key as files name it.
fn file_name(b: Bind) -> String {
    bind_name(b).unwrap_or_default()
}

/// The entries of each of a file's layouts, by its name.
type Entries<'a> = Vec<(&'a str, Vec<&'a Entry>)>;

/// The layouts of a file and of its variants, as they are written.
struct Written {
    layouts: Vec<(String, Vec<Entry>)>,
    /// A variant's name, and what it has in place of the layouts': the layout by its place.
    variants: Vec<(String, Vec<(usize, Entry)>)>,
}

impl Written {
    fn read(file: &DeviceFile) -> Result<Written, FileError> {
        let (r, root) = file.json();
        let at = path("layouts");
        let mut layouts = Vec::new();
        for (name, v) in r.entries(r.get(root, &[], "layouts")?, &at)? {
            layouts.push((name.to_string(), entries(&r, v, &join(&at, key(name)))?));
        }
        let variants = variants(&r, root, &layouts)?;
        Ok(Written { layouts, variants })
    }

    /// The layouts' entries with those of `variant`, if the file has it, in place of their own.
    fn varied(&self, variant: Option<&str>) -> Entries<'_> {
        let mut layouts: Entries = Vec::new();
        for (name, entries) in &self.layouts {
            layouts.push((name.as_str(), entries.iter().collect()));
        }
        let of = self.variants.iter().find(|v| Some(v.0.as_str()) == variant);
        for (i, e) in of.into_iter().flat_map(|v| v.1.iter()) {
            let own = &mut layouts[*i].1;
            own.retain(|o| o.function != e.function);
            own.push(e);
        }
        layouts
    }

    /// The bindings with the entries of `variant`, `fixed` and `reserved` being the file's or
    /// the game's; checked, without a variant and with each the file has.
    fn bindings(
        &self,
        r: &Reader,
        variant: Option<&str>,
        fixed: &[Entry],
        reserved: Vec<(String, Vec<KeyCode>)>,
    ) -> Result<Bindings, FileError> {
        let mut b = Bindings {
            layouts: Vec::new(),
            fixed: fixed.iter().map(|e| (e.function, e.keys.clone())).collect(),
            reserved,
        };
        let names = self.variants.iter().map(|v| Some(v.0.as_str()));
        // (The one that holds last: it is what is given back.)
        let all = [None].into_iter().chain(names).chain([variant]);
        for variant in all {
            let entries = self.varied(variant);
            b.layouts = entries.iter().map(|(n, es)| layout(n, es)).collect();
            b.check(r, &entries, fixed)?;
        }
        Ok(b)
    }
}

impl Bindings {
    /// The bindings of `file`, checked, with those of its `variant` in place of its own.
    pub fn read(file: &DeviceFile, variant: Option<&str>) -> Result<Bindings, FileError> {
        let written = Written::read(file)?;
        let (r, root) = file.json();
        let mut fixed = entries(&r, r.get(root, &[], "fixed")?, &path("fixed"))?;
        fixed.sort_by_key(|e| e.function.idx());
        let at = path("reserved");
        let mut reserved = Vec::new();
        let kept = r.texts(r.get(root, &[], "reserved")?, &at)?;
        for (i, k) in kept.into_iter().enumerate() {
            let keys = run(k).ok_or_else(|| {
                let what = format!("\"{k}\" is not a key the game knows, nor a run (\"F4-F11\")");
                r.err(&join(&at, Seg::Idx(i)), what)
            })?;
            reserved.push((k.to_string(), keys));
        }
        written.bindings(&r, variant, &fixed, reserved)
    }

    /// The bindings of a player's own `file`, as `read` has them, for a device whose file of the
    /// game's has `game`: with layouts of the same names, and the game's fixed and reserved
    /// keys, whatever the file says of its own.
    pub fn read_own(
        file: &DeviceFile,
        variant: Option<&str>,
        game: &Bindings,
    ) -> Result<Bindings, FileError> {
        let (r, _) = file.json();
        let own = Written::read(file)?;
        let names: Vec<String> = game
            .layouts
            .iter()
            .map(|l| format!("\"{}\"", l.name))
            .collect();
        let names = names.join(" and ");
        if let Some((l, _)) = own.layouts.iter().find(|l| game.layout(&l.0).is_none()) {
            let what = format!("\"{l}\" is not a layout of the game: they are {names}");
            return Err(r.err(&join(&path("layouts"), key(l)), what));
        }
        let missing = |l: &&Layout| !own.layouts.iter().any(|o| o.0 == l.name);
        if let Some(l) = game.layouts.iter().find(missing) {
            let what = format!("the layout \"{}\" is missing: they are {names}", l.name);
            return Err(r.err(&path("layouts"), what));
        }
        let fixed: Vec<Entry> = game
            .fixed
            .iter()
            .map(|(f, keys)| Entry {
                at: join(&path("fixed"), key(f.def().key)),
                function: *f,
                keys: keys.clone(),
            })
            .collect();
        own.bindings(&r, variant, &fixed, game.reserved.clone())
    }

    /// Whether these can be played, `layouts` and `fixed` being where the file has them. The
    /// first that breaks a rule is refused by its field, with the function and the key.
    fn check(
        &self,
        r: &Reader,
        layouts: &[(&str, Vec<&Entry>)],
        fixed: &[Entry],
    ) -> Result<(), FileError> {
        let bound = || {
            layouts
                .iter()
                .flat_map(|(_, entries)| entries.iter().copied())
        };
        for e in bound() {
            let name = e.function.def().key;
            if !KEYBOARD_GROUPS.iter().any(|g| g.1.contains(&e.function)) {
                let what = format!("the keys of \"{name}\" are not offered for change");
                return Err(r.err(&e.at, what));
            }
            if let Some(second) = e.keys.get(1) {
                let what = format!(
                    "a layout has one key for a function; {} is a second for \"{name}\"",
                    file_name(*second)
                );
                return Err(r.err(&e.key_at(1), what));
            }
        }
        // (Driving is on the layouts' keys, which can be changed; and a key is up or down, not
        // a position.)
        for e in fixed {
            let d = e.function.def();
            let refused = if d.when.driving_only() {
                "acts only while driving: its keys are a layout's"
            } else if !matches!(d.kind, Kind::Held | Kind::Press) {
                "takes a position or a choice, which a key does not give"
            } else {
                continue;
            };
            return Err(r.err(&e.at, format!("\"{}\" {refused}", d.key)));
        }
        // (The replay goes by the keys alone, and a held one steps on without the modifier.)
        for e in fixed.iter().filter(|e| e.function.is_the_replays()) {
            if let Some(i) = e.keys.iter().position(|k| k.cmd) {
                let (k, name) = (file_name(e.keys[i]), e.function.def().key);
                let what =
                    format!("{k} cannot be a key of \"{name}\": the replay's have no \"Mod+\"");
                return Err(r.err(&e.key_at(i), what));
            }
        }
        // (The fixed keys first: of two that clash, the one that can be changed is refused.)
        let mut taken: Vec<(Bind, &Entry, bool)> = Vec::new();
        let all = fixed.iter().map(|e| (e, true));
        for (e, is_fixed) in all.chain(bound().map(|e| (e, false))) {
            let name = e.function.def().key;
            for (i, &k) in e.keys.iter().enumerate() {
                let key = file_name(k);
                let refused = |why: String| {
                    let what = format!("{key} cannot be a key of \"{name}\": {why}");
                    Err(r.err(&e.key_at(i), what))
                };
                if self.is_reserved(k.key) {
                    return refused("it is reserved".into());
                }
                if let Some(f) = self.always_fixed(k.key).filter(|_| !is_fixed) {
                    return refused(format!("it is fixed for \"{}\"", f.def().key));
                }
                let clash = taken.iter().find(|(b, o, fixed)| {
                    let alike = *fixed && !o.function.both_the_maps(e.function);
                    let same = if alike { answers(*b, k) } else { *b == k };
                    same && !o.function.shares_a_control_with(e.function)
                });
                if let Some((_, o, _)) = clash {
                    let (has, at) = (o.function.def().key, field_name(&o.at));
                    let why = if o.function == e.function {
                        format!("it is its key in another layout already ({at})")
                    } else {
                        format!("it is one of \"{has}\" already ({at})")
                    };
                    return refused(why);
                }
                taken.push((k, e, is_fixed));
            }
        }
        for f in Function::ALL.into_iter().filter(|f| f.driving()) {
            if self.layouts.iter().all(|l| l.key(f).is_none()) {
                let what = format!("\"{}\" needs a key in one of the layouts", f.def().key);
                return Err(r.err(&path("layouts"), what));
            }
        }
        Ok(())
    }

    fn is_reserved(&self, k: KeyCode) -> bool {
        self.reserved.iter().any(|r| r.1.contains(&k))
    }

    /// The function `k` is fixed for, alone or with the command modifier, if that one acts
    /// always: no layout has the key.
    pub fn always_fixed(&self, k: KeyCode) -> Option<Function> {
        let mut always = self.fixed.iter().filter(|(f, _)| f.acts_always());
        always
            .find(|(_, keys)| keys.iter().any(|b| b.key == k))
            .map(|(f, _)| *f)
    }

    /// Whether `k` is kept from the layouts: reserved, or fixed for a function that acts
    /// always.
    pub fn keeps(&self, k: KeyCode) -> bool {
        self.is_reserved(k) || self.always_fixed(k).is_some()
    }

    /// Whether `k` cannot be given to `f`: it is kept, or has a `holder`.
    pub fn refuses(&self, k: Bind, f: Function) -> bool {
        self.keeps(k.key) || self.holder(k, f).is_some()
    }

    /// The function `k` is fixed for that acts at the same time as `f` (the screenshot is taken
    /// over the globe too, whose Home is its own).
    pub fn holder(&self, k: Bind, f: Function) -> Option<Function> {
        let mut clashing = self
            .fixed
            .iter()
            .filter(|(g, keys)| keys.iter().any(|b| answers(*b, k)) && !g.shares_a_control_with(f));
        clashing.next().map(|(g, _)| *g)
    }

    /// Whether `k` is fixed for a function of the replay's.
    pub fn works_the_replay(&self, k: KeyCode) -> bool {
        let mut replay = self.fixed.iter().filter(|(f, _)| f.is_the_replays());
        replay.any(|(_, keys)| keys.contains(&k.into()))
    }

    /// The keys fixed for `f`.
    pub fn fixed(&self, f: Function) -> &[Bind] {
        let of_f = self.fixed.iter().find(|(g, _)| *g == f);
        of_f.map_or(&[], |(_, keys)| keys.as_slice())
    }

    /// The keys kept free for nobody, as the file has them (`"F4-F11"`).
    pub fn reserved(&self) -> impl Iterator<Item = &str> {
        self.reserved.iter().map(|r| r.0.as_str())
    }

    /// Whether a key fixed for `f` was pressed in this frame. (One without the command modifier
    /// counts with it too: Cmd-Esc is Esc.)
    pub fn fixed_pressed(&self, input: &ButtonInput<KeyCode>, f: Function) -> bool {
        let pressed = |b: &Bind| input.just_pressed(b.key) && (!b.cmd || cmd_held(input));
        self.fixed(f).iter().any(pressed)
    }

    /// Whether a key fixed for `f` is held, as `fixed_pressed`.
    pub fn fixed_held(&self, input: &ButtonInput<KeyCode>, f: Function) -> bool {
        let held = |b: &Bind| input.pressed(b.key) && (!b.cmd || cmd_held(input));
        self.fixed(f).iter().any(held)
    }

    /// The layout called `name`.
    pub fn layout(&self, name: &str) -> Option<&Layout> {
        self.layouts.iter().find(|l| l.name == name)
    }

    /// The same fixed and reserved keys with other `layouts`.
    pub fn with_layouts(&self, layouts: &[Layout]) -> Bindings {
        Bindings {
            layouts: layouts.to_vec(),
            ..self.clone()
        }
    }

    /// The sections `layouts`, `fixed` and `reserved` as a file has them. (A variant's
    /// entries read in are written as the file's own.) A function without a key is named in the
    /// first layout, with none.
    pub fn to_json(&self) -> Value {
        let list = |keys: &[Bind]| -> Value { keys.iter().copied().map(file_name).collect() };
        let mut layouts = Map::new();
        for l in &self.layouts {
            let bound = Function::ALL
                .into_iter()
                .filter_map(|f| Some((f, l.key(f)?)));
            let of: Map<String, Value> = bound
                .map(|(f, k)| (f.def().key.to_string(), list(&[k])))
                .collect();
            layouts.insert(l.name.clone(), Value::Object(of));
        }
        if let Some(first) = self.layouts.first() {
            let without = |f: &&Function| self.layouts.iter().all(|l| l.key(**f).is_none());
            let offered = KEYBOARD_GROUPS.iter().flat_map(|g| g.1.iter());
            for f in offered.filter(without) {
                layouts[&first.name][f.def().key] = json!([]);
            }
        }
        let fixed: Map<String, Value> = self
            .fixed
            .iter()
            .map(|(f, keys)| (f.def().key.to_string(), list(keys)))
            .collect();
        let reserved: Vec<&str> = self.reserved.iter().map(|r| r.0.as_str()).collect();
        json!({ "layouts": layouts, "fixed": fixed, "reserved": reserved })
    }
}

/// The functions of the object at `at`, each with its keys, in the file's order (without those
/// of `RETIRED`).
fn entries(r: &Reader, v: &Value, at: &[Seg]) -> Result<Vec<Entry>, FileError> {
    let mut out = Vec::new();
    for (name, list) in r.entries(v, at)? {
        if RETIRED.contains(&name) {
            continue;
        }
        let at = join(at, key(name));
        let function = Function::from_key(name)
            .ok_or_else(|| r.err(&at, format!("\"{name}\" is not a function of the game")))?;
        let mut keys = Vec::new();
        for (i, k) in r.texts(list, &at)?.into_iter().enumerate() {
            let bind = parse_bind(k).ok_or_else(|| {
                let what = format!("\"{k}\", for \"{name}\", is not a key the game knows");
                r.err(&join(&at, Seg::Idx(i)), what)
            })?;
            keys.push(bind);
        }
        out.push(Entry { at, function, keys });
    }
    Ok(out)
}

/// The file's variants: of each its name and its entries, each with its place in `layouts`.
fn variants(
    r: &Reader,
    root: &Value,
    layouts: &[(String, Vec<Entry>)],
) -> Result<Vec<(String, Vec<(usize, Entry)>)>, FileError> {
    let at = path("variants");
    let mut out = Vec::new();
    let Some(variants) = r.opt(root, "variants") else {
        return Ok(out);
    };
    for (name, v) in r.entries(variants, &at)? {
        let at = join(&at, key(name));
        let mut of = Vec::new();
        for (section, v) in r.entries(v, &at)? {
            let at = join(&at, key(section));
            if section != "layouts" {
                let what = format!("a variant has \"layouts\" alone, not \"{section}\"");
                return Err(r.err(&at, what));
            }
            for (l, v) in r.entries(v, &at)? {
                let at = join(&at, key(l));
                let Some(i) = layouts.iter().position(|o| o.0 == l) else {
                    return Err(r.err(&at, format!("the file has no layout \"{l}\"")));
                };
                of.extend(entries(r, v, &at)?.into_iter().map(|e| (i, e)));
            }
        }
        out.push((name.to_string(), of));
    }
    Ok(out)
}

/// Whether pressing `k` gives the function `fixed` is fixed for: one without the command modifier
/// counts with it too (`Bindings::fixed_pressed`).
fn answers(fixed: Bind, k: Bind) -> bool {
    fixed.key == k.key && (!fixed.cmd || k.cmd)
}

fn layout(name: &str, entries: &[&Entry]) -> Layout {
    let mut keys = [None; NFUNCTION];
    for e in entries {
        keys[e.function.idx()] = e.keys.first().copied();
    }
    Layout {
        name: name.to_string(),
        keys,
    }
}

/// The keys `s` stands for: one by its name, or a run of function keys (`F4-F11`).
fn run(s: &str) -> Option<Vec<KeyCode>> {
    let Some((from, to)) = s.split_once('-') else {
        return parse_key(s).map(|k| vec![k]);
    };
    let number = |s: &str| -> Option<u32> { s.strip_prefix('F')?.parse().ok() };
    let (from, to) = (number(from)?, number(to)?);
    if from >= to {
        return None;
    }
    (from..=to).map(|n| parse_key(&format!("F{n}"))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::device_file::edited;
    use crate::controls::figures::KEYBOARD;
    use crate::controls::settings::KEYBOARD_FIXTURE;
    use KeyCode as K;

    /// A file of the form with little in it, its layouts not in the order of their names.
    const FILE: &str = r#"{
  "format": 2,
  "revision": 1,
  "kind": "keyboard",
  "name": "Mine",
  "layouts": {
    "right": {
      "throttle": ["ArrowUp"],
      "brake": ["ArrowDown"],
      "steer_left": ["ArrowLeft"],
      "steer_right": ["ArrowRight"],
      "reset": ["KeyR"],
      "back_to_start": ["Mod+KeyR"]
    },
    "left": {
      "throttle": ["KeyW"],
      "reset": []
    }
  },
  "fixed": {
    "quit": ["Escape"],
    "help": ["KeyH", "F1"],
    "replay_faster": ["ArrowUp"]
  },
  "reserved": ["F4-F11", "KeyZ"],
  "variants": {
    "web": { "layouts": { "left": { "back_to_start": ["Backspace"], "throttle": ["KeyE"] } } }
  }
}"#;

    fn read(text: &str, variant: Option<&str>) -> Result<Bindings, FileError> {
        Bindings::read(&DeviceFile::open("f.json", text, "keyboard")?, variant)
    }

    #[test]
    fn a_files_bindings_are_read() {
        let b = read(FILE, None).unwrap();
        let names: Vec<&str> = b.layouts.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["right", "left"], "in the file's order");
        let [right, left] = ["right", "left"].map(|n| b.layout(n).unwrap());
        assert_eq!(right.key(Function::Throttle), Some(K::ArrowUp.into()));
        assert_eq!(left.key(Function::Throttle), Some(K::KeyW.into()));
        assert_eq!(right.key(Function::Reset), Some(K::KeyR.into()));
        assert_eq!(right.key(Function::BackToStart), Some(Bind::cmd(K::KeyR)));
        assert_eq!(left.key(Function::Reset), None, "an empty list");
        assert_eq!(left.key(Function::Brake), None, "not named");
        assert_eq!(b.layout("middle"), None);
        assert_eq!(
            b.fixed[0],
            (Function::Help, vec![Bind::key(K::KeyH), Bind::key(K::F1)])
        );
        let kept: Vec<K> = b.reserved.iter().flat_map(|r| r.1.clone()).collect();
        assert_eq!(kept.len(), 9);
        assert_eq!((kept[0], kept[7], kept[8]), (K::F4, K::F11, K::KeyZ));
    }

    /// A variant's entry stands in place of the same layout's and function's; one the file
    /// does not have changes nothing.
    #[test]
    fn a_variant_stands_in_place() {
        let (plain, web) = (read(FILE, None).unwrap(), read(FILE, Some("web")).unwrap());
        let left = web.layout("left").unwrap();
        assert_eq!(left.key(Function::BackToStart), Some(K::Backspace.into()));
        assert_eq!(left.key(Function::Throttle), Some(K::KeyE.into()));
        assert_eq!(web.layout("right"), plain.layout("right"));
        assert_eq!(read(FILE, Some("other")), Ok(plain));
    }

    #[test]
    fn written_and_read_again_they_are_the_same() {
        for variant in [None, Some("web")] {
            let b = read(FILE, variant).unwrap();
            let text = edited(FILE, |v| {
                let own = b.to_json();
                for k in ["layouts", "fixed", "reserved"] {
                    v[k] = own[k].clone();
                }
            });
            let again = read(&text, None).unwrap();
            // (JSON written by the game has its names in order, so the layouts change places.)
            assert_eq!(again.layouts.len(), b.layouts.len());
            for l in &b.layouts {
                assert_eq!(again.layout(&l.name), Some(l));
            }
            assert_eq!((again.fixed, again.reserved), (b.fixed, b.reserved));
        }
    }

    /// `FILE` with an edit is refused at `field`, on the line that has `on`, in words that
    /// have each of `says`.
    fn refused(
        edit: impl Fn(&mut Value),
        variant: Option<&str>,
        field: &str,
        on: &str,
        says: &[&str],
    ) {
        let text = edited(FILE, edit);
        let e = read(&text, variant).expect_err(field);
        assert_eq!(
            (e.file.as_str(), e.field.as_str()),
            ("f.json", field),
            "{e}"
        );
        let line = text.lines().nth(e.line - 1).unwrap();
        assert!(line.contains(on), "line {}: {line}: {e}", e.line);
        for s in says {
            assert!(e.what.contains(s), "{s}: {e}");
        }
    }

    #[test]
    fn what_cannot_be_read_is_refused_with_its_place() {
        refused(
            |v| v["layouts"]["left"]["fly"] = json!(["KeyF"]),
            None,
            "layouts.left.fly",
            "\"fly\"",
            &["\"fly\" is not a function"],
        );
        refused(
            |v| v["layouts"]["left"]["camera"] = json!(["Key"]),
            None,
            "layouts.left.camera[0]",
            "\"Key\"",
            &["\"Key\", for \"camera\", is not a key"],
        );
        refused(
            |v| v["fixed"]["help"] = json!("KeyH"),
            None,
            "fixed.help",
            "\"help\"",
            &["a list"],
        );
        for run in ["F11-F4", "F4-F40", "F4-KeyZ", "Bogus"] {
            refused(
                |v| v["reserved"][1] = json!(run),
                None,
                "reserved[1]",
                run,
                &[run],
            );
        }
        refused(
            |v| v["variants"]["web"]["layouts"]["middle"] = json!({}),
            Some("web"),
            "variants.web.layouts.middle",
            "\"middle\"",
            &["no layout \"middle\""],
        );
        for section in ["layouts", "fixed", "reserved"] {
            let gone = |v: &mut Value| {
                v.as_object_mut().unwrap().remove(section);
            };
            refused(gone, None, "", "{", &[section, "missing"]);
        }
    }

    /// Each rule of the check, broken by one edit.
    #[test]
    fn what_cannot_be_played_is_refused_with_its_place() {
        refused(
            |v| v["layouts"]["left"]["help"] = json!(["KeyJ"]),
            None,
            "layouts.left.help",
            "\"help\"",
            &["\"help\"", "not offered"],
        );
        refused(
            |v| v["layouts"]["right"]["camera"] = json!(["KeyC", "KeyV"]),
            None,
            "layouts.right.camera[1]",
            "\"KeyV\"",
            &["one key", "KeyV", "\"camera\""],
        );
        // (In one layout, in the two, in the variant.)
        refused(
            |v| v["layouts"]["left"]["camera"] = json!(["KeyW"]),
            None,
            "layouts.left.throttle[0]",
            "\"KeyW\"",
            &[
                "KeyW",
                "\"throttle\"",
                "\"camera\" already (layouts.left.camera)",
            ],
        );
        refused(
            |v| v["layouts"]["right"]["camera"] = json!(["KeyW"]),
            None,
            "layouts.right.camera[0]",
            "\"KeyW\"",
            &["KeyW", "\"camera\"", "\"throttle\" already"],
        );
        // (In every build, not the variant's alone.)
        for variant in [None, Some("web"), Some("other")] {
            refused(
                |v| v["variants"]["web"]["layouts"]["left"]["camera"] = json!(["Backspace"]),
                variant,
                "variants.web.layouts.left.camera[0]",
                "\"Backspace\"",
                &["Backspace", "\"camera\"", "\"back_to_start\" already"],
            );
        }
        refused(
            |v| v["fixed"]["replay_faster"] = json!(["ArrowUp", "Mod+KeyU"]),
            None,
            "fixed.replay_faster[1]",
            "\"Mod+KeyU\"",
            &["Mod+KeyU", "\"replay_faster\"", "no \"Mod+\""],
        );
        for k in ["F5", "Mod+KeyZ"] {
            refused(
                |v| v["layouts"]["left"]["camera"] = json!([k]),
                None,
                "layouts.left.camera[0]",
                k,
                &[k, "\"camera\"", "reserved"],
            );
        }
        refused(
            |v| v["fixed"]["telemetry"] = json!(["F5"]),
            None,
            "fixed.telemetry[0]",
            "\"F5\"",
            &["F5", "\"telemetry\"", "reserved"],
        );
        for k in ["KeyH", "Mod+KeyH"] {
            refused(
                |v| v["layouts"]["left"]["camera"] = json!([k]),
                None,
                "layouts.left.camera[0]",
                k,
                &[k, "\"camera\"", "fixed for \"help\""],
            );
        }
        // (A fixed key counts with the command modifier too.)
        for k in ["Home", "Mod+Home"] {
            refused(
                |v| {
                    v["fixed"]["globe_next_area"] = json!(["Home"]);
                    v["layouts"]["left"]["screenshot"] = json!([k]);
                },
                None,
                "layouts.left.screenshot[0]",
                k,
                &[k, "\"screenshot\"", "\"globe_next_area\" already"],
            );
        }
        refused(
            |v| v["layouts"]["right"]["brake"] = json!([]),
            None,
            "layouts",
            "\"layouts\"",
            &["\"brake\" needs a key"],
        );
    }

    /// A function twice in one layout, a variant that is none, a function a fixed key cannot
    /// give: each refused by its place, whatever the build.
    #[test]
    fn what_a_file_cannot_have_is_refused_with_its_place() {
        let twice = FILE.replace(
            "\"throttle\": [\"KeyW\"],",
            "\"throttle\": [\"KeyW\"],\n      \"throttle\": [\"KeyJ\"],",
        );
        let e = read(&twice, None).unwrap_err();
        assert_eq!(e.field, "layouts.left.throttle");
        assert!(twice.lines().nth(e.line - 1).unwrap().contains("KeyJ"));
        assert!(e.what.contains("second time"), "{e}");

        let web = |v: Value| move |f: &mut Value| f["variants"]["web"] = v.clone();
        for variant in [None, Some("web")] {
            refused(
                |v| v["variants"] = json!("web"),
                variant,
                "variants",
                "\"variants\"",
                &["an object"],
            );
            refused(
                web(json!(["layouts"])),
                variant,
                "variants.web",
                "\"web\"",
                &["an object"],
            );
            refused(
                web(json!({ "layout": {} })),
                variant,
                "variants.web.layout",
                "\"layout\"",
                &["\"layouts\" alone"],
            );
            refused(
                web(json!({ "layouts": { "left": { "fly": ["KeyF"] } } })),
                variant,
                "variants.web.layouts.left.fly",
                "\"fly\"",
                &["\"fly\" is not a function"],
            );
        }
        for (f, why) in [
            ("steer", "while driving"),
            ("throttle", "while driving"),
            ("handbrake", "while driving"),
            ("reset", "while driving"),
            ("replay_seek", "a position"),
            ("choose_car", "a choice"),
        ] {
            refused(
                |v| v["fixed"][f] = json!(["KeyJ"]),
                None,
                &format!("fixed.{f}"),
                &format!("\"{f}\""),
                &[f, why],
            );
        }
    }

    /// A player's file is judged by the game's fixed and reserved keys, whatever it says of
    /// them, and has the game's layouts.
    #[test]
    fn a_players_file_is_judged_by_the_games_keys() {
        let own = |edit: &dyn Fn(&mut Value)| {
            let text = edited(KEYBOARD.text, |v| edit(v));
            let file = DeviceFile::open("mine.json", &text, "keyboard").unwrap();
            let read = Bindings::read_own(&file, None, keyboard());
            (text.clone(), read)
        };
        let refused = |edit: &dyn Fn(&mut Value), field: &str, on: &str, says: &[&str]| {
            let (text, read) = own(edit);
            let e = read.unwrap_err();
            assert_eq!((e.file.as_str(), e.field.as_str()), ("mine.json", field));
            let line = text.lines().nth(e.line - 1).unwrap();
            assert!(line.contains(on), "line {}: {line}: {e}", e.line);
            for s in says {
                assert!(e.what.contains(s), "{s}: {e}");
            }
        };
        assert!(own(&|_| ()).1.is_ok());
        let (_, moved) = own(&|v| v["layouts"]["arrows"]["camera"] = json!(["KeyZ"]));
        let moved = moved.unwrap();
        let camera = moved.layout("arrows").unwrap().key(Function::Camera);
        assert_eq!(camera, Some(K::KeyZ.into()));
        refused(
            &|v| {
                v["fixed"] = json!({});
                v["layouts"]["arrows"]["camera"] = json!(["KeyH"]);
            },
            "layouts.arrows.camera[0]",
            "\"KeyH\"",
            &["KeyH", "\"camera\"", "fixed for \"help\""],
        );
        refused(
            &|v| {
                v["reserved"] = json!([]);
                v["layouts"]["letters"]["camera"] = json!(["F5"]);
            },
            "layouts.letters.camera[0]",
            "\"F5\"",
            &["F5", "\"camera\"", "reserved"],
        );
        refused(
            &|v| {
                let mine = v["layouts"]["letters"].take();
                v["layouts"].as_object_mut().unwrap().remove("letters");
                v["variants"] = json!({});
                v["layouts"]["left"] = mine;
            },
            "layouts.left",
            "\"left\"",
            &["\"left\" is not a layout", "\"arrows\" and \"letters\""],
        );
        refused(
            &|v| {
                v["layouts"].as_object_mut().unwrap().remove("letters");
                v["variants"] = json!({});
            },
            "layouts",
            "\"layouts\"",
            &["\"letters\" is missing"],
        );
    }

    /// Two functions on one key where only one of them acts, and a key with the command
    /// modifier beside the same without it.
    #[test]
    fn functions_that_never_meet_share_a_key() {
        let shared = edited(FILE, |v| {
            v["layouts"]["right"]["handbrake"] = json!(["Space"]);
            v["layouts"]["right"]["camera"] = json!(["Home"]);
            v["layouts"]["left"]["pause"] = json!(["Mod+Space"]);
            v["layouts"]["left"]["restart_run"] = json!(["Enter"]);
            v["fixed"]["replay_play"] = json!(["Space"]);
            v["fixed"]["replay_first"] = json!(["Home"]);
            v["fixed"]["globe_next_area"] = json!(["Home"]);
            v["fixed"]["globe_pan_north"] = json!(["ArrowUp"]);
            v["fixed"]["globe_drive"] = json!(["Enter"]);
            v["fixed"]["accept"] = json!(["Enter"]);
            v["fixed"]["up"] = json!(["ArrowUp"]);
            v["fixed"]["back"] = json!(["Escape"]);
        });
        assert_eq!(read(&shared, None).err(), None);
        // (Both of the replay's: one key cannot be both.)
        let clash = edited(&shared, |v| v["fixed"]["replay_last"] = json!(["Home"]));
        assert_eq!(
            read(&clash, None).unwrap_err().field,
            "fixed.replay_last[0]"
        );
    }

    /// A fixed key gives its function whatever else is held, once for a press; one with the
    /// command modifier asks for it.
    #[test]
    fn a_fixed_key_gives_its_function() {
        let text = edited(FILE, |v| v["fixed"]["telemetry"] = json!(["Mod+KeyT"]));
        let b = read(&text, None).unwrap();
        assert_eq!(b.fixed(Function::Quit), [Bind::key(K::Escape)]);
        assert!(b.fixed(Function::Drawer).is_empty());
        let cmd = crate::controls::keymap::cmd_keys()[0];
        let mut input = ButtonInput::<K>::default();
        input.press(cmd);
        input.press(K::F1);
        assert!(b.fixed_pressed(&input, Function::Help));
        assert!(b.fixed_held(&input, Function::Help));
        assert!(!b.fixed_pressed(&input, Function::Quit));
        input.press(K::KeyT);
        assert!(b.fixed_pressed(&input, Function::Telemetry));
        input.clear();
        assert!(!b.fixed_pressed(&input, Function::Help), "held on");
        assert!(b.fixed_held(&input, Function::Help));
        input.release(cmd);
        assert!(!b.fixed_held(&input, Function::Telemetry), "T alone");
    }

    /// The game's fixed keys and the frozen file's, by function, and its reserved ones, with the
    /// revision they are of: players' files from before it are read by what has changed since
    /// (`GameFile::bring_up`), so a change here raises it.
    #[test]
    fn the_games_fixed_keys_are_the_approved_ones() {
        use Function as F;
        let approved: &[(F, &[K])] = &[
            (F::Screenshot, &[K::F12]),
            (F::Help, &[K::KeyH, K::F1]),
            (F::Drawer, &[K::Tab]),
            (F::ControllerTab, &[K::F2]),
            (F::Telemetry, &[K::F3]),
            (F::FullScreen, &[K::F11]),
            (F::Quit, &[K::Escape]),
            (F::Accept, &[K::Enter, K::NumpadEnter]),
            (F::Back, &[K::Escape]),
            (F::Up, &[K::ArrowUp]),
            (F::Down, &[K::ArrowDown]),
            (F::Left, &[K::ArrowLeft]),
            (F::Right, &[K::ArrowRight]),
            (F::SwitchTable, &[K::Space]),
            (F::ReplayPlay, &[K::Space]),
            (F::ReplayBack, &[K::ArrowLeft]),
            (F::ReplayForward, &[K::ArrowRight]),
            (F::ReplayPrevSlide, &[K::BracketLeft]),
            (F::ReplayNextSlide, &[K::BracketRight]),
            (F::ReplayFaster, &[K::ArrowUp]),
            (F::ReplaySlower, &[K::ArrowDown]),
            (F::ReplayFirst, &[K::Home]),
            (F::ReplayLast, &[K::End]),
            (F::GlobePanWest, &[K::ArrowLeft]),
            (F::GlobePanEast, &[K::ArrowRight]),
            (F::GlobePanNorth, &[K::ArrowUp]),
            (F::GlobePanSouth, &[K::ArrowDown]),
            (F::GlobeIn, &[K::PageUp]),
            (F::GlobeOut, &[K::PageDown]),
            (F::GlobeNextArea, &[K::Home]),
            (F::GlobeDrive, &[K::Enter, K::NumpadEnter]),
            (F::GlobeSource, &[K::Space]),
            (F::MapForward, &[K::KeyW]),
            (F::MapBack, &[K::KeyS]),
            (F::MapLeft, &[K::KeyA]),
            (F::MapRight, &[K::KeyD]),
            (F::MapUp, &[K::KeyE]),
            (F::MapDown, &[K::KeyQ]),
            (F::MapTurnLeft, &[K::ArrowLeft]),
            (F::MapTurnRight, &[K::ArrowRight]),
            (F::MapPitchUp, &[K::ArrowUp]),
            (F::MapPitchDown, &[K::ArrowDown]),
            (F::MapRollLeft, &[K::KeyZ]),
            (F::MapRollRight, &[K::KeyC]),
            (F::MapLevel, &[K::KeyX]),
            (F::MapFast, &[K::ShiftLeft, K::ShiftRight]),
            (F::MapPrevLine, &[K::BracketLeft]),
            (F::MapNextLine, &[K::BracketRight]),
            (F::MapFirst, &[K::Home]),
            (F::MapLast, &[K::End]),
            (F::MapGoTo, &[K::KeyG]),
            (F::MapRace, &[K::KeyN]),
            (F::MapStart, &[K::Digit1]),
            (F::MapSplit, &[K::Digit2]),
            (F::MapFinish, &[K::Digit3]),
            (F::MapCones, &[K::Digit4]),
            (F::MapRemove, &[K::Delete, K::Backspace]),
            (F::MapUndo, &[K::KeyZ]),
            (F::MapTry, &[K::KeyT]),
            (F::MapSave, &[K::KeyS]),
        ];
        const RAISE: &str = "a key became the game's: count the revision up";
        for text in [KEYBOARD.text, KEYBOARD_FIXTURE] {
            let v: Value = serde_json::from_str(text).unwrap();
            let b = read(text, None).unwrap();
            let reserved: Vec<&str> = b.reserved().collect();
            let of_the_day = (&v["revision"], reserved.as_slice());
            assert_eq!(
                of_the_day,
                (&json!(5), &["F4-F10", "F13-F35"][..]),
                "{RAISE}"
            );
            for f in F::ALL {
                let want = approved.iter().find(|a| a.0 == f).map_or(&[][..], |a| a.1);
                let keys: Vec<K> = b.fixed(f).iter().map(|b| b.key).collect();
                assert_eq!(keys, want, "{f:?}: {RAISE}");
                assert!(b.fixed(f).iter().all(|b| b.cmd == matches!(f, F::MapUndo | F::MapSave)), "{f:?}");
            }
        }
    }

    /// The game's keyboard and the frozen one: every function the keyboard offers, its key in
    /// `arrows` and in `letters`, on a system of its own and in a browser.
    #[test]
    fn the_games_keys_are_the_approved_ones() {
        use Function as F;
        let one = |k: K| Some(Bind::key(k));
        let approved = [
            (F::Throttle, one(K::ArrowUp), one(K::KeyW)),
            (F::Brake, one(K::ArrowDown), one(K::KeyS)),
            (F::SteerLeft, one(K::ArrowLeft), one(K::KeyA)),
            (F::SteerRight, one(K::ArrowRight), one(K::KeyD)),
            (F::Handbrake, one(K::Space), None),
            (F::ShiftUp, one(K::KeyK), one(K::KeyE)),
            (F::ShiftDown, one(K::KeyM), one(K::KeyQ)),
            (F::Neutral, one(K::KeyN), None),
            (F::Engine, one(K::KeyL), None),
            (F::CarControl, one(K::KeyX), one(K::KeyJ)),
            (F::Lights, one(K::KeyF), None),
            (F::SignalLeft, one(K::Comma), None),
            (F::SignalRight, one(K::Period), None),
            (F::InputAids, one(K::KeyT), None),
            (F::Car, one(K::KeyO), None),
            (F::StartRun, one(K::KeyY), None),
            (F::Reset, one(K::KeyR), None),
            (F::BackToStart, Some(Bind::cmd(K::KeyR)), None),
            (F::RestartRun, Some(Bind::cmd(K::KeyY)), None),
            (F::NextScene, one(K::KeyG), None),
            (F::Globe, Some(Bind::cmd(K::KeyG)), None),
            (F::Camera, one(K::KeyC), None),
            (F::Body, one(K::KeyB), None),
            (F::EngineSound, one(K::KeyV), None),
            (F::Minimap, one(K::KeyU), None),
            (F::CourseMap, Some(Bind::cmd(K::KeyF)), None),
            (F::Pause, one(K::KeyP), None),
            (F::Screenshot, one(K::KeyI), None),
        ];
        let offered: Vec<F> = KEYBOARD_GROUPS.iter().flat_map(|g| g.1).copied().collect();
        assert_eq!(approved.map(|a| a.0).to_vec(), offered);
        for text in [KEYBOARD.text, KEYBOARD_FIXTURE] {
            for variant in [None, Some("web")] {
                let b = read(text, variant).unwrap();
                assert_eq!(b.layouts.len(), 2);
                let [arrows, letters] = ["arrows", "letters"].map(|n| b.layout(n).unwrap());
                for (f, first, second) in approved {
                    let second = match (variant, f) {
                        (Some(_), F::BackToStart) => one(K::Backspace),
                        (Some(_), F::RestartRun) => one(K::Enter),
                        _ => second,
                    };
                    // (A browser keeps Cmd-G and Cmd-F: there the drawer opens the course map, the touch menu the globe.)
                    let first = first.filter(|_| variant.is_none() || !matches!(f, F::Globe | F::CourseMap));
                    assert_eq!((arrows.key(f), letters.key(f)), (first, second), "{f:?}");
                }
            }
        }
        // What the game plays is that file, in this build's variant.
        assert_eq!(read(KEYBOARD.text, VARIANT).as_ref(), Ok(keyboard()));
    }
}
