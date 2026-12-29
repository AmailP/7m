//! The writer: a thread that sends the latest force to the wheel 500 times a second,
//! never blocking a frame. What it does each step is `WriterCore::step` (pure: simulated
//! time and a fake device drive it in the tests and the trace replay); the thread around
//! it adds the clock, finding the wheel, reopening it after a failed write, and the stop at
//! quit.

use super::device::FfbDevice;
use super::feel::{HARD_CAP, RUMBLE_HZ, RUMBLE_MAX};
use bevy::platform::time::Instant;
use std::sync::{Arc, Mutex};

/// Strength ramp-in after enabling / un-pausing [s].
pub const RAMP_S: f32 = 1.0;
/// Fastest change of the output force [full scale / s].
pub const SLEW: f32 = 12.0;
/// Frames older than this zero the force [s].
pub const WATCHDOG_S: f32 = 0.25;
/// Fastest change of the rumble amplitude [full scale / s] (no thumps at the onset).
const RUMBLE_AMP_RATE: f32 = 1.5;

/// Output stage on the writer thread: ramp in, slew limit, zero when gated off.
#[derive(Clone, Copy, Debug, Default)]
pub struct OutputStage {
    pub force: f32,
    pub ramp: f32,
}

impl OutputStage {
    /// `active`: enabled, the wheel steers, focused, not paused / resetting, frames fresh.
    pub fn step(&mut self, dt: f32, target: f32, active: bool) -> f32 {
        if !active {
            // Safety first: no fade, straight to zero; ramp in again afterwards.
            self.ramp = 0.0;
            self.force = 0.0;
            return 0.0;
        }
        self.ramp = (self.ramp + dt / RAMP_S).min(1.0);
        // (A non-finite target asks for nothing; it must not stick in the state.)
        let target = if target.is_finite() { target } else { 0.0 };
        let goal = target.clamp(-HARD_CAP, HARD_CAP) * self.ramp;
        let max = SLEW * dt;
        self.force += (goal - self.force).clamp(-max, max);
        self.force
    }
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
        // (libm: the same bits on every system.)
        self.amp * libm::sinf(std::f32::consts::TAU * self.phase)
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

/// The direction test's force, as a share of the motor's full force, and each pull's
/// length.
///
/// Both are a measured pair, of 20 December 2026: a G29 on Linux, the rim free, its angle
/// read back from the event device. 20 % for 1 s turned the rim 32 to 44 degrees; the
/// test until then, 20 % for 0.3 s, turned it 6 degrees, too little to feel with hands on
/// the rim. A stronger pull is not used: 40 % took the free rim past 60 degrees in
/// 0.23 s and it coasted to 110, and nothing between the two has been measured. Whether
/// 20 % for 1 s is plain in the hands has not been tried, and the other wheels of the
/// family are assumed to answer alike.
pub const TEST_LEVEL: f32 = 0.2;
pub const TEST_PULL_S: f32 = 1.0;
/// No force at first, so the wheel's own centring spring, switched off as the test
/// starts, has let go before the first pull. Assumed: how long the spring takes to let
/// go is not measured (a force report moved the rim within 8 to 33 ms).
pub const TEST_LEAD_S: f32 = 0.3;
/// The pause between the two pulls, so they are felt as two (assumed).
pub const TEST_GAP_S: f32 = 0.4;
/// The whole test, start to end.
pub const TEST_TOTAL_S: f32 = TEST_LEAD_S + TEST_PULL_S + TEST_GAP_S + TEST_PULL_S;

/// Direction test: no force for `TEST_LEAD_S`, a pull left at `TEST_LEVEL` for
/// `TEST_PULL_S`, a pause of `TEST_GAP_S`, the same pull right. Force (right +) at `t`
/// seconds after the start, or `None` when done.
pub fn test_pulse(t: f32) -> Option<f32> {
    let left_end = TEST_LEAD_S + TEST_PULL_S;
    let right_start = left_end + TEST_GAP_S;
    if t < TEST_LEAD_S {
        Some(0.0)
    } else if t < left_end {
        Some(-TEST_LEVEL)
    } else if t < right_start {
        Some(0.0)
    } else if t < right_start + TEST_PULL_S {
        Some(TEST_LEVEL)
    } else {
        None
    }
}

/// The test in words, for the drawer: "1 s each, 20 %".
pub fn test_words() -> String {
    format!("{TEST_PULL_S} s each, {:.0} %", TEST_LEVEL * 100.0)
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

impl Command {
    /// Nothing asked for yet.
    pub fn idle() -> Command {
        Command {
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
        }
    }
}

/// What one step sent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepOut {
    /// Force sent (right +, before the direction calibration).
    pub force: f32,
    /// A direction-test pulse was playing.
    pub testing: bool,
    /// Something was written to the device.
    pub wrote: bool,
}

/// One device's writer state: output stage, rumble, and what was last sent.
#[derive(Clone, Debug, Default)]
pub struct WriterCore {
    out: OutputStage,
    rumble: Rumble,
    sent_range: Option<u16>,
    spring_off: Option<bool>,
    /// The direction last sent with.
    invert: Option<bool>,
    /// The device's capabilities, read at the first step (not every 2 ms).
    caps: Option<CoreCaps>,
}

/// What the core needs of a device's `Caps`.
#[derive(Clone, Copy, Debug)]
struct CoreCaps {
    range: bool,
    autocentre: bool,
    constant_force: bool,
}

impl WriterCore {
    /// One step of `dt` seconds: `age_s` is the time since the command was given (the
    /// watchdog), `test_t` the time since the direction test started.
    pub fn step(
        &mut self,
        dt: f32,
        cmd: &Command,
        age_s: f32,
        test_t: Option<f32>,
        dev: &mut dyn FfbDevice,
    ) -> Result<StepOut, String> {
        let caps = *self.caps.get_or_insert_with(|| {
            let c = dev.caps();
            CoreCaps {
                range: c.range,
                autocentre: c.autocentre,
                constant_force: c.constant_force,
            }
        });
        let mut wrote = false;
        if caps.range && self.sent_range != Some(cmd.range_deg) {
            self.sent_range = Some(cmd.range_deg);
            wrote |= dev.set_range(cmd.range_deg)?;
        }
        let test = test_t.and_then(test_pulse);
        // Spring off while our FFB is on or a test plays, firmware spring otherwise.
        let want_off = cmd.enabled || test.is_some();
        if caps.autocentre && self.spring_off != Some(want_off) {
            self.spring_off = Some(want_off);
            wrote |= dev.set_autocentre(!want_off)?;
        }
        // Turned round while the force is on: from nothing again, not at once as far the other way.
        let was = self.invert.replace(cmd.invert);
        if was.is_some_and(|was| was != cmd.invert) {
            self.out = OutputStage::default();
            self.rumble = Rumble::default();
        }
        let fresh = age_s < WATCHDOG_S;
        let force = match test {
            Some(f) => {
                self.out = OutputStage::default();
                self.rumble = Rumble::default();
                f
            }
            None => {
                let on = cmd.active && cmd.enabled && fresh;
                let base = self.out.step(dt, cmd.target, on);
                if on {
                    // Ramps in with the steering force after enabling / a reset.
                    with_rumble(
                        base,
                        self.rumble
                            .step(dt, cmd.rumble_amp * self.out.ramp, cmd.rumble_hz),
                    )
                } else {
                    self.rumble = Rumble::default();
                    base
                }
            }
        };
        if caps.constant_force {
            wrote |= dev.set_force(if cmd.invert { -force } else { force })?;
        }
        Ok(StepOut {
            force,
            testing: test.is_some(),
            wrote,
        })
    }

    /// Leaving: no force, and the wheel's own centring spring back on.
    pub fn quit(dev: &mut dyn FfbDevice) {
        let _ = dev.stop();
        let _ = dev.set_autocentre(true);
    }
}

/// What the writer thread reports back.
#[derive(Clone, Debug, Default)]
pub struct Status {
    /// Open device: (settings key, description).
    pub device: Option<(String, String)>,
    /// The open device's peak torque [Nm].
    pub peak_nm: f32,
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
            cmd: Mutex::new(Command::idle()),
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
fn writer(sh: Arc<Shared>) {
    use super::classic_hid::{ClassicHid, FindError, Finder};
    use std::time::Duration;
    let mut finder = Finder::default();
    let mut open: Option<(ClassicHid, WriterCore)> = None;
    let mut last_try: Option<Instant> = None;
    let mut logged = String::new();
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
            if let Some((mut dev, _)) = open.take() {
                WriterCore::quit(&mut dev);
            }
            return;
        }
        if open.is_none() && last_try.is_none_or(|t| now - t > Duration::from_secs(2)) {
            last_try = Some(now);
            match finder.open() {
                Ok(dev) => {
                    let caps = dev.caps();
                    bevy::log::info!("FFB: opened {}", caps.description);
                    logged.clear();
                    report(&sh, &|s| {
                        s.device = Some((caps.key.clone(), caps.description.clone()));
                        s.peak_nm = caps.peak_nm;
                        s.last_error = None;
                    });
                    open = Some((dev, WriterCore::default()));
                }
                Err(FindError::NoHid(e)) => {
                    let msg =
                        format!("FFB: HID unavailable: {e}; carrying on without force feedback");
                    if msg != logged {
                        bevy::log::warn!("{msg}");
                        logged = msg;
                    }
                }
                Err(FindError::NotFound(e)) => {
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
        if let Some((dev, core)) = open.as_mut() {
            let age = (now - cmd.stamp).as_secs_f32();
            let test_t = cmd.test.map(|t0| (now - t0).as_secs_f32());
            match core.step(dt, &cmd, age, test_t, dev) {
                Ok(o) => report(&sh, &|s| {
                    s.force = o.force;
                    s.testing = o.testing;
                    if o.wrote {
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

/// The web build and iOS: no HID access, so no writer.
#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
fn writer(_sh: Arc<Shared>) {}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// The first force after the game starts or the wheel is plugged in, and the first after the
    /// direction is turned round, comes in over `RAMP_S`.
    #[test]
    fn the_force_comes_in_gradually() {
        use crate::ffb::fake::Fake;
        let mut cmd = Command {
            target: 0.8,
            active: true,
            enabled: true,
            ..Command::idle()
        };
        let mut core = WriterCore::default();
        let mut dev = Fake::new(2.3);
        let mut sent = |core: &mut WriterCore, cmd: &Command, s: f32| {
            (0..(s / 0.002) as usize).for_each(|_| {
                core.step(0.002, cmd, 0.0, None, &mut dev).unwrap();
            });
            *dev.log.lock().unwrap().forces().last().unwrap()
        };
        let gently = |f: f32, way: f32| f * way > 0.0 && f * way <= 0.8 * 0.11;
        assert!(gently(sent(&mut core, &cmd, 0.1), 1.0));
        assert!((sent(&mut core, &cmd, 1.5) - 0.8).abs() < 1e-3);
        cmd.invert = true;
        assert!(gently(sent(&mut core, &cmd, 0.1), -1.0), "turned round");
        assert!((sent(&mut core, &cmd, 1.5) + 0.8).abs() < 1e-3);
        // Unplugged and in again: the writer starts afresh (`writer`).
        assert!(gently(sent(&mut WriterCore::default(), &cmd, 0.1), -1.0));
        cmd.active = false;
        assert_eq!(sent(&mut core, &cmd, 0.002), 0.0, "held off: at once");
    }

    /// The wheel's own spring lets go for the direction test and comes back after it, if the
    /// force is off.
    #[test]
    fn the_spring_comes_back_after_the_test() {
        use crate::ffb::fake::{Call, Fake};
        let cmd = Command {
            test: Some(Instant::now()),
            ..Command::idle()
        };
        let mut core = WriterCore::default();
        let mut dev = Fake::new(2.3);
        for t in [0.0, 1.0, TEST_TOTAL_S + 0.1] {
            core.step(0.002, &cmd, 0.0, Some(t), &mut dev).unwrap();
        }
        let log = dev.log.lock().unwrap();
        let springs = log.calls.iter().filter_map(|c| match c {
            Call::Autocentre(on) => Some(*on),
            _ => None,
        });
        assert_eq!(springs.collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn test_pulse_sequence() {
        // Lead 0.3 s, left 1 s, gap 0.4 s, right 1 s: done at 2.7 s.
        assert_eq!(test_pulse(0.0), Some(0.0));
        assert_eq!(test_pulse(0.29), Some(0.0));
        assert_eq!(test_pulse(0.31), Some(-TEST_LEVEL));
        assert_eq!(test_pulse(1.29), Some(-TEST_LEVEL));
        assert_eq!(test_pulse(1.31), Some(0.0));
        assert_eq!(test_pulse(1.69), Some(0.0));
        assert_eq!(test_pulse(1.71), Some(TEST_LEVEL));
        assert_eq!(test_pulse(2.69), Some(TEST_LEVEL));
        assert_eq!(test_pulse(2.71), None);
        assert!((TEST_TOTAL_S - 2.7).abs() < 1e-5);
        assert_eq!(test_words(), "1 s each, 20 %");
        // Inside what the writer may ever send.
        const { assert!(TEST_LEVEL < HARD_CAP) };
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

    use crate::ffb::fake::{Call, Fake};

    /// A command asking for `target`, on and active.
    fn on(target: f32) -> Command {
        Command {
            target,
            active: true,
            enabled: true,
            ..Command::idle()
        }
    }

    /// `n` steps of 2 ms with the command `age` seconds old; the forces sent.
    fn run(core: &mut WriterCore, dev: &mut Fake, cmd: &Command, n: usize, age: f32) -> Vec<f32> {
        (0..n)
            .map(|_| core.step(0.002, cmd, age, None, dev).unwrap().force)
            .collect()
    }

    #[test]
    fn watchdog_zeroes_a_stale_command_then_ramps_in() {
        let mut dev = Fake::new(2.3);
        let mut core = WriterCore::default();
        let f = run(&mut core, &mut dev, &on(0.5), 1000, 0.0);
        assert!((f[999] - 0.5).abs() < 1e-4, "{}", f[999]);
        // Frames stop: the very next step sends no force.
        let f = run(&mut core, &mut dev, &on(0.5), 1, WATCHDOG_S + 0.01);
        assert_eq!(f[0], 0.0);
        assert_eq!(
            dev.log.lock().unwrap().calls.last(),
            Some(&Call::Force(0.0))
        );
        // Frames again: in by the ramp, not at once.
        let f = run(&mut core, &mut dev, &on(0.5), 50, 0.0);
        assert!(f[0] > 0.0 && f[0] < 0.01, "{}", f[0]);
        assert!(f[49] <= 0.5 * 0.1 + 1e-4, "{}", f[49]);
    }

    #[test]
    fn slew_limit_between_commands() {
        let mut dev = Fake::new(2.3);
        let mut core = WriterCore::default();
        for i in 0..2000 {
            let t = if (i / 37) % 2 == 0 { 0.8 } else { -0.8 };
            core.step(0.002, &on(t), 0.0, None, &mut dev).unwrap();
        }
        let f = dev.log.lock().unwrap().forces();
        assert_eq!(f.len(), 2000);
        let worst = f
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max);
        assert!(worst <= SLEW * 0.002 + 1e-6, "{worst}");
        assert!(worst > SLEW * 0.002 - 1e-4, "the limit is reached: {worst}");
    }

    #[test]
    fn range_and_autocentre_sent_when_they_change() {
        let mut dev = Fake::new(2.3);
        let mut core = WriterCore::default();
        let mut cmd = on(0.0);
        run(&mut core, &mut dev, &cmd, 10, 0.0);
        cmd.range_deg = 540;
        run(&mut core, &mut dev, &cmd, 10, 0.0);
        cmd.enabled = false;
        run(&mut core, &mut dev, &cmd, 10, 0.0);
        let calls: Vec<Call> = dev
            .log
            .lock()
            .unwrap()
            .calls
            .iter()
            .copied()
            .filter(|c| !matches!(c, Call::Force(_)))
            .collect();
        assert_eq!(
            calls,
            [
                Call::Range(900),
                Call::Autocentre(false),
                Call::Range(540),
                Call::Autocentre(true),
            ]
        );
        // No range command when the wheel has none.
        let mut dev = Fake::new(2.3);
        dev.caps.range = false;
        run(&mut WriterCore::default(), &mut dev, &on(0.0), 3, 0.0);
        assert!(!dev.log.lock().unwrap().calls.contains(&Call::Range(900)));
    }

    #[test]
    fn invert_flips_the_sign_sent() {
        let (mut a, mut b) = (Fake::new(2.3), Fake::new(2.3));
        let (mut ca, mut cb) = (WriterCore::default(), WriterCore::default());
        let inv = Command {
            invert: true,
            ..on(0.4)
        };
        let fa = run(&mut ca, &mut a, &on(0.4), 300, 0.0);
        let fb = run(&mut cb, &mut b, &inv, 300, 0.0);
        assert_eq!(fa, fb, "the force reported is before the calibration");
        let (sa, sb) = (
            a.log.lock().unwrap().forces(),
            b.log.lock().unwrap().forces(),
        );
        assert!(sa[299] > 0.1);
        for (x, y) in sa.iter().zip(&sb) {
            assert_eq!(*x, -*y);
        }
    }

    #[test]
    fn rumble_only_while_active() {
        let mut dev = Fake::new(2.3);
        let mut core = WriterCore::default();
        let shake = Command {
            rumble_amp: 0.2,
            ..on(0.0)
        };
        let off = Command {
            active: false,
            ..shake
        };
        assert!(run(&mut core, &mut dev, &off, 500, 0.0)
            .iter()
            .all(|f| *f == 0.0));
        let f = run(&mut core, &mut dev, &shake, 1000, 0.0);
        let peak = f[500..].iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.1 && peak <= 0.2 + 1e-6, "{peak}");
        assert!(run(&mut core, &mut dev, &off, 1, 0.0)[0] == 0.0);
    }

    #[test]
    fn test_pulses_play_and_quit_restores_the_spring() {
        let mut dev = Fake::new(2.3);
        let mut core = WriterCore::default();
        let cmd = Command {
            test: Some(Instant::now()),
            ..Command::idle()
        };
        // The lead: the spring is switched off, no force yet.
        let o = core.step(0.002, &cmd, 0.0, Some(0.1), &mut dev).unwrap();
        assert!(o.testing && o.force == 0.0 && o.wrote);
        let o = core.step(0.002, &cmd, 0.0, Some(0.5), &mut dev).unwrap();
        assert!(o.testing && o.force == -TEST_LEVEL);
        let o = core.step(0.002, &cmd, 0.0, Some(2.0), &mut dev).unwrap();
        assert!(o.testing && o.force == TEST_LEVEL);
        let o = core.step(0.002, &cmd, 0.0, Some(2.8), &mut dev).unwrap();
        assert!(!o.testing && o.force == 0.0);
        // Spring off while the test runs.
        assert!(dev
            .log
            .lock()
            .unwrap()
            .calls
            .contains(&Call::Autocentre(false)));
        // Quit (the thread calls the same function): stop, then the spring back on.
        WriterCore::quit(&mut dev);
        let calls = dev.log.lock().unwrap().calls.clone();
        assert_eq!(
            calls[calls.len() - 2..],
            [Call::Stop, Call::Autocentre(true)]
        );
    }

    #[test]
    fn a_failed_write_is_an_error() {
        let mut dev = Fake::new(2.3);
        let mut core = WriterCore::default();
        run(&mut core, &mut dev, &on(0.3), 5, 0.0);
        dev.log.lock().unwrap().fail_next = true;
        assert!(core.step(0.002, &on(0.3), 0.0, None, &mut dev).is_err());
        // The thread then opens the device again with a fresh core: range and spring are
        // sent again.
        let mut core = WriterCore::default();
        let before = dev.log.lock().unwrap().calls.len();
        run(&mut core, &mut dev, &on(0.3), 1, 0.0);
        let calls = dev.log.lock().unwrap().calls.clone();
        assert_eq!(
            calls[before..before + 2],
            [Call::Range(900), Call::Autocentre(false)]
        );
    }

    #[test]
    fn a_nan_target_sends_no_force() {
        let mut dev = Fake::new(2.3);
        let mut core = WriterCore::default();
        run(&mut core, &mut dev, &on(0.4), 600, 0.0);
        let f = run(&mut core, &mut dev, &on(f32::NAN), 300, 0.0);
        assert!(f.iter().all(|x| x.is_finite()));
        // Slewed down to nothing, and it stays nothing.
        assert_eq!(*f.last().unwrap(), 0.0);
        let sent = dev.log.lock().unwrap().forces();
        assert!(
            sent.iter().all(|x| x.is_finite()),
            "never NaN to the device"
        );
        // Back to a real target: the force comes back (no NaN stuck in the state).
        let f = run(&mut core, &mut dev, &on(0.4), 300, 0.0);
        assert!(f[299] > 0.3, "{}", f[299]);
    }
}
