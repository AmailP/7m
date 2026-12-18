//! Timed runs on the Scrub Loop (`--at circuit`), in the Test Yard (`--at yard`) and on
//! the coast road from Lampare to Cefalù (`road_course`) (plain data, no Bevy): a run's
//! clock, its penalties, the next station or challenge, the Scrub Loop's laps, and the
//! best times per place and car (the coast road's records: `road_records`).
//!
//! The run only watches the car: it is fed the car's position, nose, heading and speed
//! after the physics has stepped (`Obs`, at sim time) and never feeds anything back, so
//! the physics, the self-test and replays are untouched. Its clock is sim time. Rewind
//! only draws recorded frames (sim time never goes back) and the run is not fed while
//! one is shown; should time ever go back all the same, the run starts again.
//!
//! Observations come once a frame, after the frame's physics ticks. The times that
//! matter are taken inside the frame: a line's crossing at the point the car's path
//! crosses it, leaving the start box where the path leaves it, coming to rest where the
//! speed falls through the threshold (linear between the two observations).
//!
//! Penalties (DESIGN CHOICES, not sourced figures: the sizes a driving-school or
//! club event might use, chosen here): `CONE_S` per cone knocked over, `MISSED_S` per
//! gate or check missed (the hill start's stop line driven over without stopping is
//! one), `OVER_S` for running the nose over the stop box's far line, or for stopping
//! a little over the hill start's stop line. A station or challenge missed whole (none of its
//! checks passed: a shortcut) makes the lap or run no time: it is shown, never saved as
//! a best, and the furthest station counts only up to the first one missed.
//!
//! - The Scrub Loop: once the run is armed in its start box, the clock starts as the car
//!   crosses the start/finish line; each station's line and the mud chicane's gates are
//!   checks in order; crossing the line again ends the lap and starts the next (flying
//!   laps). A check passed by (the car crossing a later one first) is missed. A car that
//!   cannot finish keeps the furthest station it reached: its result, not a fail.
//! - The Test Yard: the clock starts as the car leaves the start box after standing
//!   still in it; each challenge's checks in order (a later challenge's entry line
//!   crossed first: the ones between are missed); it stops when the car stands still,
//!   backed into the parking gap.
//! - The coast road: one way (`Course::one_way`), with no start box and no start key
//!   (the yard and the loop time nothing without a start; the coast road is a drive, not
//!   a challenge): the clock starts as the car crosses the start line going west, each
//!   split is a line across the road crossed the same way, the finish line ends the run.
//!   A line crossed the other way, or jumped over between two observations (`JUMP`),
//!   counts for nothing. A split missed (the car never crossed its line) costs no
//!   seconds (the coast road has no penalties: the clock is the total) and makes the run
//!   no record, as a station missed whole makes a lap no time.

use crate::circuit::Circuit;
use crate::test_yard::{Check, TestYard};
use std::f64::consts::TAU;

/// Penalty per cone knocked over [s] (design choice).
pub const CONE_S: f64 = 2.0;
/// How long a challenge's cones take to come out when its run is started, and to go when
/// it is left [s] (a design choice: long enough to see, short enough not to wait for).
pub const CONE_FADE_S: f64 = 1.0;
/// Penalty per gate or challenge missed [s] (design choice).
pub const MISSED_S: f64 = 10.0;
/// Penalty for running the nose over the stop box's far line, or stopping a little over
/// the hill start's stop line [s] (design choice).
pub const OVER_S: f64 = 3.0;
/// A cone counts as knocked over when tipped past 45° or moved off its spot by more than
/// its base's width (0.34 m) (a choice).
pub const CONE_TIP_UP_Y: f64 = std::f64::consts::FRAC_1_SQRT_2;
pub const CONE_MOVED: f64 = 0.34;
/// Standing still: below this speed [m/s] (a stop in a box or at a line), and for the
/// finish in the parking gap below `PARK_STILL` for `PARK_HOLD` [s].
pub const STOPPED: f64 = 0.2;
pub const PARK_STILL: f64 = 0.05;
pub const PARK_HOLD: f64 = 1.0;
/// The figure of eight: the angle round each cone, counted while the car is on that
/// cone's side of the line between them, that makes a loop (a choice: a loop of 11 m
/// radius round a cone 8 m from the middle spends about 86° on the other side).
pub const EIGHT_TURN: f64 = 0.7;
/// Backed in: at most this far off the bay's axis [rad].
pub const PARK_ANGLE: f64 = 20.0 * std::f64::consts::PI / 180.0;

/// Farther than this between two observations of a one-way course [m] is a jump (a
/// teleport the run was not told of), not a drive: no line counts across it. (A choice:
/// 1000 m/s for the longest physics catch-up of a frame, `sim::MAX_CATCH_UP` 0.05 s.)
pub const JUMP: f64 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Circuit,
    Yard,
    /// The coast road's timed run (`road_course`).
    Coast,
}

impl Place {
    pub fn key(self) -> &'static str {
        match self {
            Place::Circuit => "circuit",
            Place::Yard => "yard",
            Place::Coast => "coast",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Place::Circuit => "SCRUB LOOP",
            Place::Yard => "TEST YARD",
            Place::Coast => "LAMPARE - CEFALÙ",
        }
    }
}

/// What the run sees of the car after a physics step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obs {
    /// Sim time [s].
    pub t: f64,
    /// The body's reference point (the chassis frame's origin) and the nose (front of
    /// the body), on the ground plane (x, z).
    pub pos: [f64; 2],
    pub nose: [f64; 2],
    /// Heading (unit, x z).
    pub fwd: [f64; 2],
    /// Speed over the ground [m/s].
    pub speed: f64,
}

/// One check of a course: what it asks, the line that moves the run on to it (passing
/// any before), the label shown, and its station (index into `Course::stations`).
/// `near` (a station's first step): a line the car crosses on coming to the station
/// (the challenge's entry; a station's line, `NEAR` wider either side): a station the
/// car came to and then missed costs penalties, one it never came to is a shortcut.
#[derive(Clone, Debug)]
pub struct Step {
    pub check: Check,
    pub entry: Option<[[f64; 2]; 2]>,
    pub near: Option<[[f64; 2]; 2]>,
    pub station: usize,
}

/// How much longer than a Scrub Loop station's line (at either end) its `near` line is
/// [m]. DESIGN CHOICE: the station's line already reaches 1 m past the track's edge; 3.5 m
/// more takes in a wide line with the car's centre up to 4.5 m off the track (wheels on
/// the verge, a berm's outside, a hairpin's exit run wide), and no further: a car that
/// passes further out has driven round the station, not run wide past it.
pub const NEAR: f64 = 3.5;

/// The line a → b made `d` longer at either end.
fn widen(a: [f64; 2], b: [f64; 2], d: f64) -> [[f64; 2]; 2] {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let l = dx.hypot(dz).max(1e-9);
    let (ux, uz) = (dx / l * d, dz / l * d);
    [[a[0] - ux, a[1] - uz], [b[0] + ux, b[1] + uz]]
}

/// How the clock starts, once the run is armed in its start box (`Course::start_box`).
#[derive(Clone, Debug)]
pub enum Start {
    /// Crossing the line a → b.
    Line([[f64; 2]; 2]),
    /// Leaving the box (x0, x1, z0, z1): the start box itself.
    Box([f64; 4]),
}

/// A place's course.
#[derive(Clone, Debug)]
pub struct Course {
    pub place: Place,
    pub bounds: [f64; 4],
    pub start: Start,
    pub steps: Vec<Step>,
    /// Station or challenge names in order (the HUD's "next", the furthest reached).
    pub stations: Vec<String>,
    /// Laps (the circuit): the last step is the finish line, the next lap starts there.
    pub laps: bool,
    /// Lines count only when crossed one way (the coast road): from the side where
    /// `side(a, b, p) > 0` to the other, and not across a jump (`JUMP`).
    pub one_way: bool,
    /// The course's cones: their spots, and where they are in the lot's cone list.
    pub cones: Vec<[f64; 2]>,
    pub cone_offset: usize,
    /// Where the restart key puts the car (x, z, yaw): in the start box.
    pub home: ([f64; 2], f64),
    /// The start box (x0, x1, z0, z1): a run is armed only standing still in it.
    pub start_box: [f64; 4],
}

impl Course {
    pub fn circuit(c: &Circuit, cone_offset: usize) -> Course {
        let mut steps = Vec::new();
        let mut stations = vec!["START".to_string()];
        let mut gate = 0;
        for s in c.stations.iter().skip(1) {
            stations.push(s.label.to_string());
            let station = stations.len() - 1;
            steps.push(Step {
                check: Check::Gate { a: s.a, b: s.b },
                entry: None,
                near: Some(widen(s.a, s.b, NEAR)),
                station,
            });
            // The mud chicane's gates after its line.
            if s.key == "mud" {
                for g in &c.gates {
                    gate += 1;
                    steps.push(Step {
                        check: Check::Gate { a: g.a, b: g.b },
                        entry: None,
                        near: None,
                        station,
                    });
                }
            }
        }
        debug_assert_eq!(gate, c.gates.len());
        stations.push("FINISH".to_string());
        let s0 = &c.stations[0];
        steps.push(Step {
            check: Check::Gate { a: s0.a, b: s0.b },
            entry: None,
            near: None,
            station: stations.len() - 1,
        });
        Course {
            place: Place::Circuit,
            bounds: c.area.bounds,
            start: Start::Line([s0.a, s0.b]),
            steps,
            stations,
            laps: true,
            one_way: false,
            cones: c.cones.clone(),
            cone_offset,
            home: (s0.start, s0.yaw),
            start_box: crate::circuit::START_BOX,
        }
    }

    pub fn yard(y: &TestYard, cone_offset: usize) -> Course {
        let mut steps = Vec::new();
        let mut stations = Vec::new();
        for ch in &y.challenges {
            stations.push(ch.label.to_string());
            let station = stations.len() - 1;
            for (j, c) in ch.checks.iter().enumerate() {
                steps.push(Step {
                    check: c.clone(),
                    entry: (j == 0).then_some(ch.entry),
                    near: (j == 0).then_some(ch.entry),
                    station,
                });
            }
        }
        // (The start box's challenge: its start point is the box's centre, facing out.)
        let home = (y.challenges[0].start, y.challenges[0].yaw);
        Course {
            place: Place::Yard,
            bounds: y.area.bounds,
            start: Start::Box(y.start_box),
            steps,
            stations,
            laps: false,
            one_way: false,
            cones: y.cones.clone(),
            cone_offset,
            home,
            start_box: y.start_box,
        }
    }

    pub fn holds(&self, p: [f64; 2]) -> bool {
        let b = &self.bounds;
        p[0] >= b[0] && p[0] <= b[1] && p[1] >= b[2] && p[1] <= b[3]
    }
}

/// Both courses, with their cones' places in the lot's cone list (the circuit's right
/// after the lot's own, then the yard's: `Layout::parking_lot`).
pub fn courses(lot_cones: usize) -> Vec<Course> {
    let c = Circuit::shared();
    let y = TestYard::shared();
    let n = c.cones.len();
    vec![
        Course::circuit(c, lot_cones),
        Course::yard(y, lot_cones + n),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// In the place, not started (not standing in the start box).
    Idle,
    /// Standing still in the start box: the start may be pressed (`Run::arm`). Stays
    /// so after the start while the place's cones come out (`Run::arming`).
    Ready,
    /// Started from the box, under a driver's name: the clock starts on leaving the box
    /// (the yard) or crossing the line (the loop).
    Armed,
    Running,
    /// Finished (the yard).
    Done,
}

/// A run's penalties counted by kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Cones knocked over.
    pub cones: u32,
    /// Gates or checks missed.
    pub missed: u32,
    /// Over the line (the stop box's far line, the hill start's stop line).
    pub over: u32,
}

impl Counts {
    /// The penalties these come to [s]: the one formula for them.
    pub fn seconds(&self) -> f64 {
        CONE_S * self.cones as f64 + MISSED_S * self.missed as f64 + OVER_S * self.over as f64
    }

    /// No penalty at all.
    pub fn is_clean(&self) -> bool {
        *self == Counts::default()
    }

    pub fn add(&mut self, o: Counts) {
        self.cones += o.cones;
        self.missed += o.missed;
        self.over += o.over;
    }
}

/// One penalty as it happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Penalty {
    /// A cone knocked over.
    Cone,
    /// This many gates or checks missed at once.
    Missed(u32),
    /// Over the line.
    Over,
}

impl Penalty {
    /// What it costs [s].
    pub fn seconds(self) -> f64 {
        match self {
            Penalty::Cone => Counts {
                cones: 1,
                ..Counts::default()
            },
            Penalty::Missed(n) => Counts {
                missed: n,
                ..Counts::default()
            },
            Penalty::Over => Counts {
                over: 1,
                ..Counts::default()
            },
        }
        .seconds()
    }
}

/// What a step of the run produced.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The clock started (a run, or the next lap): the place's cones can stand up again.
    Started,
    /// A lap of the circuit or the yard's run, finished: time and penalties [s], and the
    /// stations or challenges missed whole (more than none: no time).
    Finished {
        time: f64,
        penalties: f64,
        skipped: u32,
        /// The penalties by kind (`counts.seconds()` is `penalties`).
        counts: Counts,
    },
    /// A new furthest station.
    Reached(usize),
    /// A check passed in order (its line crossed): the step and the time since the start
    /// [s] (the coast road's splits).
    Passed { step: usize, time: f64 },
    /// A penalty, as it happens (while running).
    Penalty(Penalty),
}

/// Who is driving a run: the name given at the start (`None`: no name, shown as "—").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entrant {
    pub name: Option<String>,
}

/// A run in a place.
#[derive(Clone, Debug)]
pub struct Run {
    pub phase: Phase,
    /// Who started it (from arming on; kept across the loop's laps).
    pub entrant: Option<Entrant>,
    /// The start was pressed at this time [s] and the place's cones are coming out: the
    /// run, still `Ready`, becomes `Armed` `CONE_FADE_S` later (`update`), if the car has
    /// not left the box meanwhile.
    pub arming: Option<f64>,
    pub t0: f64,
    pub now: f64,
    /// The next step.
    pub step: usize,
    pub cones_hit: u32,
    pub missed: u32,
    pub over: u32,
    /// The furthest station reached in order (none missed whole before it).
    pub furthest: usize,
    pub lap: u32,
    /// The last lap: total [s] and the stations missed whole in it.
    pub last_lap: Option<(f64, u32)>,
    pub result: Option<(f64, f64)>,
    /// Per course step: the lap's or the run's total [s] (time plus penalties so far)
    /// when it was passed, this lap; `None` until passed, and for a step missed.
    pub splits: Vec<Option<f64>>,
    /// The splits of the lap just finished (the circuit; the yard: its run's), set before
    /// the next lap begins. Empty before the first finish.
    pub last_splits: Vec<Option<f64>>,
    cones_down: Vec<bool>,
    /// Which stations the car came to in this lap or run (`Step::near`, or a check of
    /// it passed).
    entered: Vec<bool>,
    last: Option<Obs>,
    /// Per-check state: angle about one or two centres, a stop's time, over the line.
    acc: [f64; 2],
    still_since: Option<f64>,
    crossed: bool,
}

/// Whether segment p → q crosses segment a → b.
pub fn crosses(p: [f64; 2], q: [f64; 2], a: [f64; 2], b: [f64; 2]) -> bool {
    let (d1, d2) = (side(a, b, p), side(a, b, q));
    let (d3, d4) = (side(p, q, a), side(p, q, b));
    d1 * d2 < 0.0 && d3 * d4 < 0.0 || (d2 == 0.0 && d1 != 0.0 && d3 * d4 <= 0.0)
}

/// Where along p → q (0 to 1) it crosses a → b, if it does.
pub fn cross_at(p: [f64; 2], q: [f64; 2], a: [f64; 2], b: [f64; 2]) -> Option<f64> {
    if !crosses(p, q, a, b) {
        return None;
    }
    let (d1, d2) = (side(a, b, p), side(a, b, q));
    Some(if d1 == d2 {
        1.0
    } else {
        (d1 / (d1 - d2)).clamp(0.0, 1.0)
    })
}

/// Where along p → q (0 to 1) it crosses the course's line a → b: any way, or on a
/// one-way course only from the side before it (`Course::one_way`).
fn line_at(course: &Course, p: [f64; 2], q: [f64; 2], a: [f64; 2], b: [f64; 2]) -> Option<f64> {
    cross_at(p, q, a, b).filter(|_| !course.one_way || side(a, b, p) > 0.0)
}

/// (u − o) × (v − o): positive with v to the left of o → u (x east, z south: seen from
/// above, clockwise).
fn side(o: [f64; 2], u: [f64; 2], v: [f64; 2]) -> f64 {
    (u[0] - o[0]) * (v[1] - o[1]) - (u[1] - o[1]) * (v[0] - o[0])
}

/// The time at fraction `f` between two observations.
fn time_at(last: &Obs, o: &Obs, f: f64) -> f64 {
    last.t + f * (o.t - last.t)
}

fn angle_about(c: [f64; 2], p: [f64; 2]) -> f64 {
    (p[1] - c[1]).atan2(p[0] - c[0])
}

fn wrap(a: f64) -> f64 {
    a - TAU * ((a + std::f64::consts::PI) / TAU).floor()
}

fn inside_quad(q: [[f64; 2]; 4], p: [f64; 2]) -> bool {
    let mut sign = 0.0;
    for i in 0..4 {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        let s = side(a, b, p);
        if s != 0.0 {
            if sign != 0.0 && s.signum() != sign {
                return false;
            }
            sign = s.signum();
        }
    }
    true
}

fn in_box(b: &[f64; 4], p: [f64; 2]) -> bool {
    p[0] >= b[0] && p[0] <= b[1] && p[1] >= b[2] && p[1] <= b[3]
}

/// Where along p → q (0 to 1) it leaves the box (p inside, q outside).
fn leaves_box(b: &[f64; 4], p: [f64; 2], q: [f64; 2]) -> f64 {
    let c = [[b[0], b[2]], [b[1], b[2]], [b[1], b[3]], [b[0], b[3]]];
    (0..4)
        .filter_map(|i| cross_at(p, q, c[i], c[(i + 1) % 4]))
        .fold(1.0, f64::min)
}

/// A cone knocked over: moved off its spot or tipped.
fn is_down(&(moved, up): &(f64, f64)) -> bool {
    moved > CONE_MOVED || up < CONE_TIP_UP_Y
}

impl Run {
    pub fn new(course: &Course) -> Run {
        Run {
            phase: Phase::Idle,
            entrant: None,
            arming: None,
            t0: 0.0,
            now: 0.0,
            step: 0,
            cones_hit: 0,
            missed: 0,
            over: 0,
            furthest: 0,
            lap: 0,
            last_lap: None,
            result: None,
            splits: vec![None; course.steps.len()],
            last_splits: Vec::new(),
            cones_down: vec![false; course.cones.len()],
            entered: vec![false; course.stations.len()],
            last: None,
            acc: [0.0; 2],
            still_since: None,
            crossed: false,
        }
    }

    /// A new run already armed, its cones out at once (the restart key, after a run
    /// with an entrant).
    pub fn armed(course: &Course, e: Entrant) -> Run {
        let mut r = Run::new(course);
        r.set_armed(e);
        r
    }

    /// The start pressed, under `e` (a new name replaces the one before). In `Ready` the
    /// cones begin to come out (`arming`) and the run is armed `CONE_FADE_S` later, in
    /// `update`; pressed again meanwhile, or in `Armed`, only the name changes. Otherwise
    /// false and nothing changes.
    pub fn arm(&mut self, e: Entrant) -> bool {
        match self.phase {
            Phase::Ready => {
                self.arming.get_or_insert(self.now);
            }
            Phase::Armed => {}
            _ => return false,
        }
        self.entrant = Some(e);
        true
    }

    /// Into `Armed`: the one place a run becomes armed.
    fn set_armed(&mut self, e: Entrant) {
        self.phase = Phase::Armed;
        self.entrant = Some(e);
        self.arming = None;
    }

    /// The car's speed at the last observation [m/s] (none yet: infinite).
    pub fn speed(&self) -> f64 {
        self.last.map_or(f64::INFINITY, |o| o.speed)
    }

    /// The penalties so far, by kind.
    pub fn counts(&self) -> Counts {
        Counts {
            cones: self.cones_hit,
            missed: self.missed,
            over: self.over,
        }
    }

    /// The car was put down elsewhere between the last observation and the next (a reset
    /// in place on the coast road): no line counts across the move, the clock goes on.
    pub fn forget_last(&mut self) {
        self.last = None;
    }

    /// Penalties so far [s].
    pub fn penalties(&self) -> f64 {
        self.counts().seconds()
    }

    /// The clock shown: driving time plus the penalties so far [s]; finished, the
    /// result's total; 0 before the start.
    pub fn total(&self) -> f64 {
        match self.phase {
            Phase::Running => self.clock() + self.penalties(),
            Phase::Done => self.result.map_or(0.0, |(t, p)| t + p),
            _ => 0.0,
        }
    }

    /// The running clock [s] (0 before the start).
    pub fn clock(&self) -> f64 {
        match self.phase {
            Phase::Running => self.now - self.t0,
            Phase::Done => self.result.map_or(0.0, |r| r.0),
            _ => 0.0,
        }
    }

    /// The cones as they stand now count as they are: one down already is not a hit of
    /// this run (after the place's cones were stood up for a new run or lap).
    pub fn take_cones(&mut self, cones: &[(f64, f64)]) {
        for (d, c) in self.cones_down.iter_mut().zip(cones) {
            *d = is_down(c);
        }
    }

    fn begin(&mut self, t: f64, ev: &mut Vec<Event>) {
        self.phase = Phase::Running;
        self.t0 = t;
        self.step = 0;
        self.cones_hit = 0;
        self.missed = 0;
        self.over = 0;
        self.result = None;
        self.splits.iter_mut().for_each(|s| *s = None);
        self.entered.iter_mut().for_each(|m| *m = false);
        self.reset_check();
        ev.push(Event::Started);
    }

    fn reset_check(&mut self) {
        self.acc = [0.0; 2];
        self.still_since = None;
        self.crossed = false;
    }

    /// Stations behind the run that the car never came to (a shortcut past them): all
    /// their checks behind it, none passed and their `near` line never crossed.
    pub fn skipped(&self, course: &Course) -> u32 {
        let mut n = 0;
        let mut k = 0;
        while k < course.steps.len().min(self.step) {
            let st = course.steps[k].station;
            let mut j = k;
            while j < course.steps.len() && course.steps[j].station == st {
                j += 1;
            }
            n += (j <= self.step && !self.entered[st]) as u32;
            k = j;
        }
        n
    }

    /// The next step: the current one passed at `t` (its split taken), or missed (`None`:
    /// no split).
    fn advance(&mut self, course: &Course, t: Option<f64>, ev: &mut Vec<Event>) {
        if let Some(t) = t {
            let total = t - self.t0 + self.penalties();
            if let Some(s) = self.splits.get_mut(self.step) {
                *s = Some(total);
            }
        }
        self.step += 1;
        self.reset_check();
        let st = course
            .steps
            .get(self.step.saturating_sub(1))
            .map_or(0, |s| s.station);
        if st > self.furthest && self.skipped(course) == 0 {
            self.furthest = st;
            ev.push(Event::Reached(st));
        }
    }

    /// The next station's name.
    pub fn next_label<'a>(&self, course: &'a Course) -> &'a str {
        match self.phase {
            Phase::Running => course
                .steps
                .get(self.step)
                .map_or("FINISH", |s| &course.stations[s.station]),
            _ => &course.stations[0],
        }
    }

    /// One observation after a physics step. `cones`: (moved from its spot [m], its
    /// axis's up component) of each of the course's cones.
    pub fn update(&mut self, course: &Course, o: Obs, cones: &[(f64, f64)]) -> Vec<Event> {
        let mut ev = Vec::new();
        // Sim time went back (it does not: a guard). The run starts again.
        if self.last.is_some_and(|l| o.t < l.t) {
            *self = Run::new(course);
        }
        let Some(last) = self.last.replace(o) else {
            return ev;
        };
        self.now = o.t;
        // A jump on a one-way course: no line counts across it.
        if course.one_way && (o.pos[0] - last.pos[0]).hypot(o.pos[1] - last.pos[1]) > JUMP {
            return ev;
        }
        // Cones knocked over while running (each once).
        for (k, c) in cones.iter().enumerate() {
            if !self.cones_down[k] && is_down(c) {
                self.cones_down[k] = true;
                if self.phase == Phase::Running {
                    self.cones_hit += 1;
                    ev.push(Event::Penalty(Penalty::Cone));
                }
            }
        }
        let sb = &course.start_box;
        match (&course.start, self.phase) {
            // A one-way course (the coast road) has no start box and no "Who's driving?":
            // its line starts the clock whenever no run is going, again after a finish
            // (the car has driven back to it).
            (Start::Line(l), p) if course.one_way && p != Phase::Running => {
                if let Some(f) = line_at(course, last.pos, o.pos, l[0], l[1]) {
                    self.begin(time_at(&last, &o, f), &mut ev);
                }
                return ev;
            }
            (_, Phase::Idle | Phase::Done) => {
                // Standing still in the box: ready (the start may be pressed).
                if in_box(sb, o.pos) && o.speed < STOPPED {
                    self.phase = Phase::Ready;
                }
                return ev;
            }
            (_, Phase::Ready) => {
                if !in_box(sb, o.pos) {
                    // Out of the box without the start: back to idle. Out of it while
                    // the cones were coming out: the start is void, nobody's run.
                    self.phase = Phase::Idle;
                    if self.arming.take().is_some() {
                        self.entrant = None;
                    }
                } else if self.arming.is_some_and(|t| o.t - t >= CONE_FADE_S) {
                    // The cones are out: armed.
                    let e = self.entrant.clone().unwrap_or_default();
                    self.set_armed(e);
                }
                return ev;
            }
            (Start::Box(b), Phase::Armed) => {
                if !in_box(b, o.pos) {
                    let f = leaves_box(b, last.pos, o.pos);
                    self.begin(time_at(&last, &o, f), &mut ev);
                }
                return ev;
            }
            (Start::Line(l), Phase::Armed) => {
                // (Leaving the box does not start it: the line does.)
                if let Some(f) = line_at(course, last.pos, o.pos, l[0], l[1]) {
                    self.begin(time_at(&last, &o, f), &mut ev);
                }
                return ev;
            }
            (_, Phase::Running) => {}
        }
        // Came to a station: the next check's or any later one's (a car that ran wide
        // past one station and then past the next came to both, whichever line the
        // run waits at).
        if let Some(cur) = course.steps.get(self.step) {
            for st in &course.steps[self.step..] {
                if let Some(l) = st.near.filter(|_| st.station >= cur.station) {
                    if crosses(last.pos, o.pos, l[0], l[1]) {
                        self.entered[st.station] = true;
                    }
                }
            }
        }
        // A later check's line (or entry) crossed first: the ones before it are missed.
        // (The finish line of a lap only from the last station on: it is the start line,
        // just crossed.)
        let n = course.steps.len();
        let last_station = course.steps[n - 1].station - 1;
        let at_last = course.steps[self.step.min(n - 1)].station >= last_station;
        for j in self.step + 1..n {
            let line = match (&course.steps[j].entry, &course.steps[j].check) {
                (Some(e), _) => Some(*e),
                (None, Check::Gate { a, b }) if !course.laps || j + 1 < n || at_last => {
                    Some([*a, *b])
                }
                _ => None,
            };
            if let Some(l) = line {
                if let Some(f) = line_at(course, last.pos, o.pos, l[0], l[1]) {
                    // (A one-way course, the coast road, has no penalty seconds: a split
                    // missed makes its run no record, `skipped`.)
                    if !course.one_way {
                        let k = (j - self.step) as u32;
                        self.missed += k;
                        ev.push(Event::Penalty(Penalty::Missed(k)));
                    }
                    // At that station now (through its entry, or its gate).
                    self.entered[course.steps[j].station] = true;
                    // Through a gate: that one is passed too.
                    let through = course.steps[j].entry.is_none();
                    let t = time_at(&last, &o, f);
                    // The last one missed (no split), then on.
                    self.step = j - 1;
                    self.advance(course, None, &mut ev);
                    if through {
                        ev.push(Event::Passed {
                            step: j,
                            time: t - self.t0,
                        });
                        self.advance(course, Some(t), &mut ev);
                        if self.step >= n {
                            // Through the finish line.
                            self.finish(course, t, &mut ev);
                            return ev;
                        }
                    }
                    break;
                }
            }
        }
        let Some(step) = course.steps.get(self.step) else {
            return ev;
        };
        // When the check was met, if it was.
        let done: Option<f64> = match &step.check {
            Check::Gate { a, b } => {
                line_at(course, last.pos, o.pos, *a, *b).map(|f| time_at(&last, &o, f))
            }
            Check::Round { c, r } => {
                let d = (o.pos[0] - c[0]).hypot(o.pos[1] - c[1]);
                if d <= *r {
                    self.acc[0] += wrap(angle_about(*c, o.pos) - angle_about(*c, last.pos));
                }
                (self.acc[0].abs() >= TAU).then_some(o.t)
            }
            Check::Eight { c, r } => {
                // Round the nearer cone, within r of it.
                let d = |k: usize| (o.pos[0] - c[k][0]).hypot(o.pos[1] - c[k][1]);
                let k = if d(0) <= d(1) { 0 } else { 1 };
                if d(k) <= *r {
                    self.acc[k] += wrap(angle_about(c[k], o.pos) - angle_about(c[k], last.pos));
                }
                (self.acc[0].abs() >= EIGHT_TURN * TAU
                    && self.acc[1].abs() >= EIGHT_TURN * TAU
                    && self.acc[0].signum() != self.acc[1].signum())
                .then_some(o.t)
            }
            Check::StopBox { far, near } => {
                if !self.crossed && crosses(last.nose, o.nose, far[0], far[1]) {
                    self.crossed = true;
                    self.over += 1;
                    ev.push(Event::Penalty(Penalty::Over));
                }
                let q = [far[0], far[1], near[1], near[0]];
                (o.speed < STOPPED && inside_quad(q, o.nose)).then_some(o.t)
            }
            Check::StopLine { a, b, depth } => {
                // Before the line: (b − a) × (nose − a) > 0. Stopped within `depth` of it
                // on either side, the nose between the line's ends: met (over it: the
                // over-the-line penalty). Driven on without stopping: the next check's
                // line finds it missed.
                let len = (b[0] - a[0]).hypot(b[1] - a[1]);
                let s = side(*a, *b, o.nose) / len;
                let along =
                    ((o.nose[0] - a[0]) * (b[0] - a[0]) + (o.nose[1] - a[1]) * (b[1] - a[1])) / len;
                if o.speed < STOPPED && s.abs() <= *depth && (0.0..=len).contains(&along) {
                    if s < 0.0 {
                        self.over += 1;
                        ev.push(Event::Penalty(Penalty::Over));
                    }
                    Some(o.t)
                } else {
                    None
                }
            }
            Check::Park { c, half, out } => {
                let ok = |p: &Obs| {
                    (p.pos[0] - c[0]).abs() <= half[0]
                        && (p.pos[1] - c[1]).abs() <= half[1]
                        && p.fwd[0] * out[0] + p.fwd[1] * out[1] >= PARK_ANGLE.cos()
                };
                if ok(&o) && o.speed < PARK_STILL {
                    let since = *self.still_since.get_or_insert_with(|| {
                        // Came to rest between the two observations: where the speed
                        // fell through the threshold.
                        if ok(&last) && last.speed >= PARK_STILL {
                            let f = (last.speed - PARK_STILL) / (last.speed - o.speed);
                            time_at(&last, &o, f)
                        } else {
                            o.t
                        }
                    });
                    (o.t - since >= PARK_HOLD).then_some(since + PARK_HOLD)
                } else {
                    self.still_since = None;
                    None
                }
            }
        };
        if let Some(t) = done {
            self.entered[step.station] = true;
            ev.push(Event::Passed {
                step: self.step,
                time: t - self.t0,
            });
            self.advance(course, Some(t), &mut ev);
            if self.step >= course.steps.len() {
                self.finish(course, t, &mut ev);
            }
        }
        ev
    }

    /// The last check passed at `t`: the lap or the run ends.
    fn finish(&mut self, course: &Course, t: f64, ev: &mut Vec<Event>) {
        let time = t - self.t0;
        let pen = self.penalties();
        let skipped = self.skipped(course);
        ev.push(Event::Finished {
            time,
            penalties: pen,
            skipped,
            counts: self.counts(),
        });
        self.last_splits = self.splits.clone();
        if course.laps {
            self.lap += 1;
            self.last_lap = Some((time + pen, skipped));
            // The next lap from the line.
            self.begin(t, ev);
        } else {
            self.phase = Phase::Done;
            self.result = Some((time, pen));
        }
    }
}

/// A finished lap or run, as the bests take it.
#[derive(Clone, Debug, PartialEq)]
pub struct Finish {
    /// The time on the clock without the penalties [s].
    pub driving: f64,
    pub counts: Counts,
    /// Stations or challenges missed whole: more than none is no time.
    pub skipped: u32,
    pub name: Option<String>,
    /// Local date, "YYYY-MM-DD".
    pub date: Option<String>,
}

impl Finish {
    /// Driving time plus the penalties [s].
    pub fn total(&self) -> f64 {
        self.driving + self.counts.seconds()
    }
}

/// One car's best in one place: the best run's total, how it came about, who drove it and
/// when, and the furthest station reached. The run's fields are `None` in rows from older
/// files (only `total` and `furthest` were kept then) and for a car with no time yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Best {
    /// Driving time plus penalties [s].
    pub total: Option<f64>,
    /// Driving time [s].
    pub driving: Option<f64>,
    pub counts: Option<Counts>,
    pub name: Option<String>,
    /// Local date, "YYYY-MM-DD".
    pub date: Option<String>,
    pub furthest: usize,
}

/// Best results per place and car, and the place's record across the cars. Saved in
/// `best_times.json` next to the setups (`paths`), by the same store the settings use
/// (`store`): one object per place and car, with the older `best_s` and `furthest` kept
/// so an older game still reads its times.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bests {
    /// (place key, car key) → the car's best there.
    pub rows: std::collections::BTreeMap<(String, String), Best>,
}

impl Bests {
    pub fn file() -> std::path::PathBuf {
        crate::paths::dirs().data.join("best_times.json")
    }

    pub fn get(&self, place: Place, car: &str) -> Best {
        self.rows
            .get(&(place.key().to_string(), car.to_string()))
            .cloned()
            .unwrap_or_default()
    }

    /// The place's record: the car and its row with the lowest total in tenths, as the clock
    /// shows it; on equal totals the
    /// earlier date (a row without one last), then the car key. Rows with no time are not
    /// in it.
    pub fn record(&self, place: Place) -> Option<(String, Best)> {
        self.rows
            .iter()
            .filter(|((p, _), b)| p == place.key() && b.total.is_some())
            .min_by(|((_, ca), a), ((_, cb), b)| {
                // At the clock's precision, as the verdict compares: a tie in tenths goes
                // to the earlier date, so a run that reads the same takes no record.
                let t = tenths(a.total.unwrap()).cmp(&tenths(b.total.unwrap()));
                let d = match (&a.date, &b.date) {
                    (Some(x), Some(y)) => x.cmp(y),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                };
                t.then(d).then(ca.cmp(cb))
            })
            .map(|((_, c), b)| (c.clone(), b.clone()))
    }

    /// A new furthest station; whether it changed anything.
    pub fn note_reached(&mut self, place: Place, car: &str, reached: usize) -> bool {
        let e = self
            .rows
            .entry((place.key().to_string(), car.to_string()))
            .or_default();
        let old = e.furthest;
        e.furthest = e.furthest.max(reached);
        e.furthest != old
    }

    /// Records a finished lap or run: a best only with no station or challenge missed
    /// whole and a total below the old one in tenths (a tie keeps the holder), and then the whole run's row (total, driving
    /// time, penalties, name, date) is the new one's; the furthest station as reached.
    /// Whether it changed anything.
    pub fn note_finish(&mut self, place: Place, car: &str, f: &Finish, reached: usize) -> bool {
        let e = self
            .rows
            .entry((place.key().to_string(), car.to_string()))
            .or_default();
        let old = e.clone();
        let total = f.total();
        // Faster at the clock's precision (`tenths`, as `results::verdict` compares): a run
        // that reads the same as the best is a tie and leaves the holder's row as it is.
        if f.skipped == 0 && e.total.is_none_or(|b| tenths(total) < tenths(b)) {
            *e = Best {
                total: Some(total),
                driving: Some(f.driving),
                counts: Some(f.counts),
                name: f.name.clone(),
                date: f.date.clone(),
                furthest: e.furthest,
            };
        }
        e.furthest = e.furthest.max(reached);
        *e != old
    }

    pub fn to_json(&self) -> String {
        let mut m = serde_json::Map::new();
        for ((p, c), b) in &self.rows {
            let place = m
                .entry(p.clone())
                .or_insert_with(|| serde_json::Value::Object(Default::default()));
            // `best_s` and `furthest` as before; the rest only when known.
            let mut row = serde_json::json!({ "best_s": b.total, "furthest": b.furthest });
            if let Some(d) = b.driving {
                row["driving_s"] = d.into();
            }
            if let Some(n) = b.counts {
                row["cones"] = n.cones.into();
                row["missed"] = n.missed.into();
                row["over"] = n.over.into();
            }
            if let Some(n) = &b.name {
                row["name"] = n.as_str().into();
            }
            if let Some(d) = &b.date {
                row["date"] = d.as_str().into();
            }
            place[c.as_str()] = row;
        }
        serde_json::to_string_pretty(&serde_json::Value::Object(m)).unwrap() + "\n"
    }

    /// Reads what it can: a field missing or of the wrong type is `None` (0 for
    /// `furthest`, no counts unless all three are there), and the row and the others stay;
    /// names are cleaned as the prompt cleans them (`name_prompt::clean_name`);
    /// a file that is not JSON gives no bests.
    pub fn from_json(text: &str) -> Bests {
        let mut b = Bests::default();
        let Ok(serde_json::Value::Object(m)) = serde_json::from_str(text) else {
            return b;
        };
        let count = |v: &serde_json::Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
        for (p, cars) in m {
            let Some(cars) = cars.as_object() else {
                continue;
            };
            for (c, v) in cars {
                let counts = match (count(&v["cones"]), count(&v["missed"]), count(&v["over"])) {
                    (Some(cones), Some(missed), Some(over)) => Some(Counts {
                        cones,
                        missed,
                        over,
                    }),
                    _ => None,
                };
                let row = Best {
                    total: v["best_s"].as_f64(),
                    driving: v["driving_s"].as_f64(),
                    counts,
                    // Cleaned as a typed name is: a hand-edited file shows no 30-letter
                    // or two-line names on the cards.
                    name: v["name"].as_str().and_then(crate::name_prompt::clean_name),
                    date: v["date"].as_str().map(str::to_string),
                    furthest: v["furthest"].as_u64().unwrap_or(0) as usize,
                };
                b.rows.insert((p.clone(), c.clone()), row);
            }
        }
        b
    }

    pub fn load(path: &std::path::Path) -> Bests {
        crate::store::read_to_string(path)
            .map(|t| Bests::from_json(&t))
            .unwrap_or_default()
    }

    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(d) = path.parent() {
            let _ = crate::store::create_dir_all(d);
        }
        crate::store::write(path, &self.to_json())
            .map_err(|e| format!("cannot save {}: {e}", path.display()))
    }
}

/// A time in whole tenths of a second, as the clock shows it (never below zero): the one
/// rounding for every time shown and compared (`clock_text`, `results::verdict`).
pub fn tenths(t: f64) -> i64 {
    // (the decimal rounding of the formatter, not of a product by ten)
    (format!("{:.1}", t.max(0.0)).parse::<f64>().unwrap_or(0.0) * 10.0).round() as i64
}

/// m:ss.s. The whole time is rounded to tenths first and then split into minutes and
/// seconds, so 119.96 s reads "2:00.0" (not "1:60.0").
pub fn clock_text(t: f64) -> String {
    let n = tenths(t);
    format!("{}:{:02}.{}", n / 600, n % 600 / 10, n % 10)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// Distance from the centre of mass to the nose in the scripted runs [m].
    const NOSE: f64 = 1.7;
    /// Scripted speed [m/s] and observation spacing [s].
    const V: f64 = 8.0;
    const DT: f64 = 0.05;

    /// A scripted drive: feeds a run observations along a path at `V`, with stops.
    struct Drive<'a> {
        course: &'a Course,
        run: Run,
        t: f64,
        p: [f64; 2],
        fwd: [f64; 2],
        cones: Vec<(f64, f64)>,
        events: Vec<Event>,
    }

    impl<'a> Drive<'a> {
        fn new(course: &'a Course, p: [f64; 2], fwd: [f64; 2]) -> Drive<'a> {
            let n = course.cones.len();
            let mut d = Drive {
                course,
                run: Run::new(course),
                t: 0.0,
                p,
                fwd,
                cones: vec![(0.0, 1.0); n],
                events: Vec::new(),
            };
            d.feed(0.0);
            d
        }

        /// As `new`, the run already armed (the start pressed, no name).
        fn new_armed(course: &'a Course, p: [f64; 2], fwd: [f64; 2]) -> Drive<'a> {
            let mut d = Drive::new(course, p, fwd);
            d.run = Run::armed(course, Entrant::default());
            d.feed(0.0);
            d
        }

        fn feed(&mut self, speed: f64) {
            let o = Obs {
                t: self.t,
                pos: self.p,
                nose: [
                    self.p[0] + NOSE * self.fwd[0],
                    self.p[1] + NOSE * self.fwd[1],
                ],
                fwd: self.fwd,
                speed,
            };
            let ev = self.run.update(self.course, o, &self.cones);
            self.events.extend(ev);
        }

        /// Forward (or backward, nose the other way) in a straight line to `q`.
        fn go(&mut self, q: [f64; 2], reverse: bool) {
            let (dx, dz) = (q[0] - self.p[0], q[1] - self.p[1]);
            let len = dx.hypot(dz);
            if len < 1e-9 {
                return;
            }
            let dir = [dx / len, dz / len];
            self.fwd = if reverse { [-dir[0], -dir[1]] } else { dir };
            let n = (len / (V * DT)).ceil() as usize;
            let p0 = self.p;
            for i in 1..=n {
                let f = i as f64 / n as f64;
                self.p = [p0[0] + f * dx, p0[1] + f * dz];
                self.t += DT;
                self.feed(V);
            }
        }

        fn path(&mut self, pts: &[[f64; 2]]) {
            for &q in pts {
                self.go(q, false);
            }
        }

        /// Round `c` from where the car is, `turns` of a full turn (sign: direction).
        fn circle(&mut self, c: [f64; 2], turns: f64) {
            let r = (self.p[0] - c[0]).hypot(self.p[1] - c[1]);
            let a0 = (self.p[1] - c[1]).atan2(self.p[0] - c[0]);
            let n = (turns.abs() * 2.0 * PI * r / (V * DT)).ceil() as usize;
            for i in 1..=n {
                let a = a0 + turns * 2.0 * PI * i as f64 / n as f64;
                let q = [c[0] + r * a.cos(), c[1] + r * a.sin()];
                self.go(q, false);
            }
        }

        /// Stand still for `s` seconds.
        fn wait(&mut self, s: f64) {
            let n = (s / DT).round() as usize;
            for _ in 0..n {
                self.t += DT;
                self.feed(0.0);
            }
        }

        /// The finishes: time, penalties, stations missed whole.
        fn finished(&self) -> Vec<(f64, f64, u32)> {
            self.events
                .iter()
                .filter_map(|e| match e {
                    Event::Finished {
                        time,
                        penalties,
                        skipped,
                        ..
                    } => Some((*time, *penalties, *skipped)),
                    _ => None,
                })
                .collect()
        }
    }

    fn dir(yaw: f64) -> [f64; 2] {
        [yaw.cos(), -yaw.sin()]
    }

    fn add(p: [f64; 2], d: [f64; 2], k: f64) -> [f64; 2] {
        [p[0] + k * d[0], p[1] + k * d[1]]
    }

    fn mid(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
        [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])]
    }

    /// How the yard's scripted run goes wrong (none: clean).
    #[derive(Clone, Copy, Default)]
    struct Faults {
        cone: bool,
        skip_gate: bool,
        over_box: bool,
        /// Over the hill start's line without stopping.
        over_hill_line: bool,
        /// Stopped a little over the hill start's line.
        past_hill_line: bool,
        /// The drift exit's gate passed 3 m wide.
        wide_drift: bool,
        /// Over the stop box and on without stopping.
        through_box: bool,
    }

    fn yard_run(f: Faults) -> (Drive<'static>, f64) {
        let y = Box::leak(Box::new(TestYard::new()));
        let course = Box::leak(Box::new(Course::yard(y, 0)));
        let ch = |k: &str| y.challenges.iter().find(|c| c.key == k).unwrap();
        let sb = y.start_box;
        let x0 = 0.5 * (sb[0] + sb[1]);
        let mut d = Drive::new(course, [x0, 69.0], [0.0, 1.0]);
        d.wait(0.5);
        assert_eq!(d.run.phase, Phase::Ready);
        assert!(d.run.arm(Entrant::default()));
        d.wait(CONE_FADE_S + DT); // (the cones come out: armed)
        assert_eq!(d.run.phase, Phase::Armed);
        // Out of the box: the clock starts.
        d.go([x0, 80.0], false);
        assert_eq!(d.run.phase, Phase::Running);
        let t_start = d.run.t0;
        // Slalom: cone k at z = 88 + 15k, passed on the side of its gate.
        let s = ch("slalom");
        for (k, c) in s.checks.iter().enumerate() {
            let Check::Gate { a, b } = c else { panic!() };
            let m = mid(*a, *b);
            // (The fault: the first cone passed on the wrong side.)
            let x = if f.skip_gate && k == 0 {
                2.0 * a[0] - m[0]
            } else {
                m[0]
            };
            d.path(&[[x, a[1] - 4.0], [x, a[1] + 4.0]]);
        }
        assert_eq!(d.run.missed, f.skip_gate as u32, "slalom");
        if f.cone {
            // A slalom cone knocked over.
            d.cones[1] = (0.6, 0.2);
        }
        // Wet pad: in through the north gap, one lap inside the ring.
        let (pc, ring) = y.pad;
        d.path(&[
            [pc[0] + 2.0, pc[1] - ring - 6.0],
            [pc[0] + 2.0, pc[1] - 8.0],
        ]);
        d.circle(pc, 1.1);
        assert_eq!(d.run.next_label(course), "DRIFT EXIT");
        // Out west through the drift gate.
        let w = ch("drift-gate");
        let Check::Gate { a, b } = w.checks[0] else {
            panic!()
        };
        let g = mid(a, b);
        // (Wide: 3 m past the gate's end, which is 1.4 m off its middle.)
        let gz = g[1] + if f.wide_drift { 4.4 } else { 0.0 };
        d.path(&[[pc[0] - 6.0, gz], [g[0] - 6.0, gz]]);
        if !f.wide_drift {
            assert_eq!(d.run.next_label(course), "OFFSET GATES");
        }
        // Offset gates.
        for c in &ch("gates").checks {
            let Check::Gate { a, b } = c else { panic!() };
            let m = mid(*a, *b);
            d.path(&[[m[0] + 3.0, m[1]], [m[0] - 3.0, m[1]]]);
        }
        assert_eq!(
            d.run.missed,
            f.skip_gate as u32 + f.wide_drift as u32,
            "gates"
        );
        // Stop box: nose inside, or over the far line first.
        let Check::StopBox { far, near } = ch("stop-box").checks[0] else {
            panic!()
        };
        let zl = mid(far[0], far[1])[1];
        let inside = 0.5 * (far[0][0] + near[0][0]);
        if f.through_box {
            // Over the far line and on to the full turn without a stop.
            d.go([far[0][0] - NOSE - 5.0, zl], false);
        } else if f.over_box {
            d.go([far[0][0] - NOSE - 1.0, zl], false);
            d.go([inside + NOSE, zl], true);
            // (Backing up, the nose points east: turn it back west, still.)
            d.fwd = [-1.0, 0.0];
            d.wait(0.5);
        } else {
            d.go([inside + NOSE, zl], false);
            d.wait(0.5);
        }
        assert_eq!(d.run.over, (f.over_box || f.through_box) as u32);
        assert_eq!(d.run.next_label(course), "FULL TURN");
        // Full turn round the single cone.
        let Check::Round { c, .. } = ch("turn").checks[0] else {
            panic!()
        };
        d.go([c[0] + 6.0, c[1]], false);
        d.circle(c, -1.1);
        assert_eq!(d.run.next_label(course), "FIGURE OF EIGHT");
        // Figure of eight: one way round the east cone, the other round the west one.
        let e = ch("eight");
        let Check::Eight { c: cc, .. } = e.checks[0] else {
            panic!()
        };
        let x = mid(cc[0], cc[1]);
        d.path(&[[x[0], e.entry[0][1] - 4.0], x]);
        d.circle(cc[1], 1.05);
        d.circle(cc[0], -1.05);
        assert_eq!(d.run.next_label(course), "HILL START");
        // Hill start: stop with the nose just short of the line, then over the top.
        let h = ch("hill-start");
        let Check::StopLine { a, .. } = h.checks[0] else {
            panic!()
        };
        let Check::Gate { a: top, .. } = h.checks[1] else {
            panic!()
        };
        let zr = 0.5 * (h.entry[0][1] + h.entry[1][1]);
        d.path(&[[h.entry[0][0] - 6.0, zr]]);
        if f.past_hill_line {
            d.go([a[0] + 0.5 - NOSE, zr], false);
            d.wait(1.0);
        } else if !f.over_hill_line {
            d.go([a[0] - 0.5 - NOSE, zr], false);
            d.wait(1.0);
        }
        d.go([top[0] + 4.0, zr], false);
        assert_eq!(
            d.run.over,
            (f.over_box || f.through_box) as u32 + f.past_hill_line as u32
        );
        assert_eq!(
            d.run.missed,
            f.skip_gate as u32
                + f.over_hill_line as u32
                + f.wide_drift as u32
                + f.through_box as u32,
            "hill start"
        );
        assert_eq!(d.run.next_label(course), "REVERSE PARK");
        // Park: past the bay, then back into it, nose out, still.
        let Check::Park { c, .. } = ch("park").checks[0] else {
            panic!()
        };
        d.go([c[0] + 4.0, zr], false);
        d.go([c[0], zr + 1.0], true);
        d.go([c[0], c[1]], true);
        assert!(d.finished().is_empty());
        d.wait(1.5);
        (d, t_start)
    }

    #[test]
    fn yard_scripted_run_times_and_penalties() {
        let (d, t0) = yard_run(Faults::default());
        let f = d.finished();
        assert_eq!(f.len(), 1, "one finish");
        let (time, pen, skipped) = f[0];
        assert_eq!(pen, 0.0);
        assert_eq!(skipped, 0);
        assert_eq!(d.run.phase, Phase::Done);
        // The clock: from leaving the box to standing still in the bay for `PARK_HOLD`.
        // (The first still observation comes one step after the last move.)
        let still_from = d.t - 1.5 + DT;
        let want = still_from + PARK_HOLD - t0;
        assert!((time - want).abs() <= 1.5 * DT, "time {time} want {want}");
        println!("yard clean run: {time:.2} s, penalties {pen}");

        for (faults, want_pen) in [
            (
                Faults {
                    cone: true,
                    ..Default::default()
                },
                CONE_S,
            ),
            (
                Faults {
                    skip_gate: true,
                    ..Default::default()
                },
                MISSED_S,
            ),
            (
                Faults {
                    over_box: true,
                    ..Default::default()
                },
                OVER_S,
            ),
            (
                Faults {
                    over_hill_line: true,
                    ..Default::default()
                },
                MISSED_S,
            ),
            (
                Faults {
                    past_hill_line: true,
                    ..Default::default()
                },
                OVER_S,
            ),
            (
                Faults {
                    wide_drift: true,
                    ..Default::default()
                },
                MISSED_S,
            ),
            (
                Faults {
                    through_box: true,
                    ..Default::default()
                },
                MISSED_S + OVER_S,
            ),
            (
                Faults {
                    cone: true,
                    skip_gate: true,
                    over_box: true,
                    over_hill_line: true,
                    ..Default::default()
                },
                CONE_S + 2.0 * MISSED_S + OVER_S,
            ),
        ] {
            let (d, _) = yard_run(faults);
            let f = d.finished();
            assert_eq!(f.len(), 1);
            assert_eq!(f[0].1, want_pen);
            // A gate or a check missed, by any margin, is a penalty: no challenge was
            // left out (the car came to each), so still a time.
            assert_eq!(f[0].2, 0);
        }
    }

    #[test]
    fn no_lap_without_a_start() {
        let c = Circuit::shared();
        let course = Course::circuit(c, 0);
        let s0 = &c.stations[0];
        let (m0, f0) = (mid(s0.a, s0.b), dir(s0.yaw));
        let mut d = Drive::new(&course, add(m0, f0, -6.0), f0);
        d.go(add(m0, f0, 20.0), false);
        assert!(!d.events.contains(&Event::Started));
        assert_eq!(d.run.phase, Phase::Idle);
        // Through the box without stopping, then over the line: still nothing.
        let b = course.start_box;
        let centre = [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])];
        let mut d = Drive::new(&course, [centre[0], b[2] - 4.0], [0.0, 1.0]);
        d.go([centre[0], 20.0], false);
        assert!(!d.events.contains(&Event::Started));
        assert_eq!(d.run.phase, Phase::Idle);
        // Ready (stopped in the box) but not armed: over the line starts nothing, and
        // leaving the box ends the ready.
        let mut d = Drive::new(&course, centre, [0.0, 1.0]);
        d.wait(0.5);
        assert_eq!(d.run.phase, Phase::Ready);
        d.go([centre[0], 20.0], false);
        assert!(!d.events.contains(&Event::Started));
        assert_eq!(d.run.phase, Phase::Idle);
        // Armed only from the box.
        assert!(!d.run.arm(Entrant::default()));
        assert_eq!(d.run.phase, Phase::Idle);
        assert_eq!(d.run.entrant, None);
    }

    #[test]
    fn the_loop_starts_from_its_box_at_the_line() {
        let c = Circuit::shared();
        let course = Course::circuit(c, 0);
        let b = course.start_box;
        assert_eq!(b, crate::circuit::START_BOX);
        let centre = [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])];
        let mut d = Drive::new(&course, centre, [0.0, 1.0]);
        d.wait(0.5);
        assert_eq!(d.run.phase, Phase::Ready);
        assert!(d.run.arm(Entrant {
            name: Some("Anna".into())
        }));
        // The cones come out first: armed `CONE_FADE_S` after the start, not before.
        assert_eq!(d.run.phase, Phase::Ready);
        assert_eq!(d.run.arming, Some(d.t));
        d.wait(CONE_FADE_S - 2.0 * DT);
        assert_eq!(d.run.phase, Phase::Ready);
        d.wait(3.0 * DT);
        assert_eq!(d.run.phase, Phase::Armed);
        assert_eq!(d.run.arming, None);
        // Armed again (a new name): still armed, the new name kept.
        assert!(d.run.arm(Entrant {
            name: Some("Ben".into())
        }));
        assert_eq!(d.run.entrant.as_ref().unwrap().name.as_deref(), Some("Ben"));
        d.go([centre[0], b[3] + 3.0], false); // out of the box, before the line
        assert_eq!(d.run.phase, Phase::Armed);
        assert!(!d.events.contains(&Event::Started));
        d.go([centre[0], 20.0], false); // over the line (z 10)
        assert_eq!(d.run.phase, Phase::Running);
        assert_eq!(d.events.iter().filter(|e| **e == Event::Started).count(), 1);
        // The clock started at the line, not at the box.
        let line_z = crate::circuit::START[1];
        let want = d.t - (20.0 - line_z) / V;
        assert!(
            (d.run.t0 - want).abs() < 2.0 * DT,
            "t0 {} want {want}",
            d.run.t0
        );
        // Running: no arming.
        assert!(!d.run.arm(Entrant::default()));
        assert_eq!(d.run.phase, Phase::Running);
        // The entrant stays on the run across laps.
        circuit_lap(&mut d, c, false, &[]);
        assert_eq!(d.run.lap, 1);
        assert_eq!(d.run.phase, Phase::Running);
        assert_eq!(d.run.entrant.as_ref().unwrap().name.as_deref(), Some("Ben"));
    }

    #[test]
    fn the_yard_box_needs_arming() {
        let y = TestYard::shared();
        let course = Course::yard(y, 0);
        let b = course.start_box;
        assert_eq!(b, y.start_box);
        let x0 = 0.5 * (b[0] + b[1]);
        let mut d = Drive::new(&course, [x0, 69.0], [0.0, 1.0]);
        d.wait(0.5);
        assert_eq!(d.run.phase, Phase::Ready);
        d.go([x0, b[3] + 4.0], false);
        assert_eq!(d.run.phase, Phase::Idle, "left without a start");
        assert!(!d.events.contains(&Event::Started));
        assert!(!d.run.arm(Entrant::default()), "only in the box");
        assert_eq!(d.run.phase, Phase::Idle);
        // Back in, stopped, armed: out of the box starts the clock.
        d.go([x0, 69.0], true);
        d.wait(0.5);
        assert_eq!(d.run.phase, Phase::Ready);
        assert!(d.run.arm(Entrant::default()));
        d.wait(0.5);
        assert_eq!(d.run.phase, Phase::Ready, "the cones still coming out");
        // Off out of the box before they are out: the start is void, nothing is timed.
        d.go([x0, b[3] + 4.0], false);
        assert_eq!(d.run.phase, Phase::Idle);
        assert_eq!((d.run.arming, d.run.entrant.clone()), (None, None));
        assert!(!d.events.contains(&Event::Started));
        d.wait(2.0 * CONE_FADE_S);
        assert_eq!(d.run.phase, Phase::Idle, "and it does not arm later");
        // Back in, started, the fade waited for: armed, and out of the box starts the
        // clock.
        d.go([x0, 69.0], true);
        d.wait(0.5);
        assert!(d.run.arm(Entrant::default()));
        d.wait(CONE_FADE_S + DT);
        assert_eq!(d.run.phase, Phase::Armed, "armed, still in the box");
        d.go([x0, b[3] + 4.0], false);
        assert_eq!(d.run.phase, Phase::Running);
        assert_eq!(d.events.iter().filter(|e| **e == Event::Started).count(), 1);
        // A restart's run: armed at once, with its entrant.
        let e = Entrant {
            name: Some("Anna".into()),
        };
        let r = Run::armed(&course, e.clone());
        assert_eq!(r.phase, Phase::Armed);
        assert_eq!(r.entrant, Some(e));
        assert_eq!(r.penalties(), 0.0);
    }

    #[test]
    fn yard_starts_only_from_the_box() {
        let y = TestYard::new();
        let course = Course::yard(&y, 0);
        // Driving past the box without stopping in it: no run.
        let mut d = Drive::new(&course, [70.0, 75.0], [1.0, 0.0]);
        d.path(&[[85.0, 75.0], [95.0, 75.0], [95.0, 90.0]]);
        assert_eq!(d.run.phase, Phase::Idle);
        // Driven through the box without stopping: no run either.
        let sb = y.start_box;
        let x0 = 0.5 * (sb[0] + sb[1]);
        let mut d = Drive::new(&course, [x0, 62.0], [0.0, 1.0]);
        d.go([x0, 63.0], false);
        d.path(&[[x0, 69.0], [x0, 90.0]]);
        assert_eq!(d.run.phase, Phase::Idle);
        // Stopped in it, then away: the clock starts where the car leaves the box.
        d.path(&[[x0 + 10.0, 80.0], [x0, 69.0]]);
        d.wait(0.5);
        assert_eq!(d.run.phase, Phase::Ready);
        assert!(d.run.arm(Entrant::default()));
        d.wait(CONE_FADE_S + DT); // (the cones come out: armed)
        assert_eq!(d.run.phase, Phase::Armed);
        let t_go = d.t;
        d.go([x0, 73.6], false);
        assert_eq!(d.run.phase, Phase::Running);
        // (4.6 m in 12 steps: the box's edge at z = 72 is 3 m in.)
        let want = t_go + 3.0 / (4.6 / 12.0) * DT;
        assert!(
            (d.run.t0 - want).abs() < 1e-9,
            "t0 {} want {want}",
            d.run.t0
        );
    }

    /// A lap through every station's line; `wide`: those stations' lines passed that far
    /// [m] beyond their end.
    fn circuit_lap(d: &mut Drive, c: &Circuit, skip_mud_gate: bool, wide: &[(&str, f64)]) {
        for s in c.stations.iter().skip(1).chain([&c.stations[0]]) {
            let f = dir(s.yaw);
            let m = match wide.iter().find(|w| w.0 == s.key) {
                Some(&(_, beyond)) => {
                    let half = 0.5 * (s.b[0] - s.a[0]).hypot(s.b[1] - s.a[1]);
                    add(mid(s.a, s.b), [-f[1], f[0]], half + beyond)
                }
                None => mid(s.a, s.b),
            };
            d.path(&[add(m, f, -3.0), add(m, f, 3.0)]);
            if s.key == "mud" {
                for (j, g) in c.gates.iter().enumerate() {
                    let gm = mid(g.a, g.b);
                    let gf = [g.b[1] - g.a[1], g.a[0] - g.b[0]];
                    let n = gf[0].hypot(gf[1]);
                    let gf = [gf[0] / n, gf[1] / n];
                    let gf = if gf[0] * f[0] + gf[1] * f[1] < 0.0 {
                        [-gf[0], -gf[1]]
                    } else {
                        gf
                    };
                    // (The fault: the first gate driven round, outside the cone.)
                    let p = if skip_mud_gate && j == 0 {
                        add(g.a, [g.a[0] - gm[0], g.a[1] - gm[1]], 1.0)
                    } else {
                        gm
                    };
                    d.path(&[add(p, gf, -1.0), add(p, gf, 1.0)]);
                }
            }
        }
    }

    #[test]
    fn circuit_scripted_laps() {
        let c = Circuit::new();
        let course = Course::circuit(&c, 0);
        let s0 = &c.stations[0];
        let f0 = dir(s0.yaw);
        let m0 = mid(s0.a, s0.b);
        let mut d = Drive::new_armed(&course, add(m0, f0, -6.0), f0);
        assert_eq!(d.run.phase, Phase::Armed);
        d.go(add(m0, f0, 3.0), false);
        assert_eq!(d.run.phase, Phase::Running);
        let t0 = d.run.t0;
        circuit_lap(&mut d, &c, false, &[]);
        let f = d.finished();
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].1, 0.0, "clean lap");
        assert_eq!(f[0].2, 0);
        assert_eq!(d.run.lap, 1);
        assert_eq!(d.run.furthest, course.stations.len() - 1);
        // The lap's time: from crossing the line to crossing it again (within a step).
        let want = d.run.t0 - t0;
        assert!((f[0].0 - want).abs() < 1e-9);
        // A flying lap, a mud gate missed and a cone down.
        d.cones[0] = (1.0, 1.0);
        circuit_lap(&mut d, &c, true, &[]);
        let f = d.finished();
        assert_eq!(f.len(), 2);
        assert_eq!(f[1].1, MISSED_S + CONE_S);
        assert_eq!(f[1].2, 0, "a mud gate missed: a penalty, still a time");
        assert_eq!(d.run.lap, 2);
    }

    #[test]
    fn penalties_come_as_events_by_kind() {
        // The yard's scripted run with a cone down, a slalom gate missed and the stop
        // box's far line overrun.
        let (d, _) = yard_run(Faults {
            cone: true,
            skip_gate: true,
            over_box: true,
            ..Default::default()
        });
        let p: Vec<Penalty> = d
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Penalty(p) => Some(*p),
                _ => None,
            })
            .collect();
        assert!(p.contains(&Penalty::Cone), "{p:?}");
        assert!(
            p.iter().any(|x| matches!(x, Penalty::Missed(n) if *n >= 1)),
            "{p:?}"
        );
        assert!(p.contains(&Penalty::Over), "{p:?}");
        let sum: f64 = p.iter().map(|x| x.seconds()).sum();
        let (_, pen, _) = d.finished()[0];
        assert_eq!(sum, pen);
        let Some(Event::Finished { counts, .. }) = d
            .events
            .iter()
            .rev()
            .find(|e| matches!(e, Event::Finished { .. }))
        else {
            unreachable!()
        };
        assert_eq!(
            *counts,
            Counts {
                cones: 1,
                missed: 1,
                over: 1
            }
        );
        assert_eq!(counts.seconds(), pen);
        assert!(!counts.is_clean());
        // Counts add up kind by kind.
        let mut c = Counts::default();
        assert!(c.is_clean());
        c.add(*counts);
        c.add(*counts);
        assert_eq!(
            c,
            Counts {
                cones: 2,
                missed: 2,
                over: 2
            }
        );
        assert_eq!(c.seconds(), 2.0 * pen);
        assert_eq!(Penalty::Missed(3).seconds(), 3.0 * MISSED_S);
    }

    #[test]
    fn the_clock_is_the_total() {
        let c = Course::yard(TestYard::shared(), 0);
        let mut r = Run::new(&c);
        assert_eq!(r.total(), 0.0, "not started");
        r.phase = Phase::Running;
        r.t0 = 0.0;
        r.now = 60.0;
        r.cones_hit = 2;
        r.missed = 1;
        assert_eq!(
            r.counts(),
            Counts {
                cones: 2,
                missed: 1,
                over: 0
            }
        );
        assert_eq!(r.penalties(), r.counts().seconds());
        assert_eq!(r.total(), 60.0 + 2.0 * CONE_S + MISSED_S);
        // Finished: the result's total.
        r.phase = Phase::Done;
        r.result = Some((70.0, 5.0));
        assert_eq!(r.total(), 75.0);
    }

    #[test]
    fn a_lap_records_its_splits() {
        let c = Circuit::new();
        let course = Course::circuit(&c, 0);
        let n = course.steps.len();
        let s0 = &c.stations[0];
        let f0 = dir(s0.yaw);
        let m0 = mid(s0.a, s0.b);
        let mut d = Drive::new_armed(&course, add(m0, f0, -6.0), f0);
        assert!(d.run.last_splits.is_empty(), "no lap yet");
        d.go(add(m0, f0, 3.0), false);
        assert_eq!(d.run.splits, vec![None; n], "a lap just begun");
        circuit_lap(&mut d, &c, false, &[]);
        let f = d.finished();
        assert_eq!(f.len(), 1);
        // The clean lap: one split per step, each later than the one before, the last
        // the lap's total.
        let s = &d.run.last_splits;
        assert_eq!(s.len(), n);
        assert!(s.iter().all(|x| x.is_some()), "{s:?}");
        let s: Vec<f64> = s.iter().map(|x| x.unwrap()).collect();
        assert!(s[0] > 0.0, "{s:?}");
        assert!(s.windows(2).all(|w| w[1] > w[0]), "{s:?}");
        assert!((s[n - 1] - (f[0].0 + f[0].1)).abs() < 1e-9);
        // The next lap's splits start empty.
        assert_eq!(d.run.splits, vec![None; n]);
        // A lap with the first mud gate missed (and a cone down: the splits carry the
        // penalties so far).
        d.cones[0] = (1.0, 1.0);
        circuit_lap(&mut d, &c, true, &[]);
        let f = d.finished();
        assert_eq!(f.len(), 2);
        assert_eq!(f[1].1, MISSED_S + CONE_S);
        let s = &d.run.last_splits;
        assert_eq!(s.len(), n);
        let missed: Vec<usize> = (0..n).filter(|&k| s[k].is_none()).collect();
        assert_eq!(missed.len(), 1, "one step missed: {s:?}");
        // It is the first mud gate: the check right after the mud station's line.
        let k = missed[0];
        assert!(matches!(course.steps[k].check, Check::Gate { .. }));
        assert_eq!(course.steps[k].station, course.steps[k - 1].station);
        assert!(
            course.steps[k - 1].near.is_some(),
            "after the station's own line"
        );
        let got: Vec<f64> = s.iter().flatten().copied().collect();
        assert!(got.windows(2).all(|w| w[1] > w[0]), "{s:?}");
        assert!(
            got[0] >= CONE_S,
            "the cone at the lap's start counts: {s:?}"
        );
        assert!((s[n - 1].unwrap() - (f[1].0 + f[1].1)).abs() < 1e-9);
    }

    /// Wide past stations' lines (3 m beyond their end): one, every adjacent pair, three
    /// in a row, each a missed check and still a time. Round a station (12 m out): no
    /// time.
    #[test]
    fn a_wide_line_past_a_station_is_a_penalty_not_no_time() {
        let c = Circuit::new();
        let course = Course::circuit(&c, 0);
        let keys: Vec<&str> = c.stations.iter().skip(1).map(|s| s.key).collect();
        let lap = |wide: &[(&str, f64)]| {
            let s0 = &c.stations[0];
            let f0 = dir(s0.yaw);
            let m0 = mid(s0.a, s0.b);
            let mut d = Drive::new_armed(&course, add(m0, f0, -6.0), f0);
            d.go(add(m0, f0, 3.0), false);
            circuit_lap(&mut d, &c, false, wide);
            let f = d.finished();
            assert_eq!(f.len(), 1, "{wide:?}: the lap ends");
            (f[0], d.run.furthest)
        };
        let mut cases: Vec<Vec<&str>> = keys.iter().map(|k| vec![*k]).collect();
        cases.extend(keys.windows(2).map(|w| w.to_vec()));
        cases.extend(keys.windows(3).take(3).map(|w| w.to_vec()));
        for case in cases {
            let wide: Vec<(&str, f64)> = case.iter().map(|k| (*k, 3.0)).collect();
            let ((_, pen, skipped), furthest) = lap(&wide);
            assert_eq!(pen, MISSED_S * case.len() as f64, "{case:?}");
            assert_eq!(skipped, 0, "{case:?}: a time");
            assert_eq!(furthest, course.stations.len() - 1, "{case:?}");
        }
        for key in ["splash", "sand-berm", "camber", "moguls"] {
            let ((_, _, skipped), _) = lap(&[(key, 12.0)]);
            assert_eq!(skipped, 1, "{key}: driven round, no time");
        }
    }

    /// The hill start's stop counts only with the nose between the painted line's ends:
    /// not beside the ramp.
    #[test]
    fn the_hill_start_stop_is_on_the_ramp() {
        let y = TestYard::new();
        let course = Course::yard(&y, 0);
        let h = y.challenges.iter().find(|c| c.key == "hill-start").unwrap();
        let Check::StopLine { a, b, .. } = h.checks[0] else {
            panic!()
        };
        let k = course
            .steps
            .iter()
            .position(|s| matches!(s.check, Check::StopLine { .. }))
            .unwrap();
        // Beside the ramp, 0.5 m short of the line's continuation: no stop.
        let zs = b[1] + 2.0;
        let mut d = Drive::new(&course, [a[0] - 10.0, zs], [1.0, 0.0]);
        d.run.phase = Phase::Running;
        d.run.step = k;
        d.go([a[0] - 0.5 - NOSE, zs], false);
        d.wait(1.0);
        assert_eq!(d.run.step, k, "beside the ramp");
        // On the ramp, as far short of the line: the stop.
        let zr = 0.5 * (a[1] + b[1]);
        d.go([a[0] - 10.0, zr], false);
        d.go([a[0] - 0.5 - NOSE, zr], false);
        d.wait(1.0);
        assert_eq!(d.run.step, k + 1, "on the ramp");
        assert_eq!(d.run.over, 0);
    }

    #[test]
    fn crossings_are_timed_inside_the_frame() {
        let c = Circuit::new();
        let course = Course::circuit(&c, 0);
        let s0 = &c.stations[0];
        let f0 = dir(s0.yaw);
        let m0 = mid(s0.a, s0.b);
        // One long frame over the line: the start at the crossing, not at the frame.
        let mut d = Drive::new_armed(&course, add(m0, f0, -1.0), f0);
        d.t += 1.0;
        d.p = add(m0, f0, 3.0);
        d.feed(V);
        assert_eq!(d.run.phase, Phase::Running);
        assert!((d.run.t0 - 0.25).abs() < 1e-9, "t0 {}", d.run.t0);
    }

    /// The reviewer's shortcut: over the line, turned round, up the home straight over
    /// the last station's line and back over the finish.
    #[test]
    fn a_shortcut_lap_is_no_time() {
        let c = Circuit::new();
        let course = Course::circuit(&c, 0);
        let s0 = &c.stations[0];
        let f0 = dir(s0.yaw);
        let m0 = mid(s0.a, s0.b);
        let mut d = Drive::new_armed(&course, add(m0, f0, -6.0), f0);
        d.go(add(m0, f0, 3.0), false);
        assert_eq!(d.run.phase, Phase::Running);
        let last = c.stations.last().unwrap();
        let (fl, ml) = (dir(last.yaw), mid(last.a, last.b));
        d.path(&[
            add(ml, fl, 3.0),
            add(ml, fl, -3.0),
            add(ml, fl, 3.0),
            add(m0, f0, -3.0),
            add(m0, f0, 3.0),
        ]);
        let f = d.finished();
        assert_eq!(f.len(), 1, "the lap ends");
        let (time, pen, skipped) = f[0];
        assert_eq!(
            skipped as usize,
            c.stations.len() - 2,
            "all but the last missed"
        );
        assert_eq!(d.run.furthest, 0, "no station reached in order");
        let mut b = Bests::default();
        // (The penalties as driving time: only the total matters here.)
        let f = Finish {
            driving: time + pen,
            counts: Counts::default(),
            skipped,
            name: None,
            date: None,
        };
        b.note_finish(Place::Circuit, "roadster", &f, d.run.furthest);
        assert_eq!(
            b.get(Place::Circuit, "roadster"),
            Best::default(),
            "never a best"
        );
        assert_eq!(d.run.last_lap.map(|l| l.1), Some(skipped), "shown as such");
    }

    #[test]
    fn a_shortcut_run_in_the_yard_is_no_time() {
        let y = TestYard::new();
        let course = Course::yard(&y, 0);
        let sb = y.start_box;
        let x0 = 0.5 * (sb[0] + sb[1]);
        let mut d = Drive::new(&course, [x0, 69.0], [0.0, 1.0]);
        d.wait(0.5);
        assert!(d.run.arm(Entrant::default()));
        d.wait(CONE_FADE_S + DT); // (the cones come out: armed)
        assert_eq!(d.run.phase, Phase::Armed);
        d.go([x0, 80.0], false);
        assert_eq!(d.run.phase, Phase::Running);
        // Straight to the bays, past every challenge.
        let park = y.challenges.iter().find(|c| c.key == "park").unwrap();
        let Check::Park { c, .. } = park.checks[0] else {
            panic!()
        };
        let zr = 0.5 * (park.entry[0][1] + park.entry[1][1]);
        d.path(&[[0.0, zr], [c[0] + 4.0, zr]]);
        d.go([c[0], zr + 1.0], true);
        d.go([c[0], c[1]], true);
        d.wait(1.5);
        let f = d.finished();
        assert_eq!(f.len(), 1);
        assert!(f[0].2 >= 1, "challenges missed: {}", f[0].2);
        assert_eq!(d.run.furthest, 0);
        let mut b = Bests::default();
        let run = Finish {
            driving: f[0].0 + f[0].1,
            counts: Counts::default(),
            skipped: f[0].2,
            name: None,
            date: None,
        };
        b.note_finish(Place::Yard, "roadster", &run, 0);
        assert_eq!(b.get(Place::Yard, "roadster").total, None);
    }

    #[test]
    fn circuit_how_far_you_got() {
        let c = Circuit::new();
        let course = Course::circuit(&c, 0);
        let s0 = &c.stations[0];
        let f0 = dir(s0.yaw);
        let m0 = mid(s0.a, s0.b);
        let mut d = Drive::new_armed(&course, add(m0, f0, -6.0), f0);
        d.go(add(m0, f0, 3.0), false);
        // Up to the crest's line, not over it.
        for s in c.stations.iter().skip(1).take_while(|s| s.key != "crest") {
            let f = dir(s.yaw);
            let m = mid(s.a, s.b);
            d.path(&[add(m, f, -3.0), add(m, f, 3.0)]);
        }
        let reached = &course.stations[d.run.furthest];
        assert_eq!(
            reached,
            c.stations.iter().find(|s| s.key == "hill").unwrap().label
        );
        assert!(d.finished().is_empty());
        // Kept in the bests, with no time.
        let mut b = Bests::default();
        assert!(b.note_reached(Place::Circuit, "city-car", d.run.furthest));
        assert!(
            !b.note_reached(Place::Circuit, "city-car", 1),
            "not further"
        );
        let row = b.get(Place::Circuit, "city-car");
        assert_eq!((row.total, row.furthest), (None, d.run.furthest));
    }

    #[test]
    fn time_going_back_ends_the_run() {
        let c = Circuit::new();
        let course = Course::circuit(&c, 0);
        let s0 = &c.stations[0];
        let f0 = dir(s0.yaw);
        let m0 = mid(s0.a, s0.b);
        let mut d = Drive::new_armed(&course, add(m0, f0, -6.0), f0);
        d.go(add(m0, f0, 3.0), false);
        assert_eq!(d.run.phase, Phase::Running);
        d.t -= 5.0;
        d.feed(0.0);
        assert_eq!(d.run.phase, Phase::Idle);
        assert_eq!(d.run.clock(), 0.0);
    }

    fn fin(t: f64, name: &str, date: &str) -> Finish {
        Finish {
            driving: t - 3.0,
            counts: Counts {
                cones: 0,
                missed: 0,
                over: 1,
            },
            skipped: 0,
            name: Some(name.into()),
            date: Some(date.into()),
        }
    }

    #[test]
    fn bests_save_and_load_with_names_and_dates() {
        let mut b = Bests::default();
        assert!(b.note_finish(
            Place::Yard,
            "city-car",
            &fin(107.3, "Anna", "2026-12-17"),
            9
        ));
        assert!(!b.note_finish(Place::Yard, "city-car", &fin(110.0, "Ben", "2026-12-18"), 9));
        let r = Bests::from_json(&b.to_json());
        assert_eq!(r, b);
        let row = r.get(Place::Yard, "city-car");
        assert_eq!(row.total, Some(107.3));
        assert_eq!(row.driving, Some(104.3));
        assert_eq!(
            row.counts,
            Some(Counts {
                cones: 0,
                missed: 0,
                over: 1
            })
        );
        assert_eq!(row.name.as_deref(), Some("Anna"));
        assert_eq!(row.date.as_deref(), Some("2026-12-17"));
        // A shortcut is no time.
        let mut s = fin(90.0, "Cy", "2026-12-18");
        s.skipped = 1;
        assert!(!b.note_finish(Place::Yard, "city-car", &s, 9));
        assert_eq!(b.get(Place::Yard, "city-car").total, Some(107.3));
        // Faster: the whole row is the new run's.
        assert!(b.note_finish(Place::Yard, "city-car", &fin(100.0, "Ben", "2026-12-18"), 4));
        let row = b.get(Place::Yard, "city-car");
        assert_eq!(
            (
                row.total,
                row.name.as_deref(),
                row.date.as_deref(),
                row.furthest
            ),
            (Some(100.0), Some("Ben"), Some("2026-12-18"), 9)
        );
        // A real file in a scratch folder.
        let dir = std::env::temp_dir().join(format!("m7-bests-{}", std::process::id()));
        let path = dir.join("best_times.json");
        b.note_reached(Place::Circuit, "hatchback-4x4", 4);
        b.save(&path).unwrap();
        let back = Bests::load(&path);
        assert_eq!(back, b);
        assert_eq!(back.get(Place::Circuit, "hatchback-4x4").furthest, 4);
        assert_eq!(back.get(Place::Circuit, "roadster"), Best::default());
        // An old file on disk loads.
        std::fs::write(
            &path,
            r#"{"yard": {"roadster": {"best_s": 90.5, "furthest": 9}}}"#,
        )
        .unwrap();
        let old = Bests::load(&path);
        assert_eq!(old.get(Place::Yard, "roadster").total, Some(90.5));
        assert_eq!(old.get(Place::Yard, "roadster").name, None);
        // Unreadable or missing: empty, not an error.
        std::fs::write(&path, "{not json").unwrap();
        assert_eq!(Bests::load(&path), Bests::default());
        assert_eq!(Bests::from_json("{not json"), Bests::default());
        assert_eq!(Bests::load(&dir.join("none.json")), Bests::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bests_load_an_old_file() {
        let b = Bests::from_json(
            r#"{"yard": {"city-car": {"best_s": 107.3, "furthest": 9}}, "circuit": {"roadster": {"best_s": null, "furthest": 4}}}"#,
        );
        let row = b.get(Place::Yard, "city-car");
        assert_eq!((row.total, row.furthest), (Some(107.3), 9));
        assert_eq!(
            (row.name.clone(), row.date.clone(), row.driving, row.counts),
            (None, None, None, None)
        );
        assert_eq!(b.get(Place::Circuit, "roadster").furthest, 4);
        assert_eq!(b.get(Place::Circuit, "roadster").total, None);
    }

    #[test]
    fn bests_survive_wrong_types() {
        let b = Bests::from_json(
            r#"{"yard": {"city-car": {"best_s": "fast", "name": 7, "date": [], "furthest": "x"}, "bus": {"best_s": 120.0}}, "version": 2}"#,
        );
        assert_eq!(b.get(Place::Yard, "city-car"), Best::default());
        assert_eq!(b.get(Place::Yard, "bus").total, Some(120.0));
        // Counts with one field of the wrong type: no counts, the rest kept.
        let b = Bests::from_json(
            r#"{"yard": {"bus": {"best_s": 120.0, "driving_s": 100.0, "cones": 1, "missed": "2", "over": 0, "name": "Anna"}}}"#,
        );
        let row = b.get(Place::Yard, "bus");
        assert_eq!(
            (row.total, row.driving, row.counts, row.name.as_deref()),
            (Some(120.0), Some(100.0), None, Some("Anna"))
        );
    }

    #[test]
    fn bests_keep_awkward_names() {
        let mut b = Bests::default();
        b.note_finish(
            Place::Yard,
            "bus",
            &fin(100.0, "Zoë \"Z\" \\", "2026-12-17"),
            0,
        );
        assert_eq!(Bests::from_json(&b.to_json()), b);
        assert_eq!(
            b.get(Place::Yard, "bus").name.as_deref(),
            Some("Zoë \"Z\" \\")
        );
    }

    #[test]
    fn the_record_is_the_best_of_the_cars() {
        let mut b = Bests::default();
        b.note_finish(
            Place::Yard,
            "city-car",
            &fin(107.3, "Anna", "2026-12-17"),
            9,
        );
        b.note_finish(
            Place::Yard,
            "hatchback-4x4",
            &fin(99.0, "Anna", "2026-12-12"),
            9,
        );
        b.note_reached(Place::Yard, "bus", 3);
        let (car, row) = b.record(Place::Yard).unwrap();
        assert_eq!((car.as_str(), row.total), ("hatchback-4x4", Some(99.0)));
        assert!(b.record(Place::Circuit).is_none());
        // Equal totals: the earlier date, then the car key.
        b.note_finish(Place::Yard, "bus", &fin(99.0, "Ben", "2026-12-10"), 9);
        assert_eq!(b.record(Place::Yard).unwrap().0, "bus");
        b.note_finish(Place::Yard, "saloon", &fin(99.0, "Cy", "2026-12-10"), 9);
        assert_eq!(b.record(Place::Yard).unwrap().0, "bus");
    }

    #[test]
    fn names_from_a_hand_edited_file_are_cleaned() {
        // As the prompt cleans a typed name: one line, single spaces, `NAME_MAX` at most.
        let b = Bests::from_json(
            r#"{"yard": {"bus": {"best_s": 120.0, "name": "  An\nna   Maria Theresa Walburga Amalia Christina "}, "saloon": {"best_s": 121.0, "name": " \t "}}}"#,
        );
        let name = b.get(Place::Yard, "bus").name.unwrap();
        assert_eq!(
            Some(name.clone()),
            crate::name_prompt::clean_name("Anna   Maria Theresa Walburga Amalia Christina")
        );
        assert!(name.chars().count() <= crate::name_prompt::NAME_MAX);
        assert!(name.starts_with("Anna Maria"));
        // Nothing left: no name.
        assert_eq!(b.get(Place::Yard, "saloon").name, None);
    }

    #[test]
    fn a_tie_in_tenths_keeps_the_holder() {
        // 107.26 s reads 1:47.3, as 107.34 s does: the verdict calls it a tie ("+0.0 s
        // off"), so the row keeps its holder, name and date.
        let mut b = Bests::default();
        b.note_finish(
            Place::Yard,
            "city-car",
            &fin(107.34, "Anna", "2026-12-17"),
            9,
        );
        assert!(!b.note_finish(
            Place::Yard,
            "city-car",
            &fin(107.26, "Ben", "2026-12-18"),
            9
        ));
        let row = b.get(Place::Yard, "city-car");
        assert_eq!(
            (row.total, row.name.as_deref(), row.date.as_deref()),
            (Some(107.34), Some("Anna"), Some("2026-12-17"))
        );
        // The record: another car at the same tenth, later, is no new record holder.
        b.note_finish(Place::Yard, "bus", &fin(107.26, "Cy", "2026-12-18"), 9);
        let (car, rec) = b.record(Place::Yard).unwrap();
        assert_eq!(
            (car.as_str(), rec.name.as_deref()),
            ("city-car", Some("Anna"))
        );
        // A full tenth faster replaces both.
        assert!(b.note_finish(Place::Yard, "city-car", &fin(107.2, "Ben", "2026-12-18"), 9));
        assert_eq!(b.get(Place::Yard, "city-car").name.as_deref(), Some("Ben"));
        b.note_finish(Place::Yard, "bus", &fin(107.1, "Cy", "2026-12-18"), 9);
        assert_eq!(b.record(Place::Yard).unwrap().0, "bus");
    }

    #[test]
    fn clock_text_format() {
        // The whole total is rounded to tenths first, then split: no "1:60.0".
        assert_eq!(clock_text(119.96), "2:00.0");
        assert_eq!(clock_text(59.95), "1:00.0");
        assert_eq!(clock_text(59.94), "0:59.9");
        assert_eq!(clock_text(3599.99), "60:00.0");
        assert_eq!(clock_text(-3.0), "0:00.0");
        assert_eq!(tenths(107.26), 1073);
        assert_eq!(clock_text(0.0), "0:00.0");
        assert_eq!(clock_text(65.43), "1:05.4");
    }

    #[test]
    fn segments_cross() {
        assert!(crosses([0.0, -1.0], [0.0, 1.0], [-1.0, 0.0], [1.0, 0.0]));
        assert!(!crosses([2.0, -1.0], [2.0, 1.0], [-1.0, 0.0], [1.0, 0.0]));
    }
}
