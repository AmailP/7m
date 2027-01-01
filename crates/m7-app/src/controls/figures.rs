//! The figures of each kind of device's settings, and of the aids', one description per kind
//! (`Kind`): its table of figures (each one's place in the file, its name for a person, unit,
//! range and what it does), which of them stay in order, and where the kind belongs (its files,
//! its group on the screen, its part of the `Settings`). Whatever reads, writes, shows or sets a
//! figure goes by it, through the list of them all (`GROUPS`). No value is written here: the
//! game's are in the game's file, the frozen ones in the fixture.

use super::bindings::{self, Bindings};
use super::device_file::DeviceFile;
use super::own_keys::{self, GameFile};
use super::settings::Settings;
use super::shaping::traction::AidSettings;
use super::shaping::wheel::WheelFeel;
use super::shaping::{ControllerSettings, KeySettings};
use crate::data_file::{digits, sig, FileError};
use crate::controls::keymap::KeyMap;
use crate::paths;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// What is told of a figure.
pub struct Row {
    /// Its place under the file's `settings` (`brake.press_speed`).
    pub path: &'static str,
    pub label: &'static str,
    /// The unit of the file and the screen. (The settings hold a km/h figure in m/s.)
    pub unit: &'static str,
    /// The least and the most it may be. The ranges are assumed: wide enough to feel what the
    /// figure does, on neither side a measured limit.
    pub min: f64,
    pub max: f64,
    pub description: &'static str,
}

/// One figure of the settings `S`.
pub struct Figure<S> {
    pub row: Row,
    get: fn(&S) -> f64,
    set: fn(&mut S, f64),
}

/// A kind's table: `"place in the file" = its field, label, unit, least, most, description;`.
macro_rules! figures {
    ($s:ty: $($path:literal = $($field:ident).+, $label:literal, $unit:literal,
        $min:literal, $max:literal, $what:literal;)+) => {
        &[$(Figure {
            row: Row {
                path: $path,
                label: $label,
                unit: $unit,
                min: $min,
                max: $max,
                description: $what,
            },
            get: |s: &$s| s.$($field).+,
            set: |s: &mut $s, x: f64| s.$($field).+ = x,
        }),+]
    };
}

/// Where the drawer shows a kind's figures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// At the top of the Keyboard tab, unfolded.
    KeyboardTab,
    /// At the end of the Controller tab, folded.
    ControllerTab,
    /// On the Controller tab's page of the gamepad, drawn as curves (`gamepad_page`).
    GamepadPage,
    /// Below the devices in the Controller tab, folded: the player's, not a device's.
    Player,
}

/// All there is to say of a kind whose settings are `S`.
pub struct Kind<S: 'static> {
    /// Its file's `kind`, and the first word of its figures on the control channel
    /// (`keyboard.brake.press_speed`).
    word: &'static str,
    /// Its group among the setup's: key and title.
    key: &'static str,
    title: &'static str,
    shown: Shown,
    /// Its parts: the first word of its figures' paths and the name shown over them.
    parts: &'static [(&'static str, &'static str)],
    table: &'static [Figure<S>],
    /// The figures that stay in order, by their paths: in each pair the second is above the
    /// first. (What changes between the two is divided by their distance.)
    order: &'static [(&'static str, &'static str)],
    /// The game's own file: its name for the errors, and its text, built in.
    game_file: &'static str,
    pub text: &'static str,
    /// The game's own settings, read once.
    game: fn() -> &'static S,
    /// The game's own bindings, read once, for a kind whose files have them.
    bindings: Option<fn() -> &'static Bindings>,
    of: fn(&Settings) -> &S,
    of_mut: fn(&mut Settings) -> &mut S,
    /// The player's own file, under the folder of their files.
    pub(super) file: fn(&Path) -> PathBuf,
}

/// Every kind, in the order the control channel lists them.
pub static GROUPS: &[&dyn FigureGroup] = &[&KEYBOARD, &CONTROLLER, &WHEEL, &AIDS];

pub static KEYBOARD: Kind<KeySettings> = Kind {
    word: "keyboard",
    key: "keyboard_feel",
    title: "Keyboard feel",
    shown: Shown::KeyboardTab,
    parts: &[
        ("steer", "Steering"),
        ("throttle", "Throttle"),
        ("brake", "Brake"),
        ("handbrake", "Handbrake"),
    ],
    table: KEYBOARD_TABLE,
    order: &[],
    game_file: "assets/controls/keyboard.json",
    text: include_str!("../../../../assets/controls/keyboard.json"),
    game: KeySettings::built_in,
    bindings: Some(bindings::keyboard),
    of: |s| &s.keys,
    of_mut: |s| &mut s.keys,
    file: paths::keyboard_file,
};

pub static CONTROLLER: Kind<ControllerSettings> = Kind {
    word: "controller",
    key: "controller_feel",
    title: "Gamepad",
    shown: Shown::GamepadPage,
    parts: &[
        ("steering", "Steering"),
        ("throttle", "Throttle"),
        ("brake", "Brake"),
    ],
    table: CONTROLLER_TABLE,
    order: &[("steering.up_to", "steering.from")],
    game_file: "assets/controls/controller.json",
    text: include_str!("../../../../assets/controls/controller.json"),
    game: ControllerSettings::built_in,
    bindings: None,
    of: |s| &s.controller,
    of_mut: |s| &mut s.controller,
    file: paths::controller_file,
};

pub static WHEEL: Kind<WheelFeel> = Kind {
    word: "wheel",
    key: "wheel_feel",
    title: "Wheel feel",
    shown: Shown::ControllerTab,
    parts: &[("handbrake", "Handbrake")],
    table: WHEEL_TABLE,
    order: &[],
    game_file: "assets/wheels/wheel.json",
    text: include_str!("../../../../assets/wheels/wheel.json"),
    game: WheelFeel::built_in,
    bindings: None,
    of: |s| &s.wheel,
    of_mut: |s| &mut s.wheel,
    file: paths::wheel_file,
};

pub static AIDS: Kind<AidSettings> = Kind {
    word: "aids",
    key: "aids",
    title: "Driving aids",
    shown: Shown::Player,
    parts: &[("traction", "Traction aid (throttle key)")],
    table: AIDS_TABLE,
    order: &[],
    game_file: "assets/controls/aids.json",
    text: include_str!("../../../../assets/controls/aids.json"),
    game: AidSettings::built_in,
    bindings: None,
    of: |s| &s.aids,
    of_mut: |s| &mut s.aids,
    file: paths::aids_file,
};

/// The keyboard's figures.
const KEYBOARD_TABLE: &[Figure<KeySettings>] = figures! { KeySettings:
    "steer.turn_in_speed" = steer.turn_in_speed, "Turn-in speed", "full locks per second",
        0.2, 10.0,
        "how fast the wheel turns while a steering key is held, standing still";
    "steer.turn_in_halves_at" = steer.turn_in_halves_at, "Turn-in halves at", "km/h", 5.0, 200.0,
        "the speed at which the wheel turns in half as fast";
    "steer.return_speed" = steer.return_speed, "Return speed", "full locks per second", 0.2, 10.0,
        "how fast the wheel comes back when the key is let go, standing still; it never comes \
         back slower than it turns in";
    "steer.return_halves_at" = steer.return_halves_at, "Return halves at", "km/h", 5.0, 300.0,
        "the speed at which the wheel comes back half as fast";
    "steer.reach_halves_at" = steer.reach_halves_at, "Reach halves at", "km/h", 5.0, 200.0,
        "the speed at which the reach of a held steering key, how far it steers, is half of \
         what it is when parking";
    "steer.least_reach" = steer.least_reach, "Least reach", "share of full lock", 0.01, 1.0,
        "a held steering key always reaches at least this far, however fast";
    "steer.reach_sharpness" = steer.reach_sharpness, "Reach sharpness", "exponent", 1.0, 8.0,
        "how sharply the reach of a held steering key shrinks around the speed at which it \
         halves; meant as a whole number, a fraction works";
    "steer.parking_lock_halves_at" = steer.parking_lock_halves_at, "Parking lock halves at",
        "km/h", 2.0, 100.0,
        "a car with more lock than the reference: the speed at which half of its extra lock is \
         left";
    "steer.parking_lock_sharpness" = steer.parking_lock_sharpness, "Parking lock sharpness",
        "exponent", 1.0, 8.0,
        "how sharply the extra lock of a car with more than the reference goes away around the \
         speed at which it halves; meant as a whole number, a fraction works";
    "throttle.press_speed" = throttle.press_speed, "Throttle press speed",
        "pedal travels per second", 0.5, 20.0,
        "how fast the throttle goes down while its key is held; 5 is a fifth of a second for \
         all of it";
    "throttle.release_speed" = throttle.release_speed, "Throttle release speed",
        "pedal travels per second", 0.5, 20.0,
        "how fast the throttle comes up when its key is let go";
    "throttle.full_press" = throttle.full_press, "Throttle full press", "share of pedal", 0.05, 1.0,
        "how far a held throttle key presses";
    "brake.full_press" = brake.full_press, "Brake full press", "share of pedal", 0.05, 1.0,
        "how far a held brake key presses; 1 is all the way, which locks wheels";
    "brake.press_speed" = brake.press_speed, "Brake press speed", "pedal travels per second",
        0.5, 20.0,
        "how fast the brake goes down while its key is held";
    "brake.release_speed" = brake.release_speed, "Brake release speed", "pedal travels per second",
        0.5, 20.0,
        "how fast the brake comes up when its key is let go";
    "handbrake.pull_speed" = handbrake.rise, "Handbrake pull speed", "lever travels per second",
        0.5, 20.0,
        "how fast the handbrake comes on";
    "handbrake.release_speed" = handbrake.fall, "Handbrake release speed",
        "lever travels per second", 0.5, 20.0,
        "how fast the handbrake lets go";
};

/// The gamepad's figures on its page.
const CONTROLLER_TABLE: &[Figure<ControllerSettings>] = figures! { ControllerSettings:
    "steering.starts_at" = stick.starts_at, "starts at", "%", 0.0, 30.0,
        "the stick's movement around the centre that counts as none; more if the car wanders with \
         the thumb off the stick";
    "steering.curve" = stick.curve, "curve", "%", 10.0, 50.0,
        "aids off: what half the stick gives of the whole stick; 50 is a straight line, less is \
         finer around the centre with more left for the end";
    "steering.curve_aids" = stick.curve_aids, "curve, aids on", "%", 10.0, 50.0,
        "aids on: what half the stick gives of the whole stick, which corners as hard as the car \
         can at its speed; 50 is a straight line";
    "steering.most" = stick.most, "most", "%", 20.0, 100.0,
        "aids off: how much of full lock the whole stick gives when slow";
    "steering.up_to" = stick.up_to, "up to", "%", 0.0, 100.0,
        "aids off: up to how much of the car's top speed the whole stick gives the most";
    "steering.least" = stick.least, "least", "%", 5.0, 100.0,
        "aids off: how much of full lock the whole stick gives when fast; in between it goes in a \
         straight line with the speed; less is calmer";
    "steering.from" = stick.from, "from", "%", 30.0, 120.0,
        "aids off: from how much of the car's top speed the whole stick gives the least";
    "throttle.starts_at" = throttle.starts_at, "starts at", "%", 0.0, 30.0,
        "the start of the throttle trigger's travel that counts as none";
    "throttle.curve" = throttle.curve, "curve", "%", 10.0, 50.0,
        "what half the trigger gives of the whole trigger; 50 is a straight line, less is gentler";
    "throttle.max" = throttle.max, "max", "%", 10.0, 100.0,
        "how much of the throttle the whole trigger gives";
    "brake.starts_at" = brake.starts_at, "starts at", "%", 0.0, 30.0,
        "the start of the brake trigger's travel that counts as none";
    "brake.curve" = brake.curve, "curve", "%", 10.0, 60.0,
        "what half the trigger gives of the whole trigger; 50 is a straight line, less starts \
         softer, more bites sooner";
    "brake.max" = brake.max, "max", "%", 10.0, 100.0,
        "how much of the brake the whole trigger gives; with the aids on 100 lets one wheel lock, \
         and in a bend one that hangs beside it";
};

/// The wheel's figures.
const WHEEL_TABLE: &[Figure<WheelFeel>] = figures! { WheelFeel:
    "handbrake.pull_speed" = handbrake.rise, "Handbrake pull speed", "lever travels per second",
        0.5, 20.0,
        "how fast the handbrake comes on";
    "handbrake.release_speed" = handbrake.fall, "Handbrake release speed",
        "lever travels per second", 0.5, 20.0,
        "how fast the handbrake lets go";
};

/// The driving aids' figures.
const AIDS_TABLE: &[Figure<AidSettings>] = figures! { AidSettings:
    "traction.acts_above_slip" = traction.slip, "Acts above slip", "slip ratio", 0.02, 0.5,
        "how much faster than the road the driven wheels may turn before the throttle is eased; \
         0.12 is 12 %";
    "traction.throttle_cut_speed" = traction.ease, "Throttle cut speed", "pedal travels per second", 0.0, 20.0,
        "how fast the most throttle you get comes down just above that slip";
    "traction.cut_more_per_slip" = traction.ease_per_slip, "Cut more per slip",
        "per second for each 1 of slip", 0.0, 100.0,
        "how much faster the throttle is eased the more the wheels spin; 20 adds 2 pedal travels \
         per second for each further 10 %";
    "traction.fastest_cut" = traction.ease_limit, "Fastest cut", "pedal travels per second",
        0.5, 40.0,
        "the fastest the throttle is eased, however much the wheels spin";
    "traction.give_back_speed" = traction.give_back, "Give-back speed", "pedal travels per second",
        0.1, 20.0,
        "how fast the throttle is given back once the wheels grip";
    "traction.least_throttle" = traction.floor, "Least throttle", "share of pedal", 0.01, 1.0,
        "the throttle that is always left to you; 1 turns the easing off";
};

impl Row {
    /// The part it belongs to: the first word of its path.
    pub fn part(&self) -> &'static str {
        self.place().0
    }

    /// Its part of the settings and its name there.
    fn place(&self) -> (&'static str, &'static str) {
        self.path.split_once('.').expect("a part and a name")
    }

    /// `x` if it is within the range.
    fn check(&self, x: f64) -> Result<f64, String> {
        let (min, max, unit) = (self.min, self.max, self.unit);
        if (min..=max).contains(&x) {
            Ok(x)
        } else {
            Err(format!("should be {min} to {max} {unit}, is {x}"))
        }
    }

    /// Whether it is a speed: km/h in the file and on the screen, m/s in the settings.
    fn is_speed(&self) -> bool {
        self.unit == "km/h"
    }
}

impl<S> Figure<S> {
    /// What it is set to, in its unit, without the noise of the conversion. (A speed to five
    /// digits: the settings hold six, and five are the most that come back as they were given.)
    fn value(&self, s: &S) -> f64 {
        let x = (self.get)(s);
        if self.row.is_speed() {
            digits(x * 3.6, 5)
        } else {
            sig(x)
        }
    }

    /// Sets it to `x`, in its unit; from a file, the drawer or the control channel alike.
    ///
    /// A speed is rounded to six digits as the game writes its figures: 47 m/s is 169.2 km/h, and
    /// no double near 169.2 divided by 3.6 is exactly 47; rounded, it is. Every other figure is
    /// kept as given.
    fn put(&self, s: &mut S, x: f64) {
        let x = if self.row.is_speed() { sig(x / 3.6) } else { x };
        (self.set)(s, x);
    }
}

/// A file's JSON as it is written.
fn written(v: &Value) -> String {
    format!("{v:#}\n")
}

impl<S: Copy + Default + PartialEq + 'static> Kind<S> {
    fn open<'a>(&self, file: &'a str, text: &'a str) -> Result<DeviceFile<'a>, FileError> {
        DeviceFile::open(file, text, self.word)
    }

    /// The settings of a file of this kind, `file` its name for the errors. The file is whole: a
    /// figure missing, out of range or out of order refuses it, and so do bindings that break a
    /// rule. Fields the table does not know are let through.
    pub fn from_text(&self, file: &str, text: &str) -> Result<S, FileError> {
        self.read_whole(file, text).map(|(s, _)| s)
    }

    /// The settings of a file as `from_text` has them, and the keys of a player's own (none for
    /// a kind without, or for a file whose layouts are not the player's, `own_keys::are_own`).
    pub(super) fn read_whole(
        &self,
        file: &str,
        text: &str,
    ) -> Result<(S, Option<KeyMap>), FileError> {
        let file = self.open(file, text)?;
        let mut s = S::default();
        for f in self.table {
            let path = f.row.path;
            let x = f.row.check(file.number(path)?);
            f.put(&mut s, x.map_err(|e| file.refused(path, e))?);
        }
        if let Some((low, high)) = self.disorder(&s) {
            let (from, start) = (low.row.place().1, low.value(&s));
            let e = format!("should be above \"{from}\", {start}, is {}", high.value(&s));
            return Err(file.refused(high.row.path, e));
        }
        let bindings = self.bindings_in(&file)?;
        let own = own_keys::are_own(file.json().1);
        Ok((s, bindings.filter(|_| own).map(|b| KeyMap::of(&b))))
    }

    /// The bindings of a file of this kind, checked: the game's own for one whose layouts are
    /// not the player's. None for a kind whose files have none.
    fn bindings_in(&self, file: &DeviceFile) -> Result<Option<Bindings>, FileError> {
        match self.bindings {
            None => Ok(None),
            Some(game) if !own_keys::are_own(file.json().1) => Ok(Some(game().clone())),
            Some(game) => Bindings::read_own(file, bindings::VARIANT, game()).map(Some),
        }
    }

    /// The bindings of the game's own file, which has them.
    pub(super) fn read_game_bindings(&self) -> Bindings {
        self.open(self.game_file, self.text)
            .and_then(|file| Bindings::read(&file, bindings::VARIANT))
            .unwrap_or_else(|e| panic!("{e}"))
    }

    /// The game's own file, by which a player's keys are read and written; none for a kind whose
    /// files have no bindings.
    fn keys_file(&self) -> Option<GameFile> {
        let game = self.bindings?;
        Some(GameFile {
            bindings: game().clone(),
            file: serde_json::from_str(self.text).ok()?,
            variant: bindings::VARIANT,
        })
    }

    /// Whether the files of this kind have keys.
    pub(super) fn has_keys(&self) -> bool {
        self.bindings.is_some()
    }

    /// The settings of the game's own file, which is whole.
    pub fn read_game(&self) -> S {
        self.from_text(self.game_file, self.text)
            .unwrap_or_else(|e| panic!("{e}"))
    }

    /// The game's own settings.
    pub(super) fn game(&self) -> &'static S {
        (self.game)()
    }

    /// The first pair of figures that is not in order in `s`: the lower and the higher one.
    fn disorder(&self, s: &S) -> Option<(&'static Figure<S>, &'static Figure<S>)> {
        let table = self.table;
        let at = |path: &str| table.iter().find(|f| f.row.path == path);
        self.order
            .iter()
            .map(|&(low, high)| {
                let (low, high) = (at(low), at(high));
                (
                    low.expect("a figure's path"),
                    high.expect("a figure's path"),
                )
            })
            .find(|(low, high)| low.value(s) >= high.value(s))
    }

    /// Whether `s` has its figures in order; if not, which two are not, in a sentence.
    fn allowed(&self, s: &S) -> Result<(), String> {
        let Some((low, high)) = self.disorder(s) else {
            return Ok(());
        };
        let name = |r: &Row| format!("{} ({}.{})", r.label, self.word, r.path);
        Err(format!(
            "{} should be above {}, {} {}, is {}",
            name(&high.row),
            name(&low.row),
            low.value(s),
            low.row.unit,
            high.value(s)
        ))
    }

    /// A player's `text` brought to this game's day: with the figures and the functions it lacks
    /// (an older game wrote it) taken from the game's file, and without the keys that are the
    /// game's own now (`GameFile::bring_up`); and what was done, in a line. None with nothing to
    /// do.
    pub(super) fn completed(&self, text: &str) -> Option<(String, String)> {
        let game: Value = serde_json::from_str(self.text).ok()?;
        let mut mine: Value = serde_json::from_str(text).ok()?;
        let settings = mine.get_mut("settings")?.as_object_mut()?;
        let mut added = Vec::new();
        for f in self.table {
            let (part, name) = f.row.place();
            let part_of = settings.entry(part).or_insert_with(|| json!({}));
            let part_of = part_of.as_object_mut()?;
            if !part_of.contains_key(name) {
                part_of.insert(name.to_string(), game["settings"][part][name].clone());
                added.push(f.row.path.to_string());
            }
        }
        let keys = self.keys_file().map(|game| game.bring_up(&mut mine));
        let keys = keys.unwrap_or_default();
        added.extend(keys.added);
        let mut said = keys.left_out;
        if !added.is_empty() {
            said.push(format!("added from the game's file: {}", added.join(", ")));
        }
        (!said.is_empty()).then(|| (written(&mine), said.join("; ")))
    }

    /// `s` as a player's whole file: over `own`, the text of the one they have (else the
    /// game's), with every figure as in `s` and the name and revision of the game's file it was
    /// made from.
    pub fn to_text(&self, own: Option<&str>, s: &S) -> String {
        let read = |text| serde_json::from_str::<Value>(text).expect("a file read before");
        let (game, mut v) = (read(self.text), read(own.unwrap_or(self.text)));
        for f in self.table {
            let (part, name) = f.row.place();
            v["settings"][part][name] = json!(f.value(s));
        }
        v["made_from"] = json!({ "file": game["kind"], "revision": game["revision"] });
        written(&v)
    }

    /// `text`, a player's whole file of figures (`to_text`), with `keys` as the ones played
    /// (`GameFile::write`); as it is for a kind without keys.
    pub(super) fn with_keys(&self, text: String, keys: &KeyMap) -> String {
        let Some(game) = self.keys_file() else {
            return text;
        };
        let mut v = serde_json::from_str(&text).expect("a file written just now");
        game.write(&mut v, keys);
        written(&v)
    }
}

/// A kind without the type of its settings, for whoever walks them all (`GROUPS`): its figures
/// go by their place in `rows`, its settings are its part of the whole `Settings`.
pub trait FigureGroup: Sync {
    fn word(&self) -> &'static str;
    fn key(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn shown(&self) -> Shown;
    fn parts(&self) -> &'static [(&'static str, &'static str)];
    /// Its figures, those of a part together.
    fn rows(&self) -> Vec<&'static Row>;
    /// What figure `i` is set to, in its unit.
    fn value(&self, s: &Settings, i: usize) -> f64;
    /// The game's own of figure `i`.
    fn game_value(&self, i: usize) -> f64;
    /// Sets figures, each to a value in its unit: all of them, or none and why, when one is out
    /// of its range or they leave two out of order.
    fn set(&self, s: &mut Settings, to: &[(usize, f64)]) -> Result<(), String>;
    /// Whether the two have other figures of this kind.
    fn differs(&self, a: &Settings, b: &Settings) -> bool;
    /// Its figures back to the game's.
    fn reset(&self, s: &mut Settings);
    /// The player's own file under `config`.
    fn file(&self, config: &Path) -> PathBuf;
    /// Its figures from the player's file under `config`, if there is one; and what there is to
    /// say of that (`settings.rs`, as the next two).
    fn load(&self, config: &Path, s: &mut Settings) -> Option<String>;
    /// Its figures saved as the player's file. Where the copy of a refused file is, if they took
    /// the place of one.
    fn save(&self, config: &Path, s: &Settings) -> Result<Option<PathBuf>, String>;
    /// The player's file kept aside and its figures given up, and where it is now. (Its keys, if
    /// they are the player's, stay in a file with the game's figures.)
    fn move_aside(&self, config: &Path) -> Result<Option<PathBuf>, String>;

    /// Figure `i` as the control channel calls it.
    fn name(&self, i: usize) -> String {
        format!("{}.{}", self.word(), self.rows()[i].path)
    }
}

/// The figure the control channel calls `name`: its kind, and its place there.
pub fn find(name: &str) -> Option<(&'static dyn FigureGroup, usize)> {
    GROUPS.iter().find_map(|&g| {
        let path = name.strip_prefix(g.word())?.strip_prefix('.')?;
        let i = g.rows().iter().position(|r| r.path == path)?;
        Some((g, i))
    })
}

impl<S: Copy + Default + PartialEq + 'static> FigureGroup for Kind<S> {
    fn word(&self) -> &'static str {
        self.word
    }

    fn key(&self) -> &'static str {
        self.key
    }

    fn title(&self) -> &'static str {
        self.title
    }

    fn shown(&self) -> Shown {
        self.shown
    }

    fn parts(&self) -> &'static [(&'static str, &'static str)] {
        self.parts
    }

    fn rows(&self) -> Vec<&'static Row> {
        let table = self.table;
        table.iter().map(|f| &f.row).collect()
    }

    fn value(&self, s: &Settings, i: usize) -> f64 {
        self.table[i].value((self.of)(s))
    }

    fn game_value(&self, i: usize) -> f64 {
        self.table[i].value(self.game())
    }

    fn set(&self, s: &mut Settings, to: &[(usize, f64)]) -> Result<(), String> {
        let mut mine = *(self.of)(s);
        for &(i, x) in to {
            let f = &self.table[i];
            let x = f.row.check(x);
            f.put(&mut mine, x.map_err(|e| format!("{}: {e}", self.name(i)))?);
        }
        self.allowed(&mine)?;
        *(self.of_mut)(s) = mine;
        Ok(())
    }

    fn differs(&self, a: &Settings, b: &Settings) -> bool {
        (self.of)(a) != (self.of)(b)
    }

    fn reset(&self, s: &mut Settings) {
        *(self.of_mut)(s) = *self.game();
    }

    fn file(&self, config: &Path) -> PathBuf {
        (self.file)(config)
    }

    fn load(&self, config: &Path, s: &mut Settings) -> Option<String> {
        let (read, said) = self.read_player(config);
        if let Some(read) = read {
            *(self.of_mut)(s) = read;
        }
        said
    }

    fn save(&self, config: &Path, s: &Settings) -> Result<Option<PathBuf>, String> {
        self.save_player(config, Some((self.of)(s)), None)
    }

    fn move_aside(&self, config: &Path) -> Result<Option<PathBuf>, String> {
        self.move_player_aside(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::device_file::edited;
    use crate::controls::settings::{
        AIDS_FIXTURE, CONTROLLER_FIXTURE, KEYBOARD_FIXTURE, WHEEL_FIXTURE,
    };
    use std::fmt::Debug;

    /// A keyboard's file from before a file had bindings has the game's, and so has one of the
    /// first revision, whose layouts nobody chose; one that has them has its own; the other
    /// kinds have none.
    #[test]
    fn a_file_without_layouts_has_the_games_bindings() {
        let of = |text: &str| {
            let file = KEYBOARD.open("keyboard.json", text).unwrap();
            KEYBOARD.bindings_in(&file).unwrap().expect("bindings")
        };
        let old = edited(KEYBOARD.text, |v| {
            let v = v.as_object_mut().unwrap();
            for section in ["layouts", "fixed", "reserved", "variants"] {
                v.remove(section).expect(section);
            }
        });
        assert_eq!(&of(&old), bindings::keyboard());
        let own = edited(KEYBOARD.text, |v| {
            v["layouts"]["arrows"]["camera"] = json!(["KeyZ"]);
        });
        assert_ne!(&of(&own), bindings::keyboard());
        let first = edited(&own, |v| v["revision"] = json!(1));
        assert_eq!(&of(&first), bindings::keyboard());
        let aids = AIDS.open("aids.json", AIDS_FIXTURE).unwrap();
        assert_eq!(AIDS.bindings_in(&aids), Ok(None));
    }

    /// Every figure's part has its name, every named part has a figure, and the figures of a
    /// part are together. No two kinds share a key.
    #[test]
    fn every_part_is_named() {
        for g in GROUPS {
            let rows = g.rows();
            let parts: Vec<_> = rows.chunk_by(|a, b| a.part() == b.part()).collect();
            let parts: Vec<_> = parts.iter().map(|p| p[0].part()).collect();
            let named: Vec<_> = g.parts().iter().map(|p| p.0).collect();
            assert_eq!(parts, named, "{}", g.word());
            let mut others = GROUPS.iter().filter(|o| o.word() != g.word());
            assert!(others.all(|o| o.key() != g.key()), "{}", g.word());
        }
    }

    /// The manual's table of each kind, the first under the kind's heading, has these figures,
    /// in this order, by the same unit and words. (Its values are the game's file's, written by
    /// hand.)
    #[test]
    fn the_manuals_tables_are_these() {
        const HEADINGS: [(&str, &str); 4] = [
            ("keyboard", "#### The keyboard's feel"),
            ("controller", "#### The gamepad's page"),
            ("wheel", "#### The wheel's feel"),
            ("aids", "#### The driving aids' figures"),
        ];
        let manual = include_str!("../../../../docs/manual.md");
        let cells = |l: &str| {
            l.split('|')
                .map(|c| c.trim().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(HEADINGS.len(), GROUPS.len());
        for g in GROUPS {
            let heading = HEADINGS
                .iter()
                .find(|h| h.0 == g.word())
                .expect("a heading")
                .1;
            let (_, section) = manual.split_once(&format!("\n{heading}\n")).expect(heading);
            let section = section.split("\n#").next().unwrap();
            let (_, table) = section
                .split_once("| Figure | Game's | Unit |")
                .expect(heading);
            let rows = table.lines().skip(2).take_while(|l| l.starts_with('|'));
            let rows: Vec<_> = rows.map(cells).collect();
            assert_eq!(rows.len(), g.rows().len(), "{heading}");
            for (row, f) in rows.iter().zip(g.rows()) {
                assert_eq!(row[1], format!("`{}`", f.path), "{heading}");
                assert_eq!((row[3].as_str(), row[4].as_str()), (f.unit, f.description));
            }
        }
    }

    /// The game's file of each kind holds the figures of its table and no others.
    #[test]
    fn a_games_file_has_its_tables_figures() {
        fn check<S: 'static>(kind: &Kind<S>) {
            let v: Value = serde_json::from_str(kind.text).unwrap();
            let mut there = Vec::new();
            for (part, figures) in v["settings"].as_object().unwrap() {
                let names = figures.as_object().unwrap().keys();
                there.extend(names.map(|n| format!("{part}.{n}")));
            }
            let mut told: Vec<_> = kind.table.iter().map(|f| f.row.path.to_string()).collect();
            there.sort();
            told.sort();
            assert_eq!(there, told, "{}", kind.game_file);
        }
        check(&KEYBOARD);
        check(&CONTROLLER);
        check(&WHEEL);
        check(&AIDS);
    }

    /// The tables walked: each figure set alone changes nothing else, takes the ends of its
    /// range from a file and is refused beyond them, by its field.
    #[test]
    fn every_figure_is_its_own() {
        fn check<S: Copy + Default + PartialEq + Debug + 'static>(kind: &Kind<S>, frozen: &str) {
            let file = format!("{}.json", kind.word);
            let set = kind.from_text(&file, frozen).unwrap();
            let paired = |p: &str| kind.order.iter().any(|o| o.0 == p || o.1 == p);
            for (n, f) in kind.table.iter().enumerate() {
                let r = &f.row;
                let mut s = set;
                let x = r.min + 0.4 * (r.max - r.min);
                f.put(&mut s, x);
                for g in kind.table {
                    let same = r.path == g.row.path;
                    let expected = if same { x } else { g.value(&set) };
                    let got = g.value(&s);
                    assert!(
                        (got - expected).abs() < 1e-9,
                        "{} by {}",
                        g.row.path,
                        r.path
                    );
                }
                // (From a file, with the figures that stay in order out of the way: those before
                // it at their least, those after it at their most.)
                let read = |x: f64| {
                    let text = edited(frozen, |v| {
                        for (m, g) in kind.table.iter().enumerate() {
                            let (part, name) = g.row.place();
                            if m == n {
                                v["settings"][part][name] = json!(x);
                            } else if paired(g.row.path) {
                                let end = if m < n { g.row.min } else { g.row.max };
                                v["settings"][part][name] = json!(end);
                            }
                        }
                    });
                    kind.from_text(&file, &text)
                };
                for x in [r.min, r.max] {
                    assert_eq!(read(x).err(), None, "{}", r.path);
                }
                let beyond = 0.1 * (r.max - r.min);
                for x in [r.min - beyond, r.max + beyond] {
                    let e = read(x).unwrap_err();
                    assert_eq!(e.field, format!("settings.{}", r.path));
                    assert!(e.line > 1 && e.what.contains(r.unit), "{e}");
                }
            }
        }
        check(&KEYBOARD, KEYBOARD_FIXTURE);
        check(&CONTROLLER, CONTROLLER_FIXTURE);
        check(&WHEEL, WHEEL_FIXTURE);
        check(&AIDS, AIDS_FIXTURE);
    }

    /// The settings of each kind's game file are the figures of its table, no more and no fewer.
    #[test]
    fn the_games_files_have_the_tables_figures() {
        fn check<S>(kind: &Kind<S>) {
            let v: Value = serde_json::from_str(kind.text).unwrap();
            let mut there = Vec::new();
            for (part, of) in v["settings"].as_object().unwrap() {
                let names = of.as_object().unwrap().keys();
                there.extend(names.map(|name| format!("{part}.{name}")));
            }
            let mut table: Vec<String> = kind.table.iter().map(|f| f.row.path.into()).collect();
            there.sort();
            table.sort();
            assert_eq!(there, table);
        }
        check(&KEYBOARD);
        check(&CONTROLLER);
        check(&WHEEL);
        check(&AIDS);
    }

    /// Two figures that stay in order: the same or the other way round is refused from a file,
    /// by the higher one's field, and as a change, by both names; moved together they pass.
    #[test]
    fn figures_stay_in_order() {
        for &(low, high) in CONTROLLER.order {
            let at = |path: &str| CONTROLLER.table.iter().position(|f| f.row.path == path);
            let (l, h) = (at(low).unwrap(), at(high).unwrap());
            let mut set = Settings::fixture();
            // (Both at the least the higher one may be.)
            let x = CONTROLLER.table[h].row.min;
            let text = edited(CONTROLLER_FIXTURE, |v| {
                for i in [l, h] {
                    let (part, name) = CONTROLLER.table[i].row.place();
                    v["settings"][part][name] = json!(x);
                }
            });
            let e = CONTROLLER.from_text("controller.json", &text).unwrap_err();
            assert_eq!(e.field, format!("settings.{high}"));
            let (_, from) = low.split_once('.').unwrap();
            assert!(
                e.what.contains(&format!("should be above \"{from}\", {x}")),
                "{e}"
            );

            let e = CONTROLLER.set(&mut set, &[(l, x), (h, x)]).unwrap_err();
            assert!(e.contains(low) && e.contains(high), "{e}");
            assert_eq!(set, Settings::fixture(), "nothing is taken");
        }
        let mut set = Settings::fixture();
        let at = |name: &str| find(name).unwrap().1;
        let both = [
            (at("controller.steering.up_to"), 80.0),
            (at("controller.steering.from"), 110.0),
        ];
        assert!(CONTROLLER.set(&mut set, &[(both[0].0, 100.0)]).is_err());
        assert_eq!(CONTROLLER.set(&mut set, &both), Ok(()));
        let k = set.controller.stick;
        assert_eq!((k.up_to, k.from), (80.0, 110.0));
    }

    /// The keyboard's speeds as the metres a second
    /// they have always been.
    #[test]
    fn a_speed_is_read_as_whole_as_it_was_written() {
        for (kmh, ms) in [(36.0, 10.0), (90.0, 25.0), (50.4, 14.0), (14.4, 4.0)] {
            let mut keys = KeySettings::default();
            let speeds = KEYBOARD.table.iter().filter(|f| f.row.is_speed());
            for f in speeds {
                f.put(&mut keys, kmh);
                assert_eq!((f.get)(&keys).to_bits(), f64::to_bits(ms), "{}", f.row.path);
                assert_eq!(f.value(&keys), kmh);
            }
        }
        // (A speed that is not whole in m/s is shown as it was set.)
        let f = KEYBOARD.table.iter().find(|f| f.row.is_speed()).unwrap();
        let mut keys = KeySettings::default();
        for kmh in [61.5, 70.0, 79.9, 171.3] {
            f.put(&mut keys, kmh);
            assert_eq!(f.value(&keys), kmh);
        }
    }
}
