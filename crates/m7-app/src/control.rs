//! Live control channel for setup tuning (used by the `m7-mcp` server and the tuning page).
//!
//! A TCP listener on 127.0.0.1 (default port 47777; on every interface with
//! `--control-lan`) answers two kinds of connection, told apart by their first line:
//!
//! - JSON lines (`m7-mcp`): one request object per line, one response object per line.
//!   Only from this computer, and only when the first line is a JSON object.
//! - HTTP: the tuning page and its calls, guarded by the run's key (`control_web`).
//!
//! Anything else is refused and the connection closed. Connection threads hand requests to
//! a Bevy system over a channel; the system owns the simulation and executes them between
//! physics frames, then sends the reply back. The command handler itself (`handle`) is
//! plain Rust and runs on a headless `Sim` in the tests.

use crate::cars::CarKind;
use crate::control_web::{self, Access, FirstLine};
use crate::drivelog::CHANNELS;
use crate::sim::Sim;
use crate::tuning::{self, Tunable};
use crate::SimRes;
use bevy::prelude::*;
use m7_physics::engine::EngineParams;
use m7_physics::CarParams;
use serde_json::{json, Map, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const DEFAULT_PORT: u16 = 47777;
/// How long a toast stays on the HUD [s].
const TOAST_SECS: f64 = 4.0;
/// Longest accepted request line [bytes].
const MAX_LINE: u64 = 1 << 20;
/// Connections served at once, at most (each has a thread); more are closed at once.
const MAX_CONNECTIONS: usize = 32;
/// Blank lines skipped before a connection's first line, at most.
const MAX_BLANK_LINES: usize = 16;
/// How long a connection may take to send its first line, and an HTTP request the rest of
/// itself: a client that connects and sends nothing does not keep its thread.
const FIRST_LINE_WAIT: Duration = Duration::from_secs(10);

/// Connections being served now (`MAX_CONNECTIONS`).
static CONNECTIONS: AtomicUsize = AtomicUsize::new(0);

// ---------------------------------------------------------------------------------------
// Command handler (no Bevy)

pub struct Ctx<'a> {
    pub sim: &'a mut Sim,
    pub setups_dir: &'a Path,
    /// Messages for the driver (HUD toasts).
    pub toasts: &'a mut Vec<String>,
}

fn r(x: f64, digits: i32) -> f64 {
    let k = 10f64.powi(digits);
    (x * k).round() / k
}

/// Round to 6 significant digits (hides float noise in reported values).
pub fn sig(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let d = 5 - x.abs().log10().floor() as i32;
    r(x, d)
}

/// Short human form for toasts.
fn short(x: f64) -> String {
    let s = format!("{}", sig(x));
    if s.len() > 9 {
        format!("{x:.4}")
    } else {
        s
    }
}

pub fn engine_code(e: &EngineParams) -> &'static str {
    e.id
}

fn engine_by_code(kind: CarKind, code: &str) -> Result<EngineParams, String> {
    kind.engine(code)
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

fn tyres_by_key(kind: CarKind, key: &str) -> Result<tuning::TyreChoice, String> {
    let sets = tuning::tyre_choices(kind);
    if sets.is_empty() {
        return Err(format!("the {} has one set of tyres", kind.label()));
    }
    tuning::tyres_by_key(kind, key).ok_or_else(|| {
        format!(
            "unknown tyres '{key}'; the {} has: {}",
            kind.label(),
            sets.iter().map(|s| s.key()).collect::<Vec<_>>().join(", ")
        )
    })
}

fn err(msg: impl Into<String>) -> Value {
    json!({"ok": false, "error": msg.into()})
}

fn ok(mut v: Value) -> Value {
    if let Value::Object(m) = &mut v {
        m.insert("ok".into(), Value::Bool(true));
    }
    v
}

pub fn differs(t: &Tunable, a: &CarParams, b: &CarParams) -> bool {
    let (x, y) = ((t.get)(a), (t.get)(b));
    (x - y).abs() > 1e-9 * y.abs().max(1.0)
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
        .ok_or_else(|| format!("the {} has no '{name}' (see list_tunables)", kind.label()))?;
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
/// name and range, apply all together through `Sim::apply_params` or nothing. Returns
/// (tunable, old, new) per change and whether the car kept its motion.
pub fn apply_changes(
    sim: &mut Sim,
    changes: &[(&str, f64)],
) -> Result<(Vec<(&'static Tunable, f64, f64)>, bool), String> {
    if changes.is_empty() {
        return Err("no changes given".into());
    }
    let mut p = sim.car.params().clone();
    let mut done = Vec::new();
    // (Pressures first: a tyre's stiffnesses follow its pressure, and a stiffness given
    // with it is meant as given.)
    let pressures_first = |first: bool| {
        changes
            .iter()
            .filter(move |(name, _)| tuning::named(name).any(tuning::is_pressure) == first)
    };
    for &(name, x) in pressures_first(true).chain(pressures_first(false)) {
        let (t, x) = check_change(sim.kind, &p, name, &json!(x))?;
        let old = (t.get)(&p);
        (t.set)(&mut p, x);
        done.push((t, old, (t.get)(&p)));
    }
    tuning::validate(&p)?;
    let kept = sim.apply_params(p)?;
    Ok((done, kept))
}

/// Apply a full parameter set through the single apply function; toasts the result.
fn apply(ctx: &mut Ctx, p: CarParams) -> Result<bool, String> {
    tuning::validate(&p)?;
    ctx.sim.apply_params(p)
}

fn status(sim: &Sim) -> Value {
    let t = sim.car.telemetry();
    let s = sim.sample(&Default::default());
    let c = &sim.controls;
    let names = ["FL", "FR", "RL", "RR"];
    let wheels: Vec<Value> = (0..4)
        .map(|i| {
            let w = &t.wheels[i];
            json!({
                "wheel": names[i],
                "load_n": r(w.fz, 0),
                "slip_ratio": r(w.kappa, 3),
                "slip_angle_deg": r(w.alpha.to_degrees(), 2),
                "sliding": r(w.sliding, 2),
                "camber_deg": r(w.camber.to_degrees(), 2),
            })
        })
        .collect();
    let def = defaults(sim.kind, sim.car.params());
    let changed: Vec<&str> = tuning::for_car(sim.kind, sim.car.params())
        .filter(|(_, tn)| differs(tn, sim.car.params(), def.of(tn)))
        .map(|(_, tn)| tn.name)
        .collect();
    let mut v = json!({
        "car": sim.kind.key(),
        "engine": sim.car.params().engine.name,
        "gear": t.gear,
        "speed_kmh": r(t.speed * 3.6, 1),
        "rpm": r(t.rpm, 0),
        "controls": {
            "throttle": r(c.throttle, 2), "brake": r(c.brake, 2), "steer": r(c.steer, 3), "handbrake": r(c.handbrake, 2),
        },
        "lat_g": r(t.lat_g, 2),
        "long_g": r(t.long_g, 2),
        "yaw_rate_dps": r(t.yaw_rate.to_degrees(), 1),
        "body_slip_deg": r(s[13] as f64, 1),
        "wheels": wheels,
        "frame_twist_deg": r(t.frame_twist_deg, 3),
        "input_aids": sim.shaper.traction_aid,
        "sim_time_s": r(sim.ticks as f64 * crate::sim::DT, 2),
        "setup_changed_from_default": changed,
        "position": position(sim),
        "contact_force_n": r(sim.stats.force, 0),
    });
    if sim.kind.has_transfer() {
        v["four_wheel_drive"] = json!(sim.car.transfer_engaged());
    }
    if let Some(set) = tuning::tyres_of(sim.kind, sim.car.params()) {
        v["tyres"] = json!(set.key());
    }
    if sim.kind.crash_box() {
        // A gearbox without synchromesh: who matches the revs, and what it is doing.
        v["shift_assist"] = json!(sim.shift_assist);
        v["shift_in_progress"] = json!(sim.shift_busy());
        if let Some(note) = crate::hud::shift_note(&sim.car) {
            v["gearbox"] = json!(note);
        }
    }
    v
}

/// The car being driven and its choices: engines and tyre sets (with the one fitted) and
/// the setup's groups in the drawer's order (the tuning page's tabs).
fn describe(sim: &Sim) -> Value {
    let kind = sim.kind;
    let p = sim.car.params();
    let engines: Vec<Value> = kind
        .engines()
        .iter()
        .map(|&(code, label)| json!({"code": code, "label": label}))
        .collect();
    let tyres: Vec<Value> = tuning::tyre_choices(kind)
        .into_iter()
        .map(|s| json!({"key": s.key(), "name": s.name()}))
        .collect();
    let groups: Vec<Value> = tuning::Group::ALL
        .iter()
        .filter(|g| tuning::for_car(kind, p).any(|(_, t)| t.group == **g))
        .map(|g| json!({"key": g.key(), "title": g.title()}))
        .collect();
    json!({
        "car": kind.key(),
        "label": kind.label(),
        "engine": engine_code(&p.engine),
        "engines": engines,
        "tyres": tuning::tyres_of(kind, p).map(|s| s.key()),
        "tyre_sets": tyres,
        "groups": groups,
        "scene": sim.scene.key(),
    })
}

/// Where the car is: scene, CG position, and on a road scene the road, station along it and
/// offset from its centre line (positive right).
fn position(sim: &Sim) -> Value {
    let p = sim.car.cg_position();
    let mut v = json!({"scene": sim.scene.key(), "x": r(p.x, 2), "y": r(p.y, 2), "z": r(p.z, 2)});
    if let Some((road, s, d)) = sim.road_position() {
        v["road"] = json!(road);
        v["station_m"] = json!(r(s, 1));
        v["offset_m"] = json!(r(d, 2));
    }
    v
}

fn valid_setup_name(name: &str) -> Result<(), String> {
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

/// Setups that ship with the game (name, JSON in the `save_setup` format). Listed with the
/// user's own; a user file of the same name wins.
pub const BUILTIN_SETUPS: &[(&str, &str)] = &[
    // For the real roads: rough asphalt, crests and verges at up to ~165 km/h, keyboard
    // friendly (see docs/manual.md, "Setups", and road_eval.rs for how it was found).
    ("road", include_str!("setups/road.json")),
    // For the parking lot: more steering lock and castor, to hold opposite lock in a
    // 30-35 deg drift (see docs/manual.md, "Setups", and drift_eval.rs for how it was found).
    ("drift", include_str!("setups/drift.json")),
];

#[cfg(test)]
pub fn builtin_setup(name: &str) -> Option<&'static str> {
    builtin_setup_for(CarKind::Roadster, name)
}

/// The built-in setups of a car (`cars::CarDef::builtin_setups`: the roadster's
/// `BUILTIN_SETUPS`; none for the others).
pub fn builtins(kind: CarKind) -> &'static [(&'static str, &'static str)] {
    kind.def().builtin_setups
}

pub fn builtin_setup_for(kind: CarKind, name: &str) -> Option<&'static str> {
    builtins(kind)
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, t)| *t)
}

/// A car's setups folder in the setups folder `base`: the roadster's is `base` itself,
/// another car's its own folder in it (`CarKind::setups_subdir`), so setups are per car.
pub fn car_setups_dir(base: &Path, kind: CarKind) -> PathBuf {
    match kind.setups_subdir() {
        Some(d) => base.join(d),
        None => base.to_path_buf(),
    }
}

/// Where setup `name` of car `kind` comes from: the user's file in the car's folder
/// `dir`, else a built-in. (JSON text, source).
fn setup_text(dir: &Path, kind: CarKind, name: &str) -> Result<(String, &'static str), String> {
    valid_setup_name(name)?;
    let path = dir.join(format!("{name}.json"));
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
    setup_from_json_for(CarKind::Roadster, name, text)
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
        None => crate::cars::ORIGINAL,
        Some(c) => CarKind::parse(c)
            .ok_or_else(|| format!("setup '{name}': unknown car '{c}'"))?,
    };
    if for_car != kind {
        return Err(format!(
            "setup '{name}' is for the {}, not the {}",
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

/// Names of car `kind`'s setups: the user's in the setups folder `base` (in the car's own
/// folder, `car_setups_dir`) and its built-ins (sorted, each once).
pub fn setup_names_for(base: &Path, kind: CarKind) -> Vec<String> {
    setup_names_in(&car_setups_dir(base, kind), kind)
}

fn setup_names_in(dir: &Path, kind: CarKind) -> Vec<String> {
    let mut names: Vec<String> = builtins(kind).iter().map(|(n, _)| n.to_string()).collect();
    for path in crate::store::list(dir) {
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

/// The same for car `kind`, its folder found in the setups folder `base`.
pub fn is_builtin_only_for(base: &Path, kind: CarKind, name: &str) -> bool {
    is_builtin_only_in(&car_setups_dir(base, kind), kind, name)
}

fn is_builtin_only_in(dir: &Path, kind: CarKind, name: &str) -> bool {
    builtin_setup_for(kind, name).is_some()
        && !crate::store::exists(&dir.join(format!("{name}.json")))
}

/// The one-line hint for a road scene driven on the default setup (None otherwise; the
/// built-in `road` setup is the roadster's).
pub fn road_setup_hint(sim: &Sim) -> Option<String> {
    if builtin_setup_for(sim.kind, "road").is_none() {
        return None;
    }
    let def = sim.kind.params();
    let is_default = !tuning::registry()
        .iter()
        .any(|t| differs(t, sim.car.params(), &def));
    (sim.scene != crate::scene::SceneId::Lot && is_default)
        .then(|| "road setup available: load 'road' (setup drawer, Engine & setups)".to_string())
}

fn str_arg<'a>(req: &'a Value, key: &str) -> Result<&'a str, String> {
    req.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing string argument '{key}'"))
}

/// Execute one request object; returns the response object.
pub fn handle(ctx: &mut Ctx, req: &Value) -> Value {
    match handle_inner(ctx, req) {
        Ok(v) => ok(v),
        Err(e) => err(e),
    }
}

fn handle_inner(ctx: &mut Ctx, req: &Value) -> Result<Value, String> {
    let cmd = req
        .get("cmd")
        .and_then(Value::as_str)
        .ok_or("request needs a \"cmd\" string")?;
    // This car's setups.
    let kind = ctx.sim.kind;
    let dir = car_setups_dir(ctx.setups_dir, kind);
    match cmd {
        "status" => Ok(status(ctx.sim)),

        "describe" => Ok(describe(ctx.sim)),

        "drive_summary" => {
            let secs = req.get("seconds").and_then(Value::as_f64).unwrap_or(20.0).clamp(1.0, 120.0);
            let log = ctx.sim.log.as_ref().ok_or("drive log not enabled")?;
            Ok(json!({"summary": log.summary(secs), "seconds_requested": secs, "scene": ctx.sim.scene.key()}))
        }

        "trace" => {
            let secs = req.get("seconds").and_then(Value::as_f64).unwrap_or(5.0).clamp(0.1, 20.0);
            let hz = req.get("hz").and_then(Value::as_f64).unwrap_or(20.0).clamp(1.0, 50.0);
            let channels: Vec<String> = match req.get("channels") {
                Some(Value::Array(a)) => a.iter().filter_map(|c| c.as_str().map(String::from)).collect(),
                None => ["t", "speed_kmh", "gear", "throttle", "brake", "steer", "lat_g", "long_g", "beta_deg"]
                    .iter()
                    .map(|s| s.to_string())
                    .collect(),
                _ => return Err(format!("'channels' must be an array of names: {}", CHANNELS.join(", "))),
            };
            let log = ctx.sim.log.as_ref().ok_or("drive log not enabled")?;
            let mut v = log.trace(secs, hz, &channels)?;
            v["scene"] = json!(ctx.sim.scene.key());
            Ok(v)
        }

        "list_tunables" => {
            let filter = req.get("filter").and_then(Value::as_str).unwrap_or("");
            let p = ctx.sim.car.params();
            let def = defaults(kind, p);
            let list: Vec<Value> = tuning::for_car(kind, p)
                .filter(|(_, t)| t.name.contains(filter))
                .map(|(_, t)| {
                    let (min, max) = tuning::range(t, kind);
                    json!({
                        "name": t.name, "label": t.label, "group": t.group.key(), "rebuild": t.rebuild,
                        "value": sig((t.get)(p)), "default": sig((t.get)(def.of(t))),
                        "unit": t.unit, "min": min, "max": max, "description": t.desc,
                    })
                })
                .collect();
            let mut v = json!({"engine": p.engine.name, "count": list.len(), "tunables": list});
            if !kind.is_original() {
                v["car"] = json!(kind.key());
            }
            Ok(v)
        }

        "set" => {
            let changes = req.get("changes").and_then(Value::as_object).ok_or("'changes' must be an object {name: value}")?;
            if changes.is_empty() {
                return Err("no changes given".into());
            }
            let mut list = Vec::new();
            for (name, v) in changes {
                let x = v.as_f64().ok_or_else(|| format!("{name}: value must be a number, got {v}"))?;
                list.push((name.as_str(), x));
            }
            let (done, kept) = apply_changes(ctx.sim, &list)?;
            let mut report = Map::new();
            for (t, old, new) in done {
                report.insert(t.name.into(), json!({"old": sig(old), "new": sig(new), "unit": t.unit}));
                ctx.toasts.push(format!("setup: {} {} -> {} {}", t.name, short(old), short(new), t.unit));
            }
            if !kept {
                ctx.toasts.push("car re-placed (setup rebuild)".into());
            }
            Ok(json!({"changes": report, "car_kept_motion": kept}))
        }

        "reset_setup" => {
            let engine = match req.get("engine").and_then(Value::as_str) {
                Some(code) => engine_by_code(kind, code)?,
                None => ctx.sim.car.params().engine.clone(),
            };
            let mut p = defaults(kind, ctx.sim.car.params()).factory;
            p.engine = engine;
            let kept = apply(ctx, p)?;
            ctx.toasts.push(format!("setup: reset to default ({})", engine_code(&ctx.sim.car.params().engine)));
            Ok(json!({"engine": ctx.sim.car.params().engine.name, "car_kept_motion": kept}))
        }

        "set_engine" => {
            let code = str_arg(req, "engine")?;
            if !kind.engine_swap() {
                return Err(format!("the {} has one engine: no engine swap", kind.label()));
            }
            let old = ctx.sim.car.params().engine.name;
            // (A car that keeps its engine keeps this one for the next time it is chosen.)
            ctx.sim.set_engine(code)?;
            let new = ctx.sim.car.params().engine.name;
            ctx.toasts.push(format!("engine: {new}"));
            Ok(json!({"old": old, "new": new, "car_kept_motion": true}))
        }

        "set_tyres" => {
            let set = tyres_by_key(kind, str_arg(req, "tyres")?)?;
            let mut p = ctx.sim.car.params().clone();
            let old = tuning::tyres_of(kind, &p).map(|s| s.key());
            tuning::fit_tyres(&mut p, set);
            // (The cup hatchback's choice follows, `Sim::apply_params`.)
            let kept = apply(ctx, p)?;
            ctx.toasts.push(format!("tyres: {}", set.name()));
            Ok(json!({"old": old, "new": set.key(), "car_kept_motion": kept}))
        }

        "save_setup" => {
            let name = str_arg(req, "name")?;
            valid_setup_name(name)?;
            let p = ctx.sim.car.params();
            let def = defaults(kind, p);
            let mut values = Map::new();
            for (_, t) in tuning::for_car(kind, p) {
                if differs(t, p, def.of(t)) {
                    values.insert(t.name.into(), json!(sig((t.get)(p))));
                }
            }
            // (A roadster setup is written as before there was a second car: no "car".)
            let mut doc = if kind.is_original() {
                json!({"engine": engine_code(&p.engine), "values": values})
            } else {
                json!({"car": kind.key(), "engine": engine_code(&p.engine), "values": values})
            };
            if let Some(set) = tuning::tyres_of(kind, p) {
                doc["tyres"] = json!(set.key());
            }
            crate::store::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
            let path = dir.join(format!("{name}.json"));
            let text = serde_json::to_string_pretty(&doc).unwrap() + "\n";
            crate::store::write(&path, &text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            ctx.toasts.push(format!("setup saved: {name}"));
            Ok(json!({"path": path.display().to_string(), "setup": doc}))
        }

        "load_setup" => {
            let name = str_arg(req, "name")?;
            let (text, source) = setup_text(&dir, kind, name)?;
            let (p, doc) = setup_from_json_for(kind, name, &text)?;
            let n = doc.get("values").and_then(Value::as_object).map_or(0, |m| m.len());
            let kept = apply(ctx, p)?;
            ctx.toasts.push(format!("setup loaded: {name} ({n} changes{})", if source == "built-in" { ", built-in" } else { "" }));
            Ok(json!({"name": name, "source": source, "setup": doc, "car_kept_motion": kept}))
        }

        "list_setups" => {
            let names = setup_names_in(&dir, kind);
            let builtin: Vec<&String> = names.iter().filter(|n| is_builtin_only_in(&dir, kind, n)).collect();
            Ok(json!({"dir": dir.display().to_string(), "setups": names, "builtin": builtin}))
        }

        "reset_car" => {
            ctx.sim.reset_in_place();
            ctx.toasts.push("car reset in place".into());
            Ok(json!({}))
        }

        "reset_to_start" => {
            ctx.sim.reset_to_start();
            ctx.sim.reset_cones();
            ctx.toasts.push("car back to start".into());
            Ok(json!({}))
        }

        other => Err(format!(
            "unknown cmd '{other}'; commands: status, describe, drive_summary, trace, list_tunables, set, reset_setup, set_engine, set_tyres, save_setup, load_setup, list_setups, reset_car, reset_to_start"
        )),
    }
}

/// The per-user setups folder (see `paths`).
pub fn default_setups_dir() -> PathBuf {
    crate::paths::setups_dir()
}

// ---------------------------------------------------------------------------------------
// TCP server and Bevy glue

pub struct Request {
    pub line: String,
    pub reply: Sender<String>,
}

#[derive(Resource)]
pub struct ControlServer {
    rx: Mutex<Receiver<Request>>,
    clients: Arc<AtomicUsize>,
    web_clients: Arc<AtomicUsize>,
    setups_dir: PathBuf,
}

/// How the channel is opened (`--control`, `--control-port`, `--control-lan`,
/// `--control-key`).
#[derive(Clone, Debug)]
pub struct Opening {
    pub port: u16,
    /// Listen on every interface, so the tuning page opens on a phone or tablet on the
    /// same network. The JSON-lines channel still answers this computer only.
    pub lan: bool,
    /// The tuning page's key: given, or a new one each run.
    pub key: Option<String>,
    /// Show the page's address as a QR code on a card when the window opens (`qr`).
    pub card: bool,
}

/// State shown on the HUD and in the drawer.
#[derive(Resource, Default)]
pub struct ControlUi {
    /// (message, expiry time [s, app clock]).
    pub toasts: Vec<(String, f64)>,
    /// JSON-lines clients (`m7-mcp`).
    pub clients: usize,
    /// Tuning pages showing live data now.
    pub web_clients: usize,
    /// The tuning page's address(es), key included: this computer's, and with
    /// `--control-lan` the network one.
    pub urls: Vec<String>,
    /// The card with the last address as a QR code is showing (`qr::card_ui`): from the
    /// start until clicked, again from the drawer's "show QR code".
    pub card: bool,
    /// `--control-lan` was given (`qr::advice`: with only this computer's address, the
    /// network address was not found).
    pub lan: bool,
    /// The last address's QR code, made once at start (None: it could not be made).
    pub code: Option<crate::qr::Qr>,
    /// Where the card is on screen while it shows [logical px], so that a touch on it
    /// reaches no touch control under it (`touch_view::track_touches`).
    pub card_rect: Option<Rect>,
}

struct ClientGuard(Arc<AtomicUsize>);
impl Drop for ClientGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Bind the port and start the accept thread. None if the port is taken. Also returns the
/// tuning page's addresses.
pub fn start_server(open: &Opening) -> Option<(ControlServer, Vec<String>)> {
    let host = if open.lan { "0.0.0.0" } else { "127.0.0.1" };
    let (server, port, access) = start_server_on(host, open.port, open.key.clone(), default_setups_dir())?;
    let mut urls = vec![format!("http://127.0.0.1:{port}/?key={}", access.key)];
    if open.lan {
        match control_web::lan_address() {
            Some(ip) => urls.push(format!("http://{ip}:{port}/?key={}", access.key)),
            None => warn!("tuning page: this computer's network address not found; use it in place of 127.0.0.1"),
        }
    }
    // (The addresses themselves go to the console once, with their QR code: `install`.)
    info!("control channel listening on {host}:{port}");
    Some((server, urls))
}

/// `start_server` on `host:port` (port 0: any free port), returning the port bound.
pub fn start_server_on(
    host: &str,
    port: u16,
    key: Option<String>,
    setups_dir: PathBuf,
) -> Option<(ControlServer, u16, Access)> {
    let listener = match TcpListener::bind((host, port)) {
        Ok(l) => l,
        Err(e) => {
            warn!("control channel disabled: cannot listen on {host}:{port}: {e}");
            return None;
        }
    };
    let port = listener.local_addr().ok()?.port();
    let access = Access {
        key: key.unwrap_or_else(control_web::new_key),
        port,
    };
    let (tx, rx) = mpsc::channel::<Request>();
    let clients = Arc::new(AtomicUsize::new(0));
    let web_clients = Arc::new(AtomicUsize::new(0));
    let (cl, wcl, acc) = (clients.clone(), web_clients.clone(), Arc::new(access.clone()));
    std::thread::Builder::new()
        .name("control-accept".into())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let (tx, cl, wcl, acc) = (tx.clone(), cl.clone(), wcl.clone(), acc.clone());
                let _ = std::thread::Builder::new()
                    .name("control-conn".into())
                    .spawn(move || serve_client(stream, tx, cl, wcl, &acc));
            }
        })
        .ok()?;
    Some((
        ControlServer {
            rx: Mutex::new(rx),
            clients,
            web_clients,
            setups_dir,
        },
        port,
        access,
    ))
}

fn serve_client(
    stream: TcpStream,
    tx: Sender<Request>,
    clients: Arc<AtomicUsize>,
    web_clients: Arc<AtomicUsize>,
    access: &Access,
) {
    if CONNECTIONS.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
        CONNECTIONS.fetch_sub(1, Ordering::SeqCst);
        return; // (dropping the stream closes it)
    }
    let _served = ConnectionGuard;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(FIRST_LINE_WAIT));
    let from_here = stream.peer_addr().is_ok_and(|a| a.ip().is_loopback());
    let Ok(mut out) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    // The first line that is not blank says what the connection is.
    let mut blank = 0;
    let first = loop {
        let mut line = String::new();
        match reader.by_ref().take(MAX_LINE).read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if !line.trim().is_empty() {
            break line;
        }
        blank += 1;
        if blank > MAX_BLANK_LINES {
            return;
        }
    };
    match control_web::classify(&first) {
        FirstLine::Http => control_web::serve(&first, reader, out, &tx, access, &web_clients),
        FirstLine::Other => {
            let _ = writeln!(out, "{}", err("not a request: send one JSON object per line"));
        }
        FirstLine::Json if !from_here => {
            let _ = writeln!(out, "{}", err("the JSON-lines channel answers this computer only"));
        }
        FirstLine::Json => {
            // m7-mcp keeps its connection open, idle between requests, for as long as it
            // runs: no read timeout from here on.
            let _ = reader.get_ref().set_read_timeout(None);
            serve_lines(first, reader, out, tx, clients)
        }
    }
}

struct ConnectionGuard;
impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        CONNECTIONS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The JSON-lines channel, from its first line on.
fn serve_lines(
    first: String,
    mut reader: BufReader<TcpStream>,
    mut out: TcpStream,
    tx: Sender<Request>,
    clients: Arc<AtomicUsize>,
) {
    clients.fetch_add(1, Ordering::SeqCst);
    let _guard = ClientGuard(clients);
    let mut next = Some(first);
    loop {
        let line = match next.take() {
            Some(l) => l,
            None => {
                let mut line = String::new();
                match reader.by_ref().take(MAX_LINE).read_line(&mut line) {
                    Ok(0) | Err(_) => return,
                    Ok(_) => {}
                }
                line
            }
        };
        if !line.ends_with('\n') && line.len() as u64 >= MAX_LINE {
            let _ = writeln!(out, "{}", err("request line too long"));
            return;
        }
        if line.trim().is_empty() {
            continue;
        }
        let (rtx, rrx) = mpsc::channel();
        if tx.send(Request { line, reply: rtx }).is_err() {
            return; // app shutting down
        }
        let resp = rrx
            .recv_timeout(Duration::from_secs(60))
            .unwrap_or_else(|_| err("the simulator did not answer in time").to_string());
        if writeln!(out, "{resp}").and_then(|_| out.flush()).is_err() {
            return;
        }
    }
}

/// Runs the queued requests between physics frames (before `step_physics`).
pub fn control_system(
    server: Option<Res<ControlServer>>,
    mut sim: ResMut<SimRes>,
    mut ui: ResMut<ControlUi>,
    time: Res<Time>,
) {
    let now = time.elapsed_secs_f64();
    ui.toasts.retain(|(_, until)| *until > now);
    let Some(server) = server else { return };
    ui.clients = server.clients.load(Ordering::SeqCst);
    ui.web_clients = server.web_clients.load(Ordering::SeqCst);
    let Ok(rx) = server.rx.lock() else { return };
    // A few per frame at most; the rest wait for the next frame.
    for _ in 0..8 {
        let Ok(req) = rx.try_recv() else { break };
        let mut toasts = Vec::new();
        let resp = match serde_json::from_str::<Value>(&req.line) {
            Ok(v) => {
                let mut ctx = Ctx {
                    sim: &mut sim.0,
                    setups_dir: &server.setups_dir,
                    toasts: &mut toasts,
                };
                handle(&mut ctx, &v)
            }
            Err(e) => err(format!("request is not valid JSON: {e}")),
        };
        for t in toasts {
            info!("{t}");
            ui.toasts.push((t, now + TOAST_SECS));
        }
        let n = ui.toasts.len();
        if n > 6 {
            ui.toasts.drain(..n - 6);
        }
        let _ = req.reply.send(resp.to_string());
    }
}

/// A road scene entered on the default setup: one hint toast that the built-in `road`
/// setup exists (the setup is never switched automatically; not again when the scene is
/// only read again, `--watch-scene`).
pub fn setup_hint_system(
    sim: Res<SimRes>,
    mut ui: ResMut<ControlUi>,
    time: Res<Time>,
    mut seen: Local<Option<u32>>,
) {
    let gen = sim.0.scene_gen.wrapping_sub(sim.0.scene_reloads);
    if *seen == Some(gen) {
        return;
    }
    *seen = Some(gen);
    if let Some(h) = road_setup_hint(&sim.0) {
        info!("{h}");
        ui.toasts
            .push((h, time.elapsed_secs_f64() + 2.0 * TOAST_SECS));
    }
}

/// Enable the drive log and the control channel on `port`.
pub fn install(app: &mut App, open: &Opening) {
    app.world_mut().resource_mut::<SimRes>().0.log = Some(Box::default());
    if let Some((server, urls)) = start_server(open) {
        app.insert_resource(server);
        let code = urls.last().and_then(|u| crate::qr::Qr::new(u));
        // On the console, plainly (not through the log, whose prefixes would break the
        // code's lines), the code only on a terminal. Write errors are ignored: a closed
        // standard output must not stop the game.
        {
            use std::io::{IsTerminal, Write};
            let out = std::io::stdout();
            let block = crate::qr::console_block(&urls, code.as_ref(), out.is_terminal(), open.lan);
            let mut out = out.lock();
            let _ = out.write_all(block.as_bytes()).and_then(|_| out.flush());
        }
        let mut ui = app.world_mut().resource_mut::<ControlUi>();
        // The address a phone needs, as a QR code with the address under it, until
        // clicked (`qr::card_ui`; the drawer keeps the address and can show it again).
        ui.urls = urls;
        ui.card = open.card;
        ui.code = code;
        ui.lan = open.lan;
        app.add_systems(
            bevy_egui::EguiPrimaryContextPass,
            crate::qr::card_ui.after(crate::drawer::drawer_ui),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaping::RawInput;

    fn sim() -> Sim {
        let mut s = Sim::new();
        s.log = Some(Box::default());
        s
    }

    /// A car with pressures of its own and one set of tyres (none to fit): after a
    /// pressure change only the pressure reads as changed from the defaults, not the
    /// stiffnesses it sets. (The city car stands in for such a car.)
    #[test]
    fn defaults_follow_pressures_without_tyre_sets() {
        let kind = CarKind::CityCar;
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

    fn call(sim: &mut Sim, dir: &Path, req: Value) -> Value {
        let mut toasts = Vec::new();
        let mut ctx = Ctx {
            sim,
            setups_dir: dir,
            toasts: &mut toasts,
        };
        handle(&mut ctx, &req)
    }

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("m7-control-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn value_of(sim: &mut Sim, dir: &Path, name: &str) -> f64 {
        let v = call(sim, dir, json!({"cmd": "list_tunables", "filter": name}));
        v["tunables"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap()["value"]
            .as_f64()
            .unwrap()
    }

    #[test]
    fn set_reset_save_load() {
        let dir = tmpdir("setup");
        let mut s = sim();
        let v = call(
            &mut s,
            &dir,
            json!({"cmd": "set", "changes": {"front.arb_rate": 9000.0, "lsd.preload": 80.0}}),
        );
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["changes"]["front.arb_rate"]["new"], 9000.0);
        assert_eq!(value_of(&mut s, &dir, "front.arb_rate"), 9000.0);
        assert_eq!(value_of(&mut s, &dir, "lsd.preload"), 80.0);

        // Out of range or unknown: rejected, nothing changes.
        let v = call(
            &mut s,
            &dir,
            json!({"cmd": "set", "changes": {"lsd.preload": 10.0, "front.arb_rate": -5.0}}),
        );
        assert_eq!(v["ok"], false);
        assert!(v["error"].as_str().unwrap().contains("outside"), "{v}");
        assert_eq!(value_of(&mut s, &dir, "lsd.preload"), 80.0);
        let v = call(
            &mut s,
            &dir,
            json!({"cmd": "set", "changes": {"lsd.preload": 10.0, "no.such": 1.0}}),
        );
        assert_eq!(v["ok"], false);
        assert_eq!(value_of(&mut s, &dir, "lsd.preload"), 80.0);
        // Cross-field check.
        let v = call(
            &mut s,
            &dir,
            json!({"cmd": "set", "changes": {"driveline.launch_bite_rpm": 3100.0}}),
        );
        assert_eq!(v["ok"], false, "{v}");

        // Engine, save, reset, load.
        let v = call(&mut s, &dir, json!({"cmd": "set_engine", "engine": "1.6"}));
        assert_eq!(v["ok"], true, "{v}");
        let v = call(&mut s, &dir, json!({"cmd": "save_setup", "name": "test_a"}));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["setup"]["engine"], "1.6");
        assert_eq!(v["setup"]["values"].as_object().unwrap().len(), 2);
        let v = call(
            &mut s,
            &dir,
            json!({"cmd": "save_setup", "name": "../evil"}),
        );
        assert_eq!(v["ok"], false);

        let v = call(&mut s, &dir, json!({"cmd": "reset_setup"}));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(value_of(&mut s, &dir, "front.arb_rate"), 4000.0);
        assert!(s.car.params().engine.id == "1.6", "reset keeps the engine");
        let v = call(&mut s, &dir, json!({"cmd": "reset_setup", "engine": "2.0"}));
        assert_eq!(v["ok"], true);
        assert!(s.car.params().engine.id == "2.0");

        let v = call(&mut s, &dir, json!({"cmd": "list_setups"}));
        assert_eq!(v["setups"], json!(["drift", "road", "test_a"]));
        assert_eq!(v["builtin"], json!(["drift", "road"]));
        let v = call(&mut s, &dir, json!({"cmd": "load_setup", "name": "test_a"}));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(value_of(&mut s, &dir, "front.arb_rate"), 9000.0);
        assert_eq!(value_of(&mut s, &dir, "lsd.preload"), 80.0);
        assert!(s.car.params().engine.id == "1.6");
        let v = call(
            &mut s,
            &dir,
            json!({"cmd": "load_setup", "name": "missing"}),
        );
        assert_eq!(v["ok"], false);

        let v = call(&mut s, &dir, json!({"cmd": "status"}));
        assert_eq!(v["ok"], true);
        assert_eq!(v["wheels"].as_array().unwrap().len(), 4);
        assert_eq!(v["position"]["scene"], "lot");
        assert!(
            v["position"]["x"].is_number() && v["position"].get("station_m").is_none(),
            "{v}"
        );
        assert_eq!(call(&mut s, &dir, json!({"cmd": "bogus"}))["ok"], false);
        assert_eq!(call(&mut s, &dir, json!({"cmd": "reset_car"}))["ok"], true);
        assert_eq!(
            call(&mut s, &dir, json!({"cmd": "reset_to_start"}))["ok"],
            true
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The built-in `road` setup: listed and loadable with no file, every value a known
    /// tunable within its range, the default setup itself untouched; a saved file of the
    /// same name wins; the road-scene hint only on the default setup.
    #[test]
    fn builtin_road_setup() {
        let dir = tmpdir("builtin");
        let (p, doc) =
            setup_from_json("road", builtin_setup("road").unwrap()).expect("road setup parses");
        let values = doc["values"].as_object().unwrap();
        assert!(!values.is_empty(), "road setup changes something");
        for (k, v) in values {
            let t = tuning::find(k).unwrap_or_else(|| panic!("unknown tunable {k}"));
            let x = v.as_f64().unwrap();
            assert!(
                x >= t.min && x <= t.max,
                "{k} = {x} outside [{}, {}]",
                t.min,
                t.max
            );
            assert!(
                differs(t, &p, &CarParams::roadster()),
                "{k} equals the default"
            );
        }
        // The default keeps its own values for everything `road` changes (the lot's
        // handling and selftest numbers are pinned by their own tests).
        let def = CarParams::roadster();
        for (k, x) in [
            ("front.spring_rate", 21000.0),
            ("front.rebound_damping", 3800.0),
            ("rear.rebound_damping", 3300.0),
            ("front.bump_gap", 40.0),
            ("brakes.bias", 0.62),
        ] {
            let got = (tuning::find(k).unwrap().get)(&def);
            assert!(
                (got - x).abs() < 0.005 * x,
                "default {k} = {got}, expected {x}"
            );
        }

        let mut s = sim();
        assert!(road_setup_hint(&s).is_none(), "no hint on the lot");
        let v = call(&mut s, &dir, json!({"cmd": "list_setups"}));
        assert_eq!(v["setups"], json!(["drift", "road"]));
        let v = call(&mut s, &dir, json!({"cmd": "load_setup", "name": "road"}));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["source"], "built-in");
        for (k, x) in values {
            assert_eq!(value_of(&mut s, &dir, k), x.as_f64().unwrap(), "{k}");
        }
        // A saved setup called `road` replaces the built-in.
        call(&mut s, &dir, json!({"cmd": "reset_setup"}));
        call(
            &mut s,
            &dir,
            json!({"cmd": "set", "changes": {"lsd.preload": 80.0}}),
        );
        assert_eq!(
            call(&mut s, &dir, json!({"cmd": "save_setup", "name": "road"}))["ok"],
            true
        );
        call(&mut s, &dir, json!({"cmd": "reset_setup"}));
        let v = call(&mut s, &dir, json!({"cmd": "load_setup", "name": "road"}));
        assert_eq!(v["source"], "user", "{v}");
        assert_eq!(value_of(&mut s, &dir, "lsd.preload"), 80.0);
        let v = call(&mut s, &dir, json!({"cmd": "list_setups"}));
        assert_eq!(v["setups"], json!(["drift", "road"]));
        assert_eq!(v["builtin"], json!(["drift"]));
        let _ = std::fs::remove_dir_all(&dir);

        // The hint: road scene + default setup only (needs a baked road scene).
        let mut s = sim();
        if s.set_scene(crate::scene::SceneId::TusaCefalu).is_ok() {
            assert!(road_setup_hint(&s).unwrap().contains("'road'"));
            let mut toasts = Vec::new();
            let mut ctx = Ctx {
                sim: &mut s,
                setups_dir: &dir,
                toasts: &mut toasts,
            };
            assert_eq!(
                handle(&mut ctx, &json!({"cmd": "load_setup", "name": "road"}))["ok"],
                true
            );
            assert!(road_setup_hint(&s).is_none());
        }
    }

    /// Every built-in setup parses, validates and loads: each value a known tunable within
    /// its range and different from the default, the default's own values untouched by
    /// `drift`.
    #[test]
    fn builtin_setups_parse_and_validate() {
        assert!(BUILTIN_SETUPS.iter().any(|(n, _)| *n == "drift"));
        let dir = tmpdir("builtins");
        for (name, text) in BUILTIN_SETUPS {
            valid_setup_name(name).unwrap();
            let (p, doc) = setup_from_json(name, text).unwrap_or_else(|e| panic!("{e}"));
            tuning::validate(&p).unwrap();
            let values = doc["values"].as_object().unwrap();
            assert!(!values.is_empty(), "{name} changes something");
            for (k, v) in values {
                let t = tuning::find(k).unwrap_or_else(|| panic!("{name}: unknown tunable {k}"));
                let x = v.as_f64().unwrap();
                assert!(
                    x >= t.min && x <= t.max,
                    "{name}: {k} = {x} outside [{}, {}]",
                    t.min,
                    t.max
                );
                assert!(
                    differs(t, &p, &CarParams::roadster()),
                    "{name}: {k} equals the default"
                );
            }
            let mut s = sim();
            let v = call(&mut s, &dir, json!({"cmd": "load_setup", "name": name}));
            assert_eq!(v["ok"], true, "{name}: {v}");
            assert_eq!(v["source"], "built-in");
        }
        let def = CarParams::roadster();
        for (k, x) in [
            ("steering.rack_travel", 50.0),
            ("front.caster_adjust_deg", 0.0),
        ] {
            let got = (tuning::find(k).unwrap().get)(&def);
            assert!(
                (got - x).abs() < 1e-6 + 0.005 * x.abs(),
                "default {k} = {got}, expected {x}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The hatchback 4x4: its own tunables (none of the roadster's limited-slip
    /// settings; asking for one is refused and changes nothing), no engine swap, its
    /// setups in its own folder, and a roadster setup is not loaded on it.
    /// The city car on the control channel: its own tunables (tyre pressures; no fifth
    /// gear, no limited slip), its tyre set as a fitted part, its setups in its own folder
    /// holding both, the gearbox's state in the status.
    /// The cup hatchback's tyres and engine are one state: whatever changes them on the
    /// control channel (a setup loaded or reset, `set_engine`, `set_tyres`) moves the
    /// options the next choice of the car and `car.json` take, and marks them for saving.
    #[test]
    fn cup_options_follow_setups_and_the_control_channel() {
        use m7_physics::cars::cup_hatchback::TyreSet as CupTyres;
        let dir = tmpdir("cup-options");
        let mut s = sim();
        // (The options' tyres and engine as the sim holds them, and the change mark.)
        let cup = CarKind::CupHatchback;
        let held = |s: &Sim| {
            let v = crate::cars::options::now(cup, s);
            let at = |r| v[crate::cars::options::find(cup, r).unwrap()];
            (CupTyres::ALL[at(crate::cars::options::Role::Tyres)], cup.engines()[at(crate::cars::options::Role::Engine)].0)
        };
        s.set_car(CarKind::CupHatchback);
        assert_eq!((held(&s).0, held(&s).1, s.kept.changed(cup)), (CupTyres::Slick, "1.6c", false));
        // A setup on road tyres with the free intake, saved; then the car reset to its
        // default setup with the cup engine (`reset_setup` keeps the tyres fitted) and
        // put back on slicks.
        for req in [
            json!({"cmd": "set_tyres", "tyres": "road"}),
            json!({"cmd": "set_engine", "engine": "1.6f"}),
            json!({"cmd": "save_setup", "name": "wet_free"}),
        ] {
            let v = call(&mut s, &dir, req);
            assert_eq!(v["ok"], true, "{v}");
        }
        assert_eq!((held(&s).0, held(&s).1, s.kept.changed(cup)), (CupTyres::Road, "1.6f", true));
        crate::cars::options::clear_changed(&mut s);
        let v = call(&mut s, &dir, json!({"cmd": "reset_setup", "engine": "1.6c"}));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(tuning::tyres_of(cup, s.car.params()).map(|t| t.key()), Some("road"));
        assert_eq!((held(&s).0, held(&s).1, s.kept.changed(cup)), (CupTyres::Road, "1.6c", true));
        let v = call(&mut s, &dir, json!({"cmd": "set_tyres", "tyres": "slick"}));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(held(&s), (CupTyres::Slick, "1.6c"));
        crate::cars::options::clear_changed(&mut s);
        // Loading the setup fits its tyres and engine, and the options follow.
        let v = call(&mut s, &dir, json!({"cmd": "load_setup", "name": "wet_free"}));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(tuning::tyres_of(cup, s.car.params()).map(|t| t.key()), Some("road"));
        assert_eq!(s.car.params().engine.id, "1.6f");
        assert_eq!((held(&s).0, held(&s).1, s.kept.changed(cup)), (CupTyres::Road, "1.6f", true));
        assert_eq!(crate::cars::cup_options_now(&s).engine, "1.6f");
        // Away and back: the car comes back as it was left.
        s.set_car(CarKind::Roadster);
        s.set_car(CarKind::CupHatchback);
        assert_eq!(tuning::tyres_of(cup, s.car.params()).map(|t| t.key()), Some("road"));
        assert_eq!(s.car.params().engine.id, "1.6f");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn city_car_tunables_tyres_and_setups() {
        let dir = tmpdir("city");
        let mut s = sim();
        s.set_car(CarKind::CityCar);
        let v = call(&mut s, &dir, json!({"cmd": "list_tunables"}));
        assert_eq!((v["ok"].as_bool(), v["car"].as_str()), (Some(true), Some("city-car")), "{v}");
        let names: Vec<&str> = v["tunables"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        for n in ["tyre.front.pressure", "tyre.rear.pressure", "driveline.ratio_4", "rear.camber_deg"] {
            assert!(names.contains(&n), "{n} missing: {names:?}");
        }
        for n in ["driveline.ratio_5", "lsd.preload", "tyre.front.radial_stiffness"] {
            assert!(!names.contains(&n), "{n} listed");
        }
        assert_eq!(value_of(&mut s, &dir, "tyre.front.pressure"), 1.2);
        assert_eq!(value_of(&mut s, &dir, "tyre.rear.pressure"), 1.6);
        let v = call(&mut s, &dir, json!({"cmd": "status"}));
        assert_eq!((v["car"].as_str(), v["tyres"].as_str(), v["shift_assist"].as_bool()), (Some("city-car"), Some("radial"), Some(true)), "{v}");
        assert_eq!(v["shift_in_progress"], false);
        assert!(v.get("four_wheel_drive").is_none());
        // Pressures: applied without a rebuild; out of range refused; not on another car.
        let v = call(&mut s, &dir, json!({"cmd": "set", "changes": {"tyre.front.pressure": 1.6, "tyre.rear.pressure": 1.3}}));
        assert_eq!((v["ok"].as_bool(), v["car_kept_motion"].as_bool()), (Some(true), Some(true)), "{v}");
        assert_eq!(call(&mut s, &dir, json!({"cmd": "set", "changes": {"tyre.rear.pressure": 4.0}}))["ok"], false);
        // The other set of tyres: the pressures stay, and they are not "changes".
        let v = call(&mut s, &dir, json!({"cmd": "set_tyres", "tyres": "cross-ply"}));
        assert_eq!((v["ok"].as_bool(), v["old"].as_str(), v["new"].as_str()), (Some(true), Some("radial"), Some("cross-ply")), "{v}");
        assert_eq!(call(&mut s, &dir, json!({"cmd": "set_tyres", "tyres": "slicks"}))["ok"], false);
        assert_eq!(value_of(&mut s, &dir, "tyre.front.pressure"), 1.6);
        let v = call(&mut s, &dir, json!({"cmd": "status"}));
        assert_eq!(v["tyres"], "cross-ply");
        let mut changed: Vec<&str> = v["setup_changed_from_default"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
        changed.sort();
        assert_eq!(changed, ["tyre.front.pressure", "tyre.rear.pressure"], "{v}");
        // Saved in its own folder with the tyres, loaded back after a reset.
        let v = call(&mut s, &dir, json!({"cmd": "save_setup", "name": "soft-rear"}));
        assert_eq!(v["ok"], true, "{v}");
        assert!(v["path"].as_str().unwrap().contains("city-car"), "{v}");
        assert_eq!((v["setup"]["car"].as_str(), v["setup"]["tyres"].as_str(), v["setup"]["engine"].as_str()), (Some("city-car"), Some("cross-ply"), Some("0.5")));
        assert_eq!(v["setup"]["values"], json!({"tyre.front.pressure": 1.6, "tyre.rear.pressure": 1.3}));
        let grip = s.car.params().tyre_rear.muy;
        assert_eq!(call(&mut s, &dir, json!({"cmd": "set_tyres", "tyres": "radial"}))["ok"], true);
        assert_eq!(call(&mut s, &dir, json!({"cmd": "reset_setup"}))["ok"], true);
        assert_eq!(value_of(&mut s, &dir, "tyre.rear.pressure"), 1.6);
        assert!(s.car.params().tyre_rear.muy > grip, "the radials grip more");
        assert_eq!(call(&mut s, &dir, json!({"cmd": "load_setup", "name": "soft-rear"}))["ok"], true);
        assert_eq!(value_of(&mut s, &dir, "tyre.rear.pressure"), 1.3);
        assert_eq!(tuning::tyres_of(CarKind::CityCar, s.car.params()).map(|t| t.key()), Some("cross-ply"));
        assert_eq!(s.car.params().tyre_rear.muy, grip);
        // Not on another car; its setup is not the roadster's.
        s.set_car(CarKind::Roadster);
        assert_eq!(call(&mut s, &dir, json!({"cmd": "set_tyres", "tyres": "cross-ply"}))["ok"], false);
        let v = call(&mut s, &dir, json!({"cmd": "set", "changes": {"tyre.front.pressure": 1.5}}));
        assert_eq!(v["ok"], false, "{v}");
        assert_eq!(call(&mut s, &dir, json!({"cmd": "load_setup", "name": "soft-rear"}))["ok"], false);
        assert!(call(&mut s, &dir, json!({"cmd": "status"})).get("tyres").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A saloon setup with the two spring rows changed (its own tunables: rates at the
    /// springs, which set the physics' rates through the lever ratios) is saved in the
    /// saloon's folder, and loaded back after a reset it gives the same springs.
    #[test]
    fn saloon_setup_with_its_spring_rows() {
        use m7_physics::cars::saloon as sa;
        let dir = tmpdir("saloon");
        let mut s = sim();
        s.set_car(CarKind::Saloon);
        let stock = (s.car.params().front_coilover.rate, s.car.params().rear_coilover.rate);
        let v = call(&mut s, &dir, json!({"cmd": "set", "changes": {"front.coil_spring_rate": 60e3, "rear.coil_spring_rate": 30e3}}));
        assert_eq!(v["ok"], true, "{v}");
        let want = (sa::front_rate() * 60e3 / sa::FRONT_SPRING, sa::rear_rate() * 30e3 / sa::REAR_SPRING);
        let rates = |s: &Sim| (s.car.params().front_coilover.rate, s.car.params().rear_coilover.rate);
        let close = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6;
        assert!(close(rates(&s), want), "{:?} {want:?}", rates(&s));
        let v = call(&mut s, &dir, json!({"cmd": "save_setup", "name": "stiff"}));
        assert_eq!(v["ok"], true, "{v}");
        assert!(v["path"].as_str().unwrap().contains("saloon"), "{v}");
        assert_eq!((v["setup"]["car"].as_str(), v["setup"]["engine"].as_str()), (Some("saloon"), Some("2.3v6")), "{v}");
        assert!(v["setup"].get("tyres").is_none(), "one set of tyres: none named ({v})");
        let values = v["setup"]["values"].as_object().unwrap();
        assert_eq!(values.keys().map(|k| k.as_str()).collect::<Vec<_>>(), ["front.coil_spring_rate", "rear.coil_spring_rate"], "{v}");
        assert!((values["front.coil_spring_rate"].as_f64().unwrap() - 60e3).abs() < 1e-6 && (values["rear.coil_spring_rate"].as_f64().unwrap() - 30e3).abs() < 1e-6, "{v}");
        assert_eq!(call(&mut s, &dir, json!({"cmd": "reset_setup"}))["ok"], true);
        assert!(close(rates(&s), stock), "{:?} {stock:?}", rates(&s));
        assert_eq!(call(&mut s, &dir, json!({"cmd": "load_setup", "name": "stiff"}))["ok"], true);
        assert!(close(rates(&s), want), "{:?} {want:?}", rates(&s));
        assert_eq!(value_of(&mut s, &dir, "front.coil_spring_rate"), 60e3);
        assert_eq!(value_of(&mut s, &dir, "rear.coil_spring_rate"), 30e3);
        // Not another car's.
        s.set_car(CarKind::Roadster);
        assert_eq!(call(&mut s, &dir, json!({"cmd": "load_setup", "name": "stiff"}))["ok"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hatchback_tunables_and_setups_per_car() {
        let dir = tmpdir("hatch");
        let mut s = sim();
        // A roadster setup first, in the setups folder itself.
        call(&mut s, &dir, json!({"cmd": "set", "changes": {"lsd.preload": 80.0}}));
        assert_eq!(call(&mut s, &dir, json!({"cmd": "save_setup", "name": "mine"}))["ok"], true);
        s.set_car(CarKind::Hatchback4x4);
        assert_eq!(s.kind, CarKind::Hatchback4x4);
        let v = call(&mut s, &dir, json!({"cmd": "list_tunables"}));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["car"], "hatchback-4x4");
        let names: Vec<&str> = v["tunables"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(!names.iter().any(|n| n.starts_with("lsd.")), "{names:?}");
        assert!(names.contains(&"front.spring_rate") && !names.contains(&"rear.spring_rate"));
        assert_eq!(v["count"].as_u64().unwrap() as usize, names.len());
        assert!(names.len() < tuning::registry().len());
        let clutch = v["tunables"].as_array().unwrap().iter().find(|t| t["name"] == "driveline.clutch_capacity").unwrap();
        assert_eq!(clutch["value"], 120.0);
        assert!(clutch["min"].as_f64().unwrap() <= 120.0, "{clutch}");
        // Refused cleanly, nothing applied.
        let arb0 = value_of(&mut s, &dir, "front.arb_rate");
        let v = call(&mut s, &dir, json!({"cmd": "set", "changes": {"front.arb_rate": 7000.0, "lsd.preload": 80.0}}));
        assert_eq!(v["ok"], false);
        assert!(v["error"].as_str().unwrap().contains("hatchback 4x4 has no 'lsd.preload'"), "{v}");
        assert_eq!(value_of(&mut s, &dir, "front.arb_rate"), arb0);
        let v = call(&mut s, &dir, json!({"cmd": "set_engine", "engine": "2.0"}));
        assert_eq!(v["ok"], false, "{v}");
        assert_eq!(s.car.params().engine.id, "0.97");
        // Its own setups: none built in; the roadster's are not listed nor loadable.
        let v = call(&mut s, &dir, json!({"cmd": "list_setups"}));
        assert_eq!(v["setups"], json!([]), "{v}");
        assert!(v["dir"].as_str().unwrap().ends_with("hatchback-4x4"), "{v}");
        assert_eq!(call(&mut s, &dir, json!({"cmd": "load_setup", "name": "road"}))["ok"], false);
        assert_eq!(call(&mut s, &dir, json!({"cmd": "load_setup", "name": "mine"}))["ok"], false);
        // A copied roadster file in its folder is refused by its contents.
        std::fs::create_dir_all(dir.join("hatchback-4x4")).unwrap();
        std::fs::copy(dir.join("mine.json"), dir.join("hatchback-4x4/stray.json")).unwrap();
        let v = call(&mut s, &dir, json!({"cmd": "load_setup", "name": "stray"}));
        assert!(v["error"].as_str().unwrap().contains("is for the roadster"), "{v}");
        // Save, reset, load.
        assert_eq!(call(&mut s, &dir, json!({"cmd": "set", "changes": {"front.arb_rate": 7000.0}}))["ok"], true);
        let v = call(&mut s, &dir, json!({"cmd": "save_setup", "name": "firm"}));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["setup"]["car"], "hatchback-4x4");
        assert_eq!(v["setup"]["values"], json!({"front.arb_rate": 7000.0}));
        assert!(dir.join("hatchback-4x4/firm.json").exists());
        assert_eq!(call(&mut s, &dir, json!({"cmd": "reset_setup"}))["ok"], true);
        assert_eq!(value_of(&mut s, &dir, "front.arb_rate"), arb0);
        let v = call(&mut s, &dir, json!({"cmd": "load_setup", "name": "firm"}));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(value_of(&mut s, &dir, "front.arb_rate"), 7000.0);
        let v = call(&mut s, &dir, json!({"cmd": "status"}));
        assert_eq!((v["car"].as_str(), v["four_wheel_drive"].as_bool()), (Some("hatchback-4x4"), Some(false)));
        assert_eq!(v["setup_changed_from_default"], json!(["front.arb_rate"]));
        assert!(road_setup_hint(&s).is_none());
        // Back on the roadster: its setups as they were.
        s.set_car(CarKind::Roadster);
        let v = call(&mut s, &dir, json!({"cmd": "list_setups"}));
        assert_eq!(v["setups"], json!(["drift", "mine", "road"]));
        assert_eq!(call(&mut s, &dir, json!({"cmd": "load_setup", "name": "firm"}))["ok"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn summary_and_trace() {
        let dir = tmpdir("summary");
        let mut s = sim();
        let v = call(&mut s, &dir, json!({"cmd": "drive_summary"}));
        assert_eq!(v["ok"], true);
        // Pull away hard, then turn.
        let mut raw = RawInput {
            throttle: 1.0,
            analog_pedals: true,
            analog_steer: true,
            ..Default::default()
        };
        for i in 0..6000 {
            if i == 3000 {
                raw.steer = 0.5;
                raw.throttle = 0.6;
            }
            s.tick(&raw);
        }
        let v = call(&mut s, &dir, json!({"cmd": "drive_summary", "seconds": 10}));
        assert_eq!(v["ok"], true, "{v}");
        let sm = &v["summary"];
        assert!(
            (sm["duration_s"].as_f64().unwrap() - 6.0).abs() < 0.1,
            "{sm}"
        );
        assert!(sm["speed_kmh"]["max"].as_f64().unwrap() > 20.0, "{sm}");
        assert!(sm["distance_m"].as_f64().unwrap() > 10.0, "{sm}");
        assert!(
            sm["throttle"]["frac_pressed"].as_f64().unwrap() > 0.9,
            "{sm}"
        );
        assert!(sm["g"]["lat_max"].as_f64().unwrap() > 0.1, "{sm}");

        let v = call(
            &mut s,
            &dir,
            json!({"cmd": "trace", "seconds": 2, "hz": 10, "channels": ["t", "speed_kmh", "fz_rl"]}),
        );
        assert_eq!(v["ok"], true, "{v}");
        let rows = v["rows"].as_array().unwrap();
        assert!(rows.len() >= 19 && rows.len() <= 21, "{}", rows.len());
        assert_eq!(rows[0].as_array().unwrap().len(), 3);
        // Position channels; no road on the lot (null).
        let v = call(
            &mut s,
            &dir,
            json!({"cmd": "trace", "seconds": 1, "hz": 10, "channels": ["x", "z", "station", "contact_n"]}),
        );
        assert_eq!(v["scene"], "lot", "{v}");
        let row = &v["rows"][0];
        assert!(
            row[0].is_number() && row[2].is_null() && row[3] == 0.0,
            "{row}"
        );
        let v = call(&mut s, &dir, json!({"cmd": "trace", "channels": ["nope"]}));
        assert_eq!(v["ok"], false);

        // A setup change while driving.
        let before = s.car.telemetry().speed;
        let v = call(
            &mut s,
            &dir,
            json!({"cmd": "set", "changes": {"tyre.rear.grip_lat": 1.2}}),
        );
        assert_eq!(v["ok"], true, "{v}");
        let after = s.car.telemetry().speed;
        if v["car_kept_motion"] == true {
            assert!((after - before).abs() < 0.5, "{before} -> {after}");
        } else {
            assert!(after.abs() < 0.5, "fallback stops the car: {after}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Over a real socket, with a headless simulation answering: a command in the body of
    /// a browser's request never runs, the JSON-lines channel still works, and the page's
    /// calls need the run's key.
    #[test]
    fn the_port_tells_its_clients_apart() {
        use std::net::Shutdown;
        let dir = std::env::temp_dir().join(format!("m7-control-web-{}", std::process::id()));
        let (server, port, access) =
            start_server_on("127.0.0.1", 0, Some("test-key-77".into()), dir.clone()).unwrap();
        assert_eq!(access.key, "test-key-77");
        let ran = Arc::new(Mutex::new(Vec::<String>::new()));
        let ran_w = ran.clone();
        let setups_dir = server.setups_dir.clone();
        std::thread::spawn(move || {
            let mut sim = sim();
            let rx = server.rx.lock().unwrap();
            while let Ok(req) = rx.recv_timeout(Duration::from_secs(30)) {
                let v: Value = serde_json::from_str(&req.line).unwrap();
                ran_w.lock().unwrap().push(v["cmd"].as_str().unwrap_or("").to_string());
                let mut toasts = Vec::new();
                let mut ctx = Ctx { sim: &mut sim, setups_dir: &setups_dir, toasts: &mut toasts };
                let _ = req.reply.send(handle(&mut ctx, &v).to_string());
            }
        });
        let talk = |raw: &str| -> String {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
            s.write_all(raw.as_bytes()).unwrap();
            let _ = s.shutdown(Shutdown::Write);
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            out
        };
        let resets = || ran.lock().unwrap().iter().filter(|c| *c == "reset_car").count();

        // A browser's request with a JSON line in its body (another site's page can send
        // this without asking first): nothing runs.
        let body = "\n{\"cmd\":\"reset_car\"}\n";
        let r = talk(&format!(
            "POST / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ));
        assert!(r.starts_with("HTTP/1.1 404"), "{r}");
        let r = talk(&format!(
            "POST /api HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ));
        assert!(r.starts_with("HTTP/1.1 401"), "{r}");
        // A first line that is neither: refused, the rest is not read as commands.
        let r = talk("hello\n{\"cmd\":\"reset_car\"}\n");
        assert!(r.contains("not a request"), "{r}");
        assert_eq!(resets(), 0, "no smuggled command ran");

        // The JSON-lines channel (m7-mcp) as before.
        let r = talk("{\"cmd\":\"status\"}\n\n{\"cmd\":\"reset_car\"}\n");
        let lines: Vec<&str> = r.lines().collect();
        assert_eq!(lines.len(), 2, "{r}");
        assert!(lines.iter().all(|l| l.contains("\"ok\":true")), "{r}");
        assert_eq!(resets(), 1);

        // The page: open to anyone who can reach the port.
        let r = talk(&format!("GET /?key=x HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"));
        assert!(r.starts_with("HTTP/1.1 200") && r.contains("<title>7m tuning</title>"), "{}", &r[..200.min(r.len())]);
        // Its calls: with the key and a JSON body.
        let api = |key: &str, body: &str| {
            talk(&format!(
                "POST /api HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nX-M7-Key: {key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ))
        };
        let r = api("wrong-key", "{\"cmd\":\"reset_car\"}");
        assert!(r.starts_with("HTTP/1.1 401"), "{r}");
        assert_eq!(resets(), 1);
        let r = api("test-key-77", "{\"cmd\":\"reset_car\"}");
        assert!(r.starts_with("HTTP/1.1 200") && r.contains("\"ok\":true"), "{r}");
        assert_eq!(resets(), 2);
        let r = api("test-key-77", "{\"cmd\":\"describe\"}");
        assert!(r.contains("\"car\":\"roadster\"") && r.contains("\"groups\""), "{r}");

        // The live stream: server-sent events of the status, with the key only.
        let r = talk(&format!("GET /events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"));
        assert!(r.starts_with("HTTP/1.1 401"), "{r}");
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        write!(s, "GET /events?key=test-key-77 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").unwrap();
        let mut got = String::new();
        let mut buf = [0u8; 4096];
        while got.matches("data: ").count() < 2 {
            let n = s.read(&mut buf).unwrap();
            assert!(n > 0, "stream closed: {got}");
            got.push_str(std::str::from_utf8(&buf[..n]).unwrap());
        }
        assert!(got.starts_with("HTTP/1.1 200") && got.contains("text/event-stream"), "{got}");
        assert!(got.contains("data: {") && got.contains("\"speed_kmh\""), "{got}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
