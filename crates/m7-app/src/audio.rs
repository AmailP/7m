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
#[derive(Clone, Copy, Debug, Default)]
pub struct WheelSlip {
    /// Slip angle [rad].
    pub alpha: f32,
    /// Slip ratio (positive = driving / wheelspin).
    pub kappa: f32,
    /// Vertical load [N].
    pub fz: f32,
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
        if !(w.alpha.is_finite() && w.kappa.is_finite() && w.fz.is_finite()) {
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
        let g = 0.5 * load * gate;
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

fn start(
    mut commands: Commands,
    mut assets: ResMut<Assets<EngineSound>>,
    mut tyres: ResMut<Assets<TyreSound>>,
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
}

fn feed(
    sim: Res<SimRes>,
    audio: Res<EngineAudio>,
    tyre: Res<TyreAudio>,
    flags: Res<crate::UiFlags>,
    rewind: Res<crate::telemetry::Rewind>,
) {
    use crate::rewind::ch;
    // Paused: silent, except a replay playing at 1x, which sounds like the recorded drive.
    let replay = if rewind.audible() {
        rewind.view.as_ref()
    } else {
        None
    };
    let silent = audio.muted || flags.frozen || (flags.paused && replay.is_none());
    let (rpm, load, v, wheels): (f32, f32, f32, [WheelSlip; 4]) = match replay {
        Some(r) => (
            r.ch[ch::RPM],
            r.ch[ch::THR_ACTUAL],
            r.ch[ch::SPEED_H],
            std::array::from_fn(|i| WheelSlip {
                alpha: r.ch[ch::ALPHA + i].to_radians(),
                kappa: r.ch[ch::KAPPA + i],
                fz: r.ch[ch::FZ + i],
            }),
        ),
        None => {
            let t = sim.0.car.telemetry();
            let vel = sim.0.car.velocity();
            let w = &t.wheels;
            (
                t.rpm as f32,
                t.throttle_actual as f32,
                (vel.x * vel.x + vel.z * vel.z).sqrt() as f32,
                std::array::from_fn(|i| WheelSlip {
                    alpha: w[i].alpha as f32,
                    kappa: w[i].kappa as f32,
                    fz: w[i].fz as f32,
                }),
            )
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

    let fz_nom = (wheels.iter().map(|x| x.fz).sum::<f32>() / 4.0).max(500.0);
    for (a, pair) in [[0, 1], [2, 3]].into_iter().enumerate() {
        let voice = axle_voice([wheels[pair[0]], wheels[pair[1]]], v, fz_nom);
        for (i, x) in [voice.scrub, voice.squeal, voice.spin, voice.slide]
            .into_iter()
            .enumerate()
        {
            store(&tyre.params.axle[a][i], x);
        }
    }
    store(&tyre.params.volume, if silent { 0.0 } else { TYRE_VOLUME });
}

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
