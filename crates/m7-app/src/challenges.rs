//! The places with a timed run, each described once, as each car is one entry of the car
//! table (`cars`): its `Place` (the small key the saved files use) and its `PlaceDef`,
//! for a challenge of the lot written in its own module (`circuit::PLACE`,
//! `test_yard::PLACE`) and listed here in `TABLE`, in `Place::LOT`'s order.
//!
//! A race on the roads is a place too, made from its file (`races`): `Place::race` gives each
//! id its place the first time it is met, and the same one ever after. No race is named here.
//!
//! What every timed place has: the key its best times are saved under
//! (`best_times.json`), the name the readout and the cards show, the word of its record
//! and of what is missed whole on its cards, and what the readout says once the run is
//! started. A challenge on the lot's ground (the Scrub Loop, the Test Yard) has more
//! (`Challenge`): its ground (one challenge per ground), how its course is built, its
//! named start points for `--at`, and where the START board by its start box stands.
//! Everything else about a run (laps or one finish, how the clock starts, the stations,
//! the cones, the penalties, where the restart key and R put the car) is in the
//! `courses::Course` its builder makes, and the
//! code that runs, shows and saves a run reads it from there. A race is a place with no
//! `Challenge`: its course is built from its file by `road_course` where the ground has its roads.
//!
//! Adding a challenge: AGENTS.md, "Adding a challenge".

use crate::courses::Course;
use crate::training::Area;
use std::sync::RwLock;

/// A place with a timed run. Its `key()` is what the saved best times use; a new challenge of the
/// lot goes after those there, in the enum, `LOT` and `TABLE` alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// The Scrub Loop (`circuit`).
    Circuit,
    /// The Test Yard (`test_yard`).
    Yard,
    /// A race on the roads, by its number in `RACES`.
    Race(u16),
}

/// The lot's challenges, in `Place::LOT`'s order.
static TABLE: [&PlaceDef; Place::LOT.len()] = [&crate::circuit::PLACE, &crate::test_yard::PLACE];

/// The races met so far (`Place::race`). None is ever taken out: a place stays what it is.
static RACES: RwLock<Vec<&'static PlaceDef>> = RwLock::new(Vec::new());

/// Everything the game knows about one timed place beyond its course.
pub struct PlaceDef {
    /// The place this row is (`TABLE[i]` is `Place::LOT[i]`'s: a test checks it).
    pub place: Place,
    /// Its key in the best times (`best_times.json`): never changed, or the saved times
    /// are lost.
    pub key: &'static str,
    /// Its name on the readout and the cards ("TEST YARD").
    pub label: &'static str,
    /// The word of its record on the cards ("NEW YARD RECORD!").
    pub record_word: &'static str,
    /// What is missed whole there, one and more ("NO TIME: 1 CHALLENGE MISSED").
    pub missed: [&'static str; 2],
    /// What the readout says after the driver's name once the run is started and the
    /// clock waits ("Anna: go when ready").
    pub armed: &'static str,
    /// A challenge on the lot's ground; `None` for a race on the roads.
    pub lot: Option<Challenge>,
}

/// A challenge on the lot's ground: what the lot needs to build it and its course. One
/// challenge per ground: the run is given to the first course whose bounds hold the car
/// (`course_run`), so two challenges on the same ground would leave the second one never
/// run (a test keeps the places' bounds apart).
pub struct Challenge {
    /// Its ground (`LotTerrain`'s areas, in the table's order after the training area's;
    /// where R asks for a safe spot, `course_run::in_a_place`; the spots' firm ground).
    pub area: fn() -> &'static Area,
    /// Its course, its cones' places in the lot's cone list from `cone_offset` on
    /// (`courses::courses`). Its cones are the course's (`Course::cones`): the lot puts
    /// them in its list after its own, in the table's order (`Layout::parking_lot`).
    pub course: fn(cone_offset: usize) -> Course,
    /// Its named start points for `--at` (name, position, yaw), the first named as the
    /// place's key.
    pub starts: fn() -> Vec<(String, [f64; 2], f64)>,
    /// The START board by the start box: its x on the box's far edge and its turn about the
    /// vertical [rad].
    pub board: fn() -> (f64, f32),
}

/// The course of the lot challenge `place`, from its file (`challenge_file::lot`), its
/// cones from `cone_offset` on in the lot's list, its spots on its ground's ways
/// (`courses::place_ground`).
pub fn lot_course(place: Place, cone_offset: usize) -> Course {
    let ground = crate::courses::place_ground(place);
    crate::challenge_file::lot(place).course(place, cone_offset, &ground)
}

/// The START board of the lot challenge `place`, from its file: its x (on the start box's
/// far edge) and its turn [rad].
pub fn lot_board(place: Place) -> (f64, f32) {
    let c = crate::challenge_file::lot(place);
    let (at, yaw) = c.board.expect("a lot challenge's file has its board");
    (at[0], yaw as f32)
}

/// A named start point of the lot's challenges (`--at circuit`, `--at yard-park`), from
/// their files: position and yaw.
#[cfg(test)]
pub fn lot_start(name: &str) -> Option<([f64; 2], f64)> {
    Place::lot()
        .flat_map(|(_, c)| (c.starts)())
        .find(|(n, ..)| n == name)
        .map(|(_, p, yaw)| (p, yaw))
}

impl Place {
    /// The lot's challenges, in the table's order (the order of the lot's courses, of their
    /// cones in the lot's list and of their ground's areas).
    pub const LOT: [Place; 2] = [Place::Circuit, Place::Yard];

    /// The place of the race `id`, where one was met.
    pub fn of_race(id: &str) -> Option<Place> {
        let all = RACES.read().unwrap_or_else(|e| e.into_inner());
        all.iter().find(|d| d.key == id).map(|d| d.place)
    }

    /// The race `id`, shown under the name `label`: the place it was given when first met.
    pub fn race(id: &str, label: &str) -> Place {
        let mut all = RACES.write().unwrap_or_else(|e| e.into_inner());
        let k = all.iter().position(|d| d.key == id).unwrap_or(all.len());
        let place = Place::Race(k as u16);
        if all.get(k).is_none_or(|d| d.label != label) {
            // (Kept for the program's life: a few words for each race, and for each new name a
            // file under `--watch-challenges` is given.)
            let keep = |s: &str| -> &'static str { String::from(s).leak() };
            let def = PlaceDef {
                place,
                key: keep(id),
                label: keep(label),
                // (A race has no cards: its finish is a line of its readout.)
                record_word: "RACE",
                missed: ["SPLIT", "SPLITS"],
                armed: "go when ready",
                lot: None,
            };
            let def: &'static PlaceDef = Box::leak(Box::new(def));
            match all.get_mut(k) {
                Some(d) => *d = def,
                None => all.push(def),
            }
        }
        place
    }

    /// Whether it is a race on the roads.
    pub fn is_race(self) -> bool {
        matches!(self, Place::Race(_))
    }

    /// Its number among all the places there are.
    pub fn index(self) -> usize {
        match self {
            Place::Circuit => 0,
            Place::Yard => 1,
            Place::Race(k) => Place::LOT.len() + usize::from(k),
        }
    }

    /// Every place there is so far, each at its `index`.
    pub fn all() -> Vec<Place> {
        let races = RACES.read().unwrap_or_else(|e| e.into_inner()).len() as u16;
        Place::LOT.into_iter().chain((0..races).map(Place::Race)).collect()
    }

    /// The place's descriptor.
    pub fn def(self) -> &'static PlaceDef {
        let d = match self {
            Place::Race(k) => RACES.read().unwrap_or_else(|e| e.into_inner())[usize::from(k)],
            _ => TABLE[self.index()],
        };
        debug_assert_eq!(d.place, self, "the table's row of {self:?}");
        d
    }

    /// Its key in the saved best times.
    pub fn key(self) -> &'static str {
        self.def().key
    }

    /// Its name on the readout and the cards.
    pub fn label(self) -> &'static str {
        self.def().label
    }

    /// The lot's challenges with what the lot builds of each, in the table's order.
    pub fn lot() -> impl Iterator<Item = (Place, &'static Challenge)> {
        Place::LOT
            .into_iter()
            .filter_map(|p| p.def().lot.as_ref().map(|c| (p, c)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::courses::Start;

    /// Which side of the line a → b the point p is (the sign of (b − a) × (p − a)).
    fn side_of(l: [[f64; 2]; 2], p: [f64; 2]) -> f64 {
        let ([ax, az], [bx, bz]) = (l[0], l[1]);
        (bx - ax) * (p[1] - az) - (bz - az) * (p[0] - ax)
    }

    /// The keys of the lot's places are the saved files' and never change: the best times
    /// written before load as they did. (The races' are their files' ids: `races`.)
    #[test]
    fn todays_keys_are_unchanged() {
        for (p, key, label) in [
            (Place::Circuit, "circuit", "SCRUB LOOP"),
            (Place::Yard, "yard", "TEST YARD"),
        ] {
            assert_eq!(p.key(), key);
            assert_eq!(p.label(), label);
        }
    }

    /// Each row of the table is its own place's (`TABLE[i]` is `Place::LOT[i]`'s) with a
    /// challenge of the lot; keys, names and record words are each one row's.
    #[test]
    fn each_row_is_its_place() {
        for (i, p) in Place::LOT.into_iter().enumerate() {
            assert_eq!(p.index(), i, "LOT in the enum's order");
            assert_eq!(p.def().place, p, "TABLE[{i}]");
            assert!(p.def().lot.is_some() && !p.is_race());
            for q in &Place::LOT[i + 1..] {
                assert_ne!(p.key(), q.key());
                assert_ne!(p.label(), q.label());
                assert_ne!(p.def().record_word, q.def().record_word);
            }
        }
    }

    /// A race keeps the place it was first given, under a new name too; another id is another.
    #[test]
    fn a_race_keeps_its_place() {
        let a = Place::race("a-test-race", "FIRST");
        assert!(a.is_race() && a.def().lot.is_none());
        let b = Place::race("another-test-race", "OTHER");
        assert_ne!(a, b);
        assert_eq!((Place::race("a-test-race", "SECOND"), a.key(), a.label()), (a, "a-test-race", "SECOND"));
        for p in [a, b] {
            assert_eq!(p.def().place, p);
            assert_eq!(Place::all()[p.index()], p);
        }
    }

    /// One challenge per ground: no two challenges' bounds overlap (they may meet on an
    /// edge, as the loop's and the yard's on x 100.6). The run goes to the first course
    /// whose bounds hold the car (`course_run`), so a second challenge over the same
    /// ground would never be run.
    #[test]
    fn no_two_challenges_share_ground() {
        let b: Vec<(Place, [f64; 4])> = Place::lot().map(|(p, c)| (p, (c.area)().bounds)).collect();
        for (i, (p, x)) in b.iter().enumerate() {
            for (q, y) in &b[i + 1..] {
                let apart = x[1] <= y[0] || y[1] <= x[0] || x[3] <= y[2] || y[3] <= x[2];
                assert!(apart, "{p:?} {x:?} and {q:?} {y:?} overlap");
            }
        }
    }

    /// Each challenge's course is its own place's, its cones are the ones the lot puts in
    /// its list, every cone is inside its place's bounds, and the cones follow one another
    /// in the list in the table's order, after the lot's own.
    #[test]
    fn each_challenge_builds_its_own_course() {
        let lot = crate::layout::Layout::parking_lot();
        let courses = crate::courses::courses(lot.lot_cones);
        assert_eq!(courses.len(), Place::lot().count());
        let mut at = lot.lot_cones;
        for ((p, c), course) in Place::lot().zip(&courses) {
            assert_eq!(course.place, p);
            assert_eq!(course.bounds, (c.area)().bounds, "{p:?}");
            assert_eq!(course.cone_offset, at, "{p:?}");
            assert_eq!(
                &lot.cones[at..at + course.cones.len()],
                course.cones.as_slice()
            );
            for &k in &course.cones {
                assert!(course.holds(k), "{p:?}: a cone at {k:?} off its place");
            }
            at += course.cones.len();
        }
        assert_eq!(at, lot.cones.len(), "the challenges' cones end the list");
    }

    /// Each challenge's start box is inside its place's bounds, with its home (where the
    /// restart key puts the car) inside it, and wholly on one side of the first line the
    /// clock waits for (the start line, or the first challenge's entry, which may be the
    /// box's own far edge, as the yard's is): before it.
    #[test]
    fn each_start_box_is_inside_its_place_and_before_its_line() {
        for course in crate::courses::courses(0) {
            let p = course.place;
            let b = course.start_box;
            let corners = [[b[0], b[2]], [b[1], b[2]], [b[1], b[3]], [b[0], b[3]]];
            for q in corners {
                assert!(
                    course.holds(q),
                    "{p:?}: the box's corner {q:?} off its place"
                );
            }
            let (h, _) = course.home;
            assert!(
                h[0] > b[0] && h[0] < b[1] && h[1] > b[2] && h[1] < b[3],
                "{p:?}: the home {h:?} outside the box {b:?}"
            );
            let line = match &course.start {
                Start::Line(l) => *l,
                Start::Box(_) => {
                    let s = &course.steps[0];
                    s.entry.expect("a box start's first step has an entry line")
                }
            };
            let sides: Vec<f64> = corners.iter().map(|&q| side_of(line, q)).collect();
            assert!(
                sides.iter().all(|s| *s > -1e-9) || sides.iter().all(|s| *s < 1e-9),
                "{p:?}: the box {b:?} across its first line {line:?}"
            );
            // (6 m by 6 m: the size every start box has.)
            assert!(
                ((b[1] - b[0]) - 6.0).abs() < 1e-9 && ((b[3] - b[2]) - 6.0).abs() < 1e-9,
                "{p:?}: {b:?}"
            );
        }
    }

    /// Every challenge's named start points are the lot's `--at` names, the first its
    /// key, each inside its place; `--at KEY` resolves on the lot.
    #[test]
    fn the_at_names_resolve() {
        let lot = crate::layout::Layout::parking_lot();
        for (p, c) in Place::lot() {
            let starts = (c.starts)();
            assert_eq!(starts[0].0, p.key(), "{p:?}");
            let area = (c.area)();
            for (n, q, _) in &starts {
                assert!(
                    lot.starts.iter().any(|s| &s.0 == n && s.1 == *q),
                    "{p:?}: {n} not a start point of the lot"
                );
                assert!(area.holds(q[0], q[1]), "{p:?}: {n} at {q:?} off its ground");
            }
            let mut sim = crate::sim::Sim::new();
            assert!(sim.place(0, p.key()).is_ok(), "--at {}", p.key());
        }
    }

    /// The START board stands outside the box, on its far edge's line.
    #[test]
    fn each_board_stands_beside_its_box() {
        for ((p, c), course) in Place::lot().zip(crate::courses::courses(0)) {
            let b = course.start_box;
            let (x, _) = (c.board)();
            assert!(
                x < b[0] || x > b[1],
                "{p:?}: the board at x {x} over the box {b:?}"
            );
            assert!(course.holds([x, b[3]]), "{p:?}: the board off its place");
        }
    }
}
