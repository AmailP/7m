//! Force feedback: the car's steering-column torque, felt through the wheel.
//!
//! The path is sim -> feel -> writer -> device:
//! - `feel`: the torque (and the speed, the steering, the rear slide) to a force for the
//!   wheel's motor, with the clipping meter. Pure code, the same on every system.
//! - `writer`: a thread that sends the latest force 500 times a second with a slew limit,
//!   a ramp and a watchdog, and adds the slide rumble; its step is `WriterCore`.
//! - `helper`: a second process that leaves the wheel clean when the game cannot.
//! - `device`: what a wheel offers the writer (`FfbDevice`); `classic_hid` is the raw-HID
//!   backend for the G29 family, `fake` records what it is sent.
//! - `trace`: the feel stage's input recorded while driving (`--ffb-record`) and replayed
//!   through the feel stage and the writer core (`--ffb-trace`).
//!
//! This file holds the frame side: the Bevy resource, plugin and systems, and the
//! command-line replay.

mod classic_hid;
mod device;
mod fake;
mod feel;
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
mod helper;
mod trace;
mod writer;

use crate::controls::{CarFeel, DeviceKind, Seat};
use bevy::platform::time::Instant;
pub use classic_hid::{cli_test, G29_PEAK_NM};
pub use feel::{
    rear_slip, FfbInput, FfbSettings, CENTRING_MAX, CLIP_WINDOW_S, DAMPING_MAX, HARD_CAP,
    LIMIT_MAX, LIMIT_MIN, MIN_FORCE_MAX, REAR_SLIDE_DEG, RUMBLE_MAX, SOFT_KNEE, STRENGTH_MAX,
};
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub use helper::OPTION as HELPER_OPTION;
pub use writer::{test_words, Ffb, Status, SLEW, TEST_TOTAL_S};

/// Clipping share above which the meter and the telemetry mark turn to the warning
/// colour (a short limited moment in a corner is normal; a steady share is not). Chosen,
/// no derived basis.
pub const CLIP_WARN: f32 = 0.05;

/// Frame side: the writer handle and the calibration state.
#[derive(bevy::prelude::Resource, Default)]
pub struct FfbRes {
    pub ffb: Option<Ffb>,
    /// Direction test played; waiting for the owner's answer.
    pub awaiting_confirm: bool,
    /// When the direction test was last started.
    test_started: Option<Instant>,
    pub status: Status,
    /// Force (right +) we asked for this frame, before the output stage.
    pub target: f32,
    /// What the car asks of the motor this frame, before the soft limit [motor fraction].
    pub demand: f32,
    /// Share of the last `CLIP_WINDOW_S` spent limited (the soft limit shaping the force).
    pub clip_share: f32,
    /// Force feedback on for the open wheel: the telemetry panel shows the clipping.
    pub clip_shown: bool,
    /// `--demo-wheel` without a device: show the UI with a fake status.
    pub demo: bool,
    clip: feel::ClipMeter,
    recorder: Option<Recorder>,
    /// The sim's tick count at the last frame.
    last_ticks: Option<u64>,
    last_resets: u32,
    hold_until: f64,
}

impl FfbRes {
    pub fn play_test(&mut self) {
        if let Some(f) = &self.ffb {
            let now = Instant::now();
            f.send(|c| c.test = Some(now));
            self.test_started = Some(now);
            self.awaiting_confirm = true;
        }
    }

    /// The direction test is still playing: its answer is not asked for yet, since
    /// "reversed" flips the direction at once and would turn the pull still to come.
    pub fn test_running(&self) -> bool {
        self.test_started
            .is_some_and(|t| t.elapsed().as_secs_f32() < TEST_TOTAL_S)
    }
}

/// `--ffb-record`: one trace row per frame, buffered.
struct Recorder {
    out: std::io::BufWriter<std::fs::File>,
    path: std::path::PathBuf,
    rows: u64,
}

impl Recorder {
    fn create(path: &std::path::Path) -> Result<Recorder, String> {
        use std::io::Write;
        let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let mut out = std::io::BufWriter::new(f);
        out.write_all(trace::file_header().as_bytes())
            .map_err(|e| e.to_string())?;
        Ok(Recorder {
            out,
            path: path.to_path_buf(),
            rows: 0,
        })
    }

    fn row(&mut self, r: &trace::Row) -> Result<(), String> {
        use std::io::Write;
        writeln!(self.out, "{}", r.line()).map_err(|e| e.to_string())?;
        self.rows += 1;
        // About every 5 s at 60 frames a second: a killed run keeps most of its trace.
        if self.rows % 300 == 0 {
            self.out.flush().map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn finish(&mut self) {
        use std::io::Write;
        match self.out.flush() {
            Ok(()) => bevy::log::info!(
                "ffb trace: {} rows written to {}",
                self.rows,
                self.path.display()
            ),
            Err(e) => bevy::log::warn!("ffb trace: {}: {e}", self.path.display()),
        }
    }
}

impl Drop for Recorder {
    /// At quit (the resource is dropped with the app) or when recording stops.
    fn drop(&mut self) {
        self.finish();
    }
}

pub struct FfbPlugin {
    /// Start the writer thread (off for pictures, the bench and `--no-ffb`, and where the
    /// run reads no controller, `devices`).
    pub enabled: bool,
    pub demo: bool,
    /// `--ffb-record FILE`.
    pub record: Option<std::path::PathBuf>,
}

impl bevy::prelude::Plugin for FfbPlugin {
    fn build(&self, app: &mut bevy::prelude::App) {
        use bevy::prelude::*;
        let mut res = FfbRes {
            ffb: if self.enabled {
                Some(Ffb::start())
            } else {
                None
            },
            ..Default::default()
        };
        if self.demo && !self.enabled {
            res.demo = true;
            res.status.device = Some(("demo".into(), "Demo FFB wheel (no device)".into()));
            res.status.peak_nm = G29_PEAK_NM;
            res.status.force = -0.35;
            // Made up, so the clipping meter and mark can be seen in a picture.
            res.demand = -0.72;
            res.clip_share = 0.12;
            res.clip_shown = true;
        }
        if let Some(p) = &self.record {
            match Recorder::create(p) {
                Ok(r) => {
                    info!("ffb trace: recording to {}", p.display());
                    res.recorder = Some(r);
                }
                Err(e) => warn!("ffb trace: cannot write {}: {e}", p.display()),
            }
        }
        app.insert_resource(res)
            .add_systems(Update, ffb_system.in_set(crate::Stage::Hud))
            .add_systems(Last, ffb_on_exit);
    }
}

/// What the car does to its driver's hands now; `half_lock`: the rotation of the player's
/// wheel from the centre to the car's full lock [rad], a setting of the wheel.
fn car_feel(car: &crate::sim_car::SimCar, half_lock: f64) -> CarFeel {
    let t = car.car.telemetry();
    let vel = car.car.velocity();
    let (rear_alpha, rear_kappa) = rear_slip(t);
    CarFeel {
        steer_torque_nm: car.steer_torque,
        wheel_rate: car.steer_rate * half_lock,
        steer: car.controls.steer,
        speed: t.speed,
        ground_speed: (vel.x * vel.x + vel.z * vel.z).sqrt(),
        rear_alpha: rear_alpha as f64,
        rear_kappa: rear_kappa as f64,
        resets: car.resets,
    }
}

/// The feel stage's input of a frame.
fn ffb_input(f: &CarFeel) -> FfbInput {
    FfbInput {
        torque_nm: f.steer_torque_nm as f32,
        speed: f.speed as f32,
        steer: f.steer as f32,
        wheel_rate: f.wheel_rate as f32,
    }
}

#[allow(clippy::too_many_arguments)]
fn ffb_system(
    mut res: bevy::prelude::ResMut<FfbRes>,
    mut wheel: bevy::prelude::ResMut<crate::wheel::WheelState>,
    sim: bevy::prelude::Res<crate::SimRes>,
    seat: bevy::prelude::Res<Seat>,
    flags: bevy::prelude::Res<crate::UiFlags>,
    windows: bevy::prelude::Query<&bevy::window::Window>,
    time: bevy::prelude::Res<bevy::prelude::Time>,
) {
    let res = &mut *res;
    let now = time.elapsed_secs_f64();
    let sim = &sim.0;
    // The simulated time this frame advanced: the frame time in normal play, less when a
    // slow machine makes the physics fall behind (the trace and the clipping meter follow
    // the drive, not the machine).
    let dt = res.last_ticks.map_or(0.0, |t| {
        (sim.ticks.saturating_sub(t) as f64 * crate::sim::DT) as f32
    });
    res.last_ticks = Some(sim.ticks);
    let running = !flags.paused && !flags.frozen;
    // (The default lock when no wheel is bound: the settings always have one.)
    let half_lock = (wheel.settings.lock_deg as f64 / 2.0).to_radians();
    let hands = car_feel(&sim.cars[0], half_lock);
    let input = ffb_input(&hands);
    let speed_h = hands.ground_speed as f32;
    let (rear_alpha, rear_kappa) = (hands.rear_alpha as f32, hands.rear_kappa as f32);
    // The trace is taken before anything below can return: it works without a wheel.
    if running {
        if let Some(r) = res.recorder.as_mut() {
            let row = trace::Row {
                dt,
                torque_nm: input.torque_nm,
                speed: input.speed,
                steer: input.steer,
                wheel_rate: input.wheel_rate,
                rear_alpha,
                rear_kappa,
                speed_h,
            };
            if let Err(e) = r.row(&row) {
                bevy::log::warn!("ffb trace: {}: {e}; recording stopped", r.path.display());
                res.recorder = None;
            }
        }
    }
    let Some(ffb) = res.ffb.as_ref() else {
        if !wheel.ffb_label.is_empty() {
            wheel.ffb_label.clear();
        }
        return;
    };
    let status = ffb.status();
    let arrivals = wheel.arrivals;
    let Some((key, _)) = status.device.clone() else {
        ffb.send(|c| {
            c.active = false;
            c.ready = false;
            c.arrivals = arrivals;
        });
        res.status = status;
        res.clip_shown = false;
        if !wheel.ffb_label.is_empty() {
            wheel.ffb_label.clear();
        }
        return;
    };
    let set = *wheel.force_of(&key);
    // Steering inverted in the binding: the car's right is the wheel's left.
    let flip = wheel
        .bound(crate::controls::wheel_functions::Func::Steer)
        .is_some_and(|(_, b)| b.invert);
    if hands.resets != res.last_resets {
        res.last_resets = hands.resets;
        res.hold_until = now + 0.5;
    }
    let focused = windows.iter().any(|w| w.focused);
    let f = feel::feel(&input, &set, status.peak_nm);
    let mut target = f.target;
    let (rumble_amp, rumble_hz) = feel::slide_rumble(
        rear_alpha,
        rear_kappa,
        speed_h,
        if set.rumble_on { set.slide_rumble } else { 0.0 },
    );
    if flip {
        target = -target;
    }
    if running {
        res.clip_share = res.clip.feed(dt, f.limited());
    }
    res.demand = f.demand;
    // (A wheel that does not steer gets nothing and keeps its own centring spring.)
    let steers = wheel.steers_with(&key);
    let on = set.enabled && steers;
    res.clip_shown = on;
    let active = on
        && focused
        && !flags.paused
        && !flags.frozen
        && !flags.help
        && !flags.autodrive
        && seat.frame().from.steer == Some(DeviceKind::Wheel)
        && wheel.steering_is_known()
        && wheel.capture.is_none()
        && now >= res.hold_until;
    let range = wheel.settings.range_deg.round().clamp(40.0, 900.0) as u16;
    let open_s = status.opened.map_or(0.0, |t| t.elapsed().as_secs_f64());
    let ready = wheel.may_be_set_up(&key, status.from_the_start, open_s);
    ffb.send(|c| {
        c.ready = ready;
        c.arrivals = arrivals;
        c.target = target;
        c.rumble_amp = rumble_amp;
        c.rumble_hz = rumble_hz;
        c.active = active;
        c.enabled = on;
        c.invert = set.invert;
        c.range_deg = range;
    });
    res.target = target;
    res.status = status;
    let label = match (steers, set.enabled) {
        (false, _) => "",
        (true, true) => " FFB on",
        (true, false) => " FFB off",
    };
    if wheel.ffb_label != label {
        wheel.ffb_label = label.into();
    }
}

fn ffb_on_exit(
    mut exit: bevy::prelude::MessageReader<bevy::app::AppExit>,
    mut res: bevy::prelude::ResMut<FfbRes>,
) {
    if exit.read().next().is_some() {
        if let Some(mut f) = res.ffb.take() {
            f.shutdown();
        }
        // (Dropping the recorder flushes it.)
        res.recorder = None;
    }
}

/// Whether the USB id `key` ("046d:c24f") is a wheel's that is given force here.
pub fn knows(key: &str) -> bool {
    #[cfg(any(target_arch = "wasm32", target_os = "ios"))]
    return { let _ = key; false };
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    {
        let id = |s: &str| u16::from_str_radix(s, 16).ok();
        let ids = key.split_once(':').and_then(|(v, p)| Some((id(v)?, id(p)?)));
        ids.is_some_and(|(v, p)| classic_hid::supported(v, p).is_some())
    }
}

/// The program as the wheel's helper (`helper::OPTION`), started by the game alone.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub fn wheel_helper() {
    helper::run(std::io::stdin(), open_once, |line| eprintln!("{line}"));
}

/// The wheel that is plugged in now.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
fn open_once() -> Result<classic_hid::ClassicHid, String> {
    use classic_hid::FindError::{NoHid, NotFound};
    classic_hid::Finder::default().open().map_err(|(NoHid(e) | NotFound(e))| e)
}

/// `--ffb-helper-test`: holds the wheel open, sends it nothing, and stops answering the
/// helper, which then opens the same wheel and leaves it clean. Returns whether the wheel was opened here;
/// what the helper could do, it says itself.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub fn helper_test() -> bool {
    use std::time::Duration;
    let started = open_once().and_then(|dev| {
        let h = helper::command().and_then(helper::Helper::start);
        h.map(|h| (dev, h)).map_err(|e| format!("no helper process: {e}"))
    });
    let (dev, helper) = match started {
        Ok(x) => x,
        Err(e) => {
            println!("ffb-helper-test: {e}");
            return false;
        }
    };
    println!("ffb-helper-test: {} is open here; now the helper opens it too", device::FfbDevice::caps(&dev).description);
    helper.alive(true);
    std::thread::sleep(Duration::from_secs(5));
    helper.done(true);
    drop(dev);
    println!("ffb-helper-test: done");
    true
}

#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
pub fn helper_test() -> bool {
    false
}

/// `--ffb-trace FILE`: replay a recorded trace through the feel stage and the writer, into
/// the fake device (or, `real`, the wheel), printing a line per row and a summary.
/// `strength` overrides the strength. Returns success.
pub fn trace_cli(path: &str, strength: Option<f32>, real: bool) -> bool {
    let rows = match std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|t| trace::parse(&t))
    {
        Ok(r) => r,
        Err(e) => {
            println!("ffb-trace: {path}: {e}");
            return false;
        }
    };
    if real {
        return real_replay(path, &rows, strength);
    }
    let mut settings = FfbSettings::default();
    if let Some(s) = strength {
        settings.strength = s.clamp(0.0, STRENGTH_MAX);
    }
    let cfg = trace::Cfg {
        settings,
        peak_nm: G29_PEAK_NM,
        range_deg: 900,
        flip: false,
    };
    println!(
        "ffb-trace: {path}: {} rows into the fake wheel ({} Nm), general default settings, strength {}",
        rows.len(),
        cfg.peak_nm,
        cfg.settings.strength
    );
    let mut dev = fake::Fake::new(cfg.peak_nm);
    report(trace::replay(
        &rows,
        &cfg,
        &mut dev,
        &mut || true,
        &mut |o| println!("{}", trace::row_text(o)),
    ))
}

fn report(r: Result<trace::Summary, String>) -> bool {
    match r {
        Ok(s) => {
            println!("{}", trace::summary_text(&s));
            true
        }
        Err(e) => {
            println!("ffb-trace: {e}");
            false
        }
    }
}

/// `--ffb-trace FILE --ffb-real`: the same replay into the wheel, pacing each 2 ms step
/// with a sleep, with its saved settings (its defaults if none are saved); not if the player
/// has switched its force feedback off. Ctrl-C, an error or a panic all end in the stop path.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
fn real_replay(path: &str, rows: &[trace::Row], strength: Option<f32>) -> bool {
    use device::FfbDevice;
    use std::sync::atomic::{AtomicBool, Ordering};
    let mut dev = match classic_hid::Finder::default().open() {
        Ok(d) => d,
        Err(classic_hid::FindError::NoHid(e)) => {
            println!("ffb-trace: HID unavailable: {e}");
            return false;
        }
        Err(classic_hid::FindError::NotFound(e)) => {
            println!("ffb-trace: {e}");
            return false;
        }
    };
    let caps = dev.caps();
    let file = crate::paths::controls_file();
    let mut wheel = crate::wheel::WheelState::load(file.clone());
    let mut settings = *wheel.force_of(&caps.key);
    if !settings.enabled {
        println!(
            "ffb-trace: force feedback for {} is switched off in {}: switch it on in the game, \
             Controller tab, Force feedback. Nothing was sent.",
            caps.description,
            file.display()
        );
        return false;
    }
    let flip = match steer_flip(&wheel, &caps.description) {
        Ok(Some(f)) => f,
        Ok(None) => {
            println!(
                "ffb-trace: no saved steering binding is named like this wheel: the forces \
                 are not mirrored. If its steering is bound inverted in the game, they come \
                 out left for right."
            );
            false
        }
        Err(e) => {
            println!("ffb-trace: {e}. Nothing was sent.");
            return false;
        }
    };
    if let Some(s) = strength {
        settings.strength = s.clamp(0.0, STRENGTH_MAX);
    }
    let cfg = trace::Cfg {
        settings,
        peak_nm: caps.peak_nm,
        range_deg: wheel.settings.range_deg.round().clamp(40.0, 900.0) as u16,
        flip,
    };
    // Ctrl-C asks the loop to stop; the force is then stopped below, not left on.
    static STOP: AtomicBool = AtomicBool::new(false);
    if let Err(e) = ctrlc::set_handler(|| STOP.store(true, Ordering::SeqCst)) {
        println!("ffb-trace: cannot catch Ctrl-C ({e}); nothing was sent");
        return false;
    }
    println!(
        "ffb-trace: {path}: {} rows into {} ({} Nm), 2 ms sleeps a step, saved settings, \
         strength {}{}; Ctrl-C stops",
        rows.len(),
        caps.description,
        cfg.peak_nm,
        cfg.settings.strength,
        if flip { ", steering inverted" } else { "" }
    );
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        trace::replay(
            rows,
            &cfg,
            &mut dev,
            &mut || {
                std::thread::sleep(std::time::Duration::from_millis(2));
                !STOP.load(Ordering::SeqCst)
            },
            &mut |o| println!("{}", trace::row_text(o)),
        )
    }));
    // At the end, on Ctrl-C, on an error and after a panic alike: no force, and the
    // wheel's own spring back.
    _ = writer::leave(&mut dev);
    match r {
        Ok(r) => report(r),
        Err(_) => {
            println!("ffb-trace: the replay failed; a stop was sent to the wheel");
            false
        }
    }
}

/// Whether the wheel's steering binding is inverted. The game reads it from the
/// connected device (`flip` in `ffb_system`); here no controller layer runs, and bindings
/// are saved by the controller's name, not its HID id. So: the saved profiles named like
/// this wheel (the name within the wheel's description, or the wheel's product name
/// within the profile's name, letter case ignored), which must agree. `None` when no
/// saved profile is named like the wheel: the caller says so and mirrors nothing.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
fn steer_flip(wheel: &crate::wheel::WheelState, description: &str) -> Result<Option<bool>, String> {
    let desc = description.to_lowercase();
    // The description ends ", <product name>)" (`classic_hid::open_wheel`).
    let product = desc
        .rsplit_once(", ")
        .map(|(_, p)| p.trim_end_matches(')').trim().to_string())
        .filter(|p| !p.is_empty() && p != "?");
    let named: Vec<bool> = wheel
        .profiles
        .iter()
        .filter_map(|(name, p)| p.get(crate::controls::wheel_functions::Func::Steer).map(|b| (name, b.invert)))
        .filter(|(n, _)| {
            let n = n.to_lowercase();
            !n.is_empty() && (desc.contains(&n) || product.as_ref().is_some_and(|p| n.contains(p)))
        })
        .map(|(_, i)| i)
        .collect();
    match named.first() {
        None => Ok(None),
        Some(&f) if named.iter().all(|&x| x == f) => Ok(Some(f)),
        Some(_) => {
            Err("the saved steering bindings named like this wheel disagree on invert".into())
        }
    }
}

#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
fn real_replay(_path: &str, _rows: &[trace::Row], _strength: Option<f32>) -> bool {
    println!("ffb-trace: no wheel access in this build");
    false
}

#[cfg(all(test, unix))]
mod leaving_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// A drive recorded from the game (see the file's own first lines for how).
    const LOT: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/ffb-trace-lot.csv"
    ));

    fn replay_lot() -> (trace::Summary, Vec<f32>) {
        let rows = trace::parse(LOT).expect("the committed trace parses");
        let cfg = trace::Cfg {
            settings: FfbSettings::default(),
            peak_nm: G29_PEAK_NM,
            range_deg: 900,
            flip: false,
        };
        let mut dev = fake::Fake::new(G29_PEAK_NM);
        let log = dev.log.clone();
        let s = trace::replay(&rows, &cfg, &mut dev, &mut || true, &mut |_| {}).unwrap();
        let forces = log.lock().unwrap().forces();
        (s, forces)
    }

    /// The feel stage's input is the car's own figures, the wheel's speed by its lock
    /// setting; the rumble takes the speed over the ground, not the forward speed.
    #[test]
    fn the_feel_is_the_cars_own_figures() {
        let mut sim = crate::sim::Sim::new();
        let car = &mut sim.cars[0];
        car.steer_torque = 3.1;
        car.steer_rate = -0.7;
        car.controls.steer = 0.25;
        let half_lock = 306f64.to_radians();
        let f = car_feel(car, half_lock);
        let i = ffb_input(&f);
        assert_eq!(i.torque_nm, 3.1f32);
        assert_eq!(i.steer, 0.25);
        assert_eq!(i.wheel_rate, (-0.7 * half_lock) as f32);
        assert_eq!(i.speed, car.car.telemetry().speed as f32);
        let v = car.car.velocity();
        assert_eq!(f.ground_speed, (v.x * v.x + v.z * v.z).sqrt());
        assert_eq!(
            (f.rear_alpha as f32, f.rear_kappa as f32),
            rear_slip(car.car.telemetry())
        );
        assert_eq!(f.resets, car.resets);
    }

    #[test]
    fn the_committed_trace_gives_the_same_forces() {
        // Pinned: a change of the feel stage or the writer that moves any force by any bit
        // changes the hash. Re-pin only for a change meant to change the feel, and say so.
        const COMMANDS: u64 = 11282;
        const HASH: u64 = 0xa587_f3b2_d598_5219;
        let (s, forces) = replay_lot();
        assert_eq!(forces.len() as u64, s.commands);
        assert!(
            s.commands == COMMANDS && s.hash == HASH,
            "commands {} hash {:016x} (pinned {COMMANDS} {HASH:016x}); {}",
            s.commands,
            s.hash,
            trace::summary_text(&s)
        );
        // A second replay, the identical sequence.
        let (s2, forces2) = replay_lot();
        assert_eq!(s, s2);
        assert_eq!(
            forces.iter().map(|f| f.to_bits()).collect::<Vec<_>>(),
            forces2.iter().map(|f| f.to_bits()).collect::<Vec<_>>()
        );
        // A real drive: it corners, and the forces stay under the cap.
        assert!(s.duration_s > 10.0 && s.max_force > 0.05 && s.max_force <= HARD_CAP);
    }

    #[test]
    fn default_settings_feel_as_the_old_defaults_did() {
        // Row by row through the committed drive: the defaults (strength 0.082, force limit
        // 0.5, damping 0.015, centring 0.06) give the force the old defaults (strength 0.5,
        // gain 0.15, damping 0.03) gave, so the default feel did not change.
        let rows = trace::parse(LOT).unwrap();
        let d = FfbSettings::default();
        let mut above_knee = 0;
        for (n, r) in rows.iter().enumerate() {
            let i = r.input();
            let f = feel::feel(&i, &d, G29_PEAK_NM);
            let was = feel::old_target(&i, 0.5, 0.15, 0.03);
            assert!(
                (f.target - was).abs() < 1e-6,
                "row {n}: {} vs {was}",
                f.target
            );
            if f.limited() {
                above_knee += 1;
            }
        }
        assert!(above_knee > 0, "the drive reaches the soft limit somewhere");
    }
}
