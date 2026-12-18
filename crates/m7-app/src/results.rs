//! What the run HUD shows, as plain text: dates, names and car labels for the best lines.

/// Today's local date, "YYYY-MM-DD" (the date a best is kept under).
#[cfg(not(target_arch = "wasm32"))]
pub fn today() -> Option<String> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as i64;
    Some(crate::snapshot::local_time(secs).1.get(..10)?.to_string())
}

/// Today's local date, "YYYY-MM-DD", from the browser's clock.
#[cfg(target_arch = "wasm32")]
pub fn today() -> Option<String> {
    let d = js_sys::Date::new_0();
    Some(format!(
        "{:04}-{:02}-{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date()
    ))
}

/// "2026-12-17" as "17 Dec"; "—" for none or a date it cannot read.
#[cfg_attr(not(test), allow(dead_code))] // (the best lines', to come)
pub fn short_date(iso: Option<&str>) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let read = |s: &str| -> Option<String> {
        let mut it = s.split('-');
        let (y, m, d) = (it.next()?, it.next()?, it.next()?);
        let digits = |p: &str, n: usize| p.len() == n && p.bytes().all(|c| c.is_ascii_digit());
        if it.next().is_some() || !digits(y, 4) || !digits(m, 2) || !digits(d, 2) {
            return None;
        }
        let (m, d): (usize, u32) = (m.parse().ok()?, d.parse().ok()?);
        if !(1..=31).contains(&d) {
            return None;
        }
        Some(format!("{d} {}", MONTHS.get(m.checked_sub(1)?)?))
    };
    iso.and_then(read).unwrap_or_else(|| "—".to_string())
}

/// The driver's name, or "—" for none.
#[cfg_attr(not(test), allow(dead_code))] // (the best lines', to come)
pub fn name_or_dash(name: Option<&str>) -> String {
    match name {
        Some(n) if !n.trim().is_empty() => n.to_string(),
        _ => "—".to_string(),
    }
}

/// A car key as the player reads it ("hatchback-4x4" → "hatchback 4x4"); a key no car
/// has (a row from another version) as it is.
#[cfg_attr(not(test), allow(dead_code))] // (the best lines', to come)
pub fn car_label(key: &str) -> String {
    crate::cars::CarKind::parse(key).map_or_else(|| key.to_string(), |k| k.label().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_labels() {
        assert_eq!(short_date(Some("2026-12-17")), "17 Dec");
        assert_eq!(short_date(Some("2026-01-02")), "2 Jan");
        assert_eq!(short_date(Some("junk")), "—");
        assert_eq!(short_date(Some("2026-13-02")), "—");
        assert_eq!(short_date(Some("2026-12-32")), "—");
        assert_eq!(short_date(Some("26-12-17")), "—");
        assert_eq!(short_date(None), "—");
        assert_eq!(name_or_dash(None), "—");
        assert_eq!(name_or_dash(Some("Anna")), "Anna");
        assert_eq!(name_or_dash(Some("")), "—");
        assert_eq!(car_label("hatchback-4x4"), "hatchback 4x4");
        assert_eq!(car_label("city-car"), "city car");
        assert_eq!(car_label("unknown-car"), "unknown-car");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn today_is_an_iso_date() {
        let d = today().unwrap();
        assert_eq!(d.len(), 10);
        assert!(d.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 {
            c == '-'
        } else {
            c.is_ascii_digit()
        }));
        assert_ne!(short_date(Some(&d)), "—");
    }
}
