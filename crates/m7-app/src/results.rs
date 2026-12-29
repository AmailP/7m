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
pub fn name_or_dash(name: Option<&str>) -> String {
    match name {
        Some(n) if !n.trim().is_empty() => n.to_string(),
        _ => "—".to_string(),
    }
}

/// A car key as the player reads it ("camoscio" → "il Camoscio"); a key no car
/// has (a row from another version) as it is.
pub fn car_label(key: &str) -> String {
    crate::cars::CarKind::parse(key).map_or_else(|| key.to_string(), |k| k.label().to_string())
}

use crate::courses::{clock_text, tenths, Best, Counts, Finish, Penalty, Place};
use crate::laps::{Lap, Summary};

fn plural(n: u32, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The run's penalty counts for the clock line: "cones 2 · gates 1 · over 1", zeros left
/// out, "" when clean.
pub fn counts_text(c: Counts) -> String {
    let mut parts = Vec::new();
    if c.cones > 0 {
        parts.push(format!("cones {}", c.cones));
    }
    if c.missed > 0 {
        parts.push(format!("gates {}", c.missed));
    }
    if c.over > 0 {
        parts.push(format!("over {}", c.over));
    }
    if c.resets + c.road_resets > 0 {
        parts.push(format!("resets {}", c.resets + c.road_resets));
    }
    parts.join(" · ")
}

/// One row per kind of penalty present: its words and its seconds.
pub fn penalty_rows(c: Counts) -> Vec<(String, f64)> {
    let only = |cones, missed, over, resets| {
        Counts {
            cones,
            missed,
            over,
            resets,
            road_resets: 0,
        }
        .seconds()
    };
    let mut rows = Vec::new();
    if c.cones > 0 {
        rows.push((plural(c.cones, "cone", "cones"), only(c.cones, 0, 0, 0)));
    }
    if c.missed > 0 {
        rows.push((
            plural(c.missed, "gate missed", "gates missed"),
            only(0, c.missed, 0, 0),
        ));
    }
    if c.over > 0 {
        rows.push((format!("{} over the line", c.over), only(0, 0, c.over, 0)));
    }
    if c.resets > 0 {
        rows.push((plural(c.resets, "reset", "resets"), only(0, 0, 0, c.resets)));
    }
    if c.road_resets > 0 {
        let road = Counts {
            road_resets: c.road_resets,
            ..Counts::default()
        };
        rows.push((plural(c.road_resets, "reset", "resets"), road.seconds()));
    }
    rows
}

/// The pop-up for a penalty as it happens; its seconds come from the penalty itself.
pub fn popup_text(p: Penalty) -> String {
    let s = p.seconds();
    match p {
        Penalty::Cone => format!("CONE +{s:.0} s"),
        Penalty::Missed(1) => format!("GATE MISSED +{s:.0} s"),
        Penalty::Missed(n) => format!("{n} GATES MISSED +{s:.0} s"),
        Penalty::Over => format!("OVER THE LINE +{s:.0} s"),
        Penalty::Reset | Penalty::RoadReset => format!("RESET +{s:.0} s"),
    }
}

/// A difference with its sign, one decimal: "−0.6 s" (a true minus, U+2212), "+0.6 s".
pub fn signed_s(x: f64) -> String {
    let tenths = (x * 10.0).round();
    if tenths < 0.0 {
        format!("−{:.1} s", -tenths / 10.0)
    } else {
        format!("+{:.1} s", tenths / 10.0)
    }
}

/// A best as a line's body: "1:47.3 · Anna · la Piera · 17 Dec" (the car left out when
/// `with_car` is false); `None` for a row with no total.
pub fn best_body(car: &str, b: &Best, with_car: bool) -> Option<String> {
    let total = b.total?;
    let mut parts = vec![clock_text(total), name_or_dash(b.name.as_deref())];
    if with_car {
        parts.push(car_label(car));
    }
    parts.push(short_date(b.date.as_deref()));
    Some(parts.join(" · "))
}

/// A best as a labelled line, the body starting in column 10.
pub fn best_line(label: &str, car: &str, b: &Best) -> Option<String> {
    Some(format!("{label:<10}{}", best_body(car, b, true)?))
}

/// What a finished run says about its time.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    /// A station or challenge missed whole: no time.
    NoTime { skipped: u32 },
    /// Faster than the place's record; by how much, and the record it beat.
    NewRecord {
        gain: Option<f64>,
        old: Option<(String, Best)>,
    },
    /// Faster than the car's own best.
    NewBest { gain: f64, old: Best },
    /// The car's first time (and the place's record when nobody has one).
    FirstTime { new_record: bool },
    /// Slower than the car's best by this much [s].
    Off { by: f64 },
    /// Driven with a car model on trial: shown, not kept (`course_run::Runs::trial`).
    OnTrial,
}

/// Why a run with a car model on trial is not kept.
pub const ON_TRIAL: &str = "MODEL ON TRIAL";

/// What a run's total comes to against the car's best and the place's record, both as they
/// were before the run.
pub fn verdict(car_before: &Best, record_before: Option<&(String, Best)>, f: &Finish) -> Verdict {
    if f.skipped > 0 {
        return Verdict::NoTime { skipped: f.skipped };
    }
    // Compared at the precision the clock shows (tenths, as `clock_text` rounds them):
    // what the player reads and the verdict agree, so a run that reads the same as the
    // best is a tie, not a new best or a record.
    let total = tenths(f.total());
    // A record row without a total is no record.
    let record = record_before.and_then(|r| r.1.total.map(|t| (r, tenths(t))));
    let gain = |old: i64| (old - total) as f64 / 10.0;
    match (record, car_before.total.map(tenths)) {
        (Some((r, t)), _) if total < t => Verdict::NewRecord {
            gain: Some(gain(t)),
            old: Some(r.clone()),
        },
        (None, _) => Verdict::FirstTime { new_record: true },
        (_, None) => Verdict::FirstTime { new_record: false },
        (_, Some(b)) if total < b => Verdict::NewBest {
            gain: gain(b),
            old: car_before.clone(),
        },
        (_, Some(b)) => Verdict::Off {
            by: (total - b) as f64 / 10.0,
        },
    }
}

/// How a card line is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    Head,
    Plain,
    Penalty,
    Rule,
    Total,
    Verdict,
    /// What to do next.
    Next,
    Note,
}

/// A figure on a card line, which counts up from nothing when the line appears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    /// A time as m:ss.t.
    Clock(f64),
    /// Penalty seconds, "+30 s".
    Plus(f64),
    /// A difference, "−0.6 s".
    Gain(f64),
}

/// One line of a card: words on the left, a figure and/or words on the right.
#[derive(Clone, Debug, PartialEq)]
pub struct CardLine {
    pub left: String,
    pub value: Option<Value>,
    /// Words on the right: the whole right side without a value, after the figure with one.
    pub right: String,
    pub style: Style,
    pub badge: Option<&'static str>,
}

impl CardLine {
    fn new(style: Style, left: impl Into<String>) -> CardLine {
        CardLine {
            left: left.into(),
            value: None,
            right: String::new(),
            style,
            badge: None,
        }
    }

    fn with(mut self, v: Value) -> CardLine {
        self.value = Some(v);
        self
    }

    fn on_right(mut self, r: impl Into<String>) -> CardLine {
        self.right = r.into();
        self
    }

    /// The right side with its figure counted up to `frac` (0 to 1) of its value.
    pub fn right_at(&self, frac: f64) -> String {
        let figure = match self.value {
            Some(Value::Clock(v)) => clock_text(v * frac),
            Some(Value::Plus(v)) => format!("+{:.0} s", v * frac),
            Some(Value::Gain(v)) => signed_s(v * frac),
            None => String::new(),
        };
        format!("{figure}{}", self.right)
    }
}

/// The place's record word on its cards (`PlaceDef::record_word`).
fn record_word(place: Place) -> &'static str {
    place.def().record_word
}

/// What is missed whole at a place (`PlaceDef::missed`): "CHALLENGE(S)" in the yard,
/// "STATION(S)" on the loop.
fn missed_word(place: Place, n: u32) -> String {
    let w = place.def().missed[usize::from(n != 1)];
    format!("NO TIME: {n} {w} MISSED")
}

/// The finished run's card: driving time, each kind of penalty, the total, the verdict and
/// the bests as they stand after the run.
pub fn finish_card(
    place: Place,
    car: &str,
    f: &Finish,
    v: &Verdict,
    car_after: &Best,
    record_after: Option<&(String, Best)>,
) -> Vec<CardLine> {
    let mut c = vec![
        CardLine::new(Style::Head, format!("{} — FINISHED", place.label())),
        CardLine::new(Style::Plain, "driving time").with(Value::Clock(f.driving)),
    ];
    for (words, s) in penalty_rows(f.counts) {
        c.push(CardLine::new(Style::Penalty, words).with(Value::Plus(s)));
    }
    if !matches!(v, Verdict::NoTime { .. }) {
        c.push(CardLine::new(Style::Rule, ""));
        let mut total = CardLine::new(Style::Total, "total").with(Value::Clock(f.total()));
        if f.counts.is_clean() {
            total.badge = Some("CLEAN RUN");
        }
        c.push(total);
    }
    let record = format!("NEW {} RECORD!", record_word(place));
    match v {
        Verdict::NoTime { skipped } => {
            c.push(CardLine::new(Style::Verdict, missed_word(place, *skipped)));
        }
        Verdict::NewRecord { gain, old } => {
            let mut l = CardLine::new(Style::Verdict, record);
            if let Some(g) = gain {
                l = l.with(Value::Gain(-g));
            }
            c.push(l);
            if let Some((k, b)) = old {
                if let Some(body) = best_body(k, b, true) {
                    c.push(CardLine::new(Style::Note, format!("was {body}")));
                }
            }
        }
        Verdict::NewBest { gain, old } => {
            c.push(CardLine::new(Style::Verdict, "NEW BEST!").with(Value::Gain(-gain)));
            if let Some(body) = best_body(car, old, false) {
                c.push(CardLine::new(Style::Note, format!("was {body}")));
            }
        }
        Verdict::FirstTime { new_record } => {
            c.push(CardLine::new(Style::Verdict, "FIRST TIME SET"));
            if *new_record {
                c.push(CardLine::new(Style::Verdict, record));
            }
        }
        Verdict::OnTrial => {
            c.push(CardLine::new(Style::Verdict, format!("NOT SAVED: {ON_TRIAL}")));
        }
        Verdict::Off { by } => {
            c.push(CardLine::new(
                Style::Note,
                format!("{} off the car best", signed_s(*by)),
            ));
        }
    }
    foot(&mut c, car, car_after, record_after);
    c
}

/// How the try of a race being made ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TryEnd {
    /// Its streets are the race's: it can be saved. `named`: it has a name. `short`: it does not go all the way
    /// that was driven.
    Counts { named: bool, short: bool },
    /// It does not count: why. The race can be driven again as it is.
    Again(String),
    /// The race was changed since the try began.
    Changed,
}

/// The keys a try's card names, as they are bound (`None`: none is).
#[derive(Clone, Debug, Default)]
pub struct TryKeys {
    pub map: Option<String>,
    pub restart: Option<String>,
    pub save: String,
    pub try_it: String,
    /// A gamepad is there.
    pub pad: bool,
}

/// What a try's card says when it does not count.
const NO_TRY: &str = "THIS TRY DOES NOT COUNT";

/// The card at the finish of a try of the race `name`: its time, and what comes next.
pub fn try_card(name: &str, time: f64, end: &TryEnd, keys: &TryKeys) -> Vec<CardLine> {
    let next = |s: String| CardLine::new(Style::Next, s);
    let note = |s: &str| CardLine::new(Style::Note, s);
    let map = keys.map.clone().unwrap_or("the course map".into());
    let back = |c: &mut Vec<CardLine>, then: String| {
        c.push(next(format!("{map}: back to your race")));
        if keys.pad {
            c.push(note("gamepad: stop, then click the left stick"));
        }
        c.push(next(then));
    };
    let mut c = vec![
        CardLine::new(Style::Head, format!("{} — TRY FINISHED", name.to_uppercase())),
        CardLine::new(Style::Plain, "time").with(Value::Clock(time)),
        CardLine::new(Style::Rule, ""),
    ];
    match end {
        TryEnd::Counts { named, short } => {
            c.push(CardLine::new(Style::Verdict, "NOW SAVE IT"));
            back(&mut c, match named {
                true => format!("then {} saves it", keys.save),
                false => format!("then give it a name, and {} saves it", keys.save),
            });
            if *short {
                c.push(note("the race does not go all the way you went: a split there holds it"));
            }
            c.push(note("a try is no record: once it is saved, its times count"));
        }
        TryEnd::Again(why) => {
            c.push(CardLine::new(Style::Verdict, NO_TRY));
            c.push(note(why));
            let k = keys.restart.clone().unwrap_or("the restart key".into());
            let pad = if keys.pad { " or D-pad up" } else { "" };
            c.push(next(format!("{k}{pad}: back to the start box, to drive it again")));
            c.push(next(format!("{map}: back to your race, to change it")));
        }
        TryEnd::Changed => {
            c.push(CardLine::new(Style::Verdict, NO_TRY));
            c.push(note("the race was changed after this try began"));
            back(&mut c, format!("then {} tries it as it is now", keys.try_it));
        }
    }
    c
}

/// The bests lines closing a card: the car's, then the place's record.
fn foot(c: &mut Vec<CardLine>, car: &str, car_best: &Best, record: Option<&(String, Best)>) {
    if let Some(body) = best_body(car, car_best, true) {
        c.push(CardLine::new(Style::Note, "car best").on_right(body));
    }
    if let Some((k, b)) = record {
        if let Some(body) = best_body(k, b, true) {
            c.push(CardLine::new(Style::Note, "record").on_right(body));
        }
    }
}

/// What a lap card adds to the lap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LapTag {
    None,
    NoTime { skipped: u32 },
    VisitBest { gain: f64 },
    CarBest { gain: Option<f64> },
    Record { gain: Option<f64> },
    OnTrial,
}

/// The tag a lap earns from the verdict its total got and the visit's best before it.
pub fn lap_tag(v: &Verdict, visit_best_before: Option<f64>, total: f64) -> LapTag {
    match v {
        Verdict::NoTime { skipped } => LapTag::NoTime { skipped: *skipped },
        Verdict::OnTrial => LapTag::OnTrial,
        Verdict::NewRecord { gain, .. } => LapTag::Record { gain: *gain },
        Verdict::FirstTime { new_record: true } => LapTag::Record { gain: None },
        Verdict::NewBest { gain, .. } => LapTag::CarBest { gain: Some(*gain) },
        Verdict::FirstTime { new_record: false } => LapTag::CarBest { gain: None },
        // (at the clock's precision, as the verdict: a lap that reads the same as the
        // visit's best is not a new one)
        Verdict::Off { .. } => match visit_best_before {
            Some(b) if tenths(total) < tenths(b) => LapTag::VisitBest {
                gain: (tenths(b) - tenths(total)) as f64 / 10.0,
            },
            _ => LapTag::None,
        },
    }
}

/// The card shown for a few seconds after a lap of a place that laps (the loop).
pub fn lap_card(place: Place, lap: &Lap, tag: LapTag) -> Vec<CardLine> {
    let mut head = CardLine::new(Style::Head, format!("LAP {}", lap.n));
    if lap.timed() {
        head = head.with(Value::Clock(lap.total()));
    }
    // The penalties in the clock line's words with their seconds: one line, narrow enough
    // for the card to sit beside the readout (`run_hud::top_places`).
    let mut note = format!("driving {}", clock_text(lap.driving));
    if !lap.counts.is_clean() {
        note.push_str(&format!(
            " · {} +{:.0} s",
            counts_text(lap.counts),
            lap.counts.seconds()
        ));
    }
    let mut c = vec![head, CardLine::new(Style::Note, note)];
    let gained = |text: &str, g: Option<f64>| {
        let l = CardLine::new(Style::Verdict, text);
        match g {
            Some(g) => l.with(Value::Gain(-g)),
            None => l,
        }
    };
    match tag {
        LapTag::None => {}
        LapTag::NoTime { skipped } => {
            c.push(CardLine::new(Style::Verdict, missed_word(place, skipped)))
        }
        LapTag::OnTrial => {
            c.push(CardLine::new(Style::Verdict, format!("NOT SAVED: {ON_TRIAL}")))
        }
        LapTag::VisitBest { gain } => c.push(gained("BEST LAP", Some(gain))),
        LapTag::CarBest { gain } => c.push(gained("NEW BEST", gain)),
        LapTag::Record { gain } => {
            c.push(gained(&format!("NEW {} RECORD", record_word(place)), gain))
        }
    }
    c
}

/// The card shown once when the driver stops or leaves a place that laps (`Course::laps`:
/// the loop).
pub fn summary_card(
    place: Place,
    s: &Summary,
    car: &str,
    car_best: &Best,
    record: Option<&(String, Best)>,
) -> Vec<CardLine> {
    let laps = plural(s.laps as u32, "LAP", "LAPS");
    let mut c = vec![CardLine::new(
        Style::Head,
        format!("{} — {laps}", place.label()),
    )];
    if let Some((n, t)) = s.best {
        c.push(
            CardLine::new(Style::Plain, "best lap")
                .with(Value::Clock(t))
                .on_right(format!(" (lap {n})")),
        );
    }
    if let Some(a) = s.average {
        c.push(CardLine::new(Style::Plain, "average").with(Value::Clock(a)));
    }
    for (words, secs) in penalty_rows(s.counts) {
        c.push(CardLine::new(Style::Penalty, words).with(Value::Plus(secs)));
    }
    foot(&mut c, car, car_best, record);
    c
}

/// Pause between card lines [s] (design choice: slow enough to read each line as it
/// arrives, short enough that a seven-line card is up in about two seconds).
pub const LINE_S: f64 = 0.35;
/// A figure's count-up [s] (design choice: a quick roll, shorter than the pause between lines).
pub const COUNT_S: f64 = 0.3;

/// The lines of a card shown `age` seconds after it appeared, each with how far its figure
/// has counted up (0 to 1): line i appears at i * `LINE_S` and counts for `COUNT_S`.
pub fn reveal(lines: &[CardLine], age: f64) -> Vec<(CardLine, f64)> {
    lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| {
            let since = age - i as f64 * LINE_S;
            (since >= 0.0).then(|| (l.clone(), (since / COUNT_S).clamp(0.0, 1.0)))
        })
        .collect()
}

/// How long a card of `lines` lines takes to be shown whole [s].
pub fn reveal_s(lines: usize) -> f64 {
    lines.saturating_sub(1) as f64 * LINE_S + COUNT_S
}

/// Whether a card line is the "NO TIME" one, or a try's that does not count (drawn as a penalty, not as a prize).
pub fn is_no_time(l: &CardLine) -> bool {
    l.style == Style::Verdict && (l.left.starts_with("NO TIME") || l.left == NO_TRY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::courses::{Best, Counts, Finish, Penalty, Place};

    /// A try's card says what comes next, with the keys it is given; a gamepad's way only with one there.
    #[test]
    fn a_try_s_card_names_the_next_step() {
        let keys = TryKeys { map: Some("Cmd+J".into()), restart: Some("K".into()), save: "Cmd+S".into(), try_it: "T".into(), pad: false };
        let words = |end: TryEnd, keys: &TryKeys| try_card("Giro", 61.0, &end, keys).iter().map(|l| l.left.clone()).collect::<Vec<_>>().join("\n");
        let s = words(TryEnd::Counts { named: true, short: false }, &keys);
        assert!(s.contains("GIRO") && s.contains("NOW SAVE IT") && s.contains("Cmd+J: back to your race\nthen Cmd+S saves it"), "{s}");
        assert!(!s.contains("gamepad") && !s.contains("name") && !s.contains("split"), "{s}");
        let s = words(TryEnd::Counts { named: false, short: true }, &TryKeys { pad: true, map: None, ..keys.clone() });
        assert!(s.contains("the course map: back") && s.contains("left stick") && s.contains("give it a name") && s.contains("a split there"), "{s}");
        let s = words(TryEnd::Again("1 split missed".into()), &keys);
        assert!(s.contains(NO_TRY) && s.contains("1 split missed") && s.contains("K: back to the start box") && !s.contains("SAVE"), "{s}");
        let s = words(TryEnd::Changed, &keys);
        assert!(s.contains(NO_TRY) && s.contains("then T tries it"), "{s}");
    }

    fn best(total: f64, name: &str, date: &str) -> Best {
        Best {
            total: Some(total),
            driving: Some(total),
            counts: Some(Counts::default()),
            name: Some(name.into()),
            date: Some(date.into()),
            furthest: 9,
        }
    }

    fn finish(driving: f64, counts: Counts, skipped: u32) -> Finish {
        Finish {
            driving,
            counts,
            skipped,
            name: Some("Anna".into()),
            date: Some("2026-12-17".into()),
        }
    }

    fn texts(card: &[CardLine]) -> Vec<(String, String)> {
        card.iter()
            .map(|l| (l.left.clone(), l.right_at(1.0)))
            .collect()
    }

    #[test]
    fn counts_and_popups() {
        assert_eq!(
            counts_text(Counts {
                cones: 2,
                missed: 1,
                over: 0,
                resets: 0,
                road_resets: 0,
            }),
            "cones 2 · gates 1"
        );
        assert_eq!(
            counts_text(Counts {
                cones: 2,
                missed: 1,
                over: 1,
                resets: 2,
                road_resets: 0,
            }),
            "cones 2 · gates 1 · over 1 · resets 2"
        );
        assert_eq!(counts_text(Counts::default()), "");
        assert_eq!(popup_text(Penalty::Cone), "CONE +2 s");
        assert_eq!(popup_text(Penalty::Missed(1)), "GATE MISSED +10 s");
        assert_eq!(popup_text(Penalty::Missed(2)), "2 GATES MISSED +20 s");
        assert_eq!(popup_text(Penalty::Over), "OVER THE LINE +3 s");
        assert_eq!(popup_text(Penalty::Reset), "RESET +5 s");
        assert_eq!(signed_s(-0.64), "−0.6 s");
        assert_eq!(signed_s(2.05), "+2.1 s");
        assert_eq!(signed_s(0.0), "+0.0 s");
        assert_eq!(
            penalty_rows(Counts {
                cones: 2,
                missed: 3,
                over: 1,
                resets: 1,
                road_resets: 0,
            }),
            vec![
                ("2 cones".to_string(), 4.0),
                ("3 gates missed".to_string(), 30.0),
                ("1 over the line".to_string(), 3.0),
                ("1 reset".to_string(), 5.0)
            ]
        );
        assert_eq!(
            penalty_rows(Counts {
                cones: 1,
                missed: 1,
                over: 0,
                resets: 0,
                road_resets: 0,
            })[0]
                .0,
            "1 cone"
        );
        assert_eq!(
            penalty_rows(Counts {
                cones: 1,
                missed: 1,
                over: 0,
                resets: 0,
                road_resets: 0,
            })[1]
                .0,
            "1 gate missed"
        );
        assert!(penalty_rows(Counts::default()).is_empty());
    }

    #[test]
    fn best_lines() {
        let b = best(107.3, "Anna", "2026-12-17");
        assert_eq!(
            best_body("piera", &b, true).unwrap(),
            "1:47.3 · Anna · la Piera · 17 Dec"
        );
        assert_eq!(
            best_body("piera", &b, false).unwrap(),
            "1:47.3 · Anna · 17 Dec"
        );
        assert_eq!(best_body("piera", &Best::default(), true), None);
        assert_eq!(
            best_line("car best", "piera", &b).unwrap(),
            "car best  1:47.3 · Anna · la Piera · 17 Dec"
        );
        assert_eq!(
            best_line("record", "camoscio", &best(99.0, "Anna", "2026-12-12")).unwrap(),
            "record    1:39.0 · Anna · il Camoscio · 12 Dec"
        );
        let nameless = Best {
            total: Some(60.0),
            ..Best::default()
        };
        assert_eq!(
            best_body("scheggia", &nameless, true).unwrap(),
            "1:00.0 · — · la Scheggia · —"
        );
    }

    #[test]
    fn the_finish_card_adds_up() {
        let f = finish(
            74.3,
            Counts {
                cones: 0,
                missed: 3,
                over: 1,
                resets: 0,
                road_resets: 0,
            },
            0,
        );
        let after = best(107.3, "Anna", "2026-12-17");
        let card = finish_card(
            Place::Yard,
            "piera",
            &f,
            &Verdict::FirstTime { new_record: true },
            &after,
            Some(&("piera".into(), after.clone())),
        );
        let text = texts(&card);
        assert_eq!(
            &text[..6],
            &[
                ("TEST YARD — FINISHED".into(), "".into()),
                ("driving time".into(), "1:14.3".into()),
                ("3 gates missed".into(), "+30 s".into()),
                ("1 over the line".into(), "+3 s".into()),
                ("".into(), "".into()),
                ("total".into(), "1:47.3".into()),
            ]
        );
        assert_eq!(card[0].style, Style::Head);
        assert_eq!(card[1].style, Style::Plain);
        assert_eq!(card[2].style, Style::Penalty);
        assert_eq!(card[3].style, Style::Penalty);
        assert_eq!(card[4].style, Style::Rule);
        assert_eq!(card[5].style, Style::Total);
        assert_eq!(card[5].badge, None);
        assert!(text.iter().any(|t| t.0 == "FIRST TIME SET"));
        assert!(text.iter().any(|t| t.0 == "NEW YARD RECORD!"));
        assert!(text
            .iter()
            .any(|t| t.0 == "car best" && t.1 == "1:47.3 · Anna · la Piera · 17 Dec"));
        assert!(text
            .iter()
            .any(|t| t.0 == "record" && t.1 == "1:47.3 · Anna · la Piera · 17 Dec"));
        // The loop says its own place and word.
        let c = finish_card(
            Place::Circuit,
            "scheggia",
            &f,
            &Verdict::FirstTime { new_record: true },
            &after,
            None,
        );
        assert_eq!(c[0].left, "SCRUB LOOP — FINISHED");
        assert!(c.iter().any(|l| l.left == "NEW LOOP RECORD!"));
        assert!(!c.iter().any(|l| l.left == "record"));
    }

    #[test]
    fn a_clean_run_gets_its_badge() {
        let f = finish(80.0, Counts::default(), 0);
        let after = best(80.0, "Anna", "2026-12-17");
        let card = finish_card(
            Place::Yard,
            "scheggia",
            &f,
            &Verdict::FirstTime { new_record: false },
            &after,
            None,
        );
        assert!(card.iter().all(|l| l.style != Style::Penalty));
        let total = card.iter().find(|l| l.style == Style::Total).unwrap();
        assert_eq!(total.badge, Some("CLEAN RUN"));
        assert_eq!(total.right_at(1.0), "1:20.0");
        assert_eq!(card.iter().filter(|l| l.badge.is_some()).count(), 1);
    }

    #[test]
    fn verdicts() {
        let rec = (
            "camoscio".to_string(),
            best(99.0, "Anna", "2026-12-12"),
        );
        let car = best(107.3, "Anna", "2026-12-17");
        let clean = Counts::default();

        // A new record by one second.
        let f = finish(98.0, clean, 0);
        let v = verdict(&car, Some(&rec), &f);
        match &v {
            Verdict::NewRecord {
                gain: Some(g),
                old: Some((k, b)),
            } => {
                assert!((g - 1.0).abs() < 1e-9);
                assert_eq!(k, "camoscio");
                assert_eq!(b.total, Some(99.0));
            }
            other => panic!("{other:?}"),
        }
        let after = best(98.0, "Anna", "2026-12-17");
        let card = finish_card(
            Place::Yard,
            "piera",
            &f,
            &v,
            &after,
            Some(&("piera".into(), after.clone())),
        );
        let text = texts(&card);
        let i = text.iter().position(|t| t.0 == "NEW YARD RECORD!").unwrap();
        assert_eq!(text[i].1, "−1.0 s");
        assert_eq!(text[i + 1].0, "was 1:39.0 · Anna · il Camoscio · 12 Dec");

        // A new best of the car, not a record.
        let f = finish(105.0, clean, 0);
        let v = verdict(&car, Some(&rec), &f);
        match &v {
            Verdict::NewBest { gain, old } => {
                assert!((gain - 2.3).abs() < 1e-9);
                assert_eq!(old.total, Some(107.3));
            }
            other => panic!("{other:?}"),
        }
        let after = best(105.0, "Anna", "2026-12-17");
        let card = finish_card(Place::Yard, "piera", &f, &v, &after, Some(&rec));
        let text = texts(&card);
        let i = text.iter().position(|t| t.0 == "NEW BEST!").unwrap();
        assert_eq!(text[i].1, "−2.3 s");
        assert_eq!(text[i + 1].0, "was 1:47.3 · Anna · 17 Dec");
        assert!(text.iter().any(|t| t.0 == "record"));

        // Slower than the car's best.
        let v = verdict(&car, Some(&rec), &finish(109.4, clean, 0));
        match v {
            Verdict::Off { by } => assert!((by - 2.1).abs() < 1e-9),
            ref other => panic!("{other:?}"),
        }
        let card = finish_card(
            Place::Yard,
            "piera",
            &finish(109.4, clean, 0),
            &v,
            &car,
            Some(&rec),
        );
        assert!(texts(&card)
            .iter()
            .any(|t| t.0 == "+2.1 s off the car best"));
        // Level with it.
        assert_eq!(
            verdict(&car, Some(&rec), &finish(107.3, clean, 0)),
            Verdict::Off { by: 0.0 }
        );

        // A shortcut: no time, no total.
        let f = finish(
            70.0,
            Counts {
                cones: 1,
                missed: 0,
                over: 0,
                resets: 0,
                road_resets: 0,
            },
            1,
        );
        let v = verdict(&car, Some(&rec), &f);
        assert_eq!(v, Verdict::NoTime { skipped: 1 });
        let card = finish_card(Place::Yard, "piera", &f, &v, &car, Some(&rec));
        assert!(card
            .iter()
            .any(|l| l.left == "NO TIME: 1 CHALLENGE MISSED" && l.style == Style::Verdict));
        assert!(card
            .iter()
            .all(|l| l.style != Style::Total && l.left != "total"));
        let f2 = finish(70.0, clean, 2);
        let card = finish_card(
            Place::Yard,
            "piera",
            &f2,
            &Verdict::NoTime { skipped: 2 },
            &car,
            None,
        );
        assert!(card
            .iter()
            .any(|l| l.left == "NO TIME: 2 CHALLENGES MISSED"));
        let card = finish_card(
            Place::Circuit,
            "scheggia",
            &f2,
            &Verdict::NoTime { skipped: 2 },
            &car,
            None,
        );
        assert!(card.iter().any(|l| l.left == "NO TIME: 2 STATIONS MISSED"));

        // No rows at all; a record by another car and no row of our own.
        let f = finish(100.0, clean, 0);
        assert_eq!(
            verdict(&Best::default(), None, &f),
            Verdict::FirstTime { new_record: true }
        );
        assert_eq!(
            verdict(&Best::default(), Some(&rec), &f),
            Verdict::FirstTime { new_record: false }
        );
    }

    #[test]
    fn the_verdict_compares_what_the_clock_shows() {
        let car = best(107.3, "Anna", "2026-12-17");
        let rec = (
            "camoscio".to_string(),
            best(99.0, "Anna", "2026-12-12"),
        );
        let clean = Counts::default();
        let v = |t: f64| verdict(&car, Some(&rec), &finish(t, clean, 0));
        // 0.04 s faster than the car's best: the clock reads 1:47.3 both times, a tie.
        assert_eq!(clock_text(107.26), clock_text(107.3));
        assert_eq!(v(107.26), Verdict::Off { by: 0.0 });
        assert_eq!(
            texts(&finish_card(
                Place::Yard,
                "piera",
                &finish(107.26, clean, 0),
                &v(107.26),
                &car,
                Some(&rec)
            ))
            .iter()
            .any(|t| t.0 == "+0.0 s off the car best"),
            true
        );
        // 0.04 s slower: the same tie.
        assert_eq!(v(107.34), Verdict::Off { by: 0.0 });
        // A full tenth faster is a new best, shown with a minus.
        match v(107.2) {
            Verdict::NewBest { gain, .. } => assert!((gain - 0.1).abs() < 1e-9),
            o => panic!("{o:?}"),
        }
        assert_eq!(signed_s(-0.1), "−0.1 s");
        // The record: 0.04 faster shows the same clock, so no record; a tenth faster is one.
        let car_slow = best(120.0, "Anna", "2026-12-17");
        let r = |t: f64| verdict(&car_slow, Some(&rec), &finish(t, clean, 0));
        assert!(matches!(r(98.96), Verdict::NewBest { .. }));
        match r(98.9) {
            Verdict::NewRecord { gain: Some(g), .. } => assert!((g - 0.1).abs() < 1e-9),
            o => panic!("{o:?}"),
        }
        // A tie with the record at display precision, without a car best: first time, no record.
        assert_eq!(
            verdict(&Best::default(), Some(&rec), &finish(98.96, clean, 0)),
            Verdict::FirstTime { new_record: false }
        );
        // Slower by a hair over a tenth shows its sign.
        match v(107.45) {
            Verdict::Off { by } => assert!((by - 0.1).abs() < 1e-9 || (by - 0.2).abs() < 1e-9),
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn the_lap_card() {
        let lap = crate::laps::Lap {
            n: 4,
            driving: 59.2,
            counts: Counts {
                cones: 1,
                missed: 0,
                over: 0,
                resets: 0,
                road_resets: 0,
            },
            skipped: 0,
            splits: vec![],
        };
        let card = lap_card(Place::Circuit, &lap, LapTag::VisitBest { gain: 0.4 });
        assert_eq!(
            texts(&card),
            vec![
                ("LAP 4".to_string(), "1:01.2".to_string()),
                ("driving 0:59.2 · cones 1 +2 s".to_string(), "".to_string()),
                ("BEST LAP".to_string(), "−0.4 s".to_string()),
            ]
        );
        assert_eq!(card[0].style, Style::Head);
        assert_eq!(card[1].style, Style::Note);
        assert_eq!(card[2].style, Style::Verdict);
        // Clean, a record without a known gain.
        let clean = crate::laps::Lap {
            counts: Counts::default(),
            ..lap.clone()
        };
        let card = lap_card(Place::Circuit, &clean, LapTag::Record { gain: None });
        assert_eq!(card[1].left, "driving 0:59.2");
        assert_eq!(
            texts(&card)[2],
            ("NEW LOOP RECORD".to_string(), "".to_string())
        );
        let card = lap_card(Place::Circuit, &clean, LapTag::CarBest { gain: Some(1.5) });
        assert_eq!(
            texts(&card)[2],
            ("NEW BEST".to_string(), "−1.5 s".to_string())
        );
        let card = lap_card(Place::Circuit, &clean, LapTag::None);
        assert_eq!(card.len(), 2);
        // Every kind: the clock line's words and the seconds together, short enough
        // for the card to sit beside the readout (`run_hud::top_places`).
        let all = crate::laps::Lap {
            counts: Counts {
                cones: 2,
                missed: 1,
                over: 1,
                resets: 0,
                road_resets: 0,
            },
            ..lap.clone()
        };
        let card = lap_card(Place::Circuit, &all, LapTag::None);
        assert_eq!(
            card[1].left,
            "driving 0:59.2 · cones 2 · gates 1 · over 1 +17 s"
        );
        // A missed station: no time.
        let skipped = crate::laps::Lap { skipped: 1, ..lap };
        let card = lap_card(Place::Circuit, &skipped, LapTag::NoTime { skipped: 1 });
        assert_eq!(card[0].left, "LAP 4");
        assert_eq!(card[0].value, None);
        assert_eq!(card.last().unwrap().left, "NO TIME: 1 STATION MISSED");
        assert!(is_no_time(card.last().unwrap()));
        assert!(!is_no_time(&card[0]));
        let best = lap_card(Place::Circuit, &clean, LapTag::VisitBest { gain: 0.4 });
        assert!(best.iter().all(|l| !is_no_time(l)));
    }

    #[test]
    fn lap_tags() {
        let car = best(107.3, "Anna", "2026-12-17");
        let rec = ("scheggia".to_string(), best(99.0, "Anna", "2026-12-12"));
        let clean = Counts::default();
        let tag = |v: &Verdict, vb: Option<f64>, t: f64| lap_tag(v, vb, t);
        assert_eq!(
            tag(&Verdict::NoTime { skipped: 2 }, Some(100.0), 50.0),
            LapTag::NoTime { skipped: 2 }
        );
        let v = verdict(&car, Some(&rec), &finish(98.0, clean, 0));
        assert_eq!(tag(&v, None, 98.0), LapTag::Record { gain: Some(1.0) });
        assert_eq!(
            tag(&Verdict::FirstTime { new_record: true }, None, 90.0),
            LapTag::Record { gain: None }
        );
        assert_eq!(
            tag(&Verdict::FirstTime { new_record: false }, None, 90.0),
            LapTag::CarBest { gain: None }
        );
        let v = verdict(&car, Some(&rec), &finish(105.0, clean, 0));
        match tag(&v, Some(104.0), 105.0) {
            LapTag::CarBest { gain: Some(g) } => assert!((g - 2.3).abs() < 1e-9),
            o => panic!("{o:?}"),
        }
        // Off the car's best: only the visit's best earns a tag.
        let off = Verdict::Off { by: 2.0 };
        match tag(&off, Some(110.0), 109.0) {
            LapTag::VisitBest { gain } => assert!((gain - 1.0).abs() < 1e-9),
            o => panic!("{o:?}"),
        }
        assert_eq!(tag(&off, Some(108.0), 109.0), LapTag::None);
        assert_eq!(tag(&off, Some(109.0), 109.0), LapTag::None);
        // Compared as the clock shows them: 0.04 s quicker reads the same, no tag; a
        // tenth quicker is one, and the gain is the tenths read.
        assert_eq!(tag(&off, Some(109.0), 108.96), LapTag::None);
        assert_eq!(
            tag(&off, Some(109.0), 108.94),
            LapTag::VisitBest { gain: 0.1 }
        );
        assert_eq!(tag(&off, None, 109.0), LapTag::None);
    }

    #[test]
    fn the_summary_card() {
        let s = crate::laps::Summary {
            laps: 6,
            best: Some((4, 59.0)),
            average: Some(61.5),
            counts: Counts {
                cones: 2,
                missed: 0,
                over: 0,
                resets: 0,
                road_resets: 0,
            },
        };
        let car = best(59.0, "Anna", "2026-12-17");
        let rec = ("scheggia".to_string(), best(58.0, "Ben", "2026-12-10"));
        let card = summary_card(Place::Circuit, &s, "piera", &car, Some(&rec));
        let t = texts(&card);
        assert_eq!(t[0].0, "SCRUB LOOP — 6 LAPS");
        assert_eq!(t[1], ("best lap".to_string(), "0:59.0 (lap 4)".to_string()));
        assert_eq!(t[2], ("average".to_string(), "1:01.5".to_string()));
        assert_eq!(t[3], ("2 cones".to_string(), "+4 s".to_string()));
        assert_eq!(
            t[4],
            (
                "car best".to_string(),
                "0:59.0 · Anna · la Piera · 17 Dec".to_string()
            )
        );
        assert_eq!(
            t[5],
            (
                "record".to_string(),
                "0:58.0 · Ben · la Scheggia · 10 Dec".to_string()
            )
        );
        let one = crate::laps::Summary {
            laps: 1,
            best: None,
            average: None,
            counts: Counts::default(),
        };
        let card = summary_card(Place::Circuit, &one, "piera", &Best::default(), None);
        assert_eq!(card.len(), 1);
        assert_eq!(card[0].left, "SCRUB LOOP — 1 LAP");
    }

    #[test]
    fn the_card_counts_up_line_by_line() {
        let f = finish(
            74.3,
            Counts {
                cones: 0,
                missed: 3,
                over: 1,
                resets: 0,
                road_resets: 0,
            },
            0,
        );
        let after = best(107.3, "Anna", "2026-12-17");
        let card = finish_card(
            Place::Yard,
            "piera",
            &f,
            &Verdict::FirstTime { new_record: false },
            &after,
            None,
        );
        assert!(card.len() >= 6);
        assert_eq!(reveal(&card, 0.0).len(), 1);
        assert_eq!(reveal(&card, LINE_S - 0.01).len(), 1);
        assert_eq!(reveal(&card, LINE_S + 0.01).len(), 2);
        assert_eq!(reveal(&card, 100.0).len(), card.len());
        assert_eq!(reveal(&card, -1.0).len(), 0);
        // The "driving time" line (second) counts up from its own start.
        let half = reveal(&card, LINE_S + COUNT_S / 2.0);
        let (line, frac) = &half[1];
        assert_eq!(line.left, "driving time");
        assert!((frac - 0.5).abs() < 1e-6);
        assert_eq!(line.right_at(*frac), clock_text(74.3 * *frac));
        assert_eq!(line.right_at(0.5), "0:37.1");
        let done = reveal(&card, LINE_S + COUNT_S + 0.01);
        assert_eq!(done[1].1, 1.0);
        assert_eq!(done[1].0.right_at(done[1].1), "1:14.3");
        // Shown whole once the last line has counted up.
        assert!(reveal(&card, reveal_s(card.len()) - 0.01).last().unwrap().1 < 1.0);
        let whole = reveal(&card, reveal_s(card.len()));
        assert_eq!(whole.len(), card.len());
        assert!((whole.last().unwrap().1 - 1.0).abs() < 1e-9);
        assert_eq!(reveal_s(0), COUNT_S);
        // A line starts counting at zero when it appears.
        assert_eq!(reveal(&card, 0.0)[0].1, 0.0);
        // Penalty and gain values count too.
        let pen = &card[2];
        assert_eq!(pen.right_at(0.5), "+15 s");
        let g = CardLine {
            left: "x".into(),
            value: Some(Value::Gain(-2.0)),
            right: String::new(),
            style: Style::Verdict,
            badge: None,
        };
        assert_eq!(g.right_at(0.5), "−1.0 s");
    }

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
        assert_eq!(car_label("camoscio"), "il Camoscio");
        assert_eq!(car_label("piera"), "la Piera");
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
