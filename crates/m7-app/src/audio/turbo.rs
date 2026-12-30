//! What a turbocharger adds to the engine's sound. The physics' own state drives it (`m7_physics::turbo`: the rotor's speed and the
//! pressure), so the lag is heard as it is: the whistle climbs while the rotor spools up. An engine without one adds nothing.
//!
//! Five parts, each with its strength in the car's voice (`cars::TurboVoice`):
//! - the whistle: a tone at the turns of the rotor per second, and a weaker one at twice that (88,000 rpm is 1467 Hz), by the root of
//!   the compressor's power. The tone of the blades passing, about a dozen times higher, is left out: a simplification;
//! - the rush of the air into the compressor: broad noise, by its flow and pressure;
//! - the air that goes back round the compressor: when the throttle shuts, or in surge. Broad noise about 2000 Hz (papers on surge
//!   noise in cars put it above 1000);
//! - the exhaust that goes round the turbine by the open wastegate;
//! - the exhaust's pulses, smoothed by the turbine.
//!
//! Which quantity drives a part follows the physics. The strengths, the noises' pitch and the share of the second tone are assumed,
//! set by their level beside the engine (`sound_lab::turbo_pull` prints it), the whistle's by the spectrum of recordings of road cars.

use super::{load, store, svf_k, Lcg, Svf};
use crate::cars::TurboVoice;
use std::sync::atomic::AtomicU32;

/// The rotor's turns per second; the whistle, the rush, the air going back, the wastegate; the exhaust's smoothing.
pub const PARTS: usize = 6;

/// A strength is a part's loudness beside the engine's at this air flow [kg/s] or this power [W] (about a 2.5 litre car's
/// at full boost and 3000 rpm).
const FLOW: f64 = 0.1;
const POWER: f64 = 8000.0;

/// The noises' middles [Hz] and width (1 / Q); the second tone's share; what the turbine lets by of the pulses [Hz].
const RUSH_HZ: f32 = 900.0;
const BACK_HZ: f32 = 2000.0;
const GATE_HZ: f32 = 500.0;
const WIDE: f32 = 1.2;
const SECOND: f32 = 0.3;
const SOFT_HZ: f32 = 350.0;

/// What is heard of the turbocharger at this moment: throttle 0..1, rotor [rpm], pressure above the ambient [Pa]. All zero
/// without one.
pub fn heard(engine: &m7_physics::engine::EngineParams, voice: &TurboVoice, rpm: f64, throttle: f64, rotor_rpm: f64, gauge: f64) -> [f32; PARTS] {
    const RPM: f64 = std::f64::consts::TAU / 60.0;
    let Some(f) = engine.blow(rpm * RPM, throttle, 1.0, rotor_rpm * RPM, gauge) else {
        return [0.0; PARTS];
    };
    let air = f.air_in.max(0.0);
    let loud = |power: f64| (power.max(0.0) / POWER).sqrt() as f32;
    let around = f.air_back / (f.air_back + air).max(1e-9);
    [
        (rotor_rpm.max(0.0) / 60.0) as f32,
        voice.whistle * loud(f.compressor),
        voice.rush * (air / FLOW * (1.0 + gauge.max(0.0) / m7_physics::turbo::P0)) as f32,
        voice.back * loud(f.compressor * around),
        voice.gate * (f.spilled / FLOW) as f32,
        voice.soft.min(1.0),
    ]
}

/// The turbocharger's share of the engine's decoder.
pub struct TurboDecoder {
    target: [f32; PARTS],
    now: [f32; PARTS],
    on: bool,
    phase: f32,
    smooth: f32,
    noise: Lcg,
    rush: Svf,
    back: Svf,
    gate: Svf,
    /// The filters' coefficients, and the share of each sample the smoothed exhaust takes in.
    k: [f32; 4],
    sample: f32,
}

impl TurboDecoder {
    pub fn new(fs: f32) -> TurboDecoder {
        TurboDecoder {
            target: [0.0; PARTS],
            now: [0.0; PARTS],
            on: false,
            phase: 0.0,
            smooth: 0.0,
            noise: Lcg(7),
            rush: Svf::default(),
            back: Svf::default(),
            gate: Svf::default(),
            k: [svf_k(RUSH_HZ, fs), svf_k(BACK_HZ, fs), svf_k(GATE_HZ, fs), 1.0 - (-std::f32::consts::TAU * SOFT_HZ / fs).exp()],
            sample: 1.0 / fs,
        }
    }

    /// Take the frame's values; off only once everything has died away.
    pub fn read(&mut self, from: &[AtomicU32; PARTS]) {
        self.target = std::array::from_fn(|i| load(&from[i]));
        self.on = self.target.iter().any(|&x| x != 0.0) || self.now[1..].iter().any(|&x| x > 1e-4);
    }

    /// The engine's exhaust `s` as the turbine lets it by, and the turbocharger's own sound. `s` itself and nothing without one.
    pub fn next(&mut self, s: f32) -> (f32, f32) {
        if !self.on {
            return (s, 0.0);
        }
        for (x, t) in self.now.iter_mut().zip(self.target) {
            // (all the way, so that nothing lingers as a number too small to be computed quickly)
            *x = if (t - *x).abs() < 1e-6 { t } else { *x + (t - *x) * 0.002 };
        }
        let [turns, whistle, rush, back, gate, soft] = self.now;
        self.smooth += (s - self.smooth) * self.k[3];
        self.phase = (self.phase + turns * self.sample).fract();
        let p = self.phase * std::f32::consts::TAU;
        let n = self.noise.next();
        let own = whistle * (p.sin() + SECOND * (2.0 * p).sin())
            + rush * self.rush.bp(n, self.k[0], WIDE)
            + back * self.back.bp(n, self.k[1], WIDE)
            + gate * self.gate.bp(n, self.k[2], WIDE);
        (s + soft * (self.smooth - s), own)
    }
}

pub fn store_parts(to: &[AtomicU32; PARTS], parts: [f32; PARTS]) {
    for (a, x) in to.iter().zip(parts) {
        store(a, if x.is_finite() { x.max(0.0) } else { 0.0 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::CarKind;

    const TURNS: usize = 0;
    const SOFT: usize = 5;

    fn at(kind: CarKind, rpm: f64, throttle: f64, rotor: f64, gauge: f64) -> [f32; PARTS] {
        let car = kind.params();
        heard(&car.engine, &kind.voice().turbo, rpm, throttle, rotor, gauge)
    }

    /// Only a car with a turbocharger is heard to have one.
    #[test]
    fn no_turbo_no_sound() {
        let mut blown = 0;
        for kind in CarKind::all() {
            let parts = at(kind, 3000.0, 1.0, 80_000.0, 50_000.0);
            let has = kind.params().engine.turbo.is_some();
            assert_eq!(parts != [0.0; PARTS], has, "{kind:?}: {parts:?}");
            blown += has as usize;
        }
        assert!(blown > 0);
        // ... and the engine's own sample goes by untouched.
        let mut d = TurboDecoder::new(44_100.0);
        d.read(&Default::default());
        for i in 0..44_100 {
            let s = (i as f32 * 0.05).sin();
            assert_eq!(d.next(s), (s, 0.0));
        }
    }

    /// The whistle climbs in pitch and loudness with the rotor at one engine speed and throttle; behind the shut throttle the
    /// pressure stands, the slowing rotor cannot feed it and the air goes back; the wastegate is heard once the pressure is there.
    #[test]
    fn the_lag_is_heard() {
        let car = CarKind::all().find(|k| k.params().engine.turbo.is_some()).unwrap();
        let steps: Vec<_> = [20e3, 40e3, 60e3, 80e3].map(|r| at(car, 3000.0, 1.0, r, 2.0e4 * r / 40e3)).into();
        for w in steps.windows(2) {
            assert!(w[1][TURNS] > w[0][TURNS] && w[1][1] > 1.2 * w[0][1], "{steps:?}");
        }
        let held = car.params().engine.turbo.as_ref().unwrap().held(3000.0) - m7_physics::turbo::P0;
        let (open, shut) = (at(car, 3000.0, 1.0, 88e3, held), at(car, 3000.0, 0.0, 75e3, held));
        assert!(open[3] == 0.0 && shut[3] > 0.03 && shut[2] == 0.0, "air back: open {open:?}, shut {shut:?}");
        assert!(open[4] > 0.0 && at(car, 3000.0, 1.0, 60e3, 0.4 * held)[4] == 0.0);
        assert_eq!(open[SOFT], car.voice().turbo.soft);
    }

    /// Bounded, and it comes and goes without a click.
    #[test]
    fn it_fades_in_and_out() {
        let p: [AtomicU32; PARTS] = Default::default();
        let mut d = TurboDecoder::new(44_100.0);
        let play = |d: &mut TurboDecoder, n: usize| (0..n).map(|_| d.next(0.0).1.abs()).fold(0.0f32, f32::max);
        store_parts(&p, [1467.0, 0.3, 0.2, 0.2, 0.2, 0.5]);
        d.read(&p);
        assert!(play(&mut d, 40) < 0.05);
        let peak = play(&mut d, 44_100);
        assert!(peak > 0.2 && peak < 1.5, "{peak}");
        store_parts(&p, [0.0; PARTS]);
        d.read(&p);
        assert!(play(&mut d, 40) > 0.02, "it stops at once");
        play(&mut d, 44_100);
        d.read(&p);
        assert_eq!(d.next(0.2), (0.2, 0.0));
    }
}
