//! The local time as text: for the name of a file, and to be read.

/// The local time now, as `local_time` writes it: for a file's name, and to be read.
#[cfg(not(target_arch = "wasm32"))]
pub fn now_stamp() -> (String, String) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    local_time(secs)
}

/// (No wall clock in the web build: `SystemTime` is not available there.)
#[cfg(target_arch = "wasm32")]
pub fn now_stamp() -> (String, String) {
    ("web".into(), "unknown".into())
}

#[cfg(not(target_arch = "wasm32"))]
/// Unix time [s] to local (`YYYYMMDD-HHMMSS`, `YYYY-MM-DD HH:MM:SS +HH:MM`).
pub fn local_time(secs: i64) -> (String, String) {
    format_time(secs, utc_offset(secs))
}

#[cfg(not(target_arch = "wasm32"))]
/// Unix time [s] at a UTC offset [s] to (`YYYYMMDD-HHMMSS`, `YYYY-MM-DD HH:MM:SS +HH:MM`).
pub fn format_time(secs: i64, offset: i64) -> (String, String) {
    let t = secs + offset;
    let (days, sod) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (proleptic Gregorian).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let (hh, mm, ss) = (sod / 3600, sod / 60 % 60, sod % 60);
    let sign = if offset < 0 { '-' } else { '+' };
    let oa = offset.abs();
    (
        format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}"),
        format!(
            "{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02} {sign}{:02}:{:02}",
            oa / 3600,
            oa / 60 % 60
        ),
    )
}

/// The local UTC offset [s] at `secs`, from the C library (`localtime_r`).
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
fn utc_offset(secs: i64) -> i64 {
    use std::ffi::{c_char, c_int, c_long};
    // `struct tm` on these systems: nine ints, `tm_gmtoff`, `tm_zone` (spare room after).
    #[repr(C)]
    struct Tm {
        _fields: [c_int; 9],
        gmtoff: c_long,
        _zone: *const c_char,
        _spare: [u64; 8],
    }
    extern "C" {
        fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    }
    if std::mem::size_of::<c_long>() != 8 {
        return 0;
    }
    let mut tm = Tm {
        _fields: [0; 9],
        gmtoff: 0,
        _zone: std::ptr::null(),
        _spare: [0; 8],
    };
    // SAFETY: `localtime_r` is reentrant and writes one `struct tm` into `tm`, which is at
    // least that large; `secs` is a valid 64-bit `time_t` (64-bit targets only, checked
    // above).
    let r = unsafe { localtime_r(&secs, &mut tm) };
    if r.is_null() {
        0
    } else {
        tm.gmtoff as i64
    }
}

/// Elsewhere: UTC (the offset in the sidecar says so).
#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "linux",
    target_arch = "wasm32"
)))]
fn utc_offset(_secs: i64) -> i64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_format() {
        // 2026-12-14 14:30:12 UTC
        let t = 1_797_258_612;
        assert_eq!(
            format_time(t, 3600),
            (
                "20261214-153012".to_string(),
                "2026-12-14 15:30:12 +01:00".to_string()
            )
        );
        assert_eq!(format_time(0, -5 * 3600).0, "19691231-190000");
        assert_eq!(format_time(951_782_400, 0).0, "20000229-000000");
    }
}
