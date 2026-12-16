//! Timed runs on the circuit and in the yard (plain data, no Bevy): a run's clock, its
//! penalties, the next station or challenge, the circuit's laps, and the best times per
//! place and car.
//!
//! The run only watches the car: it is fed the car's position, nose, heading and speed
//! after the physics has stepped (`Obs`, at sim time) and never feeds anything back, so
//! the physics, the self-test, replays and rewind are untouched. Its clock is sim time.
//! A rewind (sim time going back) ends the run; a replay does not feed it.
//!
//! Penalties (DESIGN CHOICES, not sourced figures: the sizes a driving-school or
//! club event might use, chosen here): `CONE_S` per cone knocked over, `MISSED_S` per
//! gate or check missed, `OVER_S` for running the nose over the stop box's far line or
//! the hill start's stop line before stopping (the hill start then goes on; a car that
//! stops past the stop box can back into it, or drive on and miss it too).
//!
//! - The circuit: the clock starts as the car crosses the start/finish line; each
//!   station's line and the mud chicane's gates are checks in order; crossing the line
//!   again ends the lap and starts the next (flying laps). A check passed by (the car
//!   crossing a later one first) is missed. A car that cannot finish keeps the furthest
//!   station it reached: its result, not a fail.
//! - The yard: the clock starts as the car leaves the start box; each challenge's
//!   checks in order (a later challenge's entry line crossed first: the ones between
//!   are missed); it stops when the car stands still, backed into the parking gap.

use crate::circuit::Circuit;
use crate::test_yard::{Check, TestYard};
use std::f64::consts::TAU;

/// Penalty per cone knocked over [s] (design choice).
pub const CONE_S: f64 = 2.0;
/// Penalty per gate or challenge missed [s] (design choice).
pub const MISSED_S: f64 = 10.0;
/// Penalty for running over the stop box's line [s] (design choice).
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Circuit,
    Yard,
}

impl Place {
    pub fn key(self) -> &'static str {
        match self {
            Place::Circuit => "circuit",
            Place::Yard => "yard",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Place::Circuit => "SCRUB LOOP",
            Place::Yard => "TEST YARD",
        }
    }
}

/// What the run sees of the car after a physics step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obs {
    /// Sim time [s].
    pub t: f64,
    /// Centre of mass and the nose (front of the body), on the ground plane (x, z).
    pub cg: [f64; 2],
    pub nose: [f64; 2],
    /// Heading (unit, x z).
    pub fwd: [f64; 2],
    /// Speed over the ground [m/s].
    pub speed: f64,
}

/// One check of a course: what it asks, the line that moves the run on to it (passing
/// any before), the label shown, and its station (index into `Course::stations`).
#[derive(Clone, Debug)]
pub struct Step {
    pub check: Check,
    pub entry: Option<[[f64; 2]; 2]>,
    pub station: usize,
}

/// How the clock starts.
#[derive(Clone, Debug)]
pub enum Start {
    /// Crossing the line a → b.
    Line([[f64; 2]; 2]),
    /// Leaving the box (x0, x1, z0, z1) after standing in it.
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
    pub stations: Vec<&'static str>,
    /// Laps (the circuit): the last step is the finish line, the next lap starts there.
    pub laps: bool,
    /// The course's cones: their spots, and where they are in the lot's cone list.
    pub cones: Vec<[f64; 2]>,
    pub cone_offset: usize,
    /// Where the restart key puts the car (x, z, yaw).
    pub home: ([f64; 2], f64),
    /// The lap's length (the circuit) [m].
    pub length: f64,
}

impl Course {
    pub fn circuit(c: &Circuit, cone_offset: usize) -> Course {
        let mut steps = Vec::new();
        let mut stations = vec!["START"];
        let mut gate = 0;
        for s in c.stations.iter().skip(1) {
            stations.push(s.label);
            let station = stations.len() - 1;
            steps.push(Step {
                check: Check::Gate { a: s.a, b: s.b },
                entry: None,
                station,
            });
            // The mud chicane's gates after its line.
            if s.key == "mud" {
                for g in &c.gates {
                    gate += 1;
                    steps.push(Step {
                        check: Check::Gate { a: g.a, b: g.b },
                        entry: None,
                        station,
                    });
                }
            }
        }
        debug_assert_eq!(gate, c.gates.len());
        stations.push("FINISH");
        let s0 = &c.stations[0];
        steps.push(Step {
            check: Check::Gate { a: s0.a, b: s0.b },
            entry: None,
            station: stations.len() - 1,
        });
        Course {
            place: Place::Circuit,
            bounds: c.area.bounds,
            start: Start::Line([s0.a, s0.b]),
            steps,
            stations,
            laps: true,
            cones: c.cones.clone(),
            cone_offset,
            home: (s0.start, s0.yaw),
            length: c.length,
        }
    }

    pub fn yard(y: &TestYard, cone_offset: usize) -> Course {
        let mut steps = Vec::new();
        let mut stations = Vec::new();
        for ch in &y.challenges {
            stations.push(ch.label);
            let station = stations.len() - 1;
            for (j, c) in ch.checks.iter().enumerate() {
                steps.push(Step {
                    check: c.clone(),
                    entry: (j == 0).then_some(ch.entry),
                    station,
                });
            }
        }
        let home = (y.challenges[0].start, y.challenges[0].yaw);
        Course {
            place: Place::Yard,
            bounds: y.area.bounds,
            start: Start::Box(y.start_box),
            steps,
            stations,
            laps: false,
            cones: y.cones.clone(),
            cone_offset,
            home,
            length: 0.0,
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
    let c = Circuit::new();
    let y = TestYard::new();
    let n = c.cones.len();
    vec![
        Course::circuit(&c, lot_cones),
        Course::yard(&y, lot_cones + n),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// In the place, not started (the yard: not yet in the start box).
    Idle,
    /// The yard: standing in the start box.
    Ready,
    Running,
    /// Finished (the yard).
    Done,
}

/// What a step of the run produced.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A lap of the circuit or the yard's run, finished: time and penalties [s].
    Finished { time: f64, penalties: f64 },
    /// A new furthest station.
    Reached(usize),
}

/// A run in a place.
#[derive(Clone, Debug)]
pub struct Run {
    pub place: Place,
    pub phase: Phase,
    pub t0: f64,
    pub now: f64,
    /// The next step.
    pub step: usize,
    pub cones_hit: u32,
    pub missed: u32,
    pub over: u32,
    /// The furthest station reached in this run.
    pub furthest: usize,
    pub lap: u32,
    pub last_lap: Option<f64>,
    pub result: Option<(f64, f64)>,
    cones_down: Vec<bool>,
    last: Option<Obs>,
    /// Per-check state: angle about one or two centres, a stop's time, over the line.
    acc: [f64; 2],
    still_since: Option<f64>,
    crossed: bool,
}

/// Whether segment p → q crosses segment a → b.
pub fn crosses(p: [f64; 2], q: [f64; 2], a: [f64; 2], b: [f64; 2]) -> bool {
    let side = |o: [f64; 2], u: [f64; 2], v: [f64; 2]| {
        (u[0] - o[0]) * (v[1] - o[1]) - (u[1] - o[1]) * (v[0] - o[0])
    };
    let (d1, d2) = (side(a, b, p), side(a, b, q));
    let (d3, d4) = (side(p, q, a), side(p, q, b));
    d1 * d2 < 0.0 && d3 * d4 < 0.0 || (d2 == 0.0 && d1 != 0.0 && d3 * d4 <= 0.0)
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
        let s = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        if s != 0.0 {
            if sign != 0.0 && s.signum() != sign {
                return false;
            }
            sign = s.signum();
        }
    }
    true
}

impl Run {
    pub fn new(place: Place, cones: usize) -> Run {
        Run {
            place,
            phase: Phase::Idle,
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
            cones_down: vec![false; cones],
            last: None,
            acc: [0.0; 2],
            still_since: None,
            crossed: false,
        }
    }

    /// Penalties so far [s].
    pub fn penalties(&self) -> f64 {
        CONE_S * self.cones_hit as f64 + MISSED_S * self.missed as f64 + OVER_S * self.over as f64
    }

    /// The running clock [s] (0 before the start).
    pub fn clock(&self) -> f64 {
        match self.phase {
            Phase::Running => self.now - self.t0,
            Phase::Done => self.result.map_or(0.0, |r| r.0),
            _ => 0.0,
        }
    }

    fn begin(&mut self, t: f64) {
        self.phase = Phase::Running;
        self.t0 = t;
        self.step = 0;
        self.cones_hit = 0;
        self.missed = 0;
        self.over = 0;
        self.result = None;
        self.reset_check();
    }

    fn reset_check(&mut self) {
        self.acc = [0.0; 2];
        self.still_since = None;
        self.crossed = false;
    }

    fn advance(&mut self, course: &Course, ev: &mut Vec<Event>) {
        self.step += 1;
        self.reset_check();
        let st = course
            .steps
            .get(self.step.saturating_sub(1))
            .map_or(0, |s| s.station);
        if st > self.furthest {
            self.furthest = st;
            ev.push(Event::Reached(st));
        }
    }

    /// The next station's name.
    pub fn next_label(&self, course: &Course) -> &'static str {
        match self.phase {
            Phase::Running => course
                .steps
                .get(self.step)
                .map_or("FINISH", |s| course.stations[s.station]),
            _ => course.stations[0],
        }
    }

    /// One observation after a physics step. `cones`: (moved from its spot [m], its
    /// axis's up component) of each of the course's cones.
    pub fn update(&mut self, course: &Course, o: Obs, cones: &[(f64, f64)]) -> Vec<Event> {
        let mut ev = Vec::new();
        // A rewind: sim time went back. The run ends.
        if self.last.is_some_and(|l| o.t < l.t) {
            *self = Run::new(self.place, self.cones_down.len());
        }
        let Some(last) = self.last.replace(o) else {
            return ev;
        };
        self.now = o.t;
        // Cones knocked over while running (each once).
        for (k, &(moved, up)) in cones.iter().enumerate() {
            if !self.cones_down[k] && (moved > CONE_MOVED || up < CONE_TIP_UP_Y) {
                self.cones_down[k] = true;
                if self.phase == Phase::Running {
                    self.cones_hit += 1;
                }
            }
        }
        match (&course.start, self.phase) {
            (Start::Box(b), Phase::Idle | Phase::Done) => {
                let inside =
                    o.cg[0] >= b[0] && o.cg[0] <= b[1] && o.cg[1] >= b[2] && o.cg[1] <= b[3];
                if inside {
                    self.phase = Phase::Ready;
                }
                return ev;
            }
            (Start::Box(b), Phase::Ready) => {
                let inside =
                    o.cg[0] >= b[0] && o.cg[0] <= b[1] && o.cg[1] >= b[2] && o.cg[1] <= b[3];
                if !inside {
                    self.begin(o.t);
                }
                return ev;
            }
            (Start::Line(l), Phase::Idle | Phase::Ready) => {
                if crosses(last.cg, o.cg, l[0], l[1]) {
                    self.begin(o.t);
                }
                return ev;
            }
            _ => {}
        }
        if self.phase != Phase::Running {
            return ev;
        }
        // A later check's line (or entry) crossed first: the ones before it are missed.
        for j in self.step + 1..course.steps.len() {
            let line = match (&course.steps[j].entry, &course.steps[j].check) {
                (Some(e), _) => Some(*e),
                (None, Check::Gate { a, b }) if !course.laps || j + 1 < course.steps.len() => {
                    Some([*a, *b])
                }
                _ => None,
            };
            if let Some(l) = line {
                if crosses(last.cg, o.cg, l[0], l[1]) {
                    self.missed += (j - self.step) as u32;
                    // Through a gate: that one is passed too.
                    let through = course.steps[j].entry.is_none();
                    self.step = j - 1;
                    self.advance(course, &mut ev);
                    if through {
                        self.advance(course, &mut ev);
                    }
                    break;
                }
            }
        }
        let Some(step) = course.steps.get(self.step) else {
            return ev;
        };
        let done = match &step.check {
            Check::Gate { a, b } => crosses(last.cg, o.cg, *a, *b),
            Check::Round { c, r } => {
                let d = (o.cg[0] - c[0]).hypot(o.cg[1] - c[1]);
                if d <= *r {
                    self.acc[0] += wrap(angle_about(*c, o.cg) - angle_about(*c, last.cg));
                }
                self.acc[0].abs() >= TAU
            }
            Check::Eight { c, r } => {
                // Round the nearer cone, within r of it.
                let d = |k: usize| (o.cg[0] - c[k][0]).hypot(o.cg[1] - c[k][1]);
                let k = if d(0) <= d(1) { 0 } else { 1 };
                if d(k) <= *r {
                    self.acc[k] += wrap(angle_about(c[k], o.cg) - angle_about(c[k], last.cg));
                }
                self.acc[0].abs() >= EIGHT_TURN * TAU
                    && self.acc[1].abs() >= EIGHT_TURN * TAU
                    && self.acc[0].signum() != self.acc[1].signum()
            }
            Check::StopBox { far, near } => {
                if !self.crossed && crosses(last.nose, o.nose, far[0], far[1]) {
                    self.crossed = true;
                    self.over += 1;
                }
                let q = [far[0], far[1], near[1], near[0]];
                o.speed < STOPPED && inside_quad(q, o.nose)
            }
            Check::StopLine { a, b, depth } => {
                if crosses(last.nose, o.nose, *a, *b) {
                    // Over the line before stopping: the over-the-line penalty, on to
                    // the next check.
                    self.over += 1;
                    self.advance(course, &mut ev);
                    return ev;
                }
                let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
                let len = dx.hypot(dz);
                let dist = ((o.nose[0] - a[0]) * dz - (o.nose[1] - a[1]) * dx).abs() / len;
                o.speed < STOPPED && dist <= *depth
            }
            Check::Park { c, half, out } => {
                let inside = (o.cg[0] - c[0]).abs() <= half[0] && (o.cg[1] - c[1]).abs() <= half[1];
                let aligned = o.fwd[0] * out[0] + o.fwd[1] * out[1] >= PARK_ANGLE.cos();
                if inside && aligned && o.speed < PARK_STILL {
                    let since = *self.still_since.get_or_insert(o.t);
                    o.t - since >= PARK_HOLD
                } else {
                    self.still_since = None;
                    false
                }
            }
        };
        if done {
            self.advance(course, &mut ev);
            if self.step >= course.steps.len() {
                let time = o.t - self.t0;
                let pen = self.penalties();
                ev.push(Event::Finished {
                    time,
                    penalties: pen,
                });
                if course.laps {
                    self.lap += 1;
                    self.last_lap = Some(time + pen);
                    // The next lap from the line.
                    self.begin(o.t);
                } else {
                    self.phase = Phase::Done;
                    self.result = Some((time, pen));
                }
            }
        }
        ev
    }
}

/// Best results per place and car: the best time (with its penalties) and the furthest
/// station reached. Saved in `best_times.json` next to the setups (`paths`), by the
/// same store the settings use (`store`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bests {
    /// (place key, car key) → (best total [s], furthest station).
    pub rows: std::collections::BTreeMap<(String, String), (Option<f64>, usize)>,
}

impl Bests {
    pub fn file() -> std::path::PathBuf {
        crate::paths::dirs().data.join("best_times.json")
    }

    pub fn get(&self, place: Place, car: &str) -> (Option<f64>, usize) {
        self.rows
            .get(&(place.key().to_string(), car.to_string()))
            .copied()
            .unwrap_or((None, 0))
    }

    /// Records a result; whether it changed anything.
    pub fn note(&mut self, place: Place, car: &str, total: Option<f64>, reached: usize) -> bool {
        let e = self
            .rows
            .entry((place.key().to_string(), car.to_string()))
            .or_insert((None, 0));
        let old = *e;
        if let Some(t) = total {
            if e.0.is_none_or(|b| t < b) {
                e.0 = Some(t);
            }
        }
        e.1 = e.1.max(reached);
        *e != old
    }

    pub fn to_json(&self) -> String {
        let mut m = serde_json::Map::new();
        for ((p, c), (t, f)) in &self.rows {
            let place = m
                .entry(p.clone())
                .or_insert_with(|| serde_json::Value::Object(Default::default()));
            place[c.as_str()] = serde_json::json!({ "best_s": t, "furthest": f });
        }
        serde_json::to_string_pretty(&serde_json::Value::Object(m)).unwrap() + "\n"
    }

    pub fn from_json(text: &str) -> Bests {
        let mut b = Bests::default();
        let Ok(serde_json::Value::Object(m)) = serde_json::from_str(text) else {
            return b;
        };
        for (p, cars) in m {
            let Some(cars) = cars.as_object() else {
                continue;
            };
            for (c, v) in cars {
                let t = v["best_s"].as_f64();
                let f = v["furthest"].as_u64().unwrap_or(0) as usize;
                b.rows.insert((p.clone(), c.clone()), (t, f));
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

/// m:ss.s
pub fn clock_text(t: f64) -> String {
    let t = t.max(0.0);
    let m = (t / 60.0).floor();
    format!("{}:{:04.1}", m as u32, t - 60.0 * m)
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
                run: Run::new(course.place, n),
                t: 0.0,
                p,
                fwd,
                cones: vec![(0.0, 1.0); n],
                events: Vec::new(),
            };
            d.feed(0.0);
            d
        }

        fn feed(&mut self, speed: f64) {
            let o = Obs {
                t: self.t,
                cg: self.p,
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

        fn finished(&self) -> Vec<(f64, f64)> {
            self.events
                .iter()
                .filter_map(|e| match e {
                    Event::Finished { time, penalties } => Some((*time, *penalties)),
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
        over_hill_line: bool,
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
        d.path(&[[pc[0] - 6.0, g[1]], [g[0] - 6.0, g[1]]]);
        assert_eq!(d.run.next_label(course), "OFFSET GATES");
        // Offset gates.
        for c in &ch("gates").checks {
            let Check::Gate { a, b } = c else { panic!() };
            let m = mid(*a, *b);
            d.path(&[[m[0] + 3.0, m[1]], [m[0] - 3.0, m[1]]]);
        }
        assert_eq!(d.run.missed, f.skip_gate as u32, "gates");
        // Stop box: nose inside, or over the far line first.
        let Check::StopBox { far, near } = ch("stop-box").checks[0] else {
            panic!()
        };
        let zl = mid(far[0], far[1])[1];
        let inside = 0.5 * (far[0][0] + near[0][0]);
        if f.over_box {
            d.go([far[0][0] - NOSE - 1.0, zl], false);
            d.go([inside + NOSE, zl], true);
            // (Backing up, the nose points east: turn it back west, still.)
            d.fwd = [-1.0, 0.0];
            d.wait(0.5);
        } else {
            d.go([inside + NOSE, zl], false);
            d.wait(0.5);
        }
        assert_eq!(d.run.over, f.over_box as u32);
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
        if !f.over_hill_line {
            d.go([a[0] - 0.5 - NOSE, zr], false);
            d.wait(1.0);
        }
        d.go([top[0] + 4.0, zr], false);
        assert_eq!(d.run.over, f.over_box as u32 + f.over_hill_line as u32);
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
        let (time, pen) = f[0];
        assert_eq!(pen, 0.0);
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
                OVER_S,
            ),
            (
                Faults {
                    cone: true,
                    skip_gate: true,
                    over_box: true,
                    over_hill_line: true,
                },
                CONE_S + MISSED_S + 2.0 * OVER_S,
            ),
        ] {
            let (d, _) = yard_run(faults);
            let f = d.finished();
            assert_eq!(f.len(), 1);
            assert_eq!(f[0].1, want_pen);
        }
    }

    #[test]
    fn yard_starts_only_from_the_box() {
        let y = TestYard::new();
        let course = Course::yard(&y, 0);
        // Driving past the box without stopping in it: no run.
        let mut d = Drive::new(&course, [70.0, 75.0], [1.0, 0.0]);
        d.path(&[[85.0, 75.0], [95.0, 75.0], [95.0, 90.0]]);
        assert_eq!(d.run.phase, Phase::Idle);
    }

    fn circuit_lap(d: &mut Drive, c: &Circuit, skip_mud_gate: bool) {
        for s in c.stations.iter().skip(1).chain([&c.stations[0]]) {
            let f = dir(s.yaw);
            let m = mid(s.a, s.b);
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
        let mut d = Drive::new(&course, add(m0, f0, -6.0), f0);
        assert_eq!(d.run.phase, Phase::Idle);
        d.go(add(m0, f0, 3.0), false);
        assert_eq!(d.run.phase, Phase::Running);
        let t0 = d.run.t0;
        circuit_lap(&mut d, &c, false);
        let f = d.finished();
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].1, 0.0, "clean lap");
        assert_eq!(d.run.lap, 1);
        assert_eq!(d.run.furthest, course.stations.len() - 1);
        // The lap's time: from crossing the line to crossing it again (within a step).
        let want = d.run.t0 - t0;
        assert!((f[0].0 - want).abs() < 1e-9);
        // A flying lap, a mud gate missed and a cone down.
        d.cones[0] = (1.0, 1.0);
        circuit_lap(&mut d, &c, true);
        let f = d.finished();
        assert_eq!(f.len(), 2);
        assert_eq!(f[1].1, MISSED_S + CONE_S);
        assert_eq!(d.run.lap, 2);
    }

    #[test]
    fn circuit_how_far_you_got() {
        let c = Circuit::new();
        let course = Course::circuit(&c, 0);
        let s0 = &c.stations[0];
        let f0 = dir(s0.yaw);
        let m0 = mid(s0.a, s0.b);
        let mut d = Drive::new(&course, add(m0, f0, -6.0), f0);
        d.go(add(m0, f0, 3.0), false);
        // Up to the crest's line, not over it.
        for s in c.stations.iter().skip(1).take_while(|s| s.key != "crest") {
            let f = dir(s.yaw);
            let m = mid(s.a, s.b);
            d.path(&[add(m, f, -3.0), add(m, f, 3.0)]);
        }
        let reached = course.stations[d.run.furthest];
        assert_eq!(
            reached,
            c.stations.iter().find(|s| s.key == "hill").unwrap().label
        );
        assert!(d.finished().is_empty());
        // Kept in the bests, with no time.
        let mut b = Bests::default();
        assert!(b.note(Place::Circuit, "city-car", None, d.run.furthest));
        assert_eq!(b.get(Place::Circuit, "city-car"), (None, d.run.furthest));
    }

    #[test]
    fn a_rewind_ends_the_run() {
        let c = Circuit::new();
        let course = Course::circuit(&c, 0);
        let s0 = &c.stations[0];
        let f0 = dir(s0.yaw);
        let m0 = mid(s0.a, s0.b);
        let mut d = Drive::new(&course, add(m0, f0, -6.0), f0);
        d.go(add(m0, f0, 3.0), false);
        assert_eq!(d.run.phase, Phase::Running);
        d.t -= 5.0;
        d.feed(0.0);
        assert_eq!(d.run.phase, Phase::Idle);
        assert_eq!(d.run.clock(), 0.0);
    }

    #[test]
    fn bests_save_and_load() {
        let dir = std::env::temp_dir().join(format!("m7-bests-{}", std::process::id()));
        let path = dir.join("best_times.json");
        let mut b = Bests::default();
        assert!(b.note(Place::Yard, "roadster", Some(95.25), 9));
        assert!(
            !b.note(Place::Yard, "roadster", Some(99.0), 9),
            "slower: kept"
        );
        assert!(b.note(Place::Yard, "roadster", Some(90.5), 9));
        assert!(b.note(Place::Circuit, "hatchback-4x4", None, 4));
        assert!(b.note(Place::Circuit, "hatchback-4x4", Some(180.0), 11));
        b.save(&path).unwrap();
        let back = Bests::load(&path);
        assert_eq!(back, b);
        assert_eq!(back.get(Place::Yard, "roadster"), (Some(90.5), 9));
        assert_eq!(back.get(Place::Circuit, "hatchback-4x4"), (Some(180.0), 11));
        assert_eq!(back.get(Place::Circuit, "roadster"), (None, 0));
        // Unreadable: empty, not an error.
        assert_eq!(Bests::from_json("{not json"), Bests::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clock_text_format() {
        assert_eq!(clock_text(0.0), "0:00.0");
        assert_eq!(clock_text(65.43), "1:05.4");
    }

    #[test]
    fn segments_cross() {
        assert!(crosses([0.0, -1.0], [0.0, 1.0], [-1.0, 0.0], [1.0, 0.0]));
        assert!(!crosses([2.0, -1.0], [2.0, 1.0], [-1.0, 0.0], [1.0, 0.0]));
    }
}
