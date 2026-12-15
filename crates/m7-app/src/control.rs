//! Live control channel for setup tuning (used by the `m7-mcp` server).
//!
//! A TCP listener on 127.0.0.1 (default port 47777) speaks JSON lines: one request object
//! per line, one response object per line. Connection threads hand requests to a Bevy
//! system over a channel; the system owns the simulation and executes them between physics
//! frames, then sends the reply back. The command handler itself (`handle`) is plain Rust
//! and runs on a headless `Sim` in the tests.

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

fn engine_by_code(code: &str) -> Result<EngineParams, String> {
    match code {
        "2.0" => Ok(EngineParams::i4_2000()),
        "1.6" => Ok(EngineParams::i4_1600()),
        _ => Err(format!(
            "unknown engine '{code}': use \"2.0\" (2.0 l / 180 bhp) or \"1.6\" (1.6 l / 135 bhp)"
        )),
    }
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

/// Check one change against the registry; returns the tunable and the value.
fn check_change(name: &str, v: &Value) -> Result<(&'static Tunable, f64), String> {
    let t = tuning::find(name)
        .ok_or_else(|| format!("unknown tunable '{name}' (see list_tunables)"))?;
    let x = v
        .as_f64()
        .ok_or_else(|| format!("{name}: value must be a number, got {v}"))?;
    if !x.is_finite() || x < t.min || x > t.max {
        return Err(format!(
            "{name}: {x} is outside [{}, {}] {}",
            t.min, t.max, t.unit
        ));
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
    for &(name, x) in changes {
        let (t, x) = check_change(name, &json!(x))?;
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
    let def = CarParams::roadster();
    let changed: Vec<&str> = tuning::registry()
        .iter()
        .filter(|tn| differs(tn, sim.car.params(), &def))
        .map(|tn| tn.name)
        .collect();
    json!({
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

pub fn builtin_setup(name: &str) -> Option<&'static str> {
    BUILTIN_SETUPS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, t)| *t)
}

/// Where setup `name` comes from: the user's file, else a built-in. (JSON text, source).
fn setup_text(dir: &Path, name: &str) -> Result<(String, &'static str), String> {
    valid_setup_name(name)?;
    let path = dir.join(format!("{name}.json"));
    match crate::store::read_to_string(&path) {
        Ok(t) => Ok((t, "user")),
        Err(e) => match builtin_setup(name) {
            Some(t) if !crate::store::exists(&path) => Ok((t.to_string(), "built-in")),
            _ => Err(format!(
                "cannot read setup '{name}' ({}): {e}",
                path.display()
            )),
        },
    }
}

/// A setup document as full parameters (default setup plus its changes), checked.
pub fn setup_from_json(name: &str, text: &str) -> Result<(CarParams, Value), String> {
    let doc: Value =
        serde_json::from_str(text).map_err(|e| format!("setup '{name}' is not valid JSON: {e}"))?;
    let mut p = CarParams::roadster();
    if let Some(code) = doc.get("engine").and_then(Value::as_str) {
        p.engine = engine_by_code(code)?;
    }
    if let Some(values) = doc.get("values") {
        let values = values
            .as_object()
            .ok_or_else(|| format!("setup '{name}': 'values' must be an object"))?;
        for (k, v) in values {
            let (t, x) = check_change(k, v).map_err(|e| format!("setup '{name}': {e}"))?;
            (t.set)(&mut p, x);
        }
    }
    tuning::validate(&p).map_err(|e| format!("setup '{name}': {e}"))?;
    Ok((p, doc))
}

/// Names of the user's setups in `dir` and the built-ins (sorted, each once).
pub fn setup_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = BUILTIN_SETUPS.iter().map(|(n, _)| n.to_string()).collect();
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

/// Whether `name` is a built-in with no user file of that name in `dir`.
pub fn is_builtin_only(dir: &Path, name: &str) -> bool {
    builtin_setup(name).is_some() && !crate::store::exists(&dir.join(format!("{name}.json")))
}

/// The one-line hint for a road scene driven on the default setup (None otherwise).
pub fn road_setup_hint(sim: &Sim) -> Option<String> {
    let def = CarParams::roadster();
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
    match cmd {
        "status" => Ok(status(ctx.sim)),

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
            let def = CarParams::roadster();
            let list: Vec<Value> = tuning::registry()
                .iter()
                .filter(|t| t.name.contains(filter))
                .map(|t| {
                    json!({
                        "name": t.name, "label": t.label, "group": t.group.key(), "rebuild": t.rebuild,
                        "value": sig((t.get)(p)), "default": sig((t.get)(&def)),
                        "unit": t.unit, "min": t.min, "max": t.max, "description": t.desc,
                    })
                })
                .collect();
            Ok(json!({"engine": p.engine.name, "count": list.len(), "tunables": list}))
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
                Some(code) => engine_by_code(code)?,
                None => ctx.sim.car.params().engine.clone(),
            };
            let mut p = CarParams::roadster();
            p.engine = engine;
            let kept = apply(ctx, p)?;
            ctx.toasts.push(format!("setup: reset to default ({})", engine_code(&ctx.sim.car.params().engine)));
            Ok(json!({"engine": ctx.sim.car.params().engine.name, "car_kept_motion": kept}))
        }

        "set_engine" => {
            let code = str_arg(req, "engine")?;
            let e = engine_by_code(code)?;
            let old = ctx.sim.car.params().engine.name;
            ctx.sim.car.set_engine(e);
            let new = ctx.sim.car.params().engine.name;
            ctx.toasts.push(format!("engine: {new}"));
            Ok(json!({"old": old, "new": new, "car_kept_motion": true}))
        }

        "save_setup" => {
            let name = str_arg(req, "name")?;
            valid_setup_name(name)?;
            let p = ctx.sim.car.params();
            let def = CarParams::roadster();
            let mut values = Map::new();
            for t in tuning::registry() {
                if differs(t, p, &def) {
                    values.insert(t.name.into(), json!(sig((t.get)(p))));
                }
            }
            let doc = json!({"engine": engine_code(&p.engine), "values": values});
            crate::store::create_dir_all(ctx.setups_dir).map_err(|e| format!("cannot create {}: {e}", ctx.setups_dir.display()))?;
            let path = ctx.setups_dir.join(format!("{name}.json"));
            let text = serde_json::to_string_pretty(&doc).unwrap() + "\n";
            crate::store::write(&path, &text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            ctx.toasts.push(format!("setup saved: {name}"));
            Ok(json!({"path": path.display().to_string(), "setup": doc}))
        }

        "load_setup" => {
            let name = str_arg(req, "name")?;
            let (text, source) = setup_text(ctx.setups_dir, name)?;
            let (p, doc) = setup_from_json(name, &text)?;
            let n = doc.get("values").and_then(Value::as_object).map_or(0, |m| m.len());
            let kept = apply(ctx, p)?;
            ctx.toasts.push(format!("setup loaded: {name} ({n} changes{})", if source == "built-in" { ", built-in" } else { "" }));
            Ok(json!({"name": name, "source": source, "setup": doc, "car_kept_motion": kept}))
        }

        "list_setups" => {
            let names = setup_names(ctx.setups_dir);
            let builtin: Vec<&String> = names.iter().filter(|n| is_builtin_only(ctx.setups_dir, n)).collect();
            Ok(json!({"dir": ctx.setups_dir.display().to_string(), "setups": names, "builtin": builtin}))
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
            "unknown cmd '{other}'; commands: status, drive_summary, trace, list_tunables, set, reset_setup, set_engine, save_setup, load_setup, list_setups, reset_car, reset_to_start"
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
    setups_dir: PathBuf,
}

/// State shown on the HUD.
#[derive(Resource, Default)]
pub struct ControlUi {
    /// (message, expiry time [s, app clock]).
    pub toasts: Vec<(String, f64)>,
    pub clients: usize,
}

struct ClientGuard(Arc<AtomicUsize>);
impl Drop for ClientGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Bind 127.0.0.1:`port` and start the accept thread. None if the port is taken.
pub fn start_server(port: u16) -> Option<ControlServer> {
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            warn!("control channel disabled: cannot listen on 127.0.0.1:{port}: {e}");
            return None;
        }
    };
    let (tx, rx) = mpsc::channel::<Request>();
    let clients = Arc::new(AtomicUsize::new(0));
    let cl = clients.clone();
    std::thread::Builder::new()
        .name("control-accept".into())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let tx = tx.clone();
                let cl = cl.clone();
                let _ = std::thread::Builder::new()
                    .name("control-conn".into())
                    .spawn(move || serve_client(stream, tx, cl));
            }
        })
        .ok()?;
    info!("control channel listening on 127.0.0.1:{port}");
    Some(ControlServer {
        rx: Mutex::new(rx),
        clients,
        setups_dir: default_setups_dir(),
    })
}

fn serve_client(stream: TcpStream, tx: Sender<Request>, clients: Arc<AtomicUsize>) {
    clients.fetch_add(1, Ordering::SeqCst);
    let _guard = ClientGuard(clients);
    let _ = stream.set_nodelay(true);
    let Ok(mut out) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = String::new();
        match reader.by_ref().take(MAX_LINE).read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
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
/// setup exists (the setup is never switched automatically).
pub fn setup_hint_system(
    sim: Res<SimRes>,
    mut ui: ResMut<ControlUi>,
    time: Res<Time>,
    mut seen: Local<Option<u32>>,
) {
    let gen = sim.0.scene_gen;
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
pub fn install(app: &mut App, port: u16) {
    app.world_mut().resource_mut::<SimRes>().0.log = Some(Box::default());
    if let Some(server) = start_server(port) {
        app.insert_resource(server);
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
        if s.set_scene(crate::scene::SceneId::TusaCefalu).is_ok()
            || s.set_scene(crate::scene::SceneId::Ss113).is_ok()
        {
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
}
