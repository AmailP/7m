//! The sound lab (tests only): what a player hears, measured. A car is driven by a script
//! on one ground everywhere (flat ground of one material, `test_ground`, every wheel on
//! that ground's sound), and the game's three audio sources (engine, tyres, ground) are
//! fed as `feed` feeds them and rendered at 44.1 kHz, each alone and mixed as the audio
//! output sums them (the engine's mono on both channels). Each clip: 3 s steady at the
//! asked speed, 2 s braking, 3 s cornering hard at that speed (a second run from the same
//! speed).
//!
//! `M7_SOUND_DIR=DIR cargo test --release -p m7-app sound_lab -- --ignored --nocapture`

use super::*;
use crate::cars::CarKind;
use crate::feel::Feel;
use crate::test_ground::{material, Sounding, Split};
use m7_physics::nalgebra::Vector3;
use m7_physics::terrain::Ground;

/// The game's sources, fed and rendered frame by frame.
struct Lab {
    ep: Arc<EngineParams>,
    tp: Arc<TyreAudioParams>,
    gp: Arc<GroundAudioParams>,
    ed: EngineDecoder,
    td: TyreDecoder,
    gd: GroundDecoder,
    st: GroundState,
    /// Interleaved stereo: engine, tyres, ground, all.
    out: [Vec<f32>; 4],
    /// Per frame: speed [m/s], largest wheel slide speed [m/s], mean sinkage [m].
    log: Vec<[f32; 3]>,
    /// Per frame: the ground layers' intensities, the mean of the four wheels.
    layers: Vec<[f32; LAYERS]>,
}

impl Lab {
    fn new() -> Lab {
        let ep = Arc::new(EngineParams::default());
        let tp = Arc::new(TyreAudioParams::default());
        let gp = Arc::new(GroundAudioParams::default());
        Lab {
            ed: EngineSound { params: ep.clone() }.decoder(),
            td: TyreSound { params: tp.clone() }.decoder(),
            gd: GroundSound { params: gp.clone() }.decoder(),
            ep,
            tp,
            gp,
            st: GroundState::default(),
            out: Default::default(),
            log: Vec::new(),
            layers: Vec::new(),
        }
    }

    /// One frame of 1/60 s: the sources fed as `feed` does, then rendered (when `rec`).
    fn frame(&mut self, sim: &crate::sim::Sim, rec: bool) {
        let t = sim.cars[0].car.telemetry();
        store_engine(&self.ep, &sim.cars[0], &Running::live(&t));
        store(&self.ep.volume, sim.cars[0].kind.voice().volume);
        let inp = live_inputs(sim, &mut self.st, 1.0 / 60.0);
        store_wheels(&self.tp, &self.gp, &inp);
        store(&self.tp.volume, TYRE_VOLUME);
        store(&self.gp.volume, GROUND_VOLUME);
        if !rec {
            return;
        }
        let slide = inp.ground.iter().map(|g| g.slide).fold(0.0f32, f32::max);
        let sink = t.wheels.iter().map(|w| w.sinkage as f32).sum::<f32>() / 4.0;
        self.log.push([inp.v, slide, sink]);
        let mut m = [0.0; LAYERS];
        for g in &inp.ground {
            for (a, b) in m.iter_mut().zip(ground_voice(g)) {
                *a += 0.25 * b;
            }
        }
        self.layers.push(m);
        for _ in 0..(44_100 / 60) {
            let e = self.ed.next().unwrap();
            let (tl, tr) = (self.td.next().unwrap(), self.td.next().unwrap());
            let (gl, gr) = (self.gd.next().unwrap(), self.gd.next().unwrap());
            for (b, (l, r)) in
                self.out
                    .iter_mut()
                    .zip([(e, e), (tl, tr), (gl, gr), (e + tl + gl, e + tr + gr)])
            {
                b.push(l);
                b.push(r);
            }
        }
    }
}

/// The car stopped on the plane, in the gear for `v` (the lowest that keeps the engine
/// under 70 % of its limiter), then set moving at `v` straight ahead.
fn launch(sim: &mut crate::sim::Sim, v: f64) {
    let p = sim.cars[0].car.params();
    let r = p.tyre_rear.radius.max(p.tyre_front.radius);
    let limit = 0.7 * p.engine.limiter_rpm;
    let dl = &p.driveline;
    let gear = (1..=dl.top_gear())
        .find(|&g| v / r * dl.overall_ratio(g).unwrap() * 60.0 / std::f64::consts::TAU <= limit)
        .unwrap_or(dl.top_gear());
    launch_in(sim, gear, v);
}

/// The car stopped on the plane, in `gear`, then set moving at `v` straight ahead.
fn launch_in(sim: &mut crate::sim::Sim, gear: i32, v: f64) {
    sim.teleport(0, [5000.0, 5000.0], 0.0);
    let hold = crate::controls::shaping::RawInput {
        brake: 1.0,
        clutch: 1.0,
        direct_pedals: true,
        ..Default::default()
    };
    for _ in 0..300 {
        sim.tick(&hold);
    }
    for _ in 0..12 {
        let g = sim.cars[0].car.telemetry().gear;
        if g == gear {
            break;
        }
        sim.cars[0].queue_shift(g < gear);
        for _ in 0..600 {
            sim.tick(&hold);
        }
    }
    assert_eq!(sim.cars[0].car.telemetry().gear, gear, "gear for {v} m/s");
    sim.cars[0]
        .car
        .set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
}

/// Throttle holding `v` (a PI on the speed error).
struct Cruise {
    v: f64,
    i: f64,
}

impl Cruise {
    fn pedal(&mut self, speed: f64) -> f64 {
        let e = self.v - speed;
        self.i = (self.i + e * crate::sim::DT * 0.5).clamp(0.0, 1.0);
        (0.4 * e + self.i).clamp(0.0, 1.0)
    }
}

/// A driver's foot on soft ground: the throttle eased while the driven wheels spin
/// (any wheel's slip ratio over 0.25), given back slowly (as `autodrive::soft_ground` does).
struct Feather(f64);

impl Feather {
    fn cap(&mut self, sim: &crate::sim::Sim, throttle: f64) -> f64 {
        let t = sim.cars[0].car.telemetry();
        let spin = t.wheels.iter().map(|w| w.kappa).fold(0.0f64, f64::max);
        if spin > 0.25 {
            self.0 = (self.0 - 2.0 * crate::sim::DT).max(0.15);
        } else {
            self.0 = (self.0 + 0.4 * crate::sim::DT).min(1.0);
        }
        throttle.min(self.0)
    }
}

/// Run `secs` of 60 frames, the script giving each physics tick's input.
fn run(
    sim: &mut crate::sim::Sim,
    lab: &mut Lab,
    secs: f64,
    mut script: impl FnMut(&crate::sim::Sim, f64) -> crate::controls::shaping::RawInput,
) {
    let per = (1.0 / 60.0 / crate::sim::DT).round() as usize;
    let mut t = 0.0;
    for _ in 0..(secs * 60.0).round() as usize {
        for _ in 0..per {
            let raw = script(sim, t);
            sim.tick(&raw);
            t += crate::sim::DT;
        }
        lab.frame(sim, true);
    }
}

/// One clip: steady, braking, cornering hard.
fn clip(kind: CarKind, ground: Ground, feel: Feel, v: f64) -> Lab {
    let mut sim = crate::sim::Sim::new();
    sim.set_car(0, kind);
    crate::feel::FORCE.with(|c| c.set(Some((feel, feel, 0.0))));
    let mut lab = Lab::new();
    // Warm the decoders up (their parameters glide in): one silent second at idle.
    for _ in 0..60 {
        lab.frame(&sim, false);
        for _ in 0..(44_100 / 60) {
            lab.ed.next();
            lab.td.next();
            lab.td.next();
            lab.gd.next();
            lab.gd.next();
        }
    }
    let pedal = |throttle: f64, brake: f64, steer: f64| crate::controls::shaping::RawInput {
        throttle,
        brake,
        steer,
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    };
    sim.teleport(0, [5000.0, 5000.0], 0.0);
    sim.cars[0].car.set_terrain(Arc::new(Split::flat(ground)));
    launch(&mut sim, v);
    lab.st = GroundState::default();
    let mut cruise = Cruise { v, i: 0.3 };
    run(&mut sim, &mut lab, 3.0, |s, _| {
        pedal(cruise.pedal(s.cars[0].car.telemetry().speed), 0.0, 0.0)
    });
    run(&mut sim, &mut lab, 2.0, |_, _| pedal(0.0, 0.6, 0.0));
    // Cornering: the lock for 9 m/s² on the path's kinematic radius, eased in over
    // 0.3 s (more than loose ground holds: the car slides there).
    launch(&mut sim, v);
    let p = sim.cars[0].car.params();
    let lock = sim.cars[0]
        .car
        .info()
        .full_lock_deg
        .abs()
        .to_radians()
        .max(0.1);
    let delta = (p.wheelbase / (v * v / 9.0)).atan();
    let steer = (delta / lock).min(1.0);
    let mut cruise = Cruise { v, i: 0.3 };
    run(&mut sim, &mut lab, 3.0, |s, t| {
        pedal(
            cruise.pedal(s.cars[0].car.telemetry().speed),
            0.0,
            steer * (t / 0.3).min(1.0),
        )
    });
    crate::feel::FORCE.with(|c| c.set(None));
    lab
}

/// 32-bit float stereo WAV (nothing clipped: the measurement sees what the mix sums to).
fn write_wav(path: &std::path::Path, x: &[f32]) {
    let n = x.len() as u32 * 4;
    let mut b = Vec::with_capacity(44 + n as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + n).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&3u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&44_100u32.to_le_bytes());
    b.extend_from_slice(&(44_100u32 * 8).to_le_bytes());
    b.extend_from_slice(&8u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&n.to_le_bytes());
    for v in x {
        b.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

/// A biquad (direct form I) from its RBJ-cookbook coefficients.
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl Biquad {
    fn shelf(fs: f64, f0: f64, gain_db: f64, q: f64) -> Biquad {
        let a = 10f64.powf(gain_db / 40.0);
        let w = std::f64::consts::TAU * f0 / fs;
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q);
        let sa = 2.0 * a.sqrt() * al;
        let a0 = (a + 1.0) - (a - 1.0) * c + sa;
        Biquad {
            b: [
                a * ((a + 1.0) + (a - 1.0) * c + sa) / a0,
                -2.0 * a * ((a - 1.0) + (a + 1.0) * c) / a0,
                a * ((a + 1.0) + (a - 1.0) * c - sa) / a0,
            ],
            a: [
                2.0 * ((a - 1.0) - (a + 1.0) * c) / a0,
                ((a + 1.0) - (a - 1.0) * c - sa) / a0,
            ],
            x: [0.0; 2],
            y: [0.0; 2],
        }
    }
    fn highpass(fs: f64, f0: f64, q: f64) -> Biquad {
        let w = std::f64::consts::TAU * f0 / fs;
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q);
        let a0 = 1.0 + al;
        Biquad {
            b: [(1.0 + c) / 2.0 / a0, -(1.0 + c) / a0, (1.0 + c) / 2.0 / a0],
            a: [-2.0 * c / a0, (1.0 - al) / a0],
            x: [0.0; 2],
            y: [0.0; 2],
        }
    }
    fn step(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// Loudness of interleaved stereo [LUFS, ungated] (ITU-R BS.1770's K weighting: the
/// head's shelf and the low cut, their usual analogue parameters) and RMS [dBFS].
fn loudness(x: &[f32]) -> (f64, f64) {
    let mut f: Vec<(Biquad, Biquad)> = (0..2)
        .map(|_| {
            (
                Biquad::shelf(44_100.0, 1681.97, 3.99984, 0.7071752),
                Biquad::highpass(44_100.0, 38.1355, 0.5003270),
            )
        })
        .collect();
    let (mut k, mut p) = (0.0f64, 0.0f64);
    for (i, &v) in x.iter().enumerate() {
        let (a, b) = &mut f[i % 2];
        let y = b.step(a.step(v as f64));
        k += y * y;
        p += (v as f64) * (v as f64);
    }
    let n = (x.len() / 2).max(1) as f64;
    (
        -0.691 + 10.0 * (k / n).max(1e-20).log10(),
        10.0 * (p / (2.0 * n)).max(1e-20).log10(),
    )
}

fn db(x: f64) -> f64 {
    10.0 * x.max(1e-20).log10()
}

fn power(x: &[f32]) -> f64 {
    x.iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>() / x.len().max(1) as f64
}

/// Spectral centroid [Hz] and share of power in < 250 / 250-1k / 1-4k / > 4k Hz.
fn spectrum(x: &[f32]) -> (f64, [f64; 4]) {
    let mono: Vec<f64> = x.chunks(2).map(|c| 0.5 * (c[0] + c[1]) as f64).collect();
    const N: usize = 2048;
    let mut pw = vec![0.0f64; N / 2];
    for w in mono.chunks_exact(N) {
        // A plain DFT of each bin would be slow; a radix-2 FFT.
        let mut re: Vec<f64> = w
            .iter()
            .enumerate()
            .map(|(i, v)| v * (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / N as f64).cos()))
            .collect();
        let mut im = vec![0.0; N];
        fft(&mut re, &mut im);
        for k in 0..N / 2 {
            pw[k] += re[k] * re[k] + im[k] * im[k];
        }
    }
    let hz = |k: usize| k as f64 * 44_100.0 / N as f64;
    let total = pw.iter().sum::<f64>().max(1e-30);
    let c = pw.iter().enumerate().map(|(k, p)| hz(k) * p).sum::<f64>() / total;
    let mut b = [0.0; 4];
    for (k, p) in pw.iter().enumerate() {
        let f = hz(k);
        let i = if f < 250.0 {
            0
        } else if f < 1000.0 {
            1
        } else if f < 4000.0 {
            2
        } else {
            3
        };
        b[i] += p / total;
    }
    (c, b)
}

/// A-weighted level [dB re full scale] of interleaved stereo (the IEC 61672 A curve on
/// the spectrum: how loud to the ear at moderate levels, where low tones count less).
fn a_weighted(x: &[f32]) -> f64 {
    let mono: Vec<f64> = x.chunks(2).map(|c| 0.5 * (c[0] + c[1]) as f64).collect();
    const N: usize = 2048;
    let a = |f: f64| {
        let f2 = f * f;
        let r = 12194.0f64.powi(2) * f2 * f2
            / ((f2 + 20.6f64.powi(2))
                * ((f2 + 107.7f64.powi(2)) * (f2 + 737.9f64.powi(2))).sqrt()
                * (f2 + 12194.0f64.powi(2)));
        (r * 10f64.powf(2.0 / 20.0)).powi(2)
    };
    let (mut acc, mut n) = (0.0, 0);
    for w in mono.chunks_exact(N) {
        let mut re: Vec<f64> = w
            .iter()
            .enumerate()
            .map(|(i, v)| v * (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / N as f64).cos()))
            .collect();
        let mut im = vec![0.0; N];
        fft(&mut re, &mut im);
        for k in 1..N / 2 {
            acc += a(k as f64 * 44_100.0 / N as f64) * (re[k] * re[k] + im[k] * im[k]);
        }
        n += 1;
    }
    // (Hann window power 3/8; one-sided spectrum doubled; Parseval's 1/N².)
    db(acc * 2.0 / (0.375 * (N * N) as f64 * n.max(1) as f64))
}

fn fft(re: &mut [f64], im: &mut [f64]) {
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
        let ang = -std::f64::consts::TAU / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (ang * k as f64).sin_cos();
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

/// The surfaces: name, physics ground (the game's own), sound.
fn surfaces() -> Vec<(&'static str, Ground, Feel)> {
    [
        ("asphalt", "asphalt"),
        ("gravel", "gravel"),
        ("dry-sand", "dry-sand"),
        ("grass", "loam"),
        ("mud", "mud"),
        ("scrub", "land"),
    ]
    .map(|(name, key)| {
        let (ground, feel) = material(key);
        (name, ground, feel)
    })
    .into()
}

#[test]
#[ignore]
fn sound_lab() {
    let Some(dir) = std::env::var_os("M7_SOUND_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(dir.join("stems")).unwrap();
    let only = std::env::var("M7_SOUND_ONLY").ok();
    println!(
        "clip: LUFS (all), RMS dBFS (all), peak; layers dBFS engine / tyres / ground; \
         ground's share of power; ground centroid Hz and bands; per phase (steady, braking, \
         cornering): speed m/s, slide m/s, ground dBFS, tyres dBFS"
    );
    for (car, kind) in [
        ("camoscio", CarKind::Camoscio),
        ("scheggia", CarKind::Scheggia),
    ] {
        for (name, ground, feel) in surfaces() {
            for kmh in [10.0, 30.0, 60.0] {
                let tag = format!("{car}-{name}-{kmh:.0}");
                if only.as_deref().is_some_and(|o| !tag.contains(o)) {
                    continue;
                }
                let lab = clip(kind, ground, feel, kmh / 3.6);
                let [e, t, g, all] = &lab.out;
                write_wav(&dir.join(format!("{tag}.wav")), all);
                for (layer, x) in [("engine", e), ("tyres", t), ("ground", g)] {
                    write_wav(&dir.join("stems").join(format!("{tag}-{layer}.wav")), x);
                }
                let (lufs, rms) = loudness(all);
                let peak = all.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                let (pe, pt, pg) = (power(e), power(t), power(g));
                let (c, b) = spectrum(g);
                let phase = |a: f64, b: f64| {
                    let (i0, i1) = ((a * 60.0) as usize, (b * 60.0) as usize);
                    let l = &lab.log[i0..i1];
                    let m = |k: usize| l.iter().map(|x| x[k]).sum::<f32>() / l.len() as f32;
                    let s0 = i0 * 2 * 735;
                    let s1 = i1 * 2 * 735;
                    format!(
                        "{:5.1} {:5.2} {:6.1} {:6.1}",
                        m(0),
                        m(1),
                        db(power(&g[s0..s1])),
                        db(power(&t[s0..s1]))
                    )
                };
                println!(
                    "{tag:22} {lufs:6.1} {rms:6.1} {peak:4.2} | {:6.1} {:6.1} {:6.1} | {:3.0}% | {c:5.0} {:.2}/{:.2}/{:.2}/{:.2} | {} | {} | {}",
                    db(pe),
                    db(pt),
                    db(pg),
                    100.0 * pg / (pe + pt + pg).max(1e-20),
                    b[0],
                    b[1],
                    b[2],
                    b[3],
                    phase(0.0, 3.0),
                    phase(3.0, 5.0),
                    phase(5.0, 8.0)
                );
            }
        }
    }
}

// ---- Tagged clips for listening ---------------------------------------------------------

/// Resample interleaved stereo from 44.1 to 48 kHz (windowed sinc, 32 taps a side, a
/// Blackman window; the output device's resampling, near enough).
fn to_48k(x: &[f32]) -> Vec<f32> {
    let n_in = x.len() / 2;
    let ratio = 44_100.0 / 48_000.0;
    let n_out = (n_in as f64 / ratio) as usize;
    let mut out = Vec::with_capacity(n_out * 2);
    const A: isize = 32;
    for j in 0..n_out {
        let t = j as f64 * ratio;
        let i0 = t.floor() as isize;
        let (mut l, mut r) = (0.0f64, 0.0f64);
        for k in (i0 - A + 1)..=(i0 + A) {
            if k < 0 || k as usize >= n_in {
                continue;
            }
            let d = t - k as f64;
            let sinc = if d.abs() < 1e-9 {
                1.0
            } else {
                (std::f64::consts::PI * d).sin() / (std::f64::consts::PI * d)
            };
            let u = (d / A as f64 + 1.0) * 0.5; // 0..1 over the window
            let w = 0.42 - 0.5 * (std::f64::consts::TAU * u).cos()
                + 0.08 * (2.0 * std::f64::consts::TAU * u).cos();
            let c = sinc * w;
            l += c * x[2 * k as usize] as f64;
            r += c * x[2 * k as usize + 1] as f64;
        }
        out.push(l as f32);
        out.push(r as f32);
    }
    out
}

/// 16-bit stereo WAV at 48 kHz.
fn write_wav48(path: &std::path::Path, x: &[f32]) {
    let n = x.len() as u32 * 2;
    let mut b = Vec::with_capacity(44 + n as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + n).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&48_000u32.to_le_bytes());
    b.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&n.to_le_bytes());
    for v in x {
        b.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

/// A manoeuvre of a tagged clip.
#[derive(Clone, Copy)]
enum Move {
    /// Hold the speed [km/h] 9 s.
    Steady(f64),
    /// 2 s straight at the speed, then the lock for 12 m/s² on the kinematic radius,
    /// throttle holding the speed (the tyres slide), to 9 s.
    Corner(f64),
    /// 2 s at the speed, then the brake pedal at 0.8 to a stop, standing to 9 s.
    Brake(f64),
}

/// Warm the decoders up at idle (their parameters glide in), not recorded.
fn warm(lab: &mut Lab, sim: &crate::sim::Sim) {
    for _ in 0..60 {
        lab.frame(sim, false);
        for _ in 0..(44_100 / 60) {
            lab.ed.next();
            lab.td.next();
            lab.td.next();
            lab.gd.next();
            lab.gd.next();
        }
    }
}

fn pedal(throttle: f64, brake: f64, steer: f64) -> crate::controls::shaping::RawInput {
    crate::controls::shaping::RawInput {
        throttle,
        brake,
        steer,
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    }
}

/// A tagged clip on the plane: `a` until `change` s (if any) into the clip, then `b`.
/// Returns the lab and the events (time, what).
fn tagged(
    kind: CarKind,
    four: bool,
    a: (Ground, Feel),
    b: (Ground, Feel),
    change: Option<f64>,
    mv: Move,
) -> (Lab, Vec<(f64, String)>) {
    let mut sim = crate::sim::Sim::new();
    sim.set_car(0, kind);
    if four {
        sim.cars[0].car.set_transfer(true);
    }
    let mut lab = Lab::new();
    warm(&mut lab, &sim);
    let kmh = match mv {
        Move::Steady(k) | Move::Corner(k) | Move::Brake(k) => k,
    };
    let v = kmh / 3.6;
    sim.cars[0].car.set_terrain(Arc::new(Split::flat(a.0)));
    crate::feel::FORCE.with(|c| c.set(Some((a.1, a.1, 0.0))));
    launch(&mut sim, v);
    // Which way the car runs along x, and where the change lies on its path.
    let fwd = sim.cars[0].car.chassis_pose().rotation * Vector3::x();
    let x = sim.cars[0].car.cg_position().x;
    let mut events = vec![(0.0, String::new())];
    if let Some(tc) = change {
        let x0 = x + fwd.x.signum() * v * tc;
        let (west, east) = if fwd.x > 0.0 { (a, b) } else { (b, a) };
        sim.cars[0].car.set_terrain(Arc::new(Split {
            west: west.0,
            east: east.0,
            x0,
            grade: 0.0,
        }));
        crate::feel::FORCE.with(|c| c.set(Some((west.1, east.1, x0))));
    }
    lab.st = GroundState::default();
    let mut cruise = Cruise { v, i: 0.3 };
    let mut foot = Feather(1.0);
    let mut hold = move |s: &crate::sim::Sim| {
        let th = cruise.pedal(s.cars[0].car.telemetry().speed);
        foot.cap(s, th)
    };
    match mv {
        Move::Steady(_) => {
            events[0].1 = format!("steady {kmh:.0} km/h");
            run(&mut sim, &mut lab, 9.0, |s, _| pedal(hold(s), 0.0, 0.0));
        }
        Move::Corner(_) => {
            events[0].1 = format!("straight {kmh:.0} km/h");
            events.push((2.0, "hard corner, throttle holding speed".into()));
            let p = sim.cars[0].car.params();
            let lock = sim.cars[0]
                .car
                .info()
                .full_lock_deg
                .abs()
                .to_radians()
                .max(0.1);
            let steer = ((p.wheelbase / (v * v / 12.0)).atan() / lock).min(1.0);
            run(&mut sim, &mut lab, 9.0, |s, t| {
                let st = steer * ((t - 2.0) / 0.3).clamp(0.0, 1.0);
                pedal(hold(s), 0.0, st)
            });
        }
        Move::Brake(_) => {
            events[0].1 = format!("steady {kmh:.0} km/h");
            events.push((2.0, "brake 0.8 to a stop".into()));
            let mut stopped = None;
            let mut t_now = 0.0;
            run(&mut sim, &mut lab, 9.0, |s, t| {
                t_now = t;
                if t < 2.0 {
                    pedal(hold(s), 0.0, 0.0)
                } else {
                    if stopped.is_none() && s.cars[0].car.telemetry().speed.abs() < 0.1 {
                        stopped = Some(t);
                    }
                    pedal(0.0, 0.8, 0.0)
                }
            });
            if let Some(ts) = stopped {
                events.push((ts, "stopped".into()));
            }
        }
    }
    if let Some(tc) = change {
        events.push((tc, "ground change".into()));
    }
    crate::feel::FORCE.with(|c| c.set(None));
    events.sort_by(|p, q| p.0.total_cmp(&q.0));
    (lab, events)
}

/// Creeping on a gravel yard: the hatchback 4x4 (lever out) in first, idle for 1 s,
/// creeping at about 4 km/h to 6 s, then up to 10 km/h, on flat gravel.
fn yard_spot() -> (Lab, Vec<(f64, String)>) {
    let mut sim = crate::sim::Sim::new();
    sim.set_car(0, CarKind::Camoscio);
    let mut lab = Lab::new();
    warm(&mut lab, &sim);
    let (gravel, feel) = material("gravel");
    sim.cars[0].car.set_terrain(Arc::new(Split::flat(gravel)));
    let _sounding = Sounding::on(feel, feel, 0.0);
    // Along z. (Where on the plane is of no matter; kept, so the clip stays the same.)
    sim.teleport(0, [-113.2, -117.1], std::f64::consts::FRAC_PI_2);
    let hold = pedal(0.0, 1.0, 0.0);
    for _ in 0..500 {
        sim.tick(&hold);
    }
    while sim.cars[0].car.telemetry().gear != 1 {
        let g = sim.cars[0].car.telemetry().gear;
        sim.cars[0].queue_shift(g < 1);
        for _ in 0..600 {
            sim.tick(&hold);
        }
    }
    lab.st = GroundState::default();
    let mut cruise = Cruise { v: 0.0, i: 0.0 };
    run(&mut sim, &mut lab, 9.0, |s, t| {
        cruise.v = if t < 1.0 {
            0.0
        } else if t < 6.0 {
            4.0 / 3.6
        } else {
            10.0 / 3.6
        };
        if t < 1.0 {
            pedal(0.0, 0.3, 0.0)
        } else {
            pedal(cruise.pedal(s.cars[0].car.telemetry().speed), 0.0, 0.0)
        }
    });
    let events = vec![
        (0.0, "standing in first, idle".to_string()),
        (1.0, "creep about 4 km/h".to_string()),
        (6.0, "up to 10 km/h".to_string()),
    ];
    (lab, events)
}

#[test]
#[ignore]
fn tagged_clips() {
    let Some(dir) = std::env::var_os("M7_SOUND_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let grounds: Vec<_> = surfaces()
        .into_iter()
        .map(|(n, g, f)| (n, (g, f)))
        .collect();
    let by = |n: &str| grounds.iter().find(|(k, _)| *k == n).unwrap().1;
    let only = std::env::var("M7_SOUND_ONLY").ok();
    let mut rows = vec![
        "file,car,ground,manoeuvre,speed_kmh_min,speed_kmh_max,events,rms_dbfs,peak".to_string(),
    ];
    let mut emit = |file: String,
                    car: &str,
                    ground: &str,
                    manoeuvre: &str,
                    lab: &Lab,
                    events: &[(f64, String)]| {
        let x = to_48k(&lab.out[3]);
        write_wav48(&dir.join(&file), &x);
        let (lo, hi) = lab.log.iter().fold((f32::MAX, 0.0f32), |(lo, hi), r| {
            (lo.min(r[0]), hi.max(r[0]))
        });
        let rms = db(power(&x));
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let ev: Vec<String> = events
            .iter()
            .map(|(t, w)| format!("{t:.2} s {w}"))
            .collect();
        let row = format!(
            "{file},{car},{ground},{manoeuvre},{:.0},{:.0},\"{}\",{rms:.1},{peak:.2}",
            lo * 3.6,
            hi * 3.6,
            ev.join("; ")
        );
        println!("{row}");
        rows.push(row);
    };
    for (car, kind) in [
        ("4x4", CarKind::Camoscio),
        ("scheggia", CarKind::Scheggia),
    ] {
        for (name, g) in &grounds {
            let mut moves = vec![
                ("steady30", Move::Steady(30.0)),
                ("steady60", Move::Steady(60.0)),
                ("corner35", Move::Corner(35.0)),
                ("brake40", Move::Brake(40.0)),
            ];
            if *name == "dry-sand" {
                moves.insert(0, ("steady15", Move::Steady(15.0)));
                moves.insert(0, ("steady5", Move::Steady(5.0)));
            }
            // The hatchback 4x4 with its rear drive engaged on sand and mud (front drive
            // alone cannot hold 15 km/h in the dry sand: it digs in).
            let four = kind == CarKind::Camoscio && matches!(*name, "dry-sand" | "mud");
            let carname = if four { "4x4-lever-in" } else { car };
            for (tag, mv) in moves {
                let file = format!("{carname}_{name}_{tag}.wav");
                if only.as_deref().is_some_and(|o| !file.contains(o)) {
                    continue;
                }
                let (lab, ev) = tagged(kind, four, *g, *g, None, mv);
                if let (Move::Steady(k), "steady60") = (mv, tag) {
                    // Only where the ground lets the car hold the speed (the last 3 s
                    // within 15 % of it).
                    let tail = &lab.log[lab.log.len() - 180..];
                    let mean = tail.iter().map(|r| r[0]).sum::<f32>() / tail.len() as f32;
                    if (mean as f64) < 0.85 * k / 3.6 {
                        println!("skip {car}_{name}_{tag}: holds only {:.0} km/h", mean * 3.6);
                        continue;
                    }
                }
                let man = tag.trim_end_matches(char::is_numeric);
                emit(file, carname, name, man, &lab, &ev);
            }
        }
        for (a, b) in [
            ("asphalt", "gravel"),
            ("gravel", "dry-sand"),
            ("grass", "mud"),
        ] {
            let (lab, ev) = tagged(kind, false, by(a), by(b), Some(4.0), Move::Steady(40.0));
            emit(
                format!("{car}_{a}-to-{b}_steady40.wav"),
                car,
                &format!("{a} to {b}"),
                "steady",
                &lab,
                &ev,
            );
        }
    }
    let (lab, ev) = yard_spot();
    emit(
        "4x4_gravel_creep0-10.wav".into(),
        "4x4",
        "gravel",
        "creep",
        &lab,
        &ev,
    );
    std::fs::write(dir.join("manifest.csv"), rows.join("\n") + "\n").unwrap();
}

/// Second by second through a few clips: speed, slide, the ground layers' intensities and
/// the levels of engine, tyres and ground; the ground's spectrum.
/// `cargo test --release -p m7-app sound_diagnose -- --ignored --nocapture`
#[test]
#[ignore]
fn sound_diagnose() {
    let grounds: Vec<_> = surfaces()
        .into_iter()
        .map(|(n, g, f)| (n, (g, f)))
        .collect();
    let by = |n: &str| grounds.iter().find(|(k, _)| *k == n).unwrap().1;
    let show = |name: &str, lab: &Lab| {
        println!("{name}");
        println!("   t   v m/s slide  layers ({LAYERS}) | engine tyres ground dBFS | ground centroid, >1k share | engine ground dB(A)");
        let per = 2 * 735 * 30;
        for (k, w) in lab.log.chunks(30).enumerate() {
            let l = &lab.layers[k * 30..k * 30 + w.len()];
            let m = |i: usize| w.iter().map(|r| r[i]).sum::<f32>() / w.len() as f32;
            let lm = |i: usize| l.iter().map(|r| r[i]).sum::<f32>() / l.len() as f32;
            fn cut(b: &[f32], a: usize, e: usize) -> &[f32] {
                &b[a..e.min(b.len())]
            }
            let seg = |i: usize| cut(&lab.out[i], k * per, (k + 1) * per);
            let (c, bands) = spectrum(seg(2));
            let layers: String = (0..LAYERS).map(|i| format!(" {:5.2}", lm(i))).collect();
            println!(
                "{:4.1} {:6.2} {:5.2} {layers} | {:6.1} {:6.1} {:6.1} | {:5.0} {:.2} | {:6.1} {:6.1}",
                k as f64 * 0.5,
                m(0),
                m(1),
                db(power(seg(0))),
                db(power(seg(1))),
                db(power(seg(2))),
                c,
                bands[2] + bands[3],
                a_weighted(seg(0)),
                a_weighted(seg(2))
            );
        }
    };
    show("creeping on gravel", &yard_spot().0);
    for (n, kind, four, mv) in [
        ("dry-sand", CarKind::Camoscio, true, Move::Steady(5.0)),
        ("dry-sand", CarKind::Camoscio, true, Move::Steady(15.0)),
        ("dry-sand", CarKind::Camoscio, true, Move::Steady(30.0)),
        ("grass", CarKind::Camoscio, false, Move::Steady(30.0)),
        ("gravel", CarKind::Camoscio, false, Move::Steady(30.0)),
        ("mud", CarKind::Camoscio, true, Move::Steady(30.0)),
        ("gravel", CarKind::Camoscio, false, Move::Steady(5.0)),
    ] {
        let (lab, _) = tagged(kind, four, by(n), by(n), None, mv);
        let k = match mv {
            Move::Steady(k) | Move::Corner(k) | Move::Brake(k) => k,
        };
        show(&format!("{n} steady {k}"), &lab);
    }
}

/// The ground voice alone, all four wheels rolling straight at 50 km/h on each kind of
/// ground at the nominal load: its dB(A) against asphalt's, and each layer's share (the
/// recipe's calibration, `RECIPE`).
/// `cargo test --release -p m7-app ground_levels -- --ignored --nocapture`
#[test]
#[ignore]
fn ground_levels() {
    let v = 50.0 / 3.6;
    let level = |f: Feel, only: Option<usize>| {
        let gp = Arc::new(GroundAudioParams::default());
        store(&gp.volume, GROUND_VOLUME);
        let mut gd = GroundSound { params: gp.clone() }.decoder();
        let g = WheelGround {
            mix: crate::feel::Mix::pure(f),
            v,
            slide: 0.0,
            load: 1.0,
            sink: 0.0,
            bump: 0.0,
        };
        let inp = WheelInputs {
            slip: [WheelSlip::default(); 4],
            ground: [g; 4],
            v,
        };
        store_wheels(&TyreAudioParams::default(), &gp, &inp);
        if let Some(l) = only {
            for w in 0..4 {
                for i in 0..LAYERS {
                    if i != l {
                        store(&gp.wheel[w][i], 0.0);
                    }
                }
            }
        }
        let mut x = Vec::new();
        for k in 0..(3 * 44_100) {
            let (a, b) = (gd.next().unwrap(), gd.next().unwrap());
            if k >= 44_100 {
                x.push(a);
                x.push(b);
            }
        }
        (a_weighted(&x), spectrum(&x).0)
    };
    let (asphalt, _) = level(Feel::Rubber, None);
    println!("ground: dB(A) against asphalt at 50 km/h, centroid Hz; each layer alone dB(A)");
    for f in Feel::ALL {
        let (a, c) = level(f, None);
        let layers: String = (0..LAYERS)
            .map(|l| format!(" {:6.1}", level(f, Some(l)).0 - asphalt))
            .collect();
        println!("  {f:8?} {:+5.1} {c:5.0} |{layers}", a - asphalt);
    }
}

/// The table of ground against engine: the hatchback 4x4 (lever in on dry sand and mud)
/// holding 5, 30, 50 and 60 km/h on each strip ground, from 3 s to 9 s: the engine's dB(A),
/// the road's (tyre and ground voices together) and the difference.
/// `cargo test --release -p m7-app ground_vs_engine -- --ignored --nocapture`
#[test]
#[ignore]
fn ground_vs_engine() {
    let grounds: Vec<_> = surfaces()
        .into_iter()
        .map(|(n, g, f)| (n, (g, f)))
        .collect();
    let by = |n: &str| grounds.iter().find(|(k, _)| *k == n).unwrap().1;
    println!("ground, km/h (held): engine dB(A), road dB(A), road - engine");
    for n in ["asphalt", "gravel", "grass", "dry-sand", "mud"] {
        let four = matches!(n, "dry-sand" | "mud");
        for kmh in [5.0, 30.0, 50.0, 60.0] {
            let (lab, _) = tagged(
                CarKind::Camoscio,
                four,
                by(n),
                by(n),
                None,
                Move::Steady(kmh),
            );
            let from = 2 * 44_100 * 3;
            let road: Vec<f32> = lab.out[1][from..]
                .iter()
                .zip(&lab.out[2][from..])
                .map(|(a, b)| a + b)
                .collect();
            let held =
                lab.log[180..].iter().map(|r| r[0]).sum::<f32>() / (lab.log.len() - 180) as f32;
            let (e, r) = (a_weighted(&lab.out[0][from..]), a_weighted(&road));
            println!(
                "  {n:9} {kmh:3.0} ({:5.1}) {e:6.1} {r:6.1} {:+6.1}",
                held * 3.6,
                r - e
            );
        }
    }
}

/// A pull in third gear from 2000 rpm, for every car with a turbocharger: 2300 rpm, a coast down to 2000, the pedal floored to
/// 5800 rpm (or 12 s), then lifted for 2.5 s, on asphalt. `<car>_pull.wav` is the full mix, `<car>_pull_without.wav` the same drive with
/// nothing of the turbocharger; the table has the engine and each part alone in dB(A), every quarter of a second.
/// `M7_SOUND_DIR=DIR cargo test --release -p m7-app turbo_pull -- --ignored --nocapture`
#[test]
#[ignore]
fn turbo_pull() {
    let Some(dir) = std::env::var_os("M7_SOUND_DIR") else {
        println!("M7_SOUND_DIR is not set: nothing written");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    for kind in CarKind::all().filter(|k| k.params().engine.turbo.is_some()) {
        let mut sim = crate::sim::Sim::new();
        sim.set_car(0, kind);
        let (ground, feel) = material("asphalt");
        sim.cars[0].car.set_terrain(Arc::new(Split::flat(ground)));
        crate::feel::FORCE.with(|c| c.set(Some((feel, feel, 0.0))));
        let mut lab = Lab::new();
        warm(&mut lab, &sim);
        let p = sim.cars[0].car.params();
        let per_rpm = std::f64::consts::TAU / 60.0 * p.tyre_rear.radius / p.driveline.overall_ratio(3).unwrap();
        launch_in(&mut sim, 3, 2300.0 * per_rpm);
        lab.st = GroundState::default();
        // The engine without the turbocharger, then each of its parts alone.
        let alone: [_; 5] = std::array::from_fn(|_| {
            let p = Arc::new(EngineParams::default());
            (EngineSound { params: p.clone() }.decoder(), p, Vec::<f32>::new())
        });
        let mut alone = alone;
        let mut rows = Vec::new();
        let (mut floored, mut lifted) = (None, None);
        let per = (1.0 / 60.0 / crate::sim::DT).round() as usize;
        for frame in 0..25 * 60 {
            let now = sim.cars[0].car.telemetry();
            let t = frame as f64 / 60.0;
            if floored.is_none() && now.rpm < 2000.0 {
                floored = Some(t);
            }
            if lifted.is_none() && floored.is_some_and(|f| now.rpm > 5800.0 || t > f + 12.0) {
                lifted = Some(t);
            }
            if lifted.is_some_and(|l| t > l + 2.5) {
                break;
            }
            let raw = pedal(if floored.is_some() && lifted.is_none() { 1.0 } else { 0.0 }, 0.0, 0.0);
            for _ in 0..per {
                sim.tick(&raw);
            }
            lab.frame(&sim, true);
            let now = sim.cars[0].car.telemetry();
            for (part, (d, to, out)) in alone.iter_mut().enumerate() {
                store_engine(to, &sim.cars[0], &Running::live(&now));
                store(&to.volume, kind.voice().volume);
                for (i, a) in to.turbo.iter().enumerate().skip(1) {
                    if i != part {
                        store(a, 0.0);
                    }
                }
                for _ in 0..(44_100 / 60) {
                    let x = d.next().unwrap();
                    out.extend([x, x]);
                }
            }
            if frame % 15 == 14 {
                rows.push((t, now.rpm, now.throttle_actual, now.turbo_rpm, now.boost));
            }
        }
        crate::feel::FORCE.with(|c| c.set(None));
        let name = kind.folder().key.clone();
        println!("{name}: floored at {floored:.1?} s, lifted at {lifted:.1?} s\n   t   rpm  thr  rotor   bar | engine whistle rush back gate | with  mix, dB(A)");
        let (without, parts) = alone.split_first().unwrap();
        let quarter = 2 * 15 * (44_100 / 60);
        for (i, (t, rpm, thr, rotor, bar)) in rows.iter().enumerate() {
            let cut = |x: &[f32]| x[i * quarter..(i + 1) * quarter].to_vec();
            let base = cut(&without.2);
            let part = |x: &[f32]| a_weighted(&cut(x).iter().zip(&base).map(|(a, b)| a - b).collect::<Vec<_>>());
            println!(
                "{t:5.2} {rpm:5.0} {thr:4.2} {rotor:6.0} {:5.2} | {:6.1} {:6.1} {:6.1} {:6.1} {:6.1} | {:6.1} {:6.1}",
                bar / 1e5,
                a_weighted(&base),
                part(&parts[0].2),
                part(&parts[1].2),
                part(&parts[2].2),
                part(&parts[3].2),
                a_weighted(&cut(&lab.out[0])),
                a_weighted(&cut(&lab.out[3])),
            );
        }
        let mix = &lab.out[3];
        let before: Vec<f32> = mix.iter().zip(&lab.out[0]).zip(&without.2).map(|((m, e), w)| m - e + w).collect();
        write_wav48(&dir.join(format!("{name}_pull.wav")), &to_48k(mix));
        write_wav48(&dir.join(format!("{name}_pull_without.wav")), &to_48k(&before));
    }
}
