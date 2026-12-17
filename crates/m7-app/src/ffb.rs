//! Force feedback for Logitech wheels that speak the classic Logitech FFB protocol (G29 and
//! its predecessors), written as raw HID output reports with hidapi.
//!
//! Protocol (from the Linux driver `drivers/hid/hid-lg4ff.c`): every command is a 7-byte
//! output report without a report id (hidapi needs a leading 0x00, which it strips).
//! - constant force, slot 1:      `11 08 xx 80 00 00 00`, xx = 0x80 + level (0x80 = none)
//! - stop slot 1:                 `13 00 00 00 00 00 00`
//! - autocentre spring off:       `f5 00 00 00 00 00 00`
//! - autocentre spring on:        `14 00 00 00 00 00 00` (after `fe 0d a a b 00 00` sets it)
//! - rotation range (G25 family): `f8 81 lo hi 00 00 00`, range in degrees, little endian
//! The kernel sends `xx` unchanged from the Linux level, and does not say which way it
//! turns the wheel; see `encode_force` for the default and the Test / invert calibration.
//!
//! The HID writes run on their own thread fed with the latest target (never blocking a
//! frame); a watchdog zeroes the force when the frames stop arriving.

use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use bevy::platform::time::Instant;
#[cfg_attr(any(target_arch = "wasm32", target_os = "ios"), allow(unused_imports))]
use std::time::Duration;

pub const LOGITECH: u16 = 0x046d;

/// Range command style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeCmd {
    /// `f8 81 lo hi` (G25, DFGT, G27, G29).
    G25,
    /// Driving Force Pro uses a different two-step command; not sent.
    None,
}

/// Wheels driven by hid-lg4ff with the classic protocol, in native mode. Not included:
/// G920 (c262) and G923 (c266 / c267 / c26e) speak HID++ (hid-logitech-hidpp), not this;
/// a G29 in PS3 compatibility mode enumerates as another id and needs the mode switch.
pub const SUPPORTED: &[(u16, &str, RangeCmd)] = &[
    (0xc24f, "G29", RangeCmd::G25),
    (0xc29b, "G27", RangeCmd::G25),
    (0xc299, "G25", RangeCmd::G25),
    (0xc29a, "Driving Force GT", RangeCmd::G25),
    (0xc298, "Driving Force Pro", RangeCmd::None),
];

pub fn supported(vid: u16, pid: u16) -> Option<(&'static str, RangeCmd)> {
    if vid != LOGITECH {
        return None;
    }
    SUPPORTED.iter().find(|s| s.0 == pid).map(|s| (s.1, s.2))
}

/// Settings key for a device ("046d:c24f").
pub fn device_key(vid: u16, pid: u16) -> String {
    format!("{vid:04x}:{pid:04x}")
}

/// Largest force we ever command (fraction of the motor's full force).
pub const HARD_CAP: f32 = 0.85;
/// Peak motor torque of a G29 [Nm] (sets the torque scale).
pub const MOTOR_NM: f32 = 2.1;
/// Strength ramp-in after enabling / un-pausing [s].
pub const RAMP_S: f32 = 1.0;
/// Fastest change of the output force [full scale / s].
pub const SLEW: f32 = 12.0;
/// Frames older than this zero the force [s].
pub const WATCHDOG_S: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FfbSettings {
    /// On (only after the direction test has been confirmed).
    pub enabled: bool,
    /// Direction confirmed with the Test pulses.
    pub confirmed: bool,
    /// Overall strength 0..1.
    pub strength: f32,
    /// Torque gain: motor fraction = torque [Nm] * gain / 2.1 Nm before the soft clip.
    pub gain: f32,
    /// Damping [full scale per rad/s of wheel speed].
    pub damping: f32,
    /// Smallest non-zero force (motor deadband compensation), 0..0.3.
    pub min_force: f32,
    /// Flip the force direction (set by the Test calibration).
    pub invert: bool,
    /// Slide rumble: peak amplitude of the vibration added while the rear axle slides,
    /// fraction of full motor force, 0..`RUMBLE_MAX` (0 = off).
    pub slide_rumble: f32,
}

impl Default for FfbSettings {
    fn default() -> Self {
        FfbSettings {
            enabled: false,
            confirmed: false,
            strength: 0.5,
            gain: 0.15,
            damping: 0.03,
            min_force: 0.0,
            invert: false,
            slide_rumble: 0.12,
        }
    }
}

impl FfbSettings {
    pub fn to_json(&self) -> Value {
        json!({"enabled": self.enabled, "confirmed": self.confirmed, "strength": self.strength, "gain": self.gain,
               "damping": self.damping, "min_force": self.min_force, "invert": self.invert,
               "slide_rumble": self.slide_rumble})
    }

    pub fn from_json(v: &Value) -> FfbSettings {
        let d = FfbSettings::default();
        let f = |k: &str, d: f32| {
            v.get(k)
                .and_then(|x| x.as_f64())
                .map(|x| x as f32)
                .unwrap_or(d)
        };
        let b = |k: &str, d: bool| v.get(k).and_then(|x| x.as_bool()).unwrap_or(d);
        let confirmed = b("confirmed", d.confirmed);
        FfbSettings {
            enabled: b("enabled", d.enabled) && confirmed,
            confirmed,
            strength: f("strength", d.strength).clamp(0.0, 1.0),
            gain: f("gain", d.gain).clamp(0.0, 2.0),
            damping: f("damping", d.damping).clamp(0.0, 0.5),
            min_force: f("min_force", d.min_force).clamp(0.0, 0.3),
            invert: b("invert", d.invert),
            slide_rumble: f("slide_rumble", d.slide_rumble).clamp(0.0, RUMBLE_MAX),
        }
    }
}

/// Soft clip: linear up to the knee, then a tanh approach to 1 (detail near the limit
/// survives instead of flattening).
pub fn soft_clip(x: f32) -> f32 {
    const KNEE: f32 = 0.6;
    let a = x.abs();
    if a <= KNEE {
        x
    } else {
        x.signum() * (KNEE + (1.0 - KNEE) * ((a - KNEE) / (1.0 - KNEE)).tanh())
    }
}

/// What the car does to the steering this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct FfbInput {
    /// Steering torque [Nm], positive pushes the wheel to the right (car frame).
    pub torque_nm: f32,
    /// Car speed [m/s].
    pub speed: f32,
    /// Steering position, −1..1 of lock (right positive).
    pub steer: f32,
    /// Steering-wheel speed [rad/s], right positive.
    pub wheel_rate: f32,
}

/// Target force, −1..1 of the motor, positive turns the wheel to the right. Driving: the
/// simulated steering torque, scaled and soft-clipped, plus damping. Near standstill: a
/// gentle centring with friction instead (tyre scrub there is noise, not feel).
pub fn target_force(i: &FfbInput, s: &FfbSettings) -> f32 {
    let drive = soft_clip(i.torque_nm * s.gain / MOTOR_NM);
    let park = -0.12 * i.steer - 0.08 * (i.wheel_rate * 2.0).tanh();
    let w = ((i.speed.abs() - 0.5) / 2.5).clamp(0.0, 1.0);
    let mut f = w * drive + (1.0 - w) * park - s.damping * i.wheel_rate;
    f = (f * s.strength).clamp(-HARD_CAP, HARD_CAP);
    if !f.is_finite() {
        return 0.0;
    }
    if f.abs() > 0.002 && s.min_force > 0.0 {
        f = f.signum() * (s.min_force + (1.0 - s.min_force) * f.abs()).min(HARD_CAP);
    }
    f
}

// ---- Slide rumble ----------------------------------------------------------------------
//
// A real driver feels the rear step out through the seat before the car has rotated far.
// The wheel is the only thing that touches a sim driver, so a rear slide adds a small
// vibration (25-35 Hz, growing with the slip) on top of the steering force. It is made on
// the writer thread (500 Hz loop), after the 35 Hz low-pass of the steering torque and
// after the slew limit, so neither smooths it away.

/// Largest slide-rumble setting (fraction of full motor force).
pub const RUMBLE_MAX: f32 = 0.3;
/// Mean rear slip angle where the rumble (and the HUD "SLIDE" tag) starts [deg].
pub const REAR_SLIDE_DEG: f32 = 7.0;
/// ... and where it reaches full amplitude [deg].
const REAR_SLIDE_FULL_DEG: f32 = 15.0;
/// Mean rear slip ratio where the rumble starts / is full (wheelspin or lock-up).
const REAR_KAPPA_FROM: f32 = 0.25;
const REAR_KAPPA_FULL: f32 = 0.6;
/// Horizontal speed where the rumble starts / is allowed in full [m/s].
const RUMBLE_SPEED_FROM: f32 = 2.0;
const RUMBLE_SPEED_FULL: f32 = 4.0;
/// Rumble frequency at the onset and at full slide [Hz].
const RUMBLE_HZ: (f32, f32) = (25.0, 35.0);
/// Fastest change of the rumble amplitude [full scale / s] (no thumps at the onset).
const RUMBLE_AMP_RATE: f32 = 1.5;

/// Mean slip angle [rad] and mean slip ratio of the rear axle.
pub fn rear_slip(t: &m7_physics::Telemetry) -> (f32, f32) {
    let w = &t.wheels;
    (
        0.5 * (w[2].alpha + w[3].alpha) as f32,
        0.5 * (w[2].kappa + w[3].kappa) as f32,
    )
}

/// Rear slide -> (amplitude, frequency [Hz]) of the rumble. `speed` is the car's
/// horizontal speed [m/s]; `setting` the peak amplitude from the settings. Zero below the
/// thresholds, when stopped, or for non-finite input.
pub fn slide_rumble(rear_alpha: f32, rear_kappa: f32, speed: f32, setting: f32) -> (f32, f32) {
    if !(rear_alpha.is_finite() && rear_kappa.is_finite() && speed.is_finite()) {
        return (0.0, RUMBLE_HZ.0);
    }
    let a =
        (rear_alpha.abs().to_degrees() - REAR_SLIDE_DEG) / (REAR_SLIDE_FULL_DEG - REAR_SLIDE_DEG);
    let k = (rear_kappa.abs() - REAR_KAPPA_FROM) / (REAR_KAPPA_FULL - REAR_KAPPA_FROM);
    let x = a.max(k).clamp(0.0, 1.0);
    let gate = ((speed.abs() - RUMBLE_SPEED_FROM) / (RUMBLE_SPEED_FULL - RUMBLE_SPEED_FROM))
        .clamp(0.0, 1.0);
    // sqrt: clearly there soon after the onset, then growing more slowly.
    let amp = setting.clamp(0.0, RUMBLE_MAX) * x.sqrt() * gate;
    (amp, RUMBLE_HZ.0 + (RUMBLE_HZ.1 - RUMBLE_HZ.0) * x)
}

/// Rumble oscillator on the writer thread: continuous phase, rate-limited amplitude.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rumble {
    pub phase: f32,
    pub amp: f32,
}

impl Rumble {
    pub fn step(&mut self, dt: f32, amp: f32, hz: f32) -> f32 {
        let amp = if amp.is_finite() {
            amp.clamp(0.0, RUMBLE_MAX)
        } else {
            0.0
        };
        let max = RUMBLE_AMP_RATE * dt;
        self.amp += (amp - self.amp).clamp(-max, max);
        let hz = if hz.is_finite() {
            hz.clamp(1.0, 100.0)
        } else {
            RUMBLE_HZ.0
        };
        self.phase = (self.phase + hz * dt).fract();
        if self.amp <= 0.0 {
            self.phase = 0.0;
            return 0.0;
        }
        self.amp * (std::f32::consts::TAU * self.phase).sin()
    }
}

/// Steering force plus rumble, under the hard cap.
pub fn with_rumble(force: f32, rumble: f32) -> f32 {
    let f = force + rumble;
    if f.is_finite() {
        f.clamp(-HARD_CAP, HARD_CAP)
    } else {
        force.clamp(-HARD_CAP, HARD_CAP)
    }
}

/// Constant-force byte for a force (positive = turn the wheel right).
///
/// Default direction: byte above 0x80 turns the wheel LEFT. Reasoning: hid-lg4ff sends
/// `0x80 + x` with `x = level * sin(direction)` (ff-memless); Linux direction 0x4000 is
/// "left" and SDL maps a +X (east) force, i.e. a force coming from the right, to 0x4000.
/// That chain has never been checked on this hardware, so the Test pulses and the invert
/// flag decide; FFB stays off until confirmed.
pub fn encode_force(force_right: f32, invert: bool) -> u8 {
    if !force_right.is_finite() {
        return 0x80;
    }
    let f = force_right.clamp(-1.0, 1.0);
    let s = if invert { f } else { -f };
    let x = 128.0 + (s * 127.0).round();
    x.clamp(1.0, 255.0) as u8
}

/// The 7-byte command for a force (stop when it rounds to none).
pub fn force_report(force_right: f32, invert: bool) -> [u8; 7] {
    let b = encode_force(force_right, invert);
    if b == 0x80 {
        [0x13, 0, 0, 0, 0, 0, 0]
    } else {
        [0x11, 0x08, b, 0x80, 0, 0, 0]
    }
}

pub fn range_report(deg: u16) -> [u8; 7] {
    let d = deg.clamp(40, 900);
    [0xf8, 0x81, (d & 0xff) as u8, (d >> 8) as u8, 0, 0, 0]
}

pub const STOP: [u8; 7] = [0x13, 0, 0, 0, 0, 0, 0];
pub const AUTOCENTRE_OFF: [u8; 7] = [0xf5, 0, 0, 0, 0, 0, 0];
/// Re-activate the firmware autocentre spring (its own parameters).
pub const AUTOCENTRE_ON: [u8; 7] = [0x14, 0, 0, 0, 0, 0, 0];

/// Output stage on the writer thread: ramp in, slew limit, zero when gated off.
#[derive(Clone, Copy, Debug, Default)]
pub struct OutputStage {
    pub force: f32,
    pub ramp: f32,
}

impl OutputStage {
    /// `active`: enabled, confirmed, focused, not paused / resetting, frames fresh.
    pub fn step(&mut self, dt: f32, target: f32, active: bool) -> f32 {
        if !active {
            // Safety first: no fade, straight to zero; ramp in again afterwards.
            self.ramp = 0.0;
            self.force = 0.0;
            return 0.0;
        }
        self.ramp = (self.ramp + dt / RAMP_S).min(1.0);
        let goal = target.clamp(-HARD_CAP, HARD_CAP) * self.ramp;
        let max = SLEW * dt;
        self.force += (goal - self.force).clamp(-max, max);
        self.force
    }
}

/// Direction test: 0.3 s left at 20 %, 0.2 s gap, 0.3 s right at 20 %. Force (right +)
/// at `t` seconds after the start, or `None` when done.
pub fn test_pulse(t: f32) -> Option<f32> {
    const A: f32 = 0.2;
    if t < 0.3 {
        Some(-A)
    } else if t < 0.5 {
        Some(0.0)
    } else if t < 0.8 {
        Some(A)
    } else {
        None
    }
}

/// Latest command from the frame side.
#[derive(Clone, Copy, Debug)]
pub struct Command {
    pub target: f32,
    /// Slide rumble amplitude (full scale) and frequency [Hz]; added on this thread.
    pub rumble_amp: f32,
    pub rumble_hz: f32,
    pub active: bool,
    /// FFB setting on: autocentre spring off while true.
    pub enabled: bool,
    pub invert: bool,
    pub range_deg: u16,
    pub stamp: Instant,
    /// Play the direction test (started at).
    pub test: Option<Instant>,
    pub quit: bool,
}

/// What the writer thread reports back.
#[derive(Clone, Debug, Default)]
pub struct Status {
    /// Open device: (settings key, description).
    pub device: Option<(String, String)>,
    pub last_error: Option<String>,
    pub writes: u64,
    pub write_errors: u64,
    /// Force actually sent (right +).
    pub force: f32,
    pub testing: bool,
}

struct Shared {
    cmd: Mutex<Command>,
    status: Mutex<Status>,
}

/// Handle to the writer thread; dropping it stops the force and restores the spring.
pub struct Ffb {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Ffb {
    pub fn start() -> Ffb {
        let shared = Arc::new(Shared {
            cmd: Mutex::new(Command {
                target: 0.0,
                rumble_amp: 0.0,
                rumble_hz: 30.0,
                active: false,
                enabled: false,
                invert: false,
                range_deg: 900,
                stamp: Instant::now(),
                test: None,
                quit: false,
            }),
            status: Mutex::new(Status::default()),
        });
        let s2 = shared.clone();
        let thread = std::thread::Builder::new()
            .name("ffb".into())
            .spawn(move || writer(s2))
            .ok();
        Ffb { shared, thread }
    }

    pub fn send(&self, f: impl FnOnce(&mut Command)) {
        if let Ok(mut c) = self.shared.cmd.lock() {
            f(&mut c);
            c.stamp = Instant::now();
        }
    }

    pub fn status(&self) -> Status {
        self.shared
            .status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    pub fn shutdown(&mut self) {
        if let Ok(mut c) = self.shared.cmd.lock() {
            c.quit = true;
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Ffb {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
struct Open {
    dev: hidapi::HidDevice,
    range: RangeCmd,
    sent_range: Option<u16>,
    spring_off: Option<bool>,
    last: Option<[u8; 7]>,
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
fn write(dev: &hidapi::HidDevice, r: &[u8; 7]) -> Result<usize, String> {
    // No report id on this device: hidapi wants 0x00 first and strips it.
    let mut buf = [0u8; 8];
    buf[1..].copy_from_slice(r);
    dev.write(&buf).map_err(|e| e.to_string())
}

/// First supported Logitech wheel: (device, key, description, range command).
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
fn open_wheel(
    api: &mut hidapi::HidApi,
) -> Result<(hidapi::HidDevice, String, String, RangeCmd), String> {
    api.refresh_devices().map_err(|e| e.to_string())?;
    let mut seen = Vec::new();
    // A wheel exposes several HID collections (on macOS the G29 has two vendor-page ones
    // that reject these reports); the joystick / game-pad collection takes the FFB
    // commands, as on Linux. Try it first.
    let mut list: Vec<&hidapi::DeviceInfo> = api.device_list().collect();
    list.sort_by_key(|d| !(d.usage_page() == 0x01 && matches!(d.usage(), 0x04 | 0x05 | 0x08)));
    for d in list {
        if d.vendor_id() != LOGITECH {
            continue;
        }
        seen.push(format!("{:04x}:{:04x}", d.vendor_id(), d.product_id()));
        if let Some((name, range)) = supported(d.vendor_id(), d.product_id()) {
            let desc = format!(
                "{name} ({}, {})",
                device_key(d.vendor_id(), d.product_id()),
                d.product_string().unwrap_or("?")
            );
            return match d.open_device(api) {
                Ok(dev) => Ok((dev, device_key(d.vendor_id(), d.product_id()), desc, range)),
                Err(e) => Err(format!("found {desc} but could not open it: {e}")),
            };
        }
    }
    if seen.is_empty() {
        Err("no Logitech HID device found".into())
    } else {
        Err(format!(
            "no supported Logitech wheel (seen {})",
            seen.join(", ")
        ))
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
fn writer(sh: Arc<Shared>) {
    let mut api: Option<hidapi::HidApi> = None;
    let mut open: Option<Open> = None;
    let mut last_try: Option<Instant> = None;
    let mut logged = String::new();
    let mut out = OutputStage::default();
    let mut rumble = Rumble::default();
    let mut prev = Instant::now();
    let report = |sh: &Shared, f: &dyn Fn(&mut Status)| {
        if let Ok(mut s) = sh.status.lock() {
            f(&mut s);
        }
    };
    loop {
        let cmd = match sh.cmd.lock() {
            Ok(c) => *c,
            Err(_) => return,
        };
        let now = Instant::now();
        let dt = (now - prev).as_secs_f32().min(0.05);
        prev = now;
        if cmd.quit {
            if let Some(o) = open.take() {
                let _ = write(&o.dev, &STOP);
                let _ = write(&o.dev, &AUTOCENTRE_ON);
            }
            return;
        }
        if open.is_none() && last_try.is_none_or(|t| now - t > Duration::from_secs(2)) {
            last_try = Some(now);
            if api.is_none() {
                match hidapi::HidApi::new() {
                    Ok(a) => api = Some(a),
                    Err(e) => {
                        let msg = format!(
                            "FFB: HID unavailable: {e}; carrying on without force feedback"
                        );
                        if msg != logged {
                            bevy::log::warn!("{msg}");
                            logged = msg;
                        }
                    }
                }
            }
            if let Some(a) = api.as_mut() {
                match open_wheel(a) {
                    Ok((dev, key, desc, range)) => {
                        bevy::log::info!("FFB: opened {desc}");
                        logged.clear();
                        report(&sh, &|s| {
                            s.device = Some((key.clone(), desc.clone()));
                            s.last_error = None;
                        });
                        open = Some(Open {
                            dev,
                            range,
                            sent_range: None,
                            spring_off: None,
                            last: None,
                        });
                        out = OutputStage::default();
                    }
                    Err(e) => {
                        let msg = format!(
                            "FFB: {e}; carrying on without force feedback (retrying every 2 s)"
                        );
                        if msg != logged {
                            bevy::log::info!("{msg}");
                            logged = msg;
                        }
                        report(&sh, &|s| s.last_error = Some(e.clone()));
                    }
                }
            }
        }
        if let Some(o) = open.as_mut() {
            let mut result = Ok(0);
            if o.range == RangeCmd::G25 && o.sent_range != Some(cmd.range_deg) {
                result = write(&o.dev, &range_report(cmd.range_deg));
                o.sent_range = Some(cmd.range_deg);
            }
            // Spring off while our FFB is on (or testing), firmware spring otherwise.
            let want_off = cmd.enabled || cmd.test.is_some();
            if result.is_ok() && o.spring_off != Some(want_off) {
                result = write(
                    &o.dev,
                    if want_off {
                        &AUTOCENTRE_OFF
                    } else {
                        &AUTOCENTRE_ON
                    },
                );
                o.spring_off = Some(want_off);
            }
            let fresh = (now - cmd.stamp).as_secs_f32() < WATCHDOG_S;
            let test = cmd.test.and_then(|t0| test_pulse((now - t0).as_secs_f32()));
            let force = match test {
                Some(f) => {
                    out = OutputStage::default();
                    rumble = Rumble::default();
                    f
                }
                None => {
                    let on = cmd.active && cmd.enabled && fresh;
                    let base = out.step(dt, cmd.target, on);
                    if on {
                        // Ramps in with the steering force after enabling / a reset.
                        with_rumble(
                            base,
                            rumble.step(dt, cmd.rumble_amp * out.ramp, cmd.rumble_hz),
                        )
                    } else {
                        rumble = Rumble::default();
                        base
                    }
                }
            };
            let r = force_report(force, cmd.invert);
            if result.is_ok() && o.last != Some(r) {
                result = write(&o.dev, &r);
                o.last = Some(r);
            }
            match result {
                Ok(n) => report(&sh, &|s| {
                    s.force = force;
                    s.testing = test.is_some();
                    if n > 0 {
                        s.writes += 1;
                    }
                }),
                Err(e) => {
                    bevy::log::warn!("FFB: write failed: {e}; reopening");
                    report(&sh, &|s| {
                        s.write_errors += 1;
                        s.last_error = Some(e.clone());
                        s.device = None;
                        s.force = 0.0;
                    });
                    open = None;
                    last_try = Some(now);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(if open.is_some() { 2 } else { 20 }));
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
/// `--ffb-test`: list Logitech HID devices, open the wheel, play the direction pulses at
/// 20 %, stop, restore the spring. Returns success.
pub fn cli_test(invert: bool) -> bool {
    let mut api = match hidapi::HidApi::new() {
        Ok(a) => a,
        Err(e) => {
            println!("ffb-test: HID unavailable: {e}");
            return false;
        }
    };
    for d in api.device_list().filter(|d| d.vendor_id() == LOGITECH) {
        println!(
            "ffb-test: found {:04x}:{:04x} \"{}\" interface {} usage {:04x}:{:04x}{}",
            d.vendor_id(),
            d.product_id(),
            d.product_string().unwrap_or("?"),
            d.interface_number(),
            d.usage_page(),
            d.usage(),
            if supported(d.vendor_id(), d.product_id()).is_some() {
                " (supported)"
            } else {
                ""
            }
        );
    }
    let (dev, _, desc, _) = match open_wheel(&mut api) {
        Ok(x) => x,
        Err(e) => {
            println!("ffb-test: {e}");
            return false;
        }
    };
    println!("ffb-test: opened {desc}; invert {invert}");
    let mut ok = true;
    let mut send = |what: &str, r: &[u8; 7]| match write(&dev, r) {
        Ok(n) => println!("ffb-test: {what:<22} {:02x?} -> wrote {n} bytes", r),
        Err(e) => {
            ok = false;
            println!("ffb-test: {what:<22} {:02x?} -> error: {e}", r);
        }
    };
    send("autocentre off", &AUTOCENTRE_OFF);
    let t0 = Instant::now();
    let mut last = None;
    while let Some(f) = test_pulse(t0.elapsed().as_secs_f32()) {
        let r = force_report(f, invert);
        if last != Some(r) {
            let what = if f < 0.0 {
                "pulse LEFT 20 %"
            } else if f > 0.0 {
                "pulse RIGHT 20 %"
            } else {
                "gap"
            };
            send(what, &r);
            last = Some(r);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    send("stop", &STOP);
    send("autocentre on", &AUTOCENTRE_ON);
    println!(
        "ffb-test: {}",
        if ok {
            "done: did the wheel pull left, then right?"
        } else {
            "writes failed"
        }
    );
    ok
}

/// The web build and iOS: no HID access, so no writer and no wheel test.
#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
fn writer(_sh: Arc<Shared>) {}

#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
pub fn cli_test(_invert: bool) -> bool {
    false
}

/// Frame side: the writer handle and the calibration state.
#[derive(bevy::prelude::Resource, Default)]
pub struct FfbRes {
    pub ffb: Option<Ffb>,
    /// Direction test played; waiting for the owner's answer.
    pub awaiting_confirm: bool,
    pub status: Status,
    /// Force (right +) we asked for this frame, before the output stage.
    pub target: f32,
    /// `--demo-wheel` without a device: show the UI with a fake status.
    pub demo: bool,
    last_resets: u32,
    hold_until: f64,
}

impl FfbRes {
    pub fn play_test(&mut self) {
        if let Some(f) = &self.ffb {
            f.send(|c| c.test = Some(Instant::now()));
            self.awaiting_confirm = true;
        }
    }
}

pub struct FfbPlugin {
    /// Start the writer thread (off for screenshots and `--no-ffb`).
    pub enabled: bool,
    pub demo: bool,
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
            res.status.force = -0.35;
        }
        app.insert_resource(res)
            .add_systems(Update, ffb_system.in_set(crate::Stage::Hud))
            .add_systems(Last, ffb_on_exit);
    }
}

#[allow(clippy::too_many_arguments)]
fn ffb_system(
    mut res: bevy::prelude::ResMut<FfbRes>,
    mut wheel: bevy::prelude::ResMut<crate::wheel::WheelState>,
    sim: bevy::prelude::Res<crate::SimRes>,
    raw: bevy::prelude::Res<crate::RawInputRes>,
    flags: bevy::prelude::Res<crate::UiFlags>,
    windows: bevy::prelude::Query<&bevy::window::Window>,
    time: bevy::prelude::Res<bevy::prelude::Time>,
) {
    let res = &mut *res;
    let Some(ffb) = res.ffb.as_ref() else {
        if !wheel.ffb_label.is_empty() {
            wheel.ffb_label.clear();
        }
        return;
    };
    let status = ffb.status();
    let now = time.elapsed_secs_f64();
    let sim = &sim.0;
    let Some((key, _)) = status.device.clone() else {
        ffb.send(|c| c.active = false);
        res.status = status;
        if !wheel.ffb_label.is_empty() {
            wheel.ffb_label.clear();
        }
        return;
    };
    let set = *wheel.ffb.entry(key).or_default();
    // Steering inverted in the binding: the car's right is the wheel's left.
    let flip = wheel
        .devices
        .iter()
        .filter(|d| d.connected)
        .find_map(|d| {
            wheel
                .profile(&d.name)
                .and_then(|p| p.get(crate::wheel::Func::Steer))
                .map(|b| b.invert)
        })
        .unwrap_or(false);
    if sim.resets != res.last_resets {
        res.last_resets = sim.resets;
        res.hold_until = now + 0.5;
    }
    let focused = windows.iter().any(|w| w.focused);
    let half_lock = (wheel.settings.lock_deg as f64 / 2.0).to_radians();
    let input = FfbInput {
        torque_nm: sim.steer_torque as f32,
        speed: sim.car.telemetry().speed as f32,
        steer: sim.controls.steer as f32,
        wheel_rate: (sim.steer_rate * half_lock) as f32,
    };
    let mut target = target_force(&input, &set);
    let vel = sim.car.velocity();
    let (rear_alpha, rear_kappa) = rear_slip(sim.car.telemetry());
    let (rumble_amp, rumble_hz) = slide_rumble(
        rear_alpha,
        rear_kappa,
        (vel.x * vel.x + vel.z * vel.z).sqrt() as f32,
        set.slide_rumble,
    );
    if flip {
        target = -target;
    }
    let active = set.enabled
        && set.confirmed
        && focused
        && !flags.paused
        && !flags.frozen
        && !flags.autodrive
        && raw.0.direct_steer
        && wheel.capture.is_none()
        && now >= res.hold_until;
    let range = wheel.settings.range_deg.round().clamp(40.0, 900.0) as u16;
    ffb.send(|c| {
        c.target = target;
        c.rumble_amp = rumble_amp;
        c.rumble_hz = rumble_hz;
        c.active = active;
        c.enabled = set.enabled && set.confirmed;
        c.invert = set.invert;
        c.range_deg = range;
    });
    res.target = target;
    res.status = status;
    let label = if active { " FFB on" } else { " FFB off" };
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn force_bytes_and_sign() {
        // None -> stop command.
        assert_eq!(force_report(0.0, false), STOP);
        assert_eq!(force_report(0.001, false), STOP);
        // Default: right force -> byte below 0x80 (byte above 0x80 turns left).
        assert_eq!(force_report(1.0, false), [0x11, 0x08, 0x01, 0x80, 0, 0, 0]);
        assert_eq!(force_report(-1.0, false), [0x11, 0x08, 0xff, 0x80, 0, 0, 0]);
        assert_eq!(encode_force(0.5, false), 0x80 - 64);
        // Invert flips around 0x80.
        assert_eq!(encode_force(0.5, true), 0x80 + 64);
        assert_eq!(encode_force(-0.2, true), 0x80 - 25);
        assert_eq!(encode_force(9.0, true), 0xff);
        assert_eq!(encode_force(f32::NAN, false), 0x80);
        assert_eq!(range_report(900), [0xf8, 0x81, 0x84, 0x03, 0, 0, 0]);
        assert_eq!(range_report(2000)[2..4], [0x84, 0x03]);
        assert_eq!(supported(0x046d, 0xc24f).map(|s| s.0), Some("G29"));
        assert!(supported(0x046d, 0xc262).is_none(), "G920 is HID++");
        assert!(supported(0x045e, 0xc24f).is_none());
    }

    #[test]
    fn soft_clip_and_scaling() {
        assert_eq!(soft_clip(0.3), 0.3);
        assert_eq!(soft_clip(-0.6), -0.6);
        assert!(soft_clip(0.9) > 0.8 && soft_clip(0.9) < 0.9);
        assert!(soft_clip(10.0) <= 1.0 && soft_clip(10.0) > 0.99);
        assert!(
            soft_clip(1.5) > soft_clip(1.2),
            "still rising near the limit"
        );
        let s = FfbSettings {
            strength: 1.0,
            gain: 0.3,
            damping: 0.0,
            ..Default::default()
        };
        let at = |nm: f32| {
            target_force(
                &FfbInput {
                    torque_nm: nm,
                    speed: 15.0,
                    ..Default::default()
                },
                &s,
            )
        };
        // Aligning torque: car steered right -> torque negative -> wheel pulled left.
        assert!(
            (at(-2.1) + 0.3).abs() < 1e-6,
            "2.1 Nm * 0.3 gain = 0.3 of the motor"
        );
        assert!(
            at(4.0) > 0.0,
            "a reversed torque (tail out) pulls the other way"
        );
        assert!(at(100.0) <= HARD_CAP && at(-100.0) >= -HARD_CAP);
        let half = target_force(
            &FfbInput {
                torque_nm: -2.1,
                speed: 15.0,
                ..Default::default()
            },
            &FfbSettings {
                strength: 0.5,
                gain: 0.3,
                damping: 0.0,
                ..Default::default()
            },
        );
        assert!((half + 0.15).abs() < 1e-6);
        // Damping opposes the wheel's motion.
        let d = target_force(
            &FfbInput {
                speed: 15.0,
                wheel_rate: 2.0,
                ..Default::default()
            },
            &FfbSettings {
                strength: 1.0,
                damping: 0.05,
                ..Default::default()
            },
        );
        assert!((d + 0.1).abs() < 1e-6);
        // Parked: gentle centring, no raw torque noise.
        let p = target_force(
            &FfbInput {
                torque_nm: 30.0,
                speed: 0.0,
                steer: 0.5,
                ..Default::default()
            },
            &s,
        );
        assert!(p < 0.0 && p > -0.1);
        // Min force lifts small forces past the deadband.
        let m = target_force(
            &FfbInput {
                torque_nm: 0.07,
                speed: 15.0,
                ..Default::default()
            },
            &FfbSettings {
                strength: 1.0,
                damping: 0.0,
                min_force: 0.05,
                ..Default::default()
            },
        );
        assert!(m > 0.05 && m < 0.07);
    }

    #[test]
    fn ramp_rate_limit_and_zero_when_inactive() {
        let mut o = OutputStage::default();
        let dt = 0.002;
        // Ramp: after 0.1 s at most 10 % of the target.
        for _ in 0..50 {
            o.step(dt, 0.8, true);
        }
        assert!(o.force <= 0.8 * 0.1 + 1e-4 && o.force > 0.0, "{}", o.force);
        // Full after the ramp.
        for _ in 0..600 {
            o.step(dt, 0.8, true);
        }
        assert!((o.force - 0.8).abs() < 1e-4);
        // Slew limit: one 2 ms step moves at most SLEW * dt.
        let before = o.force;
        o.step(dt, -0.8, true);
        assert!((before - o.force - SLEW * dt).abs() < 1e-5);
        // Pause / reset / focus loss: straight to zero, then ramps in again.
        assert_eq!(o.step(dt, 0.8, false), 0.0);
        let after = o.step(dt, 0.8, true);
        assert!(after > 0.0 && after < 0.01);
        // Hard cap.
        let mut o = OutputStage {
            force: 0.0,
            ramp: 1.0,
        };
        for _ in 0..1000 {
            o.step(dt, 5.0, true);
        }
        assert_eq!(o.force, HARD_CAP);
    }

    #[test]
    fn test_pulse_sequence() {
        assert_eq!(test_pulse(0.0), Some(-0.2));
        assert_eq!(test_pulse(0.4), Some(0.0));
        assert_eq!(test_pulse(0.6), Some(0.2));
        assert_eq!(test_pulse(0.81), None);
    }

    #[test]
    fn settings_json_round_trip() {
        let s = FfbSettings {
            enabled: true,
            confirmed: true,
            strength: 0.7,
            gain: 0.45,
            damping: 0.1,
            min_force: 0.04,
            invert: true,
            slide_rumble: 0.2,
        };
        assert_eq!(FfbSettings::from_json(&s.to_json()), s);
        // Files from before the slide rumble existed get the default; out of range is clamped.
        let old = json!({"enabled": true, "confirmed": true, "strength": 0.7, "gain": 0.45, "damping": 0.1, "min_force": 0.04, "invert": true});
        assert_eq!(
            FfbSettings::from_json(&old).slide_rumble,
            FfbSettings::default().slide_rumble
        );
        assert!((FfbSettings::default().slide_rumble - 0.12).abs() < 1e-6);
        assert_eq!(
            FfbSettings::from_json(&json!({"slide_rumble": 5.0})).slide_rumble,
            RUMBLE_MAX
        );
        assert_eq!(
            FfbSettings::from_json(&json!({"slide_rumble": 0.0})).slide_rumble,
            0.0
        );
        // Enabled without confirmation is not honoured.
        let v = json!({"enabled": true, "confirmed": false});
        assert!(!FfbSettings::from_json(&v).enabled);
        assert_eq!(FfbSettings::from_json(&json!({})), FfbSettings::default());
    }

    #[test]
    fn slide_rumble_thresholds_and_cap() {
        let d = |x: f32| x.to_radians();
        // Normal cornering (5 deg rear slip, small kappa): nothing.
        assert_eq!(slide_rumble(d(5.0), 0.05, 15.0, 0.12).0, 0.0);
        assert_eq!(slide_rumble(d(-6.9), 0.2, 15.0, 0.12).0, 0.0);
        // Beyond 7 deg either way: on, growing with slip, capped at the setting.
        let a8 = slide_rumble(d(8.0), 0.0, 15.0, 0.12).0;
        let a12 = slide_rumble(d(-12.0), 0.0, 15.0, 0.12).0;
        let a30 = slide_rumble(d(30.0), 0.0, 15.0, 0.12).0;
        assert!(a8 > 0.02 && a8 < a12 && a12 < a30, "{a8} {a12} {a30}");
        assert!((a30 - 0.12).abs() < 1e-6);
        // Wheelspin past 0.25 also triggers it.
        assert!(slide_rumble(0.0, 0.4, 15.0, 0.12).0 > 0.05);
        assert!(slide_rumble(0.0, -0.4, 15.0, 0.12).0 > 0.05, "rear lock-up");
        // Stationary / slow: nothing; setting 0: off; setting is capped at RUMBLE_MAX.
        assert_eq!(slide_rumble(d(30.0), 1.0, 0.0, 0.12).0, 0.0);
        assert_eq!(slide_rumble(d(30.0), 1.0, 1.9, 0.12).0, 0.0);
        assert_eq!(slide_rumble(d(30.0), 0.0, 15.0, 0.0).0, 0.0);
        assert_eq!(slide_rumble(d(30.0), 0.0, 15.0, 9.0).0, RUMBLE_MAX);
        assert_eq!(slide_rumble(f32::NAN, 0.0, 15.0, 0.12).0, 0.0);
        // Frequency 25-35 Hz.
        let (_, f0) = slide_rumble(d(8.0), 0.0, 15.0, 0.12);
        let (_, f1) = slide_rumble(d(40.0), 0.0, 15.0, 0.12);
        assert!(f0 >= 25.0 && f0 < 27.0 && (f1 - 35.0).abs() < 1e-4);
    }

    #[test]
    fn rumble_oscillator_and_total_cap() {
        // 2 ms loop at 30 Hz: ~17 samples a period, so the sine survives sampling.
        let dt = 0.002;
        let mut r = Rumble::default();
        let mut peak: f32 = 0.0;
        let mut crossings = 0;
        let mut last = 0.0;
        let mut max_step: f32 = 0.0;
        for i in 0..1000 {
            let x = r.step(dt, 0.12, 30.0);
            if i > 200 {
                peak = peak.max(x.abs());
                if last < 0.0 && x >= 0.0 {
                    crossings += 1;
                }
            }
            max_step = max_step.max((x - last).abs());
            last = x;
        }
        assert!(peak > 0.11 && peak <= 0.12 + 1e-6, "{peak}");
        // 1.6 s at 30 Hz: ~48 upward crossings.
        assert!((46..=50).contains(&crossings), "{crossings}");
        // A 30 Hz sine of 0.12 moves at most 2 pi 30 0.12 dt = 0.045 per 2 ms step.
        assert!(max_step < 0.05, "smooth onset and waveform: {max_step}");
        // Amplitude is rate limited (no thump), and fades out when the slide ends.
        let mut r = Rumble::default();
        r.step(dt, 0.3, 30.0);
        assert!(r.amp <= RUMBLE_AMP_RATE * dt + 1e-6);
        let mut r = Rumble {
            phase: 0.0,
            amp: 0.12,
        };
        for _ in 0..100 {
            r.step(dt, 0.0, 30.0);
        }
        assert_eq!(r.amp, 0.0);
        // Total stays under the hard cap whatever the steering force does.
        assert_eq!(with_rumble(0.84, 0.3), HARD_CAP);
        assert_eq!(with_rumble(-0.84, -0.3), -HARD_CAP);
        assert!((with_rumble(0.2, 0.1) - 0.3).abs() < 1e-6);
        assert_eq!(with_rumble(0.2, f32::NAN), 0.2);
    }
}
