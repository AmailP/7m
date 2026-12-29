//! The race editor: a race made on the course map with the pointer (`race_draft` is the race). N opens
//! it. A click puts down what the tool in hand is, a drag from there turns it (a row, for cones), and a
//! thing taken hold of moves; what is on the road lies along the road by itself.
//!
//! While a button is down the draft is made again from the one before it, by what the hand has done
//! so far (`Hold`), so a drag is one step of undoing. The route is found beside the game, the last
//! change first (`Editor::find_route`), and the map draws it as it draws any course.

use super::{draw, meets, surface, Chart, CourseMap, Meets};
use crate::controls::{bindings, Function};
use crate::keymap::{cmd_held, fixed_first};
use crate::notes::View;
use crate::race_draft::{driven, lay, Draft, Earth, Making, Mark, Stuck, ID};
use crate::race_file::Race;
use crate::race_route::Streets;
use crate::races::Loaded;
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

const WIDE: f32 = 330.0;
const LIGHT: Color32 = Color32::from_rgb(242, 242, 247);
const DIM: Color32 = Color32::from_rgb(178, 182, 198);
const WARN: Color32 = Color32::from_rgb(255, 150, 90);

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

/// The editor, part of the map.
#[derive(Default)]
pub struct Editor {
    pub on: bool,
    /// The draft's file was looked for.
    read: bool,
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
    net: Arc<Mutex<Option<Net>>>,
    /// The race in whose start box the car stands.
    here: Option<Arc<Loaded>>,
    /// The race to be tried, once the map is closed.
    pub(super) trying: Option<Loaded>,
    /// The streets of a try being found, for the race of this version.
    matching: Option<(String, Arc<Mutex<Option<Matched>>>)>,
    /// A text box has the keys.
    pub typing: bool,
    /// What is to be put down by itself (`M7_COURSE_MAP_RACE`): points, and rows from one to another.
    script: Vec<(P2, Option<P2>)>,
    /// The race's name is being typed.
    typing_name: bool,
    /// The draft's file, where it is not the player's (a test's).
    file: Option<PathBuf>,
    /// Where the panel is: the view under it takes no click.
    panel: Option<Rect>,
}

/// The road under `p`: its middle there, and its way.
fn road_at(sim: &Sim, p: P2) -> Option<(P2, P2, String)> {
    let on = sim.roads()?.street_at(p[0], p[1], ON_ROAD, Which::Any)?;
    let dir = [on.yaw.cos(), -on.yaw.sin()];
    // (its offset is to the right)
    Some(([p[0] + on.d * dir[1], p[1] - on.d * dir[0]], dir, on.road().name.clone()))
}

impl Editor {
    /// The draft changed.
    fn changed(&mut self) {
        self.serial += 1;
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
        self.undo.push(before);
        if self.undo.len() > UNDOS {
            self.undo.remove(0);
        }
        self.changed();
        self.keep();
    }

    fn file(&self) -> PathBuf {
        self.file.clone().unwrap_or_else(|| crate::paths::dirs().data.join("race-draft.json"))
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
            if self.draft.driven == Some(d.race.fingerprint()) {
                d.driven.clone_from(&self.draft.driven);
                d.race.ways.clone_from(&self.draft.race.ways);
            }
            self.draft = d;
            self.chosen = None;
            self.naming = None;
            self.changed();
            self.keep();
        }
    }

    /// Reads the draft kept, the first time.
    fn read_kept(&mut self) -> Result<(), String> {
        if std::mem::replace(&mut self.read, true) {
            return Ok(());
        }
        let path = self.file();
        let Ok(text) = crate::store::read_to_string(&path) else { return Ok(()) };
        self.draft = Draft::read(&path.display().to_string(), &text).map_err(|e| format!("the race kept does not read: {e}"))?;
        self.tool = match (self.draft.start, self.draft.finish) {
            (false, _) => Tool::Start,
            (true, false) => Tool::Split,
            (true, true) => Tool::Cones,
        };
        self.changed();
        Ok(())
    }

    /// Does `does` for a hand that went down at `at` and is at `now`.
    fn apply(draft: &mut Draft, chart: Option<&Chart>, sim: &Sim, e: &Earth, ahead: P2, does: Does, at: P2, now: Option<P2>) -> Option<Mark> {
        let by_hand = now.map(|n| [n[0] - at[0], n[1] - at[1]]).filter(|d| d[0].hypot(d[1]) > 1.0);
        let by_hand = by_hand.map(|d| d.map(|v| v / d[0].hypot(d[1])));
        // On the road, the way nearest `like`; off it as it is.
        let lie = |p: P2, like: P2| match road_at(sim, p) {
            Some((q, d, name)) if d[0] * like[0] + d[1] * like[1] < 0.0 => (q, d.map(|v| -v), name),
            Some(on) => on,
            None => (p, like, String::new()),
        };
        match does {
            Does::Put(Tool::Cones) => {
                draft.put_cones(e, at, now.unwrap_or(at));
                None
            }
            Does::Put(tool) => {
                let (p, d, street) = lie(at, ahead);
                let (dir, turned) = (by_hand.unwrap_or(d), by_hand.is_some());
                Some(match tool {
                    Tool::Start => {
                        let new = !draft.start;
                        draft.put_start(e, p, dir, turned);
                        if new && !street.is_empty() {
                            draft.race.start = street;
                        }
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
                let (p, d, _) = lie(now, e.local(&draft.spot(m)).1);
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
        let done = self.finding.as_ref().and_then(|f| f.done.lock().unwrap_or_else(|e| e.into_inner()).take());
        if let Some(laid) = done {
            let of = self.finding.take().unwrap().serial;
            self.found = of;
            match laid {
                Ok((race, course)) => {
                    // (one of an earlier draft is drawn until the next is there; its lines are not turned to it)
                    if of == self.serial && self.hold.is_none() {
                        self.draft.take(&race);
                    }
                    self.stuck = None;
                    out = Some(Some(Chart::making(course)));
                }
                Err(s) => {
                    self.stuck = Some(s);
                    out = Some(None);
                }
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
            return Err("its way is still being found".into());
        }
        if let Some(s) = &self.stuck {
            return Err(format!("no way: {}", s.what));
        }
        let long = chart.ok_or("it has no way yet")?.course.length();
        self.draft.whole(file, id, long)
    }

    /// A try of the race of version `version` was finished, its drive left `trace`: the streets of it are
    /// found beside the game.
    fn match_streets(&mut self, w: &crate::world_store::World, version: String, trace: Vec<P2>) {
        let Some(m) = self.draft.so_far().filter(|_| self.draft.race.fingerprint() == version) else {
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

    /// The streets of a try are in, or why they are not: what the player is told.
    fn take_streets(&mut self) -> Option<String> {
        let ways = self.matching.as_ref()?.1.lock().unwrap_or_else(|e| e.into_inner()).take()?;
        let (version, _) = self.matching.take()?;
        if self.draft.race.fingerprint() != version {
            return None;
        }
        Some(match ways {
            Ok((ways, other)) => {
                self.draft.race.ways = ways;
                self.draft.driven = Some(version);
                self.changed();
                self.keep();
                match other {
                    true => "the race can be saved now, but it does not go all the way you went: a split there holds it".into(),
                    false => "the streets you drove are the race's now: it can be saved, in the course map".into(),
                }
            }
            Err(s) => format!("this try is not taken: the streets you drove do not lead from line to line ({})", s.what),
        })
    }

    /// Another race in hand: a new one, or `d`. The one there was comes back by undoing.
    fn begin(&mut self, d: Draft) {
        self.tool = if d.finish { Tool::Cones } else { Tool::Start };
        (self.chosen, self.naming) = (None, None);
        self.change(|now| *now = d);
    }

    /// The race whose start box the car stands in, where it is not the one in hand.
    fn other_here(&self) -> Option<&Arc<Loaded>> {
        self.here.as_ref().filter(|l| l.race.id != ID && self.draft.from.as_ref() != Some(&l.race.id))
    }

    /// Opens the race in whose start box the car stands: the player's own to be changed, one of the game's as
    /// a copy.
    fn open_here(&mut self) {
        if let Some(l) = self.other_here().cloned() {
            self.begin(Draft::of(&l.race, !crate::races::is_games(&l.race.id)));
        }
    }

    /// Saves the race among the player's own; what the player is told.
    fn save(&mut self, chart: Option<&Chart>) -> Result<String, String> {
        if self.draft.race.name.is_empty() {
            return Err("give the race a name first, at the top of the list".into());
        }
        let was = (self.draft.from.clone(), self.draft.own);
        let id = match &was {
            (Some(id), true) => id.clone(),
            _ => crate::races::new_id(&self.draft.race.name),
        };
        let l = self.whole(chart, &crate::challenge_file::user_file(&id).display().to_string(), &id)?;
        if !self.draft.is_driven() {
            return Err(format!("it is saved after a try driven to its finish ({})", fixed_first(Function::MapTry)));
        }
        crate::races::save(l)?;
        // (the try's race is that one now)
        crate::races::take_in(ID, None);
        crate::challenge_list::file_moved();
        // (and so is this race at every step before, back to where it was begun)
        for d in std::iter::once(&mut self.draft).chain(self.undo.iter_mut().rev()) {
            if (&d.from, d.own) != (&was.0, was.1) || d.is_empty() {
                break;
            }
            (d.from, d.own) = (Some(id.clone()), true);
        }
        self.keep();
        Ok(format!("{} is saved: challenges/{id}.json", self.draft.race.name))
    }

    /// Whether the route of the draft as it is was found, or that there is none.
    fn settled(&self) -> bool {
        self.found == self.serial && self.hold.is_none()
    }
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
    let mut laid = None;
    for by in ROUND {
        let now = lay(f, m.clone(), read_streets(net, &of, b, by)?);
        if now.is_ok() {
            return Ok(now);
        }
        laid.get_or_insert(now);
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
    /// `here`: the race in whose start box the car stands.
    pub(super) fn reopen_race(&mut self, here: Option<Arc<Loaded>>) {
        self.race.here = here;
        if self.race.on {
            self.chart = None;
            self.race.found = u64::MAX;
        }
    }

    /// The map closes: a thing in the hand goes back to where it was.
    pub(super) fn drop_race(&mut self) {
        let r = &mut self.race;
        if let Some(h) = r.hold.take() {
            r.draft = h.base;
            r.changed();
        }
        (r.naming, r.typing) = (None, false);
    }

    /// Closes the map to try the race (`apply_open` puts the car in its box).
    fn try_race(&mut self) {
        match self.race.whole(self.chart.as_ref(), "the race being made", ID) {
            Ok(l) => {
                self.race.trying = Some(l);
                self.open = false;
            }
            Err(why) => self.tell(why),
        }
    }

    fn save_race(&mut self) {
        match self.race.save(self.chart.as_ref()) {
            Ok(said) => {
                bevy::log::info!("race editor: {said}");
                self.tell(said);
            }
            Err(why) => self.tell(why),
        }
    }

    /// Opens the editor with the race kept, or (nothing of that one to be lost) with the race in whose start
    /// box the car stands; or leaves it.
    fn toggle_race(&mut self, sim: &Sim) {
        if self.race.on {
            self.leave_race();
            return;
        }
        let Some(w) = &sim.world else {
            self.tell("a race is made on the roads, not on the lot");
            return;
        };
        if cfg!(target_arch = "wasm32") {
            self.tell("a browser has no folder for races: they are made in the game itself");
            return;
        }
        if let Err(e) = self.race.read_kept() {
            self.problem(e);
        }
        self.race.on = true;
        self.chart = None;
        self.race.found = u64::MAX;
        // (on other ground its metres would be another's)
        let d = &self.race.draft;
        let here = |m: &Mark| {
            let at = d.spot(*m).at;
            let on = m7_scene::s2cell::xyz_of_latlon(at[0], at[1]);
            w.areas.iter().any(|a| a.name == w.area && a.holds(on).is_some())
        };
        if !d.lines().iter().all(here) {
            self.race.begin(Draft::default());
            self.tell(format!("the race kept lies on other ground: this is a new one ({} brings it back)", fixed_first(Function::MapUndo)));
        }
        if self.race.draft.is_empty() || self.race.draft.is_saved() {
            self.race.open_here();
        }
    }

    /// The editor's keys, and its route. (`hands`: no text box has the keys, no picture is taken.)
    pub(super) fn step_race(&mut self, sim: &Sim, keys: &ButtonInput<KeyCode>, hands: bool) {
        let pressed = |f| hands && !cmd_held(keys) && bindings::keyboard().fixed_pressed(keys, f);
        if pressed(Function::MapRace) {
            self.toggle_race(sim);
        }
        let r = &mut self.race;
        if !r.on {
            return;
        }
        let Some(w) = &sim.world else { return };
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
        let saves = r.hold.is_none() && hands && bindings::keyboard().fixed_pressed(keys, Function::MapSave);
        if let Some(chart) = r.find_route(w) {
            self.chart = chart;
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

/// The race `l` is one like the others from now on, its box, its lines and its cones with it, and the car is
/// put in its box.
pub(super) fn put_in_box(l: Loaded, runs: &mut crate::course_run::Runs, sim: &mut crate::sim::Sim) -> Result<(), String> {
    let e = l.entry();
    crate::races::take_in(&e.id, Some(l));
    crate::challenge_list::file_moved();
    crate::course_run::go(runs, sim, &e)
}

/// A try finished on the road, and its streets found: also with the map closed.
pub(super) fn note_try(mut map: ResMut<CourseMap>, mut runs: ResMut<crate::course_run::Runs>, sim: Res<crate::SimRes>, mut ui: ResMut<crate::control::ControlUi>, time: Res<Time>) {
    if runs.tried.is_none() && map.race.matching.is_none() {
        return;
    }
    if let (Some((version, trace)), Some(w)) = (runs.tried.take(), &sim.0.world) {
        map.race.match_streets(w, version, trace);
    }
    if let Some(said) = map.race.take_streets() {
        bevy::log::info!("race editor: {said}");
        ui.toast(said, time.elapsed_secs_f64() + super::PROBLEM_S);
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
    let (pos, down, released) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_pressed(), i.pointer.primary_released()));
    if let Some(p) = pos.filter(|p| down && catcher.contains_pointer() && !map.race.panel.is_some_and(|r| r.contains(*p)) && map.race.hold.is_none() && !map.shooting()) {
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
    if let (Some(mut h), Some(p)) = (map.race.hold.take(), pos) {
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

/// The race in words at the right of the view: its name, its lines with their kilometres, its cones.
fn panel(ui: &mut egui::Ui, map: &mut CourseMap, e: &Earth, view: Rect) {
    let frame = Rect::from_min_size(pos2(view.right() - WIDE - 12.0, view.top() + 12.0), vec2(WIDE, view.height() - 90.0));
    let stops = map.chart.as_ref().map(Chart::stops);
    let (mut go, mut rename, mut round, mut tries, mut saves) = (None, None, None, false, false);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(frame).layout(egui::Layout::top_down(egui::Align::Min)));
    let shown = egui::Frame::new().fill(crate::help::PANEL).corner_radius(6.0).inner_margin(12.0).show(&mut ui, |ui| {
        ui.set_width(WIDE - 24.0);
        let r = &mut map.race;
        ui.horizontal(|ui| {
            ui.colored_label(crate::run_hud::GOLD, "RACE");
            let before = r.draft.clone();
            let te = ui.add(egui::TextEdit::singleline(&mut r.draft.race.name).id(egui::Id::new("race_name")).hint_text("its name").desired_width(f32::INFINITY));
            if te.changed() {
                // (the whole name is one step: the one before the first letter of it)
                if !r.typing_name {
                    r.undo.push(before);
                }
                r.typing_name = true;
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
        egui::ScrollArea::vertical().max_height(frame.height() - 190.0).show(ui, |ui| {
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
                            let esc = ui.input(|i| crate::keymap::fixed_typed(i, Function::Back));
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
        if let Some(s) = &r.stuck {
            let line = lines.get(s.line).map_or("the race", |m| r.draft.name(*m));
            ui.colored_label(WARN, format!("{line}: {}", s.what));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            tries = ui.button(format!("{}  Try it", fixed_first(Function::MapTry))).clicked();
            let saved = r.draft.is_saved();
            let words = if saved { "Saved".into() } else { format!("{}  Save", fixed_first(Function::MapSave)) };
            saves = ui.add_enabled(!saved && r.draft.is_driven(), egui::Button::new(words)).clicked();
            if ui.add_enabled(!r.draft.is_empty(), egui::Button::new("New race")).clicked() {
                r.begin(Draft::default());
            }
        });
        if let Some(l) = r.other_here() {
            let copy = if crate::races::is_games(&l.race.id) { "a copy of " } else { "" };
            if ui.button(format!("Open {copy}{}", l.race.name)).clicked() {
                r.open_here();
            }
        }
        ui.add_space(4.0);
        ui.colored_label(DIM, format!("click a line: go there\n{}: its name\n{}: take it away", fixed_first(Function::Accept), fixed_first(Function::MapRemove)));
    });
    map.race.panel = Some(shown.response.rect);
    if tries {
        map.try_race();
    }
    if saves {
        map.save_race();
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
        map.race.chosen = Some(m);
        let (at, dir) = e.local(&map.race.draft.spot(m));
        map.goto_spot(super::Where::At(at, Some(dir)));
    }
}

/// The first line over the map, and the one that says what a click does.
pub(super) fn head(map: &CourseMap) -> [(String, Color32); 2] {
    let r = &map.race;
    let long = map.chart.as_ref().map_or(String::new(), |c| format!("  {:.2} km", c.course.length() / 1000.0));
    let name = if r.draft.race.name.is_empty() { "NEW RACE" } else { &r.draft.race.name };
    let next = match r.tool {
        Tool::Start => "a click puts the start on the road; drag to point it",
        Tool::Split => "a click puts a split across the road",
        Tool::Finish => "a click puts the finish across the road",
        Tool::Cones => "a click puts a cone, a drag a row of them",
    };
    [(format!("{name}{long}"), crate::run_hud::GOLD), (next.into(), LIGHT)]
}

/// The tools, in a row at the foot of the view, and the keys.
pub(super) fn foot(painter: &egui::Painter, at: Pos2, map: &CourseMap) {
    let mut words: Vec<(String, Color32)> = TOOLS
        .iter()
        .map(|(t, f, name)| (format!("{} {name}", fixed_first(*f)), if *t == map.race.tool { crate::run_hud::GOLD } else { LIGHT }))
        .collect();
    words.push((format!("{} undo", fixed_first(Function::MapUndo)), LIGHT));
    words.push(("drag a thing: move it".into(), DIM));
    words.push(("fly: as in the map".into(), DIM));
    words.push((format!("{} leave", fixed_first(Function::MapRace)), DIM));
    draw::row(painter, at, Align2::CENTER_BOTTOM, &words);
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
        again.read_kept().unwrap();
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
        put_in_box(l, &mut runs, &mut sim).unwrap();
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
        let (version, trace) = runs.tried.take().expect("a finished try");
        assert!(runs.records.runs.is_empty(), "a try is no record");
        assert!(runs.finished.is_none(), "nor a ghost");
        r.match_streets(&w, version, trace);
        let said = wait(|| r.take_streets());
        assert!(said.contains("can be saved") && r.draft.is_driven() && r.draft.race.ways == [1], "{said} {:?}", r.draft.race.ways);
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
        only_points_and_numbers(&text, &r.draft);
        // Changed, it is the same race of another version, which is driven again before it is saved.
        let version = |text: &str| crate::race_file::read("a", text).unwrap().version;
        r.change(|d| d.set_spot(Mark::Finish, e.spot(at(350.0, -600.0), [1.0, 0.0]), false));
        let chart = wait(|| r.find_route(&w)).unwrap();
        assert!(r.save(Some(&chart)).unwrap_err().contains("driven"));
        r.draft.driven = Some(r.draft.race.fingerprint());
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
        let l = crate::races::races()[1].clone();
        r.begin(Draft::default());
        r.here = Some(l);
        r.open_here();
        assert!(r.draft.is_saved() && r.other_here().is_none());
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A race saved carries the points the player put down, the numbers of its streets and the player's own
    /// words: no line of the map, and none of its tags.
    fn only_points_and_numbers(text: &str, d: &Draft) {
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
        // (the box and its size, the clock's line, the splits and the finish, and the cones)
        assert_eq!(points, 3 + d.race.steps.len() + d.race.cones.len(), "{text}");
        assert!(root["ways"].as_array().unwrap().iter().all(serde_json::Value::is_u64));
        let own = |w: &String| {
            let given = [&d.race.name, &d.race.start, &d.race.ground].contains(&w) || d.race.steps.iter().any(|s| s.name == *w);
            given || ["giro-d-epoca-try", "race", "earth", "time", "no result"].contains(&w.as_str())
        };
        assert!(words.iter().all(own), "{words:?}");
    }

    /// A race of the game's is opened as a copy under a name of its own, with times of its own.
    #[test]
    fn a_race_of_the_game_s_is_opened_as_a_copy() {
        let games = crate::races::races().iter().find(|l| crate::races::is_games(&l.race.id) && l.race.saved_as.is_some()).cloned();
        let games = games.expect("one that keeps its times under an earlier name");
        let mut r = Editor { file: Some(std::env::temp_dir().join(format!("m7-race-copy-{}.json", std::process::id()))), ..Editor::default() };
        r.here = Some(games.clone());
        r.open_here();
        let d = &r.draft;
        assert!(!d.own && !d.is_saved() && d.is_driven());
        assert_ne!(d.race.name, games.race.name);
        assert_eq!((d.race.saved_as.as_ref(), &d.race.steps, &d.race.ways), (None, &games.race.steps, &games.race.ways));
        let id = crate::races::new_id(&d.race.name);
        assert!(!crate::races::is_games(&id));
        let l = d.whole("copy.json", &id, 1000.0).unwrap();
        assert_eq!(l.race.runs_key(), id);
        // Nothing of the game's own is written over.
        assert!(crate::races::save(d.whole("its own", &games.race.id, 1000.0).unwrap()).is_err());
        std::fs::remove_file(r.file()).unwrap();
    }
}
