//! Synthesised engine note: a streaming audio source whose pitch follows the firing
//! frequency of the engine (from its firing angles: rpm / 30 for the four-cylinders, rpm /
//! 60 for the city car's twin whose pistons rise together) and whose loudness and edge
//! follow throttle. A gearbox without synchromesh adds the rattle of clashing dogs.
//! A second source synthesises tyre scrub / squeal / wheelspin per axle from the slip
//! telemetry. Parameters cross to the audio thread through atomics.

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
        // Intake/exhaust hiss with throttle.
        self.noise = self.noise.wrapping_mul(1664525).wrapping_add(1013904223);
        let n = (self.noise >> 9) as f32 / (1u32 << 23) as f32 - 1.0;
        self.lp += (n - self.lp) * 0.15;
        s += self.lp * w[5] * self.load;
        let out = s * self.vol * (0.35 + 0.65 * self.load);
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
// Off the asphalt a tyre does not squeal: the ground it rolls over and slips on makes the
// noise. Each wheel has its own voice (left wheels to the left, right to the right), with
// seven layers synthesised from noise, grains and impulses (no recordings):
//
// - crunch: stones and grit rolled over and ground against each other. A stream of grains
//   (each a burst of noise with a 3 ms decay through a band-pass picked at random in
//   1.2-3.8 kHz, lower on coarse ballast and rock), grains per second rising with the
//   rolling speed (one stone every few centimetres of tread: 60 + 90 per m/s, at most
//   3000).
// - scatter: stones thrown by a slipping tyre against the wheel arch and the floor.
//   Sparse pings: an impulse rings a narrow band-pass (2.5-6.5 kHz, a few ms), 3 + 9 per
//   m/s of sliding speed, at most 120 a second.
// - hiss: sand grains sheared and sprayed. Noise through a wide band-pass at 3.5 kHz,
//   its level wandering slowly (streams of grains, about 15 Hz).
// - swish: grass blades brushing the tread and the sidewall. Noise through a band-pass
//   at 1.9 kHz (rising a little with speed), fluttering (low-passed noise, rectified,
//   tens of Hz).
// - thud: lumps, tufts and clods under the tyre. Impulses ringing a low resonance at
//   60-120 Hz (about 25 ms), 0.5 + 1.2 per m/s of rolling speed, at most 30 a second.
// - squelch: wet ground sucking at the tread. Grains of noise through a resonant
//   band-pass whose centre glides down from 450-850 Hz to 110 Hz in about 40 ms, the
//   grain swelling over a few ms and dying in 60 ms; 1.5 + 0.25 per m/s rolling + 1.5
//   per m/s sliding, at most 25 a second.
// - drum: the rumble of rough ground and ruts through the wheel into the body. Noise
//   through a low-pass at 55 Hz.
//
// How loud each layer is comes from the ground kind under the wheel (`feel`, crossfaded)
// and the wheel's own state: a rolling term (load and speed), a sliding term (load and
// the contact patch's sliding speed) and a sinkage term (load and the rut's depth), with
// one coefficient table per kind (`GROUND_RECIPE`), plus the drumming of the wheel's
// vertical travel off the asphalt. All of these are sound design choices, not
// measurements: the levels were set so each layer alone is about as loud as the asphalt
// squeal at full intensity, and the mix has to be judged by ear.

use crate::feel::{Feel, Mix, FEELS};

/// The ground voice's layers.
pub const CRUNCH: usize = 0;
pub const SCATTER: usize = 1;
pub const HISS: usize = 2;
pub const SWISH: usize = 3;
pub const THUD: usize = 4;
pub const SQUELCH: usize = 5;
pub const DRUM: usize = 6;
pub const LAYERS: usize = 7;
/// Per-wheel parameters sent to the audio thread: the layers, then the rolling speed
/// [m/s], the sliding speed [m/s] and the coarseness of the stones (0 fine gravel, 1
/// ballast and rock).
const GROUND_PARAMS: usize = LAYERS + 3;
/// Master level of the ground voices (the tyre voices' level).
const GROUND_VOLUME: f32 = 0.22;

/// Per kind of ground, per layer: (rolling, sliding, sinkage) coefficients (see the
/// section's head; choices, to be judged by ear).
const GROUND_RECIPE: [[[f32; 3]; LAYERS]; FEELS] = {
    const Z: [f32; 3] = [0.0; 3];
    [
        // Rubber (asphalt, concrete): the tyre voices only.
        [Z, Z, Z, Z, Z, Z, Z],
        // Rock: a drumming roll, a little grit (and half the rubber's squeal).
        [
            [0.05, 0.25, 0.0],
            [0.0, 0.2, 0.0],
            Z,
            Z,
            Z,
            Z,
            [0.55, 0.2, 0.0],
        ],
        // Ballast: a coarse crunch, stones thrown, some drumming.
        [
            [0.6, 0.7, 0.0],
            [0.15, 0.7, 0.0],
            Z,
            Z,
            [0.1, 0.0, 0.0],
            Z,
            [0.3, 0.1, 0.0],
        ],
        // Gravel: crunch rolling, scatter and a little hiss of grit sliding.
        [
            [0.5, 0.8, 0.0],
            [0.05, 0.9, 0.0],
            [0.0, 0.2, 0.0],
            Z,
            Z,
            Z,
            [0.1, 0.0, 0.0],
        ],
        // Grass: swish, the odd thud; soaked ground squelches as the tyre sinks.
        [
            Z,
            Z,
            Z,
            [0.35, 0.85, 0.0],
            [0.25, 0.1, 0.3],
            [0.0, 0.0, 0.3],
            Z,
        ],
        // Earth: thud of clods, twigs, soil sprayed when sliding.
        [
            [0.12, 0.15, 0.0],
            Z,
            [0.0, 0.35, 0.0],
            [0.15, 0.45, 0.0],
            [0.4, 0.15, 0.3],
            [0.0, 0.0, 0.3],
            Z,
        ],
        // Clay: a heavier thud, sticky squelch.
        [
            Z,
            Z,
            Z,
            [0.0, 0.2, 0.0],
            [0.35, 0.1, 0.3],
            [0.05, 0.5, 0.5],
            Z,
        ],
        // Dry sand: hiss, a soft thud as the tyre ploughs.
        [
            [0.05, 0.1, 0.0],
            Z,
            [0.25, 0.9, 0.3],
            Z,
            [0.0, 0.0, 0.25],
            Z,
            Z,
        ],
        // Wet sand: a softer hiss, some squelch.
        [
            Z,
            Z,
            [0.12, 0.55, 0.2],
            Z,
            [0.1, 0.0, 0.2],
            [0.0, 0.25, 0.35],
            Z,
        ],
        // Mud: squelch above all.
        [Z, Z, Z, Z, [0.15, 0.1, 0.3], [0.15, 0.9, 0.8], Z],
    ]
};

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
        fin(w.v).abs(),
        fin(w.slide).abs(),
        fin(w.sink).max(0.0),
        fin(w.bump).abs(),
    );
    let load = fin(w.load).clamp(0.0, 1.5);
    if load <= 0.0 {
        return out;
    }
    let roll = load * smoothstep(0.3, 2.0, v) * (0.3 + 0.7 * (v / 20.0).min(1.5));
    let slip = load * smoothstep(0.3, 3.0, slide) * (0.5 + 0.5 * (slide / 8.0).min(1.5));
    let rut = load * (sink / 0.06).min(1.5) * smoothstep(0.2, 2.0, v + slide);
    for (f, wt) in w.mix.w.iter().enumerate() {
        if *wt <= 0.0 {
            continue;
        }
        for (l, c) in GROUND_RECIPE[f].iter().enumerate() {
            out[l] += wt * (c[0] * roll + c[1] * slip + c[2] * rut);
        }
    }
    // Drumming of the wheel's travel (ruts, rough ground) wherever it is not asphalt.
    out[DRUM] += (1.0 - w.mix.rubber()) * 0.6 * load * (bump / 0.25).min(1.0);
    for x in &mut out {
        *x = x.clamp(0.0, 1.0);
    }
    out
}

/// Coarseness of the stones under a wheel (crunch pitch): ballast and rock.
fn coarseness(m: &Mix) -> f32 {
    (m.w[Feel::Ballast.index()] + m.w[Feel::Rock.index()]).clamp(0.0, 1.0)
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
    crunch: Svf,
    crunch_env: f32,
    crunch_k: f32,
    scatter: Svf,
    scatter_k: f32,
    hiss: Svf,
    hiss_am: f32,
    swish: Svf,
    flutter: f32,
    thud: Svf,
    thud_k: f32,
    squelch: Svf,
    squelch_env: f32,
    squelch_att: f32,
    squelch_f: f32,
    drum: Svf,
    /// Fixed filter coefficients: hiss band, drum low-pass.
    hiss_k: f32,
    drum_k: f32,
    /// Per-sample decay factors: crunch grain, squelch grain, squelch glide.
    d_crunch: f32,
    d_squelch: f32,
    d_glide: f32,
}

/// Output gains of the layers: each alone at full intensity comes out about as loud as
/// the tyre voices' components (`ground_layers_bounded_and_balanced`).
const LAYER_GAIN: [f32; LAYERS] = [1.6, 45.0, 0.72, 2.6, 700.0, 21.0, 120.0];

impl GroundVoice {
    fn new(seed: u32, pan: [f32; 2], fs: f32) -> GroundVoice {
        GroundVoice {
            p: [0.0; GROUND_PARAMS],
            noise: Lcg(seed),
            pan,
            crunch: Svf::default(),
            crunch_env: 0.0,
            crunch_k: svf_k(2500.0, fs),
            scatter: Svf::default(),
            scatter_k: svf_k(4000.0, fs),
            hiss: Svf::default(),
            hiss_am: 0.0,
            swish: Svf::default(),
            flutter: 0.0,
            thud: Svf::default(),
            thud_k: svf_k(90.0, fs),
            squelch: Svf::default(),
            squelch_env: 0.0,
            squelch_att: 0.0,
            squelch_f: 110.0,
            drum: Svf::default(),
            hiss_k: svf_k(3500.0, fs),
            drum_k: svf_k(55.0, fs),
            d_crunch: (-1.0 / (0.003 * fs)).exp(),
            d_squelch: (-1.0 / (0.060 * fs)).exp(),
            d_glide: (-1.0 / (0.040 * fs)).exp(),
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
        // before, `feel::Mix`); speeds follow the same way.
        for (p, t) in self.p.iter_mut().zip(target) {
            *p += (t - *p) * 0.001;
        }
        let lv = &self.p;
        let level: f32 = lv[..LAYERS].iter().sum();
        if level < 1e-4 {
            // Silent: reset the filters and grains (they would only ring down).
            self.crunch = Svf::default();
            self.scatter = Svf::default();
            self.hiss = Svf::default();
            self.swish = Svf::default();
            self.thud = Svf::default();
            self.squelch = Svf::default();
            self.drum = Svf::default();
            self.crunch_env = 0.0;
            self.squelch_env = 0.0;
            return [0.0, 0.0];
        }
        let (v, slide, coarse) = (
            lv[LAYERS].clamp(0.0, 60.0),
            lv[LAYERS + 1].clamp(0.0, 60.0),
            lv[LAYERS + 2].clamp(0.0, 1.0),
        );
        let l = [lv[0], lv[1], lv[2], lv[3], lv[4], lv[5], lv[6]];
        let n = self.noise.next();
        let mut s = 0.0;
        if l[CRUNCH] > 1e-5 {
            if self.event((60.0 + 90.0 * (v + slide)).min(3000.0), fs) {
                self.crunch_env = 0.5 + 0.5 * self.uni();
                let fc = (1200.0 + 2600.0 * self.uni()) * (1.0 - 0.45 * coarse);
                self.crunch_k = svf_k(fc, fs);
            }
            s += l[CRUNCH]
                * LAYER_GAIN[CRUNCH]
                * self.crunch.bp(n * self.crunch_env, self.crunch_k, 0.8);
            self.crunch_env *= self.d_crunch;
        }
        if l[SCATTER] > 1e-5 {
            let mut x = 0.0;
            if self.event((3.0 + 9.0 * slide).min(120.0), fs) {
                x = 0.4 + 0.6 * self.uni();
                self.scatter_k = svf_k(2500.0 + 4000.0 * self.uni(), fs);
            }
            s += l[SCATTER] * LAYER_GAIN[SCATTER] * self.scatter.bp(x, self.scatter_k, 0.04);
        }
        if l[HISS] > 1e-5 {
            let r = self.noise.next().abs();
            self.hiss_am += (r - self.hiss_am) * 0.002;
            s += l[HISS]
                * LAYER_GAIN[HISS]
                * self.hiss.bp(n, self.hiss_k, 1.3)
                * (0.5 + self.hiss_am);
        }
        if l[SWISH] > 1e-5 {
            self.flutter += (n - self.flutter) * 0.01;
            let am = (0.4 + 3.0 * self.flutter.abs()).min(1.5);
            let k = svf_k(1900.0 * (1.0 + 0.02 * v.min(30.0)), fs);
            s += l[SWISH] * LAYER_GAIN[SWISH] * self.swish.bp(n, k, 0.7) * am;
        }
        if l[THUD] > 1e-5 {
            let mut x = 0.0;
            if self.event((0.5 + 1.2 * v).min(30.0), fs) {
                x = 0.5 + 0.5 * self.uni();
                self.thud_k = svf_k(60.0 + 60.0 * self.uni(), fs);
            }
            s += l[THUD] * LAYER_GAIN[THUD] * self.thud.bp(x, self.thud_k, 0.12);
        }
        if l[SQUELCH] > 1e-5 {
            if self.event((1.5 + 0.25 * v + 1.5 * slide).min(25.0), fs) {
                self.squelch_env = 0.6 + 0.4 * self.uni();
                self.squelch_att = 0.0;
                self.squelch_f = 450.0 + 400.0 * self.uni();
            }
            self.squelch_att += (1.0 - self.squelch_att) * 0.01;
            self.squelch_f = 110.0 + (self.squelch_f - 110.0) * self.d_glide;
            // (small-angle coefficient: the centre stays below 1 kHz)
            let k = std::f32::consts::TAU * self.squelch_f / fs;
            let x = n * self.squelch_env * self.squelch_att;
            s += l[SQUELCH] * LAYER_GAIN[SQUELCH] * self.squelch.bp(x, k, 0.1);
            self.squelch_env *= self.d_squelch;
        }
        if l[DRUM] > 1e-5 {
            s += l[DRUM] * LAYER_GAIN[DRUM] * self.drum.lp(n, self.drum_k, 0.6) * 0.05;
        }
        // A soft limit at 1.5 (the grains' peaks round off instead of clipping).
        let s = 1.5 * (s / 1.5).tanh();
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
    let t = sim.car.telemetry();
    let vel = sim.car.velocity();
    let v = (vel.x * vel.x + vel.z * vel.z).sqrt() as f32;
    // Signed: backwards when reversing, so a reversing wheel's spin matches it.
    let vs = t.speed as f32;
    let p = sim.car.params();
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
    let p = sim.car.params();
    let fz: [f32; 4] = std::array::from_fn(|i| r.ch[ch::FZ + i]);
    let fz_nom = (fz.iter().sum::<f32>() / 4.0).max(500.0);
    let mut slip = [WheelSlip::default(); 4];
    let mut ground = [WheelGround::default(); 4];
    for i in 0..4 {
        // The wheel's world position: the chassis' plus the wheel's offset from it.
        let d = r.wheels[i].p - r.chassis.p;
        let radius = if i < 2 {
            p.tyre_front.radius
        } else {
            p.tyre_rear.radius
        };
        let (x, y, z) = (
            r.world[0] + d.x as f64,
            r.world[1] + d.y as f64 - radius,
            r.world[2] + d.z as f64,
        );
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
    rewind: Res<crate::telemetry::Rewind>,
    time: Res<Time>,
    mut st: Local<GroundState>,
) {
    use crate::rewind::ch;
    // Paused: silent, except a replay playing at 1x, which sounds like the recorded drive.
    let replay = if rewind.audible() {
        rewind.view.as_ref()
    } else {
        None
    };
    let silent = audio.muted || flags.frozen || (flags.paused && replay.is_none());
    let dt = time.delta_secs();
    let (rpm, load) = match replay {
        Some(r) => (r.ch[ch::RPM], r.ch[ch::THR_ACTUAL]),
        None => {
            let t = sim.0.car.telemetry();
            (t.rpm as f32, t.throttle_actual as f32)
        }
    };
    store(&audio.params.rpm, rpm);
    store(&audio.params.load, load.clamp(0.0, 1.0));
    let voice = sim.0.kind.voice();
    let w = [
        voice.orders[0],
        voice.orders[1],
        voice.orders[2],
        voice.orders[3],
        voice.edge,
        voice.hiss,
        voice.pulse,
        firing_order(sim.0.car.params().engine.firing_deg),
    ];
    for (a, x) in audio.params.voice.iter().zip(w) {
        store(a, x);
    }
    let vol = if silent { 0.0 } else { voice.volume };
    store(&audio.params.volume, vol);
    // Gears grinding (not recorded: silent in a replay).
    let grind = sim.0.car.gearbox().grind_rate as f32;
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
        let order = |k: CarKind| firing_order(k.params().engine.firing_deg);
        assert_eq!(order(CarKind::Roadster), 2.0);
        assert_eq!(order(CarKind::Hatchback4x4), 2.0);
        assert_eq!(order(CarKind::CityCar), 1.0);
        assert_eq!(CarKind::CityCar.params().engine.cylinders, 2);
        assert_eq!(firing_order(&[0.0]), 0.5);
        assert_eq!(firing_order(&[0.0, 180.0]), 0.5);
        assert_eq!(firing_order(&[0.0, 240.0, 480.0]), 1.5);
        // The pulse is the twin's alone.
        assert!(CarKind::CityCar.voice().pulse > 0.0);
        assert_eq!(CarKind::Roadster.voice().pulse, 0.0);
        assert_eq!(CarKind::Hatchback4x4.voice().pulse, 0.0);
        // The synthesised note repeats once per firing: at 3000 rpm the twin's period is
        // 1/50 s (882 samples), the four's 1/100 s.
        for (kind, period) in [(CarKind::CityCar, 882usize), (CarKind::Roadster, 441)] {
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

    /// Drive `sim` on `--autodrive` for `secs` at 60 frames a second, feeding the tyre and
    /// ground voices as the game does (`live_inputs`), and render them: interleaved stereo
    /// at 44.1 kHz, tyre voices and ground voices separately.
    fn render_drive(sim: &mut crate::sim::Sim, secs: usize) -> (Vec<f32>, Vec<f32>) {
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
                let raw = crate::input::autodrive(sim);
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
    /// written there as raw little-endian f32 stereo. The ground voices stay silent there.
    /// Ignored: the lot's autodrive keeps state in process-wide statics, so run it alone
    /// (`--test-threads=1`).
    #[test]
    #[ignore]
    fn lot_drive_raw() {
        let mut sim = crate::sim::Sim::new();
        let (tyre, ground) = render_drive(&mut sim, 12);
        assert!(ground.iter().all(|&x| x == 0.0));
        let out: Vec<u8> = tyre.iter().flat_map(|x| x.to_le_bytes()).collect();
        if let Some(path) = std::env::var_os("M7_FEEL_RAW") {
            std::fs::write(path, &out).unwrap();
        }
        // FNV-1a 64 of the bytes.
        let hash = out.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
            (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3)
        });
        assert_eq!(out.len(), 4_233_600);
        assert_eq!(
            hash, 0x35ed_5891_9b57_c095,
            "the asphalt tyre sound changed"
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

    /// Recordings of the training area's strips: the hatchback 4x4 on `--autodrive` from
    /// each strip's start point (down the lane, weaving on the throttle, braking hard),
    /// 14 s of the tyre and ground voices mixed, as `feel-STRIP.wav` in `$M7_FEEL_WAV`,
    /// with their spectrum figures printed.
    /// `M7_FEEL_WAV=DIR cargo test --release -p m7-app ground_wavs -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn ground_wavs() {
        let Some(dir) = std::env::var_os("M7_FEEL_WAV") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let area = crate::training::Area::new();
        println!("strip: rms, centroid Hz, power <250 / 250-1k / 1-4k / >4k Hz (tyres+ground; ground alone)");
        for key in [
            "asphalt", "gravel", "loam", "wet-sand", "dry-sand", "clay", "mud-pit", "deep-mud",
        ] {
            let mut sim = crate::sim::Sim::new();
            sim.set_car(crate::cars::CarKind::Hatchback4x4);
            let (p, yaw) = area.start(key).unwrap();
            sim.teleport(p, yaw);
            sim.ticks = 0;
            let (tyre, ground) = render_drive(&mut sim, 14);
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
        let area = crate::training::Area::new();
        let p = area.piece("gravel").unwrap();
        let x = crate::training::WALL_X - p.start_u - 12.0;
        sim.teleport([x, p.centre_z], std::f64::consts::PI);
        let hold = crate::shaping::RawInput {
            brake: 1.0,
            direct_pedals: true,
            ..Default::default()
        };
        for _ in 0..500 {
            sim.tick(&hold);
        }
        for _ in 0..3 {
            sim.queue_shift(false);
            for _ in 0..300 {
                sim.tick(&hold);
            }
        }
        assert_eq!(sim.car.telemetry().gear, -1);
        let go = crate::shaping::RawInput {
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
            let t = sim.car.telemetry();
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
        let top = |l: [f32; LAYERS]| (0..LAYERS).max_by(|a, b| l[*a].total_cmp(&l[*b])).unwrap();
        // Asphalt: the tyre voices only.
        assert_eq!(at(Feel::Rubber, 20.0, 5.0, 0.0), [0.0; LAYERS]);
        // Each ground's own character, rolling at 36 km/h and sliding.
        for (f, sink, rolling, sliding) in [
            (Feel::Gravel, 0.0, CRUNCH, CRUNCH),
            (Feel::Ballast, 0.0, CRUNCH, CRUNCH),
            (Feel::Rock, 0.0, DRUM, DRUM),
            (Feel::Grass, 0.0, SWISH, SWISH),
            (Feel::Earth, 0.0, THUD, SWISH),
            (Feel::Clay, 0.03, THUD, SQUELCH),
            (Feel::Sand, 0.03, HISS, HISS),
            (Feel::WetSand, 0.01, HISS, HISS),
            (Feel::Mud, 0.06, SQUELCH, SQUELCH),
        ] {
            let r = at(f, 10.0, 0.0, sink);
            let s = at(f, 10.0, 6.0, sink);
            assert_eq!(top(r), rolling, "{f:?} rolling {r:?}");
            assert_eq!(top(s), sliding, "{f:?} sliding {s:?}");
            assert!(
                s.iter().sum::<f32>() > r.iter().sum::<f32>(),
                "{f:?}: sliding is louder"
            );
            assert!(r.iter().chain(&s).all(|x| (0.0..=1.0).contains(x)));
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
        }
        // Gravel thrown only when sliding.
        assert!(at(Feel::Gravel, 10.0, 0.0, 0.0)[SCATTER] < 0.1);
        assert!(at(Feel::Gravel, 10.0, 6.0, 0.0)[SCATTER] > 0.5);
        // Sinking into mud deepens the squelch.
        assert!(
            at(Feel::Mud, 3.0, 0.0, 0.08)[SQUELCH] > 2.0 * at(Feel::Mud, 3.0, 0.0, 0.0)[SQUELCH]
        );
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
            let (l, r) = render_ground(t, n);
            assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
            let level = rms(&l[n / 2..]) / GROUND_VOLUME;
            levels.push(level);
            // Hardly touched by the voice's soft limit (1.5 before the volume and the
            // pan).
            let peak = l.iter().fold(0.0f32, |m, x| m.max(x.abs())) / GROUND_VOLUME;
            peaks.push(peak);
            // The front left wheel: louder on the left.
            assert!(rms(&l[n / 2..]) > 1.5 * rms(&r[n / 2..]), "layer {layer}");
        }
        for (lv, pk) in levels.iter().zip(&peaks) {
            assert!(*lv > 0.12 && *lv < 0.5, "levels {levels:?}");
            assert!(*pk < 1.3, "peaks {peaks:?}");
        }
        // All four wheels, every layer full: still bounded.
        let (l, r) = render_ground([[1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 30.0, 20.0, 1.0]; 4], n);
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
    }

    /// A wheel crossing from gravel to sand every 0.3 s for 3 s, at 60 frames a second
    /// through `Mix`: bounded, and no clicks (the largest step from one sample to the
    /// next stays that of the layers playing steadily).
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
        let level = rms(&out[44_100..]);
        assert!(level > 0.01, "{level}");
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
