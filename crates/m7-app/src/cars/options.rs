//! A car's options (`CarDef::options`): the choices the driver makes about the car itself
//! (who changes gear, its tyres, its engine, its paint, its roof), each described once
//! (`CarOption`: its drawer row, its command-line flag, its key in `car.json`, what it
//! does), read, written and set here for every car alike.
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

/// One option of a car.
pub struct CarOption {
    /// The drawer row's name.
    pub label: &'static str,
    /// What it does.
    pub role: Role,
    /// What can be chosen.
    pub choices: Choices,
    /// The drawer's hover text over each choice (`Choices::Fixed` carry their own).
    pub hover: Option<&'static str>,
    /// The drawer row wraps (a long list).
    pub wrap: bool,
    /// The value unless another is chosen.
    pub default: usize,
    /// Where the value lives for the run.
    pub holder: Holder,
    /// How it is kept in `car.json` (None: not kept there).
    pub saved: Option<Saved>,
    /// The command-line flag that sets it for one run (None: none).
    pub flag: Option<Flag>,
}

/// What an option does (a car has at most one option of each).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Who changes gear on a gearbox without synchromesh (`SimCar::shift_assist`): choice 0
    /// the car (assisted), 1 the driver.
    ShiftAssist,
    /// The tyre set fitted (of its file's): a part (`Holder::Kept` or
    /// `Holder::Fitted`).
    Tyres,
    /// The engine fitted (`CarDef::engines`): a part (`Holder::Kept` or `Holder::Fitted`).
    Engine,
    /// The body's paint, a `vehicles::PALETTE` index (`CarKind::paint`).
    Paint,
    /// A roof that opens: choice 0 closed, 1 open (`car_view` draws it, the sunroof key
    /// moves it).
    Roof,
}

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

/// What an option offers.
#[derive(Clone, Copy, Debug)]
pub enum Choices {
    /// These, by label (and hover text).
    Fixed(&'static [(&'static str, Option<&'static str>)]),
    /// The first `n` colours of `vehicles::PALETTE`, by name.
    Palette(usize),
    /// The car's tyre sets, its file's.
    TyreSets,
    /// The car's engines (`CarDef::engines`).
    Engines,
}

/// Where an option's value lives for the run, which decides how it behaves.
#[derive(Clone, Copy)]
pub enum Holder {
    /// This run's option store (`stored`; the drawn car follows it). Saved when chosen.
    Store,
    /// The car in the sim (`sim::SimCar`): its value read and set through these. Saved
    /// when chosen.
    Sim {
        get: fn(&SimCar) -> usize,
        put: fn(&mut SimCar, usize),
    },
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

/// How an option is kept in `car.json`.
#[derive(Clone, Copy)]
pub struct Saved {
    pub key: &'static str,
    pub write: fn(usize) -> Value,
    /// None: missing or not one of its choices (the default stays).
    pub read: fn(&Value) -> Option<usize>,
}

/// An option's command-line flag. A flag belongs to the car being driven when it has an
/// option with that flag, else to the first car in the table's order that has one
/// (`flag_owner`): two cars may share a flag name. The command line's table (`cli`) lists
/// and checks every flag from here: nothing about a car's flag is written there.
#[derive(Clone, Copy)]
pub enum Flag {
    /// `--name VALUE`: `value` names the value in `--help` (`NAME`, `STATE`), `parse`
    /// reads it (None: not one of its choices) and `names` lists what it takes, for
    /// `--help` and for the message for a bad one.
    Value {
        name: &'static str,
        value: &'static str,
        parse: fn(&str) -> Option<usize>,
        names: fn(CarKind) -> Vec<String>,
        help: FlagHelp,
    },
    /// `--name` alone sets this choice.
    Switch {
        name: &'static str,
        choice: usize,
        help: FlagHelp,
    },
}

/// A flag's entry in `--help`.
#[derive(Clone, Copy)]
pub struct FlagHelp {
    /// What it does (lines of the help).
    pub about: &'static str,
    /// What holds when the flag is not given.
    pub default: &'static str,
    /// A whole example command line, without the leading `7m`.
    pub example: &'static str,
}

impl Flag {
    pub fn name(self) -> &'static str {
        match self {
            Flag::Value { name, .. } | Flag::Switch { name, .. } => name,
        }
    }

    pub fn help(self) -> FlagHelp {
        match self {
            Flag::Value { help, .. } | Flag::Switch { help, .. } => help,
        }
    }
}

/// A palette option's colour names as its flag takes them: the first `n` colours of
/// `vehicles::PALETTE`, `-` for `_`.
pub fn palette_names(n: usize) -> Vec<String> {
    crate::vehicles::PALETTE[..n]
        .iter()
        .map(|(name, _)| name.replace('_', "-"))
        .collect()
}

/// A car's tyre sets by key, as a tyres flag takes them.
pub fn tyre_set_keys(kind: CarKind) -> Vec<String> {
    crate::tuning::tyre_choices(kind)
        .iter()
        .map(|s| s.key().to_string())
        .collect()
}

/// A car's engines by code, as an engine flag takes them.
pub fn engine_codes(kind: CarKind) -> Vec<String> {
    kind.engines().iter().map(|(c, _)| c.to_string()).collect()
}

/// A car's options that have a flag, in the order the command line lists and reads them:
/// the paint first, then the rest in the options' order.
pub fn flags(kind: CarKind) -> Vec<(usize, Flag)> {
    let options = kind.def().options;
    let mut order: Vec<usize> = (0..options.len()).collect();
    order.sort_by_key(|&i| options[i].role != Role::Paint);
    order
        .into_iter()
        .filter_map(|i| options[i].flag.map(|f| (i, f)))
        .collect()
}

/// The cars that have an option with flag `name`, in the table's order, each with that
/// flag.
pub fn flag_owners(name: &str) -> Vec<(CarKind, Flag)> {
    CarKind::ALL
        .into_iter()
        .filter_map(|k| {
            flags(k)
                .into_iter()
                .find(|(_, f)| f.name() == name)
                .map(|(_, f)| (k, f))
        })
        .collect()
}

/// Every flag name the cars' options have, once each, in the table's order (each car's
/// as `flags` lists them).
pub fn flag_names() -> Vec<&'static str> {
    let mut names = Vec::new();
    for k in CarKind::ALL {
        for (_, f) in flags(k) {
            if !names.contains(&f.name()) {
                names.push(f.name());
            }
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
        for (_, f) in flags(owner) {
            if let (Flag::Value { parse, names, .. }, Some(a)) = (f, given) {
                if f.name() == name && parse(a).is_none() {
                    return Err(format!(
                        "{name} {a}: '{a}' is not one of {}'s: {}",
                        owner.label(),
                        names(owner).join(", ")
                    ));
                }
            }
        }
    }
    Ok(())
}

impl CarOption {
    /// How many choices it has on the car.
    pub fn count(&self, kind: CarKind) -> usize {
        match self.choices {
            Choices::Fixed(c) => c.len(),
            Choices::Palette(n) => n,
            Choices::TyreSets => crate::tuning::tyre_choices(kind).len(),
            Choices::Engines => kind.engines().len(),
        }
    }

    /// Whether a choice in the drawer is saved there and then: a setting's is; a kept
    /// part's is saved as it changes on the car (`save_on_change`), a fitted part's never.
    fn saved_when_chosen(&self) -> bool {
        self.saved.is_some() && !self.holder.is_part()
    }
}

/// The choice of part option `o` fitted to car `kind`'s parameters `p` (None: not one of
/// its choices).
fn part_on(kind: CarKind, o: &CarOption, p: &CarParams) -> Option<usize> {
    match o.choices {
        Choices::TyreSets => crate::tuning::tyres_of(kind, p).map(|s| s.index),
        Choices::Engines => {
            let cur = crate::control::engine_code(&p.engine);
            kind.engines().iter().position(|(c, _)| *c == cur)
        }
        Choices::Fixed(_) | Choices::Palette(_) => None,
    }
}

/// Fit choice `v` of part option `o` to car `kind`'s parameters.
fn fit_part(kind: CarKind, o: &CarOption, p: &mut CarParams, v: usize) {
    match o.choices {
        Choices::TyreSets => {
            if let Some(&set) = crate::tuning::tyre_choices(kind).get(v) {
                crate::tuning::fit_tyres(p, set);
            }
        }
        Choices::Engines => {
            if let Some(e) = kind.engines().get(v).and_then(|(c, _)| kind.engine(c).ok()) {
                p.engine = e;
            }
        }
        Choices::Fixed(_) | Choices::Palette(_) => {}
    }
}

/// Fit choice `v` of part option `i` to the car being driven, as it stands (the engine
/// swapped, a tyre set fitted through `SimCar::apply_params`).
fn fit_part_now(sim: &mut SimCar, i: usize, v: usize) -> Result<(), String> {
    let kind = sim.kind;
    let o = &kind.def().options[i];
    match o.choices {
        Choices::Engines => match kind.engines().get(v) {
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
        CarKind::ALL
            .iter()
            .map(|k| {
                k.def()
                    .options
                    .iter()
                    .map(|o| AtomicUsize::new(o.default))
                    .collect()
            })
            .collect()
    })
}

/// Option `i` of car `kind` in this run's store.
pub fn stored(kind: CarKind, i: usize) -> usize {
    store()[kind as usize][i].load(Ordering::Relaxed)
}

/// Set option `i` of car `kind` in this run's store (wrapped to its choices).
pub fn set_stored(kind: CarKind, i: usize, v: usize) {
    let n = kind.def().options[i].count(kind).max(1);
    store()[kind as usize][i].store(v % n, Ordering::Relaxed);
}

/// The car's option of this role, by index.
pub fn find(kind: CarKind, role: Role) -> Option<usize> {
    kind.def().options.iter().position(|o| o.role == role)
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
    kind.def().options.iter().map(|o| o.default).collect()
}

/// The parts every car keeps (`Holder::Kept`), held by the sim (`SimCar::kept`): their values
/// for the car's next choice and for saving, and a mark per car that they changed.
#[derive(Clone, Debug)]
pub struct KeptParts {
    /// Per car (`CarKind::ALL`'s order), one value per option (only the kept parts' are
    /// read).
    values: Vec<Values>,
    changed: Vec<bool>,
}

impl Default for KeptParts {
    fn default() -> Self {
        KeptParts {
            values: CarKind::ALL.iter().map(|&k| defaults(k)).collect(),
            changed: vec![false; CarKind::ALL.len()],
        }
    }
}

impl KeptParts {
    /// Whether car `kind`'s kept parts changed since the mark was last taken.
    #[cfg(test)]
    pub fn changed(&self, kind: CarKind) -> bool {
        self.changed[kind as usize]
    }
}

/// Whether the car keeps parts from one choice of it to the next (`Holder::Kept`).
pub fn keeps_parts(kind: CarKind) -> bool {
    kind.def()
        .options
        .iter()
        .any(|o| matches!(o.holder, Holder::Kept))
}

/// Car `kind`'s parameters as it comes when chosen: its default setup with the parts it
/// keeps fitted, in the options' order.
pub fn kept_params(kind: CarKind, sim: &SimCar) -> CarParams {
    let mut p = kind.params();
    for (i, o) in kind.def().options.iter().enumerate() {
        if let Holder::Kept = o.holder {
            fit_part(kind, o, &mut p, sim.kept.values[kind as usize][i]);
        }
    }
    p
}

/// While a car that keeps parts is driven: they take what is fitted now, and a change is
/// marked for saving. Called wherever the car's parameters change (`SimCar::apply_params`,
/// `SimCar::set_engine`), so every way of changing them (key, drawer, control channel,
/// setups) keeps them in step.
pub fn follow(sim: &mut SimCar) {
    let kind = sim.kind;
    for (i, o) in kind.def().options.iter().enumerate() {
        if let Holder::Kept = o.holder {
            let Some(v) = part_on(kind, o, sim.car.params()) else {
                continue;
            };
            let held = &mut sim.kept.values[kind as usize][i];
            if *held != v {
                *held = v;
                sim.kept.changed[kind as usize] = true;
            }
        }
    }
}

/// Whether car `kind`'s kept parts changed since this was last asked (the mark cleared).
fn take_changed(sim: &mut SimCar, kind: CarKind) -> bool {
    std::mem::take(&mut sim.kept.changed[kind as usize])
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
    for (o, x) in kind.def().options.iter().zip(&mut v) {
        if let Some(i) = o.saved.and_then(|s| (s.read)(&doc[s.key])) {
            *x = i;
        }
    }
    v
}

/// Save the car's options kept in `car.json`; the file's other entries are kept.
pub fn save_to(path: &std::path::Path, kind: CarKind, v: &[usize]) -> Result<(), String> {
    for (o, &x) in kind.def().options.iter().zip(v) {
        if let Some(s) = o.saved {
            super::save_entry(path, s.key, (s.write)(x))?;
        }
    }
    Ok(())
}

/// The car whose option flag `name` is in a run driving `driving`: the driven car's if
/// it has an option with that flag, else the first car in the table's order that has one.
fn flag_owner(name: &str, driving: CarKind) -> Option<CarKind> {
    let has = |k: CarKind| {
        k.def()
            .options
            .iter()
            .any(|o| o.flag.is_some_and(|f| f.name() == name))
    };
    if has(driving) {
        Some(driving)
    } else {
        CarKind::ALL.into_iter().find(|&k| has(k))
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
    for (i, flag) in flags(kind) {
        if flag_owner(flag.name(), driving) != Some(kind) {
            continue;
        }
        match flag {
            Flag::Switch { name, choice, .. } => {
                if args.iter().any(|a| a == name) {
                    v[i] = choice;
                }
            }
            Flag::Value { name, parse, .. } => {
                if let Some(x) = arg(name).and_then(|a| parse(a)) {
                    v[i] = x;
                }
            }
        }
    }
    v
}

/// Every car's options for this run (`from_args`), in `CarKind::ALL`'s order.
pub fn all_from_args(args: &[String], tool_run: bool, driving: CarKind) -> Vec<Values> {
    CarKind::ALL
        .iter()
        .map(|&k| from_args(args, tool_run, k, driving))
        .collect()
}

/// The car's options as they stand in this run (to save them): the store's, the sim's,
/// the kept parts' and, while it is driven, the parts fitted (else their defaults).
pub fn now(kind: CarKind, sim: &SimCar) -> Values {
    kind.def()
        .options
        .iter()
        .enumerate()
        .map(|(i, o)| match o.holder {
            Holder::Store => stored(kind, i),
            Holder::Sim { get, .. } => get(sim),
            Holder::Kept => sim.kept.values[kind as usize][i],
            Holder::Fitted => (sim.kind == kind)
                .then(|| part_on(kind, o, sim.car.params()))
                .flatten()
                .unwrap_or(o.default),
        })
        .collect()
}

/// Take values for the car's options at the start of a run: into the store ...
pub fn put_stored(kind: CarKind, v: &[usize]) {
    for (i, o) in kind.def().options.iter().enumerate() {
        if let Holder::Store = o.holder {
            set_stored(kind, i, v[i]);
        }
    }
}

/// ... and into the sim (its own settings and the parts the car keeps; fitted now if it
/// is the car).
pub fn put_held(kind: CarKind, sim: &mut SimCar, v: &[usize]) {
    for (i, o) in kind.def().options.iter().enumerate() {
        match o.holder {
            Holder::Sim { put, .. } => put(sim, v[i]),
            Holder::Kept if sim.kind == kind => {
                if let Err(e) = fit_part_now(sim, i, v[i]) {
                    bevy::log::warn!("{e}");
                }
            }
            Holder::Kept => sim.kept.values[kind as usize][i] = v[i] % o.count(kind).max(1),
            Holder::Store | Holder::Fitted => {}
        }
    }
}

/// The start of a game run once the sim is made: every car's options the sim holds from
/// `values` (`all_from_args`, in `CarKind::ALL`'s order), then the car of the run chosen
/// with the parts it keeps.
pub fn start(sim: &mut Sim, car: CarKind, values: &[Values]) {
    for (kind, v) in CarKind::ALL.into_iter().zip(values) {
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
    let o = &sim.kind.def().options[i];
    match o.choices {
        Choices::Fixed(c) => c.iter().map(|&(l, h)| (l.to_string(), h)).collect(),
        Choices::Palette(n) => crate::vehicles::PALETTE[..n]
            .iter()
            .map(|(name, _)| (name.replace('_', " "), o.hover))
            .collect(),
        Choices::TyreSets => crate::tuning::tyre_choices(sim.kind)
            .iter()
            .map(|s| (s.name().to_string(), o.hover))
            .collect(),
        Choices::Engines => sim
            .kind
            .engines()
            .iter()
            .map(|&(_, l)| (l.to_string(), o.hover))
            .collect(),
    }
}

/// The drawer's current choice of option `i` of the car being driven: a part's as fitted,
/// else the option's value.
pub fn current(sim: &SimCar, i: usize) -> Option<usize> {
    let kind = sim.kind;
    let o = &kind.def().options[i];
    if o.holder.is_part() {
        part_on(kind, o, sim.car.params())
    } else {
        Some(now(kind, sim)[i])
    }
}

/// Choose `choice` for option `i` of the car being driven (the drawer): a part fitted to
/// the car now, a setting set. Returns whether to save the car's options now.
pub fn choose(sim: &mut SimCar, i: usize, choice: usize) -> Result<bool, String> {
    let kind = sim.kind;
    let o = &kind.def().options[i];
    if choice >= o.count(kind) {
        return Ok(false);
    }
    match o.holder {
        Holder::Store => set_stored(kind, i, choice),
        Holder::Sim { put, .. } => put(sim, choice),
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
    for kind in CarKind::ALL {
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
    for kind in CarKind::ALL {
        take_changed(sim, kind);
    }
}

// Helpers for the cars' option descriptions.

/// A palette colour kept by name.
pub fn write_palette_name(v: usize) -> Value {
    serde_json::json!(crate::vehicles::PALETTE[v % crate::vehicles::PALETTE.len()].0)
}

#[cfg(test)]
mod tests {
    use super::*;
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
                kind as usize, i,
                "{kind:?} not at its own place in CarKind::ALL"
            );
        }
        for kind in CarKind::ALL {
            let def = kind.def();
            assert_eq!(def.kind, kind, "the table is in CarKind::ALL's order");
            let mut roles = Vec::new();
            let mut flags = Vec::new();
            for o in def.options {
                let what = format!("{kind:?} {}", o.label);
                let n = o.count(kind);
                assert!(o.default < n, "{what}");
                assert!(
                    !roles.contains(&o.role),
                    "{what}: a second {:?} option",
                    o.role
                );
                roles.push(o.role);
                if let Some(f) = o.flag {
                    assert!(!flags.contains(&f.name()), "{what}: {} twice", f.name());
                    flags.push(f.name());
                    assert_eq!(flag_owner(f.name(), kind), Some(kind), "{what}");
                }
                if let Some(s) = o.saved {
                    assert!(!keys.contains(&s.key), "{} saved twice", s.key);
                    keys.push(s.key);
                    for x in 0..n {
                        assert_eq!((s.read)(&(s.write)(x)), Some(x), "{kind:?} {} {x}", s.key);
                    }
                }
                // What it offers fits what it does.
                match o.role {
                    Role::Tyres => assert!(
                        matches!(o.choices, Choices::TyreSets) && kind.file().physics.tyres.len() > 1,
                        "{what}"
                    ),
                    Role::Engine => assert!(
                        matches!(o.choices, Choices::Engines) && kind.engine_swap(),
                        "{what}"
                    ),
                    Role::Paint => match o.choices {
                        Choices::Palette(n) => {
                            assert!(n <= crate::vehicles::PALETTE.len(), "{what}")
                        }
                        _ => panic!("{what}: a paint is a palette colour"),
                    },
                    Role::Roof | Role::ShiftAssist => {
                        assert!(
                            matches!(o.choices, Choices::Fixed(c) if c.len() == 2),
                            "{what}: two choices"
                        )
                    }
                }
                // How it behaves follows from its holder.
                let part = matches!(o.role, Role::Tyres | Role::Engine);
                assert_eq!(
                    o.holder.is_part(),
                    part,
                    "{what}: a part is kept or fitted, a setting neither"
                );
                if let Holder::Fitted = o.holder {
                    assert!(
                        o.saved.is_none() && o.flag.is_none(),
                        "{what}: a fitted part is the parameters' alone"
                    );
                }
                assert_eq!(o.saved_when_chosen(), o.saved.is_some() && !part, "{what}");
            }
            // A car with a paint option is painted by it; one drawn from a vehicle model
            // without one has a colour of its own.
            let vehicle = def.body.vehicle().is_some();
            assert_eq!(
                def.paint.is_some(),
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
                crate::vehicles::PALETTE[..n]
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
            let def = kind.def();
            let labels: Vec<&str> = def.options.iter().map(|o| o.label).collect();
            assert_eq!(
                labels,
                rows.iter().map(|r| r.0).collect::<Vec<_>>(),
                "{kind:?}"
            );
            for (i, (label, wrap, choices_want)) in rows.into_iter().enumerate() {
                assert_eq!(def.options[i].wrap, wrap, "{kind:?} {label}");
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
