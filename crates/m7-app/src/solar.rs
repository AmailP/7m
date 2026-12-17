//! Where the sun stands: its elevation and azimuth for a time and a place, the local time
//! (Europe/Rome), and sunrise and sunset.

/// The sun's place in the sky.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunPos {
    pub elevation_deg: f64,
    pub azimuth_deg: f64,
}

/// Julian centuries since J2000.0 (UT used for TT: the 69 s difference moves the sun by
/// about 0.0008 deg, below this model's accuracy).
fn centuries(unix_s: f64) -> f64 {
    (unix_s / 86_400.0 + 2_440_587.5 - 2_451_545.0) / 36_525.0
}

/// The sun's apparent ecliptic longitude, the obliquity, the mean longitude, the mean
/// anomaly and the orbit's eccentricity [deg, deg, deg, deg, -]: NOAA's solar calculator
/// equations, after Meeus, Astronomical Algorithms, chapter 25 (low accuracy, about
/// 0.01 deg).
fn orbit(t: f64) -> (f64, f64, f64, f64, f64) {
    let r = f64::to_radians;
    let l0 = (280.46646 + t * (36_000.76983 + t * 0.000_303_2)).rem_euclid(360.0);
    let m = 357.52911 + t * (35_999.05029 - 0.000_153_7 * t);
    let e = 0.016_708_634 - t * (0.000_042_037 + 0.000_000_126_7 * t);
    let c = r(m).sin() * (1.914602 - t * (0.004817 + 0.000014 * t))
        + r(2.0 * m).sin() * (0.019993 - 0.000101 * t)
        + r(3.0 * m).sin() * 0.000289;
    let om = 125.04 - 1934.136 * t;
    let lambda = l0 + c - 0.00569 - 0.00478 * r(om).sin();
    let eps0 = 23.0 + (26.0 + (21.448 - t * (46.815 + t * (0.00059 - t * 0.001813))) / 60.0) / 60.0;
    let eps = eps0 + 0.00256 * r(om).cos();
    (lambda, eps, l0, m, e)
}

/// The sun's apparent declination [deg].
pub fn declination_deg(unix_s: f64) -> f64 {
    let (lambda, eps, ..) = orbit(centuries(unix_s));
    (eps.to_radians().sin() * lambda.to_radians().sin())
        .asin()
        .to_degrees()
}

/// The equation of time [min] (NOAA, after Meeus 28.3).
fn equation_of_time(t: f64) -> f64 {
    let (_, eps, l0, m, e) = orbit(t);
    let (l0, m) = (l0.to_radians(), m.to_radians());
    let y = (eps.to_radians() / 2.0).tan().powi(2);
    4.0 * (y * (2.0 * l0).sin() - 2.0 * e * m.sin() + 4.0 * e * y * m.sin() * (2.0 * l0).cos()
        - 0.5 * y * y * (4.0 * l0).sin()
        - 1.25 * e * e * (2.0 * m).sin())
    .to_degrees()
}

/// Atmospheric refraction at true elevation `h` [deg] -> [deg]: Bennett's formula as
/// Meeus 16.4 gives it (standard pressure and temperature; 0.57 deg at the horizon). Below
/// a degree under the horizon, where it no longer means anything, its value there is held,
/// so the sun's place moves without a jump (it is out of sight there).
fn refraction_deg(h: f64) -> f64 {
    let h = h.max(-1.0);
    1.0 / (h + 7.31 / (h + 4.4)).to_radians().tan() / 60.0
}

/// The sun's true (geometric) elevation and azimuth (from north, clockwise) [deg].
fn true_position(unix_s: f64, lat_deg: f64, lon_deg: f64) -> (f64, f64) {
    let t = centuries(unix_s);
    let decl = declination_deg(unix_s).to_radians();
    let minutes = (unix_s / 60.0).rem_euclid(1440.0);
    let solar_min = (minutes + equation_of_time(t) + 4.0 * lon_deg).rem_euclid(1440.0);
    let ha = (solar_min / 4.0 - 180.0).to_radians();
    let la = lat_deg.to_radians();
    let el = (la.sin() * decl.sin() + la.cos() * decl.cos() * ha.cos())
        .asin()
        .to_degrees();
    let az = ha
        .sin()
        .atan2(ha.cos() * la.sin() - decl.tan() * la.cos())
        .to_degrees()
        + 180.0;
    (el, az.rem_euclid(360.0))
}

/// The sun's elevation (with refraction) and azimuth (from north, clockwise) at a Unix
/// time, seen from latitude and longitude [deg, east positive].
pub fn sun_position(unix_s: f64, lat_deg: f64, lon_deg: f64) -> SunPos {
    let (el, az) = true_position(unix_s, lat_deg, lon_deg);
    SunPos {
        elevation_deg: el + refraction_deg(el),
        azimuth_deg: az,
    }
}

/// The unit vector towards the sun in the scene frame (X east, Y up, Z south).
pub fn sun_dir(p: SunPos) -> [f32; 3] {
    let (el, az) = (p.elevation_deg.to_radians(), p.azimuth_deg.to_radians());
    [
        (az.sin() * el.cos()) as f32,
        el.sin() as f32,
        (-az.cos() * el.cos()) as f32,
    ]
}

/// Days since 1970-01-01 of a calendar date (Howard Hinnant's days-from-civil).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The calendar date of a day number (the inverse of `days_from_civil`).
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The Unix time of 01:00 UTC on the last Sunday of a month (the EU's summer-time switch).
fn last_sunday_0100(y: i64, m: u32) -> f64 {
    let last = days_from_civil(y, m + 1, 1) - 1;
    // (1970-01-01 was a Thursday: weekday 0 = Sunday at day 3)
    let sunday = last - (last - 3).rem_euclid(7);
    sunday as f64 * 86_400.0 + 3600.0
}

/// Italy's offset from UTC at a Unix time [h]: 1, or 2 from the last Sunday of March
/// 01:00 UTC to the last Sunday of October 01:00 UTC (EU Directive 2000/84/EC).
pub fn rome_offset_h(unix_s: f64) -> i32 {
    let (y, ..) = civil_from_days((unix_s / 86_400.0).floor() as i64);
    if unix_s >= last_sunday_0100(y, 3) && unix_s < last_sunday_0100(y, 10) {
        2
    } else {
        1
    }
}

/// The Rome local date (days since 1970) and time of a Unix time.
pub fn local_hm(unix_s: f64) -> (i64, u32, u32) {
    let l = unix_s + f64::from(rome_offset_h(unix_s)) * 3600.0;
    let day = (l / 86_400.0).floor() as i64;
    let min = ((l - day as f64 * 86_400.0) / 60.0).floor() as u32;
    (day, min / 60, min % 60)
}

/// The Unix time of a Rome local date and time (in the hour that repeats in October, the
/// first one).
pub fn unix_from_local(y: i64, m: u32, d: u32, h: u32, min: u32) -> f64 {
    let local = days_from_civil(y, m, d) as f64 * 86_400.0 + f64::from(h * 3600 + min * 60);
    let summer = local - 7200.0;
    if rome_offset_h(summer) == 2 {
        summer
    } else {
        local - 3600.0
    }
}

/// The sun's elevation at sunrise and sunset: its centre 50 arcminutes below the horizon
/// (refraction 34', semi-diameter 16': the almanacs' convention) [deg].
const RISE_SET_DEG: f64 = -0.833;

/// Sunrise and sunset on the UTC day starting at `day` (a Unix time at 00:00 UTC) [Unix
/// s]; `None` when the sun does not cross that height that day. Uses the true elevation
/// (refraction is in the -0.833 deg).
pub fn rise_set(day: f64, lat: f64, lon: f64) -> (Option<f64>, Option<f64>) {
    let true_el = |t: f64| true_position(t, lat, lon).0;
    let mut rise = None;
    let mut set = None;
    let mut prev = true_el(day) - RISE_SET_DEG;
    for k in 1..=24 * 60 {
        let t = day + f64::from(k) * 60.0;
        let now = true_el(t) - RISE_SET_DEG;
        if (prev < 0.0) != (now < 0.0) {
            // bisect within the minute
            let (mut a, mut b) = (t - 60.0, t);
            for _ in 0..20 {
                let mid = 0.5 * (a + b);
                if (true_el(mid) - RISE_SET_DEG < 0.0) == (prev < 0.0) {
                    a = mid;
                } else {
                    b = mid;
                }
            }
            if prev < 0.0 {
                rise.get_or_insert(b);
            } else {
                set.get_or_insert(b);
            }
        }
        prev = now;
    }
    (rise, set)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Meeus, Astronomical Algorithms, example 25.a: 1992-10-13 0h TD, declination
    /// -7.78507 deg.
    #[test]
    fn declination_meeus_example() {
        assert!((declination_deg(718_934_400.0) + 7.785).abs() < 0.01);
    }

    /// 38.01 N 14.24 E (Castel di Tusa), 2026-12-17: NOAA's solar calculator equations
    /// give the sun at 28.6 deg, azimuth 181.8 deg at 11:06 UTC, rising at 06:13:03 UTC
    /// and setting at 15:45:09 UTC (centre at -0.833 deg).
    #[test]
    fn tusa_today() {
        let d = 1_797_465_600.0; // 2026-12-17 00:00 UTC
        let noon = sun_position(d + 11.0 * 3600.0 + 6.0 * 60.0, 38.01, 14.24);
        assert!((noon.elevation_deg - 28.6).abs() < 0.1, "{noon:?}");
        assert!((noon.azimuth_deg - 181.8).abs() < 0.3, "{noon:?}");
        let (r, s) = rise_set(d, 38.01, 14.24);
        assert!(
            (r.unwrap() - (d + 6.0 * 3600.0 + 13.0 * 60.0 + 3.0)).abs() < 20.0,
            "{r:?}"
        );
        assert!(
            (s.unwrap() - (d + 15.0 * 3600.0 + 45.0 * 60.0 + 9.0)).abs() < 20.0,
            "{s:?}"
        );
    }

    /// At true noon on the summer solstice: 90 - 38.01 + 23.44 = 75.4 deg (75.0 from the
    /// equations at 12:48 Rome time, a few minutes off true noon).
    #[test]
    fn summer_solstice_noon_elevation() {
        let p = sun_position(unix_from_local(2026, 6, 21, 12, 48), 38.01, 14.24);
        assert!((p.elevation_deg - 75.0).abs() < 0.5, "{p:?}");
    }

    #[test]
    fn rome_dst_edges() {
        assert_eq!(rome_offset_h(1_774_745_940.0), 1); // 2026-03-29 00:59 UTC
        assert_eq!(rome_offset_h(1_774_746_000.0), 2); // 01:00 UTC
        assert_eq!(rome_offset_h(1_792_889_940.0), 2); // 2026-10-25 00:59 UTC
        assert_eq!(rome_offset_h(1_792_890_000.0), 1); // 01:00 UTC
    }

    #[test]
    fn local_time_round_trip() {
        let t = unix_from_local(2026, 12, 17, 16, 46);
        assert_eq!(t, 1_797_465_600.0 + 15.0 * 3600.0 + 46.0 * 60.0);
        assert_eq!(local_hm(t), (20_804, 16, 46));
        let s = unix_from_local(2026, 7, 1, 9, 5);
        assert_eq!(local_hm(s).1, 9);
    }

    #[test]
    fn sun_dir_axes() {
        // +Z is south, +X east
        let d = sun_dir(SunPos {
            elevation_deg: 0.0,
            azimuth_deg: 180.0,
        });
        assert!(d[2] > 0.99 && d[1].abs() < 1e-6, "{d:?}");
        let e = sun_dir(SunPos {
            elevation_deg: 0.0,
            azimuth_deg: 90.0,
        });
        assert!(e[0] > 0.99, "{e:?}");
        let up = sun_dir(SunPos {
            elevation_deg: 90.0,
            azimuth_deg: 0.0,
        });
        assert!(up[1] > 0.999);
    }
}
