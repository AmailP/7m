//! The sound lab (tests only): what a player hears, measured. A car is driven by a script
//! on one ground everywhere (a flat plane with the training strip's or the Scrub Loop's
//! own physics ground, every wheel on that ground's sound), and the game's three audio
//! sources (engine, tyres, ground) are fed as `feed` feeds them and rendered at 44.1 kHz,
//! each alone and mixed as the audio output sums them (the engine's mono on both
//! channels). Each clip: 3 s steady at the asked speed, 2 s braking, 3 s cornering hard at
//! that speed (a second run from the same speed).
//!
//! `M7_SOUND_DIR=DIR cargo test --release -p m7-app sound_lab -- --ignored --nocapture`

use super::*;
use crate::cars::CarKind;
use crate::feel::Feel;
use m7_physics::nalgebra::Vector3;
use m7_physics::terrain::{Ground, Terrain};

/// One physics ground everywhere, flat at 0.
struct Uniform(Ground);

impl Terrain for Uniform {
    fn height(&self, _x: f64, _z: f64) -> f64 {
        0.0
    }
    fn mu_scale(&self, _x: f64, _z: f64) -> f64 {
        self.0.mu_scale
    }
    fn flat_region(&self, _x0: f64, _x1: f64, _z0: f64, _z1: f64) -> Option<f64> {
        Some(0.0)
    }
    fn ground_near(&self, _x: f64, _z: f64, _y: f64) -> Ground {
        self.0
    }
}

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
        }
    }

    /// One frame of 1/60 s: the sources fed as `feed` does, then rendered (when `rec`).
    fn frame(&mut self, sim: &crate::sim::Sim, rec: bool) {
        let t = sim.car.telemetry();
        store(&self.ep.rpm, t.rpm as f32);
        store(&self.ep.load, (t.throttle_actual as f32).clamp(0.0, 1.0));
        let voice = sim.kind.voice();
        let w = [
            voice.orders[0],
            voice.orders[1],
            voice.orders[2],
            voice.orders[3],
            voice.edge,
            voice.hiss,
            voice.pulse,
            firing_order(sim.car.params().engine.firing_deg),
        ];
        for (a, x) in self.ep.voice.iter().zip(w) {
            store(a, x);
        }
        store(&self.ep.volume, voice.volume);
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
    sim.teleport([5000.0, 5000.0], 0.0);
    let hold = crate::shaping::RawInput {
        brake: 1.0,
        clutch: 1.0,
        direct_pedals: true,
        ..Default::default()
    };
    for _ in 0..300 {
        sim.tick(&hold);
    }
    let p = sim.car.params();
    let r = p.tyre_rear.radius.max(p.tyre_front.radius);
    let limit = 0.7 * p.engine.limiter_rpm;
    let dl = &p.driveline;
    let gear = (1..=dl.top_gear())
        .find(|&g| v / r * dl.overall_ratio(g).unwrap() * 60.0 / std::f64::consts::TAU <= limit)
        .unwrap_or(dl.top_gear());
    for _ in 0..12 {
        let g = sim.car.telemetry().gear;
        if g == gear {
            break;
        }
        sim.queue_shift(g < gear);
        for _ in 0..600 {
            sim.tick(&hold);
        }
    }
    assert_eq!(sim.car.telemetry().gear, gear, "gear for {v} m/s");
    sim.car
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
        self.i = (self.i + e * crate::sim::DT * 0.3).clamp(0.0, 0.8);
        (0.25 * e + self.i).clamp(0.0, 1.0)
    }
}

/// Run `secs` of 60 frames, the script giving each physics tick's input.
fn run(
    sim: &mut crate::sim::Sim,
    lab: &mut Lab,
    secs: f64,
    mut script: impl FnMut(&crate::sim::Sim, f64) -> crate::shaping::RawInput,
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
    sim.set_car(kind);
    crate::feel::FORCE.with(|c| c.set(Some(feel)));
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
    let flat: Arc<dyn Terrain> = Arc::new(Uniform(ground));
    let pedal = |throttle: f64, brake: f64, steer: f64| crate::shaping::RawInput {
        throttle,
        brake,
        steer,
        direct_pedals: true,
        direct_steer: true,
        ..Default::default()
    };
    sim.teleport([5000.0, 5000.0], 0.0);
    sim.car.set_terrain(flat.clone());
    launch(&mut sim, v);
    lab.st = GroundState::default();
    let mut cruise = Cruise { v, i: 0.3 };
    run(&mut sim, &mut lab, 3.0, |s, _| {
        pedal(cruise.pedal(s.car.telemetry().speed), 0.0, 0.0)
    });
    run(&mut sim, &mut lab, 2.0, |_, _| pedal(0.0, 0.6, 0.0));
    // Cornering: the lock for 9 m/s² on the path's kinematic radius, eased in over
    // 0.3 s (more than loose ground holds: the car slides there).
    launch(&mut sim, v);
    let p = sim.car.params();
    let lock = sim.car.info().full_lock_deg.abs().to_radians().max(0.1);
    let delta = (p.wheelbase / (v * v / 9.0)).atan();
    let steer = (delta / lock).min(1.0);
    let mut cruise = Cruise { v, i: 0.3 };
    run(&mut sim, &mut lab, 3.0, |s, t| {
        pedal(
            cruise.pedal(s.car.telemetry().speed),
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
    let sim = crate::sim::Sim::new();
    let area = crate::training::Area::shared();
    let x =
        crate::training::WALL_X - 0.5 * (crate::training::STRIP_U[0] + crate::training::STRIP_U[1]);
    let strip = |key: &str| {
        let z = area.piece(key).unwrap().centre_z;
        sim.terrain.ground_near(x, z, 10.0)
    };
    vec![
        ("asphalt", strip("asphalt"), Feel::Rubber),
        ("gravel", strip("gravel"), Feel::Gravel),
        ("dry-sand", strip("dry-sand"), Feel::Sand),
        ("grass", strip("loam"), Feel::Grass),
        ("mud", strip("mud-pit"), Feel::Mud),
        ("scrub", crate::circuit::scrub(), Feel::Earth),
    ]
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
        ("hatchback", CarKind::Hatchback4x4),
        ("roadster", CarKind::Roadster),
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
