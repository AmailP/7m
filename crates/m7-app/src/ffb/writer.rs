//! The writer: a thread that sends the latest force to the wheel 500 times a second,
//! never blocking a frame. What it does each step is `WriterCore::step` (pure: simulated
//! time and a fake device drive it in the tests and the trace replay); the thread around
//! it adds the clock, finding the wheel, reopening it after a failed write, and what it is left
//! with at quit.
//!
//! A wheel is sent nothing until the frame side says that it is ready (`Command::ready`,
//! `arrival`): it may still be turning by itself. Then it gets the whole set-up: its range, and once it
//! drives its own spring off and the force, from nothing. One exception: a wheel that is there as the game starts gets
//! "no force" at once, for a run that crashed may have left one in it.
//!
//! What the wheel is left with, by the way the program ends:
//! - the quit card, the window closed, Cmd-Q, Ctrl-C, a panic of the game: the writer cleans it (`leave`),
//!   also when the lock of the commands was held in a panic;
//! - a panic of this thread or a hang of it, a crash in native code, the process killed: `helper` does.
//! A main thread that hangs has the force taken away by the watchdog.

use super::device::FfbDevice;
use super::feel::{HARD_CAP, RUMBLE_HZ, RUMBLE_MAX};
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
use super::{
    classic_hid::FindError,
    helper::{self, Helper},
};
use bevy::platform::time::Instant;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// Strength ramp-in after enabling / un-pausing [s].
pub const RAMP_S: f32 = 1.0;
/// Fastest change of the output force [full scale / s].
pub const SLEW: f32 = 12.0;
/// Frames older than this zero the force [s].
pub const WATCHDOG_S: f32 = 0.25;
/// The range a wheel is left with [deg]: the whole one of this family, which the Linux driver
/// gives a wheel it finds (`hid-lg4ff.c`, `lg4ff_init`). A fresh wheel's own was found in no source.
pub const LEFT_RANGE_DEG: u16 = 900;
/// A writer held up for so long [s] sets the wheel up again, for the helper may have cleaned it (it
/// waits twice as long). And so long after, so that the helper is done. Both assumed.
const HELD_UP_S: f32 = 0.5;
const AFTER_HELPER_S: f32 = 0.5;
/// The game's end waits so long for the writer, at most: one stuck in the system's HID call leaves the wheel
/// to the helper. Assumed.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
const LAST_WAIT: std::time::Duration = std::time::Duration::from_secs(5);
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
    /// The wheel no longer turns by itself: it may be set up.
    pub ready: bool,
    /// Counts the wheels plugged in and out: at each the wheel is opened anew.
    pub arrivals: u32,
}

impl Command {
    /// Nothing asked for yet, of a wheel that is ready (`Ffb::start` begins with one that is not).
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
            ready: true,
            arrivals: 0,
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
        if !cmd.ready {
            // (What it was sent before counts for nothing: the whole set-up again.)
            *self = WriterCore { caps: self.caps, ..Default::default() };
            return Ok(StepOut { force: 0.0, testing: false, wrote: false });
        }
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

    /// Something was sent that must not stay in the wheel.
    pub fn is_set_up(&self) -> bool {
        self.sent_range.is_some() || self.spring_off.is_some()
    }
}

/// Leaves the wheel as a fresh one: no force, its whole range, its own centring spring on. Each is sent
/// whatever became of the others; the first error is returned.
pub fn leave(dev: &mut dyn FfbDevice) -> Result<(), String> {
    let caps = dev.caps();
    let mut done = dev.stop().map(|_| ());
    if caps.range {
        done = done.and(dev.set_range(LEFT_RANGE_DEG).map(|_| ()));
    }
    if caps.autocentre {
        done = done.and(dev.set_autocentre(true).map(|_| ()));
    }
    done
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
    /// The wheel was there as the game started.
    pub from_the_start: bool,
    /// When it was opened.
    pub opened: Option<Instant>,
}

struct Shared {
    cmd: Mutex<Command>,
    status: Mutex<Status>,
    /// Counts the ranges the wheel was given, each before it is sent.
    ranges: AtomicU32,
}

/// What a mutex holds, also after a panic with it locked: the commands and the status are
/// plain values, whole at any moment, and the wheel must be left clean all the same.
fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Handle to the writer thread; dropping it stops the force and restores the spring.
pub struct Ffb {
    shared: Arc<Shared>,
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    thread: Option<std::thread::JoinHandle<()>>,
}

/// Opens the wheel.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub type Opener = Box<dyn FnMut() -> Result<Box<dyn FfbDevice>, FindError> + Send>;

impl Ffb {
    /// The wheel of this family that is plugged in, now or later.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    pub fn start() -> Ffb {
        let mut finder = super::classic_hid::Finder::default();
        let open = move || finder.open().map(|d| Box::new(d) as Box<dyn FfbDevice>);
        Ffb::start_with(Box::new(open), helper::command)
    }

    #[cfg(any(target_arch = "wasm32", target_os = "ios"))]
    pub fn start() -> Ffb {
        Ffb { shared: Shared::new() }
    }

    /// `helper`: the command that starts the helper process.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    pub fn start_with(
        open: Opener,
        helper: impl Fn() -> std::io::Result<std::process::Command> + Send + 'static,
    ) -> Ffb {
        let shared = Shared::new();
        let s2 = shared.clone();
        let thread = std::thread::Builder::new()
            .name("ffb".into())
            .spawn(move || writer(s2, open, helper))
            .ok();
        Ffb { shared, thread }
    }

    pub fn send(&self, f: impl FnOnce(&mut Command)) {
        let mut c = held(&self.shared.cmd);
        f(&mut c);
        c.stamp = Instant::now();
    }

    pub fn status(&self) -> Status {
        held(&self.shared.status).clone()
    }

    /// How many ranges the wheel was given, the one about to be sent among them: the rim's reports may be in
    /// another scale from then on.
    pub fn ranges(&self) -> u32 {
        self.shared.ranges.load(Ordering::SeqCst)
    }

    pub fn shutdown(&mut self) {
        held(&self.shared.cmd).quit = true;
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
        {
            if let Some(t) = self.thread.take() {
                join_for(t, LAST_WAIT);
            }
        }
    }
}

/// Waits for `t` to end, for `most` at the longest.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
pub(super) fn join_for(t: std::thread::JoinHandle<()>, most: std::time::Duration) {
    let t0 = Instant::now();
    while !t.is_finished() {
        if t0.elapsed() > most {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let _ = t.join();
}

impl Shared {
    fn new() -> Arc<Shared> {
        Arc::new(Shared {
            cmd: Mutex::new(Command { ready: false, ..Command::idle() }),
            status: Mutex::new(Status::default()),
            ranges: AtomicU32::new(0),
        })
    }
}

impl Drop for Ffb {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// An open wheel on the writer thread.
#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
struct Open {
    dev: Box<dyn FfbDevice>,
    core: WriterCore,
    from_the_start: bool,
    /// It has a range command.
    takes_range: bool,
    /// Not before this (`AFTER_HELPER_S`).
    wait: Option<Instant>,
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
fn writer(
    sh: Arc<Shared>,
    mut find: Opener,
    helper: impl Fn() -> std::io::Result<std::process::Command>,
) {
    use std::time::Duration;
    let mut open: Option<Open> = None;
    let mut last_try: Option<Instant> = None;
    let mut arrivals = 0;
    let mut logged = String::new();
    let mut prev = Instant::now();
    // (Started at the first set-up; `None` inside: it could not be.)
    let mut help: Option<Option<Helper>> = None;
    // Something was sent that must not stay in the wheel, and it was not cleaned.
    let mut dirty = false;
    // The frame that told of an arrival still judged the wheel before it.
    let mut stale: Option<Instant> = None;
    let report = |f: &dyn Fn(&mut Status)| f(&mut held(&sh.status));
    loop {
        let mut cmd = *held(&sh.cmd);
        let now = Instant::now();
        let gap = (now - prev).as_secs_f32();
        let dt = gap.min(0.05);
        prev = now;
        if cmd.quit {
            if let Some(o) = open.as_mut().filter(|o| dirty || o.from_the_start) {
                match leave(&mut *o.dev) {
                    Ok(()) => dirty = false,
                    Err(e) => bevy::log::warn!("FFB: the wheel could not be left clean: {e}"),
                }
            }
            if let Some(h) = help.flatten() {
                h.done(!dirty);
            }
            return;
        }
        if cmd.arrivals != arrivals {
            // Another wheel, or the same one again: what is open is gone, or about to go.
            arrivals = cmd.arrivals;
            last_try = None;
            stale = Some(cmd.stamp);
            let dirty = std::mem::take(&mut dirty);
            if let Some(mut o) = open.take() {
                // (It may be another one that came or went, and this one still there.)
                if dirty {
                    // (`leave` sends one too.)
                    sh.ranges.fetch_add(o.takes_range as u32, Ordering::SeqCst);
                    let _ = leave(&mut *o.dev);
                }
                report(&|s| *s = Status { writes: s.writes, write_errors: s.write_errors, ..Status::default() });
            }
        }
        cmd.ready &= stale != Some(cmd.stamp);
        if open.is_none() && last_try.is_none_or(|t| now - t > Duration::from_secs(2)) {
            let from_the_start = last_try.is_none() && arrivals == 0;
            last_try = Some(now);
            match find() {
                Ok(mut dev) => {
                    let caps = dev.caps();
                    bevy::log::info!("FFB: opened {}", caps.description);
                    logged.clear();
                    if from_the_start {
                        // (An error shows again at the set-up.)
                        let _ = dev.stop();
                    }
                    report(&|s| {
                        s.device = Some((caps.key.clone(), caps.description.clone()));
                        s.peak_nm = caps.peak_nm;
                        s.last_error = None;
                        s.from_the_start = from_the_start;
                        s.opened = Some(now);
                    });
                    let takes_range = caps.range;
                    open = Some(Open { dev, core: WriterCore::default(), from_the_start, takes_range, wait: None });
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
                    report(&|s| s.last_error = Some(e.clone()));
                }
            }
        }
        if let Some(o) = open.as_mut() {
            let cleaned = help.iter().flatten().any(Helper::may_have_cleaned);
            if (gap > HELD_UP_S || cleaned) && o.core.is_set_up() {
                o.core = WriterCore::default();
                o.wait = Some(now + Duration::from_secs_f32(AFTER_HELPER_S));
            }
            let waits = o.wait.is_some_and(|t| now < t);
            // (Told before the wheel is sent anything.)
            dirty |= cmd.ready && !waits;
            if dirty && help.is_none() {
                let h = helper().and_then(Helper::start);
                if let Err(e) = &h {
                    bevy::log::warn!("FFB: no helper process ({e}): after a crash the wheel may keep its last force");
                }
                help = Some(h.ok());
            }
            if let Some(h) = help.iter().flatten().next() {
                h.alive(dirty);
            }
            if !waits {
                let age = (now - cmd.stamp).as_secs_f32();
                if o.takes_range && cmd.ready && o.core.sent_range != Some(cmd.range_deg) {
                    sh.ranges.fetch_add(1, Ordering::SeqCst);
                }
                let test_t = cmd.test.map(|t0| (now - t0).as_secs_f32());
                match o.core.step(dt, &cmd, age, test_t, &mut *o.dev) {
                    Ok(out) => report(&|s| {
                        s.force = out.force;
                        s.testing = out.testing;
                        if out.wrote {
                            s.writes += 1;
                        }
                    }),
                    Err(e) => {
                        bevy::log::warn!("FFB: write failed: {e}; reopening");
                        report(&|s| {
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
        } else if let Some(h) = help.iter().flatten().next() {
            h.alive(dirty);
        }
        std::thread::sleep(Duration::from_millis(if open.is_some() { 2 } else { 20 }));
    }
}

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

    /// A wheel that may still turn by itself is sent nothing; ready, it gets the whole set-up before any
    /// force, which grows from nothing; and the same again after each arrival.
    #[test]
    fn nothing_before_it_is_ready_then_the_whole_set_up() {
        let mut dev = Fake::new(2.3);
        let mut core = WriterCore::default();
        let not_yet = Command { ready: false, ..on(0.5) };
        for _ in 0..2 {
            dev.log.lock().unwrap().calls.clear();
            let f = run(&mut core, &mut dev, &not_yet, 500, 0.0);
            assert!(f.iter().all(|f| *f == 0.0));
            // (Nor the direction test.)
            core.step(0.002, &not_yet, 0.0, Some(0.5), &mut dev).unwrap();
            assert_eq!(dev.log.lock().unwrap().calls, []);
            assert!(!core.is_set_up());
            let f = run(&mut core, &mut dev, &on(0.5), 50, 0.0);
            assert_eq!(dev.log.lock().unwrap().calls[..2], [Call::Range(900), Call::Autocentre(false)]);
            assert!(f[0] < 0.01 && f[49] <= 0.5 * 0.1 + 1e-4, "{f:?}");
        }
    }

    /// The thread opens the wheel anew when one was plugged in or out, and one that was there at the
    /// start gets "no force" at once.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn every_arrival_is_opened_and_set_up_anew() {
        use std::time::Duration;
        let logs = Arc::new(Mutex::new(Vec::new()));
        let l = logs.clone();
        let open = move || {
            let dev = Fake::new(2.3);
            l.lock().unwrap().push(dev.log.clone());
            Ok(Box::new(dev) as Box<dyn FfbDevice>)
        };
        let no_helper = || Err(std::io::Error::other("none in this test"));
        let mut ffb = Ffb::start_with(Box::new(open), no_helper);
        let calls = |n: usize| {
            let l = logs.lock().unwrap();
            l.get(n).map(|x: &Arc<Mutex<crate::ffb::fake::Log>>| x.lock().unwrap().calls.clone())
        };
        let until = |what: &str, ok: &dyn Fn() -> bool| {
            let t0 = Instant::now();
            while !ok() {
                assert!(t0.elapsed() < Duration::from_secs(10), "{what}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        until("opened", &|| calls(0).is_some_and(|c| c == [Call::Stop]));
        assert!(ffb.status().from_the_start);
        ffb.send(|c| c.arrivals = 1);
        until("opened again", &|| calls(1).is_some());
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(calls(1).unwrap(), [], "this one may be turning by itself");
        assert!(!ffb.status().from_the_start);
        assert_eq!(ffb.ranges(), 0);
        ffb.send(|c| (c.ready, c.enabled) = (true, true));
        until("set up", &|| calls(1).unwrap().starts_with(&[Call::Range(900), Call::Autocentre(false)]));
        assert_eq!(ffb.ranges(), 1);
        // Left clean as another one comes: that is a range too.
        ffb.send(|c| (c.ready, c.arrivals) = (false, 2));
        until("opened once more", &|| calls(2).is_some());
        assert_eq!(ffb.ranges(), 2);
        ffb.shutdown();
        assert!(calls(1).unwrap().ends_with(&[Call::Stop, Call::Range(LEFT_RANGE_DEG), Call::Autocentre(true)]));
    }

    /// The game's reading of the wheels knows how many ranges were sent, and of none for a wheel that takes none.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn the_ranges_sent_are_counted_for_the_game() {
        use bevy::prelude::*;
        use std::time::Duration;
        for takes_it in [true, false] {
            let mut dev = Fake::new(2.3);
            dev.caps.range = takes_it;
            let log = dev.log.clone();
            let mut dev = Some(Box::new(dev) as Box<dyn FfbDevice>);
            let open = move || dev.take().ok_or(FindError::NotFound("only one".into()));
            let ffb = Ffb::start_with(Box::new(open), || Err(std::io::Error::other("none in this test")));
            ffb.send(|c| (c.ready, c.enabled) = (true, true));
            let t0 = std::time::Instant::now();
            while log.lock().unwrap().calls.len() < 10 {
                assert!(t0.elapsed() < Duration::from_secs(10));
                std::thread::sleep(Duration::from_millis(5));
            }
            let mut app = App::new();
            app.insert_resource(crate::ffb::FfbRes { ffb: Some(ffb), ..Default::default() })
                .init_resource::<crate::wheel::WheelState>()
                .init_resource::<Time>()
                .add_message::<bevy::input::gamepad::GamepadConnectionEvent>()
                .add_message::<bevy::input::gamepad::RawGamepadAxisChangedEvent>()
                .add_message::<bevy::input::gamepad::RawGamepadButtonChangedEvent>()
                .add_systems(Update, crate::wheel::track_raw);
            app.update();
            let ranges = app.world().resource::<crate::wheel::WheelState>().ranges;
            // (More than one if this machine held the writer up.)
            assert_eq!(ranges > 0, takes_it);
        }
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
        // Quit (the thread calls the same function): stop, the whole range, the spring back on.
        leave(&mut dev).unwrap();
        let calls = dev.log.lock().unwrap().calls.clone();
        assert_eq!(
            calls[calls.len() - 3..],
            [Call::Stop, Call::Range(LEFT_RANGE_DEG), Call::Autocentre(true)]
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
