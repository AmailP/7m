//! `m7-mcp`: a Model Context Protocol server (stdio, newline-delimited JSON-RPC 2.0) that
//! relays live setup-tuning tools to the running 7m simulator (started with `7m --control`) over its
//! JSON-lines control channel on 127.0.0.1 (port `M7_CONTROL_PORT`, default 47777).
//!
//! Only protocol JSON goes to stdout; diagnostics go to stderr.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

const SUPPORTED_VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const DEFAULT_VERSION: &str = "2025-06-18";
const NOT_RUNNING: &str = "The simulator is not running with its control port open. Start it with: 7m --control (from source: cargo run -p m7-app --release -- --control)";

const GUIDE: &str = "Workflow: the driver drives with a gamepad while you tune. Read drive_summary first \
(and car_status / telemetry_trace if needed), decide, then change one or two things at a time with \
set_tunables and ask the driver to try again. Values use the units in list_tunables (angles in degrees, \
gaps and perches in mm). Tyre, damper, anti-roll bar, differential, brake, aero, steering and gearing \
changes apply instantly; geometry changes (camber, toe, caster, springs, perches, cross weight, frame) \
rebuild the car model and cause a brief hitch, but the car keeps its motion.";

fn log(msg: &str) {
    eprintln!("m7-mcp: {msg}");
}

// ---------------------------------------------------------------------------------------
// Connection to the simulator

struct Sim {
    port: u16,
    conn: Option<(TcpStream, BufReader<TcpStream>)>,
    /// The run of the game, and how many of its notes this client has been told of
    /// (`wait_for_note`).
    notes: (u64, u64),
}

impl Sim {
    fn connect(&mut self) -> std::io::Result<()> {
        let addr = SocketAddr::from(([127, 0, 0, 1], self.port));
        let s = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
        s.set_read_timeout(Some(Duration::from_secs(90)))?;
        s.set_nodelay(true)?;
        let r = BufReader::new(s.try_clone()?);
        self.conn = Some((s, r));
        Ok(())
    }

    fn try_request(&mut self, line: &str) -> std::io::Result<Value> {
        if self.conn.is_none() {
            self.connect()?;
        }
        let (w, r) = self.conn.as_mut().unwrap();
        w.write_all(line.as_bytes())?;
        w.write_all(b"\n")?;
        w.flush()?;
        let mut resp = String::new();
        if r.read_line(&mut resp)? == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "simulator closed the connection"));
        }
        serde_json::from_str(&resp).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    /// Send one request; reconnects once if a reused connection went stale.
    fn request(&mut self, req: &Value) -> Result<Value, String> {
        let line = req.to_string();
        let reused = self.conn.is_some();
        match self.try_request(&line) {
            Ok(v) => Ok(v),
            Err(e) => {
                self.conn = None;
                if reused {
                    log(&format!("connection lost ({e}); reconnecting"));
                    if let Ok(v) = self.try_request(&line) {
                        return Ok(v);
                    }
                    self.conn = None;
                }
                log(&format!("simulator unreachable on 127.0.0.1:{}: {e}", self.port));
                Err(NOT_RUNNING.to_string())
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// Tools

fn tools() -> Value {
    let empty = json!({"type": "object", "properties": {}, "additionalProperties": false});
    json!([
        {
            "name": "car_status",
            "description": format!("Live snapshot of the car: which car (scheggia, camoscio, piera, peperina, paciosa or bus; il Camoscio's 4x4 lever as four_wheel_drive; la Piera's gearbox without synchromesh as shift_assist, and shift_in_progress while it changes gear), engine, gear, speed, rpm, pedal/steer inputs (after input shaping), lateral/longitudinal g, yaw rate, body slip angle, per-wheel load [N] / slip ratio / slip angle [deg] / sliding fraction / camber [deg], frame twist, whether input aids are on, sim time, which tunables differ from default, position (scene, x/y/z [m], on a road scene road / station / offset from the centre line [m]) and the static contact force [N]. {GUIDE}"),
            "inputSchema": empty,
        },
        {
            "name": "drive_summary",
            "description": "START HERE. Compact numeric analysis of the last N seconds of driving (100 Hz log, up to 120 s): distance, speed min/mean/max, time per gear, throttle and steering usage, max lateral/longitudinal g, body slip mean/max, spin events (body slip > 35 deg: when, gear, speed, throttle and lateral g in the 1.5 s before, which rear wheel spun up first), wheelspin and lock-up events, minimum inner-rear load above 0.7 g, understeer/oversteer balance (front minus rear slip angle in steady cornering, positive = understeer), and lift-off events followed by slip growth. Ask the driver what they felt, read this, then change one or two things.",
            "inputSchema": {"type": "object", "properties": {
                "seconds": {"type": "number", "minimum": 1, "maximum": 120, "default": 20, "description": "How far back to analyse [s]."}
            }, "additionalProperties": false},
        },
        {
            "name": "telemetry_trace",
            "description": "Raw telemetry rows for chosen channels from the in-app log (for looking at one event in detail after drive_summary). Rows are arrays in channel order; t_rel is seconds relative to now (negative). Channels: t, speed_kmh, gear, rpm, throttle, brake, steer, handbrake, raw_throttle, raw_steer, lat_g, long_g, yaw_rate_dps, beta_deg (body slip), fz_fl/fr/rl/rr [N], kappa_fl/fr/rl/rr (slip ratio), alpha_fl/fr/rl/rr_deg, sliding_fl/fr/rl/rr (0..1), camber_fl/fr/rl/rr_deg, twist_deg, lsd_torque [Nm], x, z, y [m], road, station [m], offset [m, from the centre line, positive right; null off a road scene], contact_n [N]. Keep seconds x hz small.",
            "inputSchema": {"type": "object", "properties": {
                "seconds": {"type": "number", "minimum": 0.1, "maximum": 20, "default": 5},
                "hz": {"type": "number", "minimum": 1, "maximum": 50, "default": 20},
                "channels": {"type": "array", "items": {"type": "string"}, "description": "Channel names; default t, speed_kmh, gear, throttle, brake, steer, lat_g, long_g, beta_deg."}
            }, "additionalProperties": false},
        },
        {
            "name": "list_tunables",
            "description": "List the setup parameters you can change on the car being driven: name, current value, default, unit, allowed [min, max], and what it does (a car lists only what it has: il Camoscio has no limited-slip settings, caster shims or rear coil springs; la Piera and la Peperina have tyre pressures, tyre.front.pressure and tyre.rear.pressure in bar, their tyre sets changed with set_tyres; la Peperina has rear.beam_bar_mm, the bar welded in its twist beam; la Paciosa has tyre pressures too, its springs as front.coil_spring_rate and rear.coil_spring_rate, the rates at the springs themselves, and no rear camber or toe: a rigid axle; the bus has tyre pressures too, its torsion springs as front.torsion_rate and rear.torsion_rate, the rates at the bars in Nm/rad, and no coil spring rates or perch offsets). After the car's come the driver's figures, the same for every car: how the keys (keyboard.*, as keyboard.steer.reach_halves_at), the gamepad (controller.*), the wheel's handbrake (wheel.*) and the driving aids (aids.*) move the controls; they are the driver's, not the setup's. Filter by substring, e.g. 'tyre.rear', 'lsd', 'front.', 'damping', 'keyboard.', 'controller.'.",
            "inputSchema": {"type": "object", "properties": {
                "filter": {"type": "string", "description": "Substring of the tunable name."}
            }, "additionalProperties": false},
        },
        {
            "name": "set_tunables",
            "description": format!("Change setup values, e.g. {{\"changes\": {{\"lsd.preload\": 60, \"front.arb_rate\": 12000}}}}. All changes are validated (names and [min, max] ranges from list_tunables; out-of-range values are rejected, not clamped) and applied together or not at all. Replies with old -> new per name; the driver sees a toast on screen. Change one or two things at a time so their effect can be felt. The driver's figures (keyboard.*, controller.*, wheel.*, aids.*) are set in the same way and at once, and two that have to stay in order are refused when they do not; the game saves them with the driver's own files, not in the setup. {GUIDE}"),
            "inputSchema": {"type": "object", "properties": {
                "changes": {"type": "object", "additionalProperties": {"type": "number"}, "description": "Map of tunable name to new value (interface units)."}
            }, "required": ["changes"], "additionalProperties": false},
        },
        {
            "name": "reset_setup",
            "description": "Return every tunable of the car to its default setup (the driver's figures, keyboard.*, controller.*, wheel.* and aids.*, stay as they are: set each to its default). Keeps the current engine unless 'engine' is given (la Scheggia: \"2.0\" or \"1.6\"; il Camoscio: \"0.97\" only; la Piera: \"0.5\" only; la Peperina: \"1.6c\" or \"1.6f\"; la Paciosa: \"2.3v6\" only; the bus: \"1.5\" only).",
            "inputSchema": {"type": "object", "properties": {
                "engine": {"type": "string", "enum": ["2.0", "1.6", "0.97", "0.5", "1.6c", "1.6f", "2.3v6", "1.5"]}
            }, "additionalProperties": false},
        },
        {
            "name": "set_engine",
            "description": "Swap la Scheggia's engine while driving: \"2.0\" (2.0 l four-cylinder, 180 bhp, default) or \"1.6\" (1.6 l four-cylinder, 135 bhp). La Peperina: \"1.6c\" (cup engine, sealed intake, 130 bhp, default) or \"1.6f\" (free intake, 168 bhp); its engine and tyres, however changed (here, set_tyres, load_setup, reset_setup, the drawer or the engine key), are kept for the next time it is chosen and saved for the next run, as the drawer saves them. Il Camoscio, la Piera, la Paciosa and the bus have one engine each (refused).",
            "inputSchema": {"type": "object", "properties": {
                "engine": {"type": "string", "enum": ["2.0", "1.6", "1.6c", "1.6f"]}
            }, "required": ["engine"], "additionalProperties": false},
        },
        {
            "name": "set_tyres",
            "description": "Fit a set of tyres to la Piera or la Peperina while driving: la Piera \"radial\" (125 R 12, default) or \"cross-ply\" (125-12; less grip, peaking at a bigger slip angle). The pressures stay as they are; a saved setup keeps the set. La Peperina: \"slick\" (default) or \"road\" (treaded road tyres), each at its usual pressures; kept and saved for the next run, as the drawer does. The other cars have one set (refused).",
            "inputSchema": {"type": "object", "properties": {
                "tyres": {"type": "string", "enum": ["radial", "cross-ply", "slick", "road"]}
            }, "required": ["tyres"], "additionalProperties": false},
        },
        {
            "name": "save_setup",
            "description": "Save the current setup (the car's values that differ from default, plus the engine; not the driver's figures) as <name>.json in the simulator's setups folder for the car being driven (il Camoscio's, la Piera's, la Peperina's, la Paciosa's and the bus's in their own subfolders; the reply gives the full path). Name: lowercase letters, digits, '_' and '-'. Overwrites an existing setup of that name.",
            "inputSchema": {"type": "object", "properties": {
                "name": {"type": "string", "pattern": "^[a-z0-9_-]{1,64}$"}
            }, "required": ["name"], "additionalProperties": false},
        },
        {
            "name": "load_setup",
            "description": "Load a saved or built-in setup of the car being driven (a setup saved for another car is refused): starts from that car's default setup, then applies the saved engine and values. Built-ins (la Scheggia's; the other cars have none): 'road' (for the real-road scenes: rough asphalt, crests, verges, up to ~165 km/h, keyboard friendly) and 'drift' (the default with a longer steering rack for more lock and more caster, for starting and holding a slide on the pad); a saved setup of the same name wins.",
            "inputSchema": {"type": "object", "properties": {
                "name": {"type": "string", "pattern": "^[a-z0-9_-]{1,64}$"}
            }, "required": ["name"], "additionalProperties": false},
        },
        {
            "name": "list_setups",
            "description": "Names of the saved and built-in setups ('builtin' lists those with no saved file of that name) and the folder saved setups are stored in.",
            "inputSchema": empty,
        },
        {
            "name": "reset_car",
            "description": "Put the car back on its wheels where it is, stopped (same as the R key). With to_start=true, back to the start position and reset the cones (Cmd-R on macOS, Ctrl-R elsewhere).",
            "inputSchema": {"type": "object", "properties": {
                "to_start": {"type": "boolean", "default": false}
            }, "additionalProperties": false},
        },
        {
            "name": "show_toast",
            "description": "Put one short line on the driver's screen for a few seconds, as the game's own messages appear (HUD toast), e.g. 'now try the bank at km 25.9'. Lines pile up under each other (six at most) and go one by one when their time is out. Text longer than 120 characters is cut.",
            "inputSchema": {"type": "object", "properties": {
                "text": {"type": "string", "minLength": 1, "maxLength": 400},
                "seconds": {"type": "number", "minimum": 1, "maximum": 30, "default": 4}
            }, "required": ["text"], "additionalProperties": false},
        },
        {
            "name": "wait_for_note",
            "description": "Wait for the driver's next note (a screenshot with notes, I or F12, or a note dropped on the course map). Answers at once with the notes taken since the last call (the last 20 at most), else as soon as one is written, else after `seconds` with none: call again to go on waiting. Each has folder and files (.txt, .png, -pins.png with numbered pins, .csv with the last minute driven, for 7m --replay), one line per note with its pixel, ground point and text (a course map note has its .txt, its one picture and lines with its place on the course, street, latitude and longitude, and comes again when its words change), the car's state (as car_status) when it was taken, and the problems of writing its set, those of earlier notes of the visit too. The other tools wait while this one does.",
            "inputSchema": {"type": "object", "properties": {
                "seconds": {"type": "number", "minimum": 0, "maximum": 50, "default": 25}
            }, "additionalProperties": false},
        },
        {
            "name": "show_try_card",
            "description": "Show the \"Try this\" card over the game (the card `7m --try-card` shows at the start): a subtitle and up to 8 short lines saying what to look at and which keys. It stays until the driver clicks it or presses Enter or Esc.",
            "inputSchema": {"type": "object", "properties": {
                "subtitle": {"type": "string", "maxLength": 120},
                "lines": {"type": "array", "items": {"type": "string", "maxLength": 120}, "maxItems": 8}
            }, "additionalProperties": false},
        },
    ])
}

/// Build the control-channel request for a tool call.
fn command_for(tool: &str, args: &Value) -> Option<Value> {
    let a = |k: &str| args.get(k).cloned();
    let mut req = match tool {
        "car_status" => json!({"cmd": "status"}),
        "drive_summary" => json!({"cmd": "drive_summary"}),
        "telemetry_trace" => json!({"cmd": "trace"}),
        "list_tunables" => json!({"cmd": "list_tunables"}),
        "set_tunables" => json!({"cmd": "set"}),
        "reset_setup" => json!({"cmd": "reset_setup"}),
        "set_engine" => json!({"cmd": "set_engine"}),
        "set_tyres" => json!({"cmd": "set_tyres"}),
        "save_setup" => json!({"cmd": "save_setup"}),
        "load_setup" => json!({"cmd": "load_setup"}),
        "list_setups" => json!({"cmd": "list_setups"}),
        "reset_car" => {
            let to_start = args.get("to_start").and_then(Value::as_bool).unwrap_or(false);
            return Some(json!({"cmd": if to_start { "reset_to_start" } else { "reset_car" }}));
        }
        "show_toast" => json!({"cmd": "toast"}),
        "show_try_card" => json!({"cmd": "try_card"}),
        "wait_for_note" => json!({"cmd": "notes"}),
        _ => return None,
    };
    for k in ["text", "subtitle", "lines", "seconds", "hz", "channels", "filter", "changes", "engine", "tyres", "name"] {
        if let Some(v) = a(k) {
            req[k] = v;
        }
    }
    Some(req)
}

fn tool_result(text: String, is_error: bool) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": is_error})
}

/// The notes in the game's answer that this client was not told of, `told` following: the run of
/// the game (its process) and how many of its notes. None of them for an answer to be asked again,
/// counted from the first: that of a game started since.
fn is_new(told: &mut (u64, u64), answer: &Value) -> Option<bool> {
    let n = |k: &str| answer.get(k).and_then(Value::as_u64).unwrap_or(0);
    let (run, count) = (n("run"), n("count"));
    if run != told.0 {
        let asked_from = told.1;
        *told = (run, 0);
        if asked_from > 0 {
            return None;
        }
    }
    let new = count > told.1;
    told.1 = count;
    Some(new)
}

/// Asks for the notes since the last ones told until there are some or the time is over.
fn wait_for_note(sim: &mut Sim, args: &Value) -> Result<Value, String> {
    let seconds = args.get("seconds").and_then(Value::as_f64).unwrap_or(25.0).clamp(0.0, 50.0);
    let until = std::time::Instant::now() + Duration::from_secs_f64(seconds);
    loop {
        let answer = sim.request(&json!({"cmd": "notes", "since": sim.notes.1}))?;
        if answer.get("ok").and_then(Value::as_bool) != Some(true) {
            return Ok(answer);
        }
        match is_new(&mut sim.notes, &answer) {
            None => continue,
            Some(new) if new || std::time::Instant::now() >= until => return Ok(answer),
            Some(_) => std::thread::sleep(Duration::from_millis(500)),
        }
    }
}

fn call_tool(sim: &mut Sim, params: &Value) -> Result<Value, (i64, String)> {
    let name = params.get("name").and_then(Value::as_str).ok_or((-32602, "tools/call needs a tool name".to_string()))?;
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    let req = command_for(name, &args).ok_or((-32602, format!("unknown tool: {name}")))?;
    let answer = if name == "wait_for_note" { wait_for_note(sim, &args) } else { sim.request(&req) };
    Ok(match answer {
        Err(msg) => tool_result(msg, true),
        Ok(mut resp) => {
            let ok = resp.get("ok").and_then(Value::as_bool).unwrap_or(false);
            if !ok {
                let e = resp.get("error").and_then(Value::as_str).unwrap_or("unknown error").to_string();
                tool_result(e, true)
            } else {
                if let Value::Object(m) = &mut resp {
                    m.remove("ok");
                }
                tool_result(resp.to_string(), false)
            }
        }
    })
}

// ---------------------------------------------------------------------------------------
// JSON-RPC

fn reply(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error(id: &Value, code: i64, msg: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": msg}})
}

fn handle(sim: &mut Sim, msg: &Value) -> Option<Value> {
    let method = msg.get("method").and_then(Value::as_str);
    let id = msg.get("id").cloned();
    let Some(method) = method else {
        // A response from the client (we send no requests) or garbage.
        return id.map(|id| error(&id, -32600, "invalid request"));
    };
    let Some(id) = id else {
        // Notification (initialized, cancelled, ...): never answered.
        return None;
    };
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    Some(match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or(DEFAULT_VERSION);
            let version = if SUPPORTED_VERSIONS.contains(&asked) { asked } else { DEFAULT_VERSION };
            reply(&id, json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "7m", "version": env!("CARGO_PKG_VERSION")},
                "instructions": format!("Live setup tuning for the 7m simulator while the owner drives. {GUIDE}"),
            }))
        }
        "ping" => reply(&id, json!({})),
        "tools/list" => reply(&id, json!({"tools": tools()})),
        "tools/call" => match call_tool(sim, &params) {
            Ok(r) => reply(&id, r),
            Err((code, m)) => error(&id, code, &m),
        },
        _ => error(&id, -32601, &format!("method not found: {method}")),
    })
}

fn main() {
    let port = std::env::var("M7_CONTROL_PORT").ok().and_then(|v| v.parse().ok()).unwrap_or(47777);
    log(&format!("relaying to 127.0.0.1:{port}"));
    let mut sim = Sim { port, conn: None, notes: (0, 0) };
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let out = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Object(m)) => handle(&mut sim, &Value::Object(m)),
            Ok(_) => Some(error(&Value::Null, -32600, "invalid request (batches are not supported)")),
            Err(e) => Some(error(&Value::Null, -32700, &format!("parse error: {e}"))),
        };
        if let Some(o) = out {
            if writeln!(stdout, "{o}").and_then(|_| stdout.flush()).is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_new_once() {
        let mut told = (0, 0);
        let n = |run: u64, count: u64| json!({"ok": true, "run": run, "count": count});
        assert_eq!(is_new(&mut told, &n(7, 0)), Some(false));
        assert_eq!(is_new(&mut told, &n(7, 1)), Some(true));
        assert_eq!(is_new(&mut told, &n(7, 1)), Some(false));
        assert_eq!(is_new(&mut told, &n(7, 3)), Some(true));
        // The game started again, with a note already: asked again from its first.
        assert_eq!(is_new(&mut told, &n(8, 1)), None);
        assert_eq!(is_new(&mut told, &n(8, 1)), Some(true));
    }
}
