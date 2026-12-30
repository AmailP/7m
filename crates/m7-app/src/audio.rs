//! Synthesised engine note: a streaming audio source whose pitch follows the firing
//! frequency of the engine (from its firing angles: rpm / 30 for the four-cylinders, rpm /
//! 60 for the city car's twin whose pistons rise together) and whose loudness and edge
//! follow throttle. A gearbox without synchromesh adds the rattle of clashing dogs.
//! A second source synthesises tyre scrub / squeal / wheelspin per axle from the slip
//! telemetry, a third the ground under each wheel (its rolling noise, stones, clods,
//! spray and mud). Parameters cross to the audio thread through atomics.

mod turbo;

use crate::SimRes;
use bevy::audio::{AddAudioSource, ChannelCount, SampleRate, Source};
use bevy::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub struct EngineAudioPlugin;

impl Plugin for EngineAudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<EngineSound>()
            .add_audio_source::<TyreSound>()
            .add_audio_source::<GroundSound>()
            .add_systems(Startup, start)
            .add_systems(Update, feed.in_set(crate::Stage::View));
    }
}

#[derive(Default)]
pub struct EngineParams {
    rpm: AtomicU32,
    load: AtomicU32,
    volume: AtomicU32,
    /// The car's engine note (`cars::EngineVoice`): the weights of the firing order, twice
    /// and three times it and the half order, the hardening with load, the hiss, the
    /// exhaust pulse; then the firing order itself (`firing_order`).
    voice: [AtomicU32; 8],
    /// Gears grinding: level 0..1 and dog impacts per second.
    grind: [AtomicU32; 2],
    /// What is heard of the turbocharger (`turbo::heard`): all zero without one.
    turbo: [AtomicU32; turbo::PARTS],
}

/// What the engine is doing when it is heard: engine [rpm], throttle 0..1, the turbocharger's rotor [rpm] and the pressure
/// before the throttle above the ambient [Pa].
struct Running {
    rpm: f64,
    throttle: f64,
    rotor: f64,
    boost: f64,
}

impl Running {
    fn live(t: &m7_physics::car::Telemetry) -> Running {
        Running { rpm: t.rpm, throttle: t.throttle_actual, rotor: t.turbo_rpm, boost: t.boost }
    }

    fn replayed(x: &[f32; crate::rewind::NCH]) -> Running {
        use crate::rewind::ch;
        Running { rpm: x[ch::RPM].into(), throttle: x[ch::THR_ACTUAL].into(), rotor: x[ch::TURBO].into(), boost: x[ch::BOOST].into() }
    }
}

/// Store the engine's note for the audio thread: the car's voice at what its engine is doing.
fn store_engine(to: &EngineParams, car: &crate::sim::SimCar, now: &Running) {
    let load = now.throttle.clamp(0.0, 1.0);
    store(&to.rpm, now.rpm as f32);
    store(&to.load, load as f32);
    let voice = car.kind.voice();
    let engine = &car.car.params().engine;
    let w = [
        voice.orders[0],
        voice.orders[1],
        voice.orders[2],
        voice.orders[3],
        voice.edge,
        voice.hiss,
        voice.pulse,
        firing_order(&engine.firing_deg),
    ];
    for (a, x) in to.voice.iter().zip(w) {
        store(a, x);
    }
    turbo::store_parts(&to.turbo, turbo::heard(engine, &voice.turbo, now.rpm, load, now.rotor, now.boost));
}

fn store(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Ordering::Relaxed);
}
fn load(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Ordering::Relaxed))
}

#[derive(Asset, TypePath)]
pub struct EngineSound {
    params: Arc<EngineParams>,
}

#[derive(Resource)]
pub struct EngineAudio {
    pub params: Arc<EngineParams>,
    pub muted: bool,
}

pub struct EngineDecoder {
    params: Arc<EngineParams>,
    sample_rate: u32,
    phase: f32,
    rpm: f32,
    load: f32,
    vol: f32,
    noise: u32,
    lp: f32,
    counter: u32,
    target: (f32, f32, f32),
    voice: [f32; 8],
    grind: [f32; 2],
    grind_level: f32,
    grind_phase: f32,
    turbo: turbo::TurboDecoder,
}

/// The firing order of an engine in crank orders, from its firing angles over the 720
/// degree cycle: the lowest harmonic of the cycle that the train of firings is strong in
/// (2 for a four firing every 180 degrees, 1 for a twin firing every 360, 0.5 for a single
/// or a twin firing unevenly).
pub fn firing_order(firing_deg: &[f64]) -> f32 {
    let n = firing_deg.len().max(1) as f64;
    for k in 1..=16 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for a in firing_deg {
            let ph = (k as f64 * a / 720.0) * std::f64::consts::TAU;
            re += ph.cos();
            im += ph.sin();
        }
        if re.hypot(im) / n > 0.5 {
            return k as f32 * 0.5;
        }
    }
    0.5
}

/// The exhaust's ring after each firing [Hz] (`cars::EngineVoice::pulse`).
const PULSE_RING_HZ: f32 = 185.0;

impl Iterator for EngineDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.counter == 0 {
            self.target = (
                load(&self.params.rpm),
                load(&self.params.load),
                load(&self.params.volume),
            );
            self.voice = std::array::from_fn(|i| load(&self.params.voice[i]));
            self.grind = std::array::from_fn(|i| load(&self.params.grind[i]));
            self.turbo.read(&self.params.turbo);
        }
        self.counter = (self.counter + 1) % 64;
        // Smooth parameter changes (no zipper noise).
        let k = 0.002;
        self.rpm += (self.target.0 - self.rpm) * k;
        self.load += (self.target.1 - self.load) * k;
        self.vol += (self.target.2 - self.vol) * k;

        // Half-order phase (one crank revolution = 2 firings for a 4-cyl 4-stroke; the
        // half-order adds the lumpy burble).
        let f_crank = (self.rpm.max(300.0)) / 60.0;
        self.phase = (self.phase + f_crank / self.sample_rate as f32) % 2.0;
        let p = self.phase * std::f32::consts::PI;
        let fire = 2.0 * p; // one turn of the crank
        let w = &self.voice;
        // The firing order (2 for the fours: the 2nd, 4th and 6th orders of the crank; 1
        // for the city car's twin) and its harmonics.
        let o = w[7];
        let mut s = w[0] * (o * fire).sin()
            + w[1] * ((2.0 * o) * fire).sin()
            + w[2] * ((3.0 * o) * fire).sin()
            + w[3] * p.sin();
        if w[6] != 0.0 {
            // Each firing rings the exhaust and dies away before the next: single beats
            // at idle, a thrum as they close up.
            let since = (o * self.phase).fract();
            let t = since / (o * f_crank);
            s += w[6] * (-5.0 * since).exp() * (std::f32::consts::TAU * PULSE_RING_HZ * t).sin();
        }
        // Harder edge with load: soft clip.
        let drive = 1.0 + w[4] * self.load;
        s = (s * drive).tanh() / drive.tanh();
        let (mut s, blown) = self.turbo.next(s);
        // Intake/exhaust hiss with throttle.
        self.noise = self.noise.wrapping_mul(1664525).wrapping_add(1013904223);
        let n = (self.noise >> 9) as f32 / (1u32 << 23) as f32 - 1.0;
        self.lp += (n - self.lp) * 0.15;
        s += self.lp * w[5] * self.load;
        let out = s * self.vol * (0.35 + 0.65 * self.load) + blown * self.vol;
        // Dogs clashing: a burst of noise at each impact.
        self.grind_level += (self.grind[0] - self.grind_level) * 0.01;
        if self.grind_level < 1e-4 {
            return Some(out);
        }
        self.grind_phase = (self.grind_phase + self.grind[1].clamp(20.0, 2000.0) / self.sample_rate as f32).fract();
        Some(out + 0.22 * self.grind_level * (-6.0 * self.grind_phase).exp() * n)
    }
}

impl Source for EngineDecoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(1).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(self.sample_rate).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Decodable for EngineSound {
    type Decoder = EngineDecoder;

    fn decoder(&self) -> Self::Decoder {
        EngineDecoder {
            params: self.params.clone(),
            sample_rate: 44_100,
            phase: 0.0,
            rpm: 900.0,
            load: 0.0,
            vol: 0.0,
            noise: 1,
            lp: 0.0,
            counter: 0,
            target: (900.0, 0.0, 0.0),
            voice: [0.0; 8],
            grind: [0.0; 2],
            grind_level: 0.0,
            grind_phase: 0.0,
            turbo: turbo::TurboDecoder::new(44_100.0),
        }
    }
}

// ---- Tyre noise ------------------------------------------------------------------------
//
// What a driver hears from the tyres: nothing in normal driving, a broadband "scrub" as the
// combined slip nears the tyre's peak, and a tonal squeal / howl once it passes the peak.
// Wheelspin is a rougher, lower, chattering roar instead of a squeal. Front and rear are
// separate voices: the front sits higher in pitch and centred, the rear lower and spread
// across both channels (decorrelated noise), so "the rear has let go" is audible on its own.

/// Slip angle at the tyre's lateral force peak [rad] (about 8 deg).
pub const ALPHA_PEAK: f32 = 8.0 * std::f32::consts::PI / 180.0;
/// Slip ratio at the longitudinal force peak.
pub const KAPPA_PEAK: f32 = 0.1;
/// Combined slip (1 = at the peak) where the scrub starts / is full.
const SCRUB_FROM: f32 = 0.55;
const SCRUB_FULL: f32 = 1.0;
/// Combined slip where the squeal starts / is full.
const SQUEAL_FROM: f32 = 0.95;
const SQUEAL_FULL: f32 = 1.6;
/// Sliding speed at the contact patch where the noise starts / is full [m/s].
const SLIDE_FROM: f32 = 1.0;
const SLIDE_FULL: f32 = 2.2;
/// Master level of the tyre voices (engine is 0.18).
const TYRE_VOLUME: f32 = 0.22;

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One axle's tyre noise: component intensities 0..1 and the sliding speed [m/s].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AxleVoice {
    pub scrub: f32,
    pub squeal: f32,
    pub spin: f32,
    pub slide: f32,
}

/// One wheel's state for the tyre noise.
#[derive(Clone, Copy, Debug)]
pub struct WheelSlip {
    /// Slip angle [rad].
    pub alpha: f32,
    /// Slip ratio (positive = driving / wheelspin).
    pub kappa: f32,
    /// Vertical load [N].
    pub fz: f32,
    /// The share of the rubber's own noise on the ground under the wheel (1 on asphalt,
    /// 0 on loose or soft ground: `feel::Mix::rubber`).
    pub rubber: f32,
}

impl Default for WheelSlip {
    fn default() -> Self {
        WheelSlip {
            alpha: 0.0,
            kappa: 0.0,
            fz: 0.0,
            rubber: 1.0,
        }
    }
}

/// Combined slip normalised to the tyre's peak (1 = at the peak).
pub fn combined_slip(alpha: f32, kappa: f32) -> f32 {
    ((alpha / ALPHA_PEAK).powi(2) + (kappa / KAPPA_PEAK).powi(2)).sqrt()
}

/// Sliding speed of the contact patch [m/s] for a wheel moving at `v` (same kinematic
/// definitions as the tyre model: v_sy = v sin(alpha), v_sx = kappa v cos(alpha)).
pub fn slide_speed(alpha: f32, kappa: f32, v: f32) -> f32 {
    let (s, c) = alpha.sin_cos();
    v.abs() * (s * s + (kappa * c) * (kappa * c)).sqrt()
}

/// Slip -> noise for one axle. `v` is the car's horizontal speed [m/s], `fz_nom` the
/// nominal wheel load [N] (a lightly loaded wheel is quieter, an unloaded one silent).
pub fn axle_voice(wheels: [WheelSlip; 2], v: f32, fz_nom: f32) -> AxleVoice {
    let mut out = AxleVoice::default();
    for w in wheels {
        if !(w.alpha.is_finite() && w.kappa.is_finite() && w.fz.is_finite()) || !(w.rubber > 0.0) {
            continue;
        }
        let s = combined_slip(w.alpha, w.kappa);
        let slide = slide_speed(w.alpha, w.kappa, v);
        let gate = smoothstep(SLIDE_FROM, SLIDE_FULL, slide);
        let load = (w.fz / fz_nom.max(1.0)).clamp(0.0, 1.5);
        let onset = smoothstep(SCRUB_FROM, SCRUB_FULL, s);
        let over = smoothstep(SQUEAL_FROM, SQUEAL_FULL, s);
        // Share of the slip that is wheelspin (driving), not sliding sideways or locking.
        let (a, k) = ((w.alpha / ALPHA_PEAK).abs(), (w.kappa / KAPPA_PEAK).abs());
        let spin_share = if w.kappa > 0.0 && a + k > 1e-6 {
            k / (a + k)
        } else {
            0.0
        };
        // (On asphalt `rubber` is exactly 1: the voice is what it always was.)
        let g = 0.5 * load * gate * w.rubber.min(1.0);
        out.scrub += g * onset * (1.0 - 0.6 * over);
        out.squeal += g * over * (1.0 - spin_share);
        out.spin += g * over * spin_share;
        if gate > 0.0 {
            out.slide = out.slide.max(slide);
        }
    }
    out.scrub = out.scrub.clamp(0.0, 1.0);
    out.squeal = out.squeal.clamp(0.0, 1.0);
    out.spin = out.spin.clamp(0.0, 1.0);
    out
}

/// Atomics for the two axle voices (front, rear) and the master volume.
#[derive(Default)]
pub struct TyreAudioParams {
    axle: [[AtomicU32; 4]; 2],
    volume: AtomicU32,
}

#[derive(Asset, TypePath)]
pub struct TyreSound {
    params: Arc<TyreAudioParams>,
}

#[derive(Resource)]
pub struct TyreAudio {
    pub params: Arc<TyreAudioParams>,
}

/// Chamberlin state-variable band-pass (cheap, stable for fc well below fs / 6).
#[derive(Clone, Copy, Default)]
struct Svf {
    low: f32,
    band: f32,
}

impl Svf {
    /// `f` = 2 sin(pi fc / fs), `q` = 1 / Q. Returns the band-pass output scaled to unit
    /// peak gain.
    fn bp(&mut self, x: f32, f: f32, q: f32) -> f32 {
        self.low += f * self.band;
        let high = x - self.low - q * self.band;
        self.band += f * high;
        self.band * q
    }
}

struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> f32 {
        // Uniform in [-1, 1).
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
}

/// Per-axle synthesis state. Channel-dependent parts (noise and its filters) come twice
/// so the rear voice can be decorrelated between left and right.
struct Voice {
    /// Smoothed scrub, squeal, spin, slide.
    p: [f32; 4],
    noise: [Lcg; 2],
    scrub: [Svf; 2],
    squeal: [Svf; 2],
    spin: [Svf; 2],
    /// Slow wobble of the squeal pitch (low-passed noise).
    wobble: f32,
    tone_phase: f32,
    chatter_phase: f32,
    /// Squeal band centre at zero sliding speed [Hz], scrub band centre [Hz], spin band [Hz].
    squeal_hz: f32,
    scrub_hz: f32,
    spin_hz: f32,
    /// 0 = mono (both channels the same noise), 1 = fully decorrelated.
    spread: f32,
    /// Output gain (the lower rear bands come out quieter from white noise).
    gain: f32,
}

impl Voice {
    fn new(
        seed: u32,
        squeal_hz: f32,
        scrub_hz: f32,
        spin_hz: f32,
        spread: f32,
        gain: f32,
    ) -> Voice {
        Voice {
            p: [0.0; 4],
            noise: [Lcg(seed), Lcg(seed.wrapping_mul(7919).wrapping_add(17))],
            scrub: [Svf::default(); 2],
            squeal: [Svf::default(); 2],
            spin: [Svf::default(); 2],
            wobble: 0.0,
            tone_phase: 0.0,
            chatter_phase: 0.0,
            squeal_hz,
            scrub_hz,
            spin_hz,
            spread,
            gain,
        }
    }

    /// One stereo frame. `target` = (scrub, squeal, spin, slide).
    fn frame(&mut self, target: &[f32; 4], fs: f32) -> [f32; 2] {
        // ~10 ms parameter smoothing: no clicks or zipper noise.
        for (p, t) in self.p.iter_mut().zip(target) {
            *p += (t - *p) * 0.0025;
        }
        let [scrub, squeal, spin, slide] = self.p;
        if scrub + squeal + spin < 1e-4 {
            // Silent: let the filters ring down to zero cheaply.
            for c in 0..2 {
                self.scrub[c] = Svf::default();
                self.squeal[c] = Svf::default();
                self.spin[c] = Svf::default();
            }
            return [0.0, 0.0];
        }
        let pi = std::f32::consts::PI;
        let tau = std::f32::consts::TAU;
        let sl = slide.clamp(0.0, 30.0);
        // Pitch rises with sliding speed (a faster slide howls higher), plus a slow wobble.
        let n0 = self.noise[0].next();
        self.wobble += (n0 - self.wobble) * 0.0008;
        let f_sq = self.squeal_hz * (1.0 + 0.018 * sl) * (1.0 + 0.6 * self.wobble);
        let f_sc = self.scrub_hz * (1.0 + 0.05 * sl);
        let f_sp = self.spin_hz * (1.0 + 0.03 * sl);
        let k_sq = 2.0 * (pi * f_sq.min(fs / 8.0) / fs).sin();
        let k_sc = 2.0 * (pi * f_sc.min(fs / 8.0) / fs).sin();
        let k_sp = 2.0 * (pi * f_sp.min(fs / 8.0) / fs).sin();
        self.tone_phase = (self.tone_phase + f_sq / fs).fract();
        // Stick-slip chatter of a spinning tyre: amplitude modulation at 15-40 Hz.
        self.chatter_phase = (self.chatter_phase + (15.0 + 1.2 * sl).min(40.0) / fs).fract();
        let chatter = 0.5 + 0.5 * (tau * self.chatter_phase).sin();
        let tone = (tau * self.tone_phase).sin();
        let mut out = [0.0; 2];
        for (c, o) in out.iter_mut().enumerate() {
            let own = if c == 0 { n0 } else { self.noise[1].next() };
            let n = own * self.spread + n0 * (1.0 - self.spread);
            // Gains below bring each component to roughly the same loudness at full
            // intensity (white noise through a unit-peak band-pass loses a lot).
            let s_scrub = self.scrub[c].bp(n, k_sc, 0.9) * 2.2;
            let s_squeal = self.squeal[c].bp(n, k_sq, 0.05) * 9.0;
            let s_spin = self.spin[c].bp(n, k_sp, 0.3) * 6.0 * (0.35 + 0.65 * chatter);
            // The squeal is a resonant noise band with a pure tone under it (the howl).
            let sq = (s_squeal + 0.25 * tone * (1.0 + 30.0 * self.wobble).clamp(0.5, 1.5))
                .clamp(-1.5, 1.5);
            *o = self.gain * (scrub * s_scrub + squeal * sq + spin * s_spin);
        }
        out
    }
}

pub struct TyreDecoder {
    params: Arc<TyreAudioParams>,
    sample_rate: u32,
    voices: [Voice; 2],
    targets: [[f32; 4]; 2],
    vol: f32,
    vol_target: f32,
    counter: u32,
    /// Right channel of the current frame (samples are interleaved L, R).
    pending: Option<f32>,
}

impl Iterator for TyreDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if let Some(r) = self.pending.take() {
            return Some(r);
        }
        if self.counter == 0 {
            for (a, t) in self.targets.iter_mut().enumerate() {
                for (i, x) in t.iter_mut().enumerate() {
                    *x = load(&self.params.axle[a][i]);
                }
            }
            self.vol_target = load(&self.params.volume);
        }
        self.counter = (self.counter + 1) % 64;
        self.vol += (self.vol_target - self.vol) * 0.002;
        let fs = self.sample_rate as f32;
        let f = self.voices[0].frame(&self.targets[0], fs);
        let r = self.voices[1].frame(&self.targets[1], fs);
        let l = ((f[0] + r[0]) * self.vol).clamp(-1.0, 1.0);
        let rr = ((f[1] + r[1]) * self.vol).clamp(-1.0, 1.0);
        self.pending = Some(rr);
        Some(l)
    }
}

impl Source for TyreDecoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(self.sample_rate).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Decodable for TyreSound {
    type Decoder = TyreDecoder;

    fn decoder(&self) -> Self::Decoder {
        TyreDecoder {
            params: self.params.clone(),
            sample_rate: 44_100,
            // Front: higher squeal, centred. Rear: lower, spread across the channels.
            voices: [
                Voice::new(12345, 1250.0, 520.0, 700.0, 0.0, 1.0),
                Voice::new(67891, 820.0, 380.0, 430.0, 0.7, 1.2),
            ],
            targets: [[0.0; 4]; 2],
            vol: 0.0,
            vol_target: 0.0,
            counter: 0,
            pending: None,
        }
    }
}

// ---- Ground noise ----------------------------------------------------------------------
//
// What the wheels' contact with the ground sounds like, on every kind of ground, asphalt
// included (the rubber's squeal and scrub are the tyre voices above, unchanged). Each
// wheel has its own voice (left wheels to the left, right to the right), synthesised from
// noise and damped bursts (no recordings), in six layers:
//
// - bed: the rolling noise every tyre makes on every ground, the bulk of what is heard
//   from the road in a car. Noise shaped to a broad hump (a band-pass of Q 0.8 after a
//   low-pass at 2.2 times its centre): no tone, no hiss above it. Its centre and level
//   depend on the ground (`RECIPE`), it falls lower as the wheel sinks in, and it grows as
//   30 log10 of the speed: amplitude as speed^1.5, silent at a standstill (estimate:
//   close-proximity and coast-by measurements of passenger-car tyres give 25-40 log10 of
//   speed, spectra peaking near 0.8-1.25 kHz on dense asphalt).
// - tick: the crunch of the stones of gravel, ballast and grit under the tread, a dense
//   stream of overlapping grains (four per wheel, the quietest making way for the next
//   stone; each with its own noise). Each stone is a burst of noise dying in 0.4-1 ms
//   (twice that on coarse stone) through a band-pass of its own, Q about 0.7-1.4,
//   centred anywhere in 350-2000 Hz (log-uniform; 40 % lower on coarse stone; lower when
//   slow, 0.75 of it standing, 1.15 at 75 km/h and over), then a low-pass at 3.5 kHz:
//   crackle with no pitch, its power mostly at 0.25-2 kHz and falling about 10 dB an
//   octave above. Loudness from stone to stone is roughly log-normal (sigma 1.1, cut at
//   21 dB over the median): most grains are small, about one in ninety reaches that cut.
//   Stones come in patches: the rate jumps to a new value between 0.4 and 1.6 of its
//   mean about 8 times a second. 100 stones a metre of tread travel, rolling or sliding
//   (estimate: 5-20 mm stones under a tread 100-150 mm wide and long, a new row of them
//   every 10 mm or so, not all of them heard), at most 6000 a second. Energy per stone
//   as the speed squared, stones per second as the speed: power as speed cubed, the
//   bed's law. The band, the decay, the loudness spread, the patches and the density are
//   estimates after listening to a reference recording of a car on gravel (the owner's,
//   not in the repository): coarse figures read off it, not a fit to it. The crunch has
//   a soft limit of its own, at 4 (the other layers share one at 1.5), so the loud
//   stones keep their edge.
// - knock: stones and clods thrown against the floor and the wheel arch. Damped bursts of
//   noise (8-20 ms) through a band-pass of Q 1.7 at 150-400 Hz: the thump of a panel, not
//   a ring. 0.15 a metre rolled and 3 a metre slid (estimates: a stone big enough to be
//   heard every few metres when rolling; a slipping tyre throws them).
// - spray: sand and mud thrown by a slipping tyre. Low-passed noise (below 2.5 times the
//   bed's centre, under 1 kHz), its level wandering between half and one and a half
//   (streams of grains: a new random level about 15 times a second, eased over 20 ms).
//   Driven by the sliding speed only where the slip is a real share of the wheel's
//   motion (the sliding speed over rolling plus sliding plus 0.5 m/s, rising from 15 to
//   50 %), as the sliding speed^1.5 up to 20 m/s (the mass thrown grows with the sliding
//   speed, its energy with its square: power as its cube), half of it on firm ground and
//   all of it sunk 6 cm in (more loose material in the way). All estimates.
// - suck: wet ground letting go of the tread. Irregular bursts of noise through a
//   band-pass of Q 1.4 at 100-400 Hz, half a slap (1 ms attack) and half a suck (12 ms
//   attack), each dying in 20-80 ms at random, coming in clusters (an event makes the next
//   five times likelier for about 0.1 s); no glide, no tone. 0.8 a metre rolled and 2 a
//   metre slid, at most 12 a second before clustering (estimates). Louder as the wheel
//   sinks in.
// - drum: the rumble of rough ground and ruts through the wheel into the body. Noise
//   through a low-pass at 55 Hz (Q 1.7: a gentle peak there), from the wheel's
//   vertical travel off the asphalt and the rolling of rough rigid ground (rock,
//   ballast).
// - setts: the rumble of a paving in stone setts. The tyre meets a joint every pitch of
//   the stones (`m7_scene::setts::PITCH`, 0.10 m), so the rumble sits at the rolling speed
//   over the pitch: 83 Hz at 30 km/h, 139 Hz at 50 km/h (derived). Noise through a
//   band-pass there, as wide as a quarter of its centre (an estimate: the stones are cut
//   to different lengths and the fans' rows cross the wheel's path at every angle, so it
//   is a band, not a tone). Its level is an estimate set without a reference recording.
//
// Levels: each layer's synthesis is normalised so it alone at intensity 1 has the same
// loudness (`ground_layers_bounded_and_balanced`); the ground's recipe and the speed laws
// set the intensities. How loud the grounds are against each other comes from published
// comparisons of road surfaces, in dB(A) at the same speed (estimates, ±2 dB: loose
// gravel about 6 dB above dense asphalt, ballast and rock a little less; grass, sand and
// mud quieter, their noise low and dull). How loud it all is against the engine was set
// by measurement in the sound lab (`sound_lab.rs`, `GROUND_VOLUME`): the bed on asphalt
// about 3 dB(A) under the hatchback 4x4's engine at a steady 50 km/h (period road tests
// of small cars put tyre and engine noise about level at 50-60 km/h; a mix choice, as
// heard through the game's engine voice, which is itself synthesised).

use crate::feel::{Feel, Mix, FEELS};

/// The ground voice's layers.
pub const BED: usize = 0;
pub const TICK: usize = 1;
pub const KNOCK: usize = 2;
pub const SPRAY: usize = 3;
pub const SUCK: usize = 4;
pub const DRUM: usize = 5;
pub const SETT: usize = 6;
pub const LAYERS: usize = 7;
/// Per-wheel parameters sent to the audio thread: the layers, then the rolling speed
/// [m/s], the sliding speed [m/s], the coarseness of the stones (0 fine gravel, 1 ballast
/// and rock) and the bed's centre [Hz].
const GROUND_PARAMS: usize = LAYERS + 4;
/// Master level of the ground voices: the bed on asphalt about 3 dB(A) under the
/// hatchback 4x4's engine at a steady 50 km/h (a mix level, measured in the sound lab's
/// `ground_vs_engine`; see the section's head).
const GROUND_VOLUME: f32 = 0.12;

/// One kind of ground's voice: the bed's level (amplitude, against asphalt's) and centre,
/// and the weights of the other layers (0..1).
struct Recipe {
    bed: f32,
    bed_hz: f32,
    tick: f32,
    knock: f32,
    spray: f32,
    suck: f32,
    drum: f32,
    sett: f32,
}

/// Per kind of ground (`Feel` order). The bed levels are amplitudes set so that, with
/// the other layers rolling, each ground lands at its dB(A) against asphalt at 50 km/h
/// (see the section's head; measured in `ground_levels`, all within 1 dB except mud,
/// which misses: -5.3 against -3 on firm ground, reaching its level only sunk in, where
/// the suck grows); centres and weights are estimates by kind of ground, from the size
/// of what is under the tyre. A weight above 1 (gravel's crunch) reaches the
/// intensities' ceiling of 1 only above about 32 m/s of rolling and sliding together at
/// the nominal load (26 m/s at the most load counted, 1.5 times it); above that it stops
/// growing with the speed.
const RECIPE: [Recipe; FEELS] = [
    // Rubber (asphalt, concrete): the tyre's rolling noise, 0 dB(A) (estimate: dense
    // asphalt, close-proximity spectra peaking near 1 kHz).
    Recipe {
        bed: 1.0,
        bed_hz: 900.0,
        tick: 0.0,
        knock: 0.0,
        spray: 0.0,
        suck: 0.0,
        drum: 0.0,
        sett: 0.0,
    },
    // Rock: rough and hard, +4 dB(A) (estimate: like a coarse chip seal), a little grit,
    // a drumming roll.
    Recipe {
        bed: 1.75,
        bed_hz: 700.0,
        tick: 0.35,
        knock: 0.3,
        spray: 0.0,
        suck: 0.0,
        drum: 0.8,
        sett: 0.0,
    },
    // Ballast: loose coarse stone, +5 dB(A) (estimate), coarse ticks, thrown stones.
    Recipe {
        bed: 1.45,
        bed_hz: 650.0,
        tick: 0.8,
        knock: 0.8,
        spray: 0.0,
        suck: 0.0,
        drum: 0.3,
        sett: 0.0,
    },
    // Gravel: +6 dB(A) (estimate: unbound gravel roads against dense asphalt, in-car and
    // coast-by comparisons give +5-10 dB(A)), the stones' crunch above all, over a bed
    // duller than asphalt's (estimate after listening to a reference recording: its
    // power sits at 0.25-2 kHz, highest near 0.5-1 kHz).
    Recipe {
        bed: 1.1,
        bed_hz: 550.0,
        tick: 1.25,
        knock: 0.6,
        spray: 0.0,
        suck: 0.0,
        drum: 0.0,
        sett: 0.0,
    },
    // Grass: -6 dB(A) (estimate: a soft, damping surface; the noise a low rumble near
    // 250 Hz), soft clods, torn turf when spinning.
    Recipe {
        bed: 1.95,
        bed_hz: 250.0,
        tick: 0.0,
        knock: 0.25,
        spray: 0.25,
        suck: 0.0,
        drum: 0.0,
        sett: 0.0,
    },
    // Earth: -2 dB(A) (estimate), a duller bed near 400 Hz, a little grit, clods.
    Recipe {
        bed: 1.65,
        bed_hz: 400.0,
        tick: 0.18,
        knock: 0.4,
        spray: 0.4,
        suck: 0.0,
        drum: 0.0,
        sett: 0.0,
    },
    // Clay: -3 dB(A) (estimate), dull, clods, a little suck.
    Recipe {
        bed: 1.65,
        bed_hz: 320.0,
        tick: 0.0,
        knock: 0.4,
        spray: 0.4,
        suck: 0.35,
        drum: 0.0,
        sett: 0.0,
    },
    // Dry sand: -6 dB(A) (estimate: loose sand deadens rolling noise; it is heard when it
    // is thrown), a low bed near 300 Hz.
    Recipe {
        bed: 1.55,
        bed_hz: 300.0,
        tick: 0.0,
        knock: 0.1,
        spray: 1.0,
        suck: 0.0,
        drum: 0.0,
        sett: 0.0,
    },
    // Wet sand: -6 dB(A) (estimate), lower, a softer spray, a little suck.
    Recipe {
        bed: 1.6,
        bed_hz: 260.0,
        tick: 0.0,
        knock: 0.1,
        spray: 0.6,
        suck: 0.2,
        drum: 0.0,
        sett: 0.0,
    },
    // Mud: -3 dB(A) (estimate), low and thick, the suck above all.
    Recipe {
        bed: 1.8,
        bed_hz: 220.0,
        tick: 0.0,
        knock: 0.2,
        spray: 0.8,
        suck: 1.0,
        drum: 0.0,
        sett: 0.0,
    },
    // Setts: the tyre's rolling noise on uneven stone paving, +6 dB(A) (estimate: the
    // surface correction of a road traffic noise guideline for uneven sett paving at
    // 50 km/h and above, +3 at 30 km/h, as remembered and not checked against its text;
    // this bed grows with speed as asphalt's does, so it is 3 dB over that at 30 km/h;
    // measured +5.5 in `ground_levels`), a little duller than asphalt's
    // (estimate), and the stones' rumble, as strong as the bed before the ear's weighting
    // (15 dB(A) under asphalt's bed alone at 50 km/h; an estimate, not yet judged by ear).
    Recipe {
        bed: 2.0,
        bed_hz: 800.0,
        tick: 0.0,
        knock: 0.0,
        spray: 0.0,
        suck: 0.0,
        drum: 0.0,
        sett: 1.0,
    },
];

/// Speed [m/s] at which the laws reach full scale (estimate: about the cars' top speed;
/// faster than this the levels stop growing).
const V_FULL: f32 = 40.0;
/// The bed's intensity at `V_FULL` on asphalt (a scale: the loudest kind's bed, about
/// twice asphalt's in amplitude, stays under 1).
const BED_LEVEL: f32 = 0.5;

/// One wheel's state for the ground noise.
#[derive(Clone, Copy, Debug, Default)]
pub struct WheelGround {
    /// The ground under it (crossfaded).
    pub mix: Mix,
    /// Rolling speed [m/s] and the contact patch's sliding speed [m/s].
    pub v: f32,
    pub slide: f32,
    /// Load over the nominal wheel load (0 off the ground).
    pub load: f32,
    /// Sinkage [m] (0 on rigid ground).
    pub sink: f32,
    /// The wheel's vertical travel speed, smoothed [m/s] (bumps, ruts).
    pub bump: f32,
}

/// Wheel state -> layer intensities (each 0..1).
pub fn ground_voice(w: &WheelGround) -> [f32; LAYERS] {
    let mut out = [0.0; LAYERS];
    let fin = |x: f32| if x.is_finite() { x } else { 0.0 };
    let (v, slide, sink, bump) = (
        fin(w.v).abs().min(V_FULL),
        fin(w.slide).abs().min(V_FULL),
        fin(w.sink).max(0.0),
        fin(w.bump).abs(),
    );
    let load = fin(w.load).clamp(0.0, 1.5);
    if load <= 0.0 {
        return out;
    }
    // Noise grows slowly with the load: amplitude as its square root, 3 dB per doubling
    // (estimate); the drumming of the wheel's travel below grows with it directly.
    let l = load.sqrt();
    // The laws (see the section's head): rolling noise as speed^1.5; stones and clods by
    // the speed they meet the tyre (their rate grows with it in the voice); spray where
    // the slip is a real share of the speed, as the sliding speed^1.5.
    let roll = (v / V_FULL).powf(1.5);
    let meet = (v + slide).min(V_FULL) / V_FULL;
    let share = slide / (v + slide + 0.5);
    let deep = (sink / 0.06).min(1.0);
    let spray =
        smoothstep(0.15, 0.5, share) * (slide / 20.0).min(1.0).powf(1.5) * (0.5 + 0.5 * deep);
    let suck = (0.3 + 0.7 * deep) * smoothstep(0.1, 1.5, v + slide) * meet;
    for (f, wt) in w.mix.w.iter().enumerate() {
        if *wt <= 0.0 {
            continue;
        }
        let r = &RECIPE[f];
        out[BED] += wt * BED_LEVEL * r.bed * roll;
        out[TICK] += wt * r.tick * meet;
        out[KNOCK] += wt * r.knock * meet;
        out[SPRAY] += wt * r.spray * spray;
        out[SUCK] += wt * r.suck * suck;
        out[DRUM] += wt * r.drum * roll;
        out[SETT] += wt * r.sett * roll;
    }
    for x in &mut out[..DRUM] {
        *x *= l;
    }
    // Drumming of the wheel's travel (ruts, rough ground) wherever it is not asphalt.
    out[DRUM] = out[DRUM] * l + (1.0 - w.mix.rubber()) * 0.6 * load * (bump / 0.25).min(1.0);
    out[SETT] *= l;
    for x in &mut out {
        *x = x.clamp(0.0, 1.0);
    }
    out
}

/// Coarseness of the stones under a wheel (tick pitch and length): ballast and rock.
fn coarseness(m: &Mix) -> f32 {
    (m.w[Feel::Ballast.index()] + m.w[Feel::Rock.index()]).clamp(0.0, 1.0)
}

/// The bed's centre [Hz] under a wheel: the grounds' centres, weighted on a log scale,
/// lower as the wheel sinks in (by up to a third at 8 cm: the softer the support, the
/// duller; an estimate).
fn bed_centre(m: &Mix, sink: f32) -> f32 {
    let mut ln = 0.0;
    for (r, w) in RECIPE.iter().zip(&m.w) {
        ln += w * r.bed_hz.ln();
    }
    let sink = if sink.is_finite() { sink.max(0.0) } else { 0.0 };
    (ln.exp() * (1.0 - 0.35 * (sink / 0.08).min(1.0))).clamp(100.0, 1500.0)
}

/// Atomics for the four wheels' ground voices and the master volume.
#[derive(Default)]
pub struct GroundAudioParams {
    wheel: [[AtomicU32; GROUND_PARAMS]; 4],
    volume: AtomicU32,
}

#[derive(Asset, TypePath)]
pub struct GroundSound {
    params: Arc<GroundAudioParams>,
}

#[derive(Resource)]
pub struct GroundAudio {
    pub params: Arc<GroundAudioParams>,
}

impl Svf {
    /// Low-pass output (same filter).
    fn lp(&mut self, x: f32, f: f32, q: f32) -> f32 {
        self.low += f * self.band;
        let high = x - self.low - q * self.band;
        self.band += f * high;
        self.low
    }
}

/// `2 sin(pi fc / fs)`, the state-variable filter's frequency coefficient.
fn svf_k(fc: f32, fs: f32) -> f32 {
    2.0 * (std::f32::consts::PI * fc.min(fs / 7.0) / fs).sin()
}

/// One wheel's ground voice (mono, panned). Fixed state: nothing is allocated.
struct GroundVoice {
    /// Smoothed parameters (`GROUND_PARAMS`).
    p: [f32; GROUND_PARAMS],
    noise: Lcg,
    pan: [f32; 2],
    /// Bed: low-pass then band-pass, their coefficients for the centre `bed_hz`.
    bed_lp: Svf,
    bed_bp: Svf,
    bed_hz: f32,
    bed_k: [f32; 3],
    /// Tick: the sounding grains and the low-pass after them.
    grains: [Grain; GRAINS],
    tick_lp: Svf,
    /// The stones' rate now against its mean (patches of stones).
    patch: f32,
    /// Knock: band-pass, envelope, decay.
    knock: Svf,
    knock_env: f32,
    knock_k: f32,
    knock_d: f32,
    /// Spray: low-pass and its slow level.
    spray: Svf,
    spray_am: f32,
    spray_to: f32,
    /// Suck: band-pass, envelope (attack, level), their rates, the clustering.
    suck: Svf,
    suck_env: f32,
    suck_att: f32,
    suck_a: f32,
    suck_k: f32,
    suck_d: f32,
    suck_burst: f32,
    drum: Svf,
    /// Setts: the band-pass, and its coefficient for the centre `sett_hz`.
    sett: Svf,
    sett_hz: f32,
    sett_k: f32,
    /// Fixed coefficients: tick low-pass, drum low-pass; per-sample decays: the suck's
    /// clustering. The sample rate's inverse (grain decays).
    tick_lp_k: f32,
    drum_k: f32,
    inv_fs: f32,
    d_burst: f32,
}

/// Grains of the tick layer sounding at once, per wheel.
const GRAINS: usize = 4;

/// One stone's burst: its band-pass, envelope, coefficient, damping and decay.
#[derive(Clone, Copy, Default)]
struct Grain {
    f: Svf,
    env: f32,
    k: f32,
    q: f32,
    d: f32,
}

/// Output gains of the layers: each alone at full intensity comes out about as loud as
/// the others, the bursts a little quieter so their peaks stay under the soft limit
/// (`ground_layers_bounded_and_balanced`).
const LAYER_GAIN: [f32; LAYERS] = [3.1, 2.2, 7.0, 1.5, 8.0, 5.0, 5.0];

impl GroundVoice {
    fn new(seed: u32, pan: [f32; 2], fs: f32) -> GroundVoice {
        GroundVoice {
            p: [0.0; GROUND_PARAMS],
            noise: Lcg(seed),
            pan,
            bed_lp: Svf::default(),
            bed_bp: Svf::default(),
            bed_hz: 0.0,
            bed_k: [0.0; 3],
            grains: [Grain::default(); GRAINS],
            tick_lp: Svf::default(),
            patch: 1.0,
            knock: Svf::default(),
            knock_env: 0.0,
            knock_k: svf_k(250.0, fs),
            knock_d: 0.0,
            spray: Svf::default(),
            spray_am: 0.5,
            spray_to: 0.5,
            suck: Svf::default(),
            suck_env: 0.0,
            suck_att: 0.0,
            suck_a: 0.0,
            suck_k: svf_k(200.0, fs),
            suck_d: 0.0,
            suck_burst: 0.0,
            drum: Svf::default(),
            sett: Svf::default(),
            sett_hz: 0.0,
            sett_k: 0.0,
            tick_lp_k: svf_k(3500.0, fs),
            drum_k: svf_k(55.0, fs),
            inv_fs: 1.0 / fs,
            d_burst: (-1.0 / (0.1 * fs)).exp(),
        }
    }

    /// Uniform in [0, 1).
    fn uni(&mut self) -> f32 {
        0.5 * (self.noise.next() + 1.0)
    }

    /// Whether an event at `rate` per second falls in this sample.
    fn event(&mut self, rate: f32, fs: f32) -> bool {
        self.uni() < rate / fs
    }

    /// One stereo frame for `target` (`GROUND_PARAMS`).
    fn frame(&mut self, target: &[f32; GROUND_PARAMS], fs: f32) -> [f32; 2] {
        // ~25 ms smoothing of the levels (the crossfade between kinds of ground is done
        // before, `feel::Mix`); speeds and the centre follow the same way.
        for (p, t) in self.p.iter_mut().zip(target) {
            *p += (t - *p) * 0.001;
        }
        let lv = &self.p;
        let level: f32 = lv[..LAYERS].iter().sum();
        if level < 1e-4 {
            // Silent: reset the filters and bursts (they would only ring down).
            self.bed_lp = Svf::default();
            self.bed_bp = Svf::default();
            self.grains = [Grain::default(); GRAINS];
            self.tick_lp = Svf::default();
            self.knock = Svf::default();
            self.spray = Svf::default();
            self.suck = Svf::default();
            self.drum = Svf::default();
            self.sett = Svf::default();
            self.knock_env = 0.0;
            self.suck_env = 0.0;
            self.suck_burst = 0.0;
            return [0.0, 0.0];
        }
        let (v, slide, coarse, hz) = (
            lv[LAYERS].clamp(0.0, 60.0),
            lv[LAYERS + 1].clamp(0.0, 60.0),
            lv[LAYERS + 2].clamp(0.0, 1.0),
            lv[LAYERS + 3].clamp(100.0, 1500.0),
        );
        let l = [lv[0], lv[1], lv[2], lv[3], lv[4], lv[5], lv[6]];
        let n = self.noise.next();
        let (mut s, mut tick) = (0.0, 0.0);
        // (the bed's and the spray's coefficients again only when the centre has moved by
        // more than 1 %)
        if (hz - self.bed_hz).abs() > 0.01 * self.bed_hz {
            self.bed_hz = hz;
            self.bed_k = [
                svf_k(2.2 * hz, fs),
                svf_k(hz, fs),
                svf_k((2.5 * hz).min(1000.0), fs),
            ];
        }
        if l[BED] > 1e-5 {
            let x = self.bed_lp.lp(n, self.bed_k[0], 1.0);
            s += l[BED] * LAYER_GAIN[BED] * self.bed_bp.bp(x, self.bed_k[1], 1.2);
        }
        if l[TICK] > 1e-5 {
            // Stones come in patches: the rate wanders between 0.4 and 1.6 of its mean, a
            // new patch about 8 times a second.
            if self.event(8.0, fs) {
                self.patch = 0.4 + 1.2 * self.uni();
            }
            if self.event((100.0 * (v + slide) * self.patch).min(6000.0), fs) {
                // The quietest grain makes way for the new stone.
                let mut slot = 0;
                for (i, g) in self.grains.iter().enumerate() {
                    if g.env < self.grains[slot].env {
                        slot = i;
                    }
                }
                // Log-normal loudness, sigma 1.1 (an approximate normal from three uniforms,
                // cut at 2.2 sigma: the loudest stone 21 dB over the median), its mean
                // power about 0.66 (the layer's gain is set by measurement).
                let z = 2.0 * (self.uni() + self.uni() + self.uni() - 1.5);
                let env = (1.1 * z.min(2.2) - 1.21).exp();
                let pace = 0.75 + 0.4 * ((v + slide) / 21.0).min(1.0);
                let fc = 350.0 * (1.743 * self.uni()).exp() * pace * (1.0 - 0.4 * coarse);
                let tau = (0.0004 + 0.0006 * self.uni()) * (1.0 + coarse);
                let q_damp = 0.7 + 0.7 * self.uni();
                let g = &mut self.grains[slot];
                g.f = Svf::default();
                g.env = env;
                g.k = svf_k(fc, fs);
                g.q = q_damp;
                g.d = (-self.inv_fs / tau).exp();
            }
            // (each grain its own noise: stones do not ring together)
            let mut x = 0.0;
            for g in self.grains.iter_mut() {
                if g.env > 1e-4 {
                    let e = self.noise.next();
                    x += g.f.bp(e * g.env, g.k, g.q);
                    g.env *= g.d;
                }
            }
            tick = l[TICK] * LAYER_GAIN[TICK] * self.tick_lp.lp(x, self.tick_lp_k, 1.0);
        }
        if l[KNOCK] > 1e-5 {
            if self.event((0.15 * v + 3.0 * slide).min(40.0), fs) {
                self.knock_env = 0.4 + 0.6 * self.uni();
                self.knock_k = svf_k(150.0 * (0.98 * self.uni()).exp(), fs);
                let t = 0.008 + 0.012 * self.uni();
                self.knock_d = (-1.0 / (t * fs)).exp();
            }
            s +=
                l[KNOCK] * LAYER_GAIN[KNOCK] * self.knock.bp(n * self.knock_env, self.knock_k, 0.6);
            self.knock_env *= self.knock_d;
        }
        if l[SPRAY] > 1e-5 {
            if self.event(15.0, fs) {
                self.spray_to = self.uni();
            }
            // (eased over 20 ms: 1 / (0.02 s * 44.1 kHz))
            self.spray_am += (self.spray_to - self.spray_am) * (1.0 / (0.02 * fs));
            s += l[SPRAY]
                * LAYER_GAIN[SPRAY]
                * self.spray.lp(n, self.bed_k[2], 0.9)
                * (0.5 + self.spray_am);
        }
        if l[SUCK] > 1e-5 {
            let rate = (0.8 * v + 2.0 * slide).min(12.0) * (1.0 + 4.0 * self.suck_burst);
            if self.event(rate, fs) {
                // A new burst takes over from where the last one is (no dip), then rises.
                let e = 0.5 + 0.5 * self.uni();
                self.suck_att = (self.suck_env * self.suck_att / e).min(1.0);
                self.suck_env = e;
                let attack = if self.uni() < 0.5 { 0.001 } else { 0.012 };
                self.suck_a = 1.0 - (-1.0 / (attack * fs)).exp();
                self.suck_k = svf_k(100.0 * (1.386 * self.uni()).exp(), fs);
                let t = 0.02 + 0.06 * self.uni();
                self.suck_d = (-1.0 / (t * fs)).exp();
                self.suck_burst = 1.0;
            }
            self.suck_att += (1.0 - self.suck_att) * self.suck_a;
            let x = n * self.suck_env * self.suck_att;
            s += l[SUCK] * LAYER_GAIN[SUCK] * self.suck.bp(x, self.suck_k, 0.7);
            self.suck_env *= self.suck_d;
            self.suck_burst *= self.d_burst;
        }
        if l[DRUM] > 1e-5 {
            s += l[DRUM] * LAYER_GAIN[DRUM] * self.drum.lp(n, self.drum_k, 0.6);
        }
        if l[SETT] > 1e-5 {
            // (the rate the tyre meets the stones; the coefficient again only when it has
            // moved by more than 1 %)
            let f0 = (v / m7_scene::setts::PITCH as f32).clamp(20.0, 400.0);
            if (f0 - self.sett_hz).abs() > 0.01 * self.sett_hz {
                self.sett_hz = f0;
                self.sett_k = svf_k(f0, fs);
            }
            s += l[SETT] * LAYER_GAIN[SETT] * self.sett.bp(n, self.sett_k, 0.25);
        }
        // A soft limit at 1.5 (the bursts' peaks round off instead of clipping); the
        // crunch's own at 4, added only where it sounds (asphalt's output unchanged).
        let mut s = 1.5 * (s / 1.5).tanh();
        if tick != 0.0 {
            s += 4.0 * (tick / 4.0).tanh();
        }
        [s * self.pan[0], s * self.pan[1]]
    }
}

pub struct GroundDecoder {
    params: Arc<GroundAudioParams>,
    sample_rate: u32,
    voices: [GroundVoice; 4],
    targets: [[f32; GROUND_PARAMS]; 4],
    vol: f32,
    vol_target: f32,
    counter: u32,
    pending: Option<f32>,
}

impl Iterator for GroundDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if let Some(r) = self.pending.take() {
            return Some(r);
        }
        if self.counter == 0 {
            for (w, t) in self.targets.iter_mut().enumerate() {
                for (i, x) in t.iter_mut().enumerate() {
                    *x = load(&self.params.wheel[w][i]);
                }
            }
            self.vol_target = load(&self.params.volume);
        }
        self.counter = (self.counter + 1) % 64;
        self.vol += (self.vol_target - self.vol) * 0.002;
        let fs = self.sample_rate as f32;
        let (mut l, mut r) = (0.0, 0.0);
        for (v, t) in self.voices.iter_mut().zip(&self.targets) {
            let o = v.frame(t, fs);
            l += o[0];
            r += o[1];
        }
        self.pending = Some((r * self.vol).clamp(-1.0, 1.0));
        Some((l * self.vol).clamp(-1.0, 1.0))
    }
}

impl Source for GroundDecoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(self.sample_rate).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Decodable for GroundSound {
    type Decoder = GroundDecoder;

    fn decoder(&self) -> Self::Decoder {
        let fs = 44_100;
        // Wheels FL, FR, RL, RR: left ones to the left, right ones to the right.
        let (left, right) = ([1.0, 0.55], [0.55, 1.0]);
        GroundDecoder {
            params: self.params.clone(),
            sample_rate: fs,
            voices: [
                GroundVoice::new(2468, left, fs as f32),
                GroundVoice::new(13579, right, fs as f32),
                GroundVoice::new(97531, left, fs as f32),
                GroundVoice::new(86420, right, fs as f32),
            ],
            targets: [[0.0; GROUND_PARAMS]; 4],
            vol: 0.0,
            vol_target: 0.0,
            counter: 0,
            pending: None,
        }
    }
}

/// The main thread's side of the ground voices: each wheel's crossfade, the last wheel
/// travel (its rate drives the drumming) and the last contact point (a jump of more than
/// `JUMP` m is a reset or teleport: start afresh there, no crossfade, no drum).
#[derive(Default)]
pub struct GroundState {
    mix: [Mix; 4],
    travel: [Option<f32>; 4],
    bump: [f32; 4],
    at: [Option<[f64; 2]>; 4],
}

/// A contact point moving further than this in one frame has been put somewhere [m].
const JUMP: f64 = 3.0;

impl GroundState {
    /// Forget the wheel travel and drumming (after a silent stretch the stored travel is
    /// stale; a car change or reset moves it at once).
    fn forget_motion(&mut self) {
        self.travel = [None; 4];
        self.bump = [0.0; 4];
        self.at = [None; 4];
    }

    /// Wheel `i` is now at `(x, z)` on `feel`: start afresh if it jumped there.
    fn place(&mut self, i: usize, x: f64, z: f64, feel: crate::feel::Feel) -> bool {
        let jumped = match self.at[i] {
            Some([px, pz]) => !((x - px).hypot(z - pz) <= JUMP),
            None => false,
        };
        self.at[i] = Some([x, z]);
        if jumped {
            self.mix[i] = Mix::pure(feel);
            self.travel[i] = None;
            self.bump[i] = 0.0;
        }
        jumped
    }
}

/// One frame's tyre and ground voice inputs for the four wheels.
pub struct WheelInputs {
    pub slip: [WheelSlip; 4],
    pub ground: [WheelGround; 4],
    /// The car's horizontal speed [m/s].
    pub v: f32,
}

/// The four wheels' inputs from the live car: the ground under each contact point
/// (`feel::at`), crossfaded over `dt` [s]; slip, load, sinkage and travel from the
/// telemetry (read only).
pub fn live_inputs(sim: &crate::sim::Sim, st: &mut GroundState, dt: f32) -> WheelInputs {
    let t = sim.cars[0].car.telemetry();
    let vel = sim.cars[0].car.velocity();
    let v = (vel.x * vel.x + vel.z * vel.z).sqrt() as f32;
    // Signed: backwards when reversing, so a reversing wheel's spin matches it.
    let vs = t.speed as f32;
    let p = sim.cars[0].car.params();
    let fz_nom = (t.wheels.iter().map(|w| w.fz as f32).sum::<f32>() / 4.0).max(500.0);
    let mut slip = [WheelSlip::default(); 4];
    let mut ground = [WheelGround::default(); 4];
    for (i, w) in t.wheels.iter().enumerate() {
        let feel = crate::feel::at(sim, w.contact.x, w.contact.z, w.contact.y);
        st.place(i, w.contact.x, w.contact.z, feel);
        st.mix[i].step(feel, dt);
        let travel = w.travel as f32;
        let rate = match st.travel[i] {
            Some(prev) if dt > 0.0 => ((travel - prev) / dt).abs(),
            _ => 0.0,
        };
        st.travel[i] = Some(travel);
        if rate.is_finite() {
            st.bump[i] += (rate.min(5.0) - st.bump[i]) * 0.3;
        }
        let radius = if i < 2 {
            p.tyre_front.radius
        } else {
            p.tyre_rear.radius
        } as f32;
        // The contact patch's sliding speed: the tread's speed against the ground along
        // the wheel (spin), and across it (slip angle).
        let (sa, ca) = (w.alpha as f32).sin_cos();
        let along = w.spin_speed as f32 * radius - vs * ca;
        let side = vs.abs() * sa;
        let slide = (along * along + side * side).sqrt();
        slip[i] = WheelSlip {
            alpha: w.alpha as f32,
            kappa: w.kappa as f32,
            fz: w.fz as f32,
            rubber: st.mix[i].rubber(),
        };
        ground[i] = WheelGround {
            mix: st.mix[i],
            v,
            slide,
            load: w.fz as f32 / fz_nom,
            sink: w.sinkage as f32,
            bump: st.bump[i],
        };
    }
    WheelInputs { slip, ground, v }
}

/// Store one frame's inputs for the audio thread.
fn store_wheels(tyre: &TyreAudioParams, ground: &GroundAudioParams, inp: &WheelInputs) {
    let fz_nom = (inp.slip.iter().map(|x| x.fz).sum::<f32>() / 4.0).max(500.0);
    for (a, pair) in [[0, 1], [2, 3]].into_iter().enumerate() {
        let voice = axle_voice([inp.slip[pair[0]], inp.slip[pair[1]]], inp.v, fz_nom);
        for (i, x) in [voice.scrub, voice.squeal, voice.spin, voice.slide]
            .into_iter()
            .enumerate()
        {
            store(&tyre.axle[a][i], x);
        }
    }
    for (w, g) in inp.ground.iter().enumerate() {
        let layers = ground_voice(g);
        for (i, x) in layers.into_iter().enumerate() {
            store(&ground.wheel[w][i], x);
        }
        let fin = |x: f32| {
            if x.is_finite() {
                x.abs().min(60.0)
            } else {
                0.0
            }
        };
        store(&ground.wheel[w][LAYERS], fin(g.v));
        store(&ground.wheel[w][LAYERS + 1], fin(g.slide));
        store(&ground.wheel[w][LAYERS + 2], coarseness(&g.mix));
        store(&ground.wheel[w][LAYERS + 3], bed_centre(&g.mix, g.sink));
    }
}

fn start(
    mut commands: Commands,
    mut assets: ResMut<Assets<EngineSound>>,
    mut tyres: ResMut<Assets<TyreSound>>,
    mut grounds: ResMut<Assets<GroundSound>>,
) {
    let params = Arc::new(EngineParams::default());
    store(&params.rpm, 900.0);
    store(&params.volume, 0.0);
    let h = assets.add(EngineSound {
        params: params.clone(),
    });
    commands.spawn(AudioPlayer(h));
    commands.insert_resource(EngineAudio {
        params,
        muted: false,
    });
    let tp = Arc::new(TyreAudioParams::default());
    let h = tyres.add(TyreSound { params: tp.clone() });
    commands.spawn(AudioPlayer(h));
    commands.insert_resource(TyreAudio { params: tp });
    let gp = Arc::new(GroundAudioParams::default());
    let h = grounds.add(GroundSound { params: gp.clone() });
    commands.spawn(AudioPlayer(h));
    commands.insert_resource(GroundAudio { params: gp });
}

/// The four wheels' inputs from a replayed frame: the ground under each replayed wheel
/// (sinkage, spin and travel are not recorded: the sliding speed comes from the slip
/// angle and ratio, and there is no sinkage or drumming term).
fn replay_inputs(
    sim: &crate::sim::Sim,
    r: &crate::rewind::View,
    st: &mut GroundState,
    dt: f32,
) -> WheelInputs {
    use crate::rewind::ch;
    let v = r.ch[ch::SPEED_H];
    let p = sim.cars[0].car.params();
    let fz: [f32; 4] = std::array::from_fn(|i| r.ch[ch::FZ + i]);
    let fz_nom = (fz.iter().sum::<f32>() / 4.0).max(500.0);
    let mut slip = [WheelSlip::default(); 4];
    let mut ground = [WheelGround::default(); 4];
    for i in 0..4 {
        let radius = if i < 2 {
            p.tyre_front.radius
        } else {
            p.tyre_rear.radius
        };
        let [x, y, z] = r.wheel_contact(i, radius);
        let feel = crate::feel::at(sim, x, z, y);
        st.place(i, x, z, feel);
        st.mix[i].step(feel, dt);
        st.travel[i] = None;
        st.bump[i] = 0.0;
        let (alpha, kappa) = (r.ch[ch::ALPHA + i].to_radians(), r.ch[ch::KAPPA + i]);
        slip[i] = WheelSlip {
            alpha,
            kappa,
            fz: fz[i],
            rubber: st.mix[i].rubber(),
        };
        ground[i] = WheelGround {
            mix: st.mix[i],
            v,
            slide: slide_speed(alpha, kappa, v),
            load: fz[i] / fz_nom,
            sink: 0.0,
            bump: 0.0,
        };
    }
    WheelInputs { slip, ground, v }
}

#[allow(clippy::too_many_arguments)]
fn feed(
    sim: Res<SimRes>,
    audio: Res<EngineAudio>,
    tyre: Res<TyreAudio>,
    ground: Res<GroundAudio>,
    flags: Res<crate::UiFlags>,
    rewind: Res<crate::replay::Rewind>,
    time: Res<Time>,
    mut st: Local<GroundState>,
) {
    // Paused: silent, except a replay playing at 1x, which sounds like the recorded drive.
    let replay = if rewind.audible() {
        rewind.view.as_ref()
    } else {
        None
    };
    // (One pair of speakers: car 0 is heard, whatever the views show.)
    let silent = audio.muted || flags.frozen || (flags.paused && replay.is_none());
    let dt = time.delta_secs();
    let car = &sim.0.cars[0];
    let now = match replay {
        Some(r) => Running::replayed(&r.ch),
        None => Running::live(&car.car.telemetry()),
    };
    store_engine(&audio.params, car, &now);
    let vol = if silent { 0.0 } else { car.kind.voice().volume };
    store(&audio.params.volume, vol);
    // Gears grinding (not recorded: silent in a replay).
    let grind = sim.0.cars[0].car.gearbox().grind_rate as f32;
    let grinding = !silent && replay.is_none() && grind > 0.0;
    store(&audio.params.grind[0], if grinding { 1.0 } else { 0.0 });
    store(&audio.params.grind[1], grind);

    // Tyres and ground: nothing changes while silent (the crossfades hold).
    if !silent {
        let inputs = match replay {
            Some(r) => replay_inputs(&sim.0, r, &mut st, dt),
            None => live_inputs(&sim.0, &mut st, dt),
        };
        store_wheels(&tyre.params, &ground.params, &inputs);
    } else {
        st.forget_motion();
        // The ground voices fall quiet and stop computing (they skip silent layers).
        for wheel in &ground.params.wheel {
            for a in &wheel[..LAYERS] {
                store(a, 0.0);
            }
        }
    }
    store(&tyre.params.volume, if silent { 0.0 } else { TYRE_VOLUME });
    store(
        &ground.params.volume,
        if silent { 0.0 } else { GROUND_VOLUME },
    );
}

#[cfg(test)]
#[path = "sound_lab.rs"]
mod sound_lab;

#[cfg(test)]
mod tests {
    use super::*;

    /// The firing frequency comes from the engine's own firing angles: twice a turn of
    /// the crank for the fours, once for the city car's twin (both pistons rise together
    /// and fire a turn apart); the fours' note is the sum it always was.
    #[test]
    fn firing_order_from_the_engine() {
        use crate::cars::CarKind;
        let order = |k: CarKind| firing_order(&k.params().engine.firing_deg);
        assert_eq!(order(CarKind::Scheggia), 2.0);
        assert_eq!(order(CarKind::Camoscio), 2.0);
        assert_eq!(order(CarKind::Piera), 1.0);
        assert_eq!(CarKind::Piera.params().engine.cylinders, 2);
        assert_eq!(firing_order(&[0.0]), 0.5);
        assert_eq!(firing_order(&[0.0, 180.0]), 0.5);
        assert_eq!(firing_order(&[0.0, 240.0, 480.0]), 1.5);
        // The pulse is the twin's alone.
        assert!(CarKind::Piera.voice().pulse > 0.0);
        assert_eq!(CarKind::Scheggia.voice().pulse, 0.0);
        assert_eq!(CarKind::Camoscio.voice().pulse, 0.0);
        // The synthesised note repeats once per firing: at 3000 rpm the twin's period is
        // 1/50 s (882 samples), the four's 1/100 s.
        for (kind, period) in [(CarKind::Piera, 882usize), (CarKind::Scheggia, 441)] {
            let params = Arc::new(EngineParams::default());
            let v = kind.voice();
            let w = [v.orders[0], v.orders[1], v.orders[2], 0.0, v.edge, 0.0, v.pulse, order(kind)];
            for (a, x) in params.voice.iter().zip(w) {
                store(a, x);
            }
            store(&params.rpm, 3000.0);
            store(&params.load, 0.5);
            store(&params.volume, 1.0);
            let mut d = EngineSound { params }.decoder();
            let x: Vec<f32> = d.by_ref().skip(40_000).take(4 * period).collect();
            let diff = |lag: usize| {
                x.iter().zip(&x[lag..]).map(|(a, b)| (a - b).abs()).sum::<f32>() / (x.len() - lag) as f32
            };
            assert!(diff(period) < 0.02, "{kind:?}: not periodic at its firing period ({})", diff(period));
            assert!(diff(period / 2) > 0.05, "{kind:?}: repeats twice per firing ({})", diff(period / 2));
        }
    }

    /// A replay hears what the drive did: the frame recorded of a car with a turbocharger gives back its engine's state.
    #[test]
    fn a_replay_has_the_turbocharger() {
        let kind = crate::cars::CarKind::all().find(|k| k.params().engine.turbo.is_some()).unwrap();
        let mut sim = crate::sim::Sim::new();
        sim.set_car(0, kind);
        let raw = crate::controls::shaping::RawInput { throttle: 1.0, clutch: 1.0, brake: 1.0, direct_pedals: true, ..Default::default() };
        for _ in 0..2000 {
            sim.tick(&raw);
        }
        let live = Running::live(sim.cars[0].car.telemetry());
        let frame = crate::telemetry::capture(&sim, &raw, &mut Vec::new());
        let back = Running::replayed(&frame.ch);
        assert!(live.rotor > 1000.0 && live.boost != 0.0, "{} rpm, {} Pa", live.rotor, live.boost);
        for (a, b) in [(live.rpm, back.rpm), (live.throttle, back.throttle), (live.rotor, back.rotor), (live.boost, back.boost)] {
            assert_eq!(a as f32, b as f32);
        }
    }

    /// The engine's sound without a turbocharger, sample for sample as before turbochargers were heard: a four and a slow
    /// twin with its pulses, revs and load going up and down, the gears grinding at the end. The hashes come from the code
    /// before them.
    #[test]
    fn an_engine_without_a_turbo_sounds_as_before() {
        let render = |voice: [f32; 8]| {
            let p = Arc::new(EngineParams::default());
            for (a, x) in p.voice.iter().zip(voice) {
                store(a, x);
            }
            store(&p.volume, 0.16);
            let mut d = EngineSound { params: p.clone() }.decoder();
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            for frame in 0..240 {
                let x = frame as f32 / 240.0;
                store(&p.rpm, 900.0 + 5000.0 * (3.0 * x).fract());
                store(&p.load, (7.0 * x).fract());
                if frame > 200 {
                    store(&p.grind[0], 1.0);
                    store(&p.grind[1], 300.0);
                }
                for _ in 0..735 {
                    for b in d.next().unwrap().to_le_bytes() {
                        hash = (hash ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
                    }
                }
            }
            hash
        };
        let four = render([0.6, 0.26, 0.12, 0.05, 1.8, 0.22, 0.0, 2.0]);
        let twin = render([0.5, 0.3, 0.15, 0.1, 1.2, 0.1, 0.6, 1.0]);
        // (the sines are the machine's own library's: exact where the hashes were made; `turbo::tests::no_turbo_no_sound` holds every
        // machine to an engine's samples going by untouched)
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            assert_eq!((four, twin), (0x3fbc_e8d2_0d53_0a9d, 0xf1ae_0e4f_0b97_7b46), "{four:#x} {twin:#x}");
        }
    }

    fn deg(d: f32) -> f32 {
        d.to_radians()
    }
    fn both(alpha: f32, kappa: f32) -> [WheelSlip; 2] {
        [WheelSlip {
            alpha,
            kappa,
            fz: 1500.0,
            rubber: 1.0,
        }; 2]
    }

    #[test]
    fn slip_to_intensity() {
        // Normal driving (half the peak slip angle): silent at any speed.
        let v = axle_voice(both(deg(3.5), 0.02), 30.0, 1500.0);
        assert_eq!((v.scrub, v.squeal, v.spin), (0.0, 0.0, 0.0), "{v:?}");
        // Near the peak: scrub, no squeal yet.
        let v = axle_voice(both(deg(7.0), 0.0), 20.0, 1500.0);
        assert!(v.scrub > 0.4 && v.squeal == 0.0, "{v:?}");
        // ... also at parking-lot speed (40 km/h), a little quieter.
        let v = axle_voice(both(deg(7.5), 0.0), 11.0, 1500.0);
        assert!(v.scrub > 0.2 && v.squeal == 0.0, "{v:?}");
        // Well past the peak: squeal dominates, scrub reduced.
        let v = axle_voice(both(deg(16.0), 0.0), 20.0, 1500.0);
        assert!(v.squeal > 0.9 && v.scrub < 0.5 && v.spin == 0.0, "{v:?}");
        assert!((v.slide - 20.0 * deg(16.0).sin()).abs() < 1e-3);
        // Same slip but very slow (sliding speed below ~2 m/s): silent.
        let v = axle_voice(both(deg(16.0), 0.0), 3.0, 1500.0);
        assert!(v.slide < 1.0 && v.scrub + v.squeal + v.spin == 0.0, "{v:?}");
        // Wheelspin is a separate component, not squeal.
        let v = axle_voice(both(0.0, 0.5), 15.0, 1500.0);
        assert!(v.spin > 0.9 && v.squeal < 0.05, "{v:?}");
        // Locking under braking squeals.
        let v = axle_voice(both(0.0, -0.5), 15.0, 1500.0);
        assert!(v.squeal > 0.9 && v.spin == 0.0, "{v:?}");
        // Load weighting: an unloaded wheel is silent; a light one quieter.
        let v = axle_voice(
            [WheelSlip {
                alpha: deg(16.0),
                kappa: 0.0,
                fz: 0.0,
                rubber: 1.0,
            }; 2],
            20.0,
            1500.0,
        );
        assert_eq!(v.squeal, 0.0);
        let light = axle_voice(
            [WheelSlip {
                alpha: deg(16.0),
                kappa: 0.0,
                fz: 600.0,
                rubber: 1.0,
            }; 2],
            20.0,
            1500.0,
        );
        assert!(light.squeal > 0.2 && light.squeal < 0.6, "{light:?}");
        // Monotonic in slip angle above the onset.
        let mut last = 0.0;
        for d in [5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 12.0, 14.0] {
            let v = axle_voice(both(deg(d), 0.0), 20.0, 1500.0);
            let total = v.scrub + v.squeal;
            assert!(total >= last - 1e-6, "{d}: {total} < {last}");
            last = total;
        }
        // Garbage in: silent, no NaN.
        let v = axle_voice(both(f32::NAN, 0.0), 20.0, 1500.0);
        assert_eq!(v, AxleVoice::default());
    }

    fn render(target: [[f32; 4]; 2], n: usize) -> (Vec<f32>, Vec<f32>) {
        let params = Arc::new(TyreAudioParams::default());
        for (a, t) in target.iter().enumerate() {
            for (i, x) in t.iter().enumerate() {
                store(&params.axle[a][i], *x);
            }
        }
        store(&params.volume, TYRE_VOLUME);
        let mut d = TyreSound { params }.decoder();
        let (mut l, mut r) = (Vec::new(), Vec::new());
        for _ in 0..n {
            l.push(d.next().unwrap());
            r.push(d.next().unwrap());
        }
        (l, r)
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    /// Drive `sim` by `drive` for `secs` at 60 frames a second, feeding the tyre and
    /// ground voices as the game does (`live_inputs`), and render them: interleaved stereo
    /// at 44.1 kHz, tyre voices and ground voices separately.
    fn render_drive(
        sim: &mut crate::sim::Sim,
        secs: usize,
        mut drive: impl FnMut(&mut crate::sim::Sim) -> crate::controls::shaping::RawInput,
    ) -> (Vec<f32>, Vec<f32>) {
        let tp = Arc::new(TyreAudioParams::default());
        let gp = Arc::new(GroundAudioParams::default());
        store(&tp.volume, TYRE_VOLUME);
        store(&gp.volume, GROUND_VOLUME);
        let mut td = TyreSound { params: tp.clone() }.decoder();
        let mut gd = GroundSound { params: gp.clone() }.decoder();
        let mut st = GroundState::default();
        let (mut tyre, mut ground) = (Vec::new(), Vec::new());
        let per_frame = 44_100 / 60;
        for _ in 0..(secs * 60) {
            for _ in 0..((1.0 / 60.0 / crate::sim::DT).round() as usize) {
                let raw = drive(sim);
                sim.tick(&raw);
            }
            let inp = live_inputs(sim, &mut st, 1.0 / 60.0);
            store_wheels(&tp, &gp, &inp);
            for _ in 0..(2 * per_frame) {
                tyre.push(td.next().unwrap());
                ground.push(gd.next().unwrap());
            }
        }
        (tyre, ground)
    }

    /// The tyre voice of the lot's `--autodrive` (pull away, power slide), 12 s rendered
    /// at 60 frames a second, is the same sample for sample as before the ground voices
    /// came (its hash recorded from the code before them); with `$M7_FEEL_RAW` set, also
    /// written there as raw little-endian f32 stereo. The ground voices on the lot's
    /// asphalt play the rolling bed, the same sample for sample as when it came.
    /// Ignored: its hashes are of one machine's sines (not checked on another).
    #[test]
    #[ignore]
    fn lot_drive_raw() {
        let mut sim = crate::sim::Sim::new();
        let mut driver = crate::autodrive::Autodrive::default();
        let (tyre, ground) = render_drive(&mut sim, 12, |s| driver.drive(s).unwrap());
        let out: Vec<u8> = tyre.iter().flat_map(|x| x.to_le_bytes()).collect();
        if let Some(path) = std::env::var_os("M7_FEEL_RAW") {
            std::fs::write(path, &out).unwrap();
        }
        // FNV-1a 64 of the bytes.
        let fnv = |b: &[u8]| {
            b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
                (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3)
            })
        };
        assert_eq!(out.len(), 4_233_600);
        assert_eq!(
            fnv(&out),
            0x35ed_5891_9b57_c095,
            "the asphalt tyre sound changed"
        );
        // The ground voices on asphalt: silent until the rolling bed came, recorded again
        // once then, by the owner's decision of 2026-12-17 (the sound pass: every ground,
        // asphalt included, has its rolling noise).
        let g: Vec<u8> = ground.iter().flat_map(|x| x.to_le_bytes()).collect();
        assert!(ground.iter().any(|&x| x != 0.0));
        assert_eq!(
            fnv(&g),
            0x07f4_850e_4720_389f,
            "the asphalt rolling sound changed"
        );
    }

    /// A 16-bit stereo WAV.
    fn write_wav(path: &std::path::Path, x: &[f32]) {
        let n = x.len() as u32 * 2;
        let mut b = Vec::with_capacity(44 + n as usize);
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&44_100u32.to_le_bytes());
        b.extend_from_slice(&(44_100u32 * 4).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&n.to_le_bytes());
        for v in x {
            b.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    /// In-place radix-2 FFT (length a power of two).
    fn fft(re: &mut [f32], im: &mut [f32]) {
        let n = re.len();
        let mut j = 0;
        for i in 1..n {
            let mut bit = n >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j |= bit;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let ang = -std::f32::consts::TAU / len as f32;
            for start in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (s, c) = (ang * k as f32).sin_cos();
                    let (a, b) = (start + k, start + k + len / 2);
                    let (xr, xi) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                    re[b] = re[a] - xr;
                    im[b] = im[a] - xi;
                    re[a] += xr;
                    im[a] += xi;
                }
            }
            len <<= 1;
        }
    }

    /// Spectrum figures of interleaved stereo `x` (left and right summed): RMS, the
    /// spectral centroid [Hz] and the shares of the power below 250 Hz, 250 Hz-1 kHz,
    /// 1-4 kHz and above 4 kHz (Hann windows of 4096, averaged).
    fn spectrum(x: &[f32]) -> (f32, f32, [f32; 4]) {
        let mono: Vec<f32> = x.chunks(2).map(|c| 0.5 * (c[0] + c[1])).collect();
        let rms = (mono.iter().map(|v| v * v).sum::<f32>() / mono.len().max(1) as f32).sqrt();
        const N: usize = 4096;
        let mut power = vec![0.0f32; N / 2];
        for w in mono.chunks_exact(N) {
            let mut re: Vec<f32> = w
                .iter()
                .enumerate()
                .map(|(i, v)| v * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos()))
                .collect();
            let mut im = vec![0.0; N];
            fft(&mut re, &mut im);
            for k in 0..N / 2 {
                power[k] += re[k] * re[k] + im[k] * im[k];
            }
        }
        let hz = |k: usize| k as f32 * 44_100.0 / N as f32;
        let total: f32 = power.iter().sum::<f32>().max(1e-30);
        let centroid = power
            .iter()
            .enumerate()
            .map(|(k, p)| hz(k) * p)
            .sum::<f32>()
            / total;
        let mut bands = [0.0; 4];
        for (k, p) in power.iter().enumerate() {
            let f = hz(k);
            let b = if f < 250.0 {
                0
            } else if f < 1000.0 {
                1
            } else if f < 4000.0 {
                2
            } else {
                3
            };
            bands[b] += p / total;
        }
        (rms, centroid, bands)
    }

    /// Recordings of each material: the hatchback 4x4 driven on to it from 4 m of gravel
    /// (`test_ground::SoftDriver`: straight, weaving on the throttle, braking hard), 14 s
    /// of the tyre and ground voices mixed, as `feel-MATERIAL.wav` in `$M7_FEEL_WAV`, with
    /// their spectrum figures printed.
    /// `M7_FEEL_WAV=DIR cargo test --release -p m7-app ground_wavs -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn ground_wavs() {
        let Some(dir) = std::env::var_os("M7_FEEL_WAV") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        println!("material: rms, centroid Hz, power <250 / 250-1k / 1-4k / >4k Hz (tyres+ground; ground alone)");
        for key in [
            "asphalt", "gravel", "loam", "wet-sand", "dry-sand", "clay", "mud", "deep-mud",
        ] {
            let mut sim = crate::sim::Sim::new();
            sim.set_car(0, crate::cars::CarKind::Camoscio);
            let _sounding = crate::test_ground::stand(&mut sim, key, 4.0, 0.0);
            let mut driver = crate::test_ground::SoftDriver::default();
            let (tyre, ground) = render_drive(&mut sim, 14, |s| driver.input(s));
            let mix: Vec<f32> = tyre
                .iter()
                .zip(&ground)
                .map(|(a, b)| (a + b).clamp(-1.0, 1.0))
                .collect();
            write_wav(&dir.join(format!("feel-{key}.wav")), &mix);
            let (r, c, b) = spectrum(&mix);
            let (rg, cg, bg) = spectrum(&ground);
            println!(
                "  {key:9} {r:.3} {c:5.0} {:.2}/{:.2}/{:.2}/{:.2} ; ground {rg:.3} {cg:5.0} {:.2}/{:.2}/{:.2}/{:.2}",
                b[0], b[1], b[2], b[3], bg[0], bg[1], bg[2], bg[3]
            );
        }
    }

    /// Reversing on gravel is rolling, not sliding: a wheel without wheelspin has a slide
    /// speed a small fraction of the speed (it used to read twice the speed).
    #[test]
    fn reversing_is_not_sliding() {
        let mut sim = crate::sim::Sim::new();
        let _sounding = crate::test_ground::stand(&mut sim, "gravel", 0.0, 0.0);
        let hold = crate::controls::shaping::RawInput {
            brake: 1.0,
            direct_pedals: true,
            ..Default::default()
        };
        for _ in 0..500 {
            sim.tick(&hold);
        }
        for _ in 0..3 {
            sim.cars[0].queue_shift(false);
            for _ in 0..300 {
                sim.tick(&hold);
            }
        }
        assert_eq!(sim.cars[0].car.telemetry().gear, -1);
        let go = crate::controls::shaping::RawInput {
            throttle: 0.15,
            direct_pedals: true,
            ..Default::default()
        };
        let mut st = GroundState::default();
        let mut seen = 0;
        for k in 0..4000 {
            sim.tick(&go);
            if k % 16 != 0 {
                continue;
            }
            let inp = live_inputs(&sim, &mut st, 1.0 / 60.0);
            let t = sim.cars[0].car.telemetry();
            if t.speed < -1.0 {
                seen += 1;
                for (g, w) in inp.ground.iter().zip(&t.wheels) {
                    if w.kappa.abs() > 0.05 {
                        continue; // (real wheelspin on the loose stones)
                    }
                    assert!(
                        g.slide < 0.3 * g.v + 0.3,
                        "slide {} at {} m/s backwards",
                        g.slide,
                        g.v
                    );
                }
            }
        }
        assert!(seen > 20, "the car reversed ({seen} samples)");
    }

    #[test]
    fn ground_layers_per_surface() {
        use crate::feel::Feel;
        let at = |f: Feel, v: f32, slide: f32, sink: f32| {
            ground_voice(&WheelGround {
                mix: Mix::pure(f),
                v,
                slide,
                load: 1.0,
                sink,
                bump: 0.0,
            })
        };
        // Asphalt: the rolling bed alone (the squeal is the tyre voices').
        let a = at(Feel::Rubber, 20.0, 5.0, 0.0);
        assert!(a[BED] > 0.05, "{a:?}");
        assert!(a[BED + 1..].iter().all(|&x| x == 0.0), "{a:?}");
        for f in Feel::ALL {
            let sink = match f {
                Feel::Mud => 0.06,
                Feel::Clay | Feel::Sand => 0.03,
                Feel::WetSand => 0.01,
                _ => 0.0,
            };
            let r = at(f, 10.0, 0.0, sink);
            let s = at(f, 10.0, 6.0, sink);
            assert!(r.iter().chain(&s).all(|x| (0.0..=1.0).contains(x)));
            // Sliding is louder off the asphalt (on it the squeal is the tyre voices').
            let (ss, rs) = (s.iter().sum::<f32>(), r.iter().sum::<f32>());
            if f.rubber() == 1.0 {
                // (asphalt and setts)
                assert_eq!(ss, rs);
            } else {
                assert!(ss > rs, "{f:?}: sliding is not louder");
            }
            // The bed grows as 30 log10 of the speed (amplitude as speed^1.5).
            let r2 = at(f, 20.0, 0.0, sink);
            assert!((r2[BED] / r[BED] - 2f32.powf(1.5)).abs() < 1e-3, "{f:?}");
            // Standing still: silent; off the ground: silent.
            assert_eq!(at(f, 0.0, 0.0, sink), [0.0; LAYERS], "{f:?}");
            let mut g = WheelGround {
                mix: Mix::pure(f),
                v: 10.0,
                slide: 6.0,
                load: 0.0,
                sink,
                bump: 1.0,
            };
            assert_eq!(ground_voice(&g), [0.0; LAYERS]);
            // Garbage in: bounded, no NaN.
            g.load = f32::NAN;
            g.v = f32::INFINITY;
            assert!(ground_voice(&g).iter().all(|x| x.is_finite()));
            // Creeping with a little wheelspin (the yard at walking pace): quiet.
            let c = at(f, 1.1, 2.0, sink);
            assert!(c.iter().all(|&x| x < 0.1), "{f:?} creeping {c:?}");
        }
        // Stones only where there are stones.
        for f in [Feel::Gravel, Feel::Ballast] {
            assert!(at(f, 10.0, 0.0, 0.0)[TICK] > 0.1, "{f:?}");
        }
        for f in [
            Feel::Grass,
            Feel::Sand,
            Feel::WetSand,
            Feel::Mud,
            Feel::Rubber,
        ] {
            assert_eq!(at(f, 10.0, 0.0, 0.0)[TICK], 0.0, "{f:?}");
        }
        // Spray only from a slipping tyre on loose ground: none rolling or with the slip
        // of ordinary traction, some spinning.
        assert_eq!(at(Feel::Sand, 10.0, 0.5, 0.03)[SPRAY], 0.0);
        assert!(at(Feel::Sand, 10.0, 8.0, 0.03)[SPRAY] > 0.1);
        assert_eq!(at(Feel::Gravel, 10.0, 8.0, 0.0)[SPRAY], 0.0);
        // Suck only on wet ground, more as the wheel sinks in.
        assert_eq!(at(Feel::Gravel, 3.0, 0.0, 0.0)[SUCK], 0.0);
        assert!(at(Feel::Mud, 3.0, 0.0, 0.06)[SUCK] > 2.0 * at(Feel::Mud, 3.0, 0.0, 0.0)[SUCK]);
        // The bed's centre: brightest on asphalt, dull on grass and mud, lower sunk in.
        let hz = |f: Feel| bed_centre(&Mix::pure(f), 0.0);
        assert!(hz(Feel::Rubber) > hz(Feel::Gravel));
        assert!(hz(Feel::Gravel) > hz(Feel::Earth));
        assert!(hz(Feel::Earth) > hz(Feel::Grass));
        assert!(hz(Feel::Grass) > hz(Feel::Mud));
        assert!(bed_centre(&Mix::pure(Feel::Mud), 0.08) < 0.7 * hz(Feel::Mud));
        assert!(bed_centre(&Mix::pure(Feel::Mud), f32::NAN).is_finite());
        // Drumming of the wheel's travel off the asphalt only.
        let bump = |f: Feel| {
            ground_voice(&WheelGround {
                mix: Mix::pure(f),
                v: 5.0,
                slide: 0.0,
                load: 1.0,
                sink: 0.0,
                bump: 0.5,
            })[DRUM]
        };
        assert_eq!(bump(Feel::Rubber), 0.0);
        assert!(bump(Feel::Grass) > 0.5);
        // A wheel half way across a border: between the two, layer by layer.
        let mut m = Mix::pure(Feel::Gravel);
        m.step(
            Feel::Sand,
            crate::feel::CROSSFADE_S * std::f32::consts::LN_2,
        );
        let half = ground_voice(&WheelGround {
            mix: m,
            v: 10.0,
            slide: 2.0,
            load: 1.0,
            sink: 0.0,
            bump: 0.0,
        });
        let (g, s) = (
            at(Feel::Gravel, 10.0, 2.0, 0.0),
            at(Feel::Sand, 10.0, 2.0, 0.0),
        );
        for l in 0..LAYERS {
            assert!((half[l] - 0.5 * (g[l] + s[l])).abs() < 1e-3, "layer {l}");
        }
    }

    /// The rubber's share: on asphalt the axle voice is exactly what it was without it,
    /// on loose ground silent, on rock half way.
    #[test]
    fn rubber_share_of_the_squeal() {
        let with = |r: f32| {
            axle_voice(
                [WheelSlip {
                    alpha: deg(12.0),
                    kappa: 0.0,
                    fz: 1500.0,
                    rubber: r,
                }; 2],
                20.0,
                1500.0,
            )
        };
        let asphalt = with(1.0);
        assert!(asphalt.squeal > 0.5);
        assert_eq!(with(0.0), AxleVoice::default());
        let rock = with(0.5);
        assert!((rock.squeal - 0.5 * asphalt.squeal).abs() < 1e-6);
        assert!((rock.scrub - 0.5 * asphalt.scrub).abs() < 1e-6);
        assert_eq!(with(f32::NAN), AxleVoice::default());
    }

    fn render_ground(target: [[f32; GROUND_PARAMS]; 4], n: usize) -> (Vec<f32>, Vec<f32>) {
        let params = Arc::new(GroundAudioParams::default());
        for (w, t) in target.iter().enumerate() {
            for (i, x) in t.iter().enumerate() {
                store(&params.wheel[w][i], *x);
            }
        }
        store(&params.volume, GROUND_VOLUME);
        let mut d = GroundSound { params }.decoder();
        let (mut l, mut r) = (Vec::new(), Vec::new());
        for _ in 0..n {
            l.push(d.next().unwrap());
            r.push(d.next().unwrap());
        }
        (l, r)
    }

    /// The power of `x` (44.1 kHz) at each whole frequency from 40 to 300 Hz, each the mean
    /// over the five round it.
    fn low_spectrum(x: &[f32]) -> Vec<(f32, f32)> {
        let raw: Vec<f32> = (38..=302)
            .map(|f| {
                let w = std::f32::consts::TAU * f as f32 / 44_100.0;
                let (mut re, mut im) = (0.0f64, 0.0f64);
                for (i, v) in x.iter().enumerate() {
                    let (s, c) = (w * i as f32).sin_cos();
                    re += (*v * c) as f64;
                    im += (*v * s) as f64;
                }
                ((re * re + im * im) / (x.len() as f64).powi(2)) as f32
            })
            .collect();
        (2..raw.len() - 2).map(|i| ((38 + i) as f32, raw[i - 2..=i + 2].iter().sum::<f32>() / 5.0)).collect()
    }

    /// Setts: a rumble at the rate the tyre meets the stones, its speed over their pitch
    /// (83 Hz at 30 km/h, 139 Hz at 50 km/h); none on asphalt; silent at rest.
    #[test]
    fn setts_rumble_at_the_stones_rate() {
        use crate::feel::Feel;
        let voice = |f: Feel, kmh: f32| {
            let g = WheelGround { mix: Mix::pure(f), v: kmh / 3.6, slide: 0.0, load: 1.0, sink: 0.0, bump: 0.0 };
            let mut t = [0.0; GROUND_PARAMS];
            t[..LAYERS].copy_from_slice(&ground_voice(&g));
            t[LAYERS] = g.v;
            t[LAYERS + 2] = coarseness(&g.mix);
            t[LAYERS + 3] = bed_centre(&g.mix, 0.0);
            let (l, _) = render_ground([t, [0.0; GROUND_PARAMS], [0.0; GROUND_PARAMS], [0.0; GROUND_PARAMS]], 3 * 44_100);
            l[44_100..].to_vec()
        };
        // (the band within 5 Hz of the rate against the mean of 40 to 300 Hz)
        let stands_out = |sp: &[(f32, f32)], f0: f32| {
            let mean = sp.iter().map(|p| p.1).sum::<f32>() / sp.len() as f32;
            let band: Vec<f32> = sp.iter().filter(|p| (p.0 - f0).abs() <= 5.0).map(|p| p.1).collect();
            band.iter().sum::<f32>() / band.len() as f32 / mean
        };
        for kmh in [30.0f32, 50.0] {
            let f0 = kmh / 3.6 / m7_scene::setts::PITCH as f32;
            let sp = low_spectrum(&voice(Feel::Setts, kmh));
            let peak = sp.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
            println!("setts at {kmh} km/h: the rate {f0:.1} Hz, the voice's peak {peak} Hz, {:.1} times the mean of 40-300 Hz; asphalt {:.1} times", stands_out(&sp, f0), stands_out(&low_spectrum(&voice(Feel::Rubber, kmh)), f0));
            assert!((peak - f0).abs() <= 5.0, "{kmh} km/h: peak at {peak} Hz, the stones' rate {f0}");
            assert!(stands_out(&sp, f0) > 3.0);
            assert!(stands_out(&low_spectrum(&voice(Feel::Rubber, kmh)), f0) < 2.0);
        }
        assert!((30.0f32 / 3.6 / m7_scene::setts::PITCH as f32 - 83.3).abs() < 0.1);
        assert!((50.0f32 / 3.6 / m7_scene::setts::PITCH as f32 - 138.9).abs() < 0.1);
        assert!(voice(Feel::Setts, 0.0).iter().all(|&x| x == 0.0));
        let g = ground_voice(&WheelGround { mix: Mix::pure(Feel::Setts), v: 10.0, slide: 0.0, load: 1.0, sink: 0.0, bump: 0.0 });
        assert!(g[SETT] > 0.05 && g[TICK] == 0.0 && g[DRUM] == 0.0, "{g:?}");
    }

    #[test]
    fn ground_layers_bounded_and_balanced() {
        let n = 44_100;
        let (l, r) = render_ground([[0.0; GROUND_PARAMS]; 4], 4410);
        assert!(l.iter().chain(&r).all(|&x| x == 0.0));
        let (mut levels, mut peaks) = (Vec::new(), Vec::new());
        for layer in 0..LAYERS {
            let mut t = [[0.0; GROUND_PARAMS]; 4];
            t[0][layer] = 1.0;
            t[0][LAYERS] = 10.0;
            t[0][LAYERS + 1] = 5.0;
            t[0][LAYERS + 3] = 500.0;
            let (l, r) = render_ground(t, n);
            assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
            let level = rms(&l[n / 2..]) / GROUND_VOLUME;
            levels.push(level);
            // Hardly touched by the voice's soft limits (1.5 before the volume and the
            // pan; the crunch's own at 4).
            let peak = l.iter().fold(0.0f32, |m, x| m.max(x.abs())) / GROUND_VOLUME;
            peaks.push(peak);
            // The front left wheel: louder on the left.
            assert!(rms(&l[n / 2..]) > 1.5 * rms(&r[n / 2..]), "layer {layer}");
        }
        for (layer, (lv, pk)) in levels.iter().zip(&peaks).enumerate() {
            assert!(*lv > 0.1 && *lv < 0.5, "levels {levels:?}");
            // (the crunch's loud stones, a heavy tail by design, have a limit of their own
            // at 4: by its tanh, a peak of 2.7 there is squashed by about 1.5 dB)
            let most = if layer == TICK { 2.7 } else { 1.3 };
            assert!(*pk < most, "levels {levels:?} peaks {peaks:?}");
        }
        // All four wheels, every layer full: still bounded.
        let (l, r) = render_ground(
            [[1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 30.0, 20.0, 1.0, 1500.0]; 4],
            n,
        );
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
    }

    /// The spray's level wanders (streams of grains): over 50 ms windows its level
    /// spreads by more than plain noise would.
    #[test]
    fn spray_wanders() {
        let n = 3 * 44_100;
        let mut t = [[0.0; GROUND_PARAMS]; 4];
        t[0][SPRAY] = 1.0;
        t[0][LAYERS] = 5.0;
        t[0][LAYERS + 1] = 8.0;
        t[0][LAYERS + 3] = 300.0;
        let (l, _) = render_ground(t, n);
        let db: Vec<f32> = l[44_100..]
            .chunks_exact(2205)
            .map(|w| 20.0 * rms(w).log10())
            .collect();
        let mean = db.iter().sum::<f32>() / db.len() as f32;
        let sd = (db.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / db.len() as f32).sqrt();
        assert!(sd > 1.5, "spread {sd} dB");
    }

    /// A wheel crossing from gravel to sand every 0.3 s for 3 s, at 60 frames a second
    /// through `Mix`: bounded and audible throughout.
    #[test]
    fn crossing_borders_is_smooth() {
        use crate::feel::Feel;
        let params = Arc::new(GroundAudioParams::default());
        store(&params.volume, GROUND_VOLUME);
        let mut d = GroundSound {
            params: params.clone(),
        }
        .decoder();
        let mut mix = Mix::pure(Feel::Gravel);
        let mut out = Vec::new();
        for frame in 0..180 {
            let f = if (frame / 18) % 2 == 0 {
                Feel::Gravel
            } else {
                Feel::Sand
            };
            mix.step(f, 1.0 / 60.0);
            let g = WheelGround {
                mix,
                v: 10.0,
                slide: 1.0,
                load: 1.0,
                sink: 0.02,
                bump: 0.0,
            };
            let inp = WheelInputs {
                slip: [WheelSlip::default(); 4],
                ground: [g; 4],
                v: 10.0,
            };
            store_wheels(&TyreAudioParams::default(), &params, &inp);
            for _ in 0..735 {
                out.push(d.next().unwrap());
                d.next();
            }
        }
        assert!(out.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
        // (about -43 dBFS at 36 km/h: the ground under the engine, as mixed)
        let level = rms(&out[44_100..]);
        assert!(level > 0.003, "{level}");
    }

    /// What the voices cost the audio thread: one second of each source rendered, all
    /// four ground voices with every layer playing (their worst case), against the 1 s of
    /// real time it lasts.
    /// `cargo test --release -p m7-app voice_costs -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn voice_costs() {
        let gp = Arc::new(GroundAudioParams::default());
        for w in 0..4 {
            for i in 0..GROUND_PARAMS {
                store(&gp.wheel[w][i], if i < LAYERS { 0.8 } else { 10.0 });
            }
            store(&gp.wheel[w][LAYERS + 2], 0.5);
            store(&gp.wheel[w][LAYERS + 3], 500.0);
        }
        store(&gp.volume, GROUND_VOLUME);
        let tp = Arc::new(TyreAudioParams::default());
        for a in 0..2 {
            for i in 0..4 {
                store(&tp.axle[a][i], if i < 3 { 0.7 } else { 8.0 });
            }
        }
        store(&tp.volume, TYRE_VOLUME);
        let time = |d: &mut dyn Iterator<Item = f32>| {
            let t0 = std::time::Instant::now();
            let mut acc = 0.0f32;
            for _ in 0..(2 * 44_100) {
                acc += d.next().unwrap();
            }
            std::hint::black_box(acc);
            t0.elapsed().as_secs_f64() * 1e3
        };
        let mut g = GroundSound { params: gp }.decoder();
        let mut t = TyreSound { params: tp }.decoder();
        let (gm, tm) = (time(&mut g), time(&mut t));
        let quiet = Arc::new(GroundAudioParams::default());
        store(&quiet.volume, GROUND_VOLUME);
        let qm = time(&mut GroundSound { params: quiet }.decoder());
        println!(
            "1 s of stereo: ground voices {gm:.2} ms ({:.2} % of a core), silent {qm:.2} ms; tyre voices {tm:.2} ms",
            gm / 10.0
        );
    }

    /// The audio thread allocates nothing while it plays: every source, every layer.
    #[test]
    fn no_allocation_in_the_audio_callback() {
        let gp = Arc::new(GroundAudioParams::default());
        for w in 0..4 {
            for i in 0..GROUND_PARAMS {
                store(&gp.wheel[w][i], if i < LAYERS { 0.8 } else { 10.0 });
            }
            store(&gp.wheel[w][LAYERS + 3], 500.0);
        }
        store(&gp.volume, GROUND_VOLUME);
        let tp = Arc::new(TyreAudioParams::default());
        for a in 0..2 {
            for i in 0..4 {
                store(&tp.axle[a][i], if i < 3 { 0.7 } else { 8.0 });
            }
        }
        store(&tp.volume, TYRE_VOLUME);
        let ep = Arc::new(EngineParams::default());
        store(&ep.rpm, 4000.0);
        store(&ep.volume, 0.2);
        turbo::store_parts(&ep.turbo, [1467.0, 0.1, 0.3, 0.2, 0.1, 0.5]);
        let mut g = GroundSound { params: gp }.decoder();
        let mut t = TyreSound { params: tp }.decoder();
        let mut e = EngineSound { params: ep }.decoder();
        let before = crate::alloc_count::here();
        let mut acc = 0.0;
        for _ in 0..44_100 {
            acc += g.next().unwrap() + t.next().unwrap() + e.next().unwrap();
        }
        assert_eq!(
            crate::alloc_count::here() - before,
            0,
            "allocations in the audio callback"
        );
        assert!(acc.is_finite());
    }

    #[test]
    fn synthesis_is_bounded_smooth_and_balanced() {
        let n = 44_100;
        // Silence in, silence out.
        let (l, _) = render([[0.0; 4]; 2], 4410);
        assert!(l.iter().all(|&x| x == 0.0));
        // Each component alone at full intensity: audible, comparable loudness, bounded.
        let mut levels = Vec::new();
        for comp in 0..3 {
            for axle in 0..2 {
                let mut t = [[0.0; 4]; 2];
                t[axle][comp] = 1.0;
                t[axle][3] = 8.0;
                let (l, r) = render(t, n);
                let tail = &l[n / 2..];
                assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
                let level = rms(tail) / TYRE_VOLUME;
                levels.push(level);
                // No clicks: sample-to-sample steps stay small at the onset.
                let step = l[..2000]
                    .windows(2)
                    .map(|w| (w[1] - w[0]).abs())
                    .fold(0.0, f32::max);
                assert!(step < 0.1, "comp {comp} axle {axle}: step {step}");
                if axle == 1 {
                    // Rear is spread across the channels, front is centred.
                    assert!(l != r);
                } else {
                    assert_eq!(l, r);
                }
            }
        }
        for lv in &levels {
            assert!(*lv > 0.2 && *lv < 0.6, "levels {levels:?}");
        }
    }
}
