//! The sky's time: the computer's clock plus the drawer's time shift (saved in `sky.json`
//! beside `graphics.json`), or one fixed time for a run (`--time`).

use crate::solar::unix_from_local;
use bevy::prelude::*;

/// The time the sky shows.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct SkyClock {
    /// The drawer's time shift [min], -720 to 720 in 15-minute steps.
    pub shift_min: i32,
    /// This run's fixed time (`--time`) [Unix s]: the sky stands still at it.
    pub fixed: Option<f64>,
    /// Save shift changes to `sky.json` (not in tool runs).
    pub persist: bool,
}

/// The largest time shift either way [min].
pub const MAX_SHIFT_MIN: i32 = 12 * 60;
/// The shift's step [min].
pub const SHIFT_STEP_MIN: i32 = 15;

impl SkyClock {
    /// The sky's time at wall-clock time `now_unix` [Unix s].
    pub fn shown(&self, now_unix: f64) -> f64 {
        self.fixed
            .unwrap_or(now_unix + f64::from(self.shift_min) * 60.0)
    }

    /// Set the time shift (rounded to the step, within the range); saved when `persist`.
    pub fn set_shift(&mut self, min: i32) {
        let m = ((f64::from(min) / f64::from(SHIFT_STEP_MIN)).round() as i32 * SHIFT_STEP_MIN)
            .clamp(-MAX_SHIFT_MIN, MAX_SHIFT_MIN);
        if m != self.shift_min {
            self.shift_min = m;
            if self.persist {
                save(m);
            }
        }
    }

    /// The game's clock: the saved shift, saved again when changed.
    pub fn load() -> SkyClock {
        let mut c = SkyClock {
            shift_min: 0,
            fixed: None,
            persist: false,
        };
        c.set_shift(load_saved().unwrap_or(0));
        c.persist = true;
        c
    }

    /// A tool run's clock (`--screenshot`, `--shots`, `--bench`, `--selftest`): no saved
    /// shift read or written.
    pub fn tool_run(fixed: Option<f64>) -> SkyClock {
        SkyClock {
            shift_min: 0,
            fixed,
            persist: false,
        }
    }
}

/// The computer's clock [Unix s] (the one place the sky reads it; 0 in the web build,
/// which has no `SystemTime` and keeps its painted sky).
pub fn now_unix() -> f64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    }
    #[cfg(target_arch = "wasm32")]
    {
        0.0
    }
}

fn file() -> std::path::PathBuf {
    crate::paths::dirs().config.join("sky.json")
}

fn load_saved() -> Option<i32> {
    let text = crate::store::read_to_string(&file()).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v["shift_min"].as_i64().map(|m| m as i32)
}

fn save(shift_min: i32) {
    let path = file();
    if let Some(d) = path.parent() {
        let _ = crate::store::create_dir_all(d);
    }
    if let Err(e) = crate::store::write(
        &path,
        &(serde_json::json!({ "shift_min": shift_min }).to_string() + "\n"),
    ) {
        warn!("cannot save {}: {e}", path.display());
    }
}

/// `--time`: `HH:MM` (on day `today_days`, days since 1970) or `YYYY-MM-DDTHH:MM` /
/// `YYYY-MM-DD HH:MM`, Rome time -> Unix time.
pub fn parse_time(v: &str, today_days: i64) -> Result<f64, String> {
    let bad = || format!("'{v}' is not HH:MM or YYYY-MM-DDTHH:MM (Rome time)");
    let v = v.trim();
    let (date, time) = match v.split_once(['T', ' ']) {
        Some((d, t)) => (Some(d), t),
        None => (None, v),
    };
    let (h, m) = time.split_once(':').ok_or_else(bad)?;
    let num = |s: &str| -> Result<u32, String> {
        if s.is_empty() || !s.chars().all(|c| c.is_ascii_digit()) {
            return Err(bad());
        }
        s.parse().map_err(|_| bad())
    };
    let (h, m) = (num(h)?, num(m)?);
    if h > 23 || m > 59 {
        return Err(bad());
    }
    let (y, mo, d) = match date {
        None => crate::solar::civil_from_days(today_days),
        Some(d) => {
            let mut p = d.split('-');
            let (y, mo, dd) = (
                num(p.next().unwrap_or(""))? as i64,
                num(p.next().unwrap_or(""))?,
                num(p.next().unwrap_or(""))?,
            );
            if p.next().is_some() || !(1..=12).contains(&mo) || dd == 0 {
                return Err(bad());
            }
            (y, mo, dd)
        }
    };
    let t = unix_from_local(y, mo, d, h, m);
    // (a day past the month's end, as 30 February, comes back as another date)
    let (day, ..) = crate::solar::local_hm(t);
    if crate::solar::civil_from_days(day) != (y, mo, d) {
        return Err(bad());
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solar::local_hm;

    fn clock(shift_min: i32, fixed: Option<f64>) -> SkyClock {
        SkyClock {
            shift_min,
            fixed,
            persist: false,
        }
    }

    #[test]
    fn shift_rounds_and_clamps() {
        let mut c = clock(0, None);
        c.set_shift(37);
        assert_eq!(c.shift_min, 30);
        c.set_shift(-9999);
        assert_eq!(c.shift_min, -720);
        c.set_shift(9999);
        assert_eq!(c.shift_min, 720);
    }

    #[test]
    fn fixed_time_wins() {
        assert_eq!(clock(120, Some(5.0)).shown(1.0e9), 5.0);
        assert_eq!(clock(120, None).shown(1.0e9), 1.0e9 + 7200.0);
    }

    /// 2026-10-24 20:00 Rome (UTC+2) shifted by 12 h is 2026-10-25 07:00 Rome (UTC+1,
    /// after the switch back).
    #[test]
    fn shift_crosses_midnight_and_dst() {
        let t = clock(720, None).shown(unix_from_local(2026, 10, 24, 20, 0));
        assert_eq!(local_hm(t), (20_751, 7, 0));
    }

    #[test]
    fn parse_time_forms() {
        let today = 20_804; // 2026-12-17
        assert_eq!(
            parse_time("16:46", today).unwrap(),
            unix_from_local(2026, 12, 17, 16, 46)
        );
        assert_eq!(
            parse_time("2026-06-21T12:48", today).unwrap(),
            unix_from_local(2026, 6, 21, 12, 48)
        );
        assert_eq!(
            parse_time("2026-06-21 12:48", today).unwrap(),
            unix_from_local(2026, 6, 21, 12, 48)
        );
        for bad in [
            "25:00",
            "12:60",
            "noon",
            "2026-13-01T10:00",
            "2026-02-30T10:00",
            "",
        ] {
            assert!(parse_time(bad, today).is_err(), "{bad}");
        }
    }
}
