//! The race editor: a race made on the course map with the pointer (`race_draft` is the race). N opens
//! it. A click puts down what the tool in hand is, a drag from there turns it (a row, for cones), and a
//! thing taken hold of moves; what is on the road lies along the road by itself.
//!
//! While a button is down the draft is made again from the one before it, by what the hand has done
//! so far (`Hold`), so a drag is one step of undoing. The route is found beside the game, the last
//! change first (`Editor::find_route`), and the map draws it as it draws any course.

use super::{draw, meets, surface, Chart, CourseMap, Meets};
use crate::controls::{bindings, Function};
use crate::controls::keymap::{cmd_held, fixed_first};
use crate::course_run::Tried;
use crate::notes::View;
use crate::race_draft::{driven, lay, Draft, Earth, Making, Mark, Stuck, ID};
use crate::race_file::Race;
use crate::race_route::Streets;
use crate::races::Loaded;
use crate::results::{self, TryEnd};
use crate::road_course::Resolved;
use crate::sim::Sim;
use bevy::prelude::{ButtonInput, KeyCode, Res, ResMut, Time};
use bevy_egui::egui;
use egui::{pos2, vec2, Align2, Color32, Pos2, Rect};
use m7_scene::roads::Which;
use m7_scene::s2frame::S2Frame;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

type P2 = [f64; 2];

/// Steps that can be undone (a choice).
const UNDOS: usize = 200;
/// A thing put down this near a road goes on it [m] (a choice: a click on its verge or pavement).
const ON_ROAD: f64 = 15.0;
/// The pointer takes hold of a thing this near it, and a drag begins past this [points].
const HOLD: f32 = 14.0;
const DRAG: f32 = 10.0;
/// A split put this near the route goes in its place along it, else it is the last [m].
const ON_ROUTE: f64 = 30.0;
/// Cones are drawn this near the camera [m].
const CONES: f64 = 1500.0;
/// The streets are read this far round the race's lines [m], and again this far where the near ones do not
/// lead from line to line (as `road_course` looks for a race's).
const ROUND: [f64; 2] = [3_000.0, 12_000.0];
/// Read again where a line comes this near the edge of what is read [m].
const EDGE: f64 = 1_000.0;

/// The box of a try is waited for this long, its streets coming over the network [s] (a choice).
const WAIT_BOX: f64 = 60.0;

const WIDE: f32 = 330.0;
const LIGHT: Color32 = Color32::from_rgb(242, 242, 247);
const DIM: Color32 = Color32::from_rgb(178, 182, 198);
const WARN: Color32 = Color32::from_rgb(255, 150, 90);
const DONE: Color32 = Color32::from_rgb(140, 225, 150);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Start,
    Split,
    Finish,
    Cones,
}

impl Tool {
    /// The one in hand once this one put something down in `d`.
    fn then(self, d: &Draft) -> Tool {
        match self {
            Tool::Start if !d.finish => Tool::Split,
            Tool::Finish => Tool::Cones,
            t => t,
        }
    }
}

const TOOLS: [(Tool, Function, &str); 4] = [
    (Tool::Start, Function::MapStart, "Start"),
    (Tool::Split, Function::MapSplit, "Split"),
    (Tool::Finish, Function::MapFinish, "Finish"),
    (Tool::Cones, Function::MapCones, "Cones"),
];

/// The button is down.
struct Hold {
    /// The draft as it was before.
    base: Draft,
    does: Does,
    from: Pos2,
    /// The ground where it went down.
    at: P2,
    dragged: bool,
}

#[derive(Clone, Copy)]
enum Does {
    Put(Tool),
    Move(Mark),
}

/// The streets read round a box of a region.
struct Net {
    of: (PathBuf, String),
    /// Read up to here, and how far round the lines that was.
    bounds: [f64; 4],
    round: f64,
    streets: Streets,
}

type Laid = Result<(Race, Resolved), Stuck>;
type Matched = Result<(Vec<u64>, bool), Stuck>;

/// A route being found, for the draft of this serial number.
struct Finding {
    serial: u64,
    done: Arc<Mutex<Option<Laid>>>,
}

/// A step of `M7_COURSE_MAP_THEN`, for pictures: a picture run has no hands.
#[derive(Clone, Debug)]
enum Then {
    /// The race gets this name.
    Name(String),
    /// The keys that try it and save it.
    Try,
    Save,
    /// The try is over, with this many splits missed (`course_run::finish_made`).
    Finish(u32),
    /// The key of the course map.
    Map,
    /// A click on this race in the list, by its id.
    Open(String),
}

/// Frames between two of them (a choice: a thread's answer and the ground come in between).
const THEN_FRAMES: u32 = 90;

/// A race of the region open, in the panel's list.
struct Listed {
    id: String,
    name: String,
    /// Its length [m].
    long: Option<f64>,
    /// One of the game's, which opens as a copy.
    games: bool,
}

/// The races of the region open in `w`: the player's own, then the game's, each by name.
fn listed(w: &crate::world_store::World, all: &crate::races::Races) -> Vec<Listed> {
    let here = all.iter().filter(|l| l.race.id != ID && crate::road_course::region(w, l).as_ref() == Some(&w.area));
    let here: Vec<_> = here.collect();
    // (a file written by hand may not say it: as it was found on the road)
    let found = if here.iter().any(|l| l.race.length.is_none()) { crate::road_course::for_world(w) } else { Vec::new() };
    let long = |l: &Loaded| l.race.length.or_else(|| Some(found.iter().find(|r| r.place == l.place)?.length()));
    let mut v: Vec<Listed> = here
        .into_iter()
        .map(|l| Listed { id: l.race.id.clone(), name: l.race.name.clone(), long: long(l), games: crate::races::is_games(&l.race.id) })
        .collect();
    v.sort_by_key(|l| (l.games, l.name.to_lowercase()));
    v
}

/// A box waited for: whose, until when, and where the car was then (its scene and place): once it is
/// elsewhere the player has gone on.
struct Waiting {
    e: crate::challenge_list::Entry,
    until: f64,
    scene: u32,
    at: P2,
}

/// The answers that are over once the race's way is found.
const FINDING: &str = "its way is still being found";
const NO_WAY: &str = "no way: ";

/// The car has gone on past this [m] (a choice: more than it settles).
const GONE: f64 = 5.0;

/// The editor, part of the map.
#[derive(Default)]
pub struct Editor {
    pub on: bool,
    /// The region whose draft this is: each has its own, in metres of its own.
    region: Option<String>,
    pub draft: Draft,
    undo: Vec<Draft>,
    tool: Tool,
    chosen: Option<Mark>,
    /// The name being typed for the chosen line; whether its box is to take the keys.
    naming: Option<(String, bool)>,
    hold: Option<Hold>,
    /// Counts the draft's changes; the one whose route was found last, and why it has none.
    serial: u64,
    found: u64,
    stuck: Option<Stuck>,
    finding: Option<Finding>,
    /// A route found while a button was down, for the draft of this serial number: its lines turn to it after.
    late: Option<(u64, Race)>,
    net: Arc<Mutex<Option<Net>>>,
    /// The race in whose start box the car stands (its id).
    here: Option<String>,
    /// The race to be tried, once the map is closed; and until when its box is waited for (online its streets
    /// are read first).
    trying: Option<Loaded>,
    waiting: Option<Waiting>,
    /// The race itself, saved, whose box the car is put in once the map is closed.
    going: Option<crate::challenge_list::Entry>,
    /// The answer to trying and saving, at their buttons until the race changes; whether it is a good one.
    answer: Option<(String, bool)>,
    /// A try finished whose card is still to come: what the run left, and whether its card is up.
    over: Option<Tried>,
    card: bool,
    /// Why the last try did not count, for the map's next opening.
    ended: Option<String>,
    /// The race's name has the cursor; it is to lose it.
    in_name: bool,
    out_of_name: bool,
    /// The races of the region open, and those there were when they were looked up.
    listed: Vec<Listed>,
    listed_of: Option<(String, crate::races::Races)>,
    /// A timed run is under way behind the map: saving would end it.
    running: bool,
    /// The streets of a try being found, for the race of this version.
    matching: Option<(String, Arc<Mutex<Option<Matched>>>)>,
    /// A text box has the keys.
    pub typing: bool,
    /// What is to be put down by itself (`M7_COURSE_MAP_RACE`): points, and rows from one to another.
    script: Vec<(P2, Option<P2>)>,
    /// What is to be done with it after, by itself (`M7_COURSE_MAP_THEN`), and how many frames ago the last
    /// thing was.
    steps: std::collections::VecDeque<Then>,
    since: u32,
    /// The race's name is being typed.
    typing_name: bool,
    /// The draft's file, where it is not the player's (a test's).
    file: Option<PathBuf>,
    /// Where the panel is: the view under it takes no click.
    panel: Option<Rect>,
    /// The row at the foot of the view, and each of its tools.
    row: Option<(Rect, Vec<Rect>)>,
}

/// The road under `p`: its middle there, and its way.
fn road_at(sim: &Sim, p: P2) -> Option<(P2, P2)> {
    let on = sim.roads()?.street_at(p[0], p[1], ON_ROAD, Which::Any)?;
    let dir = [on.yaw.cos(), -on.yaw.sin()];
    // (its offset is to the right)
    Some(([p[0] + on.d * dir[1], p[1] - on.d * dir[0]], dir))
}

impl Editor {
    /// The draft changed.
    fn changed(&mut self) {
        self.serial += 1;
        self.answer = None;
    }

    /// Changes the draft in one step of undoing, and keeps it.
    fn change(&mut self, by: impl FnOnce(&mut Draft)) {
        let before = self.draft.clone();
        by(&mut self.draft);
        self.step_from(before);
    }

    /// The draft was `before` until this step.
    fn step_from(&mut self, before: Draft) {
        if self.draft == before {
            return;
        }
        self.chosen = self.chosen.filter(|m| self.draft.has(*m));
        self.undo.push(before);
        if self.undo.len() > UNDOS {
            self.undo.remove(0);
        }
        self.changed();
        self.keep();
    }

    fn file(&self) -> PathBuf {
        let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
        let region: String = self.region.iter().flat_map(|r| r.chars()).map(plain).collect();
        self.file.clone().unwrap_or_else(|| crate::paths::dirs().data.join(format!("race-draft-{region}.json")))
    }

    /// Writes the draft's file; said in the log if it cannot be.
    fn keep(&self) {
        let path = self.file();
        let folder = path.parent().map_or(Ok(()), crate::store::create_dir_all);
        if let Err(e) = folder.and_then(|_| crate::store::write_whole(&path, &self.draft.text())) {
            bevy::log::warn!("{}: the race being made is not kept: {e}", path.display());
        }
    }

    fn undo(&mut self) {
        if let Some(mut d) = self.undo.pop() {
            // (the race whose streets were driven since is still that race)
            if let Some((of, ways)) = self.draft.driven.clone().filter(|v| v.0 == d.race.fingerprint()) {
                d.race.ways.clone_from(&ways);
                d.driven = Some((of, ways));
            }
            self.draft = d;
            self.chosen = None;
            self.naming = None;
            self.changed();
            self.keep();
        }
    }

    /// Reads the draft kept of `region`, unless it is the one in hand. One that does not read is put aside: what
    /// is said of it; `Err`: it could not be, and would be lost.
    fn read_kept(&mut self, region: &str) -> Result<Option<String>, String> {
        if self.region.as_deref() == Some(region) {
            return Ok(None);
        }
        // (what is under way is another region's)
        (self.finding, self.late, self.matching) = (None, None, None);
        (self.draft, self.chosen, self.stuck) = (Draft::default(), None, None);
        self.undo.clear();
        self.tool = Tool::Start;
        self.region = Some(region.into());
        self.changed();
        let path = self.file();
        let text = match crate::store::read_to_string(&path) {
            Ok(text) => text,
            Err(_) if !crate::store::exists(&path) => return Ok(None),
            Err(e) => {
                self.region = None;
                return Err(format!("{}: {e}: the race kept there would be lost, so none is made", path.display()));
            }
        };
        self.draft = match Draft::read(&path.display().to_string(), &text) {
            Ok(d) => d,
            Err(e) => {
                let aside = crate::store::keep_copy(&path.with_extension("damaged"), &text).inspect_err(|_| self.region = None)?;
                return Ok(Some(format!("the race kept does not read ({e}): put aside as {}", aside.display())));
            }
        };
        self.tool = match (self.draft.start, self.draft.finish) {
            (false, _) => Tool::Start,
            (true, false) => Tool::Split,
            (true, true) => Tool::Cones,
        };
        self.changed();
        Ok(None)
    }

    /// Does `does` for a hand that went down at `at` and is at `now`.
    fn apply(draft: &mut Draft, chart: Option<&Chart>, sim: &Sim, e: &Earth, ahead: P2, does: Does, at: P2, now: Option<P2>) -> Option<Mark> {
        let by_hand = now.map(|n| [n[0] - at[0], n[1] - at[1]]).filter(|d| d[0].hypot(d[1]) > 1.0);
        let by_hand = by_hand.map(|d| d.map(|v| v / d[0].hypot(d[1])));
        // On the road, the way nearest `like`; off it as it is.
        let lie = |p: P2, like: P2| match road_at(sim, p) {
            Some((q, d)) if d[0] * like[0] + d[1] * like[1] < 0.0 => (q, d.map(|v| -v)),
            Some(on) => on,
            None => (p, like),
        };
        match does {
            Does::Put(Tool::Cones) => {
                draft.put_cones(e, at, now.unwrap_or(at));
                None
            }
            Does::Put(tool) => {
                let (p, d) = lie(at, ahead);
                let (dir, turned) = (by_hand.unwrap_or(d), by_hand.is_some());
                Some(match tool {
                    Tool::Start => {
                        draft.put_start(e, p, dir, turned);
                        Mark::Start
                    }
                    Tool::Split => {
                        let on = chart.and_then(|c| Some((c, c.course.locate(p).filter(|n| n.1 < ON_ROUTE)?.0)));
                        // (past the last line of a race whose finish is not there: the last)
                        let on = on.filter(|(c, m)| draft.finish || *m < c.course.length() - 1.0);
                        let k = on.map_or(usize::MAX, |(c, m)| c.stops().iter().skip(1).filter(|s| **s < m).count());
                        draft.put_split(k, e.spot(p, dir), turned)
                    }
                    _ => {
                        draft.put_finish(e.spot(p, dir), turned);
                        Mark::Finish
                    }
                })
            }
            Does::Move(m @ Mark::Cone(i)) => {
                draft.race.cones[i] = e.point(now.unwrap_or(at));
                Some(m)
            }
            Does::Move(m) => {
                let Some(now) = now else { return Some(m) };
                let (p, d) = lie(now, e.local(&draft.spot(m)).1);
                let turned = draft.is_turned(m);
                match m {
                    Mark::Start => draft.put_start(e, p, d, turned),
                    m => draft.set_spot(m, e.spot(p, d), turned),
                }
                Some(m)
            }
        }
    }

    /// Asks for the route of the draft as it is, unless one is being found; takes in one that was.
    /// The course to draw, when there is a new one.
    fn find_route(&mut self, w: &crate::world_store::World) -> Option<Option<Chart>> {
        let mut out = None;
        let done = self.finding.as_ref().and_then(|f| answer(&f.done));
        if let Some(laid) = done {
            let of = self.finding.take().unwrap().serial;
            self.found = of;
            match laid {
                Ok((race, course)) => {
                    // (one of an earlier draft is drawn until the next is there; its lines are not turned to it)
                    self.late = Some((of, race));
                    self.stuck = None;
                    out = Some(Some(Chart::making(course)));
                }
                Err(s) => {
                    self.stuck = Some(s);
                    out = Some(None);
                }
            }
        }
        if self.hold.is_none() {
            if let Some((_, race)) = self.late.take().filter(|l| l.0 == self.serial) {
                self.draft.take(&race);
            }
        }
        if self.finding.is_none() && self.found != self.serial {
            match self.draft.so_far() {
                Some(m) => self.start_finding(w, m),
                None => {
                    (self.found, self.stuck) = (self.serial, None);
                    out = Some(None);
                }
            }
        }
        out
    }

    fn start_finding(&mut self, w: &crate::world_store::World, m: Making) {
        let done = Arc::new(Mutex::new(None));
        self.finding = Some(Finding { serial: self.serial, done: done.clone() });
        let (net, of, f) = (self.net.clone(), (w.root.clone(), w.area.clone()), w.frame);
        beside(move || {
            let mut net = net.lock().unwrap_or_else(|e| e.into_inner());
            #[cfg(not(target_arch = "wasm32"))]
            let begun = std::time::Instant::now();
            let laid = route(&mut net, of, &f, m).unwrap_or_else(|what| Err(Stuck { line: 0, what }));
            #[cfg(not(target_arch = "wasm32"))]
            bevy::log::debug!("the race's way in {:.0} ms", 1000.0 * begun.elapsed().as_secs_f64());
            *done.lock().unwrap_or_else(|e| e.into_inner()) = Some(laid);
        });
    }

    /// The race as it is, to be tried or saved as `id`, or why it cannot be yet.
    fn whole(&self, chart: Option<&Chart>, file: &str, id: &str) -> Result<Loaded, String> {
        if !self.draft.start || !self.draft.finish {
            return Err("a race needs a start and a finish".into());
        }
        if !self.settled() {
            return Err(FINDING.into());
        }
        if let Some(s) = &self.stuck {
            return Err(format!("{NO_WAY}{}", self.no_way(s)));
        }
        let long = chart.ok_or("it has no way yet")?.course.length();
        self.draft.whole(file, id, long)
    }

    /// A try of the race of version `version` was finished, its drive left `trace`: the streets of it are
    /// found beside the game.
    fn match_streets(&mut self, w: &crate::world_store::World, version: String, trace: Vec<P2>) {
        if self.draft.is_driven() {
            return;
        }
        let Some(m) = self.draft.so_far().filter(|_| self.draft.race.version_now() == version) else {
            bevy::log::info!("the race was changed since this try began: the streets driven are not taken");
            return;
        };
        let done = Arc::new(Mutex::new(None));
        self.matching = Some((version, done.clone()));
        let (net, of, f) = (self.net.clone(), (w.root.clone(), w.area.clone()), w.frame);
        beside(move || {
            let mut net = net.lock().unwrap_or_else(|e| e.into_inner());
            let streets = read_streets(&mut net, &of, crate::road_course::bounds(&trace), ROUND[0]);
            let ways = streets.map_or_else(|what| Err(Stuck { line: 0, what }), |s| driven(&f, m, s, &trace));
            *done.lock().unwrap_or_else(|e| e.into_inner()) = Some(ways);
        });
    }

    /// How the try `t` ended, once that is known: its streets are looked for first where they are to be the
    /// race's.
    fn end_of(&mut self, w: &crate::world_store::World, t: &Tried) -> Option<TryEnd> {
        let counts = |r: &Editor, short| TryEnd::Counts { named: !r.draft.race.name.trim().is_empty(), short };
        if self.matching.is_some() {
            return Some(match self.take_streets()? {
                Ok(short) => counts(self, short),
                Err(end) => end,
            });
        }
        // (a line taken away leaves the version as it is)
        if self.draft.race.version_now() != t.version || !self.draft.start || !self.draft.finish {
            return Some(TryEnd::Changed);
        }
        if self.draft.is_driven() {
            return Some(counts(self, false));
        }
        if t.missed > 0 {
            let s = if t.missed == 1 { "" } else { "s" };
            return Some(TryEnd::Again(format!("{} split{s} missed: it has to go over every line", t.missed)));
        }
        self.match_streets(w, t.version.clone(), t.trace.clone());
        // (no way at all: a line was taken away since)
        self.matching.is_none().then_some(TryEnd::Changed)
    }

    /// The streets of a try are in, and whether the race goes another way than was driven somewhere; or how
    /// the try ended without them.
    fn take_streets(&mut self) -> Option<Result<bool, TryEnd>> {
        if self.hold.is_some() {
            // (what is in the hand is a step from the race as it was)
            return None;
        }
        let ways = answer(&self.matching.as_ref()?.1)?;
        let (version, _) = self.matching.take()?;
        if self.draft.race.version_now() != version || !self.draft.start || !self.draft.finish {
            return Some(Err(TryEnd::Changed));
        }
        Some(match ways {
            Ok((ways, other)) => {
                self.draft.race.ways = ways;
                self.draft.now_driven();
                self.changed();
                self.keep();
                Ok(other)
            }
            Err(s) => Err(TryEnd::Again(format!("the streets you drove do not lead from line to line ({})", s.what))),
        })
    }

    /// Looks the region's races up again where they or the region changed.
    fn look_up(&mut self, w: &crate::world_store::World) {
        let all = crate::races::races();
        if self.listed_of.as_ref().is_some_and(|(a, r)| *a == w.area && Arc::ptr_eq(r, &all)) {
            return;
        }
        self.listed = listed(w, &all);
        self.listed_of = Some((w.area.clone(), all));
    }

    /// Whether the race `id` of the list is the one in hand, saved or changed since.
    fn in_hand(&self, id: &str) -> bool {
        self.draft.own && self.draft.from.as_deref() == Some(id)
    }

    /// Opens the race `id` of the list: the player's own, or a copy of the game's. The one in hand
    /// stays as it is, with what was changed in it.
    fn open_listed(&mut self, id: &str) {
        if self.in_hand(id) {
            return;
        }
        if let Some(l) = crate::races::races().iter().find(|l| l.race.id == id) {
            self.begin(Draft::of(l, !crate::races::is_games(id)));
        }
    }

    /// Another race in hand: a new one, or `d`. The one there was comes back by undoing, and one not saved is
    /// said to.
    fn begin(&mut self, d: Draft) {
        let before = self.draft.clone();
        let left = (!before.is_empty() && !before.is_saved() && !self.only_opened()).then(|| match self.draft.race.name.trim() {
            "" => "The race before".to_string(),
            name => name.to_string(),
        });
        self.tool = if d.finish { Tool::Cones } else { Tool::Start };
        (self.chosen, self.naming) = (None, None);
        self.change(|now| *now = d);
        if let Some(name) = left.filter(|_| self.draft != before) {
            self.answer = Some((format!("{name} is not saved. {} brings it back, until the game closes or you make a race in another region.", fixed_first(Function::MapUndo)), false));
        }
    }

    /// Whether the race in hand is a copy of one of the game's with nothing changed in it.
    fn only_opened(&self) -> bool {
        let Some(id) = self.draft.from.as_ref().filter(|_| !self.draft.own) else { return false };
        crate::races::races().iter().any(|l| l.race.id == *id && self.draft == Draft::of(l, false))
    }

    /// Which line has no way, and why.
    fn no_way(&self, s: &Stuck) -> String {
        let lines = self.draft.lines();
        format!("{}: {}", lines.get(s.line).map_or("the race", |m| self.draft.name(*m)), s.what)
    }

    /// The race whose start box the car stands in, where it is not the one in hand.
    /// (One in hand and changed, there or in its file: as it is saved.)
    fn other_here(&self) -> Option<Arc<Loaded>> {
        let id = self.here.as_ref().filter(|id| *id != ID)?;
        let same = self.draft.from.as_ref() == Some(id) && (!self.draft.own || self.draft.is_saved());
        crate::races::races().iter().find(|l| !same && l.race.id == *id).cloned()
    }

    /// Opens the race in whose start box the car stands: the player's own to be changed, one of the game's as
    /// a copy.
    fn open_here(&mut self) {
        if let Some(l) = self.other_here() {
            self.begin(Draft::of(&l, !crate::races::is_games(&l.race.id)));
        }
    }

    /// Saves the race among the player's own; what the player is told.
    fn save(&mut self, chart: Option<&Chart>) -> Result<String, String> {
        // (its name may still have the cursor in it)
        let name = crate::notes::one_line(&self.draft.race.name);
        self.draft.race.name = name;
        if self.draft.is_saved() {
            return Ok(self.saved());
        }
        if let Some(s) = self.stuck.as_ref().filter(|_| self.draft.start && self.draft.finish) {
            return Err(format!("{NO_WAY}{}", self.no_way(s)));
        }
        if self.draft.start && self.draft.finish && !self.draft.is_driven() {
            return Err(format!("Not saved yet: first drive it to its finish. {} starts the try.", fixed_first(Function::MapTry)));
        }
        if self.draft.race.name.is_empty() {
            return Err("give the race a name first, at the top of the list".into());
        }
        if self.running {
            return Err("a timed run is under way: finish it, or go back to its start, then save".into());
        }
        let was = (self.draft.from.clone(), self.draft.own);
        let id = match &was {
            (Some(id), true) => id.clone(),
            _ => crate::races::new_id(&self.draft.race.name),
        };
        let l = self.whole(chart, &crate::challenge_file::user_file(&id).display().to_string(), &id)?;
        let print = crate::race_draft::print(&l.text);
        crate::races::save(l, self.draft.file.as_ref().filter(|_| was.1))?;
        // (the try's race is that one now)
        crate::races::take_in(ID, None);
        crate::challenge_list::file_moved();
        // (and so is this race at every step before, back to where it was begun)
        for d in std::iter::once(&mut self.draft).chain(self.undo.iter_mut().rev()) {
            if (&d.from, d.own) != (&was.0, was.1) || d.is_empty() {
                break;
            }
            (d.from, d.own, d.file) = (Some(id.clone()), true, Some(print.clone()));
        }
        self.keep();
        bevy::log::info!("race editor: saved as challenges/{id}.json");
        Ok(self.saved())
    }

    /// What is said of a race saved.
    fn saved(&self) -> String {
        format!("{} is saved. It is in the drawer's Records now ({}), with Go.", self.draft.race.name, fixed_first(Function::Drawer))
    }

    /// Where the race is on its way (make, try, save, race: 0 to 3), and what the player does next.
    fn next(&self) -> (usize, String) {
        let d = &self.draft;
        let enter = if self.in_name { format!("{}, then ", fixed_first(Function::Accept)) } else { String::new() };
        if !d.start || !d.finish {
            let what = if d.start { "a finish" } else { "a start" };
            return (0, format!("Next: click the road to put {what}"));
        }
        if self.stuck.is_some() {
            return (0, "Next: move the line that has no way".into());
        }
        let (try_it, save) = (fixed_first(Function::MapTry), fixed_first(Function::MapSave));
        if d.is_saved() {
            return (3, format!("Next: {enter}{try_it} puts you in its start box. Its times count now."));
        }
        if !d.is_driven() {
            return (1, format!("Next: {enter}{try_it}, and drive it to its finish.\nThen it can be saved."));
        }
        match d.race.name.trim().is_empty() {
            true => (2, format!("Next: give it a name, at the top.\nThen {save} saves it.")),
            false => (2, format!("Next: {save} saves it.")),
        }
    }

    /// Whether the route of the draft as it is was found, or that there is none.
    fn settled(&self) -> bool {
        self.found == self.serial && self.hold.is_none()
    }
}

/// What a job beside the game found, once it has; a job that ended without a word found nothing.
fn answer<T>(done: &Arc<Mutex<Option<Result<T, Stuck>>>>) -> Option<Result<T, Stuck>> {
    let alone = Arc::strong_count(done) == 1;
    let found = done.lock().unwrap_or_else(|e| e.into_inner()).take();
    found.or_else(|| alone.then(|| Err(Stuck { line: 0, what: "its way could not be looked for".into() })))
}

/// Runs `job` on a thread of its own (a browser has none).
fn beside(job: impl FnOnce() + Send + 'static) {
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(job);
    #[cfg(target_arch = "wasm32")]
    job();
}

/// The streets of the region `of` round the box `b`, `by` metres and more: those of `net`, read again where it
/// has not all of them.
fn read_streets<'n>(net: &'n mut Option<Net>, of: &(PathBuf, String), b: [f64; 4], by: f64) -> Result<&'n Streets, String> {
    let near = m7_scene::world::grow(b, EDGE.min(by));
    let has = |n: &Net| n.of == *of && n.round >= by && n.bounds[0] <= near[0] && n.bounds[1] >= near[1] && n.bounds[2] <= near[2] && n.bounds[3] >= near[3];
    if !net.as_ref().is_some_and(has) {
        let bricks = crate::world_bricks::area(&of.0, &of.1).ok_or_else(|| format!("no bricks of {}", of.1))?;
        let mut n = Net { of: of.clone(), bounds: m7_scene::world::grow(b, by), round: by, streets: Streets::default() };
        bricks.two.maps_in(n.bounds, |map| n.streets.add_all(map))?;
        *net = Some(n);
    }
    Ok(&net.as_ref().expect("read").streets)
}

/// The route of `m` on the streets of the region `of`, read as far round its lines as is needed.
fn route(net: &mut Option<Net>, of: (PathBuf, String), f: &S2Frame, m: Making) -> Result<Laid, String> {
    let at: Vec<P2> = m.race.lines().map(|c| Earth(*f).place(c.spot.at)).collect();
    let b = crate::road_course::bounds(&at);
    let mut laid: Option<Laid> = None;
    for by in ROUND {
        let now = lay(f, m.clone(), read_streets(net, &of, b, by)?);
        // (streets driven that do not lead there as far as is read: they may go farther round)
        if now.as_ref().is_ok_and(|(r, _)| !m.driven || r.ways == m.race.ways) {
            return Ok(now);
        }
        if laid.as_ref().is_none_or(|l| l.is_err() && now.is_ok()) {
            laid = Some(now);
        }
    }
    Ok(laid.expect("looked for once"))
}

impl CourseMap {
    /// Leaves what is in front: the editor, else the map.
    pub fn back(&mut self) {
        match self.race.on {
            true => self.leave_race(),
            false => self.open = false,
        }
    }

    fn leave_race(&mut self) {
        self.drop_race();
        self.race.on = false;
        // (the ground's own race again, at the next look)
        self.chart = None;
        self.look = u32::MAX - 1;
    }

    /// The map is opened, the editor with it if it was on: the course drawn is the race's.
    /// (After a try the editor is on, `note_try`.)
    pub(super) fn reopen_race(&mut self, sim: &Sim, runs: &mut crate::course_run::Runs) {
        use crate::course_run::{race_at_box, scene_held, Held};
        // (the try's card said what to do, and it is done)
        if std::mem::take(&mut self.race.card) {
            crate::course_run::end_card(runs);
        }
        self.race.answer = self.race.ended.take().map(|why| (why, false));
        self.race.here = race_at_box(runs).map(|l| l.race.id.clone());
        self.race.running = scene_held(runs) == Some(Held::Run);
        if std::mem::take(&mut self.race.on) {
            self.open_race(sim);
        }
    }

    /// The map closes: a thing in the hand goes back to where it was.
    pub(super) fn drop_race(&mut self) {
        let r = &mut self.race;
        if let Some(h) = r.hold.take() {
            r.draft = h.base;
            r.changed();
        }
        (r.naming, r.typing, r.chosen) = (None, false, None);
    }

    /// Closes the map to try the race (`apply_open` puts the car in its box); one saved is driven as itself.
    fn try_race(&mut self) {
        if self.race.draft.is_saved() {
            let all = crate::races::races();
            self.race.going = all.iter().find(|l| Some(&l.race.id) == self.race.draft.from.as_ref()).map(|l| l.entry());
            self.open = false;
            return;
        }
        match self.race.whole(self.chart.as_ref(), "the race being made", ID) {
            Ok(l) => {
                self.race.trying = Some(l);
                self.open = false;
            }
            Err(why) => self.answer(why, false),
        }
    }

    /// Over the line `m`, which is chosen.
    fn go_to_mark(&mut self, m: Mark, e: &Earth) {
        self.race.chosen = Some(m);
        let (at, dir) = e.local(&self.race.draft.spot(m));
        self.goto_spot(super::Where::At(at, Some(dir)));
    }

    /// Opens the race `id` of the list, the camera over its start; the car stays where it is.
    fn open_listed(&mut self, id: &str, e: &Earth) {
        self.race.open_listed(id);
        if self.race.draft.start {
            self.go_to_mark(Mark::Start, e);
        }
    }

    /// Says it at the buttons.
    fn answer(&mut self, said: String, good: bool) {
        bevy::log::info!("race editor: {said}");
        self.race.answer = Some((said, good));
    }

    fn save_race(&mut self) {
        // (what is said next names keys: they are not to be typed into the name)
        self.race.out_of_name = true;
        match self.race.save(self.chart.as_ref()) {
            Ok(said) => self.answer(said, true),
            Err(why) => self.answer(why, false),
        }
    }

    /// Opens the editor with the race kept, or (nothing of that one to be lost) with the race in whose start
    /// box the car stands; or leaves it.
    fn toggle_race(&mut self, sim: &Sim) {
        if self.race.on {
            self.leave_race();
            return;
        }
        if sim.world.is_none() {
            self.tell("a race is made on the roads, not on the lot");
            return;
        }
        if cfg!(target_arch = "wasm32") {
            self.tell("a browser has no folder for races: they are made in the game itself");
            return;
        }
        self.open_race(sim);
        if self.race.on && (self.race.draft.is_empty() || self.race.draft.is_saved()) {
            self.race.open_here();
        }
    }

    /// Puts the editor on, with the draft of the region open; not on the lot.
    fn open_race(&mut self, sim: &Sim) {
        let Some(w) = &sim.world else { return };
        match self.race.read_kept(&w.area) {
            Ok(None) => {}
            Ok(Some(said)) => self.tell(said),
            Err(e) => return self.problem(e),
        }
        self.race.on = true;
        self.chart = None;
        self.race.found = u64::MAX;
    }

    /// The editor's keys, and its route. (`hands`: no text box has the keys, no picture is taken; `there`: no
    /// picture is taken.)
    pub(super) fn step_race(&mut self, sim: &Sim, keys: &ButtonInput<KeyCode>, hands: bool, there: bool) {
        let naming = self.race.in_name && self.go.is_none();
        let pressed = |f| hands && !cmd_held(keys) && bindings::keyboard().fixed_pressed(keys, f);
        if pressed(Function::MapRace) {
            self.toggle_race(sim);
        }
        let r = &mut self.race;
        if !r.on {
            return;
        }
        let Some(w) = &sim.world else { return };
        r.look_up(w);
        if r.hold.is_none() {
            for (t, f, _) in TOOLS {
                if pressed(f) {
                    r.tool = t;
                }
            }
            if hands && bindings::keyboard().fixed_pressed(keys, Function::MapUndo) {
                r.undo();
            }
            if pressed(Function::MapRemove) {
                if let Some(m) = r.chosen.take() {
                    r.change(|d| d.remove(m));
                }
            }
            if let Some(m) = r.chosen.filter(|m| !matches!(m, Mark::Cone(_)) && pressed(Function::Accept)) {
                r.naming = Some((r.draft.name(m).to_string(), true));
            }
        }
        let tries = r.hold.is_none() && pressed(Function::MapTry);
        // (it types nothing: also with the cursor still in the race's name)
        let saves = r.hold.is_none() && (hands || there && naming) && bindings::keyboard().fixed_pressed(keys, Function::MapSave);
        if let Some(chart) = r.find_route(w) {
            self.chart = chart;
            // (what was said of its way is over)
            self.race.answer.take_if(|a| a.0 == FINDING || a.0.starts_with(NO_WAY));
        }
        if tries {
            self.try_race();
        }
        if saves {
            self.save_race();
        }
    }

    /// Puts down the points of `M7_COURSE_MAP_RACE`, one at a time; whether some are left, or a route is
    /// being found.
    pub(super) fn script_race(&mut self, sim: &Sim) -> bool {
        let Some(w) = sim.world.as_ref().filter(|_| !self.race.script.is_empty()) else {
            return self.race.on && !self.race.settled();
        };
        if !self.race.on {
            self.toggle_race(sim);
            self.race.change(|d| *d = Draft::default());
        }
        let (p, to) = self.race.script.remove(0);
        let last = self.race.script.iter().all(|s| s.1.is_some());
        let tool = match (to, self.race.draft.start) {
            (Some(_), _) => Tool::Cones,
            (_, false) => Tool::Start,
            _ if last => Tool::Finish,
            _ => Tool::Split,
        };
        let e = Earth(w.frame);
        let h = self.eye.heading();
        self.race.change(|d| {
            Editor::apply(d, None, sim, &e, [h.x, h.z], Does::Put(tool), e.place(p), to.map(|p| e.place(p)));
        });
        self.race.tool = tool.then(&self.race.draft);
        true
    }

    /// `M7_COURSE_MAP_THEN`: `name:WORDS`, `open:ID`, `try`, `save`, `finish`, `finish:MISSED`, `map`, with commas.
    pub(super) fn read_race_steps(&mut self, v: &str) -> Result<(), String> {
        let step = |s: &str| match s.trim().split_once(':').unwrap_or((s.trim(), "")) {
            ("name", n) => Ok(Then::Name(n.into())),
            ("open", id) => Ok(Then::Open(id.into())),
            ("try", "") => Ok(Then::Try),
            ("save", "") => Ok(Then::Save),
            ("map", "") => Ok(Then::Map),
            ("finish", "") => Ok(Then::Finish(0)),
            ("finish", n) => n.parse().map(Then::Finish).map_err(|e| format!("{s}: {e}")),
            _ => Err(format!("\"{s}\" is not name:WORDS, open:ID, try, finish, finish:MISSED, map or save")),
        };
        self.race.steps = v.split(',').map(step).collect::<Result<_, _>>()?;
        Ok(())
    }

    /// Does the next of those steps, once the race is put down and its way found.
    fn next_step(&mut self, runs: &mut crate::course_run::Runs, sim: &mut Sim) {
        let r = &mut self.race;
        if r.steps.is_empty() || !r.script.is_empty() || !r.on || r.over.is_some() || self.open && !r.settled() {
            return;
        }
        r.since += 1;
        if r.since < THEN_FRAMES {
            return;
        }
        let step = r.steps.pop_front().expect("one there is");
        r.since = 0;
        match &step {
            Then::Name(n) => r.change(|d| d.race.name.clone_from(n)),
            Then::Open(id) => {
                let Some(w) = &sim.world else { return };
                self.open_listed(id, &Earth(w.frame));
            }
            Then::Try => self.try_race(),
            Then::Save => self.save_race(),
            Then::Map => self.asked = true,
            Then::Finish(missed) => {
                if !crate::course_run::finish_made(runs, sim, *missed) {
                    r.steps.push_front(step);
                    return;
                }
            }
        }
        bevy::log::info!("race editor: {step:?} done");
    }

    pub(super) fn read_race_script(&mut self, v: &str) -> Result<(), String> {
        let point = |s: &str| {
            let p: Option<Vec<f64>> = s.split(',').map(|x| x.trim().parse().ok()).collect();
            match p.as_deref() {
                Some([a, b]) => Ok(([*a, *b], None)),
                Some([a, b, c, d]) => Ok(([*a, *b], Some([*c, *d]))),
                _ => Err(format!("\"{s}\" is not LAT,LON or LAT,LON,LAT,LON")),
            }
        };
        self.race.script = v.split(';').map(point).collect::<Result<_, _>>()?;
        Ok(())
    }
}

impl Editor {
    /// The map closed. A race to be tried is one like the others from now on, its box, its lines and its cones
    /// with it, and the car is put in its box; with none to be tried, the last one tried goes, unless a run
    /// or its result would go with it: a start box is again the one of the race that is there.
    /// `Err`: what the player is told, of a try that is not to be or that is waited for.
    pub(super) fn closed(&mut self, runs: &mut crate::course_run::Runs, sim: &mut Sim, now: f64) -> Result<(), String> {
        let itself = self.going.take();
        if let Some(e) = itself {
            end_try();
            return self.put_in_box(e, runs, sim, now);
        }
        let Some(l) = self.trying.take() else {
            if crate::course_run::scene_held(runs).is_none() {
                end_try();
            }
            return Ok(());
        };
        let e = l.entry();
        crate::races::take_in(ID, Some(l));
        crate::challenge_list::file_moved();
        self.put_in_box(e, runs, sim, now)
    }

    /// Puts the car in the box of the race `e`, once it is on its road.
    fn put_in_box(&mut self, e: crate::challenge_list::Entry, runs: &mut crate::course_run::Runs, sim: &mut Sim, now: f64) -> Result<(), String> {
        // (The race of an earlier try may still stand on the road: this one is there once it was found itself.)
        if online(sim) && !stands(runs, sim, &e.id) {
            self.waiting = Some(Waiting { e, until: now + WAIT_BOX, scene: sim.scene_gen, at: sim.ground_place() });
            return Err("the race is being put on the road: you are taken to its start in a moment".into());
        }
        crate::course_run::go(runs, sim, &e)
    }

    /// Goes to the box waited for, once it is there; `Err`: it did not come.
    fn go_on(&mut self, runs: &mut crate::course_run::Runs, sim: &mut Sim, now: f64) -> Result<(), String> {
        let Some(w) = self.waiting.take() else { return Ok(()) };
        let p = sim.ground_place();
        if sim.scene_gen != w.scene || (p[0] - w.at[0]).hypot(p[1] - w.at[1]) > GONE || crate::course_run::scene_held(runs).is_some() {
            return Err("not taken to the start: the car has gone on".into());
        }
        if !stands(runs, sim, &w.e.id) && now < w.until {
            self.waiting = Some(w);
            return Ok(());
        }
        crate::course_run::go(runs, sim, &w.e)
    }
}

fn online(sim: &Sim) -> bool {
    sim.world.as_ref().is_some_and(|w| crate::world_fetch::is_fetched(&w.root))
}

/// Whether the race `id`, as it is now, was found on the ground open and stands on its road.
fn stands(runs: &crate::course_run::Runs, sim: &Sim, id: &str) -> bool {
    let all = sim.world.as_ref().map_or(Vec::new(), |w| crate::road_course::for_world(w));
    let made = all.iter().find(|r| r.place.key() == id);
    made.is_some_and(|m| runs.races.iter().any(|r| Arc::ptr_eq(r, m)))
}

/// A race tried is no longer one of those there are.
fn end_try() {
    if crate::races::races().iter().any(|l| l.race.id == ID) {
        crate::races::take_in(ID, None);
        crate::challenge_list::file_moved();
    }
}

/// A try finished on the road, and its streets found: also with the map closed.
pub(super) fn note_try(mut map: ResMut<CourseMap>, mut runs: ResMut<crate::course_run::Runs>, mut sim: ResMut<crate::SimRes>, mut ui: ResMut<crate::toasts::Toasts>, time: Res<Time>) {
    map.next_step(&mut runs, &mut sim.0);
    // (its card went with it)
    map.race.card &= crate::course_run::try_in_hand(&runs);
    if map.race.waiting.is_some() {
        // (opened again meanwhile: the player is there)
        if map.open {
            map.race.waiting = None;
        } else if let Err(why) = map.race.go_on(&mut runs, &mut sim.0, time.elapsed_secs_f64()) {
            ui.toast(why, time.elapsed_secs_f64() + super::PROBLEM_S);
        }
        return;
    }
    // (another race was gone to)
    if !map.open && crate::course_run::left_for_another(&runs, &sim.0, ID) {
        end_try();
    }
    if let Some(t) = runs.tried.take() {
        map.race.over = Some(t);
        // (the next step is there: the map opens on it)
        map.race.on = true;
    }
    let Some(w) = &sim.0.world else { return };
    let open = map.open;
    map.race.show_end(w, &mut runs, open);
}

impl Editor {
    /// The card of the try just finished, once how it ended is known; on the map the panel says the next step.
    fn show_end(&mut self, w: &crate::world_store::World, runs: &mut crate::course_run::Runs, open: bool) {
        let Some(t) = self.over.take() else { return };
        let Some(end) = self.end_of(w, &t) else {
            self.over = Some(t);
            return;
        };
        bevy::log::info!("race editor: the try is over: {end:?}");
        self.ended = match &end {
            TryEnd::Again(why) => Some(format!("The try does not count: {why}.")),
            _ => None,
        };
        if open {
            self.answer = self.ended.take().map(|why| (why, false));
            return;
        }
        // (another run is begun already: the streets are the race's, and its card would lie over that one)
        if !crate::course_run::try_in_hand(runs) {
            return;
        }
        let keys = results::TryKeys {
            map: runs.map_key.clone(),
            restart: runs.restart_key.clone(),
            save: fixed_first(Function::MapSave),
            try_it: fixed_first(Function::MapTry),
            pad: runs.pad,
        };
        let name = if self.draft.race.name.trim().is_empty() { "new race" } else { &self.draft.race.name };
        runs.hud.push(crate::course_run::HudEvent::Try(results::try_card(name, t.time, &end, &keys)));
        self.card = true;
    }
}

/// The editor over the map's view: the race's lines and cones, the hand, the panel and the tools.
/// `ppp`: the view's pixels to a point; `catcher`: the view, for what goes down on it and on nothing over it.
pub(super) fn ui(ui: &mut egui::Ui, map: &mut CourseMap, sim: &Sim, view: &View, lens: &draw::Lens, ppp: f32, painter: &egui::Painter, catcher: &egui::Response) {
    let Some(w) = &sim.world else { return };
    let e = Earth(w.frame);
    let ctx = ui.ctx().clone();
    let floor = map.floor;
    let foot = |p: P2| [p[0], surface(sim, p[0], p[1], f64::INFINITY).unwrap_or(floor), p[1]];
    let ground = |p: Pos2| match meets(sim, view, [(p.x * ppp) as f64, (p.y * ppp) as f64]) {
        Meets::Ground(g) => Ok([g[0], g[2]]),
        none => Err(none.why()),
    };

    // What is there, and where it is on the screen.
    let d = &map.race.draft;
    let eye = [map.eye.pos.x, map.eye.pos.z];
    let near = |p: &P2| (p[0] - eye[0]).hypot(p[1] - eye[1]) < CONES;
    let mut marks: Vec<(Mark, [f64; 3])> = d.lines().into_iter().map(|m| (m, foot(e.place(d.spot(m).at)))).collect();
    let cones = d.race.cones.iter().enumerate().map(|(i, c)| (i, e.place(*c))).filter(|c| near(&c.1));
    marks.extend(cones.map(|(i, p)| (Mark::Cone(i), foot(p))));
    let seen: Vec<(Mark, Pos2)> = marks.iter().filter_map(|(m, p)| Some((*m, lens.point(*p)?))).collect();

    // The hand.
    let (pos, down, released) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_pressed(), i.pointer.primary_released() || !i.pointer.primary_down()));
    // (a click on the row at the foot takes that tool, and puts nothing on the ground behind it)
    let row = map.race.row.take().filter(|_| map.race.hold.is_none());
    let on_row = pos.zip(row).filter(|(p, row)| down && row.0.contains(*p));
    if let Some((p, (_, each))) = &on_row {
        if let Some((_, t)) = each.iter().zip(TOOLS).find(|(r, _)| r.contains(*p)) {
            map.race.tool = t.0;
        }
    }
    // (nor does one on the box of where to go)
    let free = on_row.is_none() && map.go.is_none();
    if let Some(p) = pos.filter(|p| down && free && catcher.contains_pointer() && !map.race.panel.is_some_and(|r| r.contains(*p)) && map.race.hold.is_none() && !map.shooting()) {
        map.race.naming = None;
        let taken = seen.iter().map(|(m, q)| (*m, q.distance(p))).filter(|t| t.1 <= HOLD).min_by(|a, b| a.1.total_cmp(&b.1));
        match ground(p) {
            Ok(at) => {
                let does = taken.map_or(Does::Put(map.race.tool), |t| Does::Move(t.0));
                map.race.hold = Some(Hold { base: map.race.draft.clone(), does, from: p, at, dragged: false });
            }
            Err(why) => map.tell(format!("{why}: nothing put there")),
        }
    }
    // (the pointer out of the window: the thing stays in the hand)
    if let Some((p, mut h)) = pos.and_then(|p| Some((p, map.race.hold.take()?))) {
        h.dragged |= p.distance(h.from) > DRAG;
        let now = h.dragged.then(|| ground(p).ok()).flatten();
        let look = map.eye.heading();
        let mut d = h.base.clone();
        let chosen = Editor::apply(&mut d, map.chart.as_ref(), sim, &e, [look.x, look.z], h.does, h.at, now);
        if d != map.race.draft {
            // (the headings the route gave are the draft's own while nothing moves)
            map.race.draft = d;
            map.race.changed();
        }
        map.race.chosen = chosen;
        if released {
            map.race.step_from(h.base);
            if let Does::Put(tool) = h.does {
                map.race.tool = tool.then(&map.race.draft);
            }
        } else {
            map.race.hold = Some(h);
        }
    }

    // The race on the ground.
    let r = &map.race;
    for m in r.draft.lines() {
        let c = r.draft.cross(m).unwrap();
        let (p, dir) = e.local(&c.spot);
        let at = |along: f64, off: f64| foot([p[0] + along * dir[0] - off * dir[1], p[1] + along * dir[1] + off * dir[0]]);
        let half = 0.5 * c.width;
        let line: Vec<[f64; 3]> = (-4..=4).map(|i| at(0.0, half * i as f64 / 4.0)).collect();
        let (color, width) = match m {
            Mark::Start => (draw::GREEN, 4.0),
            Mark::Finish => (draw::WHITE, 5.0),
            _ => (draw::WHITE, 3.0),
        };
        let width = if r.chosen == Some(m) { width + 2.0 } else { width };
        draw::stroke(painter, lens, &line, width, color);
        // (an arrow the way it is crossed)
        draw::stroke(painter, lens, &[at(-1.0, -2.5), at(2.5, 0.0), at(-1.0, 2.5)], 3.0, color);
        if m == Mark::Start {
            let (q, f) = e.local(&r.draft.race.box_at);
            let h = 0.5 * crate::road_course::BOX_SIDE;
            let corner = |a: f64, b: f64| foot([q[0] + a * f[0] - b * f[1], q[1] + a * f[1] + b * f[0]]);
            let square = [corner(h, h), corner(h, -h), corner(-h, -h), corner(-h, h), corner(h, h)];
            draw::stroke(painter, lens, &square, width, color);
        }
        draw::words(painter, lens, &line, r.draft.name(m), color);
    }
    for (m, p) in seen.iter().filter(|(m, p)| matches!(m, Mark::Cone(_)) && lens.rect.contains(*p)) {
        draw::cone(painter, *p);
        if r.chosen == Some(*m) {
            painter.circle_stroke(*p - vec2(0.0, 5.0), 13.0, egui::Stroke::new(2.0, draw::WHITE));
        }
    }

    panel(ui, map, &e, lens.rect);
    map.race.typing = ctx.text_edit_focused();
}

/// A line's name in the list, at the left of its row; whether it was clicked.
fn row_button(ui: &mut egui::Ui, on: bool, name: &str) -> bool {
    let row = egui::Layout::left_to_right(egui::Align::Center);
    let shown = ui.allocate_ui_with_layout(vec2(200.0, 20.0), row, |ui| {
        ui.set_min_width(200.0);
        ui.add(egui::Button::selectable(on, name).truncate()).clicked()
    });
    shown.inner
}

/// A race in the list of those here: its name, its kilometres, and what a click does or how it is; whether it
/// was clicked. (`on`: in hand.)
fn race_row(ui: &mut egui::Ui, on: bool, name: &str, long: Option<f64>, what: &str) -> bool {
    let row = egui::Layout::left_to_right(egui::Align::Center);
    let shown = ui.allocate_ui_with_layout(vec2(WIDE - 24.0, 20.0), row, |ui| {
        let clicked = ui
            .allocate_ui_with_layout(vec2(158.0, 20.0), row, |ui| {
                ui.set_min_width(158.0);
                ui.add(egui::Button::selectable(on, name).truncate()).on_hover_text(name).clicked()
            })
            .inner;
        ui.colored_label(DIM, long.map_or("    -".into(), |m| format!("{:5.2}", m / 1000.0)));
        let color = match what {
            "not saved" => WARN,
            "in hand" => DONE,
            _ => LIGHT,
        };
        clicked | ui.add(egui::Label::new(egui::RichText::new(what).color(color)).sense(egui::Sense::click())).clicked()
    });
    shown.inner
}

/// A row of the panel's lists, and the most the list of races takes [pt] (choices: five of them, so that a
/// race's own lines keep room in a window 720 high).
const ROW_H: f32 = 23.0;
const RACES_H: f32 = 5.0 * ROW_H;

/// The race in words at the right of the view: its name, its lines with their kilometres, its cones.
fn panel(ui: &mut egui::Ui, map: &mut CourseMap, e: &Earth, view: Rect) {
    let frame = Rect::from_min_size(pos2(view.right() - WIDE - 12.0, view.top() + 12.0), vec2(WIDE, view.height() - 90.0));
    let stops = map.chart.as_ref().map(Chart::stops);
    let (mut go, mut rename, mut round, mut tries, mut saves) = (None, None, None, false, false);
    let mut open = None;
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(frame).layout(egui::Layout::top_down(egui::Align::Min)));
    let shown = egui::Frame::new().fill(crate::help::PANEL).corner_radius(6.0).inner_margin(12.0).show(&mut ui, |ui| {
        ui.set_width(WIDE - 24.0);
        let r = &mut map.race;
        ui.horizontal(|ui| {
            ui.colored_label(crate::run_hud::GOLD, "RACE");
            let before = r.draft.clone();
            let te = ui.add(egui::TextEdit::singleline(&mut r.draft.race.name).id(egui::Id::new("race_name")).hint_text("its name").desired_width(f32::INFINITY));
            if std::mem::take(&mut r.out_of_name) {
                te.surrender_focus();
            }
            r.in_name = te.has_focus();
            if te.changed() {
                // (the whole name is one step: the one before the first letter of it)
                if !r.typing_name {
                    r.undo.push(before);
                }
                r.typing_name = true;
                r.answer = None;
                r.keep();
            }
            if te.lost_focus() && std::mem::take(&mut r.typing_name) {
                r.draft.race.name = crate::notes::one_line(&r.draft.race.name);
                r.keep();
            }
        });
        ui.add_space(4.0);
        let lines = r.draft.lines();
        if lines.is_empty() {
            ui.colored_label(DIM, "Click the road where it starts.");
        }
        let races = RACES_H.min(ROW_H * (r.listed.len() + 1) as f32) + ROW_H;
        egui::ScrollArea::vertical().max_height((frame.height() - 380.0 - races).max(3.0 * ROW_H)).show(ui, |ui| {
            for (i, m) in lines.iter().enumerate() {
                let on = r.chosen == Some(*m);
                ui.horizontal(|ui| {
                    let color = if *m == Mark::Start { draw::GREEN } else { draw::WHITE };
                    let (dot, _) = ui.allocate_exact_size(vec2(12.0, 20.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), if matches!(m, Mark::Split(_)) { 3.5 } else { 5.5 }, color);
                    if let Some((buf, focus)) = r.naming.as_mut().filter(|_| on) {
                        let te = ui.add(egui::TextEdit::singleline(buf).id(egui::Id::new("race_line_name")).desired_width(200.0));
                        if std::mem::take(focus) {
                            te.request_focus();
                        } else if te.lost_focus() {
                            // (Esc leaves it as it was)
                            let esc = ui.input(|i| crate::panel_keys::fixed_typed(i, Function::Back));
                            rename = Some((*m, (!esc).then(|| crate::notes::one_line(buf))));
                        }
                    } else if row_button(ui, on, r.draft.name(*m)) {
                        go = Some(*m);
                    }
                    let km = stops.as_ref().and_then(|s| s.get(i)).map_or("-".into(), |m| format!("{:.2}", m / 1000.0));
                    ui.colored_label(DIM, km);
                    if on && ui.small_button("turn").on_hover_text("the other way round").clicked() {
                        round = Some(*m);
                    }
                });
            }
        });
        ui.add_space(4.0);
        ui.colored_label(DIM, format!("Cones     {}", r.draft.race.cones.len()));
        let (streets, color) = match r.draft.is_driven() {
            true => ("driven", LIGHT),
            false => ("after your first finish", crate::run_hud::GOLD),
        };
        ui.horizontal(|ui| {
            ui.colored_label(DIM, "Streets  ");
            ui.colored_label(color, streets);
        });
        // (once: not when the answer to a button says it)
        let said = r.answer.as_ref().is_some_and(|a| a.0.starts_with(NO_WAY));
        if let Some(s) = r.stuck.as_ref().filter(|_| !said) {
            ui.colored_label(WARN, r.no_way(s));
        }
        ui.add_space(6.0);
        let (at, next) = r.next();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (i, step) in ["MAKE", "TRY", "SAVE", "RACE"].into_iter().enumerate() {
                if i > 0 {
                    ui.colored_label(DIM, ">");
                }
                let color = match i.cmp(&at) {
                    std::cmp::Ordering::Less => DONE,
                    std::cmp::Ordering::Equal => crate::run_hud::GOLD,
                    std::cmp::Ordering::Greater => DIM,
                };
                ui.colored_label(color, step);
            }
        });
        ui.colored_label(LIGHT, next);
        ui.add_space(4.0);
        // (the next step's button stands out)
        let button = |words: String, next: bool| match next {
            true => egui::Button::new(egui::RichText::new(words).color(crate::run_hud::ON_GOLD).strong()).fill(crate::run_hud::GOLD),
            false => egui::Button::new(words),
        };
        ui.horizontal(|ui| {
            let saved = r.draft.is_saved();
            let words = if saved { "Drive it" } else { "Try it" };
            tries = ui.add(button(format!("{}  {words}", fixed_first(Function::MapTry)), at == 1 || at == 3)).clicked();
            let words = if saved { "Saved".into() } else { format!("{}  Save", fixed_first(Function::MapSave)) };
            // (pressed too early it says why)
            saves = ui.add_enabled(!saved, button(words, at == 2)).clicked();
            if ui.add_enabled(!r.draft.is_empty(), egui::Button::new("New race")).clicked() {
                r.begin(Draft::default());
            }
        });
        if let Some((said, good)) = &r.answer {
            ui.add_space(4.0);
            let color = if *good { DONE } else { WARN };
            egui::Frame::new().stroke(egui::Stroke::new(1.5, color)).corner_radius(4.0).inner_margin(8.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(egui::RichText::new(said).color(color).size(15.0)).wrap());
            });
            ui.add_space(4.0);
        }
        ui.add_space(6.0);
        ui.colored_label(crate::run_hud::GOLD, "RACES HERE");
        egui::ScrollArea::vertical().id_salt("races_here").max_height(RACES_H).show(ui, |ui| {
            // (one in hand that is none of these yet: the draft)
            let new = !r.draft.is_empty() && !r.listed.iter().any(|l| r.in_hand(&l.id));
            if new {
                let name = if r.draft.race.name.trim().is_empty() { "NEW RACE" } else { &r.draft.race.name };
                if race_row(ui, true, name, stops.as_ref().and_then(|s| s.last().copied()), "not saved") && r.draft.start {
                    go = Some(Mark::Start);
                }
            }
            for l in &r.listed {
                let on = r.in_hand(&l.id);
                let what = match (on, l.games) {
                    (true, _) if r.draft.is_saved() => "in hand",
                    (true, _) => "not saved",
                    (_, true) => "Open a copy",
                    _ => "Open",
                };
                if race_row(ui, on, &l.name, l.long, what) {
                    open = Some(l.id.clone());
                }
            }
        });
        ui.add_space(4.0);
        ui.colored_label(DIM, format!("click a line: go there; then\n  turn: the other way round\n  {}: its name\n  {}: take it away", fixed_first(Function::Accept), fixed_first(Function::MapRemove)));
    });
    map.race.panel = Some(shown.response.rect);
    if tries {
        map.try_race();
    }
    if saves {
        map.save_race();
    }
    if let Some(id) = open {
        map.open_listed(&id, e);
    }
    if let Some(m) = round {
        map.race.change(|d| d.turn_round(e, m));
    }
    if let Some((m, name)) = rename {
        map.race.naming = None;
        if let Some(name) = name {
            let mut why = Ok(());
            map.race.change(|d| why = d.set_name(m, &name));
            if let Err(why) = why {
                map.tell(why);
            }
        }
    }
    if let Some(m) = go {
        map.go_to_mark(m, e);
    }
}

/// The first line over the map, and the one that says what a click does.
pub(super) fn head(map: &CourseMap) -> [(String, Color32); 2] {
    let r = &map.race;
    let long = map.chart.as_ref().map_or(String::new(), |c| format!("  {:.2} km", c.course.length() / 1000.0));
    let name = if r.draft.race.name.is_empty() { "NEW RACE" } else { &r.draft.race.name };
    let next = match r.tool {
        Tool::Start => "a click puts the start on the road; drag to point it",
        Tool::Split => "a click puts a split across the road; drag to turn it",
        Tool::Finish => "a click puts the finish across the road; drag to turn it",
        Tool::Cones => "a click puts a cone, a drag a row of them",
    };
    [(format!("{name}{long}"), crate::run_hud::GOLD), (next.into(), LIGHT)]
}

/// The tools, in a row at the foot of the view, and the keys.
pub(super) fn foot(painter: &egui::Painter, at: Pos2, most: f32, map: &mut CourseMap) -> Rect {
    let mut words: Vec<(String, Color32)> = TOOLS
        .iter()
        .map(|(t, f, name)| (format!("{} {name}", fixed_first(*f)), if *t == map.race.tool { crate::run_hud::GOLD } else { LIGHT }))
        .collect();
    words.push((format!("{} undo", fixed_first(Function::MapUndo)), LIGHT));
    words.push(("drag a thing: move it".into(), DIM));
    words.push(("drag as you put a line: turn it".into(), DIM));
    words.push(("fly: as in the map".into(), DIM));
    words.push((format!("{} leave", fixed_first(Function::MapRace)), DIM));
    let (plate, mut each) = draw::row(painter, at, Align2::CENTER_BOTTOM, most, &words);
    each.truncate(TOOLS.len());
    map.race.row = Some((plate, each));
    plate
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A click beside a road puts a thing on it, along it; a hand's drag turns it; what is taken hold of
    /// moves; every one is a step undone by itself, and the draft kept in its file is the one there is.
    #[test]
    fn put_down_moved_and_undone() {
        let mut sim = crate::road_bricks_tests::in_world(crate::made_run::set(), None);
        let w = sim.world.clone().unwrap();
        let m = crate::made::middle(crate::made::cell());
        assert!(w.read_round([m[0], m[1] - 600.0], &mut sim.layout));
        let e = Earth(w.frame);
        let at = |x: f64, z: f64| [m[0] + x, m[1] + z];
        let file = std::env::temp_dir().join(format!("m7-race-draft-{}", std::process::id())).join("race-draft.json");
        let editor = || Editor { file: Some(file.clone()), ..Editor::default() };
        let mut r = editor();
        let hand = |r: &mut Editor, does, a: P2, b: Option<P2>| {
            r.change(|d| {
                Editor::apply(d, None, &sim, &e, [1.0, 0.0], does, a, b);
            });
        };
        hand(&mut r, Does::Put(Tool::Start), at(-300.0, -596.0), None);
        let (p, d) = e.local(&r.draft.race.box_at);
        assert!((p[1] - at(0.0, -600.0)[1]).abs() < 0.1 && (p[0] - at(-300.0, 0.0)[0]).abs() < 1.5, "{p:?}");
        assert!(d[0] > 0.999, "{d:?}");
        hand(&mut r, Does::Put(Tool::Split), at(200.0, -600.0), Some(at(180.0, -600.0)));
        assert!(e.local(&r.draft.spot(Mark::Split(0))).1[0] < -0.99 && r.draft.is_turned(Mark::Split(0)));
        hand(&mut r, Does::Move(Mark::Split(0)), at(200.0, -600.0), Some(at(260.0, -603.0)));
        let (p, d) = e.local(&r.draft.spot(Mark::Split(0)));
        assert!((p[0] - at(260.0, 0.0)[0]).abs() < 1.5 && d[0] < -0.99, "{p:?} {d:?}");
        hand(&mut r, Does::Put(Tool::Cones), at(0.0, -590.0), Some(at(0.0, -585.0)));
        assert_eq!(r.draft.race.cones.len(), 3);

        let mut again = editor();
        again.read_kept("a").unwrap();
        assert_eq!(again.draft, r.draft);
        for lines in [2, 2, 1, 0] {
            r.undo();
            assert_eq!((r.draft.lines().len(), r.draft.race.cones.len()), (lines, 0));
        }
        assert!(r.draft.is_empty());
        r.undo();
        std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    /// Waits for what the editor finds beside the game.
    fn wait<T>(mut what: impl FnMut() -> Option<T>) -> T {
        for _ in 0..2000 {
            if let Some(t) = what() {
                return t;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("not found in ten seconds");
    }

    /// A race made is tried like any other: from its box over its lines to its finish. Its time is no record,
    /// and the streets driven are the race's from then on, until a line of it moves.
    #[test]
    fn a_race_made_is_tried() {
        use crate::course_run::{self, Runs};
        let _ = crate::made_run::road();
        let mut sim = crate::road_bricks_tests::in_world(crate::made_run::set(), None);
        let mut runs = Runs::for_tests();
        let w = sim.world.clone().unwrap();
        let e = Earth(w.frame);
        let m = crate::made::middle(crate::made::cell());
        let at = |x: f64, z: f64| [m[0] + x, m[1] + z];
        let dir = std::env::temp_dir().join(format!("m7-race-try-{}", std::process::id()));
        let mut r = Editor { file: Some(dir.join("race-draft.json")), ..Editor::default() };
        assert!(r.whole(None, "a", ID).is_err());
        r.change(|d| {
            d.put_start(&e, at(-300.0, -600.0), [1.0, 0.0], false);
            d.put_split(0, e.spot(at(0.0, -600.0), [1.0, 0.0]), false);
            d.put_finish(e.spot(at(300.0, -600.0), [1.0, 0.0]), false);
        });
        assert!(r.whole(None, "a", ID).unwrap_err().contains("being found"));
        let chart = wait(|| r.find_route(&w)).expect("a way");
        let l = r.whole(Some(&chart), "the race being made", ID).unwrap();
        assert!(!r.draft.is_driven());
        r.trying = Some(l);
        r.closed(&mut runs, &mut sim, 0.0).unwrap();
        crate::lot_brick::settle(&mut sim);
        let mut t = sim.ticks as f64 * crate::sim::DT;
        let mut drive = |runs: &mut Runs, sim: &mut crate::sim::Sim, to: f64| {
            // (the run in the box is seen at a tick of its own)
            t += 0.05;
            sim.ticks = (t / crate::sim::DT).round() as u64;
            course_run::step(runs, sim, false);
            course_run::arm_here(runs, sim);
            let mut x = -300.0;
            while x < to {
                let p = at(x, -598.0);
                if (x as i64) % 100 == 0 {
                    assert!(w.read_round(p, &mut sim.layout));
                }
                sim.cars[0].car.set_pose(m7_physics::nalgebra::Vector3::new(p[0], 30.5, p[1]), m7_physics::nalgebra::UnitQuaternion::identity());
                t += 0.05;
                sim.ticks = (t / crate::sim::DT).round() as u64;
                course_run::step(runs, sim, false);
                x += 1.0;
            }
        };
        drive(&mut runs, &mut sim, 200.0);
        assert_eq!(runs.race().unwrap().place.key(), ID);
        assert_eq!(runs.run.as_ref().map(|r| r.1.phase), Some(crate::courses::Phase::Running));
        assert!(runs.tried.is_none(), "not finished yet");
        course_run::go(&mut runs, &mut sim, &crate::races::races().iter().find(|l| l.race.id == ID).unwrap().entry()).unwrap();
        crate::lot_brick::settle(&mut sim);
        assert!(runs.tried.is_none(), "a try left changes nothing");
        drive(&mut runs, &mut sim, 330.0);
        let t = runs.tried.take().expect("a finished try");
        assert!(runs.records.runs.is_empty(), "a try is no record");
        assert!(runs.finished.is_none(), "nor a ghost");
        // Missed a split, it does not count; changed since, neither: the race is as it was, still to be driven.
        let missed = Tried { missed: 1, ..t.clone() };
        assert!(matches!(r.end_of(&w, &missed), Some(TryEnd::Again(why)) if why.contains("1 split missed")));
        let other = Tried { version: "another".into(), ..t.clone() };
        assert_eq!(r.end_of(&w, &other), Some(TryEnd::Changed));
        assert!(r.save(Some(&chart)).unwrap_err().contains("T starts the try"));
        assert_eq!(r.next().0, 1);
        // The card comes once its streets are found, and says the next step; the map opened takes it away.
        r.over = Some(t.clone());
        runs.hud.clear();
        wait(|| {
            r.show_end(&w, &mut runs, false);
            r.over.is_none().then_some(())
        });
        let [course_run::HudEvent::Try(card)] = &runs.hud[..] else { panic!("{:?}", runs.hud) };
        let words = card.iter().map(|l| l.left.clone()).collect::<Vec<_>>().join("\n");
        assert!(words.contains("NOW SAVE IT") && words.contains("back to your race") && words.contains("give it a name"), "{words}");
        assert!(r.draft.is_driven() && r.draft.race.ways == [1] && r.card, "{:?}", r.draft.race.ways);
        assert_eq!(r.next().0, 2);
        // The finish taken away since: not this race.
        let whole = r.draft.clone();
        r.draft.finish = false;
        assert_eq!(r.end_of(&w, &t), Some(TryEnd::Changed));
        r.draft = whole;
        // Another run begun before the streets were in: no card over it.
        let run = runs.run.take();
        (r.over, r.card) = (Some(t.clone()), false);
        runs.hud.clear();
        r.show_end(&w, &mut runs, false);
        assert!(r.over.is_none() && runs.hud.is_empty() && !r.card);
        runs.run = run;
        // Driven again it is a race to be saved all the same, a split missed or not.
        assert_eq!(r.end_of(&w, &missed), Some(TryEnd::Counts { named: false, short: false }));
        // (what the undone race had is as it was; the one driven stays driven)
        r.change(|d| d.set_spot(Mark::Finish, e.spot(at(400.0, -600.0), [1.0, 0.0]), false));
        assert!(!r.draft.is_driven());
        r.undo();
        assert!(r.draft.is_driven());

        // Saved: a file of the player's, a race among the others, and no longer one being made.
        let chart = wait(|| r.find_route(&w)).expect("a way");
        assert!(r.save(Some(&chart)).unwrap_err().contains("name"));
        r.change(|d| d.race.name = "Giro d'Època (Try)".into());
        assert!(!r.draft.is_saved());
        let chart = wait(|| r.find_route(&w)).unwrap_or(chart);
        r.save(Some(&chart)).unwrap();
        let file = crate::challenge_file::user_file("giro-d-epoca-try");
        let text = std::fs::read_to_string(&file).unwrap();
        let ids = || crate::races::races().iter().map(|l| l.race.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(), ["borgo-porto", "giro-d-epoca-try"]);
        assert!(r.draft.is_saved() && r.draft.own);
        only_points_and_numbers(&text, 3 + 2, &["Giro d'Època (Try)", "Start", "Split 1", "Finish"]);
        // Changed, it is the same race of another version, which is driven again before it is saved.
        let version = |text: &str| crate::race_file::read("a", text).unwrap().version;
        r.change(|d| d.set_spot(Mark::Finish, e.spot(at(350.0, -600.0), [1.0, 0.0]), false));
        let chart = wait(|| r.find_route(&w)).unwrap();
        assert!(r.save(Some(&chart)).unwrap_err().contains("drive it"));
        r.draft.now_driven();
        r.save(Some(&chart)).unwrap();
        let now = std::fs::read_to_string(&file).unwrap();
        assert_ne!(version(&now), version(&text));
        assert_eq!(ids().len(), 2);
        // Its steps before are steps of the same race.
        r.undo();
        assert!(r.draft.own && r.draft.from.as_deref() == Some("giro-d-epoca-try"));
        // Another of the same name is another race.
        assert_eq!(crate::races::new_id("giro d'epoca try"), "giro-d-epoca-try-2");
        // Opened in its start box it is that race; a race of the game's is a copy.
        r.begin(Draft::default());
        r.here = Some("giro-d-epoca-try".into());
        r.open_here();
        assert!(r.draft.is_saved() && r.other_here().is_none());
        assert_eq!(r.next().0, 3);
        // The list: the player's own before the game's or by name, the one in hand marked, the try not in it.
        r.listed_of = None;
        r.look_up(&w);
        let names = |r: &Editor| r.listed.iter().map(|l| (l.id.clone(), r.in_hand(&l.id))).collect::<Vec<_>>();
        assert_eq!(names(&r), [("borgo-porto".to_string(), false), ("giro-d-epoca-try".to_string(), true)]);
        assert!(r.listed.iter().all(|l| l.long.is_some_and(|m| m > 100.0)));
        let steps = r.undo.len();
        r.open_listed("giro-d-epoca-try");
        assert_eq!(r.undo.len(), steps, "in hand already");
        r.open_listed("borgo-porto");
        assert!(r.in_hand("borgo-porto") && r.answer.is_none(), "the one before is saved: nothing to say");
        r.change(|d| d.race.name = "Changed".into());
        r.open_listed("borgo-porto");
        assert!(r.draft.race.name == "Changed" && r.answer.is_none(), "the one in hand keeps its changes");
        r.open_listed("giro-d-epoca-try");
        assert!(r.answer.as_ref().is_some_and(|a| a.0.starts_with("Changed is not saved")));
        r.undo();
        assert_eq!(r.draft.race.name, "Changed");
        r.open_listed("giro-d-epoca-try");
        assert!(r.draft.is_saved());
        // Driven as itself then, its times count: no try is left.
        r.going = Some(crate::races::races().iter().find(|l| l.race.id == "giro-d-epoca-try").unwrap().entry());
        r.closed(&mut runs, &mut sim, 0.0).unwrap();
        course_run::step_build(&mut runs, &sim);
        assert_eq!(runs.race().unwrap().place.key(), "giro-d-epoca-try");
        assert!(runs.races.iter().all(|r| r.place.key() != ID));
        // The try ends as the map closes, and the other races are the ones found before.
        r.running = false;
        let l = r.draft.whole("a try", ID, 600.0).unwrap();
        r.trying = Some(l);
        r.closed(&mut runs, &mut sim, 0.0).unwrap();
        course_run::step_build(&mut runs, &sim);
        let found = runs.races.clone();
        assert_eq!(found.len(), 3);
        r.closed(&mut runs, &mut sim, 0.0).unwrap();
        course_run::step_build(&mut runs, &sim);
        assert!(runs.races.len() == 2 && runs.races.iter().all(|r| found.iter().any(|f| Arc::ptr_eq(f, r))));
        // It stands on its road once the courses are built with it, and not before.
        crate::races::take_in(ID, Some(r.draft.whole("a try", ID, 600.0).unwrap()));
        crate::challenge_list::file_moved();
        assert!(!stands(&runs, &sim, ID));
        course_run::step_build(&mut runs, &sim);
        assert!(stands(&runs, &sim, ID));
        end_try();
        // A box waited for is let go once the car has gone on.
        let e_ = crate::races::races()[0].entry();
        r.waiting = Some(Waiting { e: e_, until: 60.0, scene: sim.scene_gen, at: at(5000.0, 0.0) });
        assert!(r.go_on(&mut runs, &mut sim, 1.0).is_err() && r.waiting.is_none());
        // No save under a run.
        assert!(r.save(Some(&chart)).unwrap().contains("Records"), "saved already");
        r.change(|d| d.race.name = "Under way".into());
        r.running = true;
        assert!(r.save(Some(&chart)).unwrap_err().contains("under way"));
        r.running = false;
        // Its file edited by hand since is kept beside it, whatever the game read meanwhile.
        let edited = std::fs::read_to_string(&file).unwrap() + "\n";
        std::fs::write(&file, &edited).unwrap();
        r.change(|d| d.race.name = "Other".into());
        let chart = wait(|| r.find_route(&w)).unwrap();
        r.save(Some(&chart)).unwrap();
        assert_eq!(std::fs::read_to_string(file.with_extension("old")).unwrap(), edited);
        assert!(crate::race_file::read("a", &std::fs::read_to_string(&file).unwrap()).unwrap().name == "Other");
        // Its streets were driven: another try of the same race leaves them, by whatever way it went.
        r.match_streets(&w, r.draft.race.fingerprint(), vec![at(0.0, 0.0), at(5.0, 0.0)]);
        assert!(r.matching.is_none() && r.draft.is_driven());
        std::fs::remove_file(file.with_extension("old")).unwrap();
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The map closed with a split still in the hand: it was not put, and nothing chosen names it.
    #[test]
    fn a_thing_in_the_hand_is_not_put() {
        let mut map = CourseMap::default();
        let dir = std::env::temp_dir().join(format!("m7-race-hand-{}", std::process::id()));
        map.race.file = Some(dir.join("race-draft.json"));
        let e = Earth(m7_open_format::frame_of(crate::made::cell()));
        let spot = e.spot([0.0, 0.0], [1.0, 0.0]);
        map.race.change(|d| d.put_start(&e, [0.0, 0.0], [1.0, 0.0], false));
        let base = map.race.draft.clone();
        map.race.draft.put_split(0, spot, false);
        map.race.chosen = Some(Mark::Split(0));
        map.race.hold = Some(Hold { base: base.clone(), does: Does::Put(Tool::Split), from: Pos2::ZERO, at: [0.0; 2], dragged: false });
        map.drop_race();
        assert!(map.race.draft == base && map.race.chosen.is_none());
        map.race.change(|d| d.remove(Mark::Split(0)));
        assert_eq!(map.race.draft, base, "what is not there is not taken away");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Each region has a draft of its own; one that does not read is put aside, not written over.
    #[test]
    fn a_draft_is_kept_for_each_region() {
        let mut r = Editor::default();
        let e = Earth(m7_open_format::frame_of(crate::made::cell()));
        assert_eq!(r.read_kept("test one"), Ok(None));
        r.change(|d| d.put_start(&e, [0.0, 0.0], [1.0, 0.0], false));
        let (one, file) = (r.draft.clone(), r.file());
        r.read_kept("test two").unwrap();
        assert!(r.draft.is_empty() && r.undo.is_empty() && r.file() != file);
        r.read_kept("test one").unwrap();
        assert_eq!(r.draft, one);
        r.region = None;
        std::fs::write(&file, "{ no race").unwrap();
        assert!(r.read_kept("test one").unwrap().is_some_and(|s| s.contains("damaged")));
        r.keep();
        let aside = file.with_extension("damaged");
        assert_eq!(std::fs::read_to_string(&aside).unwrap(), "{ no race");
        std::fs::remove_file(aside).unwrap();
        std::fs::remove_file(file).unwrap();
    }

    /// A race saved carries the points the player put down, the numbers of its streets and the player's own
    /// words: no line of the map, and none of its tags.
    fn only_points_and_numbers(text: &str, points_put: usize, words_given: &[&str]) {
        fn walk(v: &serde_json::Value, keys: &mut Vec<String>, points: &mut usize, words: &mut Vec<String>) {
            match v {
                serde_json::Value::Object(o) => o.iter().for_each(|(k, v)| {
                    keys.push(k.clone());
                    walk(v, keys, points, words);
                }),
                serde_json::Value::Array(a) => {
                    *points += usize::from(a.len() == 2 && a.iter().all(serde_json::Value::is_f64));
                    a.iter().for_each(|v| walk(v, keys, points, words));
                }
                serde_json::Value::String(s) => words.push(s.clone()),
                _ => {}
            }
        }
        let root: serde_json::Value = serde_json::from_str(text).unwrap();
        let (mut keys, mut points, mut words) = (Vec::new(), 0, Vec::new());
        walk(&root, &mut keys, &mut points, &mut words);
        let known = [
            "id", "type", "frame", "ground", "description", "length_m", "name", "start", "box", "at", "heading_deg", "clock", "width_m", "steps", "cross", "either_way", "ways",
            "cones", "costs", "cone_s", "missed_s", "never_came", "reset_s", "score", "size_m",
        ];
        assert!(keys.iter().all(|k| known.contains(&k.as_str())), "{keys:?}");
        // (the box, its size, the clock's line, the split and the finish)
        assert_eq!(points, points_put, "{text}");
        assert!(root["ways"].as_array().unwrap().iter().all(serde_json::Value::is_u64));
        let format = ["giro-d-epoca-try", "race", "earth", "on the road", "time", "no result"];
        let own = |w: &String| format.contains(&w.as_str()) || words_given.contains(&w.as_str());
        assert!(words.iter().all(own), "{words:?}");
    }

    /// A race of the game's is opened as a copy under a name of its own, with times of its own.
    #[test]
    fn a_race_of_the_game_s_is_opened_as_a_copy() {
        let games = crate::races::races().iter().find(|l| crate::races::is_games(&l.race.id) && l.race.saved_as.is_some()).cloned();
        let games = games.expect("one that keeps its times under an earlier name");
        let mut r = Editor { file: Some(std::env::temp_dir().join(format!("m7-race-copy-{}.json", std::process::id()))), ..Editor::default() };
        r.here = Some(games.race.id.clone());
        r.open_here();
        let d = r.draft.clone();
        assert!(!d.own && !d.is_saved() && d.is_driven());
        assert_ne!(d.race.name, games.race.name);
        assert_eq!((d.race.saved_as.as_ref(), &d.race.steps, &d.race.ways), (None, &games.race.steps, &games.race.ways));
        let id = crate::races::new_id(&d.race.name);
        assert!(!crate::races::is_games(&id));
        let l = d.whole("copy.json", &id, 1000.0).unwrap();
        assert_eq!(l.race.runs_key(), id);
        // Which line has no way is said wherever that is.
        let last = r.draft.lines().len() - 1;
        r.stuck = Some(Stuck { line: last, what: "it ends".into() });
        assert_eq!(r.save(None).unwrap_err(), format!("{NO_WAY}{}: it ends", r.draft.name(r.draft.lines()[last])));
        r.stuck = None;
        // Only looked at, it is left without a word; changed, with one.
        r.begin(Draft::default());
        assert!(r.answer.is_none());
        r.undo();
        r.change(|d| d.race.name = "Mine".into());
        r.begin(Draft::default());
        assert!(r.answer.as_ref().is_some_and(|a| a.0.starts_with("Mine is not saved")));
        // Nothing of the game's own is written over.
        assert!(crate::races::save(d.whole("its own", &games.race.id, 1000.0).unwrap(), None).is_err());
        std::fs::remove_file(r.file()).unwrap();
    }
}
