//! The coast road's records (`road_course`): the best run of each driver with each car
//! set-up on each version of the course, with its split times and its version notes, kept
//! in `road_records.json` next to `best_times.json` (`paths`; under `M7_HOME` when set;
//! in the web build one entry of the browser's storage, `store`). Plain data, no Bevy.
//!
//! What a record is kept by (its class, `Class`): the car, what is fitted to it that
//! changes its pace (engine, tyre set, who changes gear on a gearbox without synchromesh:
//! the car's options apart from paint and roof), whether the input aid was on at any
//! time of the run, and the road's state when it is not the baked one (roughness other
//! than 1, wet ground). Runs of different classes are listed side by side and never
//! compared.
//!
//! Like for like only: a total is compared with totals of the same course version
//! (`road_course::Resolved::version`); a split with splits of the same name and start
//! whose distance from the start differs by no more than `SPLIT_TOL`. Records of an older
//! course version are kept and listed under that version's notes.
//!
//! The driver's name is the game's one driver's name (`driver.json` next to
//! `graphics.json`, shared with the timed runs' "Who's driving?", `name_prompt`;
//! `--driver` for one run), "Player" until one is given; it is never read from the
//! system's account.

use crate::road_course::Resolved;
use serde_json::{json, Value};

/// A split is comparable with another of the same name while their distances from the
/// start differ by no more than this [m] (a choice: a rebake moves a point by a metre or
/// two; a moved point is a different stretch).
pub const SPLIT_TOL: f64 = 5.0;
/// The name until the player gives one.
pub const DEFAULT_DRIVER: &str = "Player";
/// Longest driver name kept [characters].
pub const NAME_MAX: usize = 24;

/// One split of a run: its name, distance from the start [m] and time [s].
#[derive(Clone, Debug, PartialEq)]
pub struct Split {
    pub name: String,
    pub m: f64,
    pub t: f64,
}

/// What a record is kept by, apart from the driver and the course.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Class {
    /// The car's key and its name.
    pub car: String,
    pub car_label: String,
    /// What is fitted: "engine 1.0 l, tyres road" (the car's options in its drawer's
    /// words, paint and roof left out).
    pub fit: String,
    /// The input aid was on at some time of the run.
    pub aids: bool,
    /// The road when not as baked: "roughness 0.50", "wet" (empty: as baked).
    pub road: String,
}

impl Class {
    /// The car's set-up, the aid and the road, in words.
    pub fn notes(&self) -> String {
        let mut v = vec![self.fit.clone()];
        if self.aids {
            v.push("input aid".into());
        }
        if !self.road.is_empty() {
            v.push(self.road.clone());
        }
        v.retain(|s| !s.is_empty());
        v.join(", ")
    }
}

/// A run kept.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// The course's scene and start (splits compare only from the same start).
    pub course: String,
    pub start: String,
    /// The course version and the scene's identity it was set on.
    pub version: String,
    pub scene: String,
    pub driver: String,
    pub class: Class,
    /// Start to finish [s].
    pub time: f64,
    pub splits: Vec<Split>,
    /// The day (YYYY-MM-DD: local time natively, UTC in the browser; "unknown" where
    /// there is no clock) and the game's version.
    pub date: String,
    pub game: String,
}

/// A course version's notes: what it was.
#[derive(Clone, Debug, PartialEq)]
pub struct CourseNote {
    pub version: String,
    pub scene: String,
    pub start: String,
    pub finish: String,
    pub length_m: f64,
    /// Splits: name, distance from the start [m].
    pub splits: Vec<(String, f64)>,
    /// When it was first seen.
    pub first_seen: String,
}

impl CourseNote {
    pub fn of(r: &Resolved, date: &str) -> CourseNote {
        CourseNote {
            version: r.version.clone(),
            scene: r.scene.clone(),
            start: r.start.name.clone(),
            finish: r.finish.name.clone(),
            length_m: r.length(),
            splits: r.splits.iter().map(|p| (p.name.clone(), p.m)).collect(),
            first_seen: date.to_string(),
        }
    }

    /// "Lampare to Cefalù, 22.62 km, 10 splits; scene tusa-cefalu 1a2b3c4d; first seen
    /// 2026-12-17".
    pub fn summary(&self) -> String {
        format!(
            "{} to {}, {:.2} km, {} splits; scene {}; first seen {}",
            self.start,
            self.finish,
            self.length_m / 1000.0,
            self.splits.len(),
            self.scene,
            self.first_seen
        )
    }
}

/// The records file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Records {
    pub courses: Vec<CourseNote>,
    pub runs: Vec<Record>,
}

/// What a finished run did to the records.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noted {
    /// The best of its driver and class on this version (kept).
    pub kept: bool,
    /// Before this run: the best of its class on this version [s] (any driver).
    pub class_best: Option<f64>,
}

impl Records {
    pub fn file() -> std::path::PathBuf {
        crate::paths::dirs().data.join("road_records.json")
    }

    /// Notes a course version the first time it is seen; whether it was new.
    pub fn note_course(&mut self, r: &Resolved, date: &str) -> bool {
        if self.courses.iter().any(|c| c.version == r.version) {
            return false;
        }
        self.courses.push(CourseNote::of(r, date));
        true
    }

    pub fn course(&self, version: &str) -> Option<&CourseNote> {
        self.courses.iter().find(|c| c.version == version)
    }

    /// Best time of a class on a version (any driver).
    pub fn best(&self, class: &Class, version: &str) -> Option<&Record> {
        self.runs
            .iter()
            .filter(|r| r.version == version && r.class == *class)
            .min_by(|a, b| a.time.total_cmp(&b.time))
    }

    /// The run a new one's splits are measured against: the class's best on this course
    /// version, else its best on any version from the same start (whose splits may still
    /// compare, `split_gap`).
    pub fn reference(&self, class: &Class, version: &str, start: &str) -> Option<&Record> {
        self.best(class, version).or_else(|| {
            self.runs
                .iter()
                .filter(|r| r.class == *class && r.start == start)
                .min_by(|a, b| a.time.total_cmp(&b.time))
        })
    }

    /// A finished run: kept when it is the best of its driver and class on its version
    /// (the slower one it beats goes).
    pub fn note_run(&mut self, run: Record) -> Noted {
        let class_best = self.best(&run.class, &run.version).map(|r| r.time);
        let same =
            |r: &Record| r.version == run.version && r.class == run.class && r.driver == run.driver;
        let kept = match self.runs.iter().position(same) {
            Some(i) if self.runs[i].time <= run.time => false,
            Some(i) => {
                self.runs[i] = run;
                true
            }
            None => {
                self.runs.push(run);
                true
            }
        };
        Noted { kept, class_best }
    }

    pub fn to_json(&self) -> String {
        let courses: Vec<Value> = self
            .courses
            .iter()
            .map(|c| {
                json!({
                    "version": c.version,
                    "scene": c.scene,
                    "start": c.start,
                    "finish": c.finish,
                    "length_m": (c.length_m * 10.0).round() / 10.0,
                    "splits": c.splits.iter().map(|(n, m)| json!({"name": n, "m": (m * 10.0).round() / 10.0})).collect::<Vec<_>>(),
                    "first_seen": c.first_seen,
                })
            })
            .collect();
        let runs: Vec<Value> = self
            .runs
            .iter()
            .map(|r| {
                json!({
                    "course": r.course,
                    "start": r.start,
                    "version": r.version,
                    "scene": r.scene,
                    "driver": r.driver,
                    "car": r.class.car,
                    "car_name": r.class.car_label,
                    "fitted": r.class.fit,
                    "input_aid": r.class.aids,
                    "road": r.class.road,
                    "time_s": (r.time * 1000.0).round() / 1000.0,
                    "time": crate::courses::clock_text(r.time),
                    "splits": r.splits.iter().map(|s| json!({
                        "name": s.name,
                        "m": (s.m * 10.0).round() / 10.0,
                        "time_s": (s.t * 1000.0).round() / 1000.0,
                    })).collect::<Vec<_>>(),
                    "date": r.date,
                    "game": r.game,
                })
            })
            .collect();
        serde_json::to_string_pretty(&json!({
            "about": "7m: timed runs on the real roads. One row per course version, driver and car set-up: that driver's best run. Times in seconds of game time from the start line; distances in metres from it.",
            "format": 1,
            "courses": courses,
            "runs": runs,
        }))
        .unwrap()
            + "\n"
    }

    /// Reads the file's text; what cannot be read is left out (an unreadable file: no
    /// records, never an error).
    pub fn from_json(text: &str) -> Records {
        let mut out = Records::default();
        let Ok(v) = serde_json::from_str::<Value>(text) else {
            return out;
        };
        let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
        let f = |v: &Value, k: &str| v[k].as_f64();
        for c in v["courses"].as_array().into_iter().flatten() {
            let (Some(length_m), version) = (f(c, "length_m"), s(c, "version")) else {
                continue;
            };
            if version.is_empty() {
                continue;
            }
            out.courses.push(CourseNote {
                version,
                scene: s(c, "scene"),
                start: s(c, "start"),
                finish: s(c, "finish"),
                length_m,
                splits: c["splits"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| Some((s(x, "name"), f(x, "m")?)))
                    .collect(),
                first_seen: s(c, "first_seen"),
            });
        }
        for r in v["runs"].as_array().into_iter().flatten() {
            let Some(time) = f(r, "time_s").filter(|t| t.is_finite() && *t > 0.0) else {
                continue;
            };
            out.runs.push(Record {
                course: s(r, "course"),
                start: s(r, "start"),
                version: s(r, "version"),
                scene: s(r, "scene"),
                driver: s(r, "driver"),
                class: Class {
                    car: s(r, "car"),
                    car_label: s(r, "car_name"),
                    fit: s(r, "fitted"),
                    aids: r["input_aid"].as_bool().unwrap_or(false),
                    road: s(r, "road"),
                },
                time,
                splits: r["splits"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| {
                        Some(Split {
                            name: s(x, "name"),
                            m: f(x, "m")?,
                            t: f(x, "time_s")?,
                        })
                    })
                    .collect(),
                date: s(r, "date"),
                game: s(r, "game"),
            });
        }
        out
    }

    /// The records in `path`; none when there is no file. A file that is not a JSON
    /// object (damaged, or edited by hand and broken) counts as none too, but is first
    /// kept beside it as `road_records.damaged-N.json` (the first N not taken), so the
    /// next record written does not lose the old ones.
    pub fn load(path: &std::path::Path) -> Records {
        let Ok(text) = crate::store::read_to_string(path) else {
            return Records::default();
        };
        let whole = serde_json::from_str::<Value>(&text).is_ok_and(|v| v.is_object());
        if !whole && !text.trim().is_empty() {
            match Records::keep_damaged(path, &text) {
                Ok(kept) => bevy::log::warn!(
                    "{} cannot be read: kept as {}, records start empty",
                    path.display(),
                    kept.display()
                ),
                Err(e) => bevy::log::warn!("{} cannot be read, nor kept: {e}", path.display()),
            }
        }
        Records::from_json(&text)
    }

    /// Writes `text` beside `path` under the first free damaged-N name.
    fn keep_damaged(path: &std::path::Path, text: &str) -> std::io::Result<std::path::PathBuf> {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("records");
        let kept = (1..)
            .map(|n| path.with_file_name(format!("{stem}.damaged-{n}.json")))
            .find(|p| !crate::store::exists(p))
            .expect("a free name");
        crate::store::write(&kept, text)?;
        Ok(kept)
    }

    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(d) = path.parent() {
            let _ = crate::store::create_dir_all(d);
        }
        crate::store::write(path, &self.to_json())
            .map_err(|e| format!("cannot save {}: {e}", path.display()))
    }

    /// The board for a course version: the best run per car and per driver on it, then
    /// the older versions' bests per car (each under its version's notes).
    pub fn board(&self, version: Option<&str>) -> Board {
        let best_by = |runs: &mut dyn Iterator<Item = &Record>, key: &dyn Fn(&Record) -> String| {
            let mut m: std::collections::BTreeMap<String, &Record> = Default::default();
            for r in runs {
                let k = key(r);
                if m.get(&k).is_none_or(|b| r.time < b.time) {
                    m.insert(k, r);
                }
            }
            let mut v: Vec<(String, Record)> = m.into_iter().map(|(k, r)| (k, r.clone())).collect();
            v.sort_by(|a, b| a.1.time.total_cmp(&b.1.time));
            v
        };
        let car = |r: &Record| r.class.car_label.clone();
        let driver = |r: &Record| r.driver.clone();
        let here = |r: &&Record| Some(r.version.as_str()) == version;
        let by_car = best_by(&mut self.runs.iter().filter(here), &car);
        let by_driver = best_by(&mut self.runs.iter().filter(here), &driver);
        let mut older = Vec::new();
        let mut versions: Vec<&str> = Vec::new();
        for r in &self.runs {
            if Some(r.version.as_str()) != version && !versions.contains(&r.version.as_str()) {
                versions.push(&r.version);
            }
        }
        for v in versions {
            let note = match self.course(v) {
                Some(c) => format!("course version {v}: {}", c.summary()),
                None => format!("course version {v}"),
            };
            let rows = best_by(&mut self.runs.iter().filter(|r| r.version == v), &car);
            older.push((note, rows));
        }
        Board {
            by_car,
            by_driver,
            older,
        }
    }
}

/// The records as the board shows them: (car or driver, their best run).
#[derive(Clone, Debug, Default)]
pub struct Board {
    pub by_car: Vec<(String, Record)>,
    pub by_driver: Vec<(String, Record)>,
    /// Older course versions: their note and the best per car.
    pub older: Vec<(String, Vec<(String, Record)>)>,
}

/// The split of `reference` comparable with this one (same start, same name, distance
/// from the start within `SPLIT_TOL`): this time minus that one [s].
pub fn split_gap(reference: &Record, start: &str, s: &Split) -> Option<f64> {
    if reference.start != start {
        return None;
    }
    reference
        .splits
        .iter()
        .find(|r| r.name == s.name && (r.m - s.m).abs() <= SPLIT_TOL)
        .map(|r| s.t - r.t)
}

/// "-3.4 s", "+1.2 s".
pub fn gap_text(d: f64) -> String {
    if d < 0.0 {
        format!("-{:.1} s", -d)
    } else {
        format!("+{d:.1} s")
    }
}

/// A name as kept: trimmed, at most `NAME_MAX` characters, the default when empty.
pub fn clean_name(n: &str) -> String {
    let n: String = n
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(NAME_MAX)
        .collect();
    let n = n.trim().to_string();
    if n.is_empty() {
        DEFAULT_DRIVER.to_string()
    } else {
        n
    }
}

fn driver_file() -> std::path::PathBuf {
    crate::paths::dirs().config.join("driver.json")
}

/// The saved driver's name (the default when none; `name_prompt::load_last` reads the
/// same file).
pub fn load_driver() -> String {
    crate::store::read_to_string(&driver_file())
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| {
            let n = v
                .get("driver")
                .filter(|n| !n.is_null())
                .or_else(|| v.get("name"));
            n.and_then(|n| n.as_str()).map(clean_name)
        })
        .unwrap_or_else(|| DEFAULT_DRIVER.to_string())
}

pub fn save_driver(name: &str) -> Result<(), String> {
    let path = driver_file();
    if let Some(d) = path.parent() {
        let _ = crate::store::create_dir_all(d);
    }
    crate::store::write(
        &path,
        &(json!({ "driver": clean_name(name) }).to_string() + "\n"),
    )
    .map_err(|e| format!("cannot save {}: {e}", path.display()))
}

/// Today, local (YYYY-MM-DD).
#[cfg(not(target_arch = "wasm32"))]
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    crate::snapshot::local_time(secs).1[..10].to_string()
}

/// Today, from the browser's clock (UTC).
#[cfg(target_arch = "wasm32")]
pub fn today() -> String {
    let iso: String = js_sys::Date::new_0().to_iso_string().into();
    iso.get(..10).unwrap_or("unknown").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(car: &str) -> Class {
        Class {
            car: car.into(),
            car_label: car.replace('-', " "),
            fit: "engine 1.0 l, tyres road".into(),
            aids: false,
            road: String::new(),
        }
    }

    fn run(
        version: &str,
        driver: &str,
        car: &str,
        time: f64,
        splits: &[(&str, f64, f64)],
    ) -> Record {
        Record {
            course: "tusa-cefalu".into(),
            start: "Lampare".into(),
            version: version.into(),
            scene: "tusa-cefalu 00000000".into(),
            driver: driver.into(),
            class: class(car),
            time,
            splits: splits
                .iter()
                .map(|&(n, m, t)| Split {
                    name: n.into(),
                    m,
                    t,
                })
                .collect(),
            date: "2026-12-17".into(),
            game: "0.0.0".into(),
        }
    }

    fn note(version: &str, finish_m: f64) -> CourseNote {
        CourseNote {
            version: version.into(),
            scene: "tusa-cefalu 00000000".into(),
            start: "Lampare".into(),
            finish: "Cefalù".into(),
            length_m: finish_m,
            splits: vec![("Milianni".into(), 4750.0)],
            first_seen: "2026-12-01".into(),
        }
    }

    #[test]
    fn records_round_trip_through_the_file() {
        let dir = std::env::temp_dir().join(format!("m7-road-records-{}", std::process::id()));
        let path = dir.join("road_records.json");
        let mut r = Records::default();
        r.courses.push(note("aaaa0001", 22620.0));
        let mut a = run(
            "aaaa0001",
            "Ann",
            "city-car",
            1300.25,
            &[("Milianni", 4750.0, 290.5)],
        );
        a.class.aids = true;
        a.class.road = "roughness 0.50".into();
        r.note_run(a);
        r.note_run(run("aaaa0001", "Bo", "roadster", 1200.0, &[]));
        r.save(&path).unwrap();
        let back = Records::load(&path);
        assert_eq!(back, r);
        // A person can read it: names, times as clock text, the course's notes.
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"driver\": \"Ann\""), "{text}");
        assert!(text.contains("\"time\": \"21:40.2\""), "{text}");
        assert!(text.contains("\"finish\": \"Cefalù\""), "{text}");
        // Unreadable: no records, not an error.
        assert_eq!(Records::from_json("{nope"), Records::default());
        // A damaged file: no records, and it is kept under the first free name before
        // anything can overwrite it.
        let good = std::fs::read_to_string(&path).unwrap();
        let broken = &good[..good.len() / 2];
        std::fs::write(&path, broken).unwrap();
        assert_eq!(Records::load(&path), Records::default());
        let kept = dir.join("road_records.damaged-1.json");
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), broken);
        std::fs::write(&path, "[1, 2").unwrap();
        assert_eq!(Records::load(&path), Records::default());
        assert_eq!(
            std::fs::read_to_string(dir.join("road_records.damaged-2.json")).unwrap(),
            "[1, 2"
        );
        assert_eq!(
            std::fs::read_to_string(&kept).unwrap(),
            broken,
            "the first kept"
        );
        // A good file is not copied.
        r.save(&path).unwrap();
        assert_eq!(Records::load(&path), r);
        assert!(!dir.join("road_records.damaged-3.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_run_is_kept_when_it_beats_its_driver_and_class() {
        let mut r = Records::default();
        let n = r.note_run(run("v1", "Ann", "city-car", 1300.0, &[]));
        assert_eq!(
            n,
            Noted {
                kept: true,
                class_best: None
            }
        );
        // Slower: not kept.
        let n = r.note_run(run("v1", "Ann", "city-car", 1310.0, &[]));
        assert_eq!(
            n,
            Noted {
                kept: false,
                class_best: Some(1300.0)
            }
        );
        // Another driver, same car: kept beside.
        assert!(r.note_run(run("v1", "Bo", "city-car", 1320.0, &[])).kept);
        // Faster: replaces Ann's.
        assert!(r.note_run(run("v1", "Ann", "city-car", 1290.0, &[])).kept);
        assert_eq!(r.runs.len(), 2);
        // Another set-up of the same car: a class of its own.
        let mut other = run("v1", "Ann", "city-car", 1250.0, &[]);
        other.class.fit = "engine 1.2 l, tyres road".into();
        let n = r.note_run(other);
        assert_eq!(
            n,
            Noted {
                kept: true,
                class_best: None
            }
        );
        assert_eq!(r.best(&class("city-car"), "v1").unwrap().time, 1290.0);
    }

    /// The finish moved (a new course version): the old records stay, under their
    /// version's note; totals are compared within a version only; a split compares
    /// while its distance from the start is the same within `SPLIT_TOL`.
    #[test]
    fn a_new_course_version_keeps_old_records_and_compares_like_for_like() {
        let mut r = Records::default();
        r.courses.push(note("old", 22620.0));
        r.note_run(run(
            "old",
            "Ann",
            "city-car",
            1300.0,
            &[
                ("Milianni", 4750.0, 290.0),
                ("Fiume Carbone", 19060.0, 1100.0),
            ],
        ));
        // The new version: the finish 300 m farther, Fiume Carbone's point moved 12 m.
        r.courses.push(note("new", 22920.0));
        let c = class("city-car");
        assert!(r.best(&c, "new").is_none(), "no total from another version");
        let reference = r
            .reference(&c, "new", "Lampare")
            .expect("the old best for splits");
        let at = |name: &str, m: f64, t: f64| {
            split_gap(
                reference,
                "Lampare",
                &Split {
                    name: name.into(),
                    m,
                    t,
                },
            )
        };
        assert_eq!(
            at("Milianni", 4751.0, 288.0),
            Some(-2.0),
            "the same stretch"
        );
        assert_eq!(at("Fiume Carbone", 19072.0, 1090.0), None, "a moved split");
        assert_eq!(
            at("Ponte Pollina", 7280.0, 500.0),
            None,
            "a split it never had"
        );
        assert_eq!(
            split_gap(
                reference,
                "Castel di Tusa",
                &Split {
                    name: "Milianni".into(),
                    m: 4750.0,
                    t: 1.0
                }
            ),
            None,
            "another start"
        );
        // A run on the new version: kept beside the old one, the board lists both.
        let n = r.note_run(run(
            "new",
            "Ann",
            "city-car",
            1320.0,
            &[("Milianni", 4751.0, 288.0)],
        ));
        assert_eq!(
            n,
            Noted {
                kept: true,
                class_best: None
            }
        );
        assert_eq!(r.runs.len(), 2);
        let b = r.board(Some("new"));
        assert_eq!(b.by_car.len(), 1);
        assert_eq!(b.by_car[0].1.time, 1320.0);
        assert_eq!(b.by_driver[0].0, "Ann");
        assert_eq!(b.older.len(), 1);
        assert!(
            b.older[0].0.contains("course version old"),
            "{}",
            b.older[0].0
        );
        assert!(b.older[0].0.contains("22.62 km"), "{}", b.older[0].0);
        assert_eq!(b.older[0].1[0].1.time, 1300.0);
        // Now the new version's best is the reference.
        assert_eq!(r.reference(&c, "new", "Lampare").unwrap().version, "new");
    }

    #[test]
    fn the_board_has_the_best_per_car_and_per_driver() {
        let mut r = Records::default();
        r.note_run(run("v", "Ann", "city-car", 1300.0, &[]));
        r.note_run(run("v", "Bo", "city-car", 1280.0, &[]));
        r.note_run(run("v", "Ann", "roadster", 1200.0, &[]));
        let b = r.board(Some("v"));
        let cars: Vec<(&str, f64)> = b.by_car.iter().map(|(k, r)| (k.as_str(), r.time)).collect();
        assert_eq!(cars, vec![("roadster", 1200.0), ("city car", 1280.0)]);
        let drivers: Vec<(&str, f64)> = b
            .by_driver
            .iter()
            .map(|(k, r)| (k.as_str(), r.time))
            .collect();
        assert_eq!(drivers, vec![("Ann", 1200.0), ("Bo", 1280.0)]);
        assert!(b.older.is_empty());
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("  "), DEFAULT_DRIVER);
        assert_eq!(clean_name(" Mia \n"), "Mia");
        assert_eq!(clean_name(&"x".repeat(40)).len(), NAME_MAX);
        assert_eq!(gap_text(-3.44), "-3.4 s");
        assert_eq!(gap_text(1.25), "+1.2 s");
    }

    #[test]
    fn the_driver_name_is_saved_in_the_test_folder() {
        // (Unit tests resolve the user folder to a private temporary one: `paths`.)
        assert!(driver_file().starts_with(std::env::temp_dir()));
        save_driver("  Tester ").unwrap();
        assert_eq!(load_driver(), "Tester");
    }
}
