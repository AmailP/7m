//! A race being made (`course_map/editor.rs` is the hands): a race as its file has it
//! (`race_file::Race`), some of it not there yet, and its route over the streets, found as it changes.
//!
//! Everything put down is a point and a heading on the earth, so a draft holds nothing of the map but
//! the numbers of the streets it goes along. What is not saved is kept in a file of the player's
//! (`Draft::text`) from one visit and one start of the game to the next.
//!
//! The route (`lay`) goes by the streets the race names while they still lead from line to line, else
//! by the shortest way over all the streets there are. A line turns to the way the route goes over it,
//! unless a hand turned it.

use crate::data_file::FileError;
use crate::race_file::{self, Cross, LatLon, Race, Spot, Step, GATE_WIDTH};
use crate::race_route::{self, Stop, Streets};
use crate::races::Loaded;
use crate::road_course::{self, Resolved};
use m7_scene::geo::Georef;
use m7_scene::s2frame::S2Frame;
use serde_json::json;
use std::sync::Arc;

type P2 = [f64; 2];

/// The start line lies this far ahead of the box's middle [m] (a choice: 3 m clear of a car's nose in it).
pub const AHEAD: f64 = 6.0;
/// The cones of a row stand this far apart [m] (a choice: no car goes between two).
pub const CONE_STEP: f64 = 1.8;
/// The id a race has while it is made; no file has it (`race_file::taken`).
pub const ID: &str = "draft";

/// Points of one ground to points on the earth, as a file has them: to a centimetre, and a tenth of a degree.
#[derive(Clone, Copy)]
pub struct Earth(pub S2Frame);

impl Earth {
    pub fn point(&self, p: P2) -> LatLon {
        Georef::World(self.0).latlon(p).map(|v| (v * 1e7).round() / 1e7)
    }

    /// The spot `p` that looks along `dir`.
    pub fn spot(&self, p: P2, dir: P2) -> Spot {
        let g = Georef::World(self.0);
        let deg = crate::challenge_file::yaw_bearing(&|x, z| g.latlon([x, z]), p[0], p[1], (-dir[1]).atan2(dir[0]));
        Spot { at: self.point(p), deg: ((deg * 10.0).round() / 10.0).rem_euclid(360.0) }
    }

    /// Where the spot `s` is on this ground, and the way it looks (a unit vector).
    pub fn local(&self, s: &Spot) -> (P2, P2) {
        let (p, yaw) = road_course::local(&self.0, s);
        (p, [yaw.cos(), -yaw.sin()])
    }

    pub fn place(&self, p: LatLon) -> P2 {
        Georef::World(self.0).latlon_to_local(p[0], p[1])
    }
}

/// A thing of a race that is put down, moved and taken away by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// The box and its line.
    Start,
    /// The split of this number, from 0.
    Split(usize),
    Finish,
    Cone(usize),
}

/// A race being made.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    /// The race. Its last step is the finish, put down or not; without streets while none are known.
    pub race: Race,
    pub start: bool,
    pub finish: bool,
    /// Which lines a hand turned: the start's, then each step's. The others turn with the route.
    turned: Vec<bool>,
    /// Its fingerprint and its streets when they were driven, or as a race's file had them: as that it can be
    /// saved.
    pub driven: Option<(String, Vec<u64>)>,
    /// The race it was opened from or saved as, and whether it is saved as that one (else as a new one).
    pub from: Option<String>,
    pub own: bool,
    /// What the file of that race was when it was opened or saved (`print`): one edited since is not lost.
    pub file: Option<String>,
}

/// A text's fingerprint.
pub fn print(text: &str) -> String {
    let mut h = road_course::Fnv::default();
    h.str(text);
    h.hex()
}

fn cross(spot: Spot) -> Cross {
    Cross { spot, width: GATE_WIDTH, either_way: false, posts: None }
}

impl Default for Draft {
    fn default() -> Draft {
        let nowhere = Spot { at: [0.0, 0.0], deg: 0.0 };
        Draft {
            race: Race {
                id: ID.into(),
                name: String::new(),
                description: String::new(),
                ground: "on the road".into(),
                length: None,
                start: "Start".into(),
                box_at: nowhere,
                clock: cross(nowhere),
                flag: None,
                board: None,
                steps: vec![Step { name: "Finish".into(), cross: cross(nowhere) }],
                ways: Vec::new(),
                ways_in: Vec::new(),
                towns: Vec::new(),
                cones: Vec::new(),
                saved_as: None,
                same_as: Vec::new(),
                version: String::new(),
            },
            start: false,
            finish: false,
            turned: vec![false; 2],
            driven: None,
            from: None,
            own: false,
            file: None,
        }
    }
}

impl Draft {
    pub fn splits(&self) -> &[Step] {
        &self.race.steps[..self.race.steps.len() - 1]
    }

    /// Nothing was put down and no name given.
    pub fn is_empty(&self) -> bool {
        self.lines().is_empty() && self.race.cones.is_empty() && self.race.name.is_empty()
    }

    /// A race there is, to be changed: `own`, saved as itself again; else a copy of it, another race with
    /// times of its own.
    pub fn of(l: &Loaded, own: bool) -> Draft {
        let mut race = l.race.clone();
        let from = Some(std::mem::replace(&mut race.id, ID.into()));
        if !own {
            race.name += " COPY";
            race.saved_as = None;
            race.same_as.clear();
        }
        let turned = vec![true; race.steps.len() + 1];
        race.version.clear();
        let mut d = Draft { race, start: true, finish: true, turned, from, own, driven: None, file: Some(print(&l.text)) };
        d.now_driven();
        d
    }

    /// Whether it is the player's race it was opened from or saved as, with nothing changed.
    pub fn is_saved(&self) -> bool {
        let plain = |r: &Race| Race { id: String::new(), version: String::new(), length: None, ..r.clone() };
        let saved = |l: &Arc<Loaded>| Some(&l.race.id) == self.from.as_ref() && plain(&l.race) == plain(&self.race);
        self.own && self.start && self.finish && crate::races::races().iter().any(saved)
    }

    /// Whether the streets of the race as it is were driven.
    pub fn is_driven(&self) -> bool {
        let as_is = |d: &(String, Vec<u64>)| d.0 == self.race.fingerprint() && d.1 == self.race.ways;
        self.start && self.finish && self.driven.as_ref().is_some_and(as_is)
    }

    /// The streets it has are the ones driven.
    pub fn now_driven(&mut self) {
        self.driven = Some((self.race.fingerprint(), self.race.ways.clone()));
    }

    /// Whether `m` is there.
    pub fn has(&self, m: Mark) -> bool {
        match m {
            Mark::Cone(i) => i < self.race.cones.len(),
            m => self.lines().contains(&m),
        }
    }

    /// The race as one of those there are, to be tried or saved as `id`: its file `length` metres long, read
    /// as any other.
    pub fn whole(&self, file: &str, id: &str, length: f64) -> Result<Loaded, String> {
        if !self.start || !self.finish {
            return Err("a race needs a start and a finish".into());
        }
        let mut race = self.race.clone();
        race.id = id.into();
        race.length = Some(length.round());
        if race.name.is_empty() {
            race.name = "NEW RACE".into();
        }
        let text = crate::challenge_file::pretty(&race_file::written(&race));
        Loaded::read_made(file, &text).map_err(|e| e.to_string())
    }

    /// Its lines that are there, in the order they are crossed.
    pub fn lines(&self) -> Vec<Mark> {
        let splits = (0..self.splits().len()).map(Mark::Split);
        self.start.then_some(Mark::Start).into_iter().chain(splits).chain(self.finish.then_some(Mark::Finish)).collect()
    }

    /// The step of a split or the finish.
    fn step(&self, m: Mark) -> Option<usize> {
        match m {
            Mark::Split(k) => Some(k),
            Mark::Finish => Some(self.race.steps.len() - 1),
            Mark::Start | Mark::Cone(_) => None,
        }
    }

    pub fn name(&self, m: Mark) -> &str {
        self.step(m).map_or(&self.race.start, |k| &self.race.steps[k].name)
    }

    /// Names `m`; why not, if a line before the finish has the name already (a split's time is kept by it).
    pub fn set_name(&mut self, m: Mark, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("a line needs a name".into());
        }
        let k = self.step(m);
        if k.is_some() && self.race.steps.iter().enumerate().any(|(i, s)| Some(i) != k && s.name == name) {
            return Err(format!("another line is \"{name}\" already"));
        }
        match k {
            Some(k) => self.race.steps[k].name = name.into(),
            None => self.race.start = name.into(),
        }
        Ok(())
    }

    /// The line of `m` as it is crossed (a cone has none).
    pub fn cross(&self, m: Mark) -> Option<&Cross> {
        match m {
            Mark::Start => Some(&self.race.clock),
            m => self.step(m).map(|k| &self.race.steps[k].cross),
        }
    }

    /// Where `m` is held when it is moved: a start by its box.
    pub fn spot(&self, m: Mark) -> Spot {
        match m {
            Mark::Start => self.race.box_at,
            Mark::Cone(i) => Spot { at: self.race.cones[i], deg: 0.0 },
            m => self.cross(m).unwrap().spot,
        }
    }

    /// Puts the start's box at `p` and its line ahead of it, along `dir`; `turned`: by a hand.
    pub fn put_start(&mut self, e: &Earth, p: P2, dir: P2, turned: bool) {
        self.race.box_at = e.spot(p, dir);
        self.race.clock.spot = e.spot([p[0] + AHEAD * dir[0], p[1] + AHEAD * dir[1]], dir);
        // (these stood by the box as it was)
        (self.race.flag, self.race.board) = (None, None);
        self.start = true;
        self.turned[0] = turned;
    }

    /// Puts a split before the split of number `k` (or as the last), under a name no other line has.
    pub fn put_split(&mut self, k: usize, spot: Spot, turned: bool) -> Mark {
        let k = k.min(self.splits().len());
        let has = |n: &String| self.race.steps.iter().any(|s| s.name == *n);
        let name = (1..).map(|n| format!("Split {n}")).find(|n| !has(n)).unwrap();
        self.race.steps.insert(k, Step { name, cross: cross(spot) });
        self.turned.insert(k + 1, turned);
        Mark::Split(k)
    }

    pub fn put_finish(&mut self, spot: Spot, turned: bool) {
        self.finish = true;
        self.set_spot(Mark::Finish, spot, turned);
    }

    /// Puts a line that is there at `spot`.
    pub fn set_spot(&mut self, m: Mark, spot: Spot, turned: bool) {
        if let Some(k) = self.step(m) {
            self.race.steps[k].cross.spot = spot;
            // (its posts were set for the road where it was)
            self.race.steps[k].cross.posts = None;
            self.turned[k + 1] = turned;
        }
    }

    /// Whether a hand turned the line `m`.
    pub fn is_turned(&self, m: Mark) -> bool {
        match m {
            Mark::Start => self.turned[0],
            m => self.step(m).is_some_and(|k| self.turned[k + 1]),
        }
    }

    /// Turns `m` round, where it stands.
    pub fn turn_round(&mut self, e: &Earth, m: Mark) {
        let (p, d) = e.local(&self.spot(m));
        let back = [-d[0], -d[1]];
        match m {
            Mark::Start => self.put_start(e, p, back, true),
            m => self.set_spot(m, e.spot(p, back), true),
        }
    }

    /// Adds cones from `a` to `b`, one at `a` alone where they are close.
    pub fn put_cones(&mut self, e: &Earth, a: P2, b: P2) {
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0].hypot(d[1]);
        let n = (l / CONE_STEP).floor() as usize;
        let at = |i: usize| {
            let f = i as f64 * CONE_STEP / l.max(1e-9);
            e.point([a[0] + f * d[0], a[1] + f * d[1]])
        };
        self.race.cones.extend((0..=n).map(at));
    }

    pub fn remove(&mut self, m: Mark) {
        match m {
            m if !self.has(m) => {}
            Mark::Start => self.start = false,
            Mark::Finish => self.finish = false,
            Mark::Split(k) => {
                self.race.steps.remove(k);
                self.turned.remove(k + 1);
            }
            Mark::Cone(i) => {
                self.race.cones.remove(i);
            }
        }
    }

    /// The race so far, for its route: the last line that is there stands for the finish, and what is
    /// said of the whole race alone is left out until its finish is there. None before two lines are.
    pub fn so_far(&self) -> Option<Making> {
        let steps = if self.finish { self.race.steps.len() } else { self.splits().len() };
        if !self.start || steps == 0 {
            return None;
        }
        let mut race = self.race.clone();
        race.steps.truncate(steps);
        if !self.finish {
            race.towns.clear();
            race.ways_in.clear();
        }
        Some(Making { race, turned: self.turned[..=steps].to_vec(), driven: self.driven.as_ref().is_some_and(|d| d.1 == self.race.ways) })
    }

    /// Takes the headings and the streets of a route found for this draft (`lay`).
    pub fn take(&mut self, race: &Race) {
        self.race.box_at = race.box_at;
        self.race.clock.spot = race.clock.spot;
        for (own, s) in self.race.steps.iter_mut().zip(&race.steps) {
            own.cross.spot = s.cross.spot;
        }
        self.race.ways.clone_from(&race.ways);
    }

    /// The draft's file.
    pub fn text(&self) -> String {
        let mut race = self.race.clone();
        if race.ways.is_empty() {
            // (a race's file names a street: this one says none is known)
            race.ways.push(0);
        }
        crate::challenge_file::pretty(&json!({
            "placed": {"start": self.start, "finish": self.finish},
            "turned": self.turned,
            "driven": self.driven.as_ref().map(|d| json!({"race": d.0, "ways": d.1})),
            "from": self.from,
            "own": self.own,
            "file": self.file,
            "race": race_file::written(&race),
        }))
    }

    /// The draft of a file written by `text`.
    pub fn read(file: &str, text: &str) -> Result<Draft, FileError> {
        let root = crate::data_file::parse(file, text)?;
        let mut race = race_file::read_draft(file, &root["race"].to_string())?;
        race.ways.retain(|w| *w != 0);
        race.version.clear();
        let is = |k: &str| root["placed"][k].as_bool().unwrap_or(false);
        let turned = root["turned"].as_array().into_iter().flatten().map(|v| v.as_bool().unwrap_or(false));
        let mut turned: Vec<bool> = turned.collect();
        turned.resize(race.steps.len() + 1, false);
        let word = |k: &str| root[k].as_str().map(str::to_string);
        let own = root["own"].as_bool().unwrap_or(false);
        let ways = |v: &serde_json::Value| v.as_array().map(|a| a.iter().filter_map(serde_json::Value::as_u64).collect());
        let driven = root["driven"]["race"].as_str().map(str::to_string).zip(ways(&root["driven"]["ways"]));
        Ok(Draft { start: is("start"), finish: is("finish"), turned, race, driven, from: word("from"), own, file: word("file") })
    }
}

/// The streets of `trace`, a car's drive through the lines of `m`: the race's numbers of them, no more than
/// its route needs; and whether the drive went another way than that route does (a street has one number on
/// both sides of a way round it). `Err`: they do not lead from line to line.
pub fn driven(f: &S2Frame, mut m: Making, streets: &Streets, trace: &[P2]) -> Result<(Vec<u64>, bool), Stuck> {
    let own = streets.of(&streets.driven(trace));
    // (found over those alone, so that a street passed by and not needed is not named)
    m.race.ways.clear();
    let (race, course) = lay(f, m, &own)?;
    let off = |p: &P2| course.locate(*p).is_some_and(|(_, d)| d > road_course::OFF_ROUTE);
    Ok((race.ways, trace.iter().any(off)))
}

fn once(ways: &[u64]) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    for w in ways {
        if !out.contains(w) {
            out.push(*w);
        }
    }
    out
}

/// What of a draft its route is found for.
#[derive(Clone, Debug)]
pub struct Making {
    pub race: Race,
    turned: Vec<bool>,
    /// Its streets are ones that were driven, whatever else changed since: they are not to give way to a shorter
    /// way while they lead from line to line.
    pub driven: bool,
}

/// Why a race has no route yet: the line it does not come to (0: the start's), and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Stuck {
    pub line: usize,
    pub what: String,
}

/// Finds the route of `m` over `streets` (every street there is round its lines), and lays the race on
/// the ground whose frame is `f`: the race with its lines turned and its streets named, and its course.
pub fn lay(f: &S2Frame, mut m: Making, streets: &Streets) -> Result<(Race, Resolved), Stuck> {
    let e = Earth(*f);
    let r = &m.race;
    let either = |k: usize, c: &Cross| c.either_way || !m.turned[k];
    let stop = |(k, c): (usize, &Cross)| {
        let (at, dir) = e.local(&c.spot);
        Stop { at, dir, either: either(k, c) }
    };
    let stops: Vec<Stop> = r.lines().enumerate().map(stop).collect();
    let named = race_route::find(&streets.of(&r.ways), &stops);
    let kept = named.is_ok();
    let found = named.or_else(|_| race_route::find(streets, &stops));
    let found = found.map_err(|n| Stuck { line: n.stop, what: n.what.replace("the streets of \"ways\"", "the streets").replace("no street of \"ways\"", "no street") })?;

    // The lines that turn with the route, and the box with its line: that one is found again from there.
    let mut start_turned = false;
    for (k, s) in stops.iter().enumerate().filter(|(k, _)| !m.turned[*k]) {
        let d = found.way_over(k);
        if d[0] * s.dir[0] + d[1] * s.dir[1] >= 0.0 {
            continue;
        }
        let back = [-s.dir[0], -s.dir[1]];
        match k {
            0 => {
                let (p, dir) = e.local(&m.race.box_at);
                let mut one = Draft::default();
                one.put_start(&e, p, dir.map(|v| -v), false);
                (m.race.box_at, m.race.clock.spot) = (one.race.box_at, one.race.clock.spot);
                start_turned = true;
            }
            k => m.race.steps[k - 1].cross.spot = e.spot(s.at, back),
        }
    }
    if start_turned {
        m.turned[0] = true;
        return lay(f, m, streets);
    }
    if !kept {
        m.race.ways = once(&found.ways);
        // (they led to the finish from streets the race no longer goes by)
        m.race.ways_in.clear();
    }

    let text = crate::challenge_file::pretty(&race_file::written(&m.race));
    let l = Loaded::of("the race being made", &text, m.race);
    let course = road_course::place(f, &l, streets, String::new());
    course.map(|c| (l.race, c)).map_err(|e| Stuck { line: line_of(&e.field), what: e.what })
}

/// The line an error's field is of.
fn line_of(field: &str) -> usize {
    let k = field.strip_prefix("steps[").and_then(|f| f.split(']').next()).and_then(|k| k.parse::<usize>().ok());
    k.map_or(0, |k| k + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::made::{cell, middle};

    fn earth() -> Earth {
        Earth(m7_open_format::frame_of(cell()))
    }

    fn p(x: f64, z: f64) -> P2 {
        let m = middle(cell());
        [m[0] + x, m[1] + z]
    }

    /// The made-up run's box, two of its splits and its finish, every one put down the wrong way round.
    fn drawn() -> Draft {
        let (e, mut d) = (earth(), Draft::default());
        d.put_start(&e, p(-1283.0, -420.0), [-1.0, 0.0], false);
        d.put_split(0, e.spot(p(300.0, -600.0), [-1.0, 0.0]), false);
        d.put_split(1, e.spot(p(100.0, 200.0), [1.0, 0.0]), false);
        d.put_finish(e.spot(p(-1100.0, 350.0), [0.0, -1.0]), false);
        d
    }

    /// A race put down line by line has the shortest way over all the streets, its lines and its box
    /// turned the way it goes and its streets named; and its file is a race's like any other.
    #[test]
    fn a_race_put_down_finds_its_way() {
        let (e, mut d) = (earth(), drawn());
        let (race, course) = lay(&e.0, d.so_far().unwrap(), &crate::made_run::every_street()).unwrap();
        assert_eq!(race.ways, [2, 3, 1, 11, 4]);
        // (the main road there and back, its half circle, and the streets at its ends)
        let long = 77.0 + 180.0 + 2400.0 + std::f64::consts::PI * 400.0 + 2300.0 + 150.0;
        assert!((course.length() - long).abs() < 25.0, "{} {long}", course.length());
        d.take(&race);
        let way = |m| e.local(&d.spot(m)).1;
        for (m, to) in [(Mark::Start, [1.0, 0.0]), (Mark::Split(0), [1.0, 0.0]), (Mark::Split(1), [-1.0, 0.0]), (Mark::Finish, [0.0, 1.0])] {
            let w = way(m);
            assert!(w[0] * to[0] + w[1] * to[1] > 0.99, "{m:?} {w:?}");
        }
        assert!(e.local(&d.race.clock.spot).0[0] > e.local(&d.race.box_at).0[0] + 5.9, "the line is ahead of the box");

        let mut race = d.race.clone();
        (race.id, race.name) = ("by-hand".into(), "BY HAND".into());
        let text = crate::challenge_file::pretty(&race_file::written(&race));
        let read = Loaded::read("by-hand.json", &text).unwrap();
        let again = road_course::place(&e.0, &read, &crate::made_run::streets(), String::new()).unwrap();
        assert_eq!(again.route, course.route);
    }

    /// A line a hand turned stays as it is, and a race that cannot be driven so says at which line.
    #[test]
    fn a_line_a_hand_turned_stays() {
        let (e, mut d) = (earth(), drawn());
        let all = crate::made_run::every_street();
        let race = lay(&e.0, d.so_far().unwrap(), &all).unwrap().0;
        d.take(&race);
        d.turn_round(&e, Mark::Split(0));
        let turned = d.spot(Mark::Split(0));
        match lay(&e.0, d.so_far().unwrap(), &all) {
            Ok((r, _)) => assert_eq!(r.steps[0].cross.spot, turned),
            Err(s) => assert_eq!(s.line, 1, "{s:?}"),
        }
        // A finish in a field.
        d.put_finish(e.spot(p(0.0, -200.0), [1.0, 0.0]), false);
        assert_eq!(lay(&e.0, d.so_far().unwrap(), &all).unwrap_err().line, 3);
    }

    /// The streets named stay while they lead from line to line, though a shorter way may be there.
    #[test]
    fn the_streets_named_stay() {
        let (e, mut d) = (earth(), drawn());
        let all = crate::made_run::every_street();
        // (by the second way in, which comes to the finish from its other side)
        d.race.ways = vec![2, 3, 1, 5, 6, 4];
        d.put_finish(e.spot(p(-1100.0, 350.0), [0.0, -1.0]), true);
        assert_eq!(lay(&e.0, d.so_far().unwrap(), &all).unwrap().0.ways, d.race.ways);
        // Where they do not lead there, the shortest way: it comes over the finish from the other side,
        // which a line turned by hand is not crossed from, and any other turns to.
        d.race.ways = vec![2, 3];
        assert_eq!(lay(&e.0, d.so_far().unwrap(), &all).unwrap_err().line, 3);
        d.put_finish(d.spot(Mark::Finish), false);
        assert_eq!(lay(&e.0, d.so_far().unwrap(), &all).unwrap().0.ways, [2, 3, 1, 11, 4]);
    }

    /// The streets driven are the race's, not the shortest way's; where the shortest is of the same numbers, the
    /// drive is said to have gone another way.
    #[test]
    fn the_streets_driven_are_the_race_s() {
        let (e, mut d) = (earth(), Draft::default());
        let all = crate::made_run::every_street();
        d.put_start(&e, p(-300.0, 200.0), [-1.0, 0.0], true);
        d.put_split(0, e.spot(p(-900.0, 460.0), [-1.0, 0.0]), true);
        d.put_finish(e.spot(p(-1300.0, 200.0), [-1.0, 0.0]), true);
        let round = [[-300.0, 200.0], [-700.0, 200.0], [-700.0, 460.0], [-1100.0, 460.0], [-1100.0, 200.0], [-1320.0, 200.0]];
        let trace = |pts: &[P2]| -> Vec<P2> {
            let leg = |w: &[P2]| (0..100).map(|i| [0, 1].map(|k| w[0][k] + (w[1][k] - w[0][k]) * f64::from(i) / 100.0)).collect::<Vec<_>>();
            // (in its lane)
            pts.windows(2).flat_map(leg).map(|q| p(q[0], q[1] - 2.0)).collect()
        };
        let (ways, off) = driven(&e.0, d.so_far().unwrap(), &all, &trace(&round)).unwrap();
        assert_eq!((ways, off), (vec![1, 5, 6, 4, 11], false));
        d.remove(Mark::Split(0));
        assert_eq!(driven(&e.0, d.so_far().unwrap(), &all, &trace(&round)).unwrap(), (vec![1, 11], true));
        // A drive that went nowhere near the finish.
        assert!(driven(&e.0, d.so_far().unwrap(), &all, &trace(&round[..2])).is_err());
    }

    /// The draft is read as it was written, at every step of its making.
    #[test]
    fn a_draft_written_is_the_draft() {
        let e = earth();
        let mut all = vec![Draft::default(), drawn()];
        let mut d = drawn();
        d.put_cones(&e, p(0.0, 0.0), p(9.1, 0.0));
        assert_eq!(d.race.cones.len(), 6);
        let gap = |i: usize| e.place(d.race.cones[i]);
        assert!(((gap(1)[0] - gap(0)[0]) - CONE_STEP).abs() < 0.03);
        d.remove(Mark::Finish);
        d.set_name(Mark::Split(0), " Mill ").unwrap();
        assert!(d.set_name(Mark::Split(1), "Mill").is_err());
        d.race.name = "BY HAND".into();
        d.turn_round(&e, Mark::Split(1));
        d.race.ways = vec![1, 2];
        all.push(d);
        for d in all {
            assert_eq!(Draft::read("draft.json", &d.text()).unwrap(), d);
        }
    }

    /// Before its finish is there the way goes to the last split.
    #[test]
    fn a_race_begun_has_its_way_so_far() {
        let (e, mut d) = (earth(), drawn());
        d.remove(Mark::Finish);
        let (_, course) = lay(&e.0, d.so_far().unwrap(), &crate::made_run::every_street()).unwrap();
        assert_eq!((course.splits.len(), course.finish.name.as_str()), (1, "Split 2"));
        d.remove(Mark::Split(1));
        d.remove(Mark::Split(0));
        assert!(d.so_far().is_none());
        assert_eq!(d.lines(), [Mark::Start]);
    }
}
