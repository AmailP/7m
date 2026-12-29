//! Timed runs on the Scrub Loop (`--at circuit`), in the Test Yard (`--at yard`) and on
//! the races on the real roads (`road_course`) (plain data, no Bevy): a run's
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
//! gate, station line or check missed (the hill start's stop line driven over without
//! stopping is one), `OVER_S` for running the nose over the stop box's far line, or for
//! stopping a little over the hill start's stop line. A station or challenge missed
//! whole (the car never came to it: a shortcut) makes the lap or run no time: it is
//! shown, never saved as a best, and the furthest station counts only up to the first
//! one missed.
//!
//! - The Scrub Loop: once the run is armed in its start box, the clock starts as the car
//!   crosses the start/finish line; each station's line is a check in order (the knoll's
//!   also across the Trial, where the Trial passes it by); crossing the line again ends
//!   the lap and starts the next (flying laps). A station's line passed wide (within
//!   `NEAR` of its end) is missed; a station passed further out was never come to. A car
//!   that cannot finish keeps the furthest station it reached: its result, not a fail.
//! - The Test Yard: the clock starts as the car leaves the start box after standing
//!   still in it; each challenge's checks in order (a later challenge's entry line
//!   crossed first: the ones between are missed); it stops when the car stands still,
//!   backed into the parking gap.
//! - The coast road: one way (`Course::one_way`), started as the loop is: once the run
//!   is armed in its start box (on the road before the start line, turned with the road,
//!   `Course::box_yaw`), the clock starts as the car crosses the start line going west
//!   (an armed run driven `ARMED_REACH` from the box instead is idle again); each split
//!   is a line across the road crossed the same way, the finish line (either way: its
//!   `alt` is the same line turned round) ends the run. A line crossed the other way,
//!   or jumped over between two observations (`JUMP`), counts for nothing. A split
//!   missed (the car never crossed its line) costs no seconds and makes the run no
//!   record, as a station missed whole makes a lap no time. Its one penalty is
//!   `ROAD_RESET_S` per reset while the clock runs (`Run::road_reset`).

use crate::circuit::{Circuit, Way};
use crate::test_yard::Check;
#[cfg(test)]
use crate::test_yard::TestYard;
use m7_physics::Terrain;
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
/// Penalty per reset (the R key) while the clock runs [s] (the owner's choice).
pub const RESET_S: f64 = 5.0;
/// Penalty per reset (the R key) on the coast road while the clock runs: the car is put
/// back on the route and the run goes on [s] (the owner's choice).
pub const ROAD_RESET_S: f64 = 10.0;
/// The R key's safe spot (`Course::safe_spot`) is at least this far from a cone, a post,
/// a tree's trunk, a rock or a parked car's body [m] (a choice).
pub const RESET_CLEAR: f64 = 3.0;
/// Firm ground for that spot: no soil, or a layer at most this deep [m] (a choice. 6 cm:
/// the loop's thin layers over its firm bed, 3 cm of wet loam, 4 cm of sand in the bowl,
/// 5 cm in the ruts and on the land, are firm; the Trial's 10 cm loam, its bog's mud and
/// the windrows' 10 cm of loose dirt are not; the margin keeps every layer clear of the
/// boundary).
pub const FIRM_DEPTH: f64 = 0.06;
/// No spot in a dip deeper than this [m] (a choice; `Lie`, `hollows`).
pub const DIP: f64 = 0.05;
/// Level: the ground under the car within this of the spot's height [m], carried along
/// its grade on rolling ground (`Lie::Rolling`) (a choice).
pub const LEVEL: f64 = 0.15;
/// The car's footprint for that: half its length and half its width [m] (a choice, past
/// the wheels of the longest car driven).
pub const LEVEL_HALF: [f64; 2] = [2.6, 1.2];
/// No step or wall near the spot: this far along the way either side [m] (a choice).
pub const STEP_RUN: f64 = 5.0;
/// A step: more than this of height between points 5 cm apart [m] (steeper than 1 : 1, a
/// kerb's face or a berm's wall) (a choice).
pub const STEP_MAX: f64 = 0.05;
/// The steepest steady grade along its heading a car is put down on by R on rolling
/// ground (`Lie::Rolling`) (rise over run): 10 %, measured: the steepest grade on the
/// Scrub Loop's gravel on which the handbrake holds every car, facing up and facing down
/// (`course_tests::the_handbrake_holds_every_car_where_r_puts_it`). Facing down the
/// weakest are the minibus (holding at 10.8 %, sliding at 11.9 %), then the 4x4 with the
/// lever out and the cup hatchback on road tyres (sliding from about 14.6 %): a rear
/// handbrake on a car facing downhill, its rear wheels unloaded. (The period's braking
/// directive asks a parking brake to hold the laden car on 18 % up or down; the model's
/// handbrakes, their linkage an estimate (`driveline::handbrake_hw`), do not all reach
/// it on gravel.) The 10.8, 11.9 and 14.6 % were measured by hand, on steeper grades
/// than the loop's ways have, in a sweep that is not kept as a test; the test named
/// stands every car on the steepest spots R accepts (9.6 % up, 9.8 % down).
pub const GRADE_MAX: f64 = 0.10;
/// How far along the way either side a hollow's rims are looked for [m] (a choice: past
/// both rims of the Scrub Loop's ford from anywhere in it, its dip reaching 7 m either
/// way of its middle, `circuit::Geo::ford`).
pub const HOLLOW_RUN: f64 = 15.0;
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
/// An armed run on a one-way course (the coast road, whose bounds are the whole scene)
/// lapses back to idle when the car is farther than this from its start box's middle
/// before it crosses the start line [m] (a choice: the line is 15 m from the box, and
/// 200 m leaves room to turn round in a side road or a lay-by; a car beyond it has left).
/// Another start in the box arms it again.
pub const ARMED_REACH: f64 = 200.0;

/// The places with a timed run, each described once (`challenges`).
pub use crate::challenges::Place;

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
/// `alt` (a Scrub Loop station's line where the Trial passes the station by): its line
/// across the Trial; crossing it counts as crossing the check's own (and as coming to
/// the station), and `alt_near`, that line longer (`Station::alt_reach`), as coming to
/// it with the line missed. (The coast road's finish: its own line turned round, so it
/// counts either way on a one-way course.)
#[derive(Clone, Debug)]
pub struct Step {
    pub check: Check,
    pub entry: Option<[[f64; 2]; 2]>,
    pub near: Option<[[f64; 2]; 2]>,
    pub alt: Option<[[f64; 2]; 2]>,
    pub alt_near: Option<[[f64; 2]; 2]>,
    pub station: usize,
}

/// How a place's ground is judged for the R key's spots (`firm_and_level`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lie {
    /// A level place at the lot's level (the Test Yard; the coast road has no spots):
    /// the ground under the car within `LEVEL` of the spot's height, the spot no more
    /// than `DIP` below the place's level, 0 (a place at another height needs its level
    /// told here first).
    Level,
    /// Rolling ground (the Scrub Loop): along the car's heading a steady grade of at most
    /// `GRADE_MAX` (the heights `LEVEL_HALF[0]` before and after the spot), the ground
    /// under the car within `LEVEL` of that grade carried through the spot (across the
    /// heading: level, as on `Level`); and not where water would stand (`hollows`).
    Rolling,
}

/// A spot the R key may put the car on: a point of a way round (`circuit::Route`, the
/// yard's path), the heading along it (yaw), and the first step whose line is still
/// ahead of it along that way (`tag_route`).
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub p: [f64; 2],
    pub yaw: f64,
    pub tag: usize,
    /// Which of the course's ways it is on (`Course::ways`) and how far along it [m].
    pub way: usize,
    pub s: f64,
}

/// How far ahead along the way R may put the car on rolling ground [m]
/// (`Course::safe_spot`), counted from the way's spot nearest the car. DESIGN CHOICE:
/// half the spots' 1 m spacing, which with the half metre to that nearest spot keeps the
/// car within a metre of where it was: a good spot beside it is taken, and R gives no
/// ground.
pub const R_AHEAD: f64 = 0.5;

/// How much longer than a Scrub Loop station's line (at either end) its `near` line is
/// [m]. DESIGN CHOICE: the station's line already reaches 1 m past the track's edge; 3.5 m
/// more takes in a wide line with the car's centre up to 4.5 m off the track (wheels on
/// the verge, a berm's outside, a hairpin's exit run wide), and no further: a car that
/// passes further out has driven round the station, not run wide past it.
pub const NEAR: f64 = 3.5;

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
    /// The start box (x0, x1, z0, z1) before it is turned by `box_yaw`: a run is armed
    /// only standing still in it.
    pub start_box: [f64; 4],
    /// The start box's turn about its middle [rad, as a car's yaw]: 0 on the lot (its
    /// sides along x and z); on the coast road the road's heading there, so its sides run
    /// along and across the road.
    pub box_yaw: f64,
    /// Where the R key may put the car, and what it keeps clear of besides the cones
    /// (posts, parked cars: centre and radius).
    pub spots: Vec<Spot>,
    pub obstacles: Vec<([f64; 2], f64)>,
    /// The ways the spots lie on (`Spot::way`), then any with none on it (the way in from
    /// the loop's gate): the line each is (`Course::line_at`) and its shape. None in the
    /// Test Yard, whose spots lie on straight lines between the challenges.
    pub ways: Vec<(&'static str, Way)>,
    /// How the place's ground is judged for those spots.
    pub lie: Lie,
}

impl Course {
    #[cfg(test)] // (the game reads a lot course by its entry, `challenges::lot_course`)
    /// The course of the lot's challenge `place` (its file's, `challenges::lot_course`),
    /// its cones from `cone_offset` on in the lot's list.
    pub fn lot(place: Place, cone_offset: usize) -> Course {
        let ch = place.def().lot.as_ref().expect("a challenge on the lot");
        (ch.course)(cone_offset)
    }

    /// Which course this is: another one where the start box, a line, a check or a cone has
    /// moved (a ghost is raced on the course it was driven on).
    pub fn version(&self) -> String {
        let mut h = crate::road_course::Fnv::default();
        h.str(&format!("{:?}", (&self.start_box, &self.steps, &self.cones)));
        h.hex()
    }

    /// Whether `p` is in the start box (turned by `box_yaw` about its middle).
    pub fn in_start_box(&self, p: [f64; 2]) -> bool {
        let b = &self.start_box;
        let c = [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])];
        let (d, (sn, cs)) = ([p[0] - c[0], p[1] - c[1]], self.box_yaw.sin_cos());
        // (Into the box's own axes: a car's forward at yaw is (cos, -sin) in x, z.)
        let q = [c[0] + d[0] * cs - d[1] * sn, c[1] + d[0] * sn + d[1] * cs];
        in_box(b, q)
    }

    pub fn holds(&self, p: [f64; 2]) -> bool {
        let b = &self.bounds;
        p[0] >= b[0] && p[0] <= b[1] && p[1] >= b[2] && p[1] <= b[3]
    }

    /// The line the car at `p` is on, by the ways' own widths: "A" (the lap's own) or the
    /// other way's key ("trial"), the one whose track `p` is furthest within or nearest
    /// to, on it or on its berm's face (`Way::past_edge`); None off every way (the land, a
    /// windrow) and in a place that has none (the Test Yard, the coast road).
    pub fn line_at(&self, p: [f64; 2]) -> Option<&'static str> {
        self.ways
            .iter()
            .filter_map(|(line, way)| Some((*line, way.past_edge(p)?)))
            .min_by(|(_, a), (_, b)| a.0.total_cmp(&b.0))
            .filter(|(_, (u, face))| *u <= 0.0 || *face)
            .map(|(line, _)| line)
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

    /// Where the R key puts the car at `car`: in the Test Yard the nearest spot, on the
    /// Scrub Loop the first one back along the car's way (position, yaw and tag) that
    /// is behind the run (`behind`: R never carries the car past a line), on the line the
    /// car is on (not from the lap onto the Trial or back), clear of the cones (`cones`,
    /// where they stand now), the posts and the parked cars by `RESET_CLEAR`, on firm
    /// ground (no soil or a layer at most `FIRM_DEPTH` deep: not the bog's mud or the
    /// Trial's loam; not in a dip such as the ford) and level or on a steady grade
    /// (`firm_and_level`, by the place's `Lie`), as `ground` has it. None if there is none.
    pub fn safe_spot(
        &self,
        ground: &dyn Terrain,
        car: [f64; 2],
        step: Option<usize>,
        cones: &[[f64; 2]],
        was_on: Option<&'static str>,
    ) -> Option<([f64; 2], f64, usize)> {
        let d = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
        let mut near: Vec<(f64, &Spot)> = self
            .spots
            .iter()
            .filter(|s| self.behind(s.tag, step))
            .map(|s| (d(s.p, car), s))
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ok = |s: &Spot| {
            cones.iter().all(|&c| d(c, s.p) >= RESET_CLEAR)
                && self
                    .obstacles
                    .iter()
                    .all(|&(c, r)| d(c, s.p) >= RESET_CLEAR + r)
                && firm_and_level(ground, s.p, s.yaw, self.lie)
        };
        if self.lie == Lie::Rolling {
            // On the line the car is on: a car on the Trial back on the Trial, a car on
            // the lap back on the lap (where the Trial climbs the knoll beside the
            // carousel, the other is nearer than a firm spot of one's own); a car on the
            // land (over a windrow) back on the line it was last on (`was_on`), else the
            // one of the spot nearest it.
            let line = |p: [f64; 2]| self.line_at(p);
            let car_line = line(car)
                .or(was_on)
                .or_else(|| near.first().and_then(|(_, s)| line(s.p)));
            // On rolling ground: the first such spot back along the car's way from
            // beside it, never more than `R_AHEAD` ahead (along the way, from the
            // way's spot nearest the car; round the lap, the shorter way round). From
            // the middle of a bog the nearest firm spot may be the far bank, and R is
            // not a way across. None if there is none: the caller rights the car
            // where it is.
            let w = self.ways.iter().position(|x| Some(x.0) == car_line)?;
            let (len, closed) = (self.ways[w].1.len, self.ways[w].1.closed);
            let own: Vec<Spot> = self.spots.iter().filter(|s| s.way == w).copied().collect();
            let hollow = hollows(ground, &own, closed);
            let at = own
                .iter()
                .min_by(|a, b| d(a.p, car).total_cmp(&d(b.p, car)))?
                .s;
            let ahead = |s: &Spot| {
                let a = s.s - at;
                if closed {
                    a - len * (a / len).round()
                } else {
                    a
                }
            };
            // (From the car back, so the ground is asked only as far as it must be.)
            let mut back: Vec<(f64, &Spot)> = own
                .iter()
                .zip(&hollow)
                .filter(|(s, &h)| !h && ahead(s) <= R_AHEAD && self.behind(s.tag, step))
                .map(|(s, _)| (ahead(s), s))
                .collect();
            back.sort_by(|a, b| b.0.total_cmp(&a.0));
            return back
                .into_iter()
                .map(|(_, s)| s)
                .find(|s| line(s.p) == car_line && ok(s))
                .map(|s| (s.p, s.yaw, s.tag));
        }
        near.into_iter()
            .map(|(_, s)| s)
            .find(|s| ok(s))
            .map(|s| (s.p, s.yaw, s.tag))
    }
}

/// Firm and level (or on a steady grade, on rolling ground: `Lie`) for a car put down at
/// `p` facing `yaw` (`Course::safe_spot`): firm under the whole of the car's footprint
/// (`LEVEL_HALF` along and across, every half metre), not only at the spot (a spot at a
/// bog's edge would put the front wheels in it).
pub fn firm_and_level(ground: &dyn Terrain, p: [f64; 2], yaw: f64, lie: Lie) -> bool {
    let h0 = ground.height(p[0], p[1]);
    if lie == Lie::Level && h0 < -DIP {
        return false;
    }
    // Along the way and to its right (yaw turns +X towards −Z).
    let f = [yaw.cos(), -yaw.sin()];
    let r = [yaw.sin(), yaw.cos()];
    let xz = |u: f64, v: f64| [p[0] + u * f[0] + v * r[0], p[1] + u * f[1] + v * r[1]];
    let (mu, mv) = (
        (LEVEL_HALF[0] / 0.5).ceil() as i32,
        (LEVEL_HALF[1] / 0.5).ceil() as i32,
    );
    for i in -mu..=mu {
        for k in -mv..=mv {
            let q = xz(
                (0.5 * i as f64).clamp(-LEVEL_HALF[0], LEVEL_HALF[0]),
                (0.5 * k as f64).clamp(-LEVEL_HALF[1], LEVEL_HALF[1]),
            );
            let y = ground.height(q[0], q[1]);
            if ground
                .ground_near(q[0], q[1], y)
                .soil
                .is_some_and(|s| s.depth > FIRM_DEPTH)
            {
                return false;
            }
        }
    }
    let at = |u: f64, v: f64| {
        let q = xz(u, v);
        ground.height(q[0], q[1])
    };
    // The grade along: none on a level place; on rolling ground the steady grade
    // through the heights at either end of the car's footprint, at most `GRADE_MAX`.
    let grade = match lie {
        Lie::Level => 0.0,
        Lie::Rolling => {
            let g = (at(LEVEL_HALF[0], 0.0) - at(-LEVEL_HALF[0], 0.0)) / (2.0 * LEVEL_HALF[0]);
            if g.abs() > GRADE_MAX {
                return false;
            }
            g
        }
    };
    let (nu, nv) = (
        (LEVEL_HALF[0] / 0.1).round() as i32,
        (LEVEL_HALF[1] / 0.1).round() as i32,
    );
    for i in -nu..=nu {
        for k in -nv..=nv {
            let u = 0.1 * i as f64;
            if (at(u, 0.1 * k as f64) - h0 - grade * u).abs() > LEVEL {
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
/// ahead. An entry line crossed brings that step up; a gate's line (or its other line,
/// `Step::alt`), a stop box's far line or a stop line crossed puts the next one up; the
/// lap's (`lap`) last step's line, its finish on its start line, only from the step before
/// it on, as a run counts it (`Run::update`; a lap's way round starts on that line).
/// (Spots tagged later than the truth are only left out; never earlier.)
pub fn tag_route(steps: &[Step], pts: &[[f64; 2]], start: usize, lap: bool) -> Vec<usize> {
    let mut tag = start;
    let mut out = Vec::with_capacity(pts.len());
    let n = steps.len();
    for (i, &q) in pts.iter().enumerate() {
        if i > 0 {
            let p = pts[i - 1];
            for (j, st) in steps.iter().enumerate().skip(tag) {
                if lap && j + 1 == n && tag + 2 < n {
                    continue;
                }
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
pub(crate) fn spots_of(pts: &[[f64; 2]], tags: &[usize], way: usize) -> Vec<Spot> {
    let mut s = 0.0;
    (0..pts.len())
        .map(|i| {
            if i > 0 {
                s += (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]);
            }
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
                way,
                s,
            }
        })
        .collect()
}

/// Which of a way's spots (`spots_of`, in order along it; `closed`: round) on rolling
/// ground lie where water would stand: more than `DIP` below the lower of
/// the highest ground along the way within `HOLLOW_RUN` behind it and the highest within
/// `HOLLOW_RUN` ahead (the ford's bed, the bottom of a dip of the way, a whoop's trough).
/// Along the way's own line, not straight on: round a bend a straight line leaves the
/// track for the windrows and the land.
fn hollows(ground: &dyn Terrain, spots: &[Spot], closed: bool) -> Vec<bool> {
    let n = spots.len();
    let mut hollow = vec![false; n];
    let h: Vec<f64> = (spots.iter())
        .map(|s| ground.height(s.p[0], s.p[1]))
        .collect();
    let mut run = 0.0;
    let mut k = 0;
    while k + 1 < n && run < HOLLOW_RUN {
        run += (spots[k + 1].p[0] - spots[k].p[0]).hypot(spots[k + 1].p[1] - spots[k].p[1]);
        k += 1;
    }
    for i in 0..n {
        let rim = |sign: isize| {
            (1..=k as isize)
                .filter_map(|j| {
                    let m = i as isize + sign * j;
                    if closed {
                        Some(h[m.rem_euclid(n as isize) as usize])
                    } else {
                        (0..n as isize).contains(&m).then(|| h[m as usize])
                    }
                })
                .fold(f64::MIN, f64::max)
        };
        hollow[i] = rim(-1).min(rim(1)) - h[i] > DIP;
    }
    // An open way's two end spots have ground on one side only (no rim on the other, so
    // never a hollow by the rule above): each is taken as the spot next to it.
    if !closed && n > 2 {
        hollow[0] = hollow[1];
        hollow[n - 1] = hollow[n - 2];
    }
    hollow
}

/// Points straight from each corner to the next, `step` apart at most (evenly between
/// them), the last corner left out.
pub(crate) fn every(corners: &[[f64; 2]], step: f64) -> Vec<[f64; 2]> {
    let mut path = Vec::new();
    for w in corners.windows(2) {
        let (a, b) = (w[0], w[1]);
        let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / step).ceil().max(1.0) as usize;
        path.extend((0..n).map(|i| {
            let f = i as f64 / n as f64;
            [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])]
        }));
    }
    path
}

/// What a place's ground gives a course read from its file: its ways' shapes by line
/// (`Course::ways`, `line_at`), their centre lines by key, a point a metre in the way of
/// travel, which the R key's ways of that key follow (`challenge_file::RWay`), and what
/// stands on it that R keeps clear of (`solids`: centre and radius; the file adds its gate's
/// posts and its own `keep_clear`). The loop's ways and solids (`circuit::place_ground`);
/// the yard's parked cars on its flat ground. They come from the ground's
/// code, on the lot and on its deck in the bricks.
#[derive(Clone, Debug, Default)]
pub struct PlaceGround {
    pub ways: Vec<(&'static str, Way)>,
    pub lines: Vec<(&'static str, Vec<[f64; 2]>)>,
    pub solids: Vec<([f64; 2], f64)>,
    /// The start gate's posts as they stand (the file's must be these).
    pub posts: Option<[[f64; 2]; 2]>,
}

/// The ground of the lot challenge `place` (`PlaceGround`).
pub fn place_ground(place: Place) -> PlaceGround {
    match place {
        Place::Circuit => crate::circuit::place_ground(Circuit::shared()),
        Place::Yard => PlaceGround {
            solids: (crate::test_yard::TestYard::shared().parked.iter())
                .map(|&(p, _)| (p, PARKED_R))
                .collect(),
            ..Default::default()
        },
        _ => PlaceGround::default(),
    }
}

/// The index of the point of `pts` nearest `q`.
pub(crate) fn nearest(pts: &[[f64; 2]], q: [f64; 2]) -> usize {
    let d = |p: &[f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
    (0..pts.len())
        .min_by(|&a, &b| d(&pts[a]).total_cmp(&d(&pts[b])))
        .unwrap_or(0)
}

/// The lot's challenges' courses (`challenges::Place::lot`, in the table's order), with
/// their cones' places in the lot's cone list: after the lot's own, each challenge's
/// after the one's before it (`Layout::parking_lot`; the circuit has none, the yard's
/// come right after the lot's).
pub fn courses(lot_cones: usize) -> Vec<Course> {
    let mut at = lot_cones;
    Place::lot()
        .map(|(_, c)| {
            let course = (c.course)(at);
            at += course.cones.len();
            course
        })
        .collect()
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
    /// Resets (the R key) while the clock ran.
    pub resets: u32,
    /// Resets on the coast road while the clock ran (back on the route).
    pub road_resets: u32,
}

impl Counts {
    /// The penalties these come to [s]: the one formula for them.
    pub fn seconds(&self) -> f64 {
        CONE_S * self.cones as f64
            + MISSED_S * self.missed as f64
            + OVER_S * self.over as f64
            + RESET_S * self.resets as f64
            + ROAD_RESET_S * self.road_resets as f64
    }

    /// No penalty at all.
    pub fn is_clean(&self) -> bool {
        *self == Counts::default()
    }

    pub fn add(&mut self, o: Counts) {
        self.cones += o.cones;
        self.missed += o.missed;
        self.over += o.over;
        self.resets += o.resets;
        self.road_resets += o.road_resets;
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
    /// A reset (the R key) while the clock ran.
    Reset,
    /// A reset on the coast road while the clock ran: back on the route.
    RoadReset,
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
            Penalty::Reset => Counts {
                resets: 1,
                ..Counts::default()
            },
            Penalty::RoadReset => Counts {
                road_resets: 1,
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
    /// A check passed in order (its line crossed): the step and the clock then, the time
    /// since the start plus the penalties so far [s] (the coast road's splits).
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
    /// Resets (the R key) while the clock ran.
    pub resets: u32,
    /// Resets on the coast road while the clock ran.
    pub road_resets: u32,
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
    /// Which stations the car came to in this lap or run (`Step::near`, `Step::alt_near`,
    /// or a check of it passed).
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
            resets: 0,
            road_resets: 0,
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
            resets: self.resets,
            road_resets: self.road_resets,
        }
    }

    /// Step `j`'s line (or its line across the Trial, `alt`) crossed, or its wide line:
    /// the car is at its station.
    fn reach(&mut self, course: &Course, j: usize) {
        self.entered[course.steps[j].station] = true;
    }

    /// Whether the car came to `station` in this lap or run.
    pub fn came_through(&self, station: usize) -> bool {
        self.entered[station]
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

    /// The car was put down elsewhere by the R key (`Course::safe_spot`): a penalty while
    /// the clock runs (its event, for the HUD's pop-up), and the move is not a path (no
    /// line counts as crossed by it). The run goes on.
    pub fn reset(&mut self) -> Option<Event> {
        self.last = None;
        (self.phase == Phase::Running).then(|| {
            self.resets += 1;
            Event::Penalty(Penalty::Reset)
        })
    }

    /// The car was put back on the route by the reset key on the coast road
    /// (`course_run`): `ROAD_RESET_S` while the clock runs (its event, for the HUD's
    /// pop-up), and the move is not a path (no line counts as crossed by it). The run
    /// goes on.
    pub fn road_reset(&mut self) -> Option<Event> {
        self.last = None;
        (self.phase == Phase::Running).then(|| {
            self.road_resets += 1;
            Event::Penalty(Penalty::RoadReset)
        })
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
        self.road_resets = 0;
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

    /// Stations behind the run that the car never came to (a shortcut past them,
    /// `came_through`): all their checks behind it.
    pub fn skipped(&self, course: &Course) -> u32 {
        let mut n = 0;
        let mut k = 0;
        while k < course.steps.len().min(self.step) {
            let st = course.steps[k].station;
            let mut j = k;
            while j < course.steps.len() && course.steps[j].station == st {
                j += 1;
            }
            n += (j <= self.step && !self.came_through(st)) as u32;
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
        match (&course.start, self.phase) {
            (_, Phase::Idle | Phase::Done) => {
                // Standing still in the box: ready (the start may be pressed).
                if course.in_start_box(o.pos) && o.speed < STOPPED {
                    self.phase = Phase::Ready;
                }
                return ev;
            }
            (_, Phase::Ready) => {
                if !course.in_start_box(o.pos) {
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
                } else if course.one_way {
                    // Driven away instead (the coast road's bounds are the whole scene):
                    // the start lapses, back to idle.
                    let b = &course.start_box;
                    let m = [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])];
                    if (o.pos[0] - m[0]).hypot(o.pos[1] - m[1]) > ARMED_REACH {
                        self.phase = Phase::Idle;
                    }
                }
                return ev;
            }
            (_, Phase::Running) => {}
        }
        // Came to a station: the next check's or any later one's (a car that ran wide
        // past one station and then past the next came to both, whichever line the
        // run waits at), by its wide line or its wide line across the Trial.
        if let Some(cur) = course.steps.get(self.step) {
            for (j, st) in course.steps.iter().enumerate().skip(self.step) {
                if st.station < cur.station {
                    continue;
                }
                let x = |l: &[[f64; 2]; 2]| crosses(last.pos, o.pos, l[0], l[1]);
                if st.near.is_some_and(|l| x(&l)) || st.alt_near.is_some_and(|l| x(&l)) {
                    self.reach(course, j);
                }
            }
        }
        // A later check's line (or entry) crossed first: the ones before it are missed.
        // (The finish line of a lap only from the last station on, or once the car came
        // to it (its line passed wide): it is the start line, just crossed.)
        let n = course.steps.len();
        let last_station = course.steps[n - 1].station - 1;
        let at_last = course.steps[self.step.min(n - 1)].station >= last_station
            || self.entered[last_station];
        for j in self.step + 1..n {
            let line = match (&course.steps[j].entry, &course.steps[j].check) {
                (Some(e), _) => Some(*e),
                (None, Check::Gate { a, b }) if !course.laps || j + 1 < n || at_last => {
                    Some([*a, *b])
                }
                _ => None,
            };
            let main = line.and_then(|l| line_at(course, last.pos, o.pos, l[0], l[1]));
            // (A later check's line across the Trial: as its own.)
            let at = main.or_else(|| {
                let l = course.steps[j].alt?;
                line_at(course, last.pos, o.pos, l[0], l[1])
            });
            if line.is_some() {
                if let Some(f) = at {
                    // (A one-way course, the coast road, has no seconds for a missed
                    // split: one missed makes its run no record, `skipped`.)
                    if !course.one_way {
                        let k = (j - self.step) as u32;
                        self.missed += k;
                        ev.push(Event::Penalty(Penalty::Missed(k)));
                    }
                    // At that station now (through its entry, or its gate).
                    self.reach(course, j);
                    // Through a gate: that one is passed too.
                    let through = course.steps[j].entry.is_none();
                    let t = time_at(&last, &o, f);
                    // The last one missed (no split), then on.
                    self.step = j - 1;
                    self.advance(course, None, &mut ev);
                    if through {
                        ev.push(Event::Passed {
                            step: j,
                            time: t - self.t0 + self.penalties(),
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
            Check::Gate { a, b } => line_at(course, last.pos, o.pos, *a, *b)
                .or_else(|| {
                    let l = step.alt?;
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
            self.reach(course, self.step);
            ev.push(Event::Passed {
                step: self.step,
                time: t - self.t0 + self.penalties(),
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
                row["resets"] = n.resets.into();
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
    /// `furthest`; no counts unless cones, missed and over are there; `resets` missing:
    /// 0), and the row and the others stay; names are cleaned as the prompt cleans them (`name_prompt::clean_name`);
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
                    // (`resets` came later: none in an older file.)
                    (Some(cones), Some(missed), Some(over)) => Some(Counts {
                        cones,
                        missed,
                        over,
                        resets: count(&v["resets"]).unwrap_or(0),
                        // (The coast road's: kept with its records, `road_records`.)
                        road_resets: 0,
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
                // (Under a key the car had earlier, beside today's: the better run, the furthest of both.)
                let held = b.rows.entry((p.clone(), crate::cars::key_today(c).to_string())).or_default();
                let furthest = held.furthest.max(row.furthest);
                if held.total.is_none() || row.total.is_some_and(|t| held.total.is_some_and(|h| t < h)) {
                    *held = row;
                }
                held.furthest = furthest;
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
pub(crate) use tests::{lap_seen, yard_seen};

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
        /// Every observation fed.
        seen: Vec<Obs>,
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
                seen: Vec::new(),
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
            self.seen.push(o);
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
        let course = Box::leak(Box::new(Course::lot(crate::challenges::Place::Yard, 0)));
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

    /// What the yard's scripted clean run sees, from standing in the start box to standing in
    /// the parking bay (for `course_run`'s tests, which put a car along it).
    pub(crate) fn yard_seen() -> Vec<Obs> {
        yard_run(Faults::default()).0.seen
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
        let course = Course::lot(crate::challenges::Place::Circuit, 0);
        let s0 = &c.stations[0];
        let (m0, f0) = (mid(s0.a, s0.b), dir(crate::challenges::lot_start("circuit").unwrap().1));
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
        let course = Course::lot(crate::challenges::Place::Circuit, 0);
        let b = course.start_box;
        // (The loop's box: 6 m by 6 m on the home straight, `circuit.json`.)
        assert_eq!(b, [125.0, 131.0, -8.0, -2.0]);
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
        circuit_lap(&mut d, c, &[]);
        assert_eq!(d.run.lap, 1);
        assert_eq!(d.run.phase, Phase::Running);
        assert_eq!(d.run.entrant.as_ref().unwrap().name.as_deref(), Some("Ben"));
    }

    #[test]
    fn the_yard_box_needs_arming() {
        let y = TestYard::shared();
        let course = Course::lot(crate::challenges::Place::Yard, 0);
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
        let course = Course::lot(crate::challenges::Place::Yard, 0);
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

    /// A station's line: its middle and the way along there (square to the line, from
    /// its left end `a` to its right end `b`).
    fn across(s: &crate::circuit::Station) -> ([f64; 2], [f64; 2]) {
        let l = (s.b[0] - s.a[0]).hypot(s.b[1] - s.a[1]);
        (
            mid(s.a, s.b),
            [(s.b[1] - s.a[1]) / l, -(s.b[0] - s.a[0]) / l],
        )
    }

    /// From where the car is, once round the lap's centre line (`circuit::Route`) and
    /// over the start line; `wide`: past those stations' lines that far [m] beyond their
    /// right end (the way moved out over the 10 m before and after them, out all the way
    /// within 6 m of the line).
    fn circuit_lap(d: &mut Drive, c: &Circuit, wide: &[(&str, f64)]) {
        lap_until(d, c, wide, c.length);
        let (m0, f0) = across(&c.stations[0]);
        d.go(add(m0, f0, 3.0), false);
    }

    /// As `circuit_lap`, up to `upto` m along the lap.
    fn lap_until(d: &mut Drive, c: &Circuit, wide: &[(&str, f64)], upto: f64) {
        let main = &c.routes[0].pts;
        let ds = c.length / main.len() as f64;
        let near = |q: [f64; 2]| {
            let e = |p: &[f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
            (0..main.len())
                .min_by(|&a, &b| e(&main[a]).total_cmp(&e(&main[b])))
                .unwrap()
        };
        for k in near(d.p) + 1..main.len() {
            let sk = k as f64 * ds;
            if sk > upto {
                break;
            }
            let (a, b) = (main[k - 1], main[k]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            let right = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
            let mut out = 0.0f64;
            for &(key, beyond) in wide {
                let st = c.stations.iter().find(|s| s.key == key).unwrap();
                let half = 0.5 * (st.b[0] - st.a[0]).hypot(st.b[1] - st.a[1]);
                let w = 1.0 - ((sk - st.s).abs() - 6.0).clamp(0.0, 10.0) / 10.0;
                out = out.max(w * (half + beyond));
            }
            d.go(add(main[k], right, out), false);
        }
    }

    /// Over the start line onto a lap, armed: the drive, the run going.
    fn circuit_start<'a>(course: &'a Course, c: &Circuit) -> Drive<'a> {
        let (m0, f0) = across(&c.stations[0]);
        let mut d = Drive::new_armed(course, add(m0, f0, -6.0), f0);
        assert_eq!(d.run.phase, Phase::Armed);
        d.go(add(m0, f0, 3.0), false);
        assert_eq!(d.run.phase, Phase::Running);
        d
    }

    /// What a scripted clean lap of the loop sees, from 6 m before the line to 3 m past it (as
    /// `yard_seen`).
    pub(crate) fn lap_seen() -> Vec<Obs> {
        let c = Circuit::new();
        let course = Course::lot(crate::challenges::Place::Circuit, 0);
        let mut d = circuit_start(&course, &c);
        circuit_lap(&mut d, &c, &[]);
        d.seen
    }

    #[test]
    fn circuit_scripted_laps() {
        let c = Circuit::new();
        let course = Course::lot(crate::challenges::Place::Circuit, 0);
        let mut d = circuit_start(&course, &c);
        let t0 = d.run.t0;
        circuit_lap(&mut d, &c, &[]);
        let f = d.finished();
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].1, 0.0, "clean lap");
        assert_eq!(f[0].2, 0);
        assert_eq!(d.run.lap, 1);
        assert_eq!(d.run.furthest, course.stations.len() - 1);
        // The lap's time: from crossing the line to crossing it again (within a step).
        let want = d.run.t0 - t0;
        assert!((f[0].0 - want).abs() < 1e-9);
        // A flying lap with a station's line passed wide.
        circuit_lap(&mut d, &c, &[("bowl", 2.0)]);
        let f = d.finished();
        assert_eq!(f.len(), 2);
        assert_eq!(f[1].1, MISSED_S);
        assert_eq!(f[1].2, 0, "a line passed wide: a penalty, still a time");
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
                over: 1,
                resets: 0,
                road_resets: 0,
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
                over: 2,
                resets: 0,
                road_resets: 0,
            }
        );
        assert_eq!(c.seconds(), 2.0 * pen);
        assert_eq!(Penalty::Missed(3).seconds(), 3.0 * MISSED_S);
    }

    #[test]
    fn the_clock_is_the_total() {
        let c = Course::lot(Place::Yard, 0);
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
                over: 0,
                resets: 0,
                road_resets: 0,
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
        let course = Course::lot(crate::challenges::Place::Circuit, 0);
        let n = course.steps.len();
        let s0 = &c.stations[0];
        let f0 = dir(crate::challenges::lot_start("circuit").unwrap().1);
        let m0 = mid(s0.a, s0.b);
        let mut d = Drive::new_armed(&course, add(m0, f0, -6.0), f0);
        assert!(d.run.last_splits.is_empty(), "no lap yet");
        d.go(add(m0, f0, 3.0), false);
        assert_eq!(d.run.splits, vec![None; n], "a lap just begun");
        circuit_lap(&mut d, &c, &[]);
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
        // A lap with the bowl's line passed wide (the splits carry the penalties so far).
        circuit_lap(&mut d, &c, &[("bowl", 2.0)]);
        let f = d.finished();
        assert_eq!(f.len(), 2);
        assert_eq!(f[1].1, MISSED_S);
        let s = &d.run.last_splits;
        assert_eq!(s.len(), n);
        let missed: Vec<usize> = (0..n).filter(|&k| s[k].is_none()).collect();
        assert_eq!(missed.len(), 1, "one step missed: {s:?}");
        // It is the bowl's line.
        let k = missed[0];
        let bowl = c.stations.iter().position(|st| st.key == "bowl").unwrap();
        assert_eq!(course.steps[k].station, bowl);
        let got: Vec<f64> = s.iter().flatten().copied().collect();
        assert!(got.windows(2).all(|w| w[1] > w[0]), "{s:?}");
        // The split after it carries the miss.
        let after = s[k + 1].unwrap();
        assert!(after - s[k - 1].unwrap() >= MISSED_S, "{s:?}");
        assert!((s[n - 1].unwrap() - (f[1].0 + f[1].1)).abs() < 1e-9);
    }

    /// Wide past stations' lines (3 m beyond their end): one, every adjacent pair, three
    /// in a row, each a missed check and still a time. Round a station (12 m out): no
    /// time.
    #[test]
    fn a_wide_line_past_a_station_is_a_penalty_not_no_time() {
        let c = Circuit::new();
        let course = Course::lot(crate::challenges::Place::Circuit, 0);
        let keys: Vec<&str> = c.stations.iter().skip(1).map(|s| s.key).collect();
        let lap = |wide: &[(&str, f64)]| {
            let mut d = circuit_start(&course, &c);
            circuit_lap(&mut d, &c, wide);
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
        for key in &keys {
            let ((_, _, skipped), _) = lap(&[(key, 12.0)]);
            assert_eq!(skipped, 1, "{key}: driven round, no time");
        }
    }

    /// How far a station's line, and the knoll's line across the Trial, count: the run
    /// waiting at the knoll, one crossing at `w` from the line's middle (+ towards its b
    /// end), either way over it (the one along the way counts): (came to the station,
    /// passed its line).
    #[test]
    fn the_knolls_lines_are_pinned() {
        let c = Circuit::new();
        let course = Course::lot(crate::challenges::Place::Circuit, 0);
        let i = c.stations.iter().position(|s| s.key == "knoll").unwrap();
        let j = course.steps.iter().position(|s| s.station == i).unwrap();
        let over = |l: [[f64; 2]; 2], w: f64| {
            let n = (l[1][0] - l[0][0]).hypot(l[1][1] - l[0][1]);
            let u = [(l[1][0] - l[0][0]) / n, (l[1][1] - l[0][1]) / n];
            let p = add(mid(l[0], l[1]), u, w);
            let f = [u[1], -u[0]];
            let r = |sgn: f64| {
                let mut d = Drive::new(&course, add(p, f, -3.0 * sgn), [sgn * f[0], sgn * f[1]]);
                d.run.phase = Phase::Running;
                d.run.step = j;
                d.go(add(p, f, 3.0 * sgn), false);
                (d.run.entered[i], d.run.step > j)
            };
            let (a, b) = (r(1.0), r(-1.0));
            if a.0 || a.1 {
                a
            } else {
                b
            }
        };
        let s = &c.stations[i];
        let alt = s.alt.expect("the knoll's line across the Trial");
        for (name, l, reach) in [("lap", [s.a, s.b], s.reach), ("Trial", alt, s.alt_reach)] {
            let h = 0.5 * (l[1][0] - l[0][0]).hypot(l[1][1] - l[0][1]);
            assert_eq!(over(l, 0.0), (true, true), "{name}: over it");
            for (side, r) in [(-1.0, reach[0]), (1.0, reach[1])] {
                assert_eq!(r, NEAR, "{name}");
                assert_eq!(over(l, side * (h + r - 0.5)), (true, false), "{name}: wide");
                assert_eq!(
                    over(l, side * (h + r + 0.5)),
                    (false, false),
                    "{name}: round"
                );
            }
        }
        // No other station has a line across the Trial.
        assert_eq!(c.stations.iter().filter(|s| s.alt.is_some()).count(), 1);
    }

    /// The hill start's stop counts only with the nose between the painted line's ends:
    /// not beside the ramp.
    #[test]
    fn the_hill_start_stop_is_on_the_ramp() {
        let y = TestYard::new();
        let course = Course::lot(crate::challenges::Place::Yard, 0);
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
        let course = Course::lot(crate::challenges::Place::Circuit, 0);
        let s0 = &c.stations[0];
        let f0 = dir(crate::challenges::lot_start("circuit").unwrap().1);
        let m0 = mid(s0.a, s0.b);
        // One long frame over the line: the start at the crossing, not at the frame.
        let mut d = Drive::new_armed(&course, add(m0, f0, -1.0), f0);
        d.t += 1.0;
        d.p = add(m0, f0, 3.0);
        d.feed(V);
        assert_eq!(d.run.phase, Phase::Running);
        assert!((d.run.t0 - 0.25).abs() < 1e-9, "t0 {}", d.run.t0);
    }

    /// The reviewer's shortcut: over the line, turned round, across the land over the
    /// last station's line and back over the finish.
    #[test]
    fn a_shortcut_lap_is_no_time() {
        let c = Circuit::new();
        let course = Course::lot(crate::challenges::Place::Circuit, 0);
        let (m0, f0) = across(&c.stations[0]);
        let mut d = circuit_start(&course, &c);
        let (ml, fl) = across(c.stations.last().unwrap());
        d.path(&[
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
            "all missed but the last"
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
        b.note_finish(Place::Circuit, "scheggia", &f, d.run.furthest);
        assert_eq!(
            b.get(Place::Circuit, "scheggia"),
            Best::default(),
            "never a best"
        );
        assert_eq!(d.run.last_lap.map(|l| l.1), Some(skipped), "shown as such");
    }

    #[test]
    fn a_shortcut_run_in_the_yard_is_no_time() {
        let y = TestYard::new();
        let course = Course::lot(crate::challenges::Place::Yard, 0);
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
        b.note_finish(Place::Yard, "scheggia", &run, 0);
        assert_eq!(b.get(Place::Yard, "scheggia").total, None);
    }

    #[test]
    fn circuit_how_far_you_got() {
        let c = Circuit::new();
        let course = Course::lot(crate::challenges::Place::Circuit, 0);
        let mut d = circuit_start(&course, &c);
        // Up to the hilltop's line, not over it.
        let top = c.stations.iter().find(|s| s.key == "hilltop").unwrap();
        lap_until(&mut d, &c, &[], top.s - 3.0);
        let reached = &course.stations[d.run.furthest];
        assert_eq!(reached, "CLIMB");
        assert!(d.finished().is_empty());
        // Kept in the bests, with no time.
        let mut b = Bests::default();
        assert!(b.note_reached(Place::Circuit, "piera", d.run.furthest));
        assert!(
            !b.note_reached(Place::Circuit, "piera", 1),
            "not further"
        );
        let row = b.get(Place::Circuit, "piera");
        assert_eq!((row.total, row.furthest), (None, d.run.furthest));
    }

    /// A lap by the Trial: off the lap at its fork, along the Trial over the knoll and
    /// back onto the lap at its join. The knoll counts by its line across the Trial:
    /// nothing missed, a time.
    #[test]
    fn a_lap_by_the_trial_misses_nothing() {
        let c = Circuit::new();
        let course = Course::lot(crate::challenges::Place::Circuit, 0);
        let (main, trial) = (&c.routes[0].pts, &c.routes[1].pts);
        let near = |pts: &[[f64; 2]], q: [f64; 2]| {
            let d = |p: &[f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
            (0..pts.len())
                .min_by(|&a, &b| d(&pts[a]).total_cmp(&d(&pts[b])))
                .unwrap()
        };
        let (fork, join) = (near(main, trial[0]), near(main, *trial.last().unwrap()));
        assert!(fork < join);
        let mut d = circuit_start(&course, &c);
        let from = near(main, d.p);
        d.path(&main[from + 1..fork]);
        d.path(trial);
        d.path(&main[join + 1..]);
        let (m0, f0) = across(&c.stations[0]);
        d.go(add(m0, f0, 3.0), false);
        let f = d.finished();
        assert_eq!(f.len(), 1, "the lap ends");
        assert_eq!((f[0].1, f[0].2), (0.0, 0), "nothing missed");
        assert_eq!(d.run.furthest, course.stations.len() - 1);
    }

    #[test]
    fn time_going_back_ends_the_run() {
        let c = Circuit::new();
        let course = Course::lot(crate::challenges::Place::Circuit, 0);
        let s0 = &c.stations[0];
        let f0 = dir(crate::challenges::lot_start("circuit").unwrap().1);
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
                resets: 0,
                road_resets: 0,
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
            "piera",
            &fin(107.3, "Anna", "2026-12-17"),
            9
        ));
        assert!(!b.note_finish(Place::Yard, "piera", &fin(110.0, "Ben", "2026-12-18"), 9));
        let r = Bests::from_json(&b.to_json());
        assert_eq!(r, b);
        let row = r.get(Place::Yard, "piera");
        assert_eq!(row.total, Some(107.3));
        assert_eq!(row.driving, Some(104.3));
        assert_eq!(
            row.counts,
            Some(Counts {
                cones: 0,
                missed: 0,
                over: 1,
                resets: 0,
                road_resets: 0,
            })
        );
        assert_eq!(row.name.as_deref(), Some("Anna"));
        assert_eq!(row.date.as_deref(), Some("2026-12-17"));
        // A shortcut is no time.
        let mut s = fin(90.0, "Cy", "2026-12-18");
        s.skipped = 1;
        assert!(!b.note_finish(Place::Yard, "piera", &s, 9));
        assert_eq!(b.get(Place::Yard, "piera").total, Some(107.3));
        // Faster: the whole row is the new run's.
        assert!(b.note_finish(Place::Yard, "piera", &fin(100.0, "Ben", "2026-12-18"), 4));
        let row = b.get(Place::Yard, "piera");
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
        b.note_reached(Place::Circuit, "camoscio", 4);
        b.save(&path).unwrap();
        let back = Bests::load(&path);
        assert_eq!(back, b);
        assert_eq!(back.get(Place::Circuit, "camoscio").furthest, 4);
        assert_eq!(back.get(Place::Circuit, "scheggia"), Best::default());
        // An old file on disk loads.
        std::fs::write(
            &path,
            r#"{"yard": {"scheggia": {"best_s": 90.5, "furthest": 9}}}"#,
        )
        .unwrap();
        let old = Bests::load(&path);
        assert_eq!(old.get(Place::Yard, "scheggia").total, Some(90.5));
        assert_eq!(old.get(Place::Yard, "scheggia").name, None);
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
            r#"{"yard": {"piera": {"best_s": 107.3, "furthest": 9}}, "circuit": {"scheggia": {"best_s": null, "furthest": 4}}}"#,
        );
        let row = b.get(Place::Yard, "piera");
        assert_eq!((row.total, row.furthest), (Some(107.3), 9));
        assert_eq!(
            (row.name.clone(), row.date.clone(), row.driving, row.counts),
            (None, None, None, None)
        );
        assert_eq!(b.get(Place::Circuit, "scheggia").furthest, 4);
        assert_eq!(b.get(Place::Circuit, "scheggia").total, None);
    }

    #[test]
    fn bests_survive_wrong_types() {
        let b = Bests::from_json(
            r#"{"yard": {"piera": {"best_s": "fast", "name": 7, "date": [], "furthest": "x"}, "berta": {"best_s": 120.0}}, "version": 2}"#,
        );
        assert_eq!(b.get(Place::Yard, "piera"), Best::default());
        assert_eq!(b.get(Place::Yard, "berta").total, Some(120.0));
        // Counts with one field of the wrong type: no counts, the rest kept.
        let b = Bests::from_json(
            r#"{"yard": {"berta": {"best_s": 120.0, "driving_s": 100.0, "cones": 1, "missed": "2", "over": 0, "name": "Anna"}}}"#,
        );
        let row = b.get(Place::Yard, "berta");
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
            "berta",
            &fin(100.0, "Zoë \"Z\" \\", "2026-12-17"),
            0,
        );
        assert_eq!(Bests::from_json(&b.to_json()), b);
        assert_eq!(
            b.get(Place::Yard, "berta").name.as_deref(),
            Some("Zoë \"Z\" \\")
        );
    }

    #[test]
    fn the_record_is_the_best_of_the_cars() {
        let mut b = Bests::default();
        b.note_finish(
            Place::Yard,
            "piera",
            &fin(107.3, "Anna", "2026-12-17"),
            9,
        );
        b.note_finish(
            Place::Yard,
            "camoscio",
            &fin(99.0, "Anna", "2026-12-12"),
            9,
        );
        b.note_reached(Place::Yard, "berta", 3);
        let (car, row) = b.record(Place::Yard).unwrap();
        assert_eq!((car.as_str(), row.total), ("camoscio", Some(99.0)));
        assert!(b.record(Place::Circuit).is_none());
        // Equal totals: the earlier date, then the car key.
        b.note_finish(Place::Yard, "berta", &fin(99.0, "Ben", "2026-12-10"), 9);
        assert_eq!(b.record(Place::Yard).unwrap().0, "berta");
        b.note_finish(Place::Yard, "paciosa", &fin(99.0, "Cy", "2026-12-10"), 9);
        assert_eq!(b.record(Place::Yard).unwrap().0, "berta");
    }

    #[test]
    fn names_from_a_hand_edited_file_are_cleaned() {
        // As the prompt cleans a typed name: one line, single spaces, `NAME_MAX` at most.
        let b = Bests::from_json(
            r#"{"yard": {"berta": {"best_s": 120.0, "name": "  An\nna   Maria Theresa Walburga Amalia Christina "}, "paciosa": {"best_s": 121.0, "name": " \t "}}}"#,
        );
        let name = b.get(Place::Yard, "berta").name.unwrap();
        assert_eq!(
            Some(name.clone()),
            crate::name_prompt::clean_name("Anna   Maria Theresa Walburga Amalia Christina")
        );
        assert!(name.chars().count() <= crate::name_prompt::NAME_MAX);
        assert!(name.starts_with("Anna Maria"));
        // Nothing left: no name.
        assert_eq!(b.get(Place::Yard, "paciosa").name, None);
    }

    #[test]
    fn a_tie_in_tenths_keeps_the_holder() {
        // 107.26 s reads 1:47.3, as 107.34 s does: the verdict calls it a tie ("+0.0 s
        // off"), so the row keeps its holder, name and date.
        let mut b = Bests::default();
        b.note_finish(
            Place::Yard,
            "piera",
            &fin(107.34, "Anna", "2026-12-17"),
            9,
        );
        assert!(!b.note_finish(
            Place::Yard,
            "piera",
            &fin(107.26, "Ben", "2026-12-18"),
            9
        ));
        let row = b.get(Place::Yard, "piera");
        assert_eq!(
            (row.total, row.name.as_deref(), row.date.as_deref()),
            (Some(107.34), Some("Anna"), Some("2026-12-17"))
        );
        // The record: another car at the same tenth, later, is no new record holder.
        b.note_finish(Place::Yard, "berta", &fin(107.26, "Cy", "2026-12-18"), 9);
        let (car, rec) = b.record(Place::Yard).unwrap();
        assert_eq!(
            (car.as_str(), rec.name.as_deref()),
            ("piera", Some("Anna"))
        );
        // A full tenth faster replaces both.
        assert!(b.note_finish(Place::Yard, "piera", &fin(107.2, "Ben", "2026-12-18"), 9));
        assert_eq!(b.get(Place::Yard, "piera").name.as_deref(), Some("Ben"));
        b.note_finish(Place::Yard, "berta", &fin(107.1, "Cy", "2026-12-18"), 9);
        assert_eq!(b.record(Place::Yard).unwrap().0, "berta");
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

    /// A ground made of a height and a soil depth at each (x, z) (none: firm).
    struct Land<H, S>(H, S);

    impl<H, S> Terrain for Land<H, S>
    where
        H: Fn(f64, f64) -> f64 + Send + Sync,
        S: Fn(f64, f64) -> Option<f64> + Send + Sync,
    {
        fn height(&self, x: f64, z: f64) -> f64 {
            self.0(x, z)
        }
        fn ground_near(&self, x: f64, z: f64, _y: f64) -> m7_physics::Ground {
            match self.1(x, z) {
                Some(d) => {
                    m7_physics::Ground::loose(0.3, m7_physics::SoilKind::Mud.soil().with_depth(d))
                }
                None => m7_physics::Ground::rigid(1.0),
            }
        }
    }

    const FIRM: fn(f64, f64) -> Option<f64> = |_, _| None;
    const LEVEL_LAND: fn(f64, f64) -> f64 = |_, _| 0.0;

    /// The ground R puts a car on: firm under all of the car, level or on a grade the
    /// handbrake holds, no step near.
    #[test]
    fn firm_and_level_by_the_ground() {
        let at = [10.0, -4.0];
        let ok = |g: &dyn Terrain, lie| firm_and_level(g, at, 0.0, lie);
        let both = |g: &dyn Terrain| (ok(g, Lie::Level), ok(g, Lie::Rolling));
        assert_eq!(both(&Land(LEVEL_LAND, FIRM)), (true, true));
        // Soft ground under the front wheels only; as deep as `FIRM_DEPTH` is firm.
        let soft = |depth: f64| {
            Land(LEVEL_LAND, move |x: f64, _: f64| {
                (x > 12.0).then_some(depth)
            })
        };
        assert_eq!(both(&soft(FIRM_DEPTH + 0.01)), (false, false));
        assert_eq!(both(&soft(FIRM_DEPTH)), (true, true));
        // Soft ground just past the car's nose.
        let past = Land(LEVEL_LAND, |x: f64, _: f64| {
            (x > 10.0 + LEVEL_HALF[0] + 0.01).then_some(0.3)
        });
        assert_eq!(both(&past), (true, true));
        // A steady grade along the car, up and down: on rolling ground up to `GRADE_MAX`.
        for g in [0.09, -0.09] {
            assert_eq!(
                both(&Land(move |x: f64, _: f64| g * (x - 10.0), FIRM)),
                (false, true)
            );
        }
        for g in [0.11, -0.11] {
            assert!(!ok(&Land(move |x: f64, _: f64| g * x, FIRM), Lie::Rolling));
        }
        // A slope across the car: more than `LEVEL` over its half width.
        assert!(!ok(
            &Land(|_: f64, z: f64| 0.14 * (z + 4.0), FIRM),
            Lie::Rolling
        ));
        assert!(ok(
            &Land(|_: f64, z: f64| 0.10 * (z + 4.0), FIRM),
            Lie::Rolling
        ));
        // Facing another way (yaw turns +X towards -Z): soft ground ahead of the car and
        // not behind it, a grade along its heading and none across.
        let yaw = 0.5 * PI;
        for (z, firm) in [(-4.0 - 2.0, false), (-4.0 - 3.0, true)] {
            let g = Land(LEVEL_LAND, move |_: f64, w: f64| (w < z).then_some(0.3));
            assert_eq!(
                firm_and_level(&g, at, yaw, Lie::Rolling),
                firm,
                "soft from {z}"
            );
        }
        let hill = Land(|_: f64, z: f64| 0.09 * z, FIRM);
        assert!(firm_and_level(&hill, at, yaw, Lie::Rolling));
        let steep = Land(|_: f64, z: f64| 0.11 * z, FIRM);
        assert!(!firm_and_level(&steep, at, yaw, Lie::Rolling));
        // A kerb 4 m ahead, and one past `STEP_RUN`.
        let kerb = |x0: f64| Land(move |x: f64, _: f64| if x > x0 { 0.1 } else { 0.0 }, FIRM);
        assert_eq!(both(&kerb(14.0)), (false, false));
        assert_eq!(both(&kerb(10.0 + STEP_RUN + 0.2)), (true, true));
        // Below a level place's own level.
        let low = Land(|_: f64, _: f64| -DIP - 0.01, FIRM);
        assert_eq!(both(&low), (false, true));
    }

    /// Where water would stand along a way: in a dip with a rim on both sides, not on a
    /// slope, a rise, or a step down with no far rim.
    #[test]
    fn hollows_by_the_ground() {
        let pts: Vec<[f64; 2]> = (0..=60).map(|i| [i as f64, 0.0]).collect();
        let spots = spots_of(&pts, &[0; 61], 0);
        // 0.4 m deep, 7 m either way of x = 30.
        let dip = |x: f64, _: f64| -0.4 * (1.0 - ((x - 30.0) / 7.0).powi(2)).max(0.0);
        let h = hollows(&Land(dip, FIRM), &spots, false);
        for (i, &h) in h.iter().enumerate() {
            assert_eq!(h, -dip(i as f64, 0.0) > DIP, "at {i} m");
        }
        assert_eq!(h.iter().filter(|h| **h).count(), 13);
        for land in [
            (|x, _| 0.08 * x) as fn(f64, f64) -> f64,
            |x, _| -0.1 * (x - 30.0f64).abs(),
            |x, _| if x > 30.0 { -0.5 } else { 0.0 },
        ] {
            assert!(!hollows(&Land(land, FIRM), &spots, false).contains(&true));
        }
        // The last spot has no far rim of its own: it is as the one before it.
        let end = |x: f64, _: f64| if (56.5..59.5).contains(&x) { -0.3 } else { 0.0 };
        let h = hollows(&Land(end, FIRM), &spots, false);
        assert!(h[59] && h[60] && !h[0]);
        // A way that comes round: a dip across its first and last point.
        let ring: Vec<[f64; 2]> = (0..80)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / 80.0;
                [13.0 * a.cos(), 13.0 * a.sin()]
            })
            .collect();
        let spots = spots_of(&ring, &[0; 80], 0);
        let dip = |x: f64, _: f64| if x > 12.0 { -0.3 } else { 0.0 };
        let closed = hollows(&Land(dip, FIRM), &spots, true);
        assert!(closed[0] && closed[1] && closed[79] && !closed[40]);
        assert!(!hollows(&Land(dip, FIRM), &spots, false)[1], "one rim only");
    }

    /// The line a car is on, by the ways' widths.
    #[test]
    fn line_at_by_the_ways() {
        let c = Circuit::new();
        let course = Course::lot(crate::challenges::Place::Circuit, 0);
        let (lap, trial) = (&c.geo.ways[0], &c.geo.ways[1]);
        // Every 20 m: to the track's edge, on a berm's crest, not beyond its foot.
        let mut berms = 0;
        for s in (0..lap.len as usize).step_by(20).map(|s| s as f64) {
            let side = lap.at(s).side;
            let ends = |out: f64| lap.across(s, out);
            for k in 0..2 {
                let berm = side[k].berm > 0.5;
                berms += usize::from(berm);
                let (verge, row_w) = (side[k].verge, side[k].row_w);
                let crest = if berm { Some("A") } else { None };
                for (out, want) in [
                    (-0.2, Some("A")),
                    (verge + 0.5 * row_w, crest),
                    (verge + row_w + 0.3, None),
                ] {
                    let q = ends(out)[k];
                    // (Not where the Trial or the gate's way joins: that one is nearer.)
                    let other = |w: &Way| w.past_edge(q).is_some_and(|(u, _)| u < out);
                    if !c.geo.ways[1..].iter().any(other) {
                        assert_eq!(course.line_at(q), want, "{s} m, {q:?}");
                    }
                }
            }
        }
        assert!(berms > 3, "{berms} berms met");
        // Where the Trial leaves the lap, both under the car: the one it is further within.
        let both = (0..trial.len as usize)
            .map(|s| trial.at(s as f64).p)
            .filter(|&p| lap.past_edge(p).is_some_and(|(u, _)| u < 0.0))
            .map(|p| {
                let lap_first = lap.past_edge(p) < trial.past_edge(p);
                let want = if lap_first { "A" } else { "trial" };
                assert_eq!(course.line_at(p), Some(want), "{p:?}");
                lap_first
            })
            .collect::<Vec<_>>();
        assert!(both.contains(&true) && both.contains(&false));
        // On the way in from the gate, clear of the lap: the lap's.
        let gate = &c.geo.ways[2];
        let p = (gate.pts.iter().map(|p| p.p))
            .find(|&p| lap.past_edge(p).is_none_or(|(u, _)| u > 2.0))
            .unwrap();
        assert_eq!(course.line_at(p), Some("A"), "{p:?}");
        // Over the knoll, away from the lap.
        let top = trial.along([230.0, -62.0]);
        assert_eq!(course.line_at(trial.at(top).p), Some("trial"));
        assert_eq!(course.line_at(trial.across(top, 0.1)[0]), None);
        // The infield.
        assert_eq!(course.line_at([240.0, 60.0]), None);
    }

    /// R on the loop: beside the car on good ground, back along its own way out of soft
    /// ground, a hollow or a steep place, never past a line still ahead, never on a cone,
    /// and nowhere when there is no good ground.
    #[test]
    fn safe_spot_by_the_ground() {
        let c = Circuit::new();
        let course = Course::lot(crate::challenges::Place::Circuit, 0);
        let lap = &c.geo.ways[0];
        let d = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
        let level = Land(LEVEL_LAND, FIRM);
        let s0 = 300.0;
        let car = lap.at(s0).p;
        let back = |p: [f64; 2]| s0 - lap.along(p);
        // Beside it, facing along the way.
        let (p, yaw, _) = course.safe_spot(&level, car, None, &[], None).unwrap();
        assert!(d(p, car) <= 1.0, "{p:?} from {car:?}");
        let t = lap.at(lap.along(p)).t;
        assert!(yaw.cos() * t[0] - yaw.sin() * t[1] > 0.99);
        // In a bog 8 m round the car: back out of it, the whole car clear.
        let bog = Land(LEVEL_LAND, |x: f64, z: f64| {
            (d([x, z], car) < 8.0).then_some(0.3)
        });
        let (p, ..) = course.safe_spot(&bog, car, None, &[], None).unwrap();
        assert!((8.0..14.0).contains(&back(p)), "{} m back", back(p));
        // In a dip as deep and wide.
        let dip = Land(
            |x: f64, z: f64| -0.4 * (1.0 - (d([x, z], car) / 8.0).powi(2)).max(0.0),
            FIRM,
        );
        let (p, ..) = course.safe_spot(&dip, car, None, &[], None).unwrap();
        assert!((6.0..14.0).contains(&back(p)), "{} m back", back(p));
        // A cone on the good spot.
        let (p, ..) = course.safe_spot(&level, car, None, &[car], None).unwrap();
        assert!((RESET_CLEAR..RESET_CLEAR + 1.5).contains(&d(p, car)));
        // Past the first station's line with the run still waiting for it: not past it.
        let ford = c.stations[1].s;
        let past = lap.at(ford + 5.0).p;
        let (p, ..) = course.safe_spot(&level, past, Some(0), &[], None).unwrap();
        let at = lap.along(p);
        assert!(
            (ford - 1.5..=ford).contains(&at),
            "at {at}, the line at {ford}"
        );
        // Off the track: the line it was last on.
        // (On the infield, nearer the lap: with nothing known, back to that.)
        let off = [240.0, 60.0];
        assert_eq!(course.line_at(off), None);
        for (was_on, want) in [(None, "A"), (Some("trial"), "trial"), (Some("A"), "A")] {
            let (p, ..) = course.safe_spot(&level, off, None, &[], was_on).unwrap();
            assert_eq!(course.line_at(p), Some(want), "last on {was_on:?}");
        }
        // Soft everywhere, or steep everywhere.
        let mud = Land(LEVEL_LAND, |_: f64, _: f64| Some(0.3));
        assert!(course.safe_spot(&mud, car, None, &[], None).is_none());
        let side = Land(|x: f64, z: f64| 0.2 * x + 0.2 * z, FIRM);
        assert!(course.safe_spot(&side, car, None, &[], None).is_none());
    }

    /// R in the Test Yard: the nearest good spot, whatever line the car was on before
    /// (across the wet pad, over from the loop).
    #[test]
    fn safe_spot_in_the_yard_is_the_nearest() {
        let course = Course::lot(crate::challenges::Place::Yard, 0);
        let ground = crate::sim::Sim::new().terrain;
        // South-west of the wet pad, and on the pad itself.
        for car in [[42.3, 162.9], [78.0, 170.0]] {
            let nearest = course
                .spots
                .iter()
                .filter(|s| {
                    let d = |q: [f64; 2]| (s.p[0] - q[0]).hypot(s.p[1] - q[1]);
                    course.cones.iter().all(|&c| d(c) >= RESET_CLEAR)
                        && course
                            .obstacles
                            .iter()
                            .all(|&(c, r)| d(c) >= RESET_CLEAR + r)
                        && firm_and_level(ground.as_ref(), s.p, s.yaw, course.lie)
                })
                .map(|s| (s.p[0] - car[0]).hypot(s.p[1] - car[1]))
                .fold(f64::MAX, f64::min);
            for was_on in [None, Some("A"), Some("trial")] {
                let (p, ..) = course
                    .safe_spot(ground.as_ref(), car, None, &course.cones, was_on)
                    .unwrap();
                let d = (p[0] - car[0]).hypot(p[1] - car[1]);
                assert_eq!(d, nearest, "from {car:?}, last on {was_on:?}: {p:?}");
            }
        }
    }
}
