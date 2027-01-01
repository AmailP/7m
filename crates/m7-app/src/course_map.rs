//! The course map: the real scene seen from a camera that flies free, with the timed run's
//! course drawn over it and notes pinned on it by a click, to mark the places along a course
//! without driving to them. The scene is the driving scene, drawn as it is driven.
//!
//! - **Open** (`Function::CourseMap`, `--course-map`): the game holds still
//!   (`UiFlags::frozen`, as under the globe), the map holds the view place (`view_place`), so
//!   the ground, the picture and the render origin follow its camera, and the HUD is away.
//!   Closed, everything is as it was.
//! - **The camera** (`Eye`): a place in the world and a free orientation, put on the first
//!   view's camera after the game's own system. It flies level at a speed that follows its
//!   height over the ground (`speed`), and jumps to views of the course's lines (`Aim`).
//! - **The course** is the open ground's (`road_course::here`), drawn by `draw`.
//! - **Go to** (`goto`): a kilometre, or the name of a line, a way in, a town, a street or a
//!   place, typed in a box.
//! - **Notes**: a click casts the note mode's ray (`notes::ground`) onto the ground in memory
//!   and opens a text box; every note kept writes the visit's set again (`text`) into the notes
//!   folder. A note with words has a picture of its own, bare pins share one while it shows them
//!   (`text::shows`). A picture whose pins, words or numbers change is taken again from its own
//!   view when the map is left. (A browser has no files: the set's text goes to the clipboard.)
//!
//! - **The race editor** (`editor`): a race made there by hand, in place of the notes while it is on.
//!
//! `M7_COURSE_MAP_NOTES="KM,text;KM,text"` with `--course-map` drops those notes as clicks
//! would, one after the other, each once the ground under it is read; an offscreen run ends
//! when they are written (`notes::busy`), with an error if one had a problem (`failed`).

pub mod draw;
pub mod editor;
pub mod goto;
pub mod text;

use crate::camera::{CamState, HudCamera, MainCamera, OffscreenTarget};
use crate::controls::{bindings, Function};
use crate::notes::{self, Pin, View};
use crate::road_course::{Path, Resolved};
use crate::views::ViewId;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::math::{DQuat, DVec3};
use bevy::pbr::DistanceFog;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use goto::{Spot, Where};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;
use text::Pic;

/// Who the map is to the view place.
const WHO: &str = "course map";
/// The vertical angle of view [deg]: that of `--shots`' look camera, so that a note's shots
/// line draws the same picture.
const FOV: f64 = 62.0;
/// The height of a jump's camera over the course, and how far behind the point it stands [m]
/// (a choice: a stretch of about 200 m of road in view).
const HEIGHT: f64 = 120.0;
/// The heights a jump may have [m].
const HEIGHTS: [f64; 2] = [2.0, 20_000.0];
/// The camera's least height over ground that is in memory [m].
const CLEAR: f64 = 1.0;
/// Turning, and pitching and rolling, by the keys [deg/s].
const TURN: f64 = 60.0;
const TILT: f64 = 45.0;
/// The turn for a drag of one of the mouse's counts [deg].
const DRAG: f64 = 0.15;
/// What a notch of the wheel makes of the speed, and the factor's bounds.
const NOTCH: f64 = 1.25;
const FACTORS: [f64; 2] = [0.05, 20.0];
/// How long a scripted note, and the first view, wait for their ground [s].
const GIVE_UP: f64 = 20.0;
/// The ground about a point that is read before a scripted note or a picture [m] (a choice:
/// what a view from the default height shows near).
const ROUND: f64 = 300.0;
/// Frames after a jump before what is said to be settled is so for the new place.
const FRAMES: u32 = 5;
/// A picture whose view is this near the camera, in place [m] and in turn [rad], is taken at once (a
/// choice: a few frames' flight, over the same ground).
const HERE: [f64; 2] = [25.0, 0.2];
/// The scripted notes begin this long after the map opened [s]: the sky's light meter opens from the
/// dark when the game starts (measured: a picture is as bright as later ones after about 14 s).
const METER_S: f64 = 15.0;
/// Frames a picture may take.
const PICTURE_FRAMES: u32 = 600;
/// How long a scripted run waits for the map to open: the scene to come up and whatever holds
/// the game to let it go [s].
const OPEN_WITHIN: f64 = 60.0;
/// A scripted note's camera stands this share of its height behind the point (a choice: 76
/// degrees down, so that a hillside or a house seldom stands between).
const STEEP: f64 = 0.25;
/// A scripted note this far from the point asked for is told of [m].
const LANDED: f64 = 3.0;
/// The named streets of the course are looked for at points this far apart [m], this near the
/// course's line, where the ground is in memory.
const STREET_STEP: f64 = 20.0;
const STREET_NEAR: f64 = 10.0;
/// A bare pin this near the one before is the same press twice [m].
const TWICE: f64 = 0.05;
/// How long a message stays, and one that tells of a problem [s].
const SAY_S: f64 = 4.0;
const PROBLEM_S: f64 = 10.0;

/// `--course-map` was given and its view is not there yet: a picture waits for it.
static COMING: AtomicBool = AtomicBool::new(false);

pub fn coming() -> bool {
    COMING.load(Ordering::SeqCst)
}

/// The scripted notes had a problem: the run ends with an error.
static FAILED: AtomicBool = AtomicBool::new(false);

pub fn failed() -> bool {
    FAILED.load(Ordering::SeqCst)
}

// ---------------------------------------------------------------------------------------
// The camera

/// What the option asks for: how far along the course [km] and how high over it [m].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Open {
    pub km: Option<f64>,
    pub height: Option<f64>,
}

/// `--course-map`'s value: `KM[,HEIGHT]`.
pub fn parse_option(v: &str) -> Result<Open, String> {
    let wrong = || format!("\"{v}\" is not KM[,HEIGHT]");
    let num = |s: &str| {
        let n = s.trim().parse::<f64>().map_err(|_| wrong())?;
        n.is_finite().then_some(n).ok_or_else(wrong)
    };
    let (km, height) = match v.split_once(',') {
        Some((km, h)) => (num(km)?, Some(num(h)?)),
        None => (num(v)?, None),
    };
    if height.is_some_and(|h| !(HEIGHTS[0]..=HEIGHTS[1]).contains(&h)) {
        let [lo, hi] = HEIGHTS;
        return Err(format!("a height is {lo} to {hi} m"));
    }
    Ok(Open {
        km: Some(km),
        height,
    })
}

/// The map's camera: where it is (world [m]) and how it is turned (looking along its −z).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub pos: DVec3,
    pub rot: DQuat,
}

/// What the hands ask of the camera in a frame: along its heading, to its right and up
/// (−1..1), the turns [rad], the speed's factor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ask {
    pub go: DVec3,
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
    pub level: bool,
    pub factor: f64,
}

impl Ask {
    fn still(&self) -> bool {
        self.go == DVec3::ZERO
            && self.yaw == 0.0
            && self.pitch == 0.0
            && self.roll == 0.0
            && !self.level
    }
}

/// The camera's speed `height` metres over the ground [m/s]: two heights a second, walking
/// pace by a kerb, 24 km in about ten seconds from 1200 m.
pub fn speed(height: f64) -> f64 {
    (2.0 * height).clamp(5.0, 3000.0)
}

impl Eye {
    /// At `pos`, looking at `target`, level (straight down: north up).
    pub fn looking(pos: DVec3, target: DVec3) -> Eye {
        let f = (target - pos).normalize_or(DVec3::NEG_Z);
        let up = if f.y.abs() > 0.999_9 {
            DVec3::NEG_Z
        } else {
            DVec3::Y
        };
        Eye {
            pos,
            rot: facing(f, up),
        }
    }

    pub fn forward(&self) -> DVec3 {
        self.rot * DVec3::NEG_Z
    }

    /// The way it heads over the ground: that of its look, straight down that of its up.
    pub fn heading(&self) -> DVec3 {
        let (f, u) = (self.forward(), self.rot * DVec3::Y);
        let flat = |v: DVec3| DVec3::new(v.x, 0.0, v.z);
        // (Looking down the picture's up lies ahead, looking up it lies behind.)
        let by_up = flat(u) * -f.y.signum();
        let h = if flat(f).length() > 0.02 {
            flat(f)
        } else {
            by_up
        };
        h.normalize_or(DVec3::NEG_Z)
    }

    /// A frame of `dt` seconds at `v` metres a second. Turning is about the vertical, pitch
    /// about the camera's right, roll about its look; flying is over the ground, level.
    pub fn step(&mut self, a: &Ask, v: f64, dt: f64) {
        self.rot = DQuat::from_rotation_y(-a.yaw)
            * self.rot
            * DQuat::from_rotation_x(a.pitch)
            * DQuat::from_rotation_z(-a.roll);
        self.rot = self.rot.normalize();
        if a.level {
            self.level();
        }
        let h = self.heading();
        let right = h.cross(DVec3::Y);
        let go = h * a.go.x + right * a.go.z + DVec3::Y * a.go.y;
        // (No faster on two keys than on one.)
        self.pos += go / go.length().max(1.0) * v * dt;
    }

    /// The same look with the horizon level.
    pub fn level(&mut self) {
        let f = self.forward();
        let up = if f.y.abs() > 0.999_9 {
            self.heading()
        } else {
            DVec3::Y
        };
        self.rot = facing(f, up);
    }
}

fn facing(f: DVec3, up: DVec3) -> DQuat {
    let right = f.cross(up).normalize();
    DQuat::from_mat3(&bevy::math::DMat3::from_cols(right, right.cross(f), -f)).normalize()
}

/// A view of a point of the ground: from `height` over it and `back` behind it, against `dir`.
#[derive(Clone, Copy, Debug)]
struct Aim {
    at: [f64; 2],
    dir: [f64; 2],
    height: f64,
    back: f64,
}

impl Aim {
    /// The view with the point at height `y`.
    fn eye(&self, y: f64) -> Eye {
        let p = DVec3::new(self.at[0], y, self.at[1]);
        let back = DVec3::new(-self.dir[0], 0.0, -self.dir[1]);
        Eye::looking(p + back * self.back + DVec3::Y * self.height, p)
    }
}

// ---------------------------------------------------------------------------------------
// The map

/// The course of the ground as the map has it.
struct Chart {
    id: String,
    name: String,
    course: Arc<Resolved>,
    main: Path,
    drawn: draw::Course,
    /// The named streets the course's ways go along, as their ground came into memory.
    streets: goto::Met,
}

impl Chart {
    fn of(course: Arc<Resolved>) -> Chart {
        let main = course.main_way();
        Chart {
            id: course.place.key().to_string(),
            name: course.place.label().to_string(),
            drawn: draw::Course::new(&course, &main),
            main,
            course,
            streets: BTreeMap::new(),
        }
    }

    /// The course of a race being made: its way alone.
    fn making(course: Resolved) -> Chart {
        let mut c = Chart::of(Arc::new(course));
        c.drawn = c.drawn.way_alone();
        c
    }

    /// Takes the names of the course's streets round `at` (x, z) whose ground is in memory.
    fn meet_streets(&mut self, sim: &crate::sim::Sim, at: [f64; 2]) {
        let Some(roads) = sim.roads() else {
            return;
        };
        let c = &self.course;
        let ways = c.ins.iter().skip(1).map(|w| (&w.path, None));
        let ways = [(&self.main, Some(-c.at_line))].into_iter().chain(ways);
        for (way, (path, from)) in ways.enumerate() {
            for k in 0..=(path.len() / STREET_STEP) as usize {
                let u = k as f64 * STREET_STEP;
                let Some(p) = path.spot(u) else {
                    continue;
                };
                if (p[0] - at[0]).hypot(p[1] - at[1]) > crate::world_store::TILE_WANT {
                    continue;
                }
                let on = roads.street_at(p[0], p[1], STREET_NEAR, m7_scene::roads::Which::Any);
                let name = on.as_ref().map(|on| on.road().name.as_str());
                if let Some(name) = name.filter(|n| !n.is_empty()) {
                    let to = match from {
                        Some(m) => Where::Along((m + u).max(0.0)),
                        None => Where::At(p, Some(path.way(u))),
                    };
                    goto::meet(&mut self.streets, name, (way, k), to);
                }
            }
        }
    }

    /// Its lines along the course [m]: the start, the splits, the finish.
    fn stops(&self) -> Vec<f64> {
        let c = &self.course;
        let splits = c.splits.iter().map(|s| s.m);
        [0.0]
            .into_iter()
            .chain(splits)
            .chain([c.finish.m])
            .collect()
    }
}

/// The line before `m` along the course, or the next (`on`), of `stops` in order; past the
/// last the last, before the first the first.
fn next_stop(stops: &[f64], m: f64, on: bool) -> Option<f64> {
    let found = if on {
        stops.iter().find(|s| **s > m + 1.0)
    } else {
        stops.iter().rev().find(|s| **s < m - 1.0)
    };
    found
        .or(if on { stops.last() } else { stops.first() })
        .copied()
}

/// The open text box of a note.
struct Edit {
    /// The note, or a new one (its ground and all, its text empty).
    note: Result<usize, Box<text::Dropped>>,
    buf: String,
    focus: bool,
    serial: u64,
}

impl std::fmt::Display for Pic {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Pic::Note(n) => write!(f, "note {n}"),
            Pic::Pins(n) => write!(f, "the pins ({n})"),
        }
    }
}

/// The picture under way: how long it has waited for its ground [s, frames], the frames since it
/// was asked for, and what it will show then.
struct Picture {
    pic: Pic,
    /// Its view is not where the camera was: the ground there is waited for.
    far: bool,
    waited: (f64, u32),
    asked: Option<u32>,
    then: Option<(View, Vec<text::Mark>)>,
    file: Arc<AtomicU8>,
}

/// How a picture's file stands (`Picture::file`).
const COMING_IN: u8 = 0;
const SAVED: u8 = 1;
const NOT_SAVED: u8 = 2;

/// Whether `file` is a PNG to its end.
fn whole(file: &std::path::Path) -> bool {
    const END: &[u8] = b"IEND\xae\x42\x60\x82";
    std::fs::read(file).is_ok_and(|b| b.ends_with(END))
}

/// The open box of `Function::MapGoTo`.
struct GoTo {
    buf: String,
    focus: bool,
    /// The match chosen, by its place in the list shown.
    row: usize,
    spots: Vec<Spot>,
}

/// What the cross-hair is on.
#[derive(Default)]
struct Under {
    place: Option<text::Whereabouts>,
    words: String,
}

/// The scripted notes (`M7_COURSE_MAP_NOTES`).
struct Script {
    left: VecDeque<(f64, String)>,
    /// The note under way: jumped to this long ago [s], frames.
    since: Option<(f64, u32)>,
    /// All are dropped, and the pictures that came late are asked for.
    finished: bool,
}

#[derive(Resource)]
pub struct CourseMap {
    pub open: bool,
    applied: bool,
    /// Asked for by the drawer's entry: opened like by its key.
    pub asked: bool,
    /// What the game was like under it: held still, the help card open, the drawer open.
    was: [bool; 3],
    /// The option's view, opened once the scene is up; how long it has waited [s].
    ask: Option<Open>,
    waited: f64,
    eye: Eye,
    vel: DVec3,
    aim: Option<Aim>,
    /// Where along the course the last jump went [m], while the camera is still there.
    on: Option<f64>,
    factor: f64,
    /// The last height known of the ground under the camera [m].
    floor: f64,
    /// The right button went down over the map.
    drag: bool,
    chart: Option<Chart>,
    /// Frames until the course is asked for again.
    look: u32,
    under: Under,
    fps: f64,
    /// Since the last jump [s, frames], until the ground under the camera is there.
    jumped: Option<(f64, u32)>,
    /// The view as last drawn, for clicks and scripted notes.
    view: Option<View>,
    notes: Vec<text::Dropped>,
    /// The set's pictures, taken or to be.
    pics: Vec<text::Taken>,
    /// The numbers the notes' own pictures had, the shared ones' last, the notes' last id.
    used: BTreeSet<usize>,
    pins: usize,
    ids: u64,
    /// The words each note had when it was told of over the control channel, by its id.
    told: std::collections::HashMap<u64, String>,
    /// Files of no note any more, deleted once the set's text does not name them.
    gone: Vec<String>,
    /// Being left: the pictures to be taken again are, and then it closes; and then the game
    /// quits.
    finishing: bool,
    quitting: bool,
    edit: Option<Edit>,
    serial: u64,
    go: Option<GoTo>,
    /// The visit's set: folder and name, once a note was kept; whether its file is as the notes
    /// are.
    set: Option<(PathBuf, String)>,
    saved: bool,
    taken: String,
    head: Head,
    /// The set's text for the clipboard, where there are no files.
    clip: Option<String>,
    picture: Option<Picture>,
    pending: VecDeque<Pic>,
    /// Where the camera goes back to after the pictures, and the jump it was on.
    home: Option<(Eye, Option<Aim>)>,
    problems: Vec<String>,
    /// A line for the player, and how long it stays [s].
    say: Option<(String, f64)>,
    script: Option<Script>,
    race: editor::Editor,
}

impl Default for CourseMap {
    fn default() -> Self {
        CourseMap {
            open: false,
            applied: false,
            asked: false,
            was: [false; 3],
            ask: None,
            waited: 0.0,
            eye: Eye {
                pos: DVec3::ZERO,
                rot: DQuat::IDENTITY,
            },
            vel: DVec3::ZERO,
            aim: None,
            on: None,
            factor: 1.0,
            floor: 0.0,
            drag: false,
            chart: None,
            look: 0,
            under: Under::default(),
            fps: 0.0,
            jumped: None,
            view: None,
            notes: Vec::new(),
            pics: Vec::new(),
            used: BTreeSet::new(),
            pins: 0,
            ids: 0,
            told: default(),
            gone: Vec::new(),
            finishing: false,
            quitting: false,
            edit: None,
            serial: 0,
            go: None,
            set: None,
            saved: false,
            taken: String::new(),
            head: Head::default(),
            clip: None,
            picture: None,
            pending: VecDeque::new(),
            home: None,
            problems: Vec::new(),
            say: None,
            script: None,
            race: default(),
        }
    }
}

impl CourseMap {
    fn tell(&mut self, s: impl Into<String>) {
        let s = s.into();
        info!("course map: {s}");
        self.say = Some((s, SAY_S));
    }

    /// What went wrong with a note, a picture or the set: said, and kept for the set's text.
    fn problem(&mut self, s: impl Into<String>) {
        let s = s.into();
        warn!("course map: {s}");
        self.say = Some((s.clone(), PROBLEM_S));
        if !self.problems.contains(&s) {
            self.problems.push(s);
        }
    }

    /// Pictures are being taken, or their files written: the set's notes stay as they are.
    fn shooting(&self) -> bool {
        self.picture.is_some() || self.waiting()
    }

    fn waiting(&self) -> bool {
        self.saved && !self.pending.is_empty()
    }

    /// The camera is a picture's: until it is captured.
    fn holding(&self) -> bool {
        let coming = |p: &Picture| p.file.load(Ordering::SeqCst) == COMING_IN;
        self.waiting() || self.finishing || self.picture.as_ref().is_some_and(coming)
    }

    /// Something is still to be done before a run may end.
    fn busy(&self) -> bool {
        self.script.is_some() || self.finishing || self.shooting()
    }

    /// Queues the pictures that are not as their notes are. (The camera goes to their views: only
    /// when the flying is over.)
    fn finish(&mut self) {
        if !self.saved {
            return;
        }
        for t in &self.pics {
            let now = text::marks(&self.notes, t.pic);
            // (The one under way is taken as the notes are now, or was asked for as they are.)
            let coming = self.picture.as_ref().is_some_and(|p| {
                p.pic == t.pic && p.then.as_ref().is_none_or(|(_, marks)| *marks == now)
            });
            if now.is_empty() || coming || self.pending.contains(&t.pic) {
                continue;
            }
            if t.late(&now).is_some() {
                self.pending.push_back(t.pic);
            }
        }
    }

    /// Leaves: at once, or once its pictures are finished. Whether it stays open for them.
    fn leave(&mut self) -> bool {
        self.finish();
        self.finishing = self.shooting();
        self.open = self.finishing;
        self.edit = None;
        self.go = None;
        self.finishing
    }

    /// A text box has the keys.
    fn typing(&self) -> bool {
        self.edit.is_some() || self.go.is_some() || self.race.typing
    }

    fn goto(&mut self, aim: Aim) {
        self.aim = Some(aim);
        self.on = None;
        self.jumped = Some((0.0, 0));
    }

    /// The view of the course at `m` metres, `back` behind it. Whether there is a course.
    fn goto_course(&mut self, m: f64, height: f64, back: f64) -> bool {
        let Some(c) = &self.chart else {
            return false;
        };
        let m = m.clamp(-c.course.at_line, c.course.length());
        let Some((at, dir)) = c.course.point_at(m) else {
            return false;
        };
        self.goto(Aim {
            at,
            dir,
            height,
            back,
        });
        self.on = Some(m);
        true
    }

    fn goto_spot(&mut self, to: Where) {
        match to {
            Where::Along(m) => {
                self.goto_course(m, HEIGHT, HEIGHT);
            }
            Where::At(at, dir) => {
                let h = self.eye.heading();
                self.goto(Aim {
                    at,
                    dir: dir.unwrap_or([h.x, h.z]),
                    height: HEIGHT,
                    back: HEIGHT,
                });
            }
        }
    }

    /// Opens the box of where to go, with what can be gone to now.
    fn open_go(&mut self, sim: &crate::sim::Sim) {
        let at = [self.eye.pos.x, self.eye.pos.z];
        let car = sim.ground_place();
        let mut spots = Vec::new();
        if let Some(c) = &mut self.chart {
            spots = goto::of_course(&c.course);
            for p in [at, car] {
                c.meet_streets(sim, p);
            }
            spots.extend(goto::of_streets(&c.streets));
        }
        spots.extend(goto::of_scene(sim));
        self.go = Some(GoTo {
            buf: String::new(),
            focus: true,
            row: 0,
            spots,
        });
    }

    /// Goes where the box's words say, or says why not (the box stays).
    fn go(&mut self) {
        let Some(g) = &self.go else {
            return;
        };
        if let Some(km) = goto::number(&g.buf) {
            let long = self.chart.as_ref().map(|c| c.course.length());
            match long {
                Some(l) if 1000.0 * km <= l => {
                    self.go = None;
                    self.goto_spot(Where::Along(1000.0 * km));
                }
                Some(l) => self.tell(format!("the course is {:.2} km long", l / 1000.0)),
                None => self.tell("no course on this ground"),
            }
            return;
        }
        let found = goto::best(&g.spots, &g.buf);
        match found.get(g.row).map(|i| g.spots[*i].clone()) {
            Some(s) => {
                self.go = None;
                self.goto_spot(s.to);
                self.tell(s.line());
            }
            None if g.buf.trim().is_empty() => self.go = None,
            None => {
                let words = g.buf.trim().to_string();
                self.tell(format!("nothing here is called \"{words}\""));
            }
        }
    }

    /// Opens with the view `ask` wants: the course at its distance, else at the car's place
    /// along it, else (the car off it) its start, by the option, or the car, by the key.
    fn first_view(&mut self, ask: Option<Open>, sim: &crate::sim::Sim, car: [f64; 3]) {
        let height = ask.and_then(|a| a.height).unwrap_or(HEIGHT);
        let at = [car[0], car[2]];
        let by_car = self.chart.as_ref().and_then(|c| {
            let near = c.course.locate(at).filter(|n| n.1 <= crate::road_course::OFF_ROUTE);
            near.map(|n| n.0)
        });
        let m = match ask {
            Some(a) => a.km.map(|k| 1000.0 * k).or(by_car).or(Some(0.0)),
            None => by_car,
        };
        let long = self.chart.as_ref().map(|c| c.course.length());
        if let (Some(k), Some(l)) = (ask.and_then(|a| a.km), long) {
            if 1000.0 * k > l {
                let line = format!("the course is {:.2} km long, not {k}: its end", l / 1000.0);
                warn!("course map: {line}");
                self.tell(line);
            }
        }
        if m.is_some_and(|m| self.goto_course(m, height, height)) {
            return;
        }
        let yaw = sim.cars[0].car.chassis_pose().rotation * m7_physics::nalgebra::Vector3::x();
        let l = yaw.x.hypot(yaw.z).max(1e-9);
        let dir = [yaw.x / l, yaw.z / l];
        self.goto(Aim {
            at,
            dir,
            height,
            back: height,
        });
    }
}

/// The surface at (x, z) for a point at height `y`; none where the ground is not in memory.
fn surface(sim: &crate::sim::Sim, x: f64, z: f64, y: f64) -> Option<f64> {
    let h = sim.terrain.height_near(x, z, y);
    (h > m7_scene::world::NO_GROUND).then_some(h)
}

/// Whether the ground within `reach` of `p` is in memory (the lot's is, all of it).
fn read_round(sim: &crate::sim::Sim, p: [f64; 2], reach: f64) -> bool {
    sim.world.as_ref().is_none_or(|w| w.ready_within(p, reach))
}

/// What a ray meets, with the ground that is not read yet told from the sky.
#[derive(Debug, PartialEq)]
enum Meets {
    Ground([f64; 3]),
    /// It passes over ground still being read.
    Loading,
    /// The ground there is beyond what is read round the camera, or beyond the ray's reach.
    Far,
    Nothing,
}

impl Meets {
    /// Why there is no ground, in words.
    fn why(&self) -> &'static str {
        match self {
            Meets::Ground(_) => "",
            Meets::Loading => "ground still loading",
            Meets::Far => "too far: fly closer",
            Meets::Nothing => "no ground there",
        }
    }
}

/// Ground not in memory `d` metres from the camera: the store reads it only within its reach (and
/// looks round again every 25 m).
fn unread(d: f64) -> Meets {
    if d > crate::world_store::TILE_WANT - 25.0 {
        Meets::Far
    } else {
        Meets::Loading
    }
}

/// The ground under the picture's pixel `px`: the note mode's ray on the ground in memory.
fn meets(sim: &crate::sim::Sim, view: &View, px: [f64; 2]) -> Meets {
    // (The first place on the ray whose ground is not read; beyond the world's edge there is
    // none to read.)
    let hole = std::cell::Cell::new(None);
    let hit = notes::ground(view, px, |x, z, y| {
        let h = sim.terrain.height_near(x, z, y);
        let none = h <= m7_scene::world::NO_GROUND && hole.get().is_none();
        if none && !read_round(sim, [x, z], 1.0) {
            hole.set(Some([x, z]));
        }
        h
    });
    if let Some([x, z]) = hole.get() {
        return unread((x - view.eye[0]).hypot(z - view.eye[2]));
    }
    match hit {
        notes::Ground::Hit(p, _) => Meets::Ground(p),
        // (Looking down: the ground lies past the ray's end.)
        notes::Ground::Sky(dir) if dir[1] < 0.0 => Meets::Far,
        _ => Meets::Nothing,
    }
}

/// The buildings the ray to `ground` may pass.
fn building_before(sim: &crate::sim::Sim, eye: [f64; 3], ground: [f64; 3]) -> Option<f64> {
    let roads = sim.roads()?;
    let mid = [0.5 * (eye[0] + ground[0]), 0.5 * (eye[2] + ground[2])];
    let reach = 0.5 * (eye[0] - ground[0]).hypot(eye[2] - ground[2]) + 50.0;
    let parts = roads.parts_near(mid[0], mid[1], reach);
    let all = parts.iter().flat_map(|p| p.scene().buildings.iter());
    text::through_building(eye, ground, all)
}

pub struct CourseMapPlugin {
    /// Open at the start, at this view (`--course-map`).
    pub open: Option<Open>,
}

impl Plugin for CourseMapPlugin {
    fn build(&self, app: &mut App) {
        let mut map = CourseMap {
            ask: self.open,
            ..CourseMap::default()
        };
        if self.open.is_some() {
            COMING.store(true, Ordering::SeqCst);
            if let Ok(v) = std::env::var("M7_COURSE_MAP_RACE") {
                if let Err(e) = map.read_race_script(&v) {
                    eprintln!("7m: M7_COURSE_MAP_RACE: {e}");
                    std::process::exit(2);
                }
            }
            if let Ok(v) = std::env::var("M7_COURSE_MAP_THEN") {
                if let Err(e) = map.read_race_steps(&v) {
                    eprintln!("7m: M7_COURSE_MAP_THEN: {e}");
                    std::process::exit(2);
                }
            }
            if let Ok(v) = std::env::var("M7_COURSE_MAP_NOTES") {
                match text::parse_script(&v) {
                    Ok(left) if !left.is_empty() => {
                        notes::MAP_BUSY.store(true, Ordering::SeqCst);
                        map.script = Some(Script {
                            left: left.into(),
                            since: None,
                            finished: false,
                        });
                    }
                    Ok(_) => {}
                    // (As a wrong command line: `cli`.)
                    Err(e) => {
                        eprintln!("7m: M7_COURSE_MAP_NOTES: {e}");
                        std::process::exit(2);
                    }
                }
            }
        }
        app.insert_resource(map)
            .add_systems(
                Update,
                (hold_close, toggle, apply_open, fly)
                    .chain()
                    .after(crate::esc::esc_rule)
                    .after(crate::Stage::Input)
                    .before(crate::Stage::Physics),
            )
            .add_systems(
                Update,
                (place_camera, script, pictures)
                    .chain()
                    .after(crate::Stage::Camera)
                    .before(crate::snapshot::snapshot_system),
            )
            .add_systems(Update, editor::note_try.after(crate::Stage::Physics))
            .add_systems(
                EguiPrimaryContextPass,
                // (After the "Try this" card: the keys are not the map's yet when it looks
                // for the one that closes it.)
                map_ui
                    .after(crate::drawer::drawer_ui)
                    .after(crate::try_card::card_ui),
            );
    }
}

/// The window asked to close with pictures to finish: they are first, and the game quits after them.
/// Asked again meanwhile, it closes. (Before the engine's own look at it, at the frame's end. The
/// system's own Quit ends the program with no frame after it: the set's text is true without one.)
fn hold_close(
    mut map: ResMut<CourseMap>,
    mut asked: ResMut<Messages<bevy::window::WindowCloseRequested>>,
) {
    if asked.is_empty() || !map.applied || map.quitting {
        return;
    }
    if map.finishing || map.leave() {
        map.quitting = true;
        asked.clear();
    }
}

/// The key, the drawer's entry, and the option once the scene is up: the car stands on its ground and the game
/// has run a moment.
fn toggle(
    mut map: ResMut<CourseMap>,
    seat: Res<crate::controls::Seat>,
    (keys, wheel): (Res<ButtonInput<KeyCode>>, Res<crate::wheel::WheelState>),
    sim: Res<crate::SimRes>,
    time: Res<Time<Real>>,
    flags: Res<crate::UiFlags>,
    offscreen: Option<Res<OffscreenTarget>>,
    mut exit: MessageWriter<AppExit>,
) {
    // (A picture's map opens where the car was asked for, not where it waits for that ground.)
    if map.ask.is_some() && !map.open && offscreen.is_some() && sim.0.world_place.is_some() {
        return;
    }
    if map.ask.is_some() && !map.open {
        map.waited += time.delta_secs_f64();
        let up = !sim.0.world_hold && sim.0.ticks > 200;
        if (up || map.waited > GIVE_UP) && !flags.frozen {
            map.open = true;
        } else if map.waited > OPEN_WITHIN && (offscreen.is_some() || map.script.is_some()) {
            // (A run with nobody at it: something else holds the game, the globe say.)
            error!(
                "--course-map: something else held the game for {OPEN_WITHIN:.0} s: the map was not opened, no note was written"
            );
            map.ask = None;
            map.script = None;
            COMING.store(false, Ordering::SeqCst);
            FAILED.store(true, Ordering::SeqCst);
            exit.write(AppExit::error());
        }
        return;
    }
    if !map.open {
        // (The input reads no key while another mode holds the game.)
        let asked = std::mem::take(&mut map.asked) || seat.frame().pressed.contains(Function::CourseMap);
        map.open = asked && !flags.frozen;
    } else if !map.typing() {
        let players = crate::controls::players::players();
        let given = crate::controls::driver::read_keyboard(&wheel.keys, players, &keys, false);
        if given.shared.pressed.contains(Function::CourseMap) {
            map.open = false;
        }
    }
}

/// Opening and closing: the game held still and let go, the HUD away and back, the view place
/// taken and given back.
#[allow(clippy::too_many_arguments)]
fn apply_open(
    mut map: ResMut<CourseMap>,
    mut flags: ResMut<crate::UiFlags>,
    mut place: ResMut<crate::view_place::ViewPlace>,
    mut hud: Query<&mut Visibility, With<crate::hud::HudRoot>>,
    mut drawer: ResMut<crate::drawer::DrawerModel>,
    mut commands: Commands,
    cams: Query<(Entity, &ViewId), (With<MainCamera>, With<CamState>)>,
    mut sim: ResMut<crate::SimRes>,
    rewind: Res<crate::replay::Rewind>,
    gfx: Option<Res<crate::quality::Graphics>>,
    mut runs: ResMut<crate::course_run::Runs>,
    (mut ui, time, mut exit): (
        ResMut<crate::toasts::Toasts>,
        Res<Time>,
        MessageWriter<AppExit>,
    ),
) {
    let map = &mut *map;
    if map.applied && !map.open && !map.finishing {
        // Left with pictures to finish: it stays open for them. (Left again meanwhile, it closes.)
        map.leave();
    } else if map.finishing && !map.shooting() {
        map.open = false;
    }
    if map.open == map.applied {
        return;
    }
    if map.open {
        let (car, _) = rewind.place(&sim.0);
        if !place.hold(WHO, car, [0.0; 3]) {
            map.open = false;
            return;
        }
        map.was = [flags.frozen, flags.help, drawer.open];
        flags.frozen = true;
        flags.help = false;
        drawer.open = false;
        map.floor = car[1];
        map.fps = 0.0;
        crate::course_run::step_build(&mut runs, &sim.0);
        map.chart = runs.race().cloned().map(Chart::of);
        map.reopen_race(&sim.0, &mut runs);
        map.head = Head {
            scene: sim.0.scene.key().to_string(),
            quality: gfx.map_or(String::new(), |g| g.label()),
            ..Head::default()
        };
        // (One set a visit. The last one's notes whose pictures did not come are told of first.)
        map.pending.clear();
        map.picture = None;
        map.tell_new(&sim.0);
        map.notes.clear();
        map.pics.clear();
        map.used.clear();
        map.pins = 0;
        map.told.clear();
        map.gone.clear();
        map.problems.clear();
        map.set = None;
        map.saved = false;
        map.taken = String::new();
        let ask = map.ask.take();
        map.first_view(ask, &sim.0, car);
        info!(
            "course map: open ({})",
            match &map.chart {
                Some(c) => format!("{}, {:.2} km", c.id, c.course.length() / 1000.0),
                None => "no course on this ground".into(),
            }
        );
    } else {
        place.release(WHO);
        let [frozen, help, open] = map.was;
        flags.frozen = frozen;
        flags.help = help;
        drawer.open = open;
        map.drop_race();
        map.edit = None;
        map.go = None;
        map.drag = false;
        map.home = None;
        map.script = None;
        map.finishing = false;
        COMING.store(false, Ordering::SeqCst);
        // (What is still to be taken is not, and the set says so.)
        // (One already asked for comes in by itself.)
        let under_way = map.picture.take_if(|p| p.asked.is_none()).map(|p| p.pic);
        let left = under_way.into_iter().chain(map.pending.drain(..));
        let left: Vec<String> = left.map(|p| p.to_string()).collect();
        if !left.is_empty() {
            let of = left.join(", ");
            map.problem(format!(
                "the map was closed before these pictures were finished: {of}"
            ));
            map.write();
        }
        map.view = None;
        if !map.problems.is_empty() {
            let msg = format!("course map: {}", map.problems.join("; "));
            ui.toast(msg, time.elapsed_secs_f64() + PROBLEM_S);
        }
        info!("course map: closed");
        if std::mem::take(&mut map.quitting) {
            exit.write(AppExit::Success);
        }
    }
    crate::course_run::look_at(&mut runs, &mut sim.0, map.open);
    if !map.open {
        if let Err(why) = map.race.closed(&mut runs, &mut sim.0, time.elapsed_secs_f64()) {
            ui.toast(why, time.elapsed_secs_f64() + PROBLEM_S);
        }
    }
    // (The engine takes the ranges of what casts from one camera of its choice for all of them,
    // and that may be one by the car, the minimap's: far from it no house had a shadow.)
    for (e, _) in cams.iter().filter(|c| *c.1 == ViewId::FIRST) {
        let mut cam = commands.entity(e);
        if map.open {
            cam.insert(bevy::camera::ShadowLodOrigin);
        } else {
            cam.remove::<bevy::camera::ShadowLodOrigin>();
        }
    }
    for mut v in &mut hud {
        *v = if map.open {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    map.applied = map.open;
}

/// The camera's frame: the hands' and the jumps', its height kept over the ground, and the
/// view place held where it is.
#[allow(clippy::too_many_arguments)]
fn fly(
    mut map: ResMut<CourseMap>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    (motion, scroll): (Res<AccumulatedMouseMotion>, Res<AccumulatedMouseScroll>),
    time: Res<Time<Real>>,
    (sim, runs): (Res<crate::SimRes>, Option<Res<crate::course_run::Runs>>),
    mut place: ResMut<crate::view_place::ViewPlace>,
    mut rate: ResMut<crate::PhysRate>,
    offscreen: Option<Res<OffscreenTarget>>,
    (pads, wheel): (Query<(Entity, &Gamepad)>, Res<crate::wheel::WheelState>),
) {
    if !map.open {
        return;
    }
    let map = &mut *map;
    let sim = &sim.0;
    let dt = time.delta_secs_f64();
    if dt > 0.0 {
        let now = 1.0 / dt;
        let k = if map.fps == 0.0 { 1.0 } else { 0.05 };
        map.fps += (now - map.fps) * k;
        // (The physics, which keeps the game's own count, holds still.)
        rate.fps = map.fps;
    }
    if let Some((_, left)) = map.say.as_mut() {
        *left -= dt;
    }
    map.say.take_if(|s| s.1 <= 0.0);
    // The course again now and then: its file may be read again (`--watch-challenges`), and a
    // world's may be found once more of it is in memory.
    map.look += 1;
    if map.look >= 60 && !map.race.on {
        map.look = 0;
        let here = runs.and_then(|r| r.race().cloned());
        let same = match (&here, &map.chart) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, &b.course),
            (None, None) => true,
            _ => false,
        };
        if !same {
            map.chart = here.map(Chart::of);
        }
    }

    // The camera is a picture's own until it is captured, and goes back after.
    let holding = map.holding();
    if holding {
        if let Some(v) = map.picture.as_ref().and_then(|p| map.view_of(p.pic)) {
            let (pos, rot) = (DVec3::from(v.eye), v.rot);
            if map.home.is_none() {
                map.home = Some((map.eye, map.aim.take()));
            }
            map.eye = Eye { pos, rot };
        }
    } else if let Some((eye, aim)) = map.home.take() {
        (map.eye, map.aim) = (eye, aim);
    }

    // The hands. (Not in a screenshot run, whose window may be under the pointer; no key and
    // no gamepad while something is typed; none while pictures are taken.)
    let hands = offscreen.is_none() && !holding;
    let typing = map.typing();
    map.step_race(sim, &keys, hands && !typing, hands);
    // (With the command modifier a key is not the flying's: G alone is the same with it.)
    if hands && !typing && bindings::keyboard().fixed_pressed(&keys, Function::MapGoTo) {
        map.open_go(sim);
    }
    let typing = map.typing() || crate::controls::keymap::cmd_held(&keys);
    let mut ask = Ask {
        factor: 1.0,
        ..Ask::default()
    };
    if hands && !typing {
        let pad = wheel.pick_pad(pads.iter().map(|(e, _)| e));
        let pad = pad.filter(|_| wheel.capture.is_none());
        let pad = pad.and_then(|e| pads.get(e).ok()).map(|(_, p)| p);
        // (Of a wheel its D-pad, as a gamepad's: no binding of a wheel's acts here.)
        let on_dpad = |f| {
            wheel.capture.is_none()
                && wheel
                    .dpad
                    .given(&crate::gamepad::MAP_PAD, |_| false)
                    .any(|g| g == (f, true))
        };
        let pressed = |f| {
            bindings::keyboard().fixed_pressed(&keys, f)
                || pad.is_some_and(|p| pad_pressed(p, f))
                || on_dpad(f)
        };
        let held = |f| {
            let key = bindings::keyboard().fixed_held(&keys, f);
            f64::from(u8::from(key)).max(pad.map_or(0.0, |p| pad_held(p, f)))
        };
        ask = asked(held, dt);
        ask.level = pressed(Function::MapLevel);
        if pressed(Function::MapNote) && !map.race.on {
            map.pin(sim);
        }
        let jump = [
            (Function::MapPrevLine, Some(false)),
            (Function::MapNextLine, Some(true)),
            (Function::MapFirst, None),
            (Function::MapLast, None),
        ];
        for (f, to) in jump.into_iter().filter(|j| pressed(j.0)) {
            let Some(c) = &map.chart else {
                map.tell("no course on this ground");
                break;
            };
            let stops = c.stops();
            // (From the line jumped to, else from what is looked at, else from under the
            // camera.)
            let here = map.under.place.as_ref();
            let here = here.and_then(|w| w.course.as_ref()).map(|c| c.1);
            let below = || c.course.locate([map.eye.pos.x, map.eye.pos.z]);
            let from = map.on.or(here).or_else(|| below().map(|n| n.0));
            let m = match to {
                Some(on) => next_stop(&stops, from.unwrap_or(0.0), on),
                None if f == Function::MapFirst => stops.first().copied(),
                None => stops.last().copied(),
            };
            if let Some(m) = m {
                map.goto_course(m, HEIGHT, HEIGHT);
            }
        }
    }
    if hands {
        if buttons.just_pressed(MouseButton::Right) {
            map.drag = true;
        }
        map.drag &= buttons.pressed(MouseButton::Right);
        if map.drag && !typing {
            let turn = DRAG.to_radians();
            ask.yaw += turn * motion.delta.x as f64;
            ask.pitch -= turn * motion.delta.y as f64;
        }
        let notches = match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y as f64,
            MouseScrollUnit::Pixel => scroll.delta.y as f64 / 40.0,
        };
        if notches != 0.0 {
            map.factor = (map.factor * NOTCH.powf(notches)).clamp(FACTORS[0], FACTORS[1]);
        }
    }

    let before = map.eye.pos;
    if !ask.still() {
        map.aim = None;
        if ask.go != DVec3::ZERO {
            map.on = None;
        }
        let v = speed(before.y - map.floor) * map.factor * ask.factor;
        map.eye.step(&ask, v, dt);
        map.vel = (map.eye.pos - before) / dt.max(1e-6);
    } else {
        map.vel = DVec3::ZERO;
    }
    if let Some(aim) = map.aim {
        // (From the ground there once it is read; until then from the nearest height the
        // course has.)
        let own = surface(sim, aim.at[0], aim.at[1], f64::INFINITY);
        let by = || map.chart.as_ref().and_then(|c| c.drawn.height_by(aim.at));
        map.eye = aim.eye(own.or_else(by).unwrap_or(map.floor));
        if own.is_some() {
            map.aim = None;
        }
    }
    let p = map.eye.pos;
    if let Some(y) = surface(sim, p.x, p.z, p.y.max(map.floor)) {
        map.floor = y;
        map.eye.pos.y = p.y.max(y + CLEAR);
    }
    if let Some((t, frames)) = map.jumped.as_mut() {
        *t += dt;
        *frames += 1;
        if map.aim.is_none() && *frames > 1 && read_round(sim, [p.x, p.z], 1.0) {
            info!(
                "course map: the 2 m ground under the camera in memory {t:.2} s after the jump, that within {ROUND:.0} m {}",
                if read_round(sim, [p.x, p.z], ROUND) { "too" } else { "not yet" }
            );
            map.jumped = None;
        }
    }
    place.hold(WHO, map.eye.pos.to_array(), map.vel.to_array());
    let at = [map.eye.pos.x, map.eye.pos.z];
    if let Some(c) = &mut map.chart {
        c.drawn
            .read(at, |p| surface(sim, p[0], p[1], f64::INFINITY));
    }
}

/// How far the gamepad holds `f` on the map (0..1), and whether a button of it was pressed for it
/// now.
fn pad_held(pad: &Gamepad, f: Function) -> f64 {
    let of_f = crate::gamepad::MAP_PAD.iter().filter(|(_, g)| *g == f);
    of_f.map(|(i, _)| i.amount(pad)).fold(0.0, f64::max)
}

fn pad_pressed(pad: &Gamepad, f: Function) -> bool {
    use crate::gamepad::PadIn;
    let now = |i: &PadIn| matches!(i, PadIn::Button(b) if pad.just_pressed(*b));
    crate::gamepad::MAP_PAD
        .iter()
        .any(|(i, g)| *g == f && now(i))
}

/// What is asked of the camera in a frame of `dt` seconds, `held` telling how far each of the
/// map's functions is (0..1).
fn asked(held: impl Fn(Function) -> f64, dt: f64) -> Ask {
    let both = |a, b| held(a) - held(b);
    let (turn, tilt) = (TURN.to_radians() * dt, TILT.to_radians() * dt);
    Ask {
        go: DVec3::new(
            both(Function::MapForward, Function::MapBack),
            both(Function::MapUp, Function::MapDown),
            both(Function::MapRight, Function::MapLeft),
        ),
        yaw: turn * both(Function::MapTurnRight, Function::MapTurnLeft),
        pitch: tilt * both(Function::MapPitchUp, Function::MapPitchDown),
        roll: tilt * both(Function::MapRollRight, Function::MapRollLeft),
        level: false,
        factor: if held(Function::MapFast) > 0.0 {
            5.0
        } else {
            1.0
        },
    }
}

/// The map's camera on the first view's, after the game's own camera system: where it is
/// drawn from this frame's origin, with the fog thinned for its height, as the globe's
/// descent; and the view a click goes by.
#[allow(clippy::type_complexity)]
fn place_camera(
    mut map: ResMut<CourseMap>,
    mut cams: Query<
        (
            &ViewId,
            &mut Transform,
            &mut Projection,
            Option<&mut DistanceFog>,
        ),
        (With<MainCamera>, With<CamState>),
    >,
    huds: Query<(&ViewId, &Camera), With<HudCamera>>,
    fog_base: Option<Res<crate::world::FogBase>>,
) {
    if !map.open {
        return;
    }
    let eye = map.eye;
    for (id, mut tf, mut proj, fog) in &mut cams {
        if *id != ViewId::FIRST {
            continue;
        }
        *tf = Transform {
            translation: crate::origin::to_render(eye.pos.x, eye.pos.y, eye.pos.z),
            rotation: eye.rot.as_quat(),
            scale: Vec3::ONE,
        };
        let mut aspect = 16.0 / 9.0;
        if let Projection::Perspective(p) = &mut *proj {
            p.fov = FOV.to_radians() as f32;
            aspect = p.aspect_ratio as f64;
        }
        if let (Some(base), Some(mut f)) = (fog_base.as_ref(), fog) {
            f.falloff = base.falloff((eye.pos.y - map.floor).max(0.0) as f32);
        }
        let Some((_, hud)) = huds.iter().find(|h| *h.0 == ViewId::FIRST) else {
            continue;
        };
        let (Some(size), Some(rect)) = (hud.physical_target_size(), hud.physical_viewport_rect())
        else {
            continue;
        };
        map.view = Some(View {
            eye: eye.pos.to_array(),
            rot: eye.rot,
            fov_y: FOV.to_radians(),
            aspect,
            rect: [
                rect.min.x as f64,
                rect.min.y as f64,
                rect.width() as f64,
                rect.height() as f64,
            ],
            size: size.to_array(),
        });
    }
}

impl CourseMap {
    /// A click on the picture's pixel `px`: the note there, its text to come; or why not.
    fn drop_at(&self, sim: &crate::sim::Sim, px: [f64; 2]) -> Result<text::Dropped, String> {
        let view = self.view.clone().ok_or("no view yet")?;
        let ground = match meets(sim, &view, px) {
            Meets::Ground(p) => p,
            none => return Err(format!("{}: no note", none.why())),
        };
        let f = self.eye.forward();
        // (30 m ahead; straight down nudged towards the picture's up, as a screenshot's, so
        // that the look camera keeps the heading.)
        let mut target = self.eye.pos + 30.0 * f;
        if f.y.abs() > 0.99 {
            target += 0.3 * (self.eye.rot * DVec3::Y);
        }
        Ok(text::Dropped {
            id: 0,
            pin: Pin {
                px: px.map(|v| v as f32),
                text: String::new(),
            },
            ground,
            target: target.to_array(),
            place: self.whereabouts(sim, [ground[0], ground[2]]),
            building: building_before(sim, view.eye, ground),
            view,
            pic: None,
            was: None,
        })
    }

    fn whereabouts(&self, sim: &crate::sim::Sim, p: [f64; 2]) -> text::Whereabouts {
        let chart = self.chart.as_ref();
        let course = chart.map(|c| (c.id.as_str(), &*c.course, &c.main));
        text::whereabouts(course, sim.roads(), p)
    }

    /// The words of a note, or of a new one, are `words` from now on: kept, or the note deleted
    /// when they are empty, the later ones a number down. (A bare pin left without words stays.)
    /// Writes the set again.
    fn keep(&mut self, note: Result<usize, Box<text::Dropped>>, words: &str) {
        let words = notes::one_line(words);
        match note {
            Err(_) if words.is_empty() => return,
            Err(mut new) => {
                new.pin.text = words;
                self.add(*new);
                return;
            }
            Ok(i) if self.notes[i].pin.text == words => return,
            Ok(i) if words.is_empty() => {
                self.notes.remove(i);
            }
            Ok(i) => {
                self.notes[i].pin.text = words;
                // (A bare pin given words has a picture of its own from then on.)
                if let Some(shared @ Pic::Pins(_)) = self.notes[i].pic {
                    self.notes[i].was = Some(shared);
                    self.own_picture(i);
                }
            }
        }
        self.write();
    }

    /// Note `i` (from 0) has a picture of its own, to be taken: by the note's number, unless an
    /// earlier one had that.
    fn own_picture(&mut self, i: usize) {
        let last = self.used.last().map_or(1, |n| n + 1);
        let n = if self.used.contains(&(i + 1)) {
            last
        } else {
            i + 1
        };
        self.used.insert(n);
        self.picture_for(i, Pic::Note(n));
    }

    fn picture_for(&mut self, i: usize, pic: Pic) {
        let n = &mut self.notes[i];
        n.pic = Some(pic);
        self.pics.push(text::Taken {
            pic,
            view: n.view.clone(),
            target: n.target,
            shows: None,
        });
    }

    /// Tells of the new notes over the control channel, with the car's state.
    fn tell_new(&mut self, sim: &crate::sim::Sim) {
        for mut note in self.untold() {
            note["car"] = crate::control::status(sim);
            notes::told(note);
        }
    }

    /// The notes to tell of: those that are new or have new words, once no picture of theirs is
    /// under way (a pin given words later has its own only when the flying is over: until then the
    /// one it was in). As `notes` tells of a set, but for the car.
    fn untold(&mut self) -> Vec<serde_json::Value> {
        let Some((dir, base)) = self.set.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (i, n) in self.notes.iter().enumerate() {
            let Some(pic) = n.pic else {
                continue;
            };
            // (No picture is taken while the text cannot be written: that is among the problems.)
            let coming = (self.saved && self.pending.contains(&pic))
                || self.picture.as_ref().is_some_and(|p| p.pic == pic);
            if coming || self.told.get(&n.id) == Some(&n.pin.text) {
                continue;
            }
            let (lines, there) = text::alone(base, i, &self.notes, &self.pics);
            let mut files = Vec::from_iter(self.saved.then(|| format!("{base}.txt")));
            files.extend(there.map(|p| p.file(base)));
            out.push(serde_json::json!({
                "folder": dir.display().to_string(),
                "files": files,
                "notes": lines,
                "problems": self.problems,
            }));
            self.told.insert(n.id, n.pin.text.clone());
        }
        out
    }

    /// What the middle of the picture shows: its ground's place (x, z), and how the camera is turned.
    /// Before the ground there is read it is the point the camera was sent to; flown elsewhere, the
    /// ground is taken as level at the course's nearest height, so the place is a rough one. With the
    /// sky in the middle, or that level met too flat to say where, it is the camera's own.
    pub fn middle(&self, sim: &crate::sim::Sim) -> ([f64; 2], DQuat) {
        let ground = self.view.as_ref().and_then(|v| {
            let [x, y, w, h] = v.rect;
            match meets(sim, v, [x + 0.5 * w, y + 0.5 * h]) {
                Meets::Ground(p) => Some([p[0], p[2]]),
                _ => None,
            }
        });
        let (p, f) = (self.eye.pos, self.eye.forward());
        let level = |y: f64| {
            let down = (p.y - y).max(0.0) / -f.y;
            [p.x + f.x * down, p.z + f.z * down]
        };
        let far = || {
            let first = (f.y < -0.1).then(|| level(self.floor))?;
            let by = self.chart.as_ref().and_then(|c| c.drawn.height_by(first));
            Some(by.map_or(first, level))
        };
        (ground.or(self.aim.map(|a| a.at)).or_else(far).unwrap_or([p.x, p.z]), self.eye.rot)
    }

    fn view_of(&self, pic: Pic) -> Option<&View> {
        self.pics.iter().find(|t| t.pic == pic).map(|t| &t.view)
    }

    fn add(&mut self, mut new: text::Dropped) {
        let bare = new.pin.text.is_empty();
        let last = self.notes.last().filter(|n| n.pin.text.is_empty());
        let last = last.map(|n| DVec3::from(n.ground));
        if bare && last.is_some_and(|p| p.distance(DVec3::from(new.ground)) <= TWICE) {
            self.tell("already pinned");
            return;
        }
        self.ids += 1;
        new.id = self.ids;
        let i = self.notes.len();
        self.notes.push(new);
        // (A browser has no files.)
        if cfg!(not(target_arch = "wasm32")) {
            let ground = self.notes[i].ground;
            let shared = |t: &&text::Taken| matches!(t.pic, Pic::Pins(_));
            let last = self.pics.iter().rev().find(shared);
            match last.filter(|t| text::shows(&t.view, ground)).map(|t| t.pic) {
                // (A bare pin the last shared picture shows is in that one, taken again at the
                // end.)
                Some(pic) if bare => self.notes[i].pic = Some(pic),
                _ => {
                    if bare {
                        self.pins += 1;
                        self.picture_for(i, Pic::Pins(self.pins));
                    } else {
                        self.own_picture(i);
                    }
                    self.pending.extend(self.notes[i].pic);
                }
            }
        }
        self.write();
    }

    /// A pin without words on the ground under the cross-hair.
    fn pin(&mut self, sim: &crate::sim::Sim) {
        let Some(r) = self.view.as_ref().map(|v| v.rect) else {
            return;
        };
        match self.drop_at(sim, [r[0] + 0.5 * r[2], r[1] + 0.5 * r[3]]) {
            Ok(d) => self.add(d),
            Err(why) => self.tell(why),
        }
    }

    /// The file of picture `p` is there, whole, in the old one's place: it shows what was seen when
    /// it was asked for, in the window as it was then.
    fn land(&mut self, pic: Pic, view: &View, shows: Vec<text::Mark>) {
        let Some(t) = self.pics.iter_mut().find(|t| t.pic == pic) else {
            return;
        };
        let resized = t.view.size != view.size || t.view.rect != view.rect;
        (t.view.size, t.view.rect, t.view.aspect) = (view.size, view.rect, view.aspect);
        t.shows = Some(shows);
        let lens = lens(&t.view, 1.0);
        for n in self.notes.iter_mut().filter(|n| n.pic == Some(pic)) {
            n.was = None;
            if let Some(p) = lens.point(n.ground).filter(|_| resized) {
                n.pin.px = [p.x, p.y];
            }
        }
        self.save();
    }

    /// Writes the visit's set, new or again, and says so.
    fn write(&mut self) {
        self.save();
        // (A problem being told of stays on the screen.)
        if !self.saved || self.say.as_ref().is_some_and(|s| s.1 > SAY_S) {
            return;
        }
        let n = self.notes.len();
        if let Some((dir, base)) = &self.set {
            let file = dir.join(format!("{base}.txt"));
            let s = if n == 1 { "" } else { "s" };
            self.tell(format!("{n} note{s} in {}", file.display()));
        }
    }

    /// The visit's set as it is now, in its file. What is there is always a whole text and true:
    /// it is put in the old one's place at once, and a file it no longer names goes after it.
    fn save(&mut self) {
        // (A picture no note is in, nor waits in, goes.)
        let notes = &self.notes;
        let used = |t: &text::Taken| {
            let its = |n: &text::Dropped| n.pic == Some(t.pic) || n.was == Some(t.pic);
            notes.iter().any(its)
        };
        let (kept, gone) = std::mem::take(&mut self.pics)
            .into_iter()
            .partition::<Vec<_>, _>(used);
        self.pics = kept;
        self.pending
            .retain(|p| self.pics.iter().any(|t| t.pic == *p));
        if self.set.is_none() {
            let (stamp, taken) = crate::clock::now_stamp();
            #[cfg(not(target_arch = "wasm32"))]
            let dir = notes::notes_dir_here();
            #[cfg(target_arch = "wasm32")]
            let dir = PathBuf::new();
            // (A free name: an earlier set is never written over.)
            let free = |b: &str| {
                let pics = dir.join(format!("{b}.png"));
                !dir.join(format!("{b}.txt")).exists() && !pics.exists()
            };
            let names = (1..).map(|n| match n {
                1 => format!("shot-{stamp}"),
                n => format!("shot-{stamp}-n{n}"),
            });
            let base = names.into_iter().find(|b| free(b)).unwrap_or_default();
            self.taken = taken;
            self.set = Some((dir, base));
        }
        let Some((dir, base)) = self.set.clone() else {
            return;
        };
        let taken = gone.iter().filter(|t| t.shows.is_some());
        self.gone.extend(taken.map(|t| t.pic.file(&base)));
        if let Some(v) = &self.view {
            self.head.size = v.size;
        }
        let course = self.chart.as_ref().map(|c| {
            let r = &c.course;
            (c.id.clone(), c.name.clone(), r.version.clone(), r.length())
        });
        let head = text::Head {
            taken: self.taken.clone(),
            scene: self.head.scene.clone(),
            course,
            size: self.head.size,
            quality: self.head.quality.clone(),
            fps: self.fps,
            problems: self.problems.clone(),
        };
        if cfg!(target_arch = "wasm32") {
            // (A browser has no files.)
            self.pending.clear();
            self.clip = Some(text::set_text("", &head, &self.notes, &[]));
            return;
        }
        let file = dir.join(format!("{base}.txt"));
        let text = text::set_text(&base, &head, &self.notes, &self.pics);
        let part = dir.join(format!("{base}.txt.part"));
        let written = std::fs::create_dir_all(&dir)
            .and_then(|_| std::fs::write(&part, text))
            .and_then(|_| std::fs::rename(&part, &file));
        self.saved = written.is_ok();
        if let Err(e) = written {
            self.problem(format!("cannot write {}: {e}", file.display()));
            return;
        }
        for name in std::mem::take(&mut self.gone) {
            let old = dir.join(name);
            match std::fs::remove_file(&old) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    self.problem(format!("cannot delete {}: {e}", old.display()));
                }
                _ => {}
            }
        }
    }
}

/// What of a set's head the game knows, not the map.
#[derive(Default)]
struct Head {
    scene: String,
    quality: String,
    /// The window as last seen.
    size: [u32; 2],
}

impl CourseMap {
    /// Whether what is seen now is the scene as it is: some frames since the camera jumped, the
    /// ground read round the camera and the point looked at, and all of it drawn.
    fn settled(&self, sim: &crate::sim::Sim, frames: u32) -> bool {
        let p = self.eye.pos;
        let f = self.eye.forward();
        let down = (p.y - self.floor).max(0.0) / (-f.y).max(0.1);
        let at = [p.x + f.x * down, p.z + f.z * down];
        frames > FRAMES
            && self.aim.is_none()
            && read_round(sim, [p.x, p.z], ROUND)
            && read_round(sim, at, ROUND)
            && crate::world_view::settled()
    }
}

/// The notes' pictures, one after the other, each from its own view: that of a note just kept in the
/// frame after, when its text box is gone; from farther away once the view is settled. Each is
/// waited for until its file is there.
fn pictures(
    mut commands: Commands,
    mut map: ResMut<CourseMap>,
    sim: Res<crate::SimRes>,
    time: Res<Time<Real>>,
    clipboard: Option<ResMut<bevy::clipboard::Clipboard>>,
) {
    let map = &mut *map;
    if let Some(text) = map.clip.take() {
        let copied = clipboard.is_some_and(|mut c| c.set_text(text.clone()).is_ok());
        match copied {
            true => map.tell(format!("{} notes sent to the clipboard", map.notes.len())),
            false => map.problem(format!("the notes could not be copied: {text}")),
        }
    }
    if map.picture.is_none() && map.saved {
        let next = map.pending.pop_front();
        map.picture = next.map(|pic| Picture {
            pic,
            far: map.view_of(pic).is_none_or(|v| {
                let [near, turned] = HERE;
                let eye = DVec3::from(v.eye);
                map.eye.pos.distance(eye) > near || map.eye.rot.angle_between(v.rot) > turned
            }),
            waited: (0.0, 0),
            asked: None,
            then: None,
            file: Arc::default(),
        });
    } else if let Some(mut p) = map.picture.take() {
        if !take(
            map,
            &mut p,
            &sim.0,
            time.delta_secs_f64(),
            &mut commands,
        ) {
            map.picture = Some(p);
        }
    }
    map.tell_new(&sim.0);
    let busy = map.busy();
    if notes::MAP_BUSY.load(Ordering::SeqCst) != busy {
        notes::MAP_BUSY.store(busy, Ordering::SeqCst);
    }
}

/// A frame of picture `p`. Whether it is over, its file there or a problem told.
fn take(
    map: &mut CourseMap,
    p: &mut Picture,
    sim: &crate::sim::Sim,
    dt: f64,
    commands: &mut Commands,
) -> bool {
    let Some((dir, base)) = map.set.clone() else {
        return true;
    };
    let pic = p.pic;
    let file = dir.join(pic.file(&base));
    let Some(frames) = p.asked.as_mut() else {
        p.waited.0 += dt;
        p.waited.1 += 1;
        if p.far && !map.settled(sim, p.waited.1) {
            if p.waited.0 <= GIVE_UP {
                return false;
            }
            map.problem(format!(
                "the picture of {pic}: the ground there was not all read and drawn in {GIVE_UP:.0} s"
            ));
            map.write();
        }
        let Some(seen) = map.view.as_ref().or(map.view_of(pic)).cloned() else {
            return true;
        };
        p.then = Some((seen, text::marks(&map.notes, pic)));
        // (Beside the file it replaces, and in its place once it is whole.)
        let part = file.with_extension("part.png");
        let _ = std::fs::remove_file(&part);
        let state = p.file.clone();
        crate::picture::save(commands, part.clone(), move || {
            let there = whole(&part) && std::fs::rename(&part, &file).is_ok();
            if !there {
                let _ = std::fs::remove_file(&part);
            }
            state.store(if there { SAVED } else { NOT_SAVED }, Ordering::SeqCst);
        });
        p.asked = Some(0);
        return false;
    };
    *frames += 1;
    let what = match p.file.load(Ordering::SeqCst) {
        SAVED => {
            if let Some((view, marks)) = p.then.take() {
                map.land(pic, &view, marks);
            }
            return true;
        }
        COMING_IN if *frames <= PICTURE_FRAMES => return false,
        COMING_IN => "captured",
        _ => "saved",
    };
    map.problem(format!("the picture of {pic} was not {what}"));
    map.write();
    true
}

/// The scripted notes, one after the other: over the course at its distance, the ground there
/// read and drawn, the note dropped on the point's pixel, its picture taken. And the option's
/// first view: there once its ground is.
fn script(
    mut map: ResMut<CourseMap>,
    sim: Res<crate::SimRes>,
    time: Res<Time<Real>>,
    mut first: Local<(f64, u32)>,
    (meter, mut metered): (
        Query<(), With<bevy::post_process::auto_exposure::AutoExposure>>,
        Local<f64>,
    ),
) {
    if !map.open {
        return;
    }
    let map = &mut *map;
    let sim = &sim.0;
    if coming() {
        let (t, frames) = &mut *first;
        *t += time.delta_secs_f64();
        *frames += 1;
        if (map.settled(sim, *frames) || *t > GIVE_UP) && !map.script_race(sim) {
            info!("course map: the first view after {t:.1} s, {frames} frames");
            COMING.store(false, Ordering::SeqCst);
        }
        return;
    }
    if map.shooting() {
        return;
    }
    if map.script.is_some() && !meter.is_empty() && *metered < METER_S {
        *metered += time.delta_secs_f64();
        return;
    }
    let Some(mut s) = map.script.take() else {
        return;
    };
    let Some((km, words)) = s.left.front().cloned() else {
        if !std::mem::replace(&mut s.finished, true) {
            map.finish();
            map.script = Some(s);
            return;
        }
        // (The run may end; the set has every problem, the last note's too.)
        if !map.problems.is_empty() {
            map.write();
            error!(
                "course map: {} scripted notes kept, {} problems: {}",
                map.notes.len(),
                map.problems.len(),
                map.problems.join("; ")
            );
            FAILED.store(true, Ordering::SeqCst);
        }
        return;
    };
    let m = 1000.0 * km;
    match s.since.as_mut() {
        None => {
            let ends = map.chart.as_ref();
            let ends = ends.map(|c| [-c.course.at_line, c.course.length()]);
            let why = match ends {
                Some([from, to]) if m < from || m > to + 0.5 => {
                    Some(format!("the course is {:.3} km long: no note", to / 1000.0))
                }
                None => Some("no course on this ground: no note".into()),
                _ if !map.goto_course(m, HEIGHT, STEEP * HEIGHT) => {
                    Some("the course has no point there: no note".into())
                }
                _ => None,
            };
            match why {
                None => s.since = Some((0.0, 0)),
                Some(why) => {
                    map.problem(format!("km {km}: {why}"));
                    s.left.pop_front();
                }
            }
        }
        Some((t, frames)) => {
            *t += time.delta_secs_f64();
            *frames += 1;
            let there = map.settled(sim, *frames);
            if there || *t > GIVE_UP {
                if !there {
                    map.problem(format!(
                        "km {km}: the ground there was not all read and drawn in {GIVE_UP:.0} s"
                    ));
                }
                s.since = None;
                s.left.pop_front();
                let dropped = map
                    .course_pixel(sim, m)
                    .ok_or("the point is not in view".to_string())
                    .and_then(|px| map.drop_at(sim, px));
                match dropped {
                    Ok(d) => {
                        let off = map.off_the_point(&d, m);
                        match words.as_str() {
                            text::BARE => map.add(d),
                            _ => map.keep(Err(Box::new(d)), &words),
                        }
                        if let Some(off) = off.filter(|d| *d > LANDED) {
                            let k = map.notes.len();
                            map.problem(format!(
                                "note {k} (km {km}): the ground met is {off:.1} m from the course's point"
                            ));
                        }
                    }
                    Err(e) => map.problem(format!("km {km}: {e}")),
                }
            }
        }
    }
    map.script = Some(s);
}

impl CourseMap {
    /// How far over the ground `d` lies from the course's point at `m` metres [m].
    fn off_the_point(&self, d: &text::Dropped, m: f64) -> Option<f64> {
        let ([x, z], _) = self.chart.as_ref()?.course.point_at(m)?;
        Some((d.ground[0] - x).hypot(d.ground[2] - z))
    }

    /// The picture's pixel the course's point at `m` metres is seen on.
    fn course_pixel(&self, sim: &crate::sim::Sim, m: f64) -> Option<[f64; 2]> {
        let c = &self.chart.as_ref()?.course;
        let v = self.view.as_ref()?;
        let ([x, z], _) = c.point_at(m.clamp(-c.at_line, c.length()))?;
        let y = surface(sim, x, z, f64::INFINITY)?;
        // (In the picture's pixels: a lens on its rectangle.)
        let p = lens(v, 1.0).point([x, y, z])?;
        Some([p.x as f64, p.y as f64])
    }
}

/// The view's lens in points, `ppp` pixels each.
fn lens(v: &View, ppp: f32) -> draw::Lens {
    let [x, y, w, h] = v.rect.map(|r| r as f32 / ppp);
    let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
    draw::Lens::new(DVec3::from(v.eye), v.rot, v.fov_y, v.aspect, rect)
}

/// What is drawn over the view: the course, the pins and the text box, the cross-hair with
/// what it is on, the keys; and the clicks.
#[allow(clippy::too_many_arguments)]
pub(crate) fn map_ui(
    mut contexts: EguiContexts,
    mut map: ResMut<CourseMap>,
    mut cap: ResMut<crate::UiCapture>,
    sim: Res<crate::SimRes>,
    wheel: Res<crate::wheel::WheelState>,
    mut frame: Local<u32>,
) -> Result {
    if !map.open || !map.applied {
        return Ok(());
    }
    // (No key and no button is the game's.)
    cap.keyboard = true;
    cap.pointer = true;
    let map = &mut *map;
    let sim = &sim.0;
    let Some(view) = map.view.clone() else {
        return Ok(());
    };
    let ctx = contexts.ctx_mut()?.clone();
    let ppp = ctx.pixels_per_point();
    let screen = ctx.content_rect();
    let lens = lens(&view, ppp);
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("course_map"));
    let painter = ctx.layer_painter(layer).with_clip_rect(lens.rect);
    if let Some(c) = &map.chart {
        c.drawn.paint(&painter, &lens, map.floor);
    }

    // (Ten times a second: a long ray's march is a good part of a millisecond.)
    *frame += 1;
    if *frame % 6 == 0 || map.under.words.is_empty() {
        let mid = [
            view.rect[0] + 0.5 * view.rect[2],
            view.rect[1] + 0.5 * view.rect[3],
        ];
        map.under = match meets(sim, &view, mid) {
            Meets::Ground(p) => {
                let w = map.whereabouts(sim, [p[0], p[2]]);
                Under {
                    words: under_words(&w),
                    place: Some(w),
                }
            }
            none => Under {
                words: none.why().into(),
                place: None,
            },
        };
    }

    egui::Area::new(egui::Id::new("course_map"))
        .order(egui::Order::Foreground)
        .fixed_pos(lens.rect.min)
        .show(&ctx, |ui| {
            // (The view alone: the telemetry panel under it keeps its clicks.)
            let catcher = ui.allocate_rect(lens.rect, egui::Sense::click());
            let clicked = catcher.clicked();
            let esc = ctx.input(|i| crate::panel_keys::fixed_typed(i, Function::Back));
            // The pins, on the ground they were dropped on.
            let seen = |g: [f64; 3]| lens.point(g).filter(|p| lens.rect.contains(*p));
            let pins: Vec<Option<egui::Pos2>> = map.notes.iter().map(|n| seen(n.ground)).collect();
            let mut closed = None;
            if let Some(e) = map.edit.as_mut() {
                let at = match &e.note {
                    Ok(i) => pins[*i],
                    Err(new) => seen(new.ground),
                };
                let c = at.unwrap_or(lens.rect.center());
                if e.note.is_err() {
                    notes::paint_pin(&painter, c, map.notes.len() + 1);
                }
                let r = notes::beside(c, egui::vec2(300.0, 22.0), screen);
                let hint = crate::controls::keymap::fixed_first(Function::Accept);
                let te = ui.put(
                    r,
                    egui::TextEdit::singleline(&mut e.buf)
                        .id(egui::Id::new(("course_map_note", e.serial)))
                        .hint_text(format!("note ({hint} keeps it)"))
                        .desired_width(300.0),
                );
                if e.focus {
                    te.request_focus();
                    e.focus = false;
                } else if esc {
                    // (The box alone: the text as it was, a new note gone.)
                    closed = Some(false);
                } else if te.lost_focus() || clicked {
                    closed = Some(true);
                }
            }
            for (i, p) in pins.iter().enumerate() {
                let editing = map
                    .edit
                    .as_ref()
                    .is_some_and(|e| matches!(e.note, Ok(k) if k == i));
                if let Some(p) = p {
                    if !editing {
                        // (A bare pin has its number alone.)
                        notes::paint_label(&painter, *p, &map.notes[i].pin.text, screen);
                    }
                    notes::paint_pin(&painter, *p, i + 1);
                }
            }
            if map.race.on {
                editor::ui(ui, map, sim, &view, &lens, ppp, &painter, &catcher);
                if map.go.is_some() {
                    go_ui(ui, map, lens.rect, esc, clicked);
                }
                return;
            }
            if let Some(kept) = closed {
                if let Some(e) = map.edit.take().filter(|_| kept) {
                    map.keep(e.note, &e.buf);
                }
                return;
            }
            if map.go.is_some() {
                go_ui(ui, map, lens.rect, esc, clicked);
                return;
            }
            let at = catcher.interact_pointer_pos().filter(|_| clicked);
            let (Some(pos), None, false) = (at, &map.edit, map.shooting()) else {
                return;
            };
            let hit = |(i, p): &(usize, &Option<egui::Pos2>)| {
                p.is_some_and(|p| p.distance(pos) <= notes::pin_r(i + 1))
            };
            let note = match pins.iter().enumerate().rev().find(hit) {
                Some((i, _)) => Ok(i),
                None => match map.drop_at(sim, [(pos.x * ppp) as f64, (pos.y * ppp) as f64]) {
                    Ok(d) => Err(Box::new(d)),
                    Err(why) => {
                        map.tell(why);
                        return;
                    }
                },
            };
            map.serial += 1;
            map.edit = Some(Edit {
                buf: note
                    .as_ref()
                    .map_or(String::new(), |i| map.notes[*i].pin.text.clone()),
                note,
                focus: true,
                serial: map.serial,
            });
        });

    // (A note's picture has its pin where the cross-hair would lie, and no message.)
    let shooting = map.holding();
    if !shooting {
        draw::cross(&painter, lens.rect.center());
    }
    let light = egui::Color32::from_rgb(242, 242, 247);
    let dim = egui::Color32::from_rgb(178, 182, 198);
    let mut lines = if map.race.on {
        editor::head(map).to_vec()
    } else {
        vec![(
            match &map.chart {
                Some(c) => format!("{}  {:.2} km", c.name, c.course.length() / 1000.0),
                None => "no course on this ground".into(),
            },
            crate::run_hud::GOLD,
        )]
    };
    lines.push((map.under.words.clone(), light));
    if let Some([lat, lon]) = map.under.place.as_ref().and_then(|p| p.latlon) {
        lines.push((format!("lat {lat:.6}  lon {lon:.6}"), dim));
    }
    let height = map.eye.pos.y - map.floor;
    lines.push((
        format!(
            "{height:.0} m over the ground, {:.0} m/s",
            speed(height) * map.factor
        ),
        dim,
    ));
    let corner = lens.rect.min + egui::vec2(12.0, 12.0);
    draw::plate(&painter, corner, egui::Align2::LEFT_TOP, &lines);
    let foot = lens.rect.center_bottom() - egui::vec2(0.0, 10.0);
    let keys = if map.race.on {
        editor::foot(&painter, foot, lens.rect.width() - 24.0, map)
    } else {
        let keys: Vec<_> = keys_line(&wheel.keys).into_iter().map(|k| (k, dim)).collect();
        draw::row(&painter, foot, egui::Align2::CENTER_BOTTOM, lens.rect.width() - 24.0, &keys).0
    };
    let mut say = map.say.as_ref().filter(|_| !shooting).map(|s| s.0.clone());
    let asked = map.picture.as_ref().and_then(|p| p.asked);
    if map.finishing && asked.is_none() {
        let n = map.pending.len() + usize::from(map.picture.is_some());
        let s = if n == 1 { "" } else { "s" };
        let key = crate::controls::keymap::fixed_first(Function::Back);
        let does = if map.quitting {
            "quits at once"
        } else {
            "leaves them"
        };
        say = Some(format!("{n} picture{s} being finished ({key} {does})"));
    }
    if let Some(s) = say {
        let at = keys.center_top() - egui::vec2(0.0, 8.0);
        draw::plate(&painter, at, egui::Align2::CENTER_BOTTOM, &[(s, light)]);
    }
    Ok(())
}

/// The box of where to go, at the top of the view: a line to type in, and what it may mean.
fn go_ui(ui: &mut egui::Ui, map: &mut CourseMap, view: egui::Rect, esc: bool, clicked: bool) {
    use crate::controls::keymap::fixed_first;
    use crate::panel_keys::fixed_typed;
    let Some(g) = map.go.as_mut() else {
        return;
    };
    let typed = |f| ui.ctx().input(|i| fixed_typed(i, f));
    let (up, down, enter) = (
        typed(Function::Up),
        typed(Function::Down),
        typed(Function::Accept),
    );
    let wide = 380.0_f32.min(view.width() - 20.0);
    let top = view.center_top() + egui::vec2(-0.5 * wide, 70.0);
    let at = |row: usize| {
        let y = 32.0 + 24.0 * row as f32;
        egui::Rect::from_min_size(top + egui::vec2(0.0, y), egui::vec2(wide, 22.0))
    };
    let found = goto::best(&g.spots, &g.buf);
    let km = goto::number(&g.buf);
    let mut rows: Vec<String> = found.iter().map(|i| g.spots[*i].line()).collect();
    if let Some(km) = km {
        rows = vec![format!("km {km} of the course")];
    } else if rows.is_empty() && !g.buf.trim().is_empty() {
        rows = vec!["nothing here is called that".into()];
    }
    let last = rows.len().saturating_sub(1);
    g.row = match (up, down) {
        (true, false) => g.row.saturating_sub(1),
        (false, true) => g.row + 1,
        _ => g.row,
    }
    .min(last);
    let plate = egui::Rect::from_min_max(top, at(rows.len()).left_top() + egui::vec2(wide, 0.0));
    ui.painter()
        .rect_filled(plate.expand(8.0), 6.0, crate::help::PANEL);
    let line = egui::Rect::from_min_size(top, egui::vec2(wide, 24.0));
    let hint = format!(
        "go to: a km, a line, a place, a street ({} goes)",
        fixed_first(Function::Accept)
    );
    let te = ui.put(
        line,
        egui::TextEdit::singleline(&mut g.buf)
            .id(egui::Id::new("course_map_go"))
            .hint_text(hint)
            .desired_width(wide),
    );
    if g.focus || !te.has_focus() {
        te.request_focus();
        g.focus = false;
    }
    if te.changed() {
        g.row = 0;
    }
    let mut chosen = None;
    for (i, words) in rows.into_iter().enumerate() {
        let on = i == g.row;
        let r = ui.put(at(i), egui::Button::selectable(on, words).truncate());
        if r.clicked() {
            chosen = Some(i);
        }
    }
    if let Some(i) = chosen {
        g.row = i;
    }
    if esc || clicked {
        map.go = None;
    } else if enter || chosen.is_some() {
        map.go();
    }
}

/// The cross-hair's place in words.
fn under_words(w: &text::Whereabouts) -> String {
    let mut out = Vec::new();
    if let Some((_, m, off, way)) = &w.course {
        out.push(format!("km {:.3}", m / 1000.0));
        out.push(format!("{off:.1} m off"));
        out.push(match way.as_str() {
            text::MAIN => "main way".into(),
            text::NONE => "on no way".into(),
            name => name.to_string(),
        });
    }
    out.extend(w.street.clone());
    if out.is_empty() {
        out.push("no street here".into());
    }
    out.join("  |  ")
}

/// The keys, each with its words.
fn keys_line(map: &crate::controls::keymap::KeyMap) -> Vec<String> {
    use crate::controls::keymap::fixed_first as k;
    use Function as F;
    // (Four keys of one kind, the arrows, by the word they share.)
    let all = |fs: &[F]| {
        let names: Vec<String> = fs.iter().map(|f| k(*f)).collect();
        let last = |n: &String| n.split_once(' ').map(|w| w.1.to_string());
        match last(&names[0]) {
            Some(w) if names.iter().all(|n| last(n).as_ref() == Some(&w)) => format!("{w}s"),
            _ => names.join(" "),
        }
    };
    let mut leave = map.caps(F::CourseMap);
    leave.push(k(F::Back));
    vec![
        format!(
            "{} fly",
            all(&[F::MapForward, F::MapLeft, F::MapBack, F::MapRight])
        ),
        format!("{} up / down", all(&[F::MapUp, F::MapDown])),
        format!(
            "right drag, {} turn",
            all(&[
                F::MapTurnLeft,
                F::MapTurnRight,
                F::MapPitchUp,
                F::MapPitchDown
            ])
        ),
        format!("{} roll", all(&[F::MapRollLeft, F::MapRollRight])),
        format!("{} level", k(F::MapLevel)),
        format!("wheel, {} speed", k(F::MapFast)),
        "click note".into(),
        format!("{} go to", k(F::MapGoTo)),
        format!("{} make a race", k(F::MapRace)),
        format!("{} lines", all(&[F::MapPrevLine, F::MapNextLine])),
        format!("{} start / finish", all(&[F::MapFirst, F::MapLast])),
        format!("{} leave", leave.join(" ")),
    ]
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The game's long race, on made-up streets.
    pub(crate) fn resolved() -> Resolved {
        crate::road_course::made("coast")
    }

    #[test]
    fn the_options_value() {
        let o = |km, height| {
            Ok(Open {
                km: Some(km),
                height,
            })
        };
        assert_eq!(parse_option("24.1"), o(24.1, None));
        assert_eq!(parse_option(" 0, 600"), o(0.0, Some(600.0)));
        for wrong in ["", "x", "1,", "1,2,3", "1,0", "nan", "1,1e9"] {
            assert!(parse_option(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_speed_follows_the_height() {
        assert_eq!(speed(-3.0), 5.0);
        assert_eq!(speed(1.0), 5.0);
        assert_eq!(speed(120.0), 240.0);
        // 24 km in ten seconds from 1200 m.
        assert_eq!(24_000.0 / speed(1200.0), 10.0);
        assert_eq!(speed(9000.0), 3000.0);
    }

    fn near(a: DVec3, b: DVec3) {
        assert!((a - b).length() < 1e-9, "{a} {b}");
    }

    /// Flying goes over the ground whichever way the camera looks: forward along its heading
    /// at the same height, right to its right, no faster on two keys.
    #[test]
    fn flying_is_level() {
        let east = Eye::looking(DVec3::new(0.0, 100.0, 0.0), DVec3::new(100.0, 0.0, 0.0));
        let go = |e: Eye, go: DVec3| {
            let mut e = e;
            let from = e.pos;
            let ask = Ask {
                go,
                ..Ask::default()
            };
            e.step(&ask, 10.0, 0.5);
            e.pos - from
        };
        near(go(east, DVec3::X), DVec3::new(5.0, 0.0, 0.0));
        near(go(east, DVec3::Z), DVec3::new(0.0, 0.0, 5.0));
        near(go(east, DVec3::Y), DVec3::new(0.0, 5.0, 0.0));
        let both = go(east, DVec3::new(1.0, 0.0, 1.0));
        assert!((both.length() - 5.0).abs() < 1e-9);
        // Straight down, north up: forward is north; upside down is no matter.
        let down = Eye::looking(DVec3::new(0.0, 100.0, 0.0), DVec3::ZERO);
        near(go(down, DVec3::X), DVec3::new(0.0, 0.0, -5.0));
        near(go(down, DVec3::Z), DVec3::new(5.0, 0.0, 0.0));
    }

    /// Turning is about the vertical, pitch about the camera's own right, roll about its look;
    /// level takes the roll out and leaves the look.
    #[test]
    fn turns_compose_and_level_takes_the_roll_out() {
        let north = Eye::looking(DVec3::ZERO, DVec3::NEG_Z);
        let turn = |e: &mut Eye, yaw: f64, pitch: f64, roll: f64, level: bool| {
            let ask = Ask {
                yaw: yaw.to_radians(),
                pitch: pitch.to_radians(),
                roll: roll.to_radians(),
                level,
                ..Ask::default()
            };
            e.step(&ask, 0.0, 0.0);
        };
        let mut e = north;
        turn(&mut e, 90.0, 0.0, 0.0, false);
        near(e.forward(), DVec3::X);
        turn(&mut e, 0.0, -45.0, 0.0, false);
        let r = std::f64::consts::FRAC_1_SQRT_2;
        near(e.forward(), DVec3::new(r, -r, 0.0));
        // Still level after a turn while it looks down.
        turn(&mut e, 90.0, 0.0, 0.0, false);
        near(e.forward(), DVec3::new(0.0, -r, r));
        assert!((e.rot * DVec3::X).y.abs() < 1e-9);
        // To the right: its right side down.
        turn(&mut e, 0.0, 0.0, 30.0, false);
        near(e.forward(), DVec3::new(0.0, -r, r));
        assert!((e.rot * DVec3::X).y < -0.1);
        turn(&mut e, 0.0, 0.0, 0.0, true);
        near(e.forward(), DVec3::new(0.0, -r, r));
        assert!((e.rot * DVec3::X).y.abs() < 1e-9);
        assert!((e.rot * DVec3::Y).y > 0.0);
        // Pitch and its opposite, roll and its opposite: back where it was.
        let before = e;
        turn(&mut e, 0.0, 20.0, 0.0, false);
        turn(&mut e, 0.0, -20.0, 0.0, false);
        turn(&mut e, 0.0, 0.0, 70.0, false);
        turn(&mut e, 0.0, 0.0, -70.0, false);
        near(e.forward(), before.forward());
        // Straight down, level keeps the heading.
        let mut down = Eye::looking(DVec3::Y, DVec3::ZERO);
        turn(&mut down, 90.0, 0.0, 0.0, true);
        near(down.heading(), DVec3::X);
        near(down.forward(), DVec3::NEG_Y);
    }

    /// A jump's view: as far behind the point as over it, looking at it.
    #[test]
    fn a_jump_looks_at_its_point() {
        let aim = Aim {
            at: [500.0, -200.0],
            dir: [0.0, -1.0],
            height: 120.0,
            back: 120.0,
        };
        let e = aim.eye(30.0);
        near(e.pos, DVec3::new(500.0, 150.0, -80.0));
        let to = DVec3::new(500.0, 30.0, -200.0) - e.pos;
        near(e.forward(), to.normalize());
        near(e.heading(), DVec3::NEG_Z);
        let steep = Aim { back: 30.0, ..aim };
        near(steep.eye(30.0).pos, DVec3::new(500.0, 150.0, -170.0));
    }

    #[test]
    fn the_lines_before_and_after() {
        let stops = [0.0, 1000.0, 2500.0];
        for (m, on, want) in [
            (0.0, true, 1000.0),
            (1000.0, true, 2500.0),
            (1000.0, false, 0.0),
            (1200.0, false, 1000.0),
            (2500.0, true, 2500.0),
            (0.0, false, 0.0),
            (-3.0, true, 0.0),
        ] {
            assert_eq!(next_stop(&stops, m, on), Some(want), "{m} {on}");
        }
        assert_eq!(next_stop(&[], 0.0, true), None);
    }

    /// `point_at` is the way back from `locate`, on the climb, the route and the way in; the
    /// main way goes through the same points.
    #[test]
    fn a_point_along_the_course_is_found_again() {
        let r = resolved();
        let main = r.main_way();
        assert!((main.len() - r.length() - r.at_line).abs() < 1.0);
        let n = 500;
        for k in 0..=n {
            let m = -r.at_line + (r.length() + r.at_line) * k as f64 / n as f64;
            let (p, d) = r.point_at(m).unwrap();
            assert!((d[0].hypot(d[1]) - 1.0).abs() < 1e-9);
            let (at, off) = r.locate(p).unwrap();
            assert!(off < 0.06, "{m}: {off} m off");
            // (Where the course passes the same spot twice, or by itself, either will do.)
            let q = r.point_at(at).unwrap().0;
            assert!(
                (at - m).abs() < 0.2 || (q[0] - p[0]).hypot(q[1] - p[1]) < 0.2,
                "{m}: found at {at}"
            );
            assert!(main.nearest(p).unwrap().1 < 0.06);
        }
        // The lines lie across it.
        let mid = |l: [[f64; 2]; 2]| [0.5 * (l[0][0] + l[1][0]), 0.5 * (l[0][1] + l[1][1])];
        for (m, l) in [(0.0, r.start_line), (r.length(), r.finish_line)] {
            let (p, q) = (r.point_at(m).unwrap().0, mid(l));
            assert!((p[0] - q[0]).hypot(p[1] - q[1]) < 5.0, "{m}");
        }
    }

    /// A pin at `g` on the ground, seen by a camera over it.
    fn dropped(g: [f64; 3], words: &str) -> text::Dropped {
        text::Dropped {
            id: 0,
            pin: Pin {
                px: [800.0, 450.0],
                text: words.into(),
            },
            ground: g,
            view: View {
                eye: [g[0], g[1] + 100.0, g[2]],
                rot: DQuat::IDENTITY,
                fov_y: 1.0,
                aspect: 16.0 / 9.0,
                rect: [0.0, 0.0, 1600.0, 900.0],
                size: [1600, 900],
            },
            target: g,
            place: text::Whereabouts::default(),
            building: None,
            pic: None,
            was: None,
        }
    }

    /// An open map whose set goes to a folder of the test's own.
    fn map(folder: &str) -> (CourseMap, PathBuf) {
        let name = format!("m7-course-map-{folder}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        let map = CourseMap {
            open: true,
            set: Some((dir.clone(), "shot-x".into())),
            ..CourseMap::default()
        };
        (map, dir)
    }

    fn world(map: CourseMap) -> World {
        let mut w = World::new();
        w.insert_resource(map);
        w.insert_resource(crate::SimRes(crate::sim::Sim::new()));
        w.init_resource::<Time<Real>>();
        w.init_resource::<Messages<AppExit>>();
        w.insert_resource(crate::UiFlags {
            paused: false,
            autodrive: false,
            waiting: false,
            frozen: false,
            help: true,
        });
        w
    }

    fn the(w: &World) -> &CourseMap {
        w.resource::<CourseMap>()
    }

    fn pass(w: &mut World, s: f64) {
        let dt = std::time::Duration::from_secs_f64(s);
        w.resource_mut::<Time<Real>>().advance_by(dt);
    }

    /// Open, the game holds still, the HUD is away, the view place is the map's and the map's
    /// camera is the one shadows' ranges are taken from; closed, all of it is as it was, the help
    /// card and the drawer too, and an open text box is gone.
    #[test]
    fn closing_puts_everything_back() {
        use crate::view_place::ViewPlace;
        use bevy::camera::ShadowLodOrigin;
        use bevy::ecs::system::RunSystemOnce;
        for frozen in [false, true] {
            let mut w = world(CourseMap::default());
            w.resource_mut::<crate::UiFlags>().frozen = frozen;
            w.init_resource::<ViewPlace>();
            w.init_resource::<crate::drawer::DrawerModel>();
            w.resource_mut::<crate::drawer::DrawerModel>().open = true;
            w.init_resource::<crate::replay::Rewind>();
            w.init_resource::<crate::toasts::Toasts>();
            w.init_resource::<Time>();
            w.insert_resource(crate::course_run::Runs::for_tests());
            let hud = w
                .spawn((crate::hud::HudRoot::Dials, Visibility::Inherited))
                .id();
            let cam = w
                .spawn((MainCamera, CamState::default(), ViewId::FIRST))
                .id();
            let step = |w: &mut World, open: bool| {
                w.resource_mut::<CourseMap>().open = open;
                w.run_system_once(apply_open).unwrap();
            };
            step(&mut w, true);
            let flags = w.resource::<crate::UiFlags>();
            assert!(flags.frozen && !flags.help);
            assert!(!w.resource::<crate::drawer::DrawerModel>().open);
            assert!(w.resource::<ViewPlace>().held().is_some());
            assert_eq!(*w.get::<Visibility>(hud).unwrap(), Visibility::Hidden);
            assert!(w.get::<ShadowLodOrigin>(cam).is_some());
            w.resource_mut::<CourseMap>().edit = Some(Edit {
                note: Ok(0),
                buf: "half a word".into(),
                focus: false,
                serial: 1,
            });
            step(&mut w, false);
            let flags = w.resource::<crate::UiFlags>();
            assert_eq!((flags.frozen, flags.help), (frozen, true));
            assert!(w.resource::<crate::drawer::DrawerModel>().open);
            assert!(w.resource::<ViewPlace>().held().is_none());
            assert_eq!(*w.get::<Visibility>(hud).unwrap(), Visibility::Inherited);
            assert!(w.get::<ShadowLodOrigin>(cam).is_none());
            assert!(the(&w).edit.is_none());
            assert!(!the(&w).busy());
        }
    }

    /// The drawer's entry opens it once, and not while another mode holds the game.
    #[test]
    fn the_drawer_opens_it() {
        use bevy::ecs::system::RunSystemOnce;
        for frozen in [false, true] {
            let mut w = world(CourseMap {
                asked: true,
                ..CourseMap::default()
            });
            w.init_resource::<crate::controls::Seat>();
            w.init_resource::<crate::wheel::WheelState>();
            w.init_resource::<ButtonInput<KeyCode>>();
            w.resource_mut::<crate::UiFlags>().frozen = frozen;
            w.run_system_once(toggle).unwrap();
            assert_eq!((the(&w).open, the(&w).asked), (!frozen, false));
        }
    }

    /// The key closes it, but not while something is typed.
    #[test]
    fn its_key_closes_it() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = world(CourseMap {
            open: true,
            ..CourseMap::default()
        });
        w.init_resource::<crate::controls::Seat>();
        w.init_resource::<crate::wheel::WheelState>();
        let mut keys = ButtonInput::<KeyCode>::default();
        let own = Function::CourseMap.defaults().into_iter().flatten().next().unwrap();
        keys.press(own.key);
        if own.cmd {
            keys.press(crate::controls::keymap::cmd_keys()[0]);
        }
        w.insert_resource(keys);
        w.resource_mut::<CourseMap>().go = Some(GoTo {
            buf: String::new(),
            focus: false,
            row: 0,
            spots: Vec::new(),
        });
        w.run_system_once(toggle).unwrap();
        assert!(the(&w).open, "an f typed");
        w.resource_mut::<CourseMap>().go = None;
        w.run_system_once(toggle).unwrap();
        assert!(!the(&w).open);
    }

    /// A run whose game never lets go for the map does not wait for ever: it ends with an error.
    #[test]
    fn a_run_whose_map_cannot_open_ends() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = world(CourseMap {
            ask: Some(Open::default()),
            script: Some(Script {
                left: [(1.0, "a".to_string())].into(),
                since: None,
                finished: false,
            }),
            ..CourseMap::default()
        });
        w.resource_mut::<crate::UiFlags>().frozen = true;
        w.init_resource::<crate::controls::Seat>();
        w.init_resource::<crate::wheel::WheelState>();
        w.init_resource::<ButtonInput<KeyCode>>();
        pass(&mut w, OPEN_WITHIN - 1.0);
        w.run_system_once(toggle).unwrap();
        assert!(the(&w).busy() && w.resource::<Messages<AppExit>>().is_empty());
        pass(&mut w, 2.0);
        w.run_system_once(toggle).unwrap();
        assert!(!the(&w).busy() && !the(&w).open);
        let out = w.resource_mut::<Messages<AppExit>>().drain().next();
        assert_eq!(out, Some(AppExit::error()));
    }

    /// Scripted notes that cannot be dropped are told of in the set, the last one too, beside the
    /// ones kept; and the run is free to end, as failed.
    #[test]
    fn a_scripts_failures_are_in_the_set() {
        use bevy::ecs::system::RunSystemOnce;
        let (mut m, dir) = map("script");
        m.chart = Some(Chart::of(Arc::new(resolved())));
        m.notes = vec![dropped([5.0, 0.0, 5.0], "kept")];
        m.script = Some(Script {
            left: [(500.0, "beyond".into()), (1.0, "never read".into())].into(),
            since: None,
            finished: false,
        });
        let mut w = world(m);
        let mut frames = 0;
        while the(&w).script.is_some() {
            pass(&mut w, 1.0);
            w.run_system_once(script).unwrap();
            frames += 1;
            assert!(frames < 100, "it ends");
        }
        let text = std::fs::read_to_string(dir.join("shot-x.txt"));
        let _ = std::fs::remove_dir_all(&dir);
        let text = text.unwrap();
        for want in [
            "\nproblem: km 500: the course is ",
            "\nproblem: km 1: the ground there was not all read",
            "\nproblem: km 1: the point is not in view\n",
            "\nnotes: 1\n",
        ] {
            assert!(text.contains(want), "{want:?} in {text}");
        }
        assert!(frames as f64 >= GIVE_UP);
        assert!(failed() && !the(&w).busy());
    }

    /// A folder that cannot be written is a problem told, not a wait: nothing is busy, and the
    /// next note tries again.
    #[test]
    fn an_unwritable_folder_is_told() {
        let (mut m, dir) = map("unwritable");
        // (A file where the folder should be.)
        std::fs::write(&dir, "in the way").unwrap();
        m.keep(Err(Box::new(dropped([0.0; 3], ""))), "one");
        assert!(!m.saved && !m.busy());
        assert!(
            m.problems[0].starts_with("cannot write"),
            "{:?}",
            m.problems
        );
        std::fs::remove_file(&dir).unwrap();
        m.keep(Err(Box::new(dropped([0.0; 3], ""))), "two");
        let text = std::fs::read_to_string(dir.join("shot-x.txt")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(text.contains("problem: cannot write") && text.contains("notes: 2"));
        // (Both notes' pictures are still to be taken.)
        assert!(m.saved && m.busy());
        assert_eq!(m.pending, [Pic::Note(1), Pic::Note(2)]);
    }

    /// A picture that comes late, the camera elsewhere by then, is of its own note's view, with
    /// its ground waited for; and the camera goes back where it was, on the jump it was on.
    #[test]
    fn a_late_picture_is_of_its_own_place() {
        use bevy::ecs::system::RunSystemOnce;
        let (mut m, dir) = map("late");
        std::fs::write(&dir, "in the way").unwrap();
        m.keep(Err(Box::new(dropped([500.0, 0.0, 0.0], ""))), "one");
        std::fs::remove_file(&dir).unwrap();
        m.keep(Err(Box::new(dropped([-900.0, 0.0, 0.0], ""))), "two");
        let at = |x: f64| Eye {
            pos: DVec3::new(x, 100.0, 0.0),
            rot: DQuat::IDENTITY,
        };
        m.eye = at(-900.0);
        m.aim = Some(Aim {
            at: [40.0, 0.0],
            dir: [1.0, 0.0],
            height: 100.0,
            back: 50.0,
        });
        let mut w = world(m);
        w.init_resource::<ButtonInput<KeyCode>>();
        w.init_resource::<ButtonInput<MouseButton>>();
        w.init_resource::<AccumulatedMouseMotion>();
        w.init_resource::<AccumulatedMouseScroll>();
        w.init_resource::<crate::view_place::ViewPlace>();
        w.init_resource::<crate::PhysRate>();
        w.init_resource::<crate::wheel::WheelState>();
        for (x, far, pic) in [(500.0, true, Pic::Note(1)), (-900.0, false, Pic::Note(2))] {
            if !far {
                // (The second is taken from where the camera is.)
                let mut m = w.resource_mut::<CourseMap>();
                m.aim = None;
                m.eye = at(-899.0);
            }
            w.run_system_once(pictures).unwrap();
            let p = the(&w).picture.as_ref().unwrap();
            assert_eq!((p.pic, p.far), (pic, far));
            w.run_system_once(fly).unwrap();
            assert_eq!(the(&w).eye, at(x));
            assert!(the(&w).aim.is_none());
            let mut m = w.resource_mut::<CourseMap>();
            m.picture = None;
            let left = std::mem::take(&mut m.pending);
            w.run_system_once(fly).unwrap();
            let mut m = w.resource_mut::<CourseMap>();
            m.pending = left;
            assert!(m.home.is_none());
            // (The jump goes on: the lot's ground is there, so it is done at once.)
            let back = if far {
                DVec3::new(-10.0, 100.0, 0.0)
            } else {
                at(-899.0).pos
            };
            near(m.eye.pos, back);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The window asked to close with a picture to finish waits for it, and the game quits then;
    /// asked twice, or with nothing to finish, it is not held.
    #[test]
    fn closing_the_window_finishes_the_pictures() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::window::WindowCloseRequested as Close;
        let ask = |w: &mut World| {
            let window = Entity::PLACEHOLDER;
            w.resource_mut::<Messages<Close>>().write(Close { window });
            w.run_system_once(hold_close).unwrap();
            // Whether the engine still sees it, and closes the window.
            !w.resource::<Messages<Close>>().is_empty()
        };
        for late in [false, true] {
            let (mut m, dir) = map(if late { "close-late" } else { "close" });
            m.applied = true;
            m.add(pin_from([0.0, 100.0, 0.0], [0.0; 3]));
            taken(&mut m);
            if late {
                m.add(pin_from([5.0, 100.0, 0.0], [5.0, 0.0, 0.0]));
            }
            let mut w = world(m);
            w.init_resource::<crate::view_place::ViewPlace>();
            w.init_resource::<crate::drawer::DrawerModel>();
            w.init_resource::<crate::replay::Rewind>();
            w.init_resource::<crate::toasts::Toasts>();
            w.init_resource::<Time>();
            w.insert_resource(crate::course_run::Runs::for_tests());
            w.init_resource::<Messages<Close>>();
            assert_eq!(ask(&mut w), !late);
            if late {
                w.run_system_once(apply_open).unwrap();
                assert!(the(&w).open && the(&w).finishing);
                assert!(ask(&mut w), "asked again");
                w.resource_mut::<Messages<Close>>().clear();
                assert!(w.resource::<Messages<AppExit>>().is_empty());
                taken(&mut w.resource_mut::<CourseMap>());
                w.run_system_once(apply_open).unwrap();
                assert!(!the(&w).open);
                let out = w.resource_mut::<Messages<AppExit>>().drain().next();
                assert_eq!(out, Some(AppExit::Success));
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// A picture's whole way without a graphics card: asked for, captured (an image of the test's),
    /// saved beside the old one and put in its place, the text after it. One that cannot be saved
    /// leaves the old one. Asked to leave while it is on its way, it is not asked for again, and
    /// closed then it is no problem. A deleted note's picture goes after the text that names it.
    #[test]
    fn a_picture_is_saved_beside_the_old_one() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
        use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
        let shot = |format: TextureFormat, grey: u8| {
            let size = Extent3d {
                width: 2,
                height: 2,
                depth_or_array_layers: 1,
            };
            let usage = bevy::asset::RenderAssetUsages::default();
            Image::new_fill(size, TextureDimension::D2, &[grey; 4], format, usage)
        };
        let good = TextureFormat::Rgba8UnormSrgb;
        // The next picture asked for, and what the camera gives for it.
        let ask = |w: &mut World| {
            // (It is the next one's turn in one frame, and asked for in the next.)
            for _ in 0..2 {
                w.run_system_once(pictures).unwrap();
            }
            w.run_system_once(crate::picture::take).unwrap();
            let mut q = w.query_filtered::<Entity, With<Screenshot>>();
            q.single(w).unwrap()
        };
        let give = |w: &mut World, entity: Entity, image: Image| {
            w.trigger(ScreenshotCaptured { entity, image });
            w.despawn(entity);
            w.run_system_once(pictures).unwrap();
        };
        let (mut m, dir) = map("save");
        m.eye.pos = DVec3::new(0.0, 100.0, 0.0);
        m.add(pin_from([0.0, 100.0, 0.0], [0.0; 3]));
        m.eye.rot = m.notes[0].view.rot;
        let png = dir.join("shot-x-pins-1.png");
        let names = |dir: &std::path::Path| {
            let all = std::fs::read_dir(dir).unwrap();
            let mut all: Vec<_> = all.map(|f| f.unwrap().file_name()).collect();
            all.sort();
            all
        };
        let mut w = world(m);
        let e = ask(&mut w);
        // (Leaving, and again, with its file still to come: once is enough.)
        for _ in 0..2 {
            assert!(w.resource_mut::<CourseMap>().leave());
            assert!(the(&w).pending.is_empty());
        }
        assert!(!png.exists());
        give(&mut w, e, shot(good, 9));
        assert!(!the(&w).shooting() && the(&w).problems.is_empty());
        let first = std::fs::read(&png).unwrap();
        assert!(whole(&png));
        assert_eq!(told(&dir)[0].1, None);
        assert_eq!(names(&dir), ["shot-x-pins-1.png", "shot-x.txt"]);

        // A second pin, and a picture that cannot be saved: the old one stays, and it is said.
        let late = "out of date: taken before pin 2 came in";
        for (format, now) in [(TextureFormat::Rgba16Uint, Some(late)), (good, None)] {
            let mut m = w.resource_mut::<CourseMap>();
            m.finishing = false;
            if m.notes.len() == 1 {
                m.add(pin_from([5.0, 100.0, 0.0], [5.0, 0.0, 0.0]));
            }
            m.finish();
            let e = ask(&mut w);
            assert_eq!(std::fs::read(&png).unwrap(), first);
            let image = match format {
                f if f == good => shot(f, 200),
                f => Image::new_fill(
                    shot(good, 0).texture_descriptor.size,
                    TextureDimension::D2,
                    &[0; 8],
                    f,
                    bevy::asset::RenderAssetUsages::default(),
                ),
            };
            give(&mut w, e, image);
            assert_eq!(std::fs::read(&png).unwrap() == first, now.is_some());
            assert_eq!(told(&dir)[0].1.as_deref(), now);
            assert_eq!(names(&dir), ["shot-x-pins-1.png", "shot-x.txt"]);
        }
        let said = "the picture of the pins (1) was not saved";
        assert_eq!(the(&w).problems, [said]);

        // Both pins given words and deleted, the text unwritable: the picture it names stays,
        // and goes with the text that no longer does.
        let txt = dir.join("shot-x.txt");
        std::fs::remove_file(&txt).unwrap();
        std::fs::create_dir_all(txt.join("in the way")).unwrap();
        let mut m = w.resource_mut::<CourseMap>();
        for _ in 0..2 {
            m.keep(Ok(0), "x");
            m.keep(Ok(0), "");
        }
        assert!(m.notes.is_empty() && !m.saved && png.exists());
        std::fs::remove_dir_all(&txt).unwrap();
        m.write();
        assert!(m.saved && !png.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file cut short is not a picture.
    #[test]
    fn a_picture_is_whole_or_none() {
        let f = std::env::temp_dir().join(format!("m7-whole-{}.png", std::process::id()));
        let mut e = png::Encoder::new(std::fs::File::create(&f).unwrap(), 1, 1);
        e.set_color(png::ColorType::Rgb);
        let mut out = e.write_header().unwrap();
        out.write_image_data(&[1, 2, 3]).unwrap();
        out.finish().unwrap();
        assert!(whole(&f));
        let b = std::fs::read(&f).unwrap();
        std::fs::write(&f, &b[..b.len() - 3]).unwrap();
        assert!(!whole(&f));
        std::fs::remove_file(&f).unwrap();
        assert!(!whole(&f));
    }

    /// The pictures asked for come in, as if they had been taken.
    fn taken(m: &mut CourseMap) -> Vec<Pic> {
        let (dir, base) = m.set.clone().unwrap();
        let all: Vec<Pic> = m.pending.drain(..).collect();
        for p in &all {
            std::fs::write(dir.join(p.file(&base)), "a picture").unwrap();
            let view = m.view_of(*p).unwrap().clone();
            m.land(*p, &view, text::marks(&m.notes, *p));
        }
        all
    }

    /// A note is told of once, when its picture is there, and again when it has new words.
    #[test]
    fn a_note_is_told_of_once() {
        let dir = std::env::temp_dir().join(format!("m7-map-told-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut m = CourseMap { set: Some((dir.clone(), "shot-x".into())), ..default() };
        m.add(pin_from([5.0, 100.0, 0.0], [5.0, 0.0, 0.0]));
        assert!(m.untold().is_empty(), "its picture is still to come");
        taken(&mut m);
        let new = m.untold();
        assert_eq!(new.len(), 1);
        assert_eq!(new[0]["files"], serde_json::json!(["shot-x.txt", "shot-x-pins-1.png"]));
        assert!(new[0]["notes"][0].as_str().unwrap().ends_with(text::BARE));
        assert!(m.untold().is_empty());
        m.keep(Ok(0), "a kerb is missing");
        let new = m.untold();
        assert_eq!(new[0]["files"][1], "shot-x-pins-1.png", "its own is taken at the end");
        assert!(new[0]["notes"][0].as_str().unwrap().ends_with("a kerb is missing"));
        assert!(m.untold().is_empty());
        m.finish();
        taken(&mut m);
        assert!(m.untold().is_empty());

        // The text cannot be written: told all the same, with no file and the problem.
        m.set = Some((dir.join("shot-x.txt"), "shot-y".into()));
        m.add(pin_from([5.0, 100.0, 0.0], [9.0, 0.0, 0.0]));
        let new = m.untold();
        assert!(!m.saved && new.len() == 1);
        assert!(!new[0]["files"].to_string().contains(".txt"));
        assert!(!new[0]["problems"].as_array().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The set as its file has it: each note's picture, whether that file is there, and what its
    /// line says of it. A note that says nothing has its picture.
    fn told(dir: &std::path::Path) -> Vec<(String, Option<String>)> {
        let text = std::fs::read_to_string(dir.join("shot-x.txt")).unwrap();
        let read = text::read_set(&text);
        let of = |n: &text::ReadNote| {
            let line = format!("note {} view: picture ", n.n);
            let rest = text.lines().find_map(|l| l.strip_prefix(line.as_str()));
            let file = rest.unwrap().split(' ').next().unwrap().to_string();
            let none = n
                .picture
                .as_ref()
                .is_some_and(|p| p.starts_with("not taken"));
            assert_eq!(dir.join(&file).exists(), !none, "{text}");
            (file, n.picture.clone())
        };
        read.iter().map(of).collect()
    }

    /// The set's pictures there are.
    fn there(dir: &std::path::Path) -> Vec<String> {
        let files = std::fs::read_dir(dir).unwrap();
        let name = |f: std::fs::DirEntry| f.file_name().into_string().unwrap();
        let mut all: Vec<String> = files.map(|f| name(f.unwrap())).collect();
        all.retain(|n| n.ends_with(".png"));
        all.sort();
        all
    }

    /// A pin without words as seen by a camera straight over `eye`, looking down.
    fn pin_from(eye: [f64; 3], g: [f64; 3]) -> text::Dropped {
        let mut d = dropped(g, "");
        let down = DVec3::from(eye) - DVec3::new(0.0, 100.0, 1.0);
        d.view.eye = eye;
        d.view.rot = Eye::looking(DVec3::from(eye), down).rot;
        d
    }

    /// A picture stays until the one in its place is there, and the set says all the while what is
    /// wrong with it: other words, other numbers. A deleted note's goes. Taken again, nothing is
    /// left to say. A bare pin left empty stays a pin.
    #[test]
    fn pictures_follow_their_notes() {
        let (mut m, dir) = map("pictures");
        for k in 0..4 {
            m.keep(Err(Box::new(dropped([k as f64; 3], ""))), &format!("n{k}"));
        }
        m.add(pin_from([9.0, 100.0, 9.0], [9.0, 0.0, 9.0]));
        assert!(told(&dir)
            .iter()
            .all(|t| t.1.as_deref() == Some("not taken yet")));
        let own = Pic::Note;
        let all = [own(1), own(2), own(3), own(4), Pic::Pins(1)];
        assert_eq!(taken(&mut m), all);
        assert!(told(&dir).iter().all(|t| t.1.is_none()));
        // The same words, or a bare pin left bare: nothing changes.
        m.keep(Ok(0), " n0 ");
        m.keep(Ok(4), "");
        m.finish();
        assert_eq!((there(&dir).len(), m.pending.len()), (5, 0));
        // (While flying no picture is taken again.)
        m.keep(Ok(0), "other words");
        assert_eq!((there(&dir).len(), m.pending.len()), (5, 0));
        // The third deleted: the later ones have other numbers, the pin too, and their files.
        m.keep(Ok(2), "");
        let left: Vec<&str> = m.notes.iter().map(|n| n.pin.text.as_str()).collect();
        assert_eq!(left, ["other words", "n1", "n3", ""]);
        let say = |file: &str, why: Option<&str>| {
            (file.to_string(), why.map(|w| format!("out of date: {w}")))
        };
        assert_eq!(
            told(&dir),
            [
                say(
                    "shot-x-note-1.png",
                    Some("taken before the words were changed")
                ),
                say("shot-x-note-2.png", None),
                say("shot-x-note-4.png", Some("it has pin 3 as 4")),
                say("shot-x-pins-1.png", Some("it has pin 4 as 5")),
            ]
        );
        assert_eq!(there(&dir).len(), 4);
        // A new note never has the name of a picture that was.
        m.keep(Err(Box::new(dropped([7.0; 3], ""))), "new");
        assert_eq!(taken(&mut m), [own(5)]);
        m.finish();
        assert_eq!(taken(&mut m), [own(1), own(4), Pic::Pins(1)]);
        assert!(told(&dir).iter().all(|t| t.1.is_none()));
        m.finish();
        assert!(m.pending.is_empty() && m.problems.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Bare pins the last shared picture shows are in it, taken again once at the end; one it
    /// does not show has a new one. A pin given words leaves it for one of its own, and a shared
    /// picture without pins goes once that is there. A bare pin where the one before is, is the
    /// same press; where a note with words is, it is a pin.
    #[test]
    fn bare_pins_share_a_picture() {
        let (mut m, dir) = map("shared");
        let over = |x: f64, g: f64| pin_from([x, 100.0, 0.0], [g, 0.0, 0.0]);
        m.add(over(0.0, 0.0));
        m.add(over(10.0, 10.0));
        m.add(over(10.0, 10.04));
        assert_eq!(m.notes.len(), 2, "pressed twice");
        assert_eq!(taken(&mut m), [Pic::Pins(1)]);
        m.add(over(20.0, 20.0));
        m.add(over(30.0, 30.0));
        m.add(over(400.0, 400.0));
        assert_eq!(taken(&mut m), [Pic::Pins(2)]);
        let (one, two) = ("shot-x-pins-1.png", "shot-x-pins-2.png");
        let late = Some("out of date: taken before pins 3 to 4 came in".to_string());
        let all: Vec<_> = told(&dir);
        assert!(all[..4]
            .iter()
            .all(|t| (t.0.as_str(), &t.1) == (one, &late)));
        assert_eq!(all[4], (two.to_string(), None));
        // The text: each names its picture, with that picture's view and its pixel there.
        let text = std::fs::read_to_string(dir.join("shot-x.txt")).unwrap();
        let view = format!("view: picture {one} | eye 0.00,100.00,0.00 | ");
        for k in 1..=4 {
            assert!(text.contains(&format!("note {k} {view}")), "{text}");
        }
        // (The camera looks a hundredth off straight down; 10 m at 100 m are 82 pixels.)
        assert!(text.contains("note 1: pixel 800,458 of"), "{text}");
        assert!(text.contains("note 2: pixel 882,458 of"), "{text}");
        let read = text::read_set(&text);
        assert_eq!((read.len(), read[2].ground), (5, [20.0, 0.0, 0.0]));
        // Words for the second and the last: until theirs is taken, the shared one has them.
        m.keep(Ok(1), "a post");
        m.keep(Ok(4), "a kerb");
        assert_eq!(there(&dir), [one, two]);
        let of = |k: usize, f: &str| Some(format!("not taken yet: it is pin {k} of {f}"));
        let all = told(&dir);
        assert_eq!((&all[1].1, &all[4].1), (&of(2, one), &of(5, two)));
        let why = all[0].1.as_ref().unwrap();
        assert!(why.ends_with("no longer one of its own"), "{why}");
        m.finish();
        assert_eq!(taken(&mut m), [Pic::Pins(1), Pic::Note(2), Pic::Note(5)]);
        assert_eq!(there(&dir).len(), 3, "the second shared one is gone");
        assert!(told(&dir).iter().all(|t| t.1.is_none()));
        // Beside a note with words, not the same press.
        m.add(over(400.0, 400.0));
        assert_eq!(m.notes.len(), 6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A window of another size since: the note's pixel and its picture's size are those of the
    /// picture taken again, not before.
    #[test]
    fn a_resized_window_is_in_the_text_with_its_picture() {
        let (mut m, dir) = map("resized");
        let mut d = pin_from([0.0, 100.0, 0.0], [30.0, 0.0, 0.0]);
        d.pin.px = [1047.0, 458.0];
        m.keep(Err(Box::new(d)), "one");
        taken(&mut m);
        let line = || {
            let text = std::fs::read_to_string(dir.join("shot-x.txt")).unwrap();
            text.lines().find(|l| l.starts_with("note 1: ")).unwrap()[..36].to_string()
        };
        let before = line();
        assert!(before.starts_with("note 1: pixel 1047,458 of 1600x900"));
        m.keep(Ok(0), "two");
        assert_eq!(line(), before);
        let mut v = m.view_of(Pic::Note(1)).unwrap().clone();
        (v.size, v.rect) = ([800, 450], [0.0, 0.0, 800.0, 450.0]);
        m.land(Pic::Note(1), &v, text::marks(&m.notes, Pic::Note(1)));
        let after = line();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            after.starts_with("note 1: pixel 524,229 of 800x450"),
            "{after}"
        );
    }

    /// What a picture shows: in front, inside its edges by a tenth, no farther than 300 m.
    #[test]
    fn a_picture_shows_what_is_well_inside() {
        let v = pin_from([0.0, 100.0, 0.0], [0.0; 3]).view;
        // (Half the picture's height is 100 tan(28.6 deg) = 54.6 m of ground.)
        assert!(text::shows(&v, [0.0, 0.0, 40.0]) && !text::shows(&v, [0.0, 0.0, 50.0]));
        assert!(text::shows(&v, [70.0, 0.0, 0.0]) && !text::shows(&v, [90.0, 0.0, 0.0]));
        assert!(!text::shows(&v, [0.0, 150.0, 0.0]), "behind");
        let high = pin_from([0.0, 301.0, 0.0], [0.0; 3]).view;
        assert!(!text::shows(&high, [0.0; 3]), "too far");
    }

    /// 230 pins a few metres apart along the course, dropped as in a flight over it: far fewer
    /// pictures than pins; and what writing them takes (printed).
    #[test]
    fn many_pins_few_pictures() {
        let (mut m, dir) = map("many");
        let r = resolved();
        let (mut first, mut last) = (0.0, 0.0);
        for k in 0..230 {
            let ([x, z], _) = r.point_at(100.0 + 7.0 * k as f64).unwrap();
            let d = pin_from([x, 100.0, z], [x, 0.0, z]);
            let t = std::time::Instant::now();
            m.add(d);
            last = 1000.0 * t.elapsed().as_secs_f64();
            if k == 0 {
                first = last;
            }
        }
        let size = std::fs::metadata(dir.join("shot-x.txt")).unwrap().len();
        let n = taken(&mut m).len();
        let _ = std::fs::remove_dir_all(&dir);
        eprintln!("230 pins: {n} pictures, {size} bytes; the first kept in {first:.2} ms, the last in {last:.2} ms");
        assert!(m.notes.len() == 230 && n == m.pics.len());
        assert!((10..60).contains(&n), "{n}");
    }

    /// Left with pictures to finish, the map stays open for them, the hands off; done, it closes.
    /// Left again meanwhile it closes at once, and the set says which are not as they should be.
    #[test]
    fn leaving_finishes_the_pictures() {
        use bevy::ecs::system::RunSystemOnce;
        for twice in [false, true] {
            let mut w = world(CourseMap::default());
            w.init_resource::<crate::view_place::ViewPlace>();
            w.init_resource::<crate::drawer::DrawerModel>();
            w.init_resource::<crate::replay::Rewind>();
            w.init_resource::<crate::toasts::Toasts>();
            w.init_resource::<Time>();
            w.insert_resource(crate::course_run::Runs::for_tests());
            let step = |w: &mut World, open: Option<bool>| {
                if let Some(open) = open {
                    w.resource_mut::<CourseMap>().open = open;
                }
                w.run_system_once(apply_open).unwrap();
                the(w).open
            };
            assert!(step(&mut w, Some(true)));
            let (_, dir) = map(if twice { "left-twice" } else { "left" });
            {
                let mut m = w.resource_mut::<CourseMap>();
                m.set = Some((dir.clone(), "shot-x".into()));
                m.add(pin_from([0.0, 100.0, 0.0], [0.0; 3]));
                taken(&mut m);
                m.add(pin_from([5.0, 100.0, 0.0], [5.0, 0.0, 0.0]));
            }
            assert!(!the(&w).holding());
            assert!(step(&mut w, Some(false)), "it stays for the picture");
            assert!(the(&w).holding() && the(&w).busy());
            assert!(step(&mut w, None));
            if twice {
                assert!(!step(&mut w, Some(false)));
            } else {
                taken(&mut w.resource_mut::<CourseMap>());
                assert!(!step(&mut w, None));
            }
            assert!(!the(&w).busy() && !w.resource::<crate::UiFlags>().frozen);
            let text = std::fs::read_to_string(dir.join("shot-x.txt")).unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            let told = text.contains("before these pictures were finished: the pins (1)");
            let late = "\nnote 2 picture: out of date: taken before pin 2 came in\n";
            assert_eq!((told, text.contains(late)), (twice, twice), "{text}");
        }
    }

    /// A picture that never comes is given up and told of in the set, and nothing waits on.
    #[test]
    fn a_picture_that_never_comes_is_told() {
        use bevy::ecs::system::RunSystemOnce;
        let (mut m, dir) = map("never");
        m.keep(Err(Box::new(dropped([0.0; 3], ""))), "one");
        assert!(m.busy());
        let mut w = world(m);
        let mut frames = 0;
        while the(&w).busy() {
            w.run_system_once(pictures).unwrap();
            frames += 1;
            assert!(frames < 2 * PICTURE_FRAMES, "it ends");
        }
        let text = std::fs::read_to_string(dir.join("shot-x.txt")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(text.contains("\nproblem: the picture of note 1 was not captured\n"));
    }

    /// Why a click finds no ground: the sky, or ground farther than the ray goes; and, of ground
    /// not in memory, farther than the store reads round the camera or on its way.
    #[test]
    fn no_ground_says_why() {
        let sim = crate::sim::Sim::new();
        let at = |y: f64, target: [f64; 3]| {
            let eye = DVec3::new(0.0, y, 0.0);
            let mut v = dropped([0.0; 3], "").view;
            (v.eye, v.rot) = (eye.to_array(), Eye::looking(eye, DVec3::from(target)).rot);
            meets(&sim, &v, [800.0, 450.0])
        };
        assert!(matches!(at(50.0, [0.0; 3]), Meets::Ground(_)));
        assert_eq!(at(5000.0, [0.0; 3]), Meets::Far);
        assert_eq!(at(50.0, [100.0, 80.0, 0.0]), Meets::Nothing);
        assert_eq!(unread(300.0), Meets::Loading);
        assert_eq!(unread(2500.0), Meets::Far);
    }

    /// The gamepad's sticks and triggers fly and turn as the keys do, as far as they are pushed;
    /// their rest is nothing; a button is a press.
    #[test]
    fn the_gamepad_flies() {
        let ask = |set: &dyn Fn(&mut Gamepad)| {
            let mut p = Gamepad::default();
            set(&mut p);
            asked(|f| pad_held(&p, f), 0.5)
        };
        let axis = |a: GamepadAxis, v: f32| {
            ask(&move |p| {
                p.analog_mut().set(a, v);
            })
        };
        let rest = Ask {
            factor: 1.0,
            ..Ask::default()
        };
        assert_eq!(axis(GamepadAxis::LeftStickY, 0.05), rest);
        assert_eq!(axis(GamepadAxis::LeftStickY, 1.0).go, DVec3::X);
        assert_eq!(axis(GamepadAxis::LeftStickY, -1.0).go, -DVec3::X);
        assert_eq!(axis(GamepadAxis::LeftStickX, 1.0).go, DVec3::Z);
        let half = axis(GamepadAxis::LeftStickX, -0.54).go.z;
        assert!((half + 0.5).abs() < 1e-6, "{half}");
        let turn = (0.5 * TURN).to_radians();
        assert_eq!(axis(GamepadAxis::RightStickX, 1.0).yaw, turn);
        assert!(axis(GamepadAxis::RightStickY, 1.0).pitch > 0.0);
        let trigger = |b: GamepadButton| {
            ask(&move |p| {
                p.analog_mut().set(b, 1.0);
            })
        };
        assert_eq!(trigger(GamepadButton::RightTrigger2).go, DVec3::Y);
        assert_eq!(trigger(GamepadButton::LeftTrigger2).go, -DVec3::Y);
        let mut p = Gamepad::default();
        p.digital_mut().press(GamepadButton::RightTrigger);
        assert!(asked(|f| pad_held(&p, f), 0.5).roll > 0.0);
        p.digital_mut().press(GamepadButton::South);
        assert!(pad_pressed(&p, Function::MapNote));
        assert!(!pad_pressed(&p, Function::MapLevel));
        // Every row is a function of the map's own mode.
        for (i, f) in crate::gamepad::MAP_PAD {
            assert!(f.def().when.map, "{i:?}");
        }
    }

    /// The box goes to the kilometre or the name typed, and stays open when there is none.
    #[test]
    fn the_box_goes_there() {
        let (mut m, _) = map("go");
        m.chart = Some(Chart::of(Arc::new(resolved())));
        let sim = crate::sim::Sim::new();
        let mut typed = |words: &str| {
            m.on = None;
            m.open_go(&sim);
            m.go.as_mut().unwrap().buf = words.into();
            m.go();
            (m.on, m.go.take().is_some())
        };
        assert_eq!(typed("12.5"), (Some(12_500.0), false));
        assert_eq!(typed("999"), (None, true));
        assert_eq!(typed("no such place"), (None, true));
        assert_eq!(typed(""), (None, false));
        let r = resolved();
        let (on, open) = typed(&r.splits[2].name.to_uppercase());
        assert_eq!((on, open), (Some(r.splits[2].m), false));
    }
}
