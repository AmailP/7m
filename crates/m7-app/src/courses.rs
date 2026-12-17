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
//! - The Scrub Loop: the clock starts as the car crosses the start/finish line; each
//!   station's line and the mud chicane's gates are checks in order; crossing the line
//!   again ends the lap and starts the next (flying laps). A check passed by (the car
//!   crossing a later one first) is missed. A car that cannot finish keeps the furthest
//!   station it reached: its result, not a fail.
//! - The Test Yard: the clock starts as the car leaves the start box after standing
//!   still in it; each challenge's checks in order (a later challenge's entry line
//!   crossed first: the ones between are missed); it stops when the car stands still,
//!   backed into the parking gap.
//! - The coast road: one way (`Course::one_way`): the clock starts as the car crosses the
//!   start line going west, each split is a line across the road crossed the same way,
//!   the finish line ends the run. A line crossed the other way, or jumped over between
//!   two observations (`JUMP`), counts for nothing. A split missed (the car never crossed
//!   its line) makes the run no time, as a station missed whole does.

use crate::circuit::Circuit;
use crate::test_yard::{Check, TestYard};
use crate::training::{Area, Look};
use std::f64::consts::TAU;

/// Penalty per cone knocked over [s] (design choice).
pub const CONE_S: f64 = 2.0;
/// Penalty per gate or challenge missed [s] (design choice).
pub const MISSED_S: f64 = 10.0;
/// Penalty for running the nose over the stop box's far line, or stopping a little over
/// the hill start's stop line [s] (design choice).
pub const OVER_S: f64 = 3.0;
/// Penalty per reset (the R key) while the clock runs [s] (the owner's choice).
pub const RESET_S: f64 = 5.0;
/// The R key's safe spot (choices, see `Course::safe_spot`): at least this far from a
/// cone, a post or a parked car's body [m]; firm: no soil, or a layer at most this deep
/// [m] (6 cm: the loop's 5 cm clay lane and 3 cm hairpin loam are firm, its hill's 10 cm
/// loam, the mud and the sand are not; the margin keeps every layer clear of the
/// boundary); not in a dip deeper than this [m]; level: the ground under the car (`LEVEL_HALF`
/// along and across its heading) within `LEVEL` of the spot's height [m]; and no step
/// or wall: along the way `STEP_RUN` either side, at most `STEP_MAX` of height between
/// points 5 cm apart (steeper than 1 : 1, a log's face or a berm's wall) [m].
pub const RESET_CLEAR: f64 = 3.0;
pub const FIRM_DEPTH: f64 = 0.06;
pub const DIP: f64 = 0.05;
pub const LEVEL: f64 = 0.15;
pub const LEVEL_HALF: [f64; 2] = [2.6, 1.2];
pub const STEP_RUN: f64 = 5.0;
pub const STEP_MAX: f64 = 0.05;
/// A parked car's body as an obstacle: a circle of this radius round its centre [m] (a
/// choice: past the corners of a small car's 4.4 m by 1.7 m).
pub const PARKED_R: f64 = 2.3;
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
/// `alt` (a Scrub Loop station's line, a mud gate, a station's end): its line across
/// the B line beside it; crossing it counts as crossing the check's own (and as coming
/// to the station), and `alt_near`, that line longer (`Station::alt_reach`), as coming
/// to it with the line missed. A station's later checks count on its B line only once
/// the car came to the station by its B line. `exit`: the station's end line (the car
/// left the station through it; missed, the lap has no time).
#[derive(Clone, Debug)]
pub struct Step {
    pub check: Check,
    pub entry: Option<[[f64; 2]; 2]>,
    pub near: Option<[[f64; 2]; 2]>,
    pub alt: Option<[[f64; 2]; 2]>,
    pub alt_near: Option<[[f64; 2]; 2]>,
    pub station: usize,
    pub exit: bool,
}

/// A Scrub Loop station's lines that are not checks in order (`circuit::Station`):
/// `fence` along a B lane's edge (the A line does not count across it), `lane` across
/// a B lane before its joker (the B line counts only over it). Either crossed at any
/// time in the lap.
#[derive(Clone, Debug, Default)]
pub struct Rule {
    pub fence: Option<[[f64; 2]; 2]>,
    pub lane: Option<[[f64; 2]; 2]>,
    /// A station's end shared by its A and B line (`circuit::Exit::shared`): the line,
    /// and its wide line (the line missed). It counts once the car crossed the station's
    /// line or its lane line.
    pub end: Option<([[f64; 2]; 2], [[f64; 2]; 2])>,
}

/// A spot the R key may put the car on: a point of a way round (`circuit::Route`, the
/// yard's path), the heading along it (yaw), and the first step whose line is still
/// ahead of it along that way (`tag_route`).
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub p: [f64; 2],
    pub yaw: f64,
    pub tag: usize,
}

/// How much longer than a Scrub Loop station's line (at either end) its `near` line is
/// [m]. DESIGN CHOICE: the station's line already reaches 1 m past the track's edge; 3.5 m
/// more takes in a wide line with the car's centre up to 4.5 m off the track (wheels on
/// the verge, a berm's outside, a hairpin's exit run wide), and no further: a car that
/// passes further out has driven round the station, not run wide past it.
pub const NEAR: f64 = 3.5;

/// The line a → b made `d[0]` longer past a and `d[1]` past b (shorter where negative).
fn widen(a: [f64; 2], b: [f64; 2], d: [f64; 2]) -> [[f64; 2]; 2] {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let l = dx.hypot(dz).max(1e-9);
    let (ux, uz) = (dx / l, dz / l);
    [
        [a[0] - ux * d[0], a[1] - uz * d[0]],
        [b[0] + ux * d[1], b[1] + uz * d[1]],
    ]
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
    pub stations: Vec<String>,
    /// Laps (the circuit): the last step is the finish line, the next lap starts there.
    pub laps: bool,
    /// Lines count only when crossed one way (the coast road): from the side where
    /// `side(a, b, p) > 0` to the other, and not across a jump (`JUMP`).
    pub one_way: bool,
    /// The course's cones: their spots, and where they are in the lot's cone list.
    pub cones: Vec<[f64; 2]>,
    pub cone_offset: usize,
    /// Where the restart key puts the car (x, z, yaw).
    pub home: ([f64; 2], f64),
    /// The lap's length (the circuit) [m].
    pub length: f64,
    /// Where the R key may put the car, and what it keeps clear of besides the cones
    /// (posts, parked cars: centre and radius).
    pub spots: Vec<Spot>,
    pub obstacles: Vec<([f64; 2], f64)>,
    /// Per station: its fence and lane lines (`Rule`).
    pub rules: Vec<Rule>,
}

impl Course {
    /// Whether step `j` is its station's first check (the one its line, or its B line's
    /// joker line, is).
    fn opens(&self, j: usize) -> bool {
        j == 0 || self.steps[j - 1].station != self.steps[j].station
    }

    pub fn circuit(c: &Circuit, cone_offset: usize) -> Course {
        let mut steps = Vec::new();
        let mut stations = vec!["START".to_string()];
        let mut rules = vec![Rule::default()];
        let mut gate = 0;
        for s in c.stations.iter().skip(1) {
            stations.push(s.label.to_string());
            let station = stations.len() - 1;
            // Its line, cut back to the track's edge beside a B lane (`Station::reach`).
            let [a, b] = widen(s.a, s.b, s.reach.map(|r| r.min(0.0)));
            steps.push(Step {
                check: Check::Gate { a, b },
                entry: None,
                near: Some(widen(s.a, s.b, s.reach)),
                alt: s.alt,
                alt_near: s.alt.map(|l| widen(l[0], l[1], s.alt_reach)),
                station,
                exit: false,
            });
            // The mud chicane's gates after its line.
            if s.key == "mud" {
                for g in &c.gates {
                    gate += 1;
                    steps.push(Step {
                        check: Check::Gate { a: g.a, b: g.b },
                        entry: None,
                        near: None,
                        alt: g.alt,
                        alt_near: g.alt,
                        station,
                        exit: false,
                    });
                }
            }
            // Its end (a shared one is a `Rule`).
            if let Some(x) = s.exit.as_ref().filter(|x| !x.shared) {
                steps.push(Step {
                    check: Check::Gate { a: x.a, b: x.b },
                    entry: None,
                    // (Wide of it: out of the station, the line missed.)
                    near: Some(widen(x.a, x.b, x.reach)),
                    alt: x.alt,
                    alt_near: x.alt.map(|l| widen(l[0], l[1], x.alt_reach)),
                    station,
                    exit: true,
                });
            }
            rules.push(Rule {
                fence: s.fence,
                lane: s.lane,
                end: s
                    .exit
                    .filter(|x| x.shared)
                    .map(|x| ([x.a, x.b], widen(x.a, x.b, x.reach))),
            });
        }
        debug_assert_eq!(gate, c.gates.len());
        stations.push("FINISH".to_string());
        rules.push(Rule::default());
        let s0 = &c.stations[0];
        steps.push(Step {
            check: Check::Gate { a: s0.a, b: s0.b },
            entry: None,
            near: None,
            alt: None,
            alt_near: None,
            station: stations.len() - 1,
            exit: false,
        });
        // The ways round: the lap's from the start line, each B line from the tag of the
        // lap's point nearest its start.
        let main = &c.routes[0].pts;
        let main_tags = tag_route(&steps, main, 0);
        let mut spots = spots_of(main, &main_tags);
        for r in &c.routes[1..] {
            let k = nearest(main, r.pts[0]);
            spots.extend(spots_of(&r.pts, &tag_route(&steps, &r.pts, main_tags[k])));
        }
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
            length: c.length,
            spots,
            obstacles: c
                .posts
                .iter()
                .map(|&p| (p, crate::circuit::POST_R))
                .collect(),
            rules,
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
                    alt: None,
                    alt_near: None,
                    station,
                    exit: false,
                });
            }
        }
        let stations_len = stations.len();
        let home = (y.challenges[0].start, y.challenges[0].yaw);
        // The R key's way: straight from each challenge's start point to the next's, a
        // point every metre (the last one's, then the parking gap's middle).
        let mut path = Vec::new();
        let mut ends: Vec<[f64; 2]> = y.challenges.iter().map(|c| c.start).collect();
        if let Some(Check::Park { c, .. }) = y.challenges.last().and_then(|c| c.checks.last()) {
            ends.push(*c);
        }
        for w in ends.windows(2) {
            let (a, b) = (w[0], w[1]);
            let n = (b[0] - a[0]).hypot(b[1] - a[1]).ceil().max(1.0) as usize;
            path.extend((0..n).map(|i| {
                let f = i as f64 / n as f64;
                [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])]
            }));
        }
        let spots = spots_of(&path, &tag_route(&steps, &path, 0));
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
            length: 0.0,
            spots,
            obstacles: y.parked.iter().map(|&(p, _)| (p, PARKED_R)).collect(),
            rules: vec![Rule::default(); stations_len],
        }
    }

    pub fn holds(&self, p: [f64; 2]) -> bool {
        let b = &self.bounds;
        p[0] >= b[0] && p[0] <= b[1] && p[1] >= b[2] && p[1] <= b[3]
    }

    /// The line the car at `p` is on: "A", or the B lane's own key (a joker loop with
    /// its lane); None on the land (no way's ground under it: the land, a bank, a
    /// windrow) or off the place's ground.
    pub fn line_at(&self, p: [f64; 2]) -> Option<&'static str> {
        line_of(self.area()?, p)
    }

    /// The place's ground (none on the coast road: a scene's, with no safe spots).
    pub fn area(&self) -> Option<&'static Area> {
        match self.place {
            Place::Circuit => Some(&Circuit::shared().area),
            Place::Yard => Some(&TestYard::shared().area),
            Place::Coast => None,
        }
    }

    /// Whether a spot tagged `tag` lies behind the run waiting at step `step` (not past
    /// any line it has not crossed yet); every spot when no clock runs (`None`). On a lap:
    /// the home straight before the line is behind the lap just begun, and the run-in past
    /// the line is ahead of a lap waiting for the finish.
    pub fn behind(&self, tag: usize, step: Option<usize>) -> bool {
        let Some(k) = step else {
            return true;
        };
        let n = self.steps.len();
        if self.laps && k == 0 && tag == n - 1 {
            return true;
        }
        if self.laps && k == n - 1 && tag == 0 {
            return false;
        }
        tag <= k
    }

    /// Where the R key puts the car at `car`: the nearest spot (position, yaw and tag) that
    /// is behind the run (`behind`: R never carries the car past a line; the one exception
    /// is a station's end line when that is the run's next check, the car stuck in the
    /// station's tail: past it is the station left, `Run::past_end`), on the line the car
    /// is on (not from the A line onto a B lane or back), clear of the cones
    /// (`cones`, where they stand now), the posts and the parked cars by `RESET_CLEAR`,
    /// on firm ground (no soil or a layer at most `FIRM_DEPTH` deep: not the mud, the sand
    /// or the ruts' loam; not in a dip such as the ford) and level (`LEVEL` under the
    /// car, no step or wall within `STEP_RUN` along the way). None if there is none.
    pub fn safe_spot(
        &self,
        car: [f64; 2],
        step: Option<usize>,
        cones: &[[f64; 2]],
        was_on: Option<&'static str>,
    ) -> Option<([f64; 2], f64, usize)> {
        let area = self.area()?;
        let past_end = |tag: usize| {
            step.is_some_and(|k| self.steps.get(k).is_some_and(|s| s.exit) && tag == k + 1)
        };
        let d = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
        let mut near: Vec<(f64, &Spot)> = self
            .spots
            .iter()
            .filter(|s| self.behind(s.tag, step) || past_end(s.tag))
            .map(|s| (d(s.p, car), s))
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ok = |s: &Spot| {
            cones.iter().all(|&c| d(c, s.p) >= RESET_CLEAR)
                && self
                    .obstacles
                    .iter()
                    .all(|&(c, r)| d(c, s.p) >= RESET_CLEAR + r)
                && firm_and_level(area, s.p, s.yaw)
        };
        // On the line the car is on: a car on a B lane back on a B lane, a car off one
        // not onto one (beside the log steps, their lane is nearer than any level spot of
        // the steps, and the lane is the other line), and on the same lane; a car on the
        // land (over a windrow, off a bank) back on the line it was last on (`was_on`,
        // `Course::line_at`), else the one of the spot nearest it. Only if there is no
        // such spot, anywhere.
        let line = |p: [f64; 2]| line_of(area, p);
        let car_line = line(car)
            .or(was_on)
            .or_else(|| near.first().and_then(|(_, s)| line(s.p)));
        near.iter()
            .map(|(_, s)| *s)
            .find(|s| line(s.p) == car_line && ok(s))
            .or_else(|| near.iter().map(|(_, s)| *s).find(|s| ok(s)))
            .map(|s| (s.p, s.yaw, s.tag))
    }
}

/// The line at `p` (`Course::line_at`).
fn line_of(area: &Area, p: [f64; 2]) -> Option<&'static str> {
    let q = area
        .piece_at(p[0], p[1])
        .filter(|q| !matches!(q.look, Look::Scrub | Look::Windrow))?;
    Some(if q.key.starts_with("circuit-b-") {
        q.key.strip_suffix("-joker").unwrap_or(q.key)
    } else {
        "A"
    })
}

/// Firm and level for a car put down at `p` facing `yaw` (`Course::safe_spot`).
pub fn firm_and_level(area: &Area, p: [f64; 2], yaw: f64) -> bool {
    let h0 = area.height(p[0], p[1]);
    if h0 < -DIP
        || area
            .ground(p[0], p[1])
            .soil
            .is_some_and(|s| s.depth > FIRM_DEPTH)
    {
        return false;
    }
    // Along the way and to its right (yaw turns +X towards −Z).
    let f = [yaw.cos(), -yaw.sin()];
    let r = [yaw.sin(), yaw.cos()];
    let at = |u: f64, v: f64| area.height(p[0] + u * f[0] + v * r[0], p[1] + u * f[1] + v * r[1]);
    let (nu, nv) = (
        (LEVEL_HALF[0] / 0.1).round() as i32,
        (LEVEL_HALF[1] / 0.1).round() as i32,
    );
    for i in -nu..=nu {
        for k in -nv..=nv {
            if (at(0.1 * i as f64, 0.1 * k as f64) - h0).abs() > LEVEL {
                return false;
            }
        }
    }
    let n = (STEP_RUN / 0.05).round() as i32;
    for v in [
        -LEVEL_HALF[1],
        -0.5 * LEVEL_HALF[1],
        0.0,
        0.5 * LEVEL_HALF[1],
        LEVEL_HALF[1],
    ] {
        let mut last = at(-STEP_RUN, v);
        for i in -n + 1..=n {
            let h = at(0.05 * i as f64, v);
            if (h - last).abs() > STEP_MAX {
                return false;
            }
            last = h;
        }
    }
    true
}

/// The steps' lines along a way (`pts`, in its way of travel) from `start` (the first
/// step still ahead at its first point): at each point, the first step whose line is still
/// ahead. An entry line crossed brings that step up; a gate's line (or its line across a
/// B line), a stop box's far line or a stop line crossed puts the next one up. (Spots tagged
/// later than the truth are only left out; never earlier.)
pub fn tag_route(steps: &[Step], pts: &[[f64; 2]], start: usize) -> Vec<usize> {
    let mut tag = start;
    let mut out = Vec::with_capacity(pts.len());
    for (i, &q) in pts.iter().enumerate() {
        if i > 0 {
            let p = pts[i - 1];
            for (j, st) in steps.iter().enumerate().skip(tag) {
                if st.entry.is_some_and(|e| crosses(p, q, e[0], e[1])) {
                    tag = tag.max(j);
                }
                let line = match &st.check {
                    Check::Gate { a, b } => Some([*a, *b]),
                    Check::StopBox { far, .. } => Some(*far),
                    Check::StopLine { a, b, .. } => Some([*a, *b]),
                    _ => None,
                };
                if line
                    .into_iter()
                    .chain(st.alt)
                    .any(|l| crosses(p, q, l[0], l[1]))
                {
                    tag = tag.max(j + 1);
                }
            }
        }
        out.push(tag);
    }
    out
}

/// A way's points as spots: each heading towards the next (the last as the one before).
fn spots_of(pts: &[[f64; 2]], tags: &[usize]) -> Vec<Spot> {
    (0..pts.len())
        .map(|i| {
            let (a, b) = if i + 1 < pts.len() {
                (pts[i], pts[i + 1])
            } else {
                (pts[i.saturating_sub(1)], pts[i])
            };
            Spot {
                p: pts[i],
                // (Yaw turns +X towards −Z.)
                yaw: -(b[1] - a[1]).atan2(b[0] - a[0]),
                tag: tags[i],
            }
        })
        .collect()
}

/// The index of the point of `pts` nearest `q`.
fn nearest(pts: &[[f64; 2]], q: [f64; 2]) -> usize {
    let d = |p: &[f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
    (0..pts.len())
        .min_by(|&a, &b| d(&pts[a]).total_cmp(&d(&pts[b])))
        .unwrap_or(0)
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
    /// The clock started (a run, or the next lap): the place's cones can stand up again.
    Started,
    /// A lap of the circuit or the yard's run, finished: time and penalties [s], and the
    /// stations or challenges missed whole (more than none: no time).
    Finished {
        time: f64,
        penalties: f64,
        skipped: u32,
    },
    /// A new furthest station.
    Reached(usize),
    /// A check passed in order (its line crossed): the step and the time since the start
    /// [s] (the coast road's splits).
    Passed { step: usize, time: f64 },
}

/// A run in a place.
#[derive(Clone, Debug)]
pub struct Run {
    pub phase: Phase,
    pub t0: f64,
    pub now: f64,
    /// The next step.
    pub step: usize,
    pub cones_hit: u32,
    pub missed: u32,
    pub over: u32,
    /// Resets (the R key) while the clock ran.
    pub resets: u32,
    /// The furthest station reached in order (none missed whole before it).
    pub furthest: usize,
    pub lap: u32,
    /// The last lap: total [s] and the stations missed whole in it.
    pub last_lap: Option<(f64, u32)>,
    pub result: Option<(f64, f64)>,
    cones_down: Vec<bool>,
    /// Which stations the car came to in this lap or run (`Step::near`, or a check of
    /// it passed); of those, by its B line (`Step::alt`); which it left through its end
    /// (`Step::exit`); over which fences and lanes it went (`Rule`).
    entered: Vec<bool>,
    by_alt: Vec<bool>,
    out: Vec<bool>,
    fenced: Vec<bool>,
    laned: Vec<bool>,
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
            t0: 0.0,
            now: 0.0,
            step: 0,
            cones_hit: 0,
            missed: 0,
            over: 0,
            resets: 0,
            furthest: 0,
            lap: 0,
            last_lap: None,
            result: None,
            cones_down: vec![false; course.cones.len()],
            entered: vec![false; course.stations.len()],
            by_alt: vec![false; course.stations.len()],
            out: vec![false; course.stations.len()],
            fenced: vec![false; course.stations.len()],
            laned: vec![false; course.stations.len()],
            last: None,
            acc: [0.0; 2],
            still_since: None,
            crossed: false,
        }
    }

    /// Whether step `j`'s line across a B line counts: a station's own line always;
    /// its later checks' and its end's once the car came to it by its B line.
    fn alt_counts(&self, course: &Course, j: usize) -> bool {
        let st = &course.steps[j];
        (course.opens(j) && !st.exit) || self.by_alt[st.station]
    }

    /// Step `j`'s line (or its B line's, `alt`) crossed, or its wide line's: the car is
    /// at its station, or out of it through its end.
    fn reach(&mut self, course: &Course, j: usize, alt: bool) {
        let st = &course.steps[j];
        if st.exit {
            self.out[st.station] = true;
        } else {
            self.entered[st.station] = true;
            if alt && course.opens(j) {
                self.by_alt[st.station] = true;
            }
        }
    }

    /// Whether the car went through `station` in this lap or run: came to it and left
    /// it through its end (if it has one); on the A line not over a fence beside it, on
    /// the B line over its lane line (if it has those).
    pub fn came_through(&self, course: &Course, station: usize) -> bool {
        let r = &course.rules[station];
        let has_exit =
            r.end.is_some() || course.steps.iter().any(|s| s.exit && s.station == station);
        self.entered[station]
            && (!has_exit || self.out[station])
            && (!self.fenced[station] || self.by_alt[station])
            && (!self.by_alt[station] || r.lane.is_none() || self.laned[station])
    }

    /// The car was put down elsewhere between the last observation and the next (a reset
    /// in place on the coast road): no line counts across the move, the clock goes on.
    pub fn forget_last(&mut self) {
        self.last = None;
    }

    /// Penalties so far [s].
    pub fn penalties(&self) -> f64 {
        CONE_S * self.cones_hit as f64
            + MISSED_S * self.missed as f64
            + OVER_S * self.over as f64
            + RESET_S * self.resets as f64
    }

    /// The car was put down elsewhere by the R key (`Course::safe_spot`): a penalty while
    /// the clock runs, and the move is not a path (no line counts as crossed by it). The
    /// run goes on.
    pub fn reset(&mut self) {
        if self.phase == Phase::Running {
            self.resets += 1;
        }
        self.last = None;
    }

    /// The R key put the car on a spot tagged `tag` (`Course::safe_spot`): past the
    /// station's end line when that was the next check (stuck in the station's tail, on
    /// the sand berm's last metres, say), the station left through it.
    pub fn past_end(&mut self, course: &Course, tag: usize) {
        let Some(st) = course.steps.get(self.step) else {
            return;
        };
        if self.phase == Phase::Running && st.exit && tag == self.step + 1 {
            self.out[st.station] = true;
            self.advance(course, &mut Vec::new());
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
        self.resets = 0;
        self.result = None;
        for v in [
            &mut self.entered,
            &mut self.by_alt,
            &mut self.out,
            &mut self.fenced,
            &mut self.laned,
        ] {
            v.iter_mut().for_each(|m| *m = false);
        }
        self.reset_check();
        ev.push(Event::Started);
    }

    fn reset_check(&mut self) {
        self.acc = [0.0; 2];
        self.still_since = None;
        self.crossed = false;
    }

    /// Stations behind the run that the car never came to or never went through (a
    /// shortcut past them, `came_through`): all their checks behind it.
    pub fn skipped(&self, course: &Course) -> u32 {
        let mut n = 0;
        let mut k = 0;
        while k < course.steps.len().min(self.step) {
            let st = course.steps[k].station;
            let mut j = k;
            while j < course.steps.len() && course.steps[j].station == st {
                j += 1;
            }
            n += (j <= self.step && !self.came_through(course, st)) as u32;
            k = j;
        }
        n
    }

    fn advance(&mut self, course: &Course, ev: &mut Vec<Event>) {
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
                }
            }
        }
        match (&course.start, self.phase) {
            (Start::Box(b), Phase::Idle | Phase::Done) => {
                // Standing still in the box: ready.
                if in_box(b, o.pos) && o.speed < STOPPED {
                    self.phase = Phase::Ready;
                }
                return ev;
            }
            (Start::Box(b), Phase::Ready) => {
                if !in_box(b, o.pos) {
                    let f = leaves_box(b, last.pos, o.pos);
                    self.begin(time_at(&last, &o, f), &mut ev);
                }
                return ev;
            }
            // (A one-way course, the coast road, starts again from the line after a
            // finish: the car has driven back to it.)
            (Start::Line(l), p) if p != Phase::Running && (p != Phase::Done || course.one_way) => {
                if let Some(f) = line_at(course, last.pos, o.pos, l[0], l[1]) {
                    self.begin(time_at(&last, &o, f), &mut ev);
                }
                return ev;
            }
            _ => {}
        }
        if self.phase != Phase::Running {
            return ev;
        }
        // Came to a station: the next check's or any later one's (a car that ran wide
        // past one station and then past the next came to both, whichever line the
        // run waits at). On a B line only through the station's own line across it (its
        // joker's): the lines across it of the station's later checks (the mud chicane's
        // gates) count once the car has come to the station, so a lane with its joker
        // left out never comes to it.
        // A station's end the same way (`Step::exit`), on its B line once the car came
        // to it by its B line.
        if let Some(cur) = course.steps.get(self.step) {
            for (j, st) in course.steps.iter().enumerate().skip(self.step) {
                if st.station < cur.station {
                    continue;
                }
                let x = |l: &[[f64; 2]; 2]| crosses(last.pos, o.pos, l[0], l[1]);
                let alt = st
                    .alt_near
                    .filter(|_| self.alt_counts(course, j))
                    .is_some_and(|l| x(&l));
                if st.near.is_some_and(|l| x(&l)) || alt {
                    self.reach(course, j, alt);
                }
            }
        }
        // A car that crossed a station's own line and then turned onto its B lane (late
        // onto the log steps' lane, over its fence or its lane line; or anywhere before
        // the station's end, while that is the next check): its joker's line still makes
        // that its B line.
        let cur = course.steps.get(self.step);
        for (j, st) in course.steps.iter().enumerate() {
            let k = st.station;
            if !course.opens(j) || !self.entered[k] || self.by_alt[k] {
                continue;
            }
            let late =
                self.laned[k] || self.fenced[k] || cur.is_some_and(|c| c.exit && c.station == k);
            if late
                && st
                    .alt_near
                    .is_some_and(|l| crosses(last.pos, o.pos, l[0], l[1]))
            {
                self.by_alt[k] = true;
            }
        }
        // The lines that are not checks: a fence, a lane (`Rule`).
        for (k, r) in course.rules.iter().enumerate() {
            let x =
                |l: &Option<[[f64; 2]; 2]>| l.is_some_and(|l| crosses(last.pos, o.pos, l[0], l[1]));
            self.fenced[k] |= x(&r.fence);
            self.laned[k] |= x(&r.lane);
            if let Some((l, wide)) = r.end {
                if (self.entered[k] || self.laned[k]) && !self.out[k] {
                    if crosses(last.pos, o.pos, l[0], l[1]) {
                        self.out[k] = true;
                    } else if crosses(last.pos, o.pos, wide[0], wide[1]) {
                        self.out[k] = true;
                        self.missed += 1;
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
            let main = line.and_then(|l| line_at(course, last.pos, o.pos, l[0], l[1]));
            // (A later check's line across a B line: as above.)
            let alt = || {
                let l = course.steps[j].alt.filter(|_| self.alt_counts(course, j))?;
                line_at(course, last.pos, o.pos, l[0], l[1])
            };
            let (at, by_alt) = match main {
                Some(f) => (Some(f), false),
                None => (alt(), true),
            };
            if line.is_some() {
                if let Some(f) = at {
                    self.missed += (j - self.step) as u32;
                    // At that station now (through its entry, or its gate), or out of it.
                    self.reach(course, j, by_alt);
                    // Through a gate: that one is passed too.
                    let through = course.steps[j].entry.is_none();
                    self.step = j - 1;
                    self.advance(course, &mut ev);
                    if through {
                        ev.push(Event::Passed {
                            step: j,
                            time: time_at(&last, &o, f) - self.t0,
                        });
                        self.advance(course, &mut ev);
                        if self.step >= n {
                            // Through the finish line.
                            self.finish(course, time_at(&last, &o, f), &mut ev);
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
        let mut by_alt = false;
        let done: Option<f64> = match &step.check {
            Check::Gate { a, b } => line_at(course, last.pos, o.pos, *a, *b)
                .or_else(|| {
                    let l = step.alt.filter(|_| self.alt_counts(course, self.step))?;
                    by_alt = true;
                    line_at(course, last.pos, o.pos, l[0], l[1])
                })
                .map(|f| time_at(&last, &o, f)),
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
            self.reach(course, self.step, by_alt);
            ev.push(Event::Passed {
                step: self.step,
                time: t - self.t0,
            });
            self.advance(course, &mut ev);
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
        });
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

    /// Records a finished lap or run: its total as a time only with no station or
    /// challenge missed whole (`skipped`); whether it changed anything.
    pub fn note_finish(
        &mut self,
        place: Place,
        car: &str,
        total: f64,
        skipped: u32,
        reached: usize,
    ) -> bool {
        self.note(place, car, (skipped == 0).then_some(total), reached)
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
                    // (Wide on the side away from a B lane: beside the lane is round
                    // the station, `Station::reach`.)
                    let side = [-f[1], f[0]];
                    let to_b = side[0] * (s.b[0] - s.a[0]) + side[1] * (s.b[1] - s.a[1]) > 0.0;
                    let side = if s.reach[to_b as usize] < 0.0 {
                        [-side[0], -side[1]]
                    } else {
                        side
                    };
                    add(mid(s.a, s.b), side, half + beyond)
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
            // Out through its end (the log steps': on the way home).
            if let Some(x) = s.exit.as_ref().filter(|x| !x.shared) {
                d.path(&through(d.p, x.a, x.b));
            }
            if s.key == "logs" {
                home(d, c);
            }
        }
    }

    /// From the log steps' end round the hairpin and down the home straight, on the
    /// lap's way (not across the land inside the hairpin, over the lane's fence).
    fn home(d: &mut Drive, c: &Circuit) {
        let main = &c.routes[0].pts;
        let near = |q: [f64; 2]| {
            (0..main.len())
                .min_by(|&a, &b| {
                    let e = |p: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
                    e(main[a]).total_cmp(&e(main[b]))
                })
                .unwrap()
        };
        let s0 = &c.stations[0];
        let i = near(d.p);
        let j = near(add(mid(s0.a, s0.b), dir(s0.yaw), -6.0));
        if i < j {
            d.path(&main[i + 1..=j]);
        }
    }

    /// Over the line a → b at its middle, from the side `from` is on: 3 m before, 3 m on.
    fn through(from: [f64; 2], a: [f64; 2], b: [f64; 2]) -> [[f64; 2]; 2] {
        let m = mid(a, b);
        let n = [b[1] - a[1], a[0] - b[0]];
        let l = n[0].hypot(n[1]);
        let n = [n[0] / l, n[1] / l];
        let n = if n[0] * (m[0] - from[0]) + n[1] * (m[1] - from[1]) < 0.0 {
            [-n[0], -n[1]]
        } else {
            n
        };
        [add(m, n, -3.0), add(m, n, 3.0)]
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
            let mut d = Drive::new(&course, add(m0, f0, -6.0), f0);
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

    /// A B line's lane with its joker left out never comes to its station: no time (the
    /// reviewer's shortcut, cheaper than the joker even with the missed line's penalty).
    /// Nor does driving beside the moguls' field instead of round its lane. The whole B
    /// lines, and the lap on the A line, are times with nothing missed.
    #[test]
    fn skipping_a_joker_is_no_time() {
        let c = Circuit::new();
        let course = Course::circuit(&c, 0);
        let route = |k: &str| c.routes.iter().find(|r| r.key == k).unwrap().pts.clone();
        let main = route("main");
        let near = |pts: &[[f64; 2]], q: [f64; 2]| {
            let d = |p: &[f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
            (0..pts.len())
                .min_by(|&a, &b| d(&pts[a]).total_cmp(&d(&pts[b])))
                .unwrap()
        };
        // Once round: over the line, the lap's way with `b` in its place, over the line.
        let lap = |b: Vec<[f64; 2]>| {
            let mut way = main.clone();
            if !b.is_empty() {
                let (i, j) = (near(&way, b[0]), near(&way, *b.last().unwrap()));
                assert!(i < j);
                way.splice(i..=j, b);
            }
            let s0 = &c.stations[0];
            let f0 = dir(s0.yaw);
            let m0 = mid(s0.a, s0.b);
            let mut d = Drive::new(&course, add(m0, f0, -6.0), f0);
            d.go(add(m0, f0, 3.0), false);
            let from = near(&way, add(m0, f0, 6.0));
            let to = near(&way, add(m0, f0, -6.0));
            d.path(&way[from..=to]);
            d.go(add(m0, f0, 3.0), false);
            let f = d.finished();
            assert_eq!(f.len(), 1, "the lap ends");
            (f[0].2, d.run.missed)
        };
        assert_eq!(lap(Vec::new()), (0, 0), "the A line");
        let joker = |p: &[f64; 2]| {
            c.area
                .piece_at(p[0], p[1])
                .is_some_and(|q| q.key.ends_with("-joker"))
        };
        for k in ["b-moguls", "b-mud", "b-logs"] {
            let pts = route(k);
            assert_eq!(lap(pts.clone()), (0, 0), "{k} whole");
            if pts.iter().any(joker) {
                let cut: Vec<_> = pts.into_iter().filter(|p| !joker(p)).collect();
                let (skipped, _) = lap(cut);
                assert_eq!(skipped, 1, "{k} without its joker: no time");
            }
        }
        // Beside the moguls' field, 1.5 m off its edge on the lane's side.
        let m = c.stations.iter().find(|s| s.key == "moguls").unwrap();
        let (f, o) = (dir(m.yaw), mid(m.a, m.b));
        let l = (m.a[0] - m.b[0]).hypot(m.a[1] - m.b[1]);
        let left = [(m.a[0] - m.b[0]) / l, (m.a[1] - m.b[1]) / l];
        let beside: Vec<_> = (-5..=45)
            .map(|k| add(add(o, f, k as f64), left, 0.5 * l - 1.0 + 1.5))
            .collect();
        let (skipped, _) = lap(beside);
        assert_eq!(skipped, 1, "beside the moguls: no time");
    }

    /// Over a station's line and off the track at once, back onto it past the
    /// station's end line without crossing it: no time, for every station with an end
    /// line (the hill's and the crest's are the next station's line). The reviewer's
    /// cut at the log steps (over their line, across the land to the home straight) is
    /// the log steps' case.
    #[test]
    fn a_cut_after_a_stations_line_is_no_time() {
        let c = Circuit::new();
        let course = Course::circuit(&c, 0);
        let mut cut_any = 0;
        for cut in c.stations.iter().skip(1).filter(|s| s.exit.is_some()) {
            let s0 = &c.stations[0];
            let f0 = dir(s0.yaw);
            let m0 = mid(s0.a, s0.b);
            let mut d = Drive::new(&course, add(m0, f0, -6.0), f0);
            d.go(add(m0, f0, 3.0), false);
            for s in c.stations.iter().skip(1).chain([&c.stations[0]]) {
                let f = dir(s.yaw);
                let m = mid(s.a, s.b);
                d.path(&[add(m, f, -3.0), add(m, f, 3.0)]);
                if s.key == cut.key {
                    // 15 m to the right of the track, along to beside its end, and back
                    // onto the track 8 m past it.
                    let x = s.exit.unwrap();
                    let r = |a: [f64; 2], b: [f64; 2]| {
                        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                        [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
                    };
                    let xm = mid(x.a, x.b);
                    let [_, on] = through(m, x.a, x.b);
                    let fx = r(xm, on);
                    d.path(&[
                        add(add(m, f, 3.0), r(s.a, s.b), 15.0),
                        add(add(xm, fx, -3.0), r(x.a, x.b), 15.0),
                        add(add(xm, fx, 8.0), r(x.a, x.b), 15.0),
                        add(xm, fx, 8.0),
                    ]);
                    continue;
                }
                if s.key == "mud" {
                    for g in &c.gates {
                        d.path(&through(d.p, g.a, g.b));
                    }
                }
                if let Some(x) = &s.exit {
                    d.path(&through(d.p, x.a, x.b));
                }
            }
            let f = d.finished();
            assert_eq!(f.len(), 1, "{}: the lap ends", cut.key);
            assert!(f[0].2 >= 1, "{}: cut short, no time", cut.key);
            cut_any += 1;
        }
        assert!(cut_any >= 7, "{cut_any} stations with an end line");
    }

    /// The log steps' end lies where their hairpin meets the home straight, for both
    /// lines, before the joker's fork. The reviewer's two cuts of the B line: up the
    /// lane past its line, then across the steps and the land to the joker's hairpin
    /// (54.3 s against the whole B line's 60.3 and the A line's 52.0, 4x4 with the lever
    /// in); from the mud chicane's end across the land to the home straight, then the
    /// joker. Neither goes through the station: no time. The whole B line and the A line
    /// are times with nothing missed.
    #[test]
    fn cutting_the_log_steps_is_no_time() {
        let c = Circuit::new();
        let course = Course::circuit(&c, 0);
        let route = |k: &str| c.routes.iter().find(|r| r.key == k).unwrap().pts.clone();
        let main = route("main");
        let b = route("b-logs");
        let near = |pts: &[[f64; 2]], q: [f64; 2]| {
            let d = |p: &[f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
            (0..pts.len())
                .min_by(|&a, &b| d(&pts[a]).total_cmp(&d(&pts[b])))
                .unwrap()
        };
        let st = |k: &str| c.stations.iter().find(|s| s.key == k).unwrap();
        let s0 = &c.stations[0];
        let (f0, m0) = (dir(s0.yaw), mid(s0.a, s0.b));
        // Once round: from the start line along `main` to its point `upto`, then `way`,
        // then along `main` from the point nearest `way`'s end to the line.
        let to = near(&main, add(m0, f0, -6.0));
        let lap = |upto: usize, way: &[[f64; 2]]| {
            let mut d = Drive::new(&course, add(m0, f0, -6.0), f0);
            d.go(add(m0, f0, 3.0), false);
            let from = near(&main, add(m0, f0, 6.0));
            d.path(&main[from..=upto]);
            d.path(way);
            let back = way.last().map_or(upto, |q| near(&main, *q)).max(upto);
            d.path(&main[back + 1..=to]);
            d.go(add(m0, f0, 3.0), false);
            let f = d.finished();
            assert_eq!(f.len(), 1, "the lap ends");
            (f[0].2, d.run.missed)
        };
        let logs = st("logs");
        let at_logs = near(&main, add(mid(logs.a, logs.b), dir(logs.yaw), -6.0));
        // (The lane's points from a metre before the steps' line, a metre apart; the
        // joker's after the straight's.)
        let joker_line = logs.alt.unwrap();
        let hairpin = near(&b, mid(joker_line[0], joker_line[1]));
        let fork = (40..b.len())
            .find(|&i| {
                near(&main, b[i]) > 0 && {
                    let q = main[near(&main, b[i])];
                    (q[0] - b[i][0]).hypot(q[1] - b[i][1]) > 2.0
                }
            })
            .unwrap();
        // The A line and the whole B line.
        assert_eq!(lap(to, &[]), (0, 0), "the A line");
        assert_eq!(lap(at_logs, &b), (0, 0), "the B line");
        // Cut 1: up the lane to 21 m, then straight to the joker's hairpin.
        let mut cut = b[..=22].to_vec();
        cut.extend_from_slice(&b[hairpin - 3..]);
        assert_eq!(
            lap(at_logs, &cut).0,
            1,
            "lane, then across to the joker: no time"
        );
        // Cut 2: from the mud chicane's end straight to the home straight 10 m before the
        // joker's fork, and the joker.
        let mud = st("mud").exit.unwrap();
        let after_mud = near(&main, mid(mud.a, mud.b)) + 3;
        let mut cut = vec![b[fork - 10]];
        cut.extend_from_slice(&b[fork - 9..]);
        assert_eq!(
            lap(after_mud, &cut).0,
            1,
            "mud's end to the straight: no time"
        );
        // The A line cut across the log hairpin, from the top of the steps to the
        // straight: no time either.
        let top = near(&main, add(mid(logs.a, logs.b), dir(logs.yaw), 38.0));
        let end = logs.exit.unwrap();
        let on = near(&main, add(mid(end.a, end.b), dir(s0.yaw), 10.0));
        assert_eq!(
            lap(top, &[main[on]]).0,
            1,
            "across the log hairpin: no time"
        );
    }

    #[test]
    fn cutting_the_b_lanes_is_missed() {
        // The moguls' B line is a lane out and back round the field; cut across the land
        // inside it, out to its far run's middle or back from there, the station is
        // missed (the lane line at the run's start, the line near its end). The bypass
        // left on the shoulder for the land down the hill's bank, back to its last leg
        // beside the track: the ruts missed (the lane line on its leg back west).
        let c = Circuit::new();
        let course = Course::circuit(&c, 0);
        let route = |k: &str| c.routes.iter().find(|r| r.key == k).unwrap().pts.clone();
        let main = route("main");
        let b = route("b-moguls");
        let near = |pts: &[[f64; 2]], q: [f64; 2]| {
            let d = |p: &[f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
            (0..pts.len())
                .min_by(|&a, &b| d(&pts[a]).total_cmp(&d(&pts[b])))
                .unwrap()
        };
        let s0 = &c.stations[0];
        let (f0, m0) = (dir(s0.yaw), mid(s0.a, s0.b));
        let to = near(&main, add(m0, f0, -6.0));
        let lap = |upto: usize, way: &[[f64; 2]]| {
            let mut d = Drive::new(&course, add(m0, f0, -6.0), f0);
            d.go(add(m0, f0, 3.0), false);
            let from = near(&main, add(m0, f0, 6.0));
            d.path(&main[from..=upto]);
            d.path(way);
            let back = way.last().map_or(upto, |q| near(&main, *q)).max(upto);
            d.path(&main[back + 1..=to]);
            d.go(add(m0, f0, 3.0), false);
            let f = d.finished();
            assert_eq!(f.len(), 1, "the lap ends");
            (f[0].2, d.run.missed)
        };
        let mg = c.stations.iter().find(|s| s.key == "moguls").unwrap();
        let at = near(&main, add(mid(mg.a, mg.b), dir(mg.yaw), -20.0));
        assert_eq!(lap(at, &b), (0, 0), "the B line");
        // (The cuts measured in `course_tests::CUTS`.)
        let (start, far, back) = (
            near(&b, [259.0, -123.0]),
            near(&b, [229.0, -51.0]),
            near(&b, [206.0, -86.0]),
        );
        let mut out = b[..=start].to_vec();
        out.extend_from_slice(&b[far..]);
        assert_ne!(lap(at, &out), (0, 0), "out across the land to the far run");
        let mut home = b[..=far].to_vec();
        home.extend_from_slice(&b[back..]);
        assert_ne!(
            lap(at, &home),
            (0, 0),
            "back across the land from the far run"
        );
        let e = route("b-east");
        let at = near(&main, e[0]) - 1;
        assert_eq!(lap(at, &e), (0, 0), "the bypass");
        let (top, last) = (near(&e, [515.5, 29.0]), near(&e, [495.0, -21.0]));
        let mut cut = e[..=top].to_vec();
        cut.extend_from_slice(&e[last..]);
        assert_ne!(
            lap(at, &cut),
            (0, 0),
            "off the shoulder down the hill's bank"
        );
    }

    /// Where a station's line ends beside a B lane, and how far a line across a B line
    /// counts. Each case: the run waiting at the station's line, one crossing.
    #[test]
    fn the_lines_beside_and_across_b_lines_are_pinned() {
        let c = Circuit::new();
        let course = Course::circuit(&c, 0);
        let k = |key: &str| {
            let i = c.stations.iter().position(|s| s.key == key).unwrap();
            (i, course.steps.iter().position(|s| s.station == i).unwrap())
        };
        // Over the line `l` at `w` from its middle (+ towards its b end).
        let over = |key: &str, l: [[f64; 2]; 2], w: f64| {
            let (i, j) = k(key);
            let u = {
                let n = (l[1][0] - l[0][0]).hypot(l[1][1] - l[0][1]);
                [(l[1][0] - l[0][0]) / n, (l[1][1] - l[0][1]) / n]
            };
            let p = add(mid(l[0], l[1]), u, w);
            let n = [u[1], -u[0]];
            let mut d = Drive::new(&course, add(p, n, -3.0), n);
            d.run.phase = Phase::Running;
            d.run.step = j;
            d.go(add(p, n, 3.0), false);
            let mut d2 = Drive::new(&course, add(p, n, 3.0), [-n[0], -n[1]]);
            d2.run.phase = Phase::Running;
            d2.run.step = j;
            d2.go(add(p, n, -3.0), false);
            // (Either way over it: the one that goes along the way counts.)
            let r = |d: &Drive| (d.run.entered[i], d.run.step > j, d.run.by_alt[i]);
            let (a, b) = (r(&d), r(&d2));
            if a.0 || a.1 {
                a
            } else {
                b
            }
        };
        let st = |key: &str| c.stations.iter().find(|s| s.key == key).unwrap();
        let half = |s: &crate::circuit::Station| 0.5 * (s.b[0] - s.a[0]).hypot(s.b[1] - s.a[1]);
        // The log steps' line on the lane's side: to the lane's inner edge, 0.9 m past
        // the track's (a wide line over the blend strip), not onto the lane.
        let logs = st("logs");
        let edge = half(logs) - 1.0;
        let blend = crate::circuit::LOGS.iter().sum::<f64>() / crate::circuit::BANK;
        assert_eq!(
            over("logs", [logs.a, logs.b], -(edge + blend - 0.1)),
            (true, true, false)
        );
        assert_eq!(
            over("logs", [logs.a, logs.b], -(edge + blend + 0.3)).0,
            false
        );
        // The moguls' and the mud chicane's: to the track's edge on the lane's side.
        let m = st("moguls");
        let e = half(m) - 1.0;
        assert_eq!(over("moguls", [m.a, m.b], -(e - 0.2)), (true, true, false));
        assert_eq!(over("moguls", [m.a, m.b], -(e + 0.3)).0, false);
        let mud = st("mud");
        let e = half(mud) - 1.0;
        assert_eq!(over("mud", [mud.a, mud.b], e - 0.2), (true, true, false));
        assert_eq!(over("mud", [mud.a, mud.b], e + 0.3).0, false);
        // A joker's line: over it, the station by its B line; 2 m past its outer end,
        // the station by its B line with its line missed; 2 m past its inner end (past
        // the 1.5 m inward), nothing.
        for key in ["mud", "logs", "moguls"] {
            let s = st(key);
            let l = s.alt.unwrap();
            let h = 0.5 * (l[1][0] - l[0][0]).hypot(l[1][1] - l[0][1]);
            // (Outward: the end with the larger reach.)
            let out = if s.alt_reach[1] > s.alt_reach[0] {
                1.0
            } else {
                -1.0
            };
            assert_eq!(over(key, l, 0.0), (true, true, true), "{key}");
            assert_eq!(
                over(key, l, out * (h + 2.0)),
                (true, false, true),
                "{key} wide"
            );
            assert_eq!(over(key, l, -out * (h + 2.0)).0, false, "{key} inside");
        }
        // An end line: 2 m wide of it, out of the station with its line missed; on the
        // B lane's side (the mud chicane's right, the log steps' left), not out.
        for (i, st) in c.stations.iter().enumerate() {
            let Some(x) = st.exit.filter(|x| !x.shared) else {
                continue;
            };
            let j = course
                .steps
                .iter()
                .position(|s| s.exit && s.station == i)
                .unwrap();
            let h = 0.5 * (x.b[0] - x.a[0]).hypot(x.b[1] - x.a[1]);
            let u = [(x.b[0] - x.a[0]) / (2.0 * h), (x.b[1] - x.a[1]) / (2.0 * h)];
            let n = [u[1], -u[0]];
            for (side, reach) in [(-1.0, x.reach[0]), (1.0, x.reach[1])] {
                let p = add(mid(x.a, x.b), u, side * (h + 2.0));
                let mut out = false;
                for sgn in [1.0, -1.0] {
                    let mut d =
                        Drive::new(&course, add(p, n, -3.0 * sgn), [sgn * n[0], sgn * n[1]]);
                    d.run.phase = Phase::Running;
                    d.run.step = j;
                    d.go(add(p, n, 3.0 * sgn), false);
                    out |= d.run.out[i];
                    assert_eq!(
                        d.run.step, j,
                        "{}: wide of its end line, not over it",
                        st.key
                    );
                }
                assert_eq!(out, reach > 2.0, "{} end, side {side}", st.key);
            }
        }
        assert_eq!(
            c.stations
                .iter()
                .filter_map(|s| s.exit)
                .filter(|x| x.reach.contains(&0.0))
                .count(),
            2
        );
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
        let mut d = Drive::new(&course, add(m0, f0, -1.0), f0);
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
        let mut d = Drive::new(&course, add(m0, f0, -6.0), f0);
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
            c.stations.len() - 1,
            "all missed (the last one's end too)"
        );
        assert_eq!(d.run.furthest, 0, "no station reached in order");
        let mut b = Bests::default();
        b.note_finish(
            Place::Circuit,
            "roadster",
            time + pen,
            skipped,
            d.run.furthest,
        );
        assert_eq!(b.get(Place::Circuit, "roadster"), (None, 0), "never a best");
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
        b.note_finish(Place::Yard, "roadster", f[0].0 + f[0].1, f[0].2, 0);
        assert_eq!(b.get(Place::Yard, "roadster").0, None);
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
        // Up to the crest's line, not over it (through each station's end).
        for s in c.stations.iter().skip(1).take_while(|s| s.key != "crest") {
            let f = dir(s.yaw);
            let m = mid(s.a, s.b);
            d.path(&[add(m, f, -3.0), add(m, f, 3.0)]);
            if let Some(x) = &s.exit {
                d.path(&through(d.p, x.a, x.b));
            }
        }
        let reached = &course.stations[d.run.furthest];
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
    fn time_going_back_ends_the_run() {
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
