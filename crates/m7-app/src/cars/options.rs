//! A car's options: the choices the driver makes about the car itself (who changes gear, its
//! tyres, its engine, its paint, its roof), each described once in the car's file
//! (`game::CarOption`: what it does, its drawer row, its command-line flag, its key in
//! `car.json`), read, written and set here for every car alike.
//!
//! An option's value is the index of its choice. Where it lives for the run is its
//! `Holder`, and the holder alone decides how it behaves: a setting held by this run's
//! store or by the sim is saved as soon as it is chosen; a part the car keeps is fitted
//! whenever the car is chosen, follows the car while it is driven and is saved when it
//! changes; a part only fitted is the parameters' and is never saved.

use super::CarKind;
use crate::sim::{Sim, SimCar};
use m7_physics::CarParams;
use serde_json::Value;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

pub use super::game::{CarOption, Flag, Role};

impl Role {
    /// The word naming the option on the HUD's status line, for an option that matters
    /// while driving the car (None: not shown there; the engine has its own place there,
    /// and the paint is seen).
    pub fn status_word(self) -> Option<&'static str> {
        match self {
            Role::ShiftAssist => Some("gears"),
            Role::Tyres => Some("tyres"),
            Role::Roof => Some("roof"),
            Role::Engine | Role::Paint => None,
        }
    }
}

/// Where an option's value lives for the run, which decides how it behaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    /// This run's option store (`stored`; the drawn car follows it). Saved when chosen.
    Store,
    /// The sim, who changes the car's gears: held for each car, `SimCar::shift_assist` for the
    /// one driven. Saved when chosen.
    Sim,
    /// A part the car keeps from one choice of it to the next (`KeptParts`, held by the
    /// sim): fitted whenever the car is chosen, following what is fitted while it is
    /// driven however that changes (drawer, keys, control channel, setups), and saved
    /// when it changes (`save_on_change`).
    Kept,
    /// A part only in the parameters fitted (a setup keeps it): not kept beyond them,
    /// never saved.
    Fitted,
}

impl Holder {
    /// Whether it holds a part of the car (read from and fitted to its parameters).
    pub fn is_part(self) -> bool {
        matches!(self, Holder::Kept | Holder::Fitted)
    }
}

impl CarOption {
    pub fn holder(&self) -> Holder {
        match self.does {
            Role::ShiftAssist => Holder::Sim,
            Role::Tyres | Role::Engine if self.kept => Holder::Kept,
            Role::Tyres | Role::Engine => Holder::Fitted,
            Role::Paint | Role::Roof => Holder::Store,
        }
    }

    /// How many choices it has on the car.
    pub fn count(&self, kind: CarKind) -> usize {
        match self.does {
            Role::ShiftAssist | Role::Roof => self.choices.len(),
            Role::Paint => self.colours.unwrap_or(kind.colours().len()),
            Role::Tyres => crate::tuning::tyre_choices(kind).len(),
            Role::Engine => kind.engines().len(),
        }
    }

    /// The value unless another is chosen: the first choice, a paint's own.
    pub fn default(&self) -> usize {
        self.first
    }

    /// A value as `car.json` has it.
    fn write(&self, kind: CarKind, v: usize) -> Value {
        match self.does {
            Role::ShiftAssist => serde_json::json!(v == 0),
            Role::Roof => serde_json::json!(ROOF[v % 2]),
            Role::Paint => serde_json::json!(kind.colours()[v % kind.colours().len()].0),
            Role::Tyres | Role::Engine => {
                let names = self.values(kind);
                serde_json::json!(names[v % names.len()])
            }
        }
    }

    /// A value read from `car.json` (None: missing or not one of its choices; the default
    /// stays).
    fn read(&self, kind: CarKind, v: &Value) -> Option<usize> {
        match self.does {
            Role::ShiftAssist => v.as_bool().map(|on| usize::from(!on)),
            Role::Paint => self.colour_named(kind, v.as_str()?),
            _ => self.named(kind, v.as_str()?),
        }
    }

    /// Its choices' names, as its flag and `car.json` have them, by choice.
    fn values(&self, kind: CarKind) -> Vec<String> {
        match self.does {
            Role::ShiftAssist => vec![],
            Role::Roof => ROOF.map(String::from).to_vec(),
            Role::Paint => colour_names(&kind.colours()[..self.count(kind)]),
            Role::Tyres => crate::tuning::tyre_choices(kind).iter().map(|s| s.key().to_string()).collect(),
            Role::Engine => kind.engines().iter().map(|(c, _)| c.to_string()).collect(),
        }
    }

    fn named(&self, kind: CarKind, name: &str) -> Option<usize> {
        self.values(kind).iter().position(|n| n == name.trim())
    }

    /// A `Paint`'s choice by its colour's name.
    fn colour_named(&self, kind: CarKind, name: &str) -> Option<usize> {
        super::game::colour_named(kind.colours(), name).filter(|c| *c < self.count(kind))
    }

    /// The choice that its flag's value `a` names (None: none of them).
    pub fn parse(&self, kind: CarKind, a: &str) -> Option<usize> {
        if self.does != Role::Paint {
            return self.named(kind, a);
        }
        let by_number = self.flag.as_ref().is_some_and(|f| f.by_number);
        match a.trim().parse::<usize>() {
            // (A larger number goes round again.)
            Ok(n) if by_number => Some(n % self.count(kind)),
            _ => self.colour_named(kind, a),
        }
    }

    /// What its flag takes, for `--help` and for the message for a bad value.
    pub fn flag_values(&self, kind: CarKind) -> Vec<String> {
        let mut names = self.values(kind);
        if self.does == Role::Roof {
            // (open, then closed)
            names.reverse();
        }
        names
    }

    /// Whether a choice in the drawer is saved there and then: a setting's is; a kept
    /// part's is saved as it changes on the car (`save_on_change`), a fitted part's never.
    fn saved_when_chosen(&self) -> bool {
        self.saved.is_some() && !self.holder().is_part()
    }
}

/// The states of a roof that opens, by choice.
const ROOF: [&str; 2] = ["closed", "open"];

/// Colours' names as a paint's flag takes them: `-` for `_`.
fn colour_names(colours: &[crate::vehicles::Colour]) -> Vec<String> {
    (colours.iter())
        .map(|(name, _)| name.replace('_', "-"))
        .collect()
}

/// A car's options that have a flag, each with its place, in the order the command line lists
/// and reads them: the paint first, then the rest in the options' order.
pub fn flags(kind: CarKind) -> Vec<(usize, &'static CarOption, &'static Flag)> {
    let mut all: Vec<_> = (kind.options().iter().enumerate())
        .filter_map(|(i, o)| Some((i, o, o.flag.as_ref()?)))
        .collect();
    all.sort_by_key(|(_, o, _)| o.does != Role::Paint);
    all
}

/// The cars that have an option with flag `name`, in their order, each with that option.
pub fn flag_owners(name: &str) -> Vec<(CarKind, &'static CarOption, &'static Flag)> {
    CarKind::all()
        .filter_map(|k| {
            let (_, o, f) = flags(k).into_iter().find(|(_, _, f)| f.name == name)?;
            Some((k, o, f))
        })
        .collect()
}

/// Every flag name the cars' options have, once each, in the cars' order (each car's
/// as `flags` lists them).
pub fn flag_names() -> Vec<&'static str> {
    let mut names: Vec<&str> = Vec::new();
    for (_, _, f) in CarKind::all().flat_map(flags) {
        if !names.contains(&f.name.as_str()) {
            names.push(&f.name);
        }
    }
    names
}

/// The flags given in `args` for a run driving `driving`, checked against the car each
/// belongs to (`flag_owner`): a value that car's option does not take is an error naming
/// what it takes. (The command line's own check, `cli::check`, has already refused a
/// value that no car with the flag takes; this one settles a flag two cars share.)
pub fn check_args(args: &[String], driving: CarKind) -> Result<(), String> {
    for name in flag_names() {
        let Some(owner) = flag_owner(name, driving) else {
            continue;
        };
        let given = args
            .iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1));
        for (_, o, f) in flags(owner) {
            let Some(a) = given.filter(|_| f.name == name && f.value.is_some()) else {
                continue;
            };
            if o.parse(owner, a).is_none() {
                return Err(format!(
                    "{name} {a}: '{a}' is not one of {}'s: {}",
                    owner.label(),
                    o.flag_values(owner).join(", ")
                ));
            }
        }
    }
    Ok(())
}

/// The choice of part option `o` fitted to car `kind`'s parameters `p` (None: not one of
/// its choices).
fn part_on(kind: CarKind, o: &CarOption, p: &CarParams) -> Option<usize> {
    match o.does {
        Role::Tyres => crate::tuning::tyres_of(kind, p).map(|s| s.index),
        Role::Engine => {
            let cur = crate::control::engine_code(&p.engine);
            kind.engines().iter().position(|(c, _)| *c == cur)
        }
        _ => None,
    }
}

/// Fit choice `v` of part option `o` to car `kind`'s parameters.
fn fit_part(kind: CarKind, o: &CarOption, p: &mut CarParams, v: usize) {
    match o.does {
        Role::Tyres => {
            if let Some(&set) = crate::tuning::tyre_choices(kind).get(v) {
                crate::tuning::fit_tyres(p, set);
            }
        }
        Role::Engine => {
            if let Some(e) = kind.engines().get(v).and_then(|(c, _)| kind.engine(c).ok()) {
                p.engine = e;
            }
        }
        _ => {}
    }
}

/// Fit choice `v` of part option `i` to the car being driven, as it stands (the engine
/// swapped, a tyre set fitted through `SimCar::apply_params`).
fn fit_part_now(sim: &mut SimCar, i: usize, v: usize) -> Result<(), String> {
    let kind = sim.kind;
    let o = &kind.options()[i];
    match o.does {
        Role::Engine => match kind.engines().get(v) {
            Some(&(code, _)) => sim.set_engine(code),
            None => Ok(()),
        },
        _ => {
            let mut p = sim.car.params().clone();
            fit_part(kind, o, &mut p, v);
            sim.apply_params(p).map(|_| ())
        }
    }
}

/// The run's option store: one value per option of every car, starting at the defaults.
fn store() -> &'static [Vec<AtomicUsize>] {
    static STORE: OnceLock<Vec<Vec<AtomicUsize>>> = OnceLock::new();
    STORE.get_or_init(|| {
        CarKind::read()
            .map(|k| k.options().iter().map(|o| AtomicUsize::new(o.default())).collect())
            .collect()
    })
}

/// Option `i` of car `kind` in this run's store.
pub fn stored(kind: CarKind, i: usize) -> usize {
    store()[kind.index()][i].load(Ordering::Relaxed)
}

/// Set option `i` of car `kind` in this run's store (wrapped to its choices).
pub fn set_stored(kind: CarKind, i: usize, v: usize) {
    let n = kind.options()[i].count(kind).max(1);
    store()[kind.index()][i].store(v % n, Ordering::Relaxed);
}

/// The car's option of this role, by index.
pub fn find(kind: CarKind, role: Role) -> Option<usize> {
    kind.options().iter().position(|o| o.does == role)
}

/// The car's paint for this run, if it has a paint option.
pub fn paint(kind: CarKind) -> Option<usize> {
    find(kind, Role::Paint).map(|i| stored(kind, i))
}

/// Whether the car's roof is open in this run (None: it has no roof that opens).
pub fn roof_open(kind: CarKind) -> Option<bool> {
    find(kind, Role::Roof).map(|i| stored(kind, i) == 1)
}

/// Open or close the car's roof (false: it has none, nothing changes).
pub fn toggle_roof(kind: CarKind) -> bool {
    let Some(i) = find(kind, Role::Roof) else {
        return false;
    };
    set_stored(kind, i, 1 - stored(kind, i).min(1));
    true
}

/// A car's option values, one per option.
pub type Values = Vec<usize>;

pub fn defaults(kind: CarKind) -> Values {
    kind.options().iter().map(|o| o.default()).collect()
}

/// The parts every car keeps (`Holder::Kept`), held by the sim (`SimCar::kept`): their values
/// for the car's next choice and for saving, and a mark per car that they changed.
#[derive(Clone, Debug)]
pub struct KeptParts {
    /// Per car (`CarKind::index`), one value per option (only the kept parts' and who
    /// changes gear are read).
    values: Vec<Values>,
    changed: Vec<bool>,
}

impl Default for KeptParts {
    fn default() -> Self {
        KeptParts {
            values: CarKind::read().map(defaults).collect(),
            changed: CarKind::read().map(|_| false).collect(),
        }
    }
}

impl KeptParts {
    /// Whether car `kind`'s kept parts changed since the mark was last taken.
    #[cfg(test)]
    pub fn changed(&self, kind: CarKind) -> bool {
        self.changed[kind.index()]
    }
}

/// Whether the car keeps parts from one choice of it to the next (`Holder::Kept`).
pub fn keeps_parts(kind: CarKind) -> bool {
    kind.options()
        .iter()
        .any(|o| o.holder() == Holder::Kept)
}

/// Car `kind`'s parameters as it comes when chosen: its default setup with the parts it
/// keeps fitted, in the options' order.
pub fn kept_params(kind: CarKind, sim: &SimCar) -> CarParams {
    let mut p = kind.params();
    for (i, o) in kind.options().iter().enumerate() {
        if o.holder() == Holder::Kept {
            fit_part(kind, o, &mut p, sim.kept.values[kind.index()][i]);
        }
    }
    p
}

/// Who changes the gears of car `kind`: as it was last chosen for it; for one that does not ask,
/// as its file has it (with synchromesh: no matter, so as it stands).
pub fn assist_of(kind: CarKind, sim: &SimCar) -> bool {
    match find(kind, Role::ShiftAssist) {
        Some(i) => sim.kept.values[kind.index()][i] == 0,
        None => kind.file().params().driveline.crash_box.map_or(sim.shift_assist, |c| c.assist),
    }
}

/// Hold who changes gear now for the car driven; one that does not ask holds it for all that do.
pub fn hold_assist(sim: &mut SimCar) {
    let its = find(sim.kind, Role::ShiftAssist).is_some();
    for kind in CarKind::all().filter(|k| !its || *k == sim.kind) {
        if let Some(i) = find(kind, Role::ShiftAssist) {
            sim.kept.values[kind.index()][i] = usize::from(!sim.shift_assist);
        }
    }
}

/// While a car that keeps parts is driven: they take what is fitted now, and a change is
/// marked for saving. Called wherever the car's parameters change (`SimCar::apply_params`,
/// `SimCar::set_engine`), so every way of changing them (key, drawer, control channel,
/// setups) keeps them in step.
pub fn follow(sim: &mut SimCar) {
    let kind = sim.kind;
    for (i, o) in kind.options().iter().enumerate() {
        if o.holder() == Holder::Kept {
            let Some(v) = part_on(kind, o, sim.car.params()) else {
                continue;
            };
            let held = &mut sim.kept.values[kind.index()][i];
            if *held != v {
                *held = v;
                sim.kept.changed[kind.index()] = true;
            }
        }
    }
}

/// Whether car `kind`'s kept parts changed since this was last asked (the mark cleared).
fn take_changed(sim: &mut SimCar, kind: CarKind) -> bool {
    std::mem::take(&mut sim.kept.changed[kind.index()])
}

/// The car's options as saved (the defaults for anything missing or unreadable).
pub fn load_from(path: &std::path::Path, kind: CarKind) -> Values {
    let mut v = defaults(kind);
    let Some(doc) = crate::store::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return v;
    };
    for (o, x) in kind.options().iter().zip(&mut v) {
        let keys = o.saved.iter().chain(&o.saved_earlier);
        if let Some(i) = keys.map(|key| &doc[key]).find(|v| !v.is_null()).and_then(|v| o.read(kind, v)) {
            *x = i;
        }
    }
    v
}

/// Save the car's options kept in `car.json`; the file's other entries are kept.
pub fn save_to(path: &std::path::Path, kind: CarKind, v: &[usize]) -> Result<(), String> {
    for (o, &x) in kind.options().iter().zip(v) {
        if let Some(key) = &o.saved {
            super::save_entry(path, key, o.write(kind, x))?;
        }
    }
    Ok(())
}

/// The car whose option flag `name` is in a run driving `driving`: the driven car's if
/// it has an option with that flag, else the first car in the cars' order that has one.
fn flag_owner(name: &str, driving: CarKind) -> Option<CarKind> {
    let has = |k: CarKind| {
        k.options()
            .iter()
            .any(|o| o.flag.as_ref().is_some_and(|f| f.name == name))
    };
    if has(driving) {
        Some(driving)
    } else {
        CarKind::all().find(|&k| has(k))
    }
}

/// The car's options for this run: the saved ones (not in tool runs), then the
/// command-line flags it owns (`flag_owner`) for this run only. (A value a flag does not
/// take never gets here: `cli::check` and `check_args` stop the run first.)
pub fn from_args(args: &[String], tool_run: bool, kind: CarKind, driving: CarKind) -> Values {
    let mut v = if tool_run {
        defaults(kind)
    } else {
        load_from(&super::file(), kind)
    };
    let arg = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
    };
    for (i, o, f) in flags(kind) {
        if flag_owner(&f.name, driving) != Some(kind) {
            continue;
        }
        let set = match f.value {
            None => args.contains(&f.name).then_some(1),
            Some(_) => arg(&f.name).and_then(|a| o.parse(kind, a)),
        };
        if let Some(x) = set {
            v[i] = x;
        }
    }
    v
}

/// Every car's options for this run (`from_args`), in `CarKind::all`'s order.
pub fn all_from_args(args: &[String], tool_run: bool, driving: CarKind) -> Vec<Values> {
    CarKind::all()
        .map(|k| from_args(args, tool_run, k, driving))
        .collect()
}

/// The car's options as they stand in this run (to save them): the store's, the sim's,
/// the kept parts' and, while it is driven, the parts fitted (else their defaults).
pub fn now(kind: CarKind, sim: &SimCar) -> Values {
    kind.options()
        .iter()
        .enumerate()
        .map(|(i, o)| match o.holder() {
            Holder::Store => stored(kind, i),
            Holder::Sim => sim.kept.values[kind.index()][i],
            Holder::Kept => sim.kept.values[kind.index()][i],
            Holder::Fitted => (sim.kind == kind)
                .then(|| part_on(kind, o, sim.car.params()))
                .flatten()
                .unwrap_or(o.default()),
        })
        .collect()
}

/// Take values for the car's options at the start of a run: into the store ...
pub fn put_stored(kind: CarKind, v: &[usize]) {
    for (i, o) in kind.options().iter().enumerate() {
        if o.holder() == Holder::Store {
            set_stored(kind, i, v[i]);
        }
    }
}

/// ... and into the sim (its own settings and the parts the car keeps; fitted now if it
/// is the car).
pub fn put_held(kind: CarKind, sim: &mut SimCar, v: &[usize]) {
    for (i, o) in kind.options().iter().enumerate() {
        match o.holder() {
            Holder::Sim if sim.kind == kind => sim.set_shift_assist(v[i] == 0),
            Holder::Sim => sim.kept.values[kind.index()][i] = v[i],
            Holder::Kept if sim.kind == kind => {
                if let Err(e) = fit_part_now(sim, i, v[i]) {
                    bevy::log::warn!("{e}");
                }
            }
            Holder::Kept => sim.kept.values[kind.index()][i] = v[i] % o.count(kind).max(1),
            Holder::Store | Holder::Fitted => {}
        }
    }
}

/// The start of a game run once the sim is made: every car's options the sim holds from
/// `values` (`all_from_args`, in `CarKind::all`'s order), then the car of the run chosen
/// with the parts it keeps.
pub fn start(sim: &mut Sim, car: CarKind, values: &[Values]) {
    for (kind, v) in CarKind::all().zip(values) {
        put_held(kind, &mut sim.cars[0], v);
    }
    // (Nothing happens for the start car.)
    sim.set_car(0, car);
}

/// Save the car's options as they stand now.
pub fn save_now(kind: CarKind, sim: &SimCar) -> Result<(), String> {
    save_to(&super::file(), kind, &now(kind, sim))
}

/// The drawer's choices for option `i` of the car being driven: (label, hover text).
pub fn choices(sim: &SimCar, i: usize) -> Vec<(String, Option<&'static str>)> {
    let o = &sim.kind.options()[i];
    let hover = o.hover.as_deref();
    match o.does {
        Role::ShiftAssist | Role::Roof => (o.choices.iter())
            .map(|(label, hover)| (label.clone(), Some(hover.as_str())))
            .collect(),
        Role::Paint => sim.kind.colours()[..o.count(sim.kind)]
            .iter()
            .map(|(name, _)| (name.replace('_', " "), hover))
            .collect(),
        Role::Tyres => crate::tuning::tyre_choices(sim.kind)
            .iter()
            .map(|s| (s.name().to_string(), hover))
            .collect(),
        Role::Engine => (sim.kind.engines().iter())
            .map(|&(_, l)| (l.to_string(), hover))
            .collect(),
    }
}

/// The drawer's current choice of option `i` of the car being driven: a part's as fitted,
/// else the option's value.
pub fn current(sim: &SimCar, i: usize) -> Option<usize> {
    let kind = sim.kind;
    let o = &kind.options()[i];
    if o.holder().is_part() {
        part_on(kind, o, sim.car.params())
    } else {
        Some(now(kind, sim)[i])
    }
}

/// Choose `choice` for option `i` of the car being driven (the drawer): a part fitted to
/// the car now, a setting set. Returns whether to save the car's options now.
pub fn choose(sim: &mut SimCar, i: usize, choice: usize) -> Result<bool, String> {
    let kind = sim.kind;
    let o = &kind.options()[i];
    if choice >= o.count(kind) {
        return Ok(false);
    }
    match o.holder() {
        Holder::Store => set_stored(kind, i, choice),
        Holder::Sim => sim.set_shift_assist(choice == 0),
        Holder::Kept | Holder::Fitted => fit_part_now(sim, i, choice)?,
    }
    Ok(o.saved_when_chosen())
}

/// The engine after `cur` among car `kind`'s (the engine key; the first if `cur` is none
/// of them).
pub fn next_engine(kind: CarKind, cur: &str) -> &'static str {
    let engines = kind.engines();
    let next = engines
        .iter()
        .position(|(code, _)| *code == cur)
        .map_or(0, |i| (i + 1) % engines.len());
    engines[next].0
}

/// Save a car's kept parts with its options whenever they change in a game run, however
/// they were changed (the engine key, the drawer, the control channel, a setup loaded or
/// reset: `Holder::Kept`). Tool runs save nothing.
pub fn save_on_change(
    mut sim: bevy::prelude::ResMut<crate::SimRes>,
    choice: Option<bevy::prelude::Res<super::CarChoice>>,
) {
    for kind in CarKind::all() {
        if !take_changed(&mut sim.0.cars[0], kind) {
            continue;
        }
        if choice.as_ref().is_some_and(|c| c.persist) {
            if let Err(e) = save_now(kind, &sim.0.cars[0]) {
                bevy::log::warn!("{e}");
            }
        }
    }
}

/// Drop the marks of kept parts changed (options set from the command line are for the
/// run, not saved).
pub fn clear_changed(sim: &mut SimCar) {
    for kind in CarKind::all() {
        take_changed(sim, kind);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicles::PALETTE;
    use crate::cars::PeperinaTyres;

    /// Every car's options are well formed: one option per role, defaults among the
    /// choices, each saved key used once and each flag once on a car, a saved value read
    /// back as written, a palette within the palette, a roof that opens or not; and how
    /// each behaves follows from its holder: a part (tyres, engine) is kept or only fitted,
    /// a fitted part is neither saved nor set from the command line, a setting is saved
    /// as soon as it is chosen.
    #[test]
    fn every_cars_options_are_well_formed() {
        let mut keys = Vec::new();
        // (The store and the kept parts are built in `ALL`'s order and read by `kind as
        // usize`.)
        for (i, kind) in CarKind::ALL.into_iter().enumerate() {
            assert_eq!(
                kind.index(), i,
                "{kind:?} not at its own place in CarKind::ALL"
            );
        }
        for kind in CarKind::ALL {
            let mut roles = Vec::new();
            let mut flags = Vec::new();
            for o in kind.options() {
                let what = format!("{kind:?} {}", o.label);
                let n = o.count(kind);
                assert!(o.default() < n, "{what}");
                assert!(
                    !roles.contains(&o.does),
                    "{what}: a second {:?} option",
                    o.does
                );
                roles.push(o.does);
                if let Some(f) = &o.flag {
                    assert!(!flags.contains(&&f.name), "{what}: {} twice", f.name);
                    flags.push(&f.name);
                    assert_eq!(flag_owner(&f.name, kind), Some(kind), "{what}");
                }
                if let Some(key) = &o.saved {
                    assert!(!keys.contains(&key), "{key} saved twice");
                    keys.push(key);
                    for x in 0..n {
                        assert_eq!(o.read(kind, &o.write(kind, x)), Some(x), "{kind:?} {key} {x}");
                    }
                }
                // What it offers fits what it does.
                match o.does {
                    Role::Tyres => assert!(kind.file().physics.tyres.len() > 1, "{what}"),
                    Role::Engine => assert!(kind.engine_swap(), "{what}"),
                    Role::Paint => assert!(n <= kind.colours().len(), "{what}"),
                    Role::Roof | Role::ShiftAssist => assert_eq!(n, 2, "{what}"),
                }
                // How it behaves follows from its holder.
                let part = matches!(o.does, Role::Tyres | Role::Engine);
                assert_eq!(
                    o.holder().is_part(),
                    part,
                    "{what}: a part is kept or fitted, a setting neither"
                );
                if o.holder() == Holder::Fitted {
                    assert!(
                        o.saved.is_none() && o.flag.is_none(),
                        "{what}: a fitted part is the parameters' alone"
                    );
                }
                assert_eq!(o.saved_when_chosen(), o.saved.is_some() && !part, "{what}");
            }
            // A car with a paint option is painted by it; one drawn from a vehicle model
            // without one has a colour of its own.
            let vehicle = crate::vehicles::VehicleKind::ALL.iter().any(|k| k.car() == Some(kind));
            assert_eq!(
                kind.game().paint.is_some(),
                vehicle && paint(kind).is_none(),
                "{kind:?}"
            );
        }
        // Each flag belongs to the car driven if it has it, else to the one car that has it.
        assert_eq!(
            flag_owner("--tyres", CarKind::Scheggia),
            Some(CarKind::Peperina)
        );
        assert_eq!(
            flag_owner("--paint", CarKind::Peperina),
            Some(CarKind::Piera)
        );
        assert_eq!(
            flag_owner("--livery", CarKind::Peperina),
            Some(CarKind::Peperina)
        );
        // (spelt in two parts: `cli`'s test reads the sources for whole flag names)
        assert_eq!(flag_owner(concat!("--", "wings"), CarKind::Scheggia), None);
    }

    /// Each car's drawer rows as the drawer showed them before the options were described
    /// once for every car: the rows in order, each choice's label and hover text, and
    /// which rows wrap.
    #[test]
    fn drawer_rows_as_before() {
        let palette =
            |n: usize, hover: Option<&'static str>| -> Vec<(String, Option<&'static str>)> {
                PALETTE[..n]
                    .iter()
                    .map(|(name, _)| (name.replace('_', " "), hover))
                    .collect()
            };
        let fixed = |c: &[(&str, &'static str)]| -> Vec<(String, Option<&'static str>)> {
            c.iter().map(|&(l, h)| (l.to_string(), Some(h))).collect()
        };
        let piera_tyres =
            "fit this set to all four wheels at the present pressures (kept in a saved setup)";
        let peperina_tyres = "fit this set to all four wheels at its usual pressures (saved for the next run, kept in a saved setup)";
        let cup_engine = "swap the engine (the engine key does the same; saved for the next run)";
        let want: Vec<(CarKind, Vec<(&str, bool, Vec<(String, Option<&'static str>)>)>)> = vec![
            (CarKind::Scheggia, vec![]),
            (CarKind::Camoscio, vec![]),
            (
                CarKind::Piera,
                vec![
                    (
                        "Gear changes",
                        false,
                        fixed(&[
                            ("assisted", "no synchromesh: the car double-declutches and matches the revs for you (a change takes 1 to 2 s)"),
                            ("by hand", "the lever does only what you do: shift once for neutral, bring the engine to the next gear's speed, shift again (see the manual)"),
                        ]),
                    ),
                    ("Tyres", false, fixed(&[("125 R 12 radial", piera_tyres), ("125-12 cross-ply", piera_tyres)])),
                    ("Paint", true, palette(crate::vehicles::CLASSIC_COLOURS, None)),
                    (
                        "Sunroof",
                        false,
                        fixed(&[
                            ("closed", "the fabric roof drawn forward and clipped to the screen's top"),
                            ("open", "the fabric roof folded back over the rear seats (the sunroof key does the same)"),
                        ]),
                    ),
                ],
            ),
            (
                CarKind::Peperina,
                vec![
                    ("Tyres", false, fixed(&[("slick 20.0x8.0-13", peperina_tyres), ("175/65 R14 road", peperina_tyres)])),
                    ("Engine", false, fixed(&[("1.6 cup / 130 bhp", cup_engine), ("1.6 free intake / 168 bhp", cup_engine)])),
                    ("Livery", true, palette(crate::vehicles::PALETTE.len(), None)),
                ],
            ),
        ];
        for (kind, rows) in want {
            let mut sim = Sim::new();
            sim.set_car(0, kind);
            let labels: Vec<&str> = kind.options().iter().map(|o| o.label.as_str()).collect();
            assert_eq!(
                labels,
                rows.iter().map(|r| r.0).collect::<Vec<_>>(),
                "{kind:?}"
            );
            for (i, (label, wrap, choices_want)) in rows.into_iter().enumerate() {
                assert_eq!(kind.options()[i].does == Role::Paint, wrap, "{kind:?} {label}");
                assert_eq!(choices(&sim.cars[0], i), choices_want, "{kind:?} {label}");
            }
        }
    }

    /// Choosing in the drawer: each option's effect, and whether the car's options are
    /// saved there and then. The city car's gear changes, paint and roof are; its tyres
    /// (a fitted part) are not. The cup hatchback's tyres and engine are not saved there
    /// but marked changed (and saved by `save_on_change`); its livery is.
    #[test]
    fn choosing_in_the_drawer() {
        let _lock = super::super::SUNROOF_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let row = |k: CarKind, r: Role| find(k, r).unwrap();
        let tyres = |s: &Sim| {
            crate::tuning::tyres_of(s.cars[0].kind, s.cars[0].car.params()).map(|t| t.key())
        };

        let piera = CarKind::Piera;
        let mut s = Sim::new();
        s.set_car(0, piera);
        assert_eq!(
            choose(&mut s.cars[0], row(piera, Role::ShiftAssist), 1),
            Ok(true)
        );
        assert!(!s.cars[0].shift_assist);
        assert_eq!(current(&s.cars[0], row(piera, Role::ShiftAssist)), Some(1));
        assert_eq!(choose(&mut s.cars[0], row(piera, Role::Tyres), 1), Ok(false));
        assert_eq!(tyres(&s), Some("cross-ply"));
        assert_eq!(current(&s.cars[0], row(piera, Role::Tyres)), Some(1));
        assert!(!s.cars[0].kept.changed(piera), "la Piera keeps no parts");
        let was = paint(piera).unwrap();
        let other = (was + 1) % crate::vehicles::CLASSIC_COLOURS;
        assert_eq!(
            choose(&mut s.cars[0], row(piera, Role::Paint), other),
            Ok(true)
        );
        assert_eq!((paint(piera), piera.paint()), (Some(other), other));
        set_stored(piera, row(piera, Role::Paint), was);
        let open = roof_open(piera).unwrap();
        assert_eq!(
            choose(&mut s.cars[0], row(piera, Role::Roof), usize::from(!open)),
            Ok(true)
        );
        assert_eq!(roof_open(piera), Some(!open));
        set_stored(piera, row(piera, Role::Roof), usize::from(open));
        // Past the choices: nothing.
        assert_eq!(choose(&mut s.cars[0], row(piera, Role::Tyres), 2), Ok(false));
        assert_eq!(tyres(&s), Some("cross-ply"));

        let peperina = CarKind::Peperina;
        s.set_car(0, peperina);
        assert!(!s.cars[0].kept.changed(peperina));
        assert_eq!(choose(&mut s.cars[0], row(peperina, Role::Tyres), 1), Ok(false));
        assert_eq!(tyres(&s), Some("road"));
        assert!(s.cars[0].kept.changed(peperina));
        clear_changed(&mut s.cars[0]);
        assert_eq!(choose(&mut s.cars[0], row(peperina, Role::Engine), 1), Ok(false));
        assert_eq!(s.cars[0].car.params().engine.id, "1.6f");
        assert_eq!(current(&s.cars[0], row(peperina, Role::Engine)), Some(1));
        assert!(s.cars[0].kept.changed(peperina));
        let v = now(peperina, &s.cars[0]);
        assert_eq!(
            (v[row(peperina, Role::Tyres)], v[row(peperina, Role::Engine)]),
            (1, 1)
        );
        let was = paint(peperina).unwrap();
        let other = (was + 1) % crate::vehicles::PALETTE.len();
        assert_eq!(
            choose(&mut s.cars[0], row(peperina, Role::Paint), other),
            Ok(true)
        );
        assert_eq!(peperina.paint(), other);
        set_stored(peperina, row(peperina, Role::Paint), was);
    }

    /// A run started with `--car peperina --tyres road --engine 1.6f` (as `main` does
    /// it): the car comes with those parts fitted, and nothing is marked for saving.
    #[test]
    fn start_with_kept_parts_from_the_command_line() {
        let args: Vec<String> = [
            "7m",
            "--car",
            "peperina",
            "--tyres",
            "road",
            "--engine",
            "1.6f",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let car = super::super::from_args(&args, true);
        assert_eq!(car, CarKind::Peperina);
        let values = all_from_args(&args, true, car);
        let mut s = Sim::new();
        start(&mut s, car, &values);
        assert_eq!(s.cars[0].kind, car);
        assert_eq!(
            crate::tuning::tyres_of(car, s.cars[0].car.params()).map(|t| t.key()),
            Some("road")
        );
        assert_eq!(s.cars[0].car.params().engine.id, "1.6f");
        // (The command line's choice is not marked changed: it is saved only once changed
        // in the game.)
        assert!(!s.cars[0].kept.changed(car));
        // The next choice of it comes with them too.
        s.set_car(0, CarKind::Scheggia);
        s.set_car(0, car);
        assert_eq!(
            crate::tuning::tyres_of(car, s.cars[0].car.params()).map(|t| t.key()),
            Some("road")
        );
        assert_eq!(s.cars[0].car.params().engine.id, "1.6f");
        assert!(!s.cars[0].kept.changed(car));
    }

    /// The engine key goes round the car's engines.
    #[test]
    fn engine_key_cycles_the_cars_engines() {
        assert_eq!(next_engine(CarKind::Scheggia, "2.0"), "1.6");
        assert_eq!(next_engine(CarKind::Scheggia, "1.6"), "2.0");
        assert_eq!(next_engine(CarKind::Peperina, "1.6c"), "1.6f");
        assert_eq!(next_engine(CarKind::Peperina, "1.6f"), "1.6c");
        // (An engine not among them: the first.)
        assert_eq!(next_engine(CarKind::Peperina, "1.6r"), "1.6c");
        assert_eq!(next_engine(CarKind::Piera, "0.5"), "0.5");
    }

    /// Who changes gear is each car's own: what is put for a car that is not driven waits for it.
    #[test]
    fn who_changes_gear_is_held_for_each_car() {
        let piera = CarKind::Piera;
        let row = find(piera, Role::ShiftAssist).unwrap();
        let mut s = Sim::new();
        let mut v = defaults(piera);
        v[row] = 1;
        put_held(piera, &mut s.cars[0], &v);
        assert!(s.cars[0].shift_assist, "the car driven does not ask");
        assert_eq!(now(piera, &s.cars[0])[row], 1);
        s.set_car(0, piera);
        assert!(!s.cars[0].shift_assist);
        assert!(!s.cars[0].car.params().driveline.crash_box.as_ref().unwrap().assist);
        s.set_car(0, CarKind::Camoscio);
        assert_eq!(now(piera, &s.cars[0])[row], 1, "it waits for her");
    }

    /// The city car's options as they stand: who changes gear read from the sim, the tyres
    /// fitted while it is driven (else their default).
    #[test]
    fn piera_options_now_read_the_sim() {
        let piera = CarKind::Piera;
        let row = |r: Role| find(piera, r).unwrap();
        let mut s = Sim::new();
        assert_eq!(now(piera, &s.cars[0])[row(Role::ShiftAssist)], 0, "assisted");
        s.cars[0].set_shift_assist(false);
        assert_eq!(now(piera, &s.cars[0])[row(Role::ShiftAssist)], 1, "by hand");
        s.set_car(0, piera);
        assert_eq!(
            now(piera, &s.cars[0])[row(Role::ShiftAssist)],
            1,
            "kept across cars"
        );
        choose(&mut s.cars[0], row(Role::Tyres), 1).unwrap();
        assert_eq!(now(piera, &s.cars[0])[row(Role::Tyres)], 1);
        s.set_car(0, CarKind::Scheggia);
        assert_eq!(now(piera, &s.cars[0])[row(Role::Tyres)], 0);
    }

    /// `car.json` files laid out as la Piera's and la Peperina's options wrote them before
    /// the options were described once for every car (with today's keys) load to the same
    /// values.
    #[test]
    fn old_option_files_load_the_same() {
        let dir = std::env::temp_dir().join(format!("m7-old-options-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("car.json");
        let palette = |n: &str| {
            crate::vehicles::PALETTE
                .iter()
                .position(|(p, _)| *p == n)
                .unwrap()
        };
        std::fs::write(
            &path,
            "{\"car\":\"piera\",\"piera_paint\":\"ivory\",\"peperina_engine\":\"1.6f\",\"peperina_livery\":\"sea_blue\",\"peperina_tyres\":\"road\",\"shift_assist\":false,\"sunroof\":\"open\"}\n",
        )
        .unwrap();
        let piera = load_from(&path, CarKind::Piera);
        let peperina = load_from(&path, CarKind::Peperina);
        let at = |k: CarKind, r: Role, v: &Values| v[find(k, r).unwrap()];
        assert_eq!(at(CarKind::Piera, Role::ShiftAssist, &piera), 1, "by hand");
        assert_eq!(at(CarKind::Piera, Role::Paint, &piera), palette("ivory"));
        assert_eq!(at(CarKind::Piera, Role::Roof, &piera), 1, "open");
        assert_eq!(
            at(CarKind::Peperina, Role::Paint, &peperina),
            palette("sea_blue")
        );
        let tyres = PeperinaTyres::ALL[at(CarKind::Peperina, Role::Tyres, &peperina)];
        assert_eq!(tyres, PeperinaTyres::Road);
        assert_eq!(
            CarKind::Peperina.engines()[at(CarKind::Peperina, Role::Engine, &peperina)].0,
            "1.6f"
        );
        // The typed views of the two option sets read the same file alike.
        let c = super::super::load_options_from(&path);
        assert_eq!(
            (c.shift_assist, c.paint, c.sunroof_open),
            (false, palette("ivory"), true)
        );
        let u = super::super::load_peperina_options_from(&path);
        assert_eq!(
            (u.tyres, u.engine, u.livery),
            (PeperinaTyres::Road, "1.6f", palette("sea_blue"))
        );
        // Written back, the file is the same document.
        save_to(&path, CarKind::Piera, &piera).unwrap();
        save_to(&path, CarKind::Peperina, &peperina).unwrap();
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let want: Value = serde_json::from_str("{\"car\":\"piera\",\"piera_paint\":\"ivory\",\"peperina_engine\":\"1.6f\",\"peperina_livery\":\"sea_blue\",\"peperina_tyres\":\"road\",\"shift_assist\":false,\"sunroof\":\"open\"}").unwrap();
        assert_eq!(doc, want);
        // A file from before any option: every car on its defaults.
        std::fs::write(&path, "{\"car\": \"scheggia\"}\n").unwrap();
        for k in CarKind::ALL {
            assert_eq!(load_from(&path, k), defaults(k), "{k:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
