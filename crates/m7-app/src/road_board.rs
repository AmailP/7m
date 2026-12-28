//! What the records pane (`records_pane`) shows: on its left one table of every
//! challenge of the list (`challenge_list`), each row the same columns (name, type,
//! length, place, the best with the car driven) and the same Go (`course_run::go`: the
//! car to its start box, on its scene); on its right the chosen challenge's hall of fame
//! (`fame`: the best per car, or per driver, with set-up, date and penalties) and the
//! chosen line's splits with their gaps to the best. The coast road's lines are its
//! records (`road_records`), the lot's its bests per car (`courses::Bests`).

use crate::challenge_list::Entry;
use crate::challenges::Place;
use crate::course_run::Runs;
use crate::courses::clock_text;
use crate::drawer::{DIM, YELLOW};
use crate::road_records::{self, Record};
use crate::sim::Sim;
use bevy_egui::egui;

/// One row of the table, every entry's the same columns.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    /// The entry's kind, or "box only" for one with no course yet (`course_run::place_of`).
    pub kind: String,
    pub length: String,
    pub place: String,
    /// The best with the car `row` is given, or a dash.
    pub best: String,
}

pub const NONE: &str = "-";

/// The coast course's version whose records count: the one loaded, else the last seen.
fn coast_version(runs: &Runs) -> Option<String> {
    runs.coast
        .as_ref()
        .map(|c| c.version.clone())
        .or_else(|| runs.records.courses.last().map(|c| c.version.clone()))
}

/// The row of `e`: nothing in it is particular to one challenge.
pub fn row(e: &Entry, runs: &Runs, car: &str) -> Row {
    let place = crate::course_run::place_of(e);
    let best = match place {
        Some(Place::Coast) => {
            let v = coast_version(runs);
            runs.records
                .runs
                .iter()
                .filter(|r| Some(&r.version) == v.as_ref() && r.class.car == car)
                .map(|r| r.time)
                .min_by(f64::total_cmp)
        }
        Some(p) => runs.bests.get(p, car).total,
        None => None,
    };
    Row {
        name: e.name.clone(),
        kind: match place {
            Some(_) => e.kind.word().to_string(),
            None => "box only".to_string(),
        },
        length: e
            .length_m
            .map_or(NONE.to_string(), |m| format!("{:.1} km", m / 1000.0)),
        place: crate::challenge_list::where_text(e).to_string(),
        best: best.map_or(NONE.to_string(), clock_text),
    }
}

/// The row chosen when none is: the challenge whose box is nearest the car on the
/// ground it is on, else the first.
pub fn default_row(list: &[Entry], sim: &Sim) -> usize {
    let at = crate::course_run::observe(sim).pos;
    list.iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let m = crate::course_run::marks_here(sim, e)?;
            Some((i, (m.box_at[0] - at[0]).hypot(m.box_at[1] - at[1])))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0, |(i, _)| i)
}

/// One line of a hall of fame: a record kept (on the coast road its splits; on the lot,
/// as `best_times.json` keeps them, none), its car's name, its set-up in a few words and
/// its penalties.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub rec: Record,
    pub setup: String,
    pub penalties: String,
}

/// What a record is kept by besides the car and the driver, in a few words: the options
/// fitted (tyres among them), the input aid on or off, the road when not as baked.
pub fn setup_words(c: &road_records::Class) -> String {
    let mut v = vec![
        c.fit.clone(),
        if c.aids {
            "aids on".into()
        } else {
            "aids off".into()
        },
    ];
    if !c.road.is_empty() {
        v.push(c.road.clone());
    }
    v.retain(|s| !s.is_empty());
    v.join(", ")
}

/// The best line per car (or per driver) of `e`, fastest first: the coast road's records
/// on the course version that counts, the lot's bests per car.
pub fn fame(e: &Entry, runs: &Runs, by_driver: bool) -> Vec<Line> {
    let lines: Vec<Line> = match crate::course_run::place_of(e) {
        Some(Place::Coast) => {
            let v = coast_version(runs);
            runs.records
                .runs
                .iter()
                .filter(|r| Some(&r.version) == v.as_ref())
                .map(|r| Line {
                    setup: setup_words(&r.class),
                    penalties: if r.resets > 0 {
                        let n = crate::courses::Counts {
                            road_resets: r.resets,
                            ..Default::default()
                        };
                        format!("{} +{:.0} s", crate::results::counts_text(n), n.seconds())
                    } else {
                        String::new()
                    },
                    rec: r.clone(),
                })
                .collect()
        }
        Some(p) => runs
            .bests
            .rows
            .iter()
            .filter(|((place, _), b)| place == p.key() && b.total.is_some())
            .map(|((_, car), b)| {
                let label =
                    crate::cars::CarKind::parse(car).map_or(car.clone(), |k| k.label().to_string());
                Line {
                    rec: Record {
                        course: p.key().into(),
                        start: String::new(),
                        version: String::new(),
                        scene: "lot".into(),
                        driver: b.name.clone().unwrap_or_else(|| NONE.to_string()),
                        class: road_records::Class {
                            car: car.clone(),
                            car_label: label,
                            ..Default::default()
                        },
                        time: b.total.unwrap_or_default(),
                        resets: 0,
                        splits: Vec::new(),
                        date: b.date.clone().unwrap_or_else(|| NONE.to_string()),
                        game: String::new(),
                    },
                    // (`best_times.json` keeps no set-up.)
                    setup: NONE.to_string(),
                    penalties: b
                        .counts
                        .map(crate::results::counts_text)
                        .unwrap_or_default(),
                }
            })
            .collect(),
        None => Vec::new(),
    };
    let mut best: Vec<Line> = Vec::new();
    for l in lines {
        let key = |l: &Line| {
            if by_driver {
                l.rec.driver.clone()
            } else {
                l.rec.class.car.clone()
            }
        };
        match best.iter_mut().find(|b| key(b) == key(&l)) {
            Some(b) if b.rec.time <= l.rec.time => {}
            Some(b) => *b = l,
            None => best.push(l),
        }
    }
    best.sort_by(|a, b| a.rec.time.total_cmp(&b.rec.time));
    best
}

/// The left side of the records pane: the challenges, every row the same columns and the
/// same Go, greyed with its words where `refused` says why it is not offered
/// (`course_run::go_refused`); `cursor` is the row chosen (`Some(i)` back: a row clicked;
/// `go`: its Go).
pub fn challenge_table(
    ui: &mut egui::Ui,
    list: &[Entry],
    rows: &[Row],
    refused: &[Option<String>],
    cursor: usize,
    focused: bool,
    car: crate::cars::CarKind,
) -> (Option<usize>, Option<usize>) {
    let (mut pick, mut go) = (None, None);
    egui::Grid::new("records_table")
        .striped(true)
        .num_columns(6)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            for h in ["CHALLENGE", "TYPE", "LENGTH", "PLACE"] {
                ui.label(egui::RichText::new(h).color(YELLOW).small());
            }
            ui.label(
                egui::RichText::new(format!("BEST ({})", car.label()))
                    .color(YELLOW)
                    .small(),
            );
            ui.end_row();
            for (i, (e, r)) in list.iter().zip(rows).enumerate() {
                let mut name = egui::RichText::new(r.name.as_str()).strong();
                if i == cursor && focused {
                    name = name.color(YELLOW);
                }
                if ui
                    .selectable_label(i == cursor, name)
                    .on_hover_text(e.description.as_str())
                    .clicked()
                {
                    pick = Some(i);
                }
                for c in [&r.kind, &r.length, &r.place] {
                    ui.label(egui::RichText::new(c.as_str()).color(DIM));
                }
                ui.label(egui::RichText::new(r.best.as_str()).monospace());
                let why = refused.get(i).and_then(|w| w.as_deref());
                let b = ui
                    .push_id(("challenge_go", i), |ui| {
                        ui.add_enabled(why.is_none(), egui::Button::new("Go"))
                    })
                    .inner
                    .on_hover_text("To its start box, stopped; the start key there starts it")
                    .on_disabled_hover_text(why.unwrap_or_default());
                if b.clicked() {
                    go = Some(i);
                }
                ui.end_row();
            }
        });
    (pick, go)
}

/// The right side: `e`'s hall of fame (by car or by driver), the car driven marked, and
/// the chosen line's splits with their gaps to the best (and, by driver, to the best of
/// that line's car). `line` is the chosen line; a click on another comes back.
pub fn hall_of_fame(
    ui: &mut egui::Ui,
    runs: &Runs,
    e: &Entry,
    by_driver: bool,
    line: usize,
    focused: bool,
    car: &str,
) -> (Option<usize>, Option<bool>) {
    let (mut pick, mut toggle) = (None, None);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(e.name.as_str())
                .color(YELLOW)
                .strong()
                .size(16.0),
        );
        ui.add_space(12.0);
        if ui.selectable_label(!by_driver, "By car").clicked() {
            toggle = Some(false);
        }
        if ui.selectable_label(by_driver, "By driver").clicked() {
            toggle = Some(true);
        }
    });
    let place = crate::course_run::place_of(e);
    let file = match place {
        Some(Place::Coast) => Some(road_records::Records::file()),
        Some(_) => Some(crate::courses::Bests::file()),
        None => None,
    };
    if let Some(f) = file {
        let (words, hover) = kept_in(&f);
        let r = ui.label(egui::RichText::new(words).color(DIM).small());
        if let Some(h) = hover {
            r.on_hover_text(h);
        }
    }
    ui.add_space(6.0);
    if place.is_none() {
        ui.label(egui::RichText::new("No course yet: no times.").color(DIM));
        return (pick, toggle);
    }
    let lines = fame(e, runs, by_driver);
    if lines.is_empty() {
        ui.label(egui::RichText::new("No runs yet.").color(DIM));
        return (pick, toggle);
    }
    let line = line.min(lines.len() - 1);
    let lot = place != Some(Place::Coast);
    egui::Grid::new(("fame", by_driver))
        .striped(true)
        .num_columns(6)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            let last = if lot { "PENALTIES" } else { "SET-UP" };
            for h in ["TIME", "CAR", "DRIVER", "DATE", last] {
                ui.label(egui::RichText::new(h).color(YELLOW).small());
            }
            ui.end_row();
            for (i, l) in lines.iter().enumerate() {
                let mut t = egui::RichText::new(clock_text(l.rec.time)).monospace();
                if i == line && focused {
                    t = t.color(YELLOW);
                }
                if ui.selectable_label(i == line, t).clicked() {
                    pick = Some(i);
                }
                let mut c = l.rec.class.car_label.clone();
                if l.rec.class.car == car {
                    c += "  <";
                }
                ui.label(c);
                ui.label(l.rec.driver.as_str());
                ui.label(egui::RichText::new(l.rec.date.as_str()).color(DIM));
                let what = if lot {
                    if l.penalties.is_empty() {
                        "none".to_string()
                    } else {
                        l.penalties.clone()
                    }
                } else {
                    l.setup.clone()
                };
                ui.label(egui::RichText::new(what).color(DIM).small());
                ui.end_row();
            }
        });
    ui.add_space(10.0);
    let l = &lines[line];
    let head = format!(
        "{}, {}, {}",
        l.rec.class.car_label,
        l.rec.driver,
        clock_text(l.rec.time)
    );
    if l.rec.splits.is_empty() {
        ui.label(egui::RichText::new(format!("RUN: {head}")).color(YELLOW));
        ui.label(egui::RichText::new("No splits kept for this run.").color(DIM));
    } else {
        ui.label(egui::RichText::new(format!("SPLITS: {head}")).color(YELLOW));
        let overall = &lines[0].rec;
        // (By driver: the best of this line's car, from the by-car table.)
        let car_best = by_driver
            .then(|| {
                fame(e, runs, false)
                    .into_iter()
                    .find(|b| b.rec.class.car == l.rec.class.car)
                    .map(|b| b.rec)
            })
            .flatten();
        egui::Grid::new("splits")
            .striped(true)
            .num_columns(5)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                for h in ["KM", "SPLIT", "TIME", "VS BEST"] {
                    ui.label(egui::RichText::new(h).color(YELLOW).small());
                }
                if car_best.is_some() {
                    ui.label(egui::RichText::new("VS CAR'S BEST").color(YELLOW).small());
                }
                ui.end_row();
                let gap = |r: &Record, s: &road_records::Split| {
                    if std::ptr::eq(r, &l.rec)
                        || (r.time == l.rec.time
                            && r.driver == l.rec.driver
                            && r.class == l.rec.class)
                    {
                        "best".to_string()
                    } else {
                        road_records::split_gap(r, &l.rec.start, s)
                            .map_or(NONE.to_string(), road_records::gap_text)
                    }
                };
                for s in &l.rec.splits {
                    ui.label(egui::RichText::new(format!("{:.2}", s.m / 1000.0)).monospace());
                    ui.label(s.name.as_str());
                    ui.label(egui::RichText::new(clock_text(s.t)).monospace());
                    ui.label(egui::RichText::new(gap(overall, s)).monospace());
                    if let Some(b) = &car_best {
                        ui.label(egui::RichText::new(gap(b, s)).monospace());
                    }
                    ui.end_row();
                }
            });
        ui.label(
            egui::RichText::new(format!(
                "{}, game {}, course version {}",
                setup_words(&l.rec.class),
                l.rec.game,
                l.rec.version
            ))
            .color(DIM)
            .small(),
        );
    }
    if place == Some(Place::Coast) {
        let older = runs.records.older(coast_version(runs).as_deref());
        if !older.is_empty() {
            ui.add_space(8.0);
            egui::CollapsingHeader::new(
                egui::RichText::new("Older course versions (kept, not compared)").color(DIM),
            )
            .id_salt("older_versions")
            .show(ui, |ui| {
                for (i, (note, rows)) in older.iter().enumerate() {
                    ui.label(egui::RichText::new(note).small());
                    for (k, r) in rows {
                        row_of(ui, k, r, ("old", i));
                    }
                }
            });
        }
    }
    (pick, toggle)
}

/// The driver's name: kept when the field is left (Enter or a click elsewhere).
pub fn driver(ui: &mut egui::Ui, runs: &mut Runs, toasts: &mut Vec<String>) {
    let id = egui::Id::new("records_driver_edit");
    let mut text: String = ui
        .data_mut(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| runs.driver.clone());
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Driver").color(YELLOW));
        let r = ui
            .add(
                egui::TextEdit::singleline(&mut text)
                    .desired_width(170.0)
                    .char_limit(road_records::NAME_MAX),
            )
            .on_hover_text("Times are kept under this name, by car and set-up");
        if r.lost_focus() {
            let name = road_records::clean_name(&text);
            if name != runs.driver {
                match runs.set_driver(&name) {
                    Ok(()) => toasts.push(format!("driver: {name}")),
                    Err(e) => toasts.push(e),
                }
            }
            text = runs.driver.clone();
        }
    });
    ui.data_mut(|d| d.insert_temp(id, text));
}

/// The Ghost row of the pane's header: the three choices (`ghost::Choice`), the chosen
/// one selected, and its words yellow when the keys or the controller are on the row
/// (`focused`), as a challenge's name is. `Some(c)`: `c` was clicked.
pub fn ghost_row(
    ui: &mut egui::Ui,
    chosen: crate::ghost::Choice,
    focused: bool,
) -> Option<crate::ghost::Choice> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Ghost").color(YELLOW))
            .on_hover_text(
                "On a timed run, the run chosen here drives along: see-through, never touched.",
            );
        for c in crate::ghost::Choice::ALL {
            let mut words = egui::RichText::new(c.label());
            if chosen == c && focused {
                words = words.color(YELLOW);
            }
            if ui.selectable_label(chosen == c, words).clicked() {
                picked = Some(c);
            }
        }
    });
    picked
}

/// Where the times are kept: the file's name, its whole path in the hover (and in the
/// manual's "Records").
fn kept_in(file: &std::path::Path) -> (String, Option<String>) {
    if cfg!(target_arch = "wasm32") {
        ("Kept in this browser's storage".to_string(), None)
    } else {
        let name = file.file_name().map_or_else(
            || file.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        (format!("Kept in {name}"), Some(file.display().to_string()))
    }
}

fn row_of(ui: &mut egui::Ui, key: &str, r: &Record, salt: (&str, usize)) {
    let head = format!("{}  {}", clock_text(r.time), key);
    egui::CollapsingHeader::new(egui::RichText::new(head).monospace())
        .id_salt((salt, key, r.driver.as_str(), r.class.fit.as_str()))
        .show(ui, |ui| {
            let mut who = format!("{}, {}", r.driver, r.class.car_label);
            let mut notes = r.class.notes();
            if r.resets > 0 {
                let n = crate::courses::Counts {
                    road_resets: r.resets,
                    ..Default::default()
                };
                let pen = format!("{} +{:.0} s", crate::results::counts_text(n), n.seconds());
                notes = [notes, pen]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
            }
            if !notes.is_empty() {
                who += &format!(" ({notes})");
            }
            ui.label(egui::RichText::new(who).small());
            for s in &r.splits {
                ui.label(
                    egui::RichText::new(format!(
                        "{:5.2} km  {}  {}",
                        s.m / 1000.0,
                        clock_text(s.t),
                        s.name
                    ))
                    .monospace()
                    .small(),
                );
            }
            ui.label(
                egui::RichText::new(format!(
                    "{}, game {}, course version {}, scene {}",
                    r.date, r.game, r.version, r.scene
                ))
                .color(DIM)
                .small(),
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn the_list() -> Vec<Entry> {
        crate::challenge_list::read(
            "list.json",
            include_str!("../../../assets/challenges/list.json"),
        )
        .unwrap()
    }

    /// One rule for every row: each entry of the list gives the same five columns, from
    /// its own fields; an entry with a box and no course says so in its type and has no
    /// best, and a new entry needs nothing in code.
    #[test]
    fn every_row_follows_one_rule() {
        let runs = Runs::for_tests();
        let mut list = the_list();
        let mut extra = list.iter().find(|e| e.id == "coast").unwrap().clone();
        extra.id = "a-new-hill".into();
        extra.name = "A NEW HILL".into();
        extra.length_m = None;
        list.push(extra);
        for e in &list {
            let r = row(e, &runs, "scheggia");
            assert_eq!(r.name, e.name);
            assert!(!r.kind.is_empty() && !r.place.is_empty(), "{r:?}");
            assert_eq!(r.best, NONE, "no runs: a dash ({r:?})");
            assert_eq!(r.length == NONE, e.length_m.is_none(), "{r:?}");
        }
        let at = |id: &str| row(list.iter().find(|e| e.id == id).unwrap(), &runs, "scheggia");
        assert_eq!(at("coast").kind, "race");
        assert_eq!(at("coast").place, "SS113 coast road");
        assert_eq!(at("yard").place, "parking lot");
        assert_eq!(at("a-new-hill").kind, "box only");
        assert_eq!(at("a-new-hill").length, NONE);
    }

    /// The best is the car's: a yard time of the roadster shows on its row for the
    /// roadster and a dash for another car.
    #[test]
    fn the_best_is_the_car_driven() {
        let mut runs = Runs::for_tests();
        runs.bests.rows.insert(
            ("yard".into(), "scheggia".into()),
            crate::courses::Best {
                total: Some(62.7),
                ..Default::default()
            },
        );
        let list = the_list();
        let yard = list.iter().find(|e| e.id == "yard").unwrap();
        assert_eq!(row(yard, &runs, "scheggia").best, clock_text(62.7));
        assert_eq!(row(yard, &runs, "piera").best, NONE);
    }

    /// The hall of fame: the best run per car (or per driver) on the course as it is,
    /// fastest first; older course versions are not in it.
    #[test]
    fn the_hall_of_fame_is_the_best_per_car_or_driver() {
        let mut runs = Runs::for_tests();
        let run = |version: &str, driver: &str, car: &str, time: f64| Record {
            course: "tusa-cefalu".into(),
            start: "Lampare".into(),
            version: version.into(),
            scene: "tusa-cefalu".into(),
            driver: driver.into(),
            class: road_records::Class {
                car: car.into(),
                car_label: car.into(),
                ..Default::default()
            },
            time,
            resets: 0,
            splits: Vec::new(),
            date: "2026-12-23".into(),
            game: "0.0.0".into(),
        };
        runs.records.runs = vec![
            run("v", "Ann", "piera", 1300.0),
            run("v", "Bo", "piera", 1280.0),
            run("v", "Ann", "scheggia", 1200.0),
            run("old", "Cy", "scheggia", 1100.0),
        ];
        runs.records.courses.push(road_records::CourseNote {
            version: "v".into(),
            scene: "tusa-cefalu".into(),
            start: "Lampare".into(),
            finish: "Cefalù".into(),
            length_m: 22_620.0,
            splits: Vec::new(),
            first_seen: "2026-12-23".into(),
        });
        let list = the_list();
        let coast = list.iter().find(|e| e.id == "coast").unwrap();
        let keys = |runs: &Runs, by_driver: bool| -> Vec<(String, String, f64)> {
            fame(coast, runs, by_driver)
                .into_iter()
                .map(|l| (l.rec.class.car, l.rec.driver, l.rec.time))
                .collect()
        };
        let s = |c: &str, d: &str, t: f64| (c.to_string(), d.to_string(), t);
        assert_eq!(
            keys(&runs, false),
            vec![s("scheggia", "Ann", 1200.0), s("piera", "Bo", 1280.0)]
        );
        assert_eq!(
            keys(&runs, true),
            vec![s("scheggia", "Ann", 1200.0), s("piera", "Bo", 1280.0)]
        );
        runs.records.runs.push(run("v", "Bo", "scheggia", 1250.0));
        assert_eq!(
            keys(&runs, true)[1],
            s("scheggia", "Bo", 1250.0),
            "Bo's best is la Scheggia now"
        );
    }

    /// The row chosen by default: the box nearest the car on its ground; the first row
    /// where the car is near none of them.
    #[test]
    fn the_default_row_is_the_box_you_are_at() {
        let mut sim = Sim::new();
        let list = the_list();
        let i = |id: &str| list.iter().position(|e| e.id == id).unwrap();
        let m = list[i("yard")].marks(None).unwrap();
        sim.teleport(0, m.box_at, m.box_yaw);
        assert_eq!(default_row(&list, &sim), i("yard"));
        let c = list[i("circuit")].marks(None).unwrap();
        sim.teleport(0, c.box_at, c.box_yaw);
        assert_eq!(default_row(&list, &sim), i("circuit"));
        // The world scene: no entry's box on its ground.
        let none: Vec<Entry> = list.iter().filter(|e| e.on_earth()).cloned().collect();
        assert_eq!(default_row(&none, &sim), 0);
    }
}
