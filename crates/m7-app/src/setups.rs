//! A car's setups, whoever asks for them (the setup drawer, the tuning port, the command line):
//! which there are and where they lie, reading one into the car's figures, the one path by which
//! a figure is changed, and what counts as changed from the car's default.

use crate::cars::CarKind;
use crate::sim::Sim;
use crate::tuning::{self, Tunable};
use m7_physics::engine::EngineParams;
use m7_physics::CarParams;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub fn valid_setup_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 64
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return Err(format!(
            "invalid setup name '{name}': use 1-64 characters of [a-z0-9_-]"
        ));
    }
    Ok(())
}

#[cfg(test)]
pub fn builtin_setup(name: &str) -> Option<&'static str> {
    builtin_setup_for(CarKind::Scheggia, name)
}

/// The built-in setups of a car, those its file names (`cars::game::Game::setups`): name, JSON in the
/// `save_setup` format. Listed with the user's own; a user file of the same name wins.
pub fn builtins(kind: CarKind) -> &'static [(String, String)] {
    &kind.folder().setups
}

pub fn builtin_setup_for(kind: CarKind, name: &str) -> Option<&'static str> {
    builtins(kind)
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, t)| t.as_str())
}

/// A car's setups folder in the setups folder `base`: the roadster's is `base` itself,
/// another car's its own folder in it (`CarKind::setups_subdir`), so setups are per car. The one they are
/// saved in.
pub fn car_setups_dir(base: &Path, kind: CarKind) -> PathBuf {
    match kind.setups_subdir() {
        Some(d) => base.join(d),
        None => base.to_path_buf(),
    }
}

/// The folders its setups are read from: its own, then those named by a key it had earlier.
fn setups_dirs(base: &Path, kind: CarKind) -> impl Iterator<Item = PathBuf> {
    let earlier: Vec<PathBuf> = kind.earlier_keys().iter().map(|k| base.join(k)).collect();
    std::iter::once(car_setups_dir(base, kind)).chain(earlier)
}

/// The user's file of setup `name`: the first there is in the folders it is read from; its place in the
/// car's own where there is none.
pub fn setup_file(base: &Path, kind: CarKind, name: &str) -> PathBuf {
    let mut files = setups_dirs(base, kind).map(|d| d.join(format!("{name}.json")));
    let there = files.find(|f| crate::store::exists(f));
    there.unwrap_or_else(|| car_setups_dir(base, kind).join(format!("{name}.json")))
}

/// Where setup `name` of car `kind` comes from: the user's file (`setup_file`), else a
/// built-in. (JSON text, source).
pub fn setup_text(base: &Path, kind: CarKind, name: &str) -> Result<(String, &'static str), String> {
    valid_setup_name(name)?;
    let path = setup_file(base, kind, name);
    match crate::store::read_to_string(&path) {
        Ok(t) => Ok((t, "user")),
        Err(e) => match builtin_setup_for(kind, name) {
            Some(t) if !crate::store::exists(&path) => Ok((t.to_string(), "built-in")),
            _ => Err(format!(
                "cannot read setup '{name}' ({}): {e}",
                path.display()
            )),
        },
    }
}

/// A roadster setup document as full parameters (default setup plus its changes), checked.
#[cfg(test)]
pub fn setup_from_json(name: &str, text: &str) -> Result<(CarParams, Value), String> {
    setup_from_json_for(CarKind::Scheggia, name, text)
}

/// A setup document of car `kind` as full parameters (that car's default setup plus the
/// changes), checked. A document saved for another car (its `"car"`; none = the
/// roadster) is refused.
pub fn setup_from_json_for(
    kind: CarKind,
    name: &str,
    text: &str,
) -> Result<(CarParams, Value), String> {
    let doc: Value =
        serde_json::from_str(text).map_err(|e| format!("setup '{name}' is not valid JSON: {e}"))?;
    let for_car = match doc.get("car").and_then(Value::as_str) {
        None => crate::cars::original()
            .ok_or_else(|| format!("setup '{name}' names no car: it is for a car that is not in this run"))?,
        Some(c) => CarKind::saved(c)
            .ok_or_else(|| format!("setup '{name}': unknown car '{c}'"))?,
    };
    if for_car != kind {
        return Err(format!(
            "setup '{name}' is for {}, not {}",
            for_car.label(),
            kind.label()
        ));
    }
    let mut p = kind.params();
    if let Some(code) = doc.get("engine").and_then(Value::as_str) {
        p.engine = engine_by_code(kind, code)?;
    }
    // (The tyre set before the values: the pressures and any tyre setting go on it.)
    if let Some(key) = doc.get("tyres").and_then(Value::as_str) {
        let set = tyres_by_key(kind, key).map_err(|e| format!("setup '{name}': {e}"))?;
        tuning::fit_tyres(&mut p, set);
    }
    if let Some(values) = doc.get("values") {
        let values = values
            .as_object()
            .ok_or_else(|| format!("setup '{name}': 'values' must be an object"))?;
        // (Pressures first, as in `apply_changes`.)
        let pressure = |k: &str| tuning::named(k).any(tuning::is_pressure);
        for first in [true, false] {
            for (k, v) in values.iter().filter(|(k, _)| pressure(k) == first) {
                let (t, x) =
                    check_change(kind, &p, k, v).map_err(|e| format!("setup '{name}': {e}"))?;
                (t.set)(&mut p, x);
            }
        }
    }
    tuning::validate(&p).map_err(|e| format!("setup '{name}': {e}"))?;
    Ok((p, doc))
}

/// Names of car `kind`'s setups: the user's in the setups folder `base` (in the car's
/// folders, `setups_dirs`) and its built-ins (sorted, each once).
pub fn setup_names_for(base: &Path, kind: CarKind) -> Vec<String> {
    let mut names: Vec<String> = builtins(kind).iter().map(|(n, _)| n.to_string()).collect();
    for path in setups_dirs(base, kind).flat_map(|d| crate::store::list(&d)) {
        if path.extension().and_then(|x| x.to_str()) == Some("json") {
            if let Some(stem) = path.file_stem().and_then(|x| x.to_str()) {
                names.push(stem.to_string());
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

/// Whether setup `name` of car `kind` is a built-in one that no file of the user's stands over, in
/// the setups folder `base`.
pub fn is_builtin_only_for(base: &Path, kind: CarKind, name: &str) -> bool {
    builtin_setup_for(kind, name).is_some() && !crate::store::exists(&setup_file(base, kind, name))
}

/// The one-line hint for a road scene driven on the default setup (None otherwise; the
/// built-in `road` setup is the roadster's). None on the lot, and on its deck at sea in
/// the world (`Sim::lot_point`), which is the lot.
pub fn road_setup_hint(sim: &Sim) -> Option<String> {
    if builtin_setup_for(sim.cars[0].kind, "road").is_none() {
        return None;
    }
    let def = sim.cars[0].kind.params();
    let is_default = !tuning::registry()
        .iter()
        .any(|t| differs(t, sim.cars[0].car.params(), &def));
    let c = sim.cars[0].car.cg_position();
    (sim.lot_point(c.x, c.z).is_none() && is_default)
        .then(|| "road setup available: load 'road' (setup drawer, Engine & setups)".to_string())
}

/// What "changed" and "default" are measured against: the default setup of a car as
/// fitted now. On the city car that is with the tyre set that is on it (a fitted part
/// like the engine, not a setting), and for every tyre setting but the pressures
/// themselves, at the pressures it runs now (a pressure moves the tyre's stiffnesses
/// with it; those have not been "changed").
pub struct Defaults {
    /// At the factory pressures.
    pub factory: CarParams,
    /// At the present pressures.
    now: CarParams,
}

impl Defaults {
    /// The defaults a tunable is compared with.
    pub fn of(&self, t: &Tunable) -> &CarParams {
        if tuning::is_pressure(t) {
            &self.factory
        } else {
            &self.now
        }
    }
}

pub fn defaults(kind: CarKind, current: &CarParams) -> Defaults {
    defaults_on(kind, current, tuning::tyres_of(kind, current))
}

/// `defaults` with the tyre set fitted (None: the car has one set): the factory's on that
/// set, and those at the present pressures, which set the tyres' stiffnesses.
fn defaults_on(kind: CarKind, current: &CarParams, set: Option<tuning::TyreChoice>) -> Defaults {
    let mut factory = kind.params();
    if let Some(set) = set {
        tuning::fit_tyres(&mut factory, set);
    }
    let mut now = factory.clone();
    for (_, t) in tuning::for_car(kind, current).filter(|(_, t)| tuning::is_pressure(t)) {
        (t.set)(&mut now, (t.get)(current));
    }
    Defaults { factory, now }
}

pub fn differs(t: &Tunable, a: &CarParams, b: &CarParams) -> bool {
    let (x, y) = ((t.get)(a), (t.get)(b));
    (x - y).abs() > 1e-9 * y.abs().max(1.0)
}

pub fn engine_code(e: &EngineParams) -> &str {
    &e.id
}

pub fn engine_by_code(kind: CarKind, code: &str) -> Result<EngineParams, String> {
    kind.engine(code)
}

pub fn tyres_by_key(kind: CarKind, key: &str) -> Result<tuning::TyreChoice, String> {
    let sets = tuning::tyre_choices(kind);
    if sets.is_empty() {
        return Err(format!("{} has one set of tyres", kind.label()));
    }
    tuning::tyres_by_key(kind, key).ok_or_else(|| {
        format!(
            "unknown tyres '{key}'; {} has: {}",
            kind.label(),
            sets.iter().map(|s| s.key()).collect::<Vec<_>>().join(", ")
        )
    })
}

/// Check one change against the registry for car `kind` with parameters `p`; returns the
/// tunable and the value. A tunable the car does not have is refused.
fn check_change(
    kind: CarKind,
    p: &CarParams,
    name: &str,
    v: &Value,
) -> Result<(&'static Tunable, f64), String> {
    if tuning::named(name).next().is_none() {
        return Err(format!("unknown tunable '{name}' (see list_tunables)"));
    }
    let t = tuning::find_on(kind, p, name)
        .ok_or_else(|| format!("{} has no '{name}' (see list_tunables)", kind.label()))?;
    let x = v
        .as_f64()
        .ok_or_else(|| format!("{name}: value must be a number, got {v}"))?;
    let (lo, hi) = tuning::range(t, kind);
    if !x.is_finite() || x < lo || x > hi {
        return Err(format!("{name}: {x} is outside [{lo}, {hi}] {}", t.unit));
    }
    if tuning::is_integer(t) && x.fract() != 0.0 {
        return Err(format!("{name}: must be an integer, got {x}"));
    }
    Ok((t, x))
}

/// The single path for tunable changes (MCP `set` and the in-app drawer): validate every
/// name and range, apply all together through `SimCar::apply_params` or nothing. Returns
/// (tunable, old, new) per change and whether the car kept its motion.
pub fn apply_changes(
    sim: &mut Sim,
    changes: &[(&str, f64)],
) -> Result<(Vec<(&'static Tunable, f64, f64)>, bool), String> {
    if changes.is_empty() {
        return Err("no changes given".into());
    }
    let mut p = sim.cars[0].car.params().clone();
    let mut done = Vec::new();
    // (Pressures first: a tyre's stiffnesses follow its pressure, and a stiffness given
    // with it is meant as given.)
    let pressures_first = |first: bool| {
        changes
            .iter()
            .filter(move |(name, _)| tuning::named(name).any(tuning::is_pressure) == first)
    };
    for &(name, x) in pressures_first(true).chain(pressures_first(false)) {
        let (t, x) = check_change(sim.cars[0].kind, &p, name, &json!(x))?;
        let old = (t.get)(&p);
        (t.set)(&mut p, x);
        done.push((t, old, (t.get)(&p)));
    }
    tuning::validate(&p)?;
    let kept = sim.cars[0].apply_params(p)?;
    Ok((done, kept))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The player's files are safe from the game's tests: these read and write in a folder of
    /// their own (the feature `test-folder` of `m7-files`, turned on in this crate's manifest).
    #[test]
    fn the_games_tests_keep_out_of_the_players_folder() {
        let folder = crate::paths::setups_dir();
        assert!(folder.starts_with(std::env::temp_dir()), "{}", folder.display());
    }

    /// A car with pressures of its own and one set of tyres (none to fit): after a
    /// pressure change only the pressure reads as changed from the defaults, not the
    /// stiffnesses it sets. (The city car stands in for such a car.)
    #[test]
    fn defaults_follow_pressures_without_tyre_sets() {
        let kind = CarKind::Piera;
        let mut current = kind.params();
        let front = tuning::find_on(kind, &current, "tyre.front.pressure").unwrap();
        (front.set)(&mut current, 1.0);
        let d = defaults_on(kind, &current, None);
        for (_, t) in tuning::for_car(kind, &current) {
            let (want, got) = ((t.get)(d.of(t)), (t.get)(&current));
            if std::ptr::eq(t, front) {
                assert!((want - got).abs() > 0.1, "the pressure reads as changed");
            } else {
                assert!(
                    (want - got).abs() <= 1e-9 * got.abs().max(1.0),
                    "{}: {want} vs {got}",
                    t.name
                );
            }
        }
    }
}
