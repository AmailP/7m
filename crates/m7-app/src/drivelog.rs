//! In-app drive log for the control channel: a ring buffer of telemetry samples at
//! 100 Hz (about 120 s), the `drive_summary` analysis the tuning assistant reads, and raw
//! `trace` rows. Plain Rust (no Bevy); filled by `Sim::tick` when enabled.

use serde_json::{json, Map, Value};
use std::collections::VecDeque;

/// Sample period [s] and buffer length (120 s).
pub const SAMPLE_DT: f64 = 0.01;
pub const CAPACITY: usize = 12_000;

/// Channel names, in sample order.
pub const CHANNELS: [&str; NCH] = [
    "t",
    "speed_kmh",
    "gear",
    "rpm",
    "throttle",
    "brake",
    "steer",
    "handbrake",
    "raw_throttle",
    "raw_steer",
    "lat_g",
    "long_g",
    "yaw_rate_dps",
    "beta_deg",
    "fz_fl",
    "fz_fr",
    "fz_rl",
    "fz_rr",
    "kappa_fl",
    "kappa_fr",
    "kappa_rl",
    "kappa_rr",
    "alpha_fl_deg",
    "alpha_fr_deg",
    "alpha_rl_deg",
    "alpha_rr_deg",
    "sliding_fl",
    "sliding_fr",
    "sliding_rl",
    "sliding_rr",
    "camber_fl_deg",
    "camber_fr_deg",
    "camber_rl_deg",
    "camber_rr_deg",
    "twist_deg",
    "lsd_torque",
    "x",
    "z",
    "y",
    // Road scene: road index, station along it [m], offset from its centre line [m,
    // positive right]; NaN (null in JSON) on the lot. Static contact force [N].
    "road",
    "station",
    "offset",
    "contact_n",
];
pub const NCH: usize = 43;

// Channel indices used by the analysis.
const T: usize = 0;
const SPEED: usize = 1;
const GEAR: usize = 2;
const THR: usize = 4;
const BRK: usize = 5;
const STEER: usize = 6;
const HB: usize = 7;
const LAT: usize = 10;
const LONG: usize = 11;
const BETA: usize = 13;
const FZ: usize = 14;
const KAPPA: usize = 18;
const ALPHA: usize = 22;

pub type Sample = [f32; NCH];

/// Body slip angle above which an excursion counts as a spin [deg].
const SPIN_BETA: f32 = 35.0;
/// Below this body slip a spin is over and the next one can be counted [deg].
const SPIN_REARM: f32 = 10.0;
/// Rear slip ratio counted as wheelspin, and its minimum duration [s].
const SPIN_KAPPA: f32 = 0.15;
const WHEELSPIN_MIN: f32 = 0.2;
/// Slip ratio counted as a locked wheel.
const LOCK_KAPPA: f32 = -0.25;
const WHEEL: [&str; 4] = ["FL", "FR", "RL", "RR"];
const MAX_EVENTS: usize = 8;

#[derive(Default)]
pub struct DriveLog {
    pub samples: VecDeque<Sample>,
}

fn r(x: f64, digits: i32) -> f64 {
    let k = 10f64.powi(digits);
    (x * k).round() / k
}

impl DriveLog {
    pub fn push(&mut self, s: Sample) {
        if self.samples.len() == CAPACITY {
            self.samples.pop_front();
        }
        self.samples.push_back(s);
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    /// Samples of the last `seconds` (oldest first).
    fn window(&self, seconds: f64) -> Vec<&Sample> {
        let Some(last) = self.samples.back() else {
            return Vec::new();
        };
        let t0 = last[T] as f64 - seconds;
        let start = self
            .samples
            .iter()
            .position(|s| s[T] as f64 >= t0 - 1e-6)
            .unwrap_or(0);
        self.samples.range(start..).collect()
    }

    /// Raw rows for named channels, decimated to `hz`.
    pub fn trace(&self, seconds: f64, hz: f64, channels: &[String]) -> Result<Value, String> {
        let mut idx = Vec::new();
        for c in channels {
            match CHANNELS.iter().position(|n| n == c) {
                Some(i) => idx.push(i),
                None => {
                    return Err(format!(
                        "unknown channel '{c}'; channels: {}",
                        CHANNELS.join(", ")
                    ))
                }
            }
        }
        if idx.is_empty() {
            return Err(format!(
                "no channels given; channels: {}",
                CHANNELS.join(", ")
            ));
        }
        let w = self.window(seconds);
        let step = ((1.0 / (hz * SAMPLE_DT)).round() as usize).max(1);
        let now = w.last().map(|s| s[T]).unwrap_or(0.0);
        let mut rows = Vec::new();
        for s in w.iter().step_by(step) {
            let row: Vec<Value> = idx
                .iter()
                .map(|&i| {
                    // Time is reported relative to now (negative = seconds ago).
                    let v = if i == T {
                        (s[T] - now) as f64
                    } else {
                        s[i] as f64
                    };
                    json!(r(v, 3))
                })
                .collect();
            rows.push(Value::Array(row));
        }
        Ok(json!({
            "channels": idx.iter().map(|&i| if i == T { "t_rel" } else { CHANNELS[i] }).collect::<Vec<_>>(),
            "hz": r(1.0 / (step as f64 * SAMPLE_DT), 1),
            "rows": rows,
        }))
    }

    /// Compact numeric summary of the last `seconds` of driving.
    pub fn summary(&self, seconds: f64) -> Value {
        let w = self.window(seconds);
        if w.len() < 2 {
            return json!({"duration_s": 0.0, "note": "no driving recorded yet"});
        }
        let now = w.last().unwrap()[T];
        let n = w.len() as f64;
        let dt = SAMPLE_DT;
        let ago = |s: &Sample| r((now - s[T]) as f64, 1);

        let mut distance = 0.0;
        let (mut vmin, mut vmax, mut vsum) = (f64::MAX, f64::MIN, 0.0);
        let mut gears: std::collections::BTreeMap<i32, f64> = Default::default();
        let (mut thr_on, mut thr_full, mut steer_abs, mut steer_big, mut steer_max) =
            (0.0, 0.0, 0.0, 0.0, 0.0f64);
        let (mut lat_max, mut acc_max, mut brake_max) = (0.0f64, 0.0f64, 0.0f64);
        let (mut beta_sum, mut beta_n, mut beta_max) = (0.0, 0.0, 0.0f64);
        for s in &w {
            let v = s[SPEED] as f64;
            distance += v.abs() / 3.6 * dt;
            vmin = vmin.min(v);
            vmax = vmax.max(v);
            vsum += v;
            *gears.entry(s[GEAR] as i32).or_default() += dt;
            if s[THR] > 0.05 {
                thr_on += 1.0;
            }
            if s[THR] > 0.9 {
                thr_full += 1.0;
            }
            let st = (s[STEER] as f64).abs();
            steer_abs += st;
            steer_max = steer_max.max(st);
            if st > 0.5 {
                steer_big += 1.0;
            }
            lat_max = lat_max.max((s[LAT] as f64).abs());
            acc_max = acc_max.max(s[LONG] as f64);
            brake_max = brake_max.max(-(s[LONG] as f64));
            if v.abs() > 10.0 {
                beta_sum += (s[BETA] as f64).abs();
                beta_n += 1.0;
                beta_max = beta_max.max((s[BETA] as f64).abs());
            }
        }

        let back = |i: usize, secs: f64| -> usize { i.saturating_sub((secs / dt) as usize) };

        // Spins: body slip above SPIN_BETA (re-armed below SPIN_REARM).
        let mut spins = Vec::new();
        let mut n_spins = 0;
        let mut armed = true;
        for (i, s) in w.iter().enumerate() {
            let b = s[BETA].abs();
            if armed && b > SPIN_BETA && s[SPEED].abs() > 5.0 && s[GEAR] >= 0.0 {
                armed = false;
                n_spins += 1;
                let j0 = back(i, 1.5);
                let pre = &w[j0..=i];
                let first = pre.first().unwrap();
                let thr_mean = pre.iter().map(|p| p[THR] as f64).sum::<f64>() / pre.len() as f64;
                let thr_max = pre.iter().map(|p| p[THR] as f64).fold(0.0, f64::max);
                let thr_min = pre.iter().map(|p| p[THR] as f64).fold(1.0, f64::min);
                let lat = pre
                    .iter()
                    .map(|p| (p[LAT] as f64).abs())
                    .fold(0.0, f64::max);
                let brk = pre.iter().map(|p| p[BRK] as f64).fold(0.0, f64::max);
                let hb = pre.iter().map(|p| p[HB] as f64).fold(0.0, f64::max);
                let first_spin = pre.iter().find_map(|p| {
                    let (l, rr) = (p[KAPPA + 2], p[KAPPA + 3]);
                    if l.max(rr) > SPIN_KAPPA {
                        Some(if l >= rr { "RL" } else { "RR" })
                    } else {
                        None
                    }
                });
                spins.push(json!({
                    "ago_s": ago(s),
                    "gear": first[GEAR] as i32,
                    "speed_kmh": r(first[SPEED] as f64, 0),
                    "throttle_mean": r(thr_mean, 2),
                    "throttle_max": r(thr_max, 2),
                    "throttle_min": r(thr_min, 2),
                    "brake_max": r(brk, 2),
                    "handbrake": hb > 0.1,
                    "lat_g_max": r(lat, 2),
                    "rear_spun_first": first_spin.unwrap_or("none"),
                }));
            } else if b < SPIN_REARM {
                armed = true;
            }
        }

        // Wheelspin (rear slip ratio above threshold for a while) and lock-ups.
        let mut wheelspin = Vec::new();
        let mut n_wheelspin = 0;
        let mut run: Option<(usize, usize)> = None; // (start index, wheel)
        let mut locks = Vec::new();
        let mut n_locks = 0;
        let mut locked = [false; 4];
        for (i, s) in w.iter().enumerate() {
            let k = [s[KAPPA], s[KAPPA + 1], s[KAPPA + 2], s[KAPPA + 3]];
            let spinning = k[2].max(k[3]) > SPIN_KAPPA && s[SPEED].abs() > 1.0;
            match (run, spinning) {
                (None, true) => run = Some((i, if k[2] >= k[3] { 2 } else { 3 })),
                (Some((i0, wh)), false) => {
                    let dur = (s[T] - w[i0][T]) as f32;
                    if dur >= WHEELSPIN_MIN {
                        n_wheelspin += 1;
                        let a = w[i0];
                        wheelspin.push(json!({
                            "ago_s": ago(a), "duration_s": r(dur as f64, 2), "wheel": WHEEL[wh],
                            "gear": a[GEAR] as i32, "speed_kmh": r(a[SPEED] as f64, 0),
                            "throttle": r(a[THR] as f64, 2),
                        }));
                    }
                    run = None;
                }
                _ => {}
            }
            for wh in 0..4 {
                let is = k[wh] < LOCK_KAPPA && s[SPEED].abs() > 5.0;
                if is && !locked[wh] {
                    n_locks += 1;
                    locks.push(json!({
                        "ago_s": ago(s), "wheel": WHEEL[wh], "speed_kmh": r(s[SPEED] as f64, 0),
                        "brake": r(s[BRK] as f64, 2), "handbrake": s[HB] > 0.1, "gear": s[GEAR] as i32,
                    }));
                }
                locked[wh] = is;
            }
        }
        if let Some((i0, wh)) = run {
            let dur = now - w[i0][T];
            if dur >= WHEELSPIN_MIN {
                n_wheelspin += 1;
                let a = w[i0];
                wheelspin.push(json!({
                    "ago_s": ago(a), "duration_s": r(dur as f64, 2), "wheel": WHEEL[wh],
                    "gear": a[GEAR] as i32, "speed_kmh": r(a[SPEED] as f64, 0),
                    "throttle": r(a[THR] as f64, 2), "ongoing": true,
                }));
            }
        }

        // Inner rear load in hard corners.
        let mut inner_min: Option<(f64, &str)> = None;
        let mut corner_time = 0.0;
        for s in &w {
            if (s[LAT] as f64).abs() > 0.7 {
                corner_time += dt;
                let (l, rr) = (s[FZ + 2] as f64, s[FZ + 3] as f64);
                let (v, name) = if l < rr { (l, "RL") } else { (rr, "RR") };
                if inner_min.is_none_or(|(m, _)| v < m) {
                    inner_min = Some((v, name));
                }
            }
        }

        // Balance in steady cornering: mean |front slip angle| − mean |rear slip angle|.
        let (mut bal_sum, mut bal_n) = (0.0, 0.0);
        for s in &w {
            if (s[LAT] as f64).abs() > 0.4
                && (s[LONG] as f64).abs() < 0.15
                && s[SPEED] > 15.0
                && s[BETA].abs() < 15.0
            {
                let af = 0.5 * (s[ALPHA].abs() + s[ALPHA + 1].abs()) as f64;
                let ar = 0.5 * (s[ALPHA + 2].abs() + s[ALPHA + 3].abs()) as f64;
                bal_sum += af - ar;
                bal_n += 1.0;
            }
        }

        // Lift-off: throttle from > 0.5 to < 0.15 within 0.3 s while cornering, followed by
        // body slip growth over the next second.
        let mut lifts = Vec::new();
        let mut n_lifts = 0;
        let mut n_lift_slip = 0;
        let mut i = 0;
        while i < w.len() {
            let s = w[i];
            let j0 = back(i, 0.3);
            if s[THR] < 0.15
                && (s[LAT] as f64).abs() > 0.4
                && s[SPEED] > 15.0
                && w[j0..i].iter().any(|p| p[THR] > 0.5)
            {
                n_lifts += 1;
                let end = (i + (1.0 / dt) as usize).min(w.len() - 1);
                let b0 = s[BETA].abs() as f64;
                let bmax = w[i..=end]
                    .iter()
                    .map(|p| p[BETA].abs() as f64)
                    .fold(0.0, f64::max);
                let grew = bmax - b0 > 5.0;
                if grew {
                    n_lift_slip += 1;
                }
                lifts.push(json!({
                    "ago_s": ago(s), "speed_kmh": r(s[SPEED] as f64, 0), "gear": s[GEAR] as i32,
                    "lat_g": r(s[LAT] as f64, 2), "beta_deg_at_lift": r(b0, 1), "beta_deg_max_1s": r(bmax, 1),
                    "slip_grew": grew,
                }));
                // Skip to the end of this lift.
                while i < w.len() && w[i][THR] < 0.5 {
                    i += 1;
                }
                continue;
            }
            i += 1;
        }

        let last_n = |v: Vec<Value>| -> Value {
            let k = v.len().saturating_sub(MAX_EVENTS);
            Value::Array(v[k..].to_vec())
        };
        let gears_used: Map<String, Value> = gears
            .iter()
            .map(|(g, t)| {
                let name = match g {
                    -1 => "R".to_string(),
                    0 => "N".to_string(),
                    g => g.to_string(),
                };
                (name, json!(r(*t, 1)))
            })
            .collect();

        json!({
            "duration_s": r((now - w[0][T]) as f64, 1),
            "distance_m": r(distance, 0),
            "speed_kmh": {"min": r(vmin, 0), "mean": r(vsum / n, 0), "max": r(vmax, 0)},
            "gear_seconds": gears_used,
            "throttle": {"frac_pressed": r(thr_on / n, 2), "frac_above_90": r(thr_full / n, 2)},
            "steer": {"mean_abs": r(steer_abs / n, 2), "max_abs": r(steer_max, 2), "frac_above_half": r(steer_big / n, 2)},
            "g": {"lat_max": r(lat_max, 2), "accel_max": r(acc_max, 2), "brake_max": r(brake_max, 2)},
            "body_slip_deg": {"mean_abs_above_10kmh": r(if beta_n > 0.0 { beta_sum / beta_n } else { 0.0 }, 1), "max": r(beta_max, 1)},
            "spins": {"count": n_spins, "threshold_deg": r(SPIN_BETA as f64, 1), "events": last_n(spins)},
            "wheelspin": {"count": n_wheelspin, "kappa_threshold": r(SPIN_KAPPA as f64, 2), "events": last_n(wheelspin)},
            "lockups": {"count": n_locks, "kappa_threshold": r(LOCK_KAPPA as f64, 2), "events": last_n(locks)},
            "hard_cornering": {
                "seconds_above_0_7g": r(corner_time, 1),
                "min_inner_rear_load_n": inner_min.map(|(v, _)| json!(r(v, 0))).unwrap_or(Value::Null),
                "min_inner_rear_wheel": inner_min.map(|(_, n)| json!(n)).unwrap_or(Value::Null),
            },
            "balance": {
                "front_minus_rear_slip_deg": if bal_n > 0.0 { json!(r(bal_sum / bal_n, 2)) } else { Value::Null },
                "steady_cornering_s": r(bal_n * dt, 1),
                "meaning": "positive = understeer (fronts at larger slip angle), negative = oversteer",
            },
            "lift_off": {"count": n_lifts, "followed_by_slip_growth": n_lift_slip, "events": last_n(lifts)},
        })
    }
}
