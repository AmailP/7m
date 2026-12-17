//! Road-surface roughness, generated at load time from a [`RoughSpec`].
//!
//! Spectrum: ISO 8608 displacement PSD `Gd(n) = gd0 (n / n0)^-2` (n0 = 0.1 cycles/m),
//! band-limited to n in [0.01, 2.0] cycles/m (wavelengths 100 m .. 0.5 m), so nothing is
//! shorter than what the tyre contact patch resolves. The band is split at 0.2 cycles/m:
//!
//! - long wave, n in [0.01, 0.2] (100 m .. 5 m), per road along the station `s`: two wheel
//!   track profiles (d = -0.9 m and +0.9 m), each a sum of `N_COMP` sinusoids with
//!   log-spaced (jittered) frequencies, amplitudes `sqrt(2 Gd(n_k) dn_k)` and random
//!   phases. Each component is `sqrt(c) common + sqrt(1 - c) own`, the coherence `c`
//!   falling log-linearly from 1 at 100 m to 0.3 at 5 m. Tabulated every 0.5 m (f32),
//!   Catmull-Rom in `s` (C1), linear across `d` between the tracks, held beyond them.
//! - short wave, n in [0.2, 2.0] (5 m .. 0.5 m), one world-space periodic 2-D texture
//!   (128 m tile, 0.125 m grid, i16), isotropic: radial 2-D PSD ~ k^-3 (whose 1-D cut
//!   follows n^-2) synthesised by inverse FFT, then scaled so its variance equals the
//!   analytic band variance `gd0 n0^2 (1/0.2 - 1/2.0)`. Bilinear lookup, wrapping. A line
//!   cut through an isotropic band-limited field also carries power below 0.2 cycles/m
//!   (radial frequencies seen obliquely) and tapers towards 2 cycles/m, so at equal
//!   variance its in-band 1-D PSD is ~0.55 x `Gd` (~0.35 x near 2 cycles/m).
//!
//! Repair patches: `patches_per_km` per km of road, 2..15 m long, about one lane wide
//! (sometimes the full width), surface offset +-(2..5) mm, edges ramped (smoothstep over
//! `RAMP`) so the height stays continuous.
//!
//! Everything is deterministic from the seed; queries do not allocate.

use crate::format::RoughSpec;
use std::f64::consts::TAU;

const N0: f64 = 0.1;
const N_LO: f64 = 0.01;
const N_MID: f64 = 0.2;
const N_HI: f64 = 2.0;
/// Nominal wheel-track offset [m].
const TRACK: f64 = 0.9;
/// Long-wave table step [m].
const DS: f64 = 0.5;
const PAD: usize = 3;
const N_COMP: usize = 64;
/// Texture: 2^TEX_BITS cells per side of TEX_H metres.
const TEX_BITS: u32 = 10;
const TEX_N: usize = 1 << TEX_BITS;
const TEX_MASK: usize = TEX_N - 1;
const TEX_H: f64 = 0.125;
/// Patch edge ramp width [m].
const RAMP: f64 = 0.2;

/// A repaired patch of asphalt: station range, lateral range, height offset of its surface [m] (a few mm, + or -).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RepairPatch {
    pub s: [f64; 2],
    pub d: [f64; 2],
    pub dz: f64,
}

struct RoadRough {
    s_lo: f64,
    /// (left, right) track heights every `DS` from `s_lo` [m].
    table: Vec<[f32; 2]>,
    /// Sorted by `s[0]`.
    patches: Vec<RepairPatch>,
    /// Longest patch [m].
    reach: f64,
}

pub struct Roughness {
    roads: Vec<RoadRough>,
    tex: Vec<i16>,
    /// Metres per texture unit.
    tex_k: f64,
}

/// ISO 8608 displacement PSD [m^3].
fn gd(gd0: f64, n: f64) -> f64 {
    gd0 * (N0 / n) * (N0 / n)
}

/// Left/right track coherence: 1 at 100 m, 0.3 at 5 m (log-linear in n).
fn coherence(n: f64) -> f64 {
    (1.0 - 0.7 * (n / N_LO).ln() / (N_MID / N_LO).ln()).clamp(0.3, 1.0)
}

/// Band variance of `Gd` over [n_a, n_b] [m^2].
pub(crate) fn band_var(gd0: f64, na: f64, nb: f64) -> f64 {
    gd0 * N0 * N0 * (1.0 / na - 1.0 / nb)
}

/// splitmix64.
struct Rng(u64);

impl Rng {
    fn u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in (0, 1].
    fn f64(&mut self) -> f64 {
        ((self.u64() >> 11) + 1) as f64 * (1.0 / (1u64 << 53) as f64)
    }
    fn gauss2(&mut self) -> (f64, f64) {
        let r = (-2.0 * self.f64().ln()).sqrt();
        let (s, c) = (TAU * self.f64()).sin_cos();
        (r * c, r * s)
    }
}

fn smoothstep(u: f64) -> f64 {
    let x = (u * (1.0 / RAMP)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl Roughness {
    /// `roads[i] = (s0, s1, half)`: station range and largest |d| of road i.
    pub fn new(spec: &RoughSpec, roads: &[(f64, f64, f64)]) -> Roughness {
        let gd0 = spec.gd0.max(0.0);
        let roads = roads
            .iter()
            .enumerate()
            .map(|(i, &(s0, s1, half))| {
                let mut rng = Rng(spec.seed ^ (i as u64 + 1).wrapping_mul(0xD1B5_4A32_D192_ED03));
                let (s0, s1) = (s0.min(s1), s0.max(s1));
                let table = long_wave(&mut rng, gd0, s1 - s0);
                let patches = repair_patches(&mut rng, spec.patches_per_km, s0, s1, half.abs());
                let reach = patches.iter().map(|p| p.s[1] - p.s[0]).fold(0.0, f64::max);
                RoadRough { s_lo: s0 - PAD as f64 * DS, table, patches, reach }
            })
            .collect();
        let (tex, unit) = texture_cached(spec.seed ^ 0x7E57_u64.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let tex_k = unit * band_var(gd0, N_MID, N_HI).sqrt();
        Roughness { roads, tex, tex_k }
    }

    /// Height offset of the road surface [m] (unscaled; the caller multiplies by a global scale)
    /// at station s, lateral d of road `road`, world position (x, z). = long-wave(road, s, d) + texture(x, z) + repair patches(road, s, d).
    /// An unknown road gives the texture alone.
    #[inline]
    pub fn at(&self, road: usize, s: f64, d: f64, x: f64, z: f64) -> f64 {
        let t = self.texture(x, z);
        match self.roads.get(road) {
            Some(r) => long(r, s, d) + patch(r, s, d) + t,
            None => t,
        }
    }

    /// The short-wave part alone (world-space, used on junction surfaces that have no single road).
    #[inline]
    pub fn texture(&self, x: f64, z: f64) -> f64 {
        let u = x * (1.0 / TEX_H);
        let v = z * (1.0 / TEX_H);
        let (fu, fv) = (u.floor(), v.floor());
        let (tu, tv) = (u - fu, v - fv);
        let i0 = (fu as i64 as usize) & TEX_MASK;
        let j0 = (fv as i64 as usize) & TEX_MASK;
        let i1 = (i0 + 1) & TEX_MASK;
        let r0 = j0 << TEX_BITS;
        let r1 = ((j0 + 1) & TEX_MASK) << TEX_BITS;
        let t = &self.tex;
        let a = t[r0 + i0] as f64 + (t[r0 + i1] as f64 - t[r0 + i0] as f64) * tu;
        let b = t[r1 + i0] as f64 + (t[r1 + i1] as f64 - t[r1 + i0] as f64) * tu;
        (a + (b - a) * tv) * self.tex_k
    }

    pub fn patches(&self, road: usize) -> &[RepairPatch] {
        self.roads.get(road).map_or(&[], |r| &r.patches)
    }

    /// Long-wave part alone (tests).
    #[cfg(test)]
    fn long_wave(&self, road: usize, s: f64, d: f64) -> f64 {
        long(&self.roads[road], s, d)
    }
}

/// Both track profiles of one road over `len` metres (+ `PAD` samples each side).
fn long_wave(rng: &mut Rng, gd0: f64, len: f64) -> Vec<[f32; 2]> {
    let n = (len / DS).ceil() as usize + 1 + 2 * PAD;
    let mut acc = vec![[0.0f64; 2]; n];
    let dln = (N_MID / N_LO).ln() / N_COMP as f64;
    for k in 0..N_COMP {
        let lo = N_LO * (dln * k as f64).exp();
        let dn = lo * (dln.exp() - 1.0);
        let nk = lo * (dln * rng.f64()).exp();
        let amp = (2.0 * gd(gd0, nk) * dn).sqrt();
        let c = coherence(nk);
        let (wc, wo) = (c.sqrt() * amp, (1.0 - c).sqrt() * amp);
        let pc = TAU * rng.f64();
        let pl = TAU * rng.f64();
        let pr = TAU * rng.f64();
        // Side value = Im(P e^{i w s}), P = wc e^{i pc} + wo e^{i p_side}.
        let al = [wc * pc.cos() + wo * pl.cos(), wc * pc.sin() + wo * pl.sin()];
        let ar = [wc * pc.cos() + wo * pr.cos(), wc * pc.sin() + wo * pr.sin()];
        let w = TAU * nk * DS;
        let (sw, cw) = w.sin_cos();
        let (mut zs, mut zc) = (0.0f64, 1.0f64);
        for (i, a) in acc.iter_mut().enumerate() {
            if i % 1024 == 0 {
                (zs, zc) = (w * i as f64).sin_cos();
            }
            a[0] += al[0] * zs + al[1] * zc;
            a[1] += ar[0] * zs + ar[1] * zc;
            (zs, zc) = (zs * cw + zc * sw, zc * cw - zs * sw);
        }
    }
    acc.iter().map(|a| [a[0] as f32, a[1] as f32]).collect()
}

fn repair_patches(rng: &mut Rng, per_km: f64, s0: f64, s1: f64, half: f64) -> Vec<RepairPatch> {
    let len = s1 - s0;
    let mut out = Vec::new();
    if len < 2.0 || half < 4.0 * RAMP || per_km.is_nan() || per_km <= 0.0 {
        return out;
    }
    let count = (len * 1e-3 * per_km + rng.f64()).floor() as usize;
    for _ in 0..count {
        let pl = (2.0 + 13.0 * rng.f64()).min(len);
        let a = s0 + (len - pl) * rng.f64();
        let lane = [0.3, 3.3f64.min(half)];
        let pick = rng.f64();
        let d = if pick < 0.15 || lane[1] - lane[0] < 4.0 * RAMP {
            [-half, half]
        } else if pick < 0.575 {
            [-lane[1], -lane[0]]
        } else {
            lane
        };
        let mag = 0.002 + 0.003 * rng.f64();
        let dz = if rng.u64() & 1 == 0 { mag } else { -mag };
        out.push(RepairPatch { s: [a, a + pl], d, dz });
    }
    out.sort_by(|p, q| p.s[0].total_cmp(&q.s[0]));
    out
}

#[inline]
fn long(r: &RoadRough, s: f64, d: f64) -> f64 {
    let n = r.table.len();
    let u = ((s - r.s_lo) * (1.0 / DS)).max(1.0).min((n - 2) as f64);
    let i = (u as usize).min(n - 3);
    let t = u - i as f64;
    let t2 = t * t;
    let w0 = 0.5 * t * ((2.0 - t) * t - 1.0);
    let w1 = 0.5 * (t2 * (3.0 * t - 5.0) + 2.0);
    let w2 = 0.5 * t * ((4.0 - 3.0 * t) * t + 1.0);
    let w3 = 0.5 * (t - 1.0) * t2;
    let p = &r.table[i - 1..i + 3];
    let side = |c: usize| w0 * p[0][c] as f64 + w1 * p[1][c] as f64 + w2 * p[2][c] as f64 + w3 * p[3][c] as f64;
    let (l, rt) = (side(0), side(1));
    let wd = ((d + TRACK) * (0.5 / TRACK)).clamp(0.0, 1.0);
    l + (rt - l) * wd
}

#[inline]
fn patch(r: &RoadRough, s: f64, d: f64) -> f64 {
    let ps = &r.patches;
    let mut j = ps.partition_point(|p| p.s[0] < s);
    let mut h = 0.0;
    while j > 0 {
        j -= 1;
        let p = &ps[j];
        if p.s[0] < s - r.reach {
            break;
        }
        if s < p.s[1] && d > p.d[0] && d < p.d[1] {
            h += p.dz * smoothstep(s - p.s[0]) * smoothstep(p.s[1] - s) * smoothstep(d - p.d[0]) * smoothstep(p.d[1] - d);
        }
    }
    h
}

/// In-place radix-2 FFT (`tw[k] = e^{-2 pi i k / n}`, k < n/2); `inv` conjugates the twiddles.
pub(crate) fn fft(re: &mut [f64], im: &mut [f64], tw: &[(f64, f64)], inv: bool) {
    let n = re.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let sg = if inv { -1.0 } else { 1.0 };
    let mut m = 2;
    while m <= n {
        let h = m / 2;
        let step = n / m;
        for b in (0..n).step_by(m) {
            for k in 0..h {
                let (c, s) = tw[k * step];
                let s = s * sg;
                let (a, q) = (b + k, b + k + h);
                let xr = re[q] * c - im[q] * s;
                let xi = re[q] * s + im[q] * c;
                re[q] = re[a] - xr;
                im[q] = im[a] - xi;
                re[a] += xr;
                im[a] += xi;
            }
        }
        m *= 2;
    }
}

pub(crate) fn twiddles(n: usize) -> Vec<(f64, f64)> {
    (0..n / 2)
        .map(|k| {
            let (s, c) = (-TAU * k as f64 / n as f64).sin_cos();
            (c, s)
        })
        .collect()
}

/// `texture`, made once per seed and copied after that: the baker builds the ground
/// again for every street it adds (a 1024 x 1024 FFT each time, 9 of Cefalù's 30 s).
/// Same values either way.
fn texture_cached(seed: u64) -> (Vec<i16>, f64) {
    static MADE: std::sync::Mutex<Vec<(u64, std::sync::Arc<(Vec<i16>, f64)>)>> = std::sync::Mutex::new(Vec::new());
    let found = MADE.lock().unwrap().iter().find(|m| m.0 == seed).map(|m| m.1.clone());
    let made = found.unwrap_or_else(|| {
        let t = std::sync::Arc::new(texture(seed));
        let mut m = MADE.lock().unwrap();
        // (a few seeds at most: the scenes' and the tests')
        if m.len() >= 4 {
            m.remove(0);
        }
        m.push((seed, t.clone()));
        t
    });
    (made.0.clone(), made.1)
}

/// Unit-variance isotropic short-wave texture (i16) and the value of one unit.
fn texture(seed: u64) -> (Vec<i16>, f64) {
    let n = TEX_N;
    let mut rng = Rng(seed);
    let mut re = vec![0.0f64; n * n];
    let mut im = vec![0.0f64; n * n];
    let df = 1.0 / (n as f64 * TEX_H);
    let sf = |i: usize| if i < n / 2 { i as f64 } else { i as f64 - n as f64 } * df;
    for j in 0..n {
        let fz = sf(j);
        for i in 0..n {
            let fx = sf(i);
            let k2 = fx * fx + fz * fz;
            if (N_MID * N_MID..=N_HI * N_HI).contains(&k2) {
                // 2-D PSD ~ k^-3  =>  amplitude ~ k^-1.5.
                let a = k2.powf(-0.75);
                let (g0, g1) = rng.gauss2();
                re[j * n + i] = a * g0;
                im[j * n + i] = a * g1;
            }
        }
    }
    let tw = twiddles(n);
    for pass in 0..2 {
        for r in 0..n {
            fft(&mut re[r * n..(r + 1) * n], &mut im[r * n..(r + 1) * n], &tw, true);
        }
        if pass == 0 {
            for j in 0..n {
                for i in j + 1..n {
                    re.swap(j * n + i, i * n + j);
                    im.swap(j * n + i, i * n + j);
                }
            }
        }
    }
    let mean = re.iter().sum::<f64>() / (n * n) as f64;
    let var = re.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / (n * n) as f64;
    let sd = var.sqrt().max(1e-300);
    let peak = re.iter().fold(0.0f64, |m, v| m.max(((v - mean) / sd).abs()));
    let unit = peak / 32767.0;
    let tex = re.iter().map(|v| ((v - mean) / sd / unit).round() as i16).collect();
    (tex, unit)
}

/// International Roughness Index [m/km] of a longitudinal profile sampled every `dx` m (standard golden quarter-car at 80 km/h: k1=653, k2=63.3, c=6.0, mu=0.15 per sprung mass, 250 mm base-length moving average per the ASTM E1926 / Sayers procedure).
pub fn iri(profile: &[f64], dx: f64) -> f64 {
    const V: f64 = 80.0 / 3.6;
    const K1: f64 = 653.0;
    const K2: f64 = 63.3;
    const C: f64 = 6.0;
    const MU: f64 = 0.15;
    if dx.is_nan() || dx <= 0.0 {
        return 0.0;
    }
    let k = ((0.25 / dx).round() as usize).max(1);
    let n = profile.len();
    if n < k + 2 {
        return 0.0;
    }
    // State [zs - y, zs', zu - y, zu'], input u = dy/dt (constant over a step).
    let dt = dx / V;
    let mut m = [[0.0f64; 5]; 5];
    m[0][1] = 1.0;
    m[0][4] = -1.0;
    m[1] = [-K2, -C, K2, C, 0.0];
    m[2][3] = 1.0;
    m[2][4] = -1.0;
    m[3] = [K2 / MU, C / MU, -(K1 + K2) / MU, -C / MU, 0.0];
    for row in m.iter_mut() {
        for v in row.iter_mut() {
            *v *= dt;
        }
    }
    let e = expm5(&m);
    // Initial slope over the first 11 m.
    let i11 = ((11.0 / dx).round() as usize).clamp(1, n - 1);
    let s0 = (profile[i11] - profile[0]) / (i11 as f64 * dx);
    let mut x = [0.0, V * s0, 0.0, V * s0];
    let inv_b = 1.0 / (k as f64 * dx);
    let mut sum = 0.0;
    let steps = n - k;
    for i in 0..steps {
        let u = V * (profile[i + k] - profile[i]) * inv_b;
        let mut y = [0.0; 4];
        for (r, yr) in y.iter_mut().enumerate() {
            *yr = e[r][0] * x[0] + e[r][1] * x[1] + e[r][2] * x[2] + e[r][3] * x[3] + e[r][4] * u;
        }
        x = y;
        sum += (x[1] - x[3]).abs();
    }
    // Mean |zs' - zu'| / V, m/m -> m/km.
    sum / steps as f64 / V * 1000.0
}

/// Matrix exponential (scaling and squaring, Taylor).
fn expm5(a: &[[f64; 5]; 5]) -> [[f64; 5]; 5] {
    let norm = a.iter().map(|r| r.iter().map(|v| v.abs()).sum::<f64>()).fold(0.0, f64::max);
    let sq = if norm > 0.5 { (norm / 0.5).log2().ceil() as u32 } else { 0 };
    let sc = 0.5f64.powi(sq as i32);
    let mul = |p: &[[f64; 5]; 5], q: &[[f64; 5]; 5]| {
        let mut r = [[0.0; 5]; 5];
        for i in 0..5 {
            for j in 0..5 {
                r[i][j] = (0..5).map(|l| p[i][l] * q[l][j]).sum();
            }
        }
        r
    };
    let mut s = [[0.0; 5]; 5];
    let mut term = [[0.0; 5]; 5];
    for i in 0..5 {
        s[i][i] = 1.0;
        term[i][i] = 1.0;
    }
    let mut x = *a;
    for row in x.iter_mut() {
        for v in row.iter_mut() {
            *v *= sc;
        }
    }
    for k in 1..=16 {
        term = mul(&term, &x);
        for row in term.iter_mut() {
            for v in row.iter_mut() {
                *v /= k as f64;
            }
        }
        for i in 0..5 {
            for j in 0..5 {
                s[i][j] += term[i][j];
            }
        }
    }
    for _ in 0..sq {
        s = mul(&s, &s);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;
    use std::hint::black_box;
    use std::time::Instant;

    fn spec(gd0: f64, seed: u64) -> RoughSpec {
        RoughSpec { seed, gd0, ..RoughSpec::default() }
    }

    /// A small road network: a 3 km main road, a 260 m side road and eight short links.
    fn test_roads() -> Vec<(f64, f64, f64)> {
        let mut r = vec![(0.0, 3040.0, 12.0), (0.0, 260.0, 9.0)];
        for i in 0..8 {
            r.push((0.0, 50.0 + 20.0 * i as f64, 4.0));
        }
        r
    }

    /// Welch periodogram (Hann, one-sided) of `x` sampled every `dx`, integrated over bands.
    fn band_powers(x: &[f64], dx: f64, seg: usize, bands: &[[f64; 2]]) -> Vec<f64> {
        let tw = twiddles(seg);
        let win: Vec<f64> = (0..seg).map(|i| 0.5 - 0.5 * (TAU * i as f64 / seg as f64).cos()).collect();
        let wss: f64 = win.iter().map(|w| w * w).sum();
        let mut psd = vec![0.0; seg / 2];
        let mut cnt = 0;
        let mut a = 0;
        while a + seg <= x.len() {
            let m = x[a..a + seg].iter().sum::<f64>() / seg as f64;
            let mut re: Vec<f64> = (0..seg).map(|i| (x[a + i] - m) * win[i]).collect();
            let mut im = vec![0.0; seg];
            fft(&mut re, &mut im, &tw, false);
            for (f, p) in psd.iter_mut().enumerate().skip(1) {
                *p += 2.0 * (re[f] * re[f] + im[f] * im[f]) * dx / wss;
            }
            cnt += 1;
            a += seg / 2;
        }
        let df = 1.0 / (seg as f64 * dx);
        bands
            .iter()
            .map(|b| psd.iter().enumerate().filter(|(f, _)| (b[0]..b[1]).contains(&(*f as f64 * df))).map(|(_, p)| p * df / cnt as f64).sum())
            .collect()
    }

    /// One-sided 1-D cut PSD of the texture: an isotropic field with 2-D PSD C k^-3 on
    /// [0.2, 2] and the band variance has the two-sided cut
    /// C (sqrt(4 - n^2) / n^2 - [n < 0.2] 2 sqrt(0.04 - n^2) / (0.2 n^2)).
    fn iso_cut(gd0: f64, n: f64) -> f64 {
        let c2 = band_var(gd0, N_MID, N_HI) / (TAU * (1.0 / N_MID - 1.0 / N_HI));
        let mut g = (N_HI * N_HI - n * n).max(0.0).sqrt() / (n * n);
        if n < N_MID {
            g -= 2.0 * (N_MID * N_MID - n * n).sqrt() / (N_MID * n * n);
        }
        2.0 * c2 * g
    }

    #[test]
    fn determinism() {
        let roads = test_roads();
        let a = Roughness::new(&RoughSpec::default(), &roads);
        let b = Roughness::new(&RoughSpec::default(), &roads);
        let c = Roughness::new(&spec(32e-6, 99), &roads);
        let mut rng = Rng(5);
        let mut differ = 0;
        for _ in 0..20000 {
            let r = (rng.u64() % roads.len() as u64) as usize;
            let s = roads[r].1 * rng.f64();
            let d = (rng.f64() * 2.0 - 1.0) * roads[r].2;
            let (x, z) = (4000.0 * (rng.f64() - 0.5), 4000.0 * (rng.f64() - 0.5));
            assert_eq!(a.at(r, s, d, x, z).to_bits(), b.at(r, s, d, x, z).to_bits());
            differ += (a.at(r, s, d, x, z) != c.at(r, s, d, x, z)) as usize;
        }
        assert!(differ > 19000);
        for r in 0..roads.len() {
            assert_eq!(a.patches(r), b.patches(r));
        }
    }

    #[test]
    fn spectrum() {
        let gd0 = 32e-6;
        let len = 40_000.0;
        let ro = Roughness::new(&spec(gd0, 3), &[(0.0, len, 4.0)]);
        // Long wave, along each track.
        let dx = 0.5;
        let want_l = band_var(gd0, N_LO, N_MID);
        let bands = [[0.01, 0.02], [0.02, 0.05], [0.05, 0.1], [0.1, 0.2]];
        for d in [-TRACK, TRACK] {
            let p: Vec<f64> = (0..(len / dx) as usize).map(|i| ro.long_wave(0, i as f64 * dx, d)).collect();
            let m = p.iter().sum::<f64>() / p.len() as f64;
            let var = p.iter().map(|v| (v - m) * (v - m)).sum::<f64>() / p.len() as f64;
            println!("long wave d={d:+}: rms {:.2} mm (analytic {:.2}), var ratio {:.3}", var.sqrt() * 1e3, want_l.sqrt() * 1e3, var / want_l);
            assert!((var / want_l - 1.0).abs() < 0.25);
            let bp = band_powers(&p, dx, 8192, &bands);
            for (b, v) in bands.iter().zip(&bp) {
                let w = band_var(gd0, b[0], b[1]);
                println!("  band {:?}: {:.3}", b, v / w);
                assert!((v / w - 1.0).abs() < 0.35, "band {b:?} ratio {}", v / w);
            }
        }
        // Short wave, along a line oblique to the grid (crosses many tile wraps).
        let dx = 0.0625;
        let (cx, cz) = (0.37f64.cos(), 0.37f64.sin());
        let p: Vec<f64> = (0..(len / dx) as usize).map(|i| ro.texture(i as f64 * dx * cx, i as f64 * dx * cz)).collect();
        let m = p.iter().sum::<f64>() / p.len() as f64;
        let var = p.iter().map(|v| (v - m) * (v - m)).sum::<f64>() / p.len() as f64;
        let want_s = band_var(gd0, N_MID, N_HI);
        println!("short wave: rms {:.3} mm (analytic {:.3}), var ratio {:.3}", var.sqrt() * 1e3, want_s.sqrt() * 1e3, var / want_s);
        assert!((var / want_s - 1.0).abs() < 0.25);
        let bands = [[0.05, 0.2], [0.2, 0.5], [0.5, 1.0], [1.0, 2.0]];
        let bp = band_powers(&p, dx, 4096, &bands);
        let cut = |n: f64| iso_cut(gd0, n);
        for (b, v) in bands.iter().zip(&bp) {
            let steps = 2000;
            let h = (b[1] - b[0]) / steps as f64;
            let iso: f64 = (0..steps).map(|i| cut(b[0] + (i as f64 + 0.5) * h) * h).sum();
            let w = band_var(gd0, b[0].max(N_MID), b[1].max(N_MID));
            println!("  band {:?}: vs isotropic cut {:.3}, vs ISO Gd {:.3}", b, v / iso, v / w);
            assert!((v / iso - 1.0).abs() < 0.3, "band {b:?} ratio {}", v / iso);
        }
    }

    #[test]
    fn continuity() {
        let roads = test_roads();
        let ro = Roughness::new(&spec(32e-6, 11), &roads);
        let h = 0.01;
        let mut worst = 0.0f64;
        let mut check = |r: usize, s: f64, d: f64, x: f64, z: f64| {
            let v = ro.at(r, s, d, x, z);
            for (ds, dd, dxx, dz) in [(h, 0.0, 0.0, 0.0), (0.0, h, 0.0, 0.0), (0.0, 0.0, h, 0.0), (0.0, 0.0, 0.0, h)] {
                let e = (ro.at(r, s + ds, d + dd, x + dxx, z + dz) - v).abs();
                worst = worst.max(e);
                assert!(e < 5e-4, "jump {e} at road {r} s {s} d {d} x {x} z {z}");
            }
        };
        let mut rng = Rng(21);
        for _ in 0..300_000 {
            let r = (rng.u64() % roads.len() as u64) as usize;
            let (s0, s1, half) = roads[r];
            let s = s0 - 5.0 + (s1 - s0 + 10.0) * rng.f64();
            let d = (rng.f64() * 2.4 - 1.2) * half;
            check(r, s, d, 3000.0 * (rng.f64() - 0.5), 3000.0 * (rng.f64() - 0.5));
        }
        // Across every patch edge and corner, the table ends and the tile wraps.
        for (r, &(rs0, rs1, _)) in roads.iter().enumerate() {
            for p in ro.patches(r) {
                for &s in &[p.s[0], p.s[1]] {
                    for i in -40..40 {
                        let e = i as f64 * 0.0025;
                        for &d in &[p.d[0], p.d[1], 0.5 * (p.d[0] + p.d[1])] {
                            check(r, s + e, d - 0.05, 1.0, 2.0);
                            check(r, s + e, d + e, 1.0, 2.0);
                            check(r, 0.5 * (p.s[0] + p.s[1]), d + e, 1.0, 2.0);
                        }
                    }
                }
            }
            for &s in &[rs0, rs1] {
                for i in -400..400 {
                    check(r, s + i as f64 * 0.005, 0.3, 5.0, 5.0);
                }
            }
        }
        let tile = TEX_N as f64 * TEX_H;
        for k in -3..=3 {
            for i in -200..200 {
                let w = k as f64 * tile + i as f64 * 0.003;
                check(0, 100.0, 0.0, w, 37.3);
                check(0, 100.0, 0.0, 37.3, w);
                check(0, 100.0, 0.0, w, w);
            }
        }
        println!("largest change over 1 cm: {:.3} mm", worst * 1e3);
    }

    /// Analytic steady-state (zs' - zu') / (omega y) of the golden car at n cycles/m.
    fn gain(n: f64) -> f64 {
        let v = 80.0 / 3.6;
        let w = TAU * n * v;
        // Complex helpers as (re, im).
        let mul = |a: (f64, f64), b: (f64, f64)| (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
        let div = |a: (f64, f64), b: (f64, f64)| {
            let q = b.0 * b.0 + b.1 * b.1;
            ((a.0 * b.0 + a.1 * b.1) / q, (a.1 * b.0 - a.0 * b.1) / q)
        };
        let kk = (63.3, 6.0 * w);
        let s2 = -w * w;
        let den_s = (s2 + kk.0, kk.1);
        let t = div(mul(kk, kk), den_s);
        let den_u = (0.15 * s2 + kk.0 + 653.0 - t.0, kk.1 - t.1);
        let hu = div((653.0, 0.0), den_u);
        let hs = div(mul(kk, hu), den_s);
        let ma = {
            let a = PI * 0.25 * n;
            a.sin() / a
        };
        ((hs.0 - hu.0).powi(2) + (hs.1 - hu.1).powi(2)).sqrt() * ma.abs()
    }

    #[test]
    fn iri_sinusoid() {
        let v = 80.0 / 3.6;
        let dx = 0.05;
        let a = 0.005;
        for lambda in [1.5, 2.5, 5.0, 15.0, 40.0] {
            let n = 1.0 / lambda;
            let p: Vec<f64> = (0..(3000.0 / dx) as usize).map(|i| a * (TAU * n * i as f64 * dx).sin()).collect();
            let got = iri(&p, dx);
            let want = 2.0 / PI * a * TAU * n * v * gain(n) / v * 1000.0;
            println!("sinusoid a=5 mm, wavelength {lambda} m: IRI {got:.3} m/km, analytic {want:.3}");
            assert!((got / want - 1.0).abs() < 0.03, "{got} vs {want}");
        }
        // Sanity: the response peaks near 2.4 m and 15 m wavelengths.
        assert!(gain(1.0 / 2.4) > gain(1.0 / 5.0));
    }

    #[test]
    fn iri_table() {
        let dx = 0.05;
        let (cx, cz) = (0.6f64.cos(), 0.6f64.sin());
        let len = 1000.0;
        // Analytic Gaussian IRI over the full band per unit gd0 (no patches, ISO 1-D PSD).
        let analytic = |gd0: f64, iso: bool| {
            let steps = 20000;
            let (l0, l1) = (1e-3f64.ln(), N_HI.ln());
            let h = (l1 - l0) / steps as f64;
            let var: f64 = (0..steps)
                .map(|i| {
                    let n = (l0 + (i as f64 + 0.5) * h).exp();
                    let lw = if n >= N_LO { gd(gd0, n) } else { 0.0 };
                    let g = match (iso, n < N_MID) {
                        (false, _) => lw,
                        (true, true) => lw + iso_cut(gd0, n),
                        (true, false) => iso_cut(gd0, n),
                    };
                    (TAU * n).powi(2) * gain(n).powi(2) * g * n * h
                })
                .sum();
            (2.0 / PI).sqrt() * var.sqrt() * 1000.0
        };
        println!("gd0 [1e-6 m^3] | IRI full (8 seeds: mean, min..max) | no patches | Gaussian analytic: ISO Gd on [0.01, 2] / with the isotropic texture cut");
        for gd0 in [16e-6, 32e-6, 64e-6, 256e-6] {
            let mut full = Vec::new();
            let mut bare = Vec::new();
            for seed in 0..8u64 {
                let ro = Roughness::new(&spec(gd0, 1000 + seed), &[(0.0, len, 4.0)]);
                let n = (len / dx) as usize + 1;
                let p: Vec<f64> = (0..n).map(|i| i as f64 * dx).map(|s| ro.at(0, s, TRACK, 50.0 + s * cx, -20.0 + s * cz)).collect();
                full.push(iri(&p, dx));
                let p: Vec<f64> = (0..n).map(|i| i as f64 * dx).map(|s| ro.long_wave(0, s, TRACK) + ro.texture(50.0 + s * cx, -20.0 + s * cz)).collect();
                bare.push(iri(&p, dx));
            }
            let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
            let lo = full.iter().cloned().fold(f64::INFINITY, f64::min);
            let hi = full.iter().cloned().fold(0.0, f64::max);
            println!("{:>6.0} | {:.2} ({:.2}..{:.2}) | {:.2} | {:.2} / {:.2}", gd0 * 1e6, mean(&full), lo, hi, mean(&bare), analytic(gd0, false), analytic(gd0, true));
        }
    }

    #[test]
    fn speed() {
        let roads = test_roads();
        let t0 = Instant::now();
        let ro = Roughness::new(&RoughSpec::default(), &roads);
        let gen = t0.elapsed().as_secs_f64() * 1e3;
        let t0 = Instant::now();
        let _tex = texture(1);
        let tex_ms = t0.elapsed().as_secs_f64() * 1e3;
        let table_bytes: usize = ro.roads.iter().map(|r| r.table.len() * 8 + r.patches.len() * std::mem::size_of::<RepairPatch>()).sum();
        let km: f64 = roads.iter().map(|r| (r.1 - r.0) * 1e-3).sum();
        println!(
            "new(): {gen:.1} ms (texture alone {tex_ms:.1} ms); road tables {:.1} KB for {km:.2} km = {:.1} KB/km; texture {} KB",
            table_bytes as f64 / 1024.0,
            table_bytes as f64 / 1024.0 / km,
            ro.tex.len() * 2 / 1024
        );
        // Random points over all roads.
        let mut rng = Rng(9);
        let q: Vec<(usize, f64, f64, f64, f64)> = (0..1 << 16)
            .map(|_| {
                let r = (rng.u64() % roads.len() as u64) as usize;
                (r, roads[r].1 * rng.f64(), (rng.f64() * 2.0 - 1.0) * roads[r].2, 3000.0 * rng.f64(), 3000.0 * rng.f64())
            })
            .collect();
        // Coherent: four contact patches of a car driving along the main road.
        let qc: Vec<(usize, f64, f64, f64, f64)> = (0..1 << 16)
            .map(|i| {
                let s = 100.0 + i as f64 * 0.003;
                let d = [-0.8, 0.8, -0.8, 0.8][i & 3] + 0.01 * (i % 7) as f64;
                (0, s, d, s * 0.8 + d * 0.6, s * 0.6 - d * 0.8)
            })
            .collect();
        for (name, q) in [("random", &q), ("coherent", &qc)] {
            let reps = 40;
            let t0 = Instant::now();
            let mut acc = 0.0;
            for _ in 0..reps {
                for &(r, s, d, x, z) in q.iter() {
                    acc += ro.at(black_box(r), black_box(s), black_box(d), black_box(x), black_box(z));
                }
            }
            let ns = t0.elapsed().as_secs_f64() * 1e9 / (reps * q.len()) as f64;
            black_box(acc);
            println!("at() {name}: {ns:.2} ns/call");
            // (Timings are reported; asserted only with M7_PERF_ASSERT set, on an idle machine.)
            if !cfg!(debug_assertions) && std::env::var_os("M7_PERF_ASSERT").is_some() {
                assert!(ns < 60.0);
            }
        }
        if !cfg!(debug_assertions) && std::env::var_os("M7_PERF_ASSERT").is_some() {
            assert!(gen < 150.0, "new() took {gen} ms");
        }
    }
}
