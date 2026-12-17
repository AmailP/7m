//! The Scrub Loop: an off-road circuit outside the parking lot's east wall, through a gate
//! in it (plain data, no Bevy). A closed gravel lap of about 1.3 km with ten stations in
//! order: the start/finish gate, a water splash, a sand berm, a 30 % hill climb with a
//! stop box half way up, a blind 40 % crest, a rut valley down the far side, a 25 %
//! camber traverse, a mogul field, a mud chicane and a banked hairpin of firm wet loam,
//! and log steps with a banked hairpin onto the home straight. B lines, longer gravel
//! lanes, go round the stations most cars cannot drive (below).
//!
//! The ground is built from the training area's pieces (`training::Piece`): node
//! lattices whose triangles are both the physics' ground and the drawn ground. The lap
//! is a chain of straight and bent frames (`Turn`, `ArcFrame`), each one lattice over
//! (s along the centre line, w to the right of the way round) with one height function;
//! its zones (track, banks, stations) are pieces cut from that lattice, so neighbouring
//! pieces share their edge nodes and the ground is continuous. Outside the pieces the
//! land is flat at 0: scrub, the scenes' sandy loam under scrub (`Cover::Scrub`,
//! `SoilKind::SandyLoam`, as `docs/design.md` maps scrub). Every piece's outer edge
//! meets the land at 0.
//!
//! Coordinates: world X east, Z south, as the lot. The lap runs south down the home
//! straight past the gate, east along the south side, north over the hill, west along
//! the north side and back through the two hairpins.
//!
//! Figures and their basis (the place is designed here: these are choices unless said):
//! - Track widths: 12 m on the start straight and through the moguls, 7 m standard, 3 m
//!   single track down the ruts and round the mud hairpin (the brief's figures).
//! - Gravel track: rigid, the scenes' gravel friction (`Cover::Gravel`, an estimate
//!   flagged there), as the training area's yard.
//! - Water splash: a ford 30 cm deep. NOT MODELLED: water. The physics has no water
//!   (no drag, buoyancy or wading depth), so the splash is a dip of that depth with a
//!   firm wet bed: rigid, the gravel's friction (ASSUMED: no figure for wet gravel found;
//!   the gravel figure is itself an estimate), drawn as wet gravel, no water surface.
//! - Banks of the earth fill (the hill, the steps, the camber): 1 : 1.5 (33.7°),
//!   ESTIMATE: a common side slope of compacted earth fill; the circuit's own choice.
//!   The hill's banks keep one toe line, set by that slope under the peak (the fill
//!   spread wide at its foot, gentler where the hill is lower).
//! - Berms: concave over 2 m from the toe up to a 35° wall, 1.5 m high, a 1 m top, the
//!   back at 1 : 1.5. ESTIMATE (the brief suggests 30-40° walls about 1.5 m high, as
//!   cross-track berms); tapering in and out over 5 m at either end of the bend.
//! - Hill: "loam over rock": the sandy loam (`SoilKind::SandyLoam`) as a layer
//!   `LOAM_DEPTH` deep over firm ground (a choice).
//! - Ruts: the training area's track and bottoms (`RUT_TRACK`, `RUT_BOTTOM`) in its wet
//!   loam, shallower (`LOOP_RUT_D` 8 cm against its 20 cm).
//! - Moguls: humps of the training twister's pitch (`TWIST_P` along, `TWIST_T` across),
//!   the holes filled: `MOGUL_A` high (a choice; checked to lift a wheel on the 4x4).
//! - Mud: the training mud pit's (`SoilKind::Mud` 15 cm deep over firm ground). In the
//!   manner of a vehicle test ground's mud trough: a LEAD from memory, not a source; no
//!   figure is taken from it.
//! - Mud hairpin: firm wet loam, `HAIRPIN_LOAM` (3 cm) of `SoilKind::WetLoam` (Table
//!   2.3's sandy loam at 43 %) over a firm base (a choice, measured: see the constant).
//! - Sand berm: the dry sand (`SoilKind::DrySand`).
//! - Log steps: 15, 20 and 25 cm, square faces over 2 cm as the training steps.
//!
//! B lines (all choices): 3 m gravel lanes (`LANE`), legal, with no penalty, and slower
//! by design: like a rallycross joker lap, each takes at least 3 s more than the A line
//! beside it for every car that drives both (`B_MARGIN` in `course_tests`), the time from
//! length and tight corners only. Each station line they stand in for runs on across
//! them (`Station::alt`, `Gate::alt`).
//! - East bypass (berm, hill, crest, ruts): forks `BYPASS_FORK` before the berm, round
//!   its outside, north `BYPASS_W` east of the hill over a `SHOULDER` rise at the Test
//!   Yard ramp's grade (12 %), back onto the track past the ruts (`BYPASS_BACK_S`); a link
//!   from the hill's foot (`LINK_S`, corners `LINK_R`).
//! - Moguls lane: a long U on their left (`MOGUL_OUT`, `MOGUL_RUN`, corners `LANE_R`).
//! - Mud chicane: a joker north of the track after the moguls (`MUD_JOKER_OUT`, corners
//!   `JOKER_R`, the station's line across its hairpin), then round the bend's outside and
//!   the clay lane on the chicane's right, `SoilKind::Clay` (Table 2.3's clayey soil at
//!   38 %) `CLAY_DEPTH` deep over firm ground, to an apron inside the hairpin
//!   (`MUD_APRON`).
//! - Log steps: a lane on their left, each step reached by a ramp at 12 % ending at its
//!   face; then the hairpin and the home straight to a joker off its left edge
//!   (`LOGS_JOKER_AT`, `LOGS_JOKER_OUT`, the station's line across its hairpin).
//! Whether a car should get through soft ground could be judged by the cone-index method
//! of off-road mobility (vehicle against rating cone index): a LEAD from memory, not used
//! for any figure here. Which car needs which line is measured (`course_tests`).

use crate::test_yard::RAMP_GRADE;
use crate::training::{
    ArcFrame, Area, Kind, Look, Piece, Turn, MUD_PIT_DEPTH, RUT_BOTTOM, RUT_TRACK, TWIST_P, TWIST_T,
};
use m7_physics::{Ground, SoilKind};
use m7_scene::format::Cover;
use std::f64::consts::{FRAC_PI_2, PI};

/// x of the lot's east wall, inner face.
pub const WALL_X: f64 = 100.0;
/// The gate in the east wall (z range) [m]: clear of the self-test's run into the wall
/// at z = 4 (`selftest`, "wall").
pub const GATE_Z: [f64; 2] = [-14.0, -2.0];
/// The place: x0, x1, z0, z1 (x0 the wall's outer face).
pub const BOUNDS: [f64; 4] = [WALL_X + 0.6, 520.0, -165.0, 150.0];
/// The start/finish line: on the home straight, south of the gate's way in.
pub const START: [f64; 2] = [120.0, 10.0];
/// Half widths of the track [m].
pub const WIDE: f64 = 6.0;
pub const STD: f64 = 3.5;
pub const SINGLE: f64 = 1.5;
/// Ford depth [m].
pub const SPLASH_D: f64 = 0.30;
/// The flat margin round the splash's dip, its ends included [m] (the land's cells are
/// 2 m: no partly covered cell reaches the dip).
const SPLASH_MARGIN: f64 = 3.0;
/// Bank side slope (rise over run): 1 : 1.5 (ESTIMATE, see the module notes).
pub const BANK: f64 = 1.0 / 1.5;
/// Berm: concave run, wall angle, height, top (ESTIMATE, see the module notes).
pub const BERM_CURVE: f64 = 2.0;
pub const BERM_DEG: f64 = 35.0;
pub const BERM_H: f64 = 1.5;
pub const BERM_TOP: f64 = 1.0;
pub const BERM_TAPER: f64 = 5.0;
/// Windrows: the low rounded banks of loose graded dirt along both edges of every way
/// round (the spoil a grader pushes to the sides of a motocross track), height and
/// width at the base [m]. ESTIMATE: club motocross and grass-track practice puts them a
/// few tens of centimetres high and 1 to 2 m wide (the owner's aerial photo of a track is
/// the look reference: lighter, looser dirt than the packed track). 0.4 m on a 2.5 m base
/// (27 degrees at the steepest), wider than the photo's: measured, 0.30 m on 1.6 m did not
/// make the cuts across the land lose time against the track (the 4x4 at 14 m/s jumps
/// it), and narrower bases of 0.35-0.45 m were steep enough to trap a car running wide
/// (`cuts_across_the_land`, `windrows_are_crossed_and_climbed`; the owner accepted the
/// size).
pub const ROW_H: f64 = 0.40;
pub const ROW_W: f64 = 2.5;
/// Flat verge between a way's edge and its windrow's foot [m]. ESTIMATE (a choice): the
/// spoil lies a little off the running line's edge; measured, with none the careful
/// test driver's wheels found the windrows of the 3 m lanes in their 8 m bends and
/// beached there (`a_fair_lap_for_every_car`).
pub const ROW_VERGE: f64 = 1.0;
/// A windrow's lattice: cells across its cosine, nodes along a straight [m] (choices:
/// the loop's mesh within its triangle budget, `circuit_mesh_size`).
const ROW_CELLS: usize = 6;
const ROW_STEP: f64 = 2.0;
/// Loose dirt depth of a windrow [m] (ESTIMATE: graded spoil, not compacted).
const ROW_DEPTH: f64 = 0.10;
/// Along which a windrow rises from nothing at a gap's edge [m] (a choice).
const ROW_TAPER: f64 = 2.0;
/// Clear of another piece by this much along the way where a windrow stops for it [m]
/// (a choice: a B line's fork or a lane's join stays open for a car swinging into it;
/// measured, at 1 m the roadster at the careful pace beached on the tapered end before
/// the mud joker's fork, `every_car_on_every_b_line`).
const ROW_CLEAR: f64 = 4.0;
/// The land's loose layer [m]. ESTIMATE: graded ground beside a dirt track, loose gravel
/// and soil a few centimetres deep over the compacted bed (the owner's reading of the
/// photo: gravel and soil). The sandy loam stands in for it (no tabled gravel soil).
const INFIELD_DEPTH: f64 = 0.05;
/// The loop's ruts' depth [m], with the training area's track and bottoms (`RUT_TRACK`,
/// `RUT_BOTTOM`) in its wet loam. ESTIMATE, chosen by test: the hatchback 4x4 (about
/// 180 mm clearance) at the careful pace, lever in or out, drives them without its floor
/// touching; at the training area's 20 cm it beached with the lever out, at 10 cm its
/// floor scrapes (`course_tests::the_4x4_drives_the_loops_ruts_either_lever`). Ruts a
/// hand's depth, as a dry track's are, rather than the training area's deep wet ones.
pub const LOOP_RUT_D: f64 = 0.08;
/// Hill: loam layer depth [m] (a choice), grades, lengths.
pub const LOAM_DEPTH: f64 = 0.10;
pub const CLIMB: f64 = 0.30;
pub const CREST: f64 = 0.40;
pub const DESCENT: f64 = 0.20;
/// Camber traverse cross grade.
pub const CAMBER: f64 = 0.25;
/// Mogul height [m] (a choice).
pub const MOGUL_A: f64 = 0.30;
/// Log steps [m].
pub const LOGS: [f64; 3] = [0.15, 0.20, 0.25];
const FACE: f64 = 0.02;
/// Radius of a start/finish post [m] (a steel post, as drawn).
pub const POST_R: f64 = 0.15;
/// B lines (see the module notes; choices): half width (3 m lanes), the radius of their
/// corners' centre lines, and of the link's from the hill's foot.
pub const LANE: f64 = 1.5;
pub const LANE_R: f64 = 8.0;
const LINK_R: f64 = 6.0;
/// The east bypass's centre line, right of the hill's [m]: a lane off the track's edge,
/// two corners and a metre between them, and room for its windrow and verge on the
/// shoulder's side towards the hill. Its shoulder's bank toes then meet the hill's.
pub const BYPASS_W: f64 = STD + LANE + 2.0 * LANE_R + 1.0 + ROW_VERGE + ROW_W;
/// The bypass leaves the straight before the sand berm this far before it [m].
const BYPASS_FORK: f64 = 23.0;
/// Its shoulder: the rise [m] (a choice), at the Test Yard ramp's grade (`RAMP_GRADE`),
/// from foot to foot along the hill's frame [m], the top between (where the crest's and
/// the ruts' lines cross it).
pub const SHOULDER: f64 = 2.0;
const SHOULDER_S: [f64; 2] = [29.0, 79.0];
/// Along the hill's frame [m]: the hill's line across the bypass (past the link's join),
/// the bypass's way back onto the track (its corners clear of the ruts' banks), and the
/// link's start.
const HILL_ALT_S: f64 = 27.0;
/// The ruts' end line, along the hill's frame [m]: past where the bypass is back beside
/// the track (its corners at `BYPASS_BACK_S`, 2 m on, and 3 m to spare; a choice).
const RUTS_EXIT: f64 = BYPASS_BACK_S + 2.0 * LANE_R + 2.0 + 3.0;
const BYPASS_BACK_S: f64 = 89.0;
const LINK_S: f64 = 7.0;
/// The mud chicane's B line: a clay layer this deep over firm ground [m] (a choice).
pub const CLAY_DEPTH: f64 = 0.05;
/// The loose loam on the mud hairpin's firm base [m]. A choice: at 10 cm (the hill's
/// layer) no two-wheel-drive car turned the hairpin at full lock, at 5 cm all but the cup
/// hatchback on slicks did (measured, the lap driver of `course_tests`); 3 cm.
const HAIRPIN_LOAM: f64 = 0.03;
/// The mud hairpin's apron, where the mud chicane's B line joins it: along, wide [m]
/// (choices).
const MUD_APRON: (f64, f64) = (6.0, 5.0);
/// The mud chicane's end line, along it [m] (2 m before the hairpin; a choice).
const MUD_EXIT: f64 = 38.0;
/// The moguls' B line: the lane's run out from the track and along [m] (choices: it
/// leaves in the wide run before the field and joins in the one after; its run out sets
/// what it costs, `B_MARGIN` in `course_tests`).
const MOGUL_OUT: f64 = 56.0;
const MOGUL_RUN: f64 = 28.0;
/// The moguls' B line's lane line and its line across it, this far from the run's start
/// and end [m] (a choice: clear of the corners).
const MOGUL_LANE_AT: f64 = 2.0;
/// The jokers, out-and-back loops that make a B line cost time where there is no room
/// beside its station (choices): the radius of their corners (the link's, which every
/// car turns) [m]; the mud chicane's run north of the track before the bend into it [m]
/// (short: its corners already cost enough); the log steps' run east of the home
/// straight, and where it leaves the straight, before the start line [m]. The runs set
/// what the B lines cost (`B_MARGIN` in `course_tests`).
const JOKER_R: f64 = LINK_R;
const MUD_JOKER_OUT: f64 = 10.0;
const LOGS_JOKER_OUT: f64 = 30.0;
const LOGS_JOKER_AT: f64 = 62.0;
/// The log steps' end line, along them [m]: past the last step's face (24 m and its
/// 2 cm), before the hairpin (a choice).
const LOGS_EXIT: f64 = 28.0;

/// One station of the lap: where its line crosses the track (from `a` on the left of
/// the way round to `b` on the right) and the lap distance there.
#[derive(Clone, Debug)]
pub struct Station {
    pub key: &'static str,
    pub label: &'static str,
    /// Along the lap from the start line [m] (for the tests).
    #[cfg_attr(not(test), allow(dead_code))]
    pub s: f64,
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// Heading of the way round there (yaw, radians about Y; 0 = +X).
    pub yaw: f64,
    /// The start point before it: on the centre line, facing along.
    pub start: [f64; 2],
    /// Its line across its B line (left to right of the way along it), if it has one:
    /// crossing it counts as crossing the station's line.
    pub alt: Option<[[f64; 2]; 2]>,
    /// How far past `a` and past `b` crossing counts as coming to the station [m]
    /// (`courses::NEAR`, a wide line). On the side of a B lane beside the station, back
    /// to the track's edge (the lane's inner edge where a blend strip lies between), so
    /// that the lane counts only through its joker's line (`alt`) and driving beside the
    /// station is driving round it.
    pub reach: [f64; 2],
    /// How far past the ends of `alt` crossing counts as coming to the station by its
    /// B line, with the line missed (a wide line round a joker) [m]: outward a wide line's
    /// reach (`courses::NEAR`), inward 1.5 m (short of a hairpin's centre, where a cut
    /// between its two legs would cross it).
    pub alt_reach: [f64; 2],
    /// Its line at the end, if the station could be cut short after its first line:
    /// the station counts only when the car crosses it (or its B line's), else the lap
    /// has no time.
    pub exit: Option<Exit>,
    /// A line along the edge of a B lane beside the station (`courses::Rule`): the A
    /// line does not count across it.
    pub fence: Option<[[f64; 2]; 2]>,
    /// A line across a B lane well before its joker (`courses::Rule`): the B line counts
    /// only over it, so the joker alone is not the B line.
    pub lane: Option<[[f64; 2]; 2]>,
}

/// A station's line at its end: across the track (strict, no wide line's reach: a car
/// further out has left the station), and across its B line, with that line's reach.
#[derive(Clone, Copy, Debug)]
pub struct Exit {
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// How far past its a and b ends it counts as a wide line (the station left by it,
    /// the line missed): `courses::NEAR`, none on a B lane's side.
    pub reach: [f64; 2],
    pub alt: Option<[[f64; 2]; 2]>,
    pub alt_reach: [f64; 2],
    /// Shared by the A and the B line, which cross it in different orders (the log
    /// steps': the B line before its joker): not a check in the run's order but a line
    /// crossed after the station's line or its lane line (`courses::Rule::end`).
    pub shared: bool,
}

impl Exit {
    fn line(l: [[f64; 2]; 2]) -> Exit {
        Exit {
            a: l[0],
            b: l[1],
            reach: [crate::courses::NEAR; 2],
            alt: None,
            alt_reach: [0.0; 2],
            shared: false,
        }
    }

    fn reach(self, reach: [f64; 2]) -> Exit {
        Exit { reach, ..self }
    }

    fn with_alt(self, alt: [[f64; 2]; 2], reach: [f64; 2]) -> Exit {
        Exit {
            alt: Some(alt),
            alt_reach: reach,
            ..self
        }
    }
}

/// The reach past the ends of a line across a B line (`Station::alt_reach`): outward a
/// wide line's, inward 1.5 m [m] (a choice).
const ALT_OUT: f64 = crate::courses::NEAR;
const ALT_IN: f64 = 1.5;

/// A cone gate: two cones (left, right of the way through), and its line across the B
/// line beside it (crossing it counts as going through), if there is one.
#[derive(Clone, Copy, Debug)]
pub struct Gate {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub alt: Option<[[f64; 2]; 2]>,
}

/// The circuit: its ground, its stations in lap order, its cones and gates, its marks.
#[derive(Clone, Debug)]
pub struct Circuit {
    pub area: Area,
    pub stations: Vec<Station>,
    pub cones: Vec<[f64; 2]>,
    pub gates: Vec<Gate>,
    /// Painted lines on the ground (start/finish, the hill's stop box): ends, world.
    pub lines: Vec<([f64; 2], [f64; 2])>,
    /// Start/finish posts (also obstacles).
    pub posts: [[f64; 2]; 2],
    /// The lap's length along the centre line [m].
    pub length: f64,
    /// The ways round, each a centre line with a point every metre in the way of travel:
    /// the lap's (first, from the start line) and the B lines' (`Route`).
    pub routes: Vec<Route>,
}

/// A way round: its centre line, a point every metre in the way of travel (the R key's
/// safe spots lie on these: `courses::Course::safe_spot`).
#[derive(Clone, Debug)]
pub struct Route {
    #[cfg_attr(not(test), allow(dead_code))]
    pub key: &'static str,
    pub pts: Vec<[f64; 2]>,
}

/// A zone of a frame: its s and w ranges and what it is.
struct Zone {
    s: [f64; 2],
    w: [f64; 2],
    key: &'static str,
    look: Look,
    ground: Ground,
}

fn zone(s: [f64; 2], w: [f64; 2], key: &'static str, look: Look, ground: Ground) -> Zone {
    Zone {
        s,
        w,
        key,
        look,
        ground,
    }
}

pub fn gravel() -> Ground {
    Ground::rigid(Cover::Gravel.mu())
}
pub fn scrub() -> Ground {
    Ground::loose(Cover::Scrub.mu(), SoilKind::SandyLoam.soil())
}
/// The land inside and around the lap, off the track: loose gravel and soil over a firm
/// bed (the sandy loam as a layer `INFIELD_DEPTH` deep, the scrub's grip).
fn infield() -> Ground {
    Ground::loose(
        Cover::Scrub.mu(),
        SoilKind::SandyLoam.soil().with_depth(INFIELD_DEPTH),
    )
}
fn hill_loam() -> Ground {
    Ground::loose(
        Cover::Grass.mu(),
        SoilKind::SandyLoam.soil().with_depth(LOAM_DEPTH),
    )
}
fn mud() -> Ground {
    Ground::loose(
        Cover::Wetland.mu(),
        SoilKind::Mud.soil().with_depth(MUD_PIT_DEPTH),
    )
}
/// The mud hairpin, firm wet loam: Table 2.3's sandy loam at 43 %, a layer
/// `HAIRPIN_LOAM` deep over a driven-firm base.
fn hairpin_loam() -> Ground {
    Ground::loose(
        Cover::Grass.mu(),
        SoilKind::WetLoam.soil().with_depth(HAIRPIN_LOAM),
    )
}

/// The mud chicane's B line: Table 2.3's clayey soil, `CLAY_DEPTH` deep over firm ground.
fn lane_clay() -> Ground {
    Ground::loose(
        Cover::Wetland.mu(),
        SoilKind::Clay.soil().with_depth(CLAY_DEPTH),
    )
}

/// The berm's cross profile, `x` outward from its toe [m].
pub fn berm(x: f64) -> f64 {
    let t = BERM_DEG.to_radians().tan();
    let h1 = 0.5 * t * BERM_CURVE;
    let x1 = BERM_CURVE + (BERM_H - h1) / t;
    let x2 = x1 + BERM_TOP;
    let x3 = x2 + BERM_H / BANK;
    if x <= 0.0 {
        0.0
    } else if x <= BERM_CURVE {
        0.5 * t * x * x / BERM_CURVE
    } else if x <= x1 {
        h1 + t * (x - BERM_CURVE)
    } else if x <= x2 {
        BERM_H
    } else if x <= x3 {
        BERM_H - BANK * (x - x2)
    } else {
        0.0
    }
}

/// The berm's breakpoints outward from its toe (its nodes): the concave part every
/// 0.25 m, the wall's top, the top's end, the back's foot.
fn berm_nodes() -> Vec<f64> {
    let t = BERM_DEG.to_radians().tan();
    let x1 = BERM_CURVE + (BERM_H - 0.5 * t * BERM_CURVE) / t;
    let mut v: Vec<f64> = (0..=8).map(|k| BERM_CURVE * k as f64 / 8.0).collect();
    v.extend([x1, x1 + BERM_TOP, x1 + BERM_TOP + BERM_H / BANK]);
    v
}

/// 0 at the ends of a run of length `len`, 1 from `ramp` in.
fn taper(s: f64, len: f64, ramp: f64) -> f64 {
    (s / ramp).min((len - s) / ramp).clamp(0.0, 1.0)
}

/// Builds the lap frame by frame from the start line.
struct Turtle {
    p: [f64; 2],
    th: f64,
    s: f64,
    pieces: Vec<Piece>,
    /// The centre line every metre: (s, point, heading).
    path: Vec<(f64, [f64; 2], f64)>,
    /// The windrows along its frames' edges, laid when the whole place is built
    /// (`lay_rows`: where nothing else lies).
    rows: Vec<Row>,
}

/// A windrow along one edge of a frame: the frame's nodes along it, the edge (w) and the
/// side it lies on (+1 right, −1 left), the frame's height at the edge at each node.
struct Row {
    s: Vec<f64>,
    edge: f64,
    side: f64,
    base: Vec<f64>,
    turn: Option<Turn>,
    arc: Option<ArcFrame>,
}

impl Row {
    /// World point of (s, w) in the row's frame.
    fn at(&self, s: f64, w: f64) -> [f64; 2] {
        match (self.turn, self.arc) {
            (Some(t), _) => [
                t.origin[0] + s * t.ax[0] + w * t.az[0],
                t.origin[1] + s * t.ax[1] + w * t.az[1],
            ],
            (_, Some(a)) => {
                let phi = a.phi0 + a.d * s / a.r;
                let rr = a.r - a.d * w;
                [a.c[0] + rr * phi.cos(), a.c[1] + rr * phi.sin()]
            }
            _ => unreachable!(),
        }
    }
}

/// The windrows' ground: loose dirt (`ROW_DEPTH`) on the scrub's sandy loam.
fn row_ground() -> Ground {
    Ground::loose(
        Cover::Grass.mu(),
        SoilKind::SandyLoam.soil().with_depth(ROW_DEPTH),
    )
}

/// The windrows' pieces, each where no other piece lies (`ROW_CLEAR` short of it) and
/// inside the place: a windrow stops where a B line forks or joins, at a gate, beside a
/// lane, and rises again `ROW_TAPER` from its end. Across: a rounded bank `ROW_H` high on
/// the frame's edge height, falling to the land (0) at its outer foot.
fn lay_rows(pieces: &mut Vec<Piece>, rows: &[Row], bounds: [f64; 4]) {
    // (Tests try other sizes.)
    let env = |k: &str, v: f64| {
        if cfg!(test) {
            std::env::var(k)
                .ok()
                .and_then(|x| x.parse().ok())
                .unwrap_or(v)
        } else {
            v
        }
    };
    let (row_h, row_w) = (env("M7_TEST_ROW_H", ROW_H), env("M7_TEST_ROW_W", ROW_W));
    let verge = env("M7_TEST_ROW_VERGE", ROW_VERGE);
    let full = verge + row_w;
    // Across, out from the edge [m]: the verge (two points), then the windrow.
    let bank: Vec<f64> = (0..=ROW_CELLS)
        .map(|k| verge + row_w * k as f64 / ROW_CELLS as f64)
        .collect();
    let flat: Vec<f64> = vec![0.0, verge];
    let side_ws = |r: &Row, d: &[f64]| -> Vec<f64> {
        if r.side > 0.0 {
            d.iter().map(|u| r.edge + u).collect()
        } else {
            d.iter().rev().map(|u| r.edge - u).collect()
        }
    };
    let ws = |r: &Row| side_ws(r, &bank);
    // A run of cells [i0, i1) of a row as a piece (heights by `hs`, flat for a test);
    // `on_verge`: the flat strip inside it.
    let piece_at = |r: &Row, i0: usize, i1: usize, hs: Vec<f64>, on_verge: bool| {
        let xs: Vec<f64> = r.s[i0..=i1].to_vec();
        let s0 = xs[0];
        // (A bent piece's lattice starts at its frame's angle: moved to the run's.)
        let (xs, arc) = match r.arc {
            Some(a) => (
                xs.iter().map(|v| v - s0).collect(),
                Some(ArcFrame {
                    phi0: a.phi0 + a.d * s0 / a.r,
                    ..a
                }),
            ),
            None => (xs, None),
        };
        let w = if on_verge { side_ws(r, &flat) } else { ws(r) };
        let n = xs.len() * w.len();
        let (key, look, ground) = if on_verge {
            ("circuit-verge", Look::Scrub, infield())
        } else {
            ("circuit-windrow", Look::Windrow, row_ground())
        };
        Piece::grid(
            key,
            Kind::Course,
            look,
            ground,
            xs,
            w,
            if hs.is_empty() { vec![0.0; n] } else { hs },
            r.turn,
            arc,
        )
    };
    let piece = |r: &Row, i0: usize, i1: usize, hs: Vec<f64>| piece_at(r, i0, i1, hs, false);
    let runs = |open: &[bool]| {
        let mut v = Vec::new();
        let mut i = 0;
        while i < open.len() {
            if !open[i] {
                i += 1;
                continue;
            }
            let i0 = i;
            while i < open.len() && open[i] {
                i += 1;
            }
            v.push((i0, i));
        }
        v
    };
    // Which cells are clear of the other pieces, of the windrows laid before, and inside
    // the place (sampled just inside each cell: its ends are shared with the next
    // frame's); then held `ROW_CLEAR` from a closed one.
    let mut laid: Vec<Piece> = Vec::new();
    let mut open: Vec<Vec<bool>> = Vec::new();
    for r in rows {
        let n = r.s.len();
        let free = |s: f64| {
            [0.02, 0.5, 0.98].iter().all(|&u| {
                let q = r.at(s, r.edge + r.side * u * full);
                q[0] > bounds[0] + 0.5
                    && q[0] < bounds[1] - 0.5
                    && q[1] > bounds[2] + 0.5
                    && q[1] < bounds[3] - 0.5
                    && !pieces.iter().chain(&laid).any(|p| p.contains(q[0], q[1]))
            })
        };
        let mut o: Vec<bool> = (0..n.saturating_sub(1))
            .map(|i| {
                let (a, b) = (r.s[i], r.s[i + 1]);
                let e = 0.02 * (b - a);
                free(a + e) && free(b - e) && free(0.5 * (a + b))
            })
            .collect();
        let shut: Vec<(f64, f64)> = (0..o.len())
            .filter(|&i| !o[i])
            .map(|i| (r.s[i], r.s[i + 1]))
            .collect();
        for (i, c) in o.iter_mut().enumerate() {
            let (a, b) = (r.s[i], r.s[i + 1]);
            if shut
                .iter()
                .any(|&(c0, c1)| a < c1 + ROW_CLEAR && b > c0 - ROW_CLEAR)
            {
                *c = false;
            }
        }
        for (i0, i1) in runs(&o) {
            laid.push(piece(r, i0, i1, Vec::new()));
            laid.push(piece_at(r, i0, i1, Vec::new(), true));
        }
        open.push(o);
    }
    // Where a row goes on into the next frame's (the same edge and side, its ends at the
    // same points, the cells either side laid): no taper there.
    let ends = |r: &Row, s: f64| (r.at(s, r.edge), r.at(s, r.edge + r.side * full));
    let same = |a: ([f64; 2], [f64; 2]), b: ([f64; 2], [f64; 2])| {
        let d = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
        d(a.0, b.0) < 1e-6 && d(a.1, b.1) < 1e-6
    };
    let first = |k: usize| open[k].first().copied().unwrap_or(false);
    let last = |k: usize| open[k].last().copied().unwrap_or(false);
    for (k, r) in rows.iter().enumerate() {
        let n = r.s.len();
        if n < 2 {
            continue;
        }
        let join0 = first(k)
            && (0..rows.len()).any(|o| {
                last(o) && same(ends(&rows[o], *rows[o].s.last().unwrap()), ends(r, r.s[0]))
            });
        let join1 = last(k)
            && (0..rows.len()).any(|o| {
                first(o) && same(ends(&rows[o], rows[o].s[0]), ends(r, *r.s.last().unwrap()))
            });
        for (i0, i1) in runs(&open[k]) {
            let (s0, s1) = (r.s[i0], r.s[i1]);
            let (open0, open1) = (i0 == 0 && join0, i1 == n - 1 && join1);
            if s1 - s0 < 2.0 * ROW_TAPER && !(open0 || open1) {
                continue;
            }
            // Across: the edge's height falling evenly to the land at the outer foot,
            // the bank on it beyond the verge.
            let (mut hs, mut hv) = (Vec::new(), Vec::new());
            for (m, &sv) in r.s[i0..=i1].iter().enumerate() {
                let base = r.base[i0 + m];
                let d0 = if open0 { f64::INFINITY } else { sv - s0 };
                let d1 = if open1 { f64::INFINITY } else { s1 - sv };
                let rise = (d0.min(d1) / ROW_TAPER).min(1.0);
                let h = |w: f64| {
                    let d = (w - r.edge).abs();
                    let u = ((d - verge) / row_w).clamp(0.0, 1.0);
                    let bump = 0.5 * (1.0 - (2.0 * PI * u).cos());
                    base * (1.0 - d / full) + rise * row_h * bump
                };
                hs.extend(ws(r).into_iter().map(h));
                hv.extend(side_ws(r, &flat).into_iter().map(h));
            }
            pieces.push(piece(r, i0, i1, hs));
            if verge > 0.0 {
                pieces.push(piece_at(r, i0, i1, hv, true));
            }
        }
    }
}

/// A frame's geometry: straight, or bent `deg` degrees (+ right) on radius `r`.
#[derive(Clone, Copy)]
enum Bend {
    Straight,
    Arc { r: f64, deg: f64 },
}

fn sorted(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    v
}

impl Turtle {
    fn right(&self) -> [f64; 2] {
        [-self.th.sin(), self.th.cos()]
    }

    /// World point of (s, w) on a straight from the turtle.
    fn ahead(&self, s: f64, w: f64) -> [f64; 2] {
        let r = self.right();
        [
            self.p[0] + s * self.th.cos() + w * r[0],
            self.p[1] + s * self.th.sin() + w * r[1],
        ]
    }

    /// One frame `len` long (along the centre line): nodes every `ds` and at `s_breaks`,
    /// across at `w_nodes`, heights `h(s, w)`, cut into `zones` (their edges become
    /// nodes too). Advances the turtle to its end.
    fn frame(
        &mut self,
        bend: Bend,
        len: f64,
        ds: f64,
        s_breaks: &[f64],
        w_nodes: &[f64],
        h: impl Fn(f64, f64) -> f64,
        zones: &[Zone],
    ) {
        assert!(len > 0.0, "frame of length {len} at {:?}", self.p);
        let n = (len / ds).ceil().max(1.0) as usize;
        let mut s: Vec<f64> = (0..=n).map(|i| len * i as f64 / n as f64).collect();
        s.extend(s_breaks.iter().copied().filter(|&v| v > 0.0 && v < len));
        let mut w: Vec<f64> = w_nodes.to_vec();
        for z in zones {
            s.extend(z.s);
            w.extend(z.w);
        }
        let (s, w) = (sorted(s), sorted(w));
        let (turn, arc) = match bend {
            Bend::Straight => {
                let r = self.right();
                (
                    Some(Turn {
                        origin: self.p,
                        ax: [self.th.cos(), self.th.sin()],
                        az: r,
                    }),
                    None,
                )
            }
            Bend::Arc { r, deg } => {
                let d = deg.signum();
                let rt = self.right();
                let c = [self.p[0] + d * r * rt[0], self.p[1] + d * r * rt[1]];
                let phi0 = (self.p[1] - c[1]).atan2(self.p[0] - c[0]);
                (None, Some(ArcFrame { c, phi0, d, r }))
            }
        };
        for z in zones {
            let inside = |v: &f64, r: [f64; 2]| *v >= r[0] - 1e-6 && *v <= r[1] + 1e-6;
            let xs: Vec<f64> = s.iter().copied().filter(|v| inside(v, z.s)).collect();
            let zs: Vec<f64> = w.iter().copied().filter(|v| inside(v, z.w)).collect();
            let mut hs = Vec::with_capacity(xs.len() * zs.len());
            for &a in &xs {
                for &b in &zs {
                    hs.push(h(a, b));
                }
            }
            self.pieces.push(Piece::grid(
                z.key,
                Kind::Course,
                z.look,
                z.ground,
                xs,
                zs,
                hs,
                turn,
                arc,
            ));
        }
        // The centre line every metre.
        let m = len.ceil() as usize;
        for i in 0..m {
            let u = len * i as f64 / m as f64;
            let (q, th) = match bend {
                Bend::Straight => (self.ahead(u, 0.0), self.th),
                Bend::Arc { r, deg } => {
                    let a = arc.unwrap();
                    let phi = a.phi0 + a.d * u / r;
                    (
                        [a.c[0] + r * phi.cos(), a.c[1] + r * phi.sin()],
                        self.th + deg.signum() * u / r,
                    )
                }
            };
            self.path.push((self.s + u, q, th));
        }
        // Its windrows, along the outer edges of its outermost zones: at the frame's own
        // nodes (on a bend, its chords), on a straight every `ROW_STEP` as well; the edge's
        // height there as the frame's lattice has it (linear between its nodes).
        if !zones.is_empty() {
            let lo = zones.iter().map(|z| z.w[0]).fold(f64::MAX, f64::min);
            let hi = zones.iter().map(|z| z.w[1]).fold(f64::MIN, f64::max);
            let mut sr = s.clone();
            if arc.is_none() {
                sr.extend((1..(len / ROW_STEP).ceil() as usize).map(|k| ROW_STEP * k as f64));
                sr = sorted(sr.into_iter().filter(|&v| v <= len).collect());
            }
            for (edge, side) in [(lo, -1.0), (hi, 1.0)] {
                let at_node: Vec<f64> = s.iter().map(|&a| h(a, edge)).collect();
                let base = sr
                    .iter()
                    .map(|&v| {
                        let i = s.partition_point(|&a| a <= v).clamp(1, s.len() - 1) - 1;
                        let f = (v - s[i]) / (s[i + 1] - s[i]);
                        at_node[i] + f * (at_node[i + 1] - at_node[i])
                    })
                    .collect();
                self.rows.push(Row {
                    s: sr.clone(),
                    edge,
                    side,
                    base,
                    turn,
                    arc,
                });
            }
        }
        // Advance.
        match bend {
            Bend::Straight => {
                self.p = self.ahead(len, 0.0);
            }
            Bend::Arc { r, deg } => {
                let a = self.pieces.last().unwrap().arc.unwrap();
                let phi = a.phi0 + a.d * len / r;
                self.p = [a.c[0] + r * phi.cos(), a.c[1] + r * phi.sin()];
                self.th += deg.to_radians();
            }
        }
        self.s += len;
    }

    /// A station line here (`ds` ahead on a straight), its start point `back` before it.
    fn station(
        &self,
        key: &'static str,
        label: &'static str,
        ds: f64,
        half: f64,
        back: f64,
    ) -> Station {
        Station {
            key,
            label,
            s: self.s + ds,
            a: self.ahead(ds, -half - 1.0),
            b: self.ahead(ds, half + 1.0),
            // (Yaw turns +X towards −Z.)
            yaw: -self.th,
            start: self.ahead(ds - back, 0.0),
            alt: None,
            reach: [crate::courses::NEAR; 2],
            alt_reach: [0.0; 2],
            exit: None,
            fence: None,
            lane: None,
        }
    }

    /// A turtle for a B line, at `p` heading `th`.
    fn at(p: [f64; 2], th: f64) -> Turtle {
        Turtle {
            p,
            th,
            s: 0.0,
            pieces: Vec::new(),
            path: Vec::new(),
            rows: Vec::new(),
        }
    }

    /// The centre line's points from `s0` to `s1` (along this turtle's way), moved `w` to
    /// the right: a lane beside the track inside its frames.
    fn beside(&self, s0: f64, s1: f64, w: f64) -> Vec<[f64; 2]> {
        self.path
            .iter()
            .filter(|q| q.0 >= s0 - 1e-9 && q.0 <= s1 + 1e-9)
            .map(|&(_, p, th)| [p[0] - w * th.sin(), p[1] + w * th.cos()])
            .collect()
    }

    /// How far ahead of the turtle `q` is, along its heading.
    fn along(&self, q: [f64; 2]) -> f64 {
        (q[0] - self.p[0]) * self.th.cos() + (q[1] - self.p[1]) * self.th.sin()
    }

    /// The line across a straight at `ds` ahead from `w0` to `w1` (left to right).
    fn across(&self, ds: f64, w0: f64, w1: f64) -> [[f64; 2]; 2] {
        [self.ahead(ds, w0), self.ahead(ds, w1)]
    }
}

/// A B line's flat lane, `LANE` either side, one ground: a straight or a bend.
fn lane(t: &mut Turtle, bend: Bend, len: f64, key: &'static str, look: Look, ground: Ground) {
    let ds = match bend {
        Bend::Straight => len,
        Bend::Arc { .. } => 1.5,
    };
    t.frame(
        bend,
        len,
        ds,
        &[],
        &[],
        |_, _| 0.0,
        &[zone([0.0, len], [-LANE, LANE], key, look, ground)],
    );
}

/// A B line's 90° corner: left (`deg` −90) or right (+90), on `LANE_R` unless given.
fn corner(t: &mut Turtle, deg: f64, r: f64, key: &'static str) {
    lane(
        t,
        Bend::Arc { r, deg },
        r * deg.abs().to_radians(),
        key,
        Look::Gravel,
        gravel(),
    );
}

/// Flat track `half` either side, gravel, a straight or bend.
fn plain(t: &mut Turtle, bend: Bend, len: f64, half: f64) {
    let ds = match bend {
        Bend::Straight => len,
        // Chords of at most 1.5 m on the bend.
        Bend::Arc { .. } => 1.5,
    };
    t.frame(
        bend,
        len,
        ds,
        &[],
        &[],
        |_, _| 0.0,
        &[zone(
            [0.0, len],
            [-half, half],
            "circuit-track",
            Look::Gravel,
            gravel(),
        )],
    );
}

/// A banked bend: flat track `half` either side, the berm on the outside from `half − 1`
/// (its toe), tapering in and out. `ground`/`look` for the whole width. `apron`: flat
/// ground of the same kind on the inside, (along from the start, width past the track's
/// edge), where a B line beside the way in joins.
#[allow(clippy::too_many_arguments)]
fn banked(
    t: &mut Turtle,
    r: f64,
    deg: f64,
    half: f64,
    key: &'static str,
    look: Look,
    ground: Ground,
    rise: Option<(f64, f64)>,
    apron: Option<(f64, f64)>,
) {
    let len = r * deg.abs().to_radians();
    // Outside: +w on a left bend, −w on a right one.
    let out = -deg.signum();
    let toe = half - 1.0;
    // Height of the track along the bend (from, to); raised, it has banks down to the
    // land on either side, and the berm's back falls that much further.
    let (y0, y1) = rise.unwrap_or((0.0, 0.0));
    let ymax = y0.max(y1);
    let inner = ymax / BANK;
    let nodes = berm_nodes();
    let top_end = nodes[10];
    let back_end = top_end + (BERM_H + ymax) / BANK;
    let mut w: Vec<f64> = vec![-half, half, half + inner, -half - inner];
    for &x in &nodes[..11] {
        w.push(out * (toe + x));
    }
    w.push(out * (toe + back_end));
    if inner > 0.0 {
        for k in 1..=4 {
            w.push(-out * (half + inner * k as f64 / 4.0));
        }
    }
    let wmin = if out > 0.0 {
        -half - inner
    } else {
        -toe - back_end
    };
    let wmax = if out > 0.0 {
        toe + back_end
    } else {
        half + inner
    };
    let h = move |s: f64, w: f64| {
        let y = y0 + (y1 - y0) * s / len;
        let x = out * w;
        // The plain raised track and its banks; the berm blended in along the bend.
        let plain = if x.abs() <= half {
            y
        } else {
            (y - BANK * (x.abs() - half)).max(0.0)
        };
        if x <= toe {
            return plain;
        }
        let xb = x - toe;
        let bermed = if xb <= top_end {
            y + berm(xb)
        } else {
            (y + BERM_H - BANK * (xb - top_end)).max(0.0)
        };
        plain + taper(s, len, BERM_TAPER) * (bermed - plain)
    };
    let mut zones = vec![zone([0.0, len], [wmin, wmax], key, look, ground)];
    let mut sb = vec![BERM_TAPER, len - BERM_TAPER];
    if let Some((al, aw)) = apron {
        // (Only on a level bend: no inside bank to meet.)
        assert!(inner == 0.0 && al < len);
        let wa = if out > 0.0 {
            [-half - aw, -half]
        } else {
            [half, half + aw]
        };
        zones.push(zone([0.0, al], wa, key, look, ground));
        sb.push(al);
    }
    t.frame(Bend::Arc { r, deg }, len, 1.0, &sb, &w, h, &zones);
}

/// The east bypass, the B line of the sand berm, the hill, the crest and the ruts: off
/// the straight before the berm to the right, round the outside of the berm, north up
/// the hill's east side over a shoulder at the Test Yard ramp's grade, and back onto the
/// track past the ruts; and a link onto it from the track at the hill's foot, for a car
/// that took the berm. `pre`: the turtle at the berm's start; `h0`: at the hill frame's.
/// Its pieces into `pieces`, its ways into `routes`; returns the berm's line across it
/// and its lane line on the way back (across the leg back west to the track).
fn east_bypass(
    pieces: &mut Vec<Piece>,
    rows: &mut Vec<Row>,
    routes: &mut Vec<Route>,
    pre: &Turtle,
    h0: &Turtle,
) -> ([[f64; 2]; 2], [[f64; 2]; 2]) {
    const KEY: &str = "circuit-b-east";
    let flat = |t: &mut Turtle, len: f64| lane(t, Bend::Straight, len, KEY, Look::Gravel, gravel());
    // Off the track's edge, a jog out past the berm's foot, east past the berm.
    let mut e = Turtle::at(pre.ahead(-BYPASS_FORK, STD + LANE), pre.th);
    flat(&mut e, 2.0);
    corner(&mut e, 90.0, LANE_R, KEY);
    flat(&mut e, 1.0);
    corner(&mut e, -90.0, LANE_R, KEY);
    let berm_line = e.across(BYPASS_FORK - 2.0 - 2.0 * LANE_R, -LANE - 1.0, LANE + 1.0);
    let run = e.along(h0.ahead(0.0, BYPASS_W)) - LANE_R;
    flat(&mut e, run);
    corner(&mut e, -90.0, LANE_R, KEY);
    // North beside the hill: flat, the shoulder (banks down to the land either side),
    // flat again to the corners back.
    let off = e.along(h0.p);
    let len = e.along(h0.ahead(BYPASS_BACK_S, BYPASS_W));
    let g = RAMP_GRADE;
    let u = [
        off + SHOULDER_S[0],
        off + SHOULDER_S[0] + SHOULDER / g,
        off + SHOULDER_S[1] - SHOULDER / g,
        off + SHOULDER_S[1],
    ];
    let y = move |s: f64| {
        SHOULDER
            * ((s - u[0]) / (u[1] - u[0]))
                .min((u[3] - s) / (u[3] - u[2]))
                .clamp(0.0, 1.0)
    };
    let bw = SHOULDER / BANK;
    // Its windrow on the shoulder's top on the hill's side (left), beyond a verge, from
    // past the link's end (which shares the lane's edge) on, rising over `ROW_TAPER` from
    // its ends: the bank of the hill's fill meets the shoulder's, no room for it as a
    // piece of its own. (None on the right: the place's edge, nothing to cut across.)
    let top = LANE + ROW_VERGE + ROW_W;
    let west = off + HILL_ALT_S + 1.0;
    let edge = move |w: f64| if w < 0.0 { top } else { LANE };
    let bump = move |s: f64, w: f64| {
        if w >= 0.0 || s < west {
            return 0.0;
        }
        let r = ((s - west).min(len - s) / ROW_TAPER).clamp(0.0, 1.0);
        let u = ((-w - LANE - ROW_VERGE) / ROW_W).clamp(0.0, 1.0);
        r * ROW_H * 0.5 * (1.0 - (2.0 * PI * u).cos())
    };
    let mut wn: Vec<f64> = vec![LANE, LANE + bw, -LANE, -top - bw];
    wn.extend((0..=ROW_CELLS).map(|k| -(LANE + ROW_VERGE + ROW_W * k as f64 / ROW_CELLS as f64)));
    let mut sb = u.to_vec();
    sb.extend([len - ROW_TAPER, west, west + ROW_TAPER]);
    let n_rows = e.rows.len();
    e.frame(
        Bend::Straight,
        len,
        len,
        &sb,
        &wn,
        move |s, w| y(s) * ((edge(w) + bw - w.abs()) / bw).clamp(0.0, 1.0) + bump(s, w),
        &[
            zone([0.0, len], [-LANE, LANE], KEY, Look::Gravel, gravel()),
            zone(
                [west, len],
                [-LANE - ROW_VERGE, -LANE],
                "circuit-verge",
                Look::Scrub,
                infield(),
            ),
            zone(
                [west, len],
                [-top, -LANE - ROW_VERGE],
                "circuit-windrow",
                Look::Windrow,
                row_ground(),
            ),
            zone(
                [u[0], u[3]],
                [-top - bw, -top],
                "circuit-bank",
                Look::Scrub,
                scrub(),
            ),
            zone(
                [u[0], u[3]],
                [LANE, LANE + bw],
                "circuit-bank",
                Look::Scrub,
                scrub(),
            ),
        ],
    );
    // (Its windrows are its own: none laid along its outer edges.)
    e.rows.truncate(n_rows);
    // Back left onto the track and alongside it.
    corner(&mut e, -90.0, LANE_R, KEY);
    let back = BYPASS_W - (STD + LANE) - 2.0 * LANE_R;
    let back_line = e.across(0.5 * back, -LANE - 1.0, LANE + 1.0);
    flat(&mut e, back);
    corner(&mut e, 90.0, LANE_R, KEY);
    flat(&mut e, 2.0);
    // The link: off the track's edge at the hill's foot, right, east, left, alongside
    // the bypass's lane (sharing its edge) until before the shoulder.
    let mut k = Turtle::at(h0.ahead(LINK_S, STD + LANE), h0.th);
    flat(&mut k, 1.0);
    corner(&mut k, 90.0, LINK_R, KEY);
    flat(&mut k, BYPASS_W - 2.0 * LANE - (STD + LANE) - 2.0 * LINK_R);
    corner(&mut k, -90.0, LINK_R, KEY);
    flat(&mut k, HILL_ALT_S - 2.0 - LINK_S - 1.0 - 2.0 * LINK_R);
    debug_assert!(HILL_ALT_S < SHOULDER_S[0]);
    for (key, t) in [("b-east", e), ("b-link", k)] {
        pieces.extend(t.pieces);
        rows.extend(t.rows);
        routes.push(Route {
            key,
            pts: t.path.iter().map(|q| q.1).collect(),
        });
    }
    (berm_line, back_line)
}

impl Circuit {
    /// The circuit, built once (it never changes while the game runs).
    pub fn shared() -> &'static Circuit {
        static C: std::sync::OnceLock<Circuit> = std::sync::OnceLock::new();
        C.get_or_init(Circuit::new)
    }

    pub fn new() -> Circuit {
        let mut t = Turtle {
            p: START,
            th: FRAC_PI_2,
            s: 0.0,
            pieces: Vec::new(),
            path: Vec::new(),
            rows: Vec::new(),
        };
        let mut st = Vec::new();
        let mut cones = Vec::new();
        let mut gates = Vec::new();
        let mut lines = Vec::new();
        let mut b_routes = Vec::new();

        // 1. Start/finish: the home straight south from the line.
        st.push(t.station("start", "START/FINISH", 0.0, WIDE, 15.0));
        let s1 = 95.0 - START[1];
        plain(&mut t, Bend::Straight, s1, WIDE);
        plain(
            &mut t,
            Bend::Arc {
                r: 25.0,
                deg: -90.0,
            },
            25.0 * FRAC_PI_2,
            STD,
        );

        // 2. Water splash, 30 m along the south side: 20 m long, 11 m wide.
        plain(&mut t, Bend::Straight, 30.0 - SPLASH_MARGIN, STD);
        st.push(t.station("splash", "WATER SPLASH", 0.0, 5.5, 15.0));
        {
            // The pond 11 m wide and 20 m long, its sides 1 m and its ends 4 m, with a
            // flat 3 m margin all round it, ends included (no land drawn over the dip:
            // `circuit_view`). The piece is the pond and its margins.
            let m = SPLASH_MARGIN;
            let (pond, half, zone_half) = (20.0, 5.5, 5.5 + m);
            let len = pond + 2.0 * m;
            let along = move |s: f64| ((s - m) / 4.0).min((len - m - s) / 4.0).clamp(0.0, 1.0);
            let across = |w: f64| (half - w.abs()).clamp(0.0, 1.0);
            t.frame(
                Bend::Straight,
                len,
                len,
                &[m, m + 4.0, len - m - 4.0, len - m],
                &[-half, -half + 1.0, half - 1.0, half],
                move |s, w| -SPLASH_D * along(s) * across(w),
                &[zone(
                    [0.0, len],
                    [-zone_half, zone_half],
                    "circuit-splash",
                    Look::WetGravel,
                    gravel(),
                )],
            );
        }
        // Its end: past the pond's far margin.
        st.last_mut().unwrap().exit = Some(Exit::line(t.across(0.0, -6.5, 6.5)));
        plain(&mut t, Bend::Straight, 60.0 - SPLASH_MARGIN, STD);
        // A kink to the north and back (the same line after it).
        for deg in [-30.0, 60.0, -30.0] {
            plain(
                &mut t,
                Bend::Arc { r: 40.0, deg },
                40.0 * f64::to_radians(f64::abs(deg)),
                STD,
            );
        }
        let to_berm = 455.0 - t.p[0];
        plain(&mut t, Bend::Straight, to_berm, STD);

        // 3. Sand berm: a long banked left bend of dry sand.
        let pre_berm = Turtle::at(t.p, t.th);
        st.push(t.station("sand-berm", "SAND BERM", 0.0, STD, 15.0));
        let berm_at = st.len() - 1;
        banked(
            &mut t,
            35.0,
            -90.0,
            STD,
            "circuit-sand-berm",
            Look::DrySand,
            Ground::loose(Cover::Sand.mu(), SoilKind::DrySand.soil()),
            None,
            None,
        );

        // 4.-6. The hill: north, its foot 20 m on.
        let hill = Hill::new();
        let h0 = Turtle::at(t.p, t.th);
        // The stations' lines across the east bypass (`east_bypass`).
        let by = |ds: f64| Some(h0.across(ds, BYPASS_W - LANE - 1.0, BYPASS_W + LANE + 1.0));
        // The berm's end: where the hill's frame starts (inside the bend is round it);
        // on the bypass, beside it.
        st[berm_at].exit = Some(
            Exit::line(t.across(0.0, -STD - 1.0, STD + 1.0))
                .with_alt(by(2.0).unwrap(), [ALT_IN, ALT_OUT]),
        );
        st.push(t.station("hill", "HILL 30%", hill.foot, STD, 15.0));
        st.last_mut().unwrap().alt = by(HILL_ALT_S);
        st.push(t.station("crest", "CREST 40%", hill.top - hill.crest_run, STD, 15.0));
        st.last_mut().unwrap().alt = by(hill.top - hill.crest_run);
        st.push(t.station("ruts", "RUTS", hill.ruts[0], SINGLE, 2.0));
        st.last_mut().unwrap().alt = by(hill.ruts[0]);
        // The ruts' end: past where the bypass is back beside the track (both lines
        // cross it; down the hill's side is round the ruts).
        st.last_mut().unwrap().exit = Some(Exit::line(h0.across(
            RUTS_EXIT,
            -STD - 1.0,
            STD + 2.0 * LANE + 1.0,
        )));
        for k in berm_at..st.len() {
            st[k].alt_reach = [ALT_IN, ALT_OUT];
        }
        // The stop box: half way up the 30 % run, 6 m long, the track's width.
        {
            let mid = hill.climb_mid();
            for ds in [mid - 3.0, mid + 3.0] {
                lines.push((t.ahead(ds, -STD + 0.3), t.ahead(ds, STD - 0.3)));
            }
            for w in [-STD + 0.3, STD - 0.3] {
                lines.push((t.ahead(mid - 3.0, w), t.ahead(mid + 3.0, w)));
            }
        }
        hill.build(&mut t);
        // The sand berm's and the hill's B line: round the outside of the berm and up the
        // hill's east side over a shoulder, with a link from the hill's foot.
        let (berm_line, back_line) =
            east_bypass(&mut t.pieces, &mut t.rows, &mut b_routes, &pre_berm, &h0);
        st[berm_at].alt = Some(berm_line);
        // The ruts' lane line on the bypass: across its leg back west to the track (a car
        // that left the bypass for the land before it, down the hill's bank, missed it;
        // `courses::Rule::lane`).
        st[berm_at + 3].lane = Some(back_line);
        debug_assert_eq!(st[berm_at + 3].key, "ruts");
        plain(
            &mut t,
            Bend::Arc {
                r: 25.0,
                deg: -90.0,
            },
            25.0 * FRAC_PI_2,
            STD,
        );

        // 7. Camber traverse, 20 m along the north side: 50 m at 25 %, the right (north)
        //    side up, twisting in and out over 8 m.
        plain(&mut t, Bend::Straight, 20.0, STD);
        st.push(t.station("camber", "CAMBER 25%", 0.0, STD, 15.0));
        {
            let len = 50.0;
            let rise = CAMBER * 2.0 * STD;
            let back = rise / BANK;
            let w = [-STD, STD, STD + 1.0, STD + 1.0 + back];
            let h = move |s: f64, w: f64| {
                let f = taper(s, len, 8.0);
                let c = if w <= STD {
                    CAMBER * (w + STD)
                } else if w <= STD + 1.0 {
                    rise
                } else {
                    (rise - BANK * (w - STD - 1.0)).max(0.0)
                };
                f * c
            };
            t.frame(
                Bend::Straight,
                len,
                2.0,
                &[8.0, len - 8.0],
                &w,
                h,
                &[
                    zone(
                        [0.0, len],
                        [-STD, STD],
                        "circuit-camber",
                        Look::Loam,
                        hill_loam(),
                    ),
                    zone(
                        [0.0, len],
                        [STD, STD + 1.0 + back],
                        "circuit-bank",
                        Look::Scrub,
                        scrub(),
                    ),
                ],
            );
        }
        // Its end, 5 m on (below it is round it; the R key finds firm level ground
        // short of it).
        st.last_mut().unwrap().exit = Some(Exit::line(t.across(5.0, -STD - 1.0, STD + 1.0)));
        plain(&mut t, Bend::Straight, 25.0, STD);
        for deg in [-30.0, 60.0, -30.0] {
            plain(
                &mut t,
                Bend::Arc { r: 40.0, deg },
                40.0 * f64::to_radians(f64::abs(deg)),
                STD,
            );
        }
        plain(&mut t, Bend::Straight, 30.0, STD);

        // 8. Moguls: 12 m wide, humps of the twister's pitch, holes filled.
        plain(&mut t, Bend::Straight, 15.0, WIDE);
        st.push(t.station("moguls", "MOGULS", 0.0, WIDE, 12.0));
        // (Its B line on the left: beside the field is round it.)
        st.last_mut().unwrap().reach[0] = -1.0;
        let moguls_back;
        {
            // Its B line: a lane round the left of the field, out and back.
            const KEY: &str = "circuit-b-moguls";
            let flat = |t: &mut Turtle, len: f64| {
                lane(t, Bend::Straight, len, KEY, Look::Gravel, gravel())
            };
            let mut m = Turtle::at(t.ahead(-14.0, -WIDE - LANE), t.th);
            flat(&mut m, 1.0);
            corner(&mut m, -90.0, LANE_R, KEY);
            flat(&mut m, MOGUL_OUT);
            corner(&mut m, 90.0, LANE_R, KEY);
            // Its lane line at the run's start and its line near the run's end: a car
            // that left the lane before the run's end, or came onto it after the run's
            // start, missed it (`courses::Rule::lane`).
            st.last_mut().unwrap().lane = Some(m.across(MOGUL_LANE_AT, -LANE - 1.0, LANE + 1.0));
            st.last_mut().unwrap().alt =
                Some(m.across(MOGUL_RUN - MOGUL_LANE_AT, -LANE - 1.0, LANE + 1.0));
            // (Its left outward, its right towards the field.)
            st.last_mut().unwrap().alt_reach = [ALT_OUT, ALT_IN];
            flat(&mut m, MOGUL_RUN);
            corner(&mut m, 90.0, LANE_R, KEY);
            // Its end on the B line: across the way back (open land either side).
            moguls_back = m.across(0.5 * MOGUL_OUT, -LANE - 1.0, LANE + 1.0);
            flat(&mut m, MOGUL_OUT);
            corner(&mut m, -90.0, LANE_R, KEY);
            flat(&mut m, 1.0);
            t.pieces.extend(m.pieces);
            t.rows.extend(m.rows);
            b_routes.push(Route {
                key: "b-moguls",
                pts: m.path.iter().map(|q| q.1).collect(),
            });
        }
        {
            let n = 16;
            let len = TWIST_P * n as f64;
            let half = 4.0 * TWIST_T;
            let ns = n * 8;
            let nw = 8 * 6;
            let s_nodes: Vec<f64> = (0..=ns).map(|i| len * i as f64 / ns as f64).collect();
            let w_nodes: Vec<f64> = (0..=nw)
                .map(|k| -half + 2.0 * half * k as f64 / nw as f64)
                .chain([-WIDE, WIDE])
                .collect();
            t.frame(
                Bend::Straight,
                len,
                len,
                &s_nodes,
                &w_nodes,
                move |s, w| {
                    if w.abs() > half {
                        return 0.0;
                    }
                    let v = (PI * s / TWIST_P).sin() * (PI * w / TWIST_T).sin();
                    MOGUL_A * v.max(0.0)
                },
                &[
                    zone(
                        [0.0, len],
                        [-half, half],
                        "circuit-moguls",
                        Look::Gravel,
                        gravel(),
                    ),
                    zone(
                        [0.0, len],
                        [-WIDE, -half],
                        "circuit-track",
                        Look::Gravel,
                        gravel(),
                    ),
                    zone(
                        [0.0, len],
                        [half, WIDE],
                        "circuit-track",
                        Look::Gravel,
                        gravel(),
                    ),
                ],
            );
        }
        // The field's end, 4 m on (beside it is round it; the R key finds firm level
        // ground short of it). It runs on over the mud chicane's joker, which forks off
        // the track's right edge 0.6 m past the field (over that, a car came out of the
        // field on its way to the joker). On the B line, its way back.
        st.last_mut().unwrap().exit = Some(
            Exit::line(t.across(4.0, -WIDE, WIDE + 2.0 * LANE + 3.0))
                .with_alt(moguls_back, [ALT_OUT; 2]),
        );
        plain(&mut t, Bend::Straight, 15.0, WIDE);
        let to_turn = t.p[0] - 182.0;
        plain(&mut t, Bend::Straight, to_turn, STD);
        // The mud chicane's joker: off the track's right edge in the wide run after the
        // moguls, north, a hairpin (the station's line across it at its middle), south,
        // and onto the B line round the bend's outside.
        let (mud_joker, mud_joker_line) = {
            const KEY: &str = "circuit-b-mud-joker";
            let r = JOKER_R;
            let flat = |t: &mut Turtle, len: f64| {
                lane(t, Bend::Straight, len, KEY, Look::Gravel, gravel())
            };
            let mut j = Turtle::at(t.ahead(-4.0 * r, WIDE + LANE), t.th);
            corner(&mut j, 90.0, r, KEY);
            flat(&mut j, MUD_JOKER_OUT);
            corner(&mut j, -90.0, r, KEY);
            let line = j.across(0.0, -LANE - 1.0, LANE + 1.0);
            corner(&mut j, -90.0, r, KEY);
            flat(&mut j, MUD_JOKER_OUT + WIDE - STD);
            corner(&mut j, 90.0, r, KEY);
            t.pieces.extend(j.pieces);
            t.rows.extend(j.rows);
            (j.path.iter().map(|q| q.1).collect::<Vec<_>>(), line)
        };
        // The bend into the mud, the mud chicane's B line on its outside (gravel).
        let mud_lane_s0 = t.s;
        {
            let len = 20.0 * FRAC_PI_2;
            t.frame(
                Bend::Arc {
                    r: 20.0,
                    deg: -90.0,
                },
                len,
                1.5,
                &[],
                &[],
                |_, _| 0.0,
                &[
                    zone(
                        [0.0, len],
                        [-STD, STD],
                        "circuit-track",
                        Look::Gravel,
                        gravel(),
                    ),
                    zone(
                        [0.0, len],
                        [STD, STD + 2.0 * LANE],
                        "circuit-b-mud",
                        Look::Gravel,
                        gravel(),
                    ),
                ],
            );
        }

        // 9. Mud chicane: 40 m of mud 15 cm deep, three cone gates set off the line, then
        //    a tight banked right hairpin on 3 m single track.
        st.push(t.station("mud", "MUD CHICANE", 0.0, STD, 2.0));
        // Its B line on the right: 3 m of clay beside the mud, joining the hairpin on its
        // inside. Its lines across the lane: the gates' (the station's is on its joker).
        let mud_lane = |t: &Turtle, s: f64| Some(t.across(s, STD, STD + 2.0 * LANE + 1.0));
        st.last_mut().unwrap().alt = Some(mud_joker_line);
        // (Its hairpin turns left: its inside on the left.)
        st.last_mut().unwrap().alt_reach = [ALT_IN, ALT_OUT];
        // (The clay lane on the right counts only after the joker.)
        st.last_mut().unwrap().reach[1] = -1.0;
        // The chicane's end, before the hairpin (beside the chicane is round it); on the
        // B line across the clay lane.
        st.last_mut().unwrap().exit = Some(
            Exit::line(t.across(MUD_EXIT, -STD - 1.0, STD))
                .reach([ALT_OUT, 0.0])
                .with_alt(mud_lane(&t, MUD_EXIT).unwrap(), [0.0, ALT_OUT]),
        );
        {
            let len = 40.0;
            for (k, off) in [(0, -1.3), (1, 1.3), (2, -1.3)] {
                let s = 10.0 + 10.0 * k as f64;
                let (a, b) = (t.ahead(s, off - 1.5), t.ahead(s, off + 1.5));
                cones.extend([a, b]);
                gates.push(Gate {
                    a,
                    b,
                    alt: mud_lane(&t, s),
                });
            }
            t.frame(
                Bend::Straight,
                len,
                len,
                &[],
                &[],
                |_, _| 0.0,
                &[
                    zone([0.0, len], [-STD, STD], "circuit-mud", Look::Mud, mud()),
                    zone(
                        [0.0, len],
                        [STD, STD + 2.0 * LANE],
                        "circuit-b-mud",
                        Look::Clay,
                        lane_clay(),
                    ),
                ],
            );
        }
        b_routes.push(Route {
            key: "b-mud",
            pts: mud_joker
                .into_iter()
                .chain(t.beside(mud_lane_s0, t.s, STD + LANE))
                .collect(),
        });
        banked(
            &mut t,
            9.0,
            180.0,
            SINGLE,
            "circuit-mud-hairpin",
            Look::Loam,
            hairpin_loam(),
            None,
            Some(MUD_APRON),
        );

        // 10. Log steps up (15, 20, 25 cm) north, then a banked left hairpin falling back
        //     to the land onto the home straight.
        let logs_lane: Vec<[f64; 2]>;
        // (Its start point 3 m on, past the mud hairpin's end: out of the mud.)
        st.push(t.station("logs", "LOG STEPS", 0.0, STD, -3.0));
        // (Its lane on the left counts only through the joker off the home straight.)
        // (Its hairpin turns right: its inside on the right.)
        st.last_mut().unwrap().alt_reach = [ALT_OUT, ALT_IN];
        {
            let len = 40.0;
            let y = |s: f64| {
                let mut y = 0.0;
                for (k, d) in LOGS.iter().enumerate() {
                    let at = 8.0 * (k + 1) as f64;
                    y += d * ((s - at) / FACE).clamp(0.0, 1.0);
                }
                y
            };
            let top: f64 = LOGS.iter().sum();
            // The B line on the left: a lane with each step ramped at the Test Yard
            // ramp's grade, each ramp ending where its log's face does (level with the
            // logs between), joined to the track by a strip as wide as the bank it
            // replaces (sloping where a ramp runs ahead of a log). Past the last step it
            // runs level with the top, then falls at the bank's slope to meet the log
            // hairpin's inside bank at the frame's end: a car merges onto the top first.
            let blend = top / BANK;
            let lane_in = -STD - blend;
            let lane_out = lane_in - 2.0 * LANE;
            // Its line on the lane's side to the lane's inner edge (a wide line over the
            // blend strip counts); its end past the last step, before the hairpin (a cut
            // across the land inside the hairpin is round it), from the lane's inner edge;
            // between them a fence along that edge, so that the A line does not count over
            // the lane; and on the lane, a line before its last ramp, which the B line
            // crosses before its joker.
            let logs = st.last_mut().unwrap();
            logs.reach[0] = blend - 1.0;
            logs.fence = Some([t.ahead(0.0, lane_in), t.ahead(LOGS_EXIT, lane_in)]);
            logs.lane = Some(t.across(20.0, lane_out - 1.0, lane_in));
            let yb = move |s: f64| {
                let mut y = 0.0;
                for (k, d) in LOGS.iter().enumerate() {
                    let end = 8.0 * (k + 1) as f64 + FACE;
                    let run = d / RAMP_GRADE;
                    y += d * ((s - end + run) / run).clamp(0.0, 1.0);
                }
                y.min(BANK * (len - s)).max(0.0)
            };
            let mut sb = Vec::new();
            let mut w: Vec<f64> = vec![-STD, STD, lane_in, lane_out, lane_out - blend];
            let mut acc = 0.0;
            for (k, d) in LOGS.iter().enumerate() {
                let at = 8.0 * (k + 1) as f64;
                sb.extend([at, at + FACE, at + FACE - d / RAMP_GRADE]);
                acc += d;
                w.push(STD + acc / BANK);
            }
            sb.extend([len - blend]);
            let h = move |s: f64, w: f64| {
                if w >= -STD {
                    (y(s) - BANK * (w.abs() - STD).max(0.0)).max(0.0)
                } else if w >= lane_in {
                    let f = (-STD - w) / blend;
                    y(s) * (1.0 - f) + yb(s) * f
                } else {
                    yb(s) * ((w - lane_out + blend) / blend).clamp(0.0, 1.0)
                }
            };
            // (From a metre before the station's line; the station's line across the B
            // line is on its joker, off the home straight.)
            logs_lane = (-1..=38)
                .map(|k| t.ahead(k as f64, lane_in - LANE))
                .collect();
            let mut zones = Vec::new();
            let bank = STD + top / BANK;
            let mut s0 = 0.0;
            for k in 0..3 {
                let at = 8.0 * (k + 1) as f64;
                zones.push(zone(
                    [s0, at],
                    [-STD, STD],
                    "circuit-logs",
                    Look::Gravel,
                    gravel(),
                ));
                zones.push(zone(
                    [at, at + FACE],
                    [-STD, STD],
                    "circuit-logs",
                    Look::Wood,
                    gravel(),
                ));
                s0 = at + FACE;
            }
            zones.push(zone(
                [s0, len],
                [-STD, STD],
                "circuit-logs",
                Look::Gravel,
                gravel(),
            ));
            zones.push(zone(
                [0.0, len],
                [lane_out, -STD],
                "circuit-b-logs",
                Look::Gravel,
                gravel(),
            ));
            zones.push(zone(
                [0.0, len],
                [lane_out - blend, lane_out],
                "circuit-bank",
                Look::Scrub,
                scrub(),
            ));
            zones.push(zone(
                [0.0, len],
                [STD, bank],
                "circuit-bank",
                Look::Scrub,
                scrub(),
            ));
            t.frame(Bend::Straight, len, len, &sb, &w, h, &zones);
            banked(
                &mut t,
                12.0,
                -180.0,
                STD,
                "circuit-log-hairpin",
                Look::Gravel,
                gravel(),
                Some((top, 0.0)),
                None,
            );
        }
        // Home straight back to the line. The log steps' end, for both lines, where the
        // log hairpin meets it, before the joker's fork: a cut from the steps or their
        // lane across the land, to the straight or to the joker, is round it.
        // (On the inside to the hairpin's centre, 12 m: the B line comes round from the
        // lane on the hairpin's inside, about 6 m from its centre.)
        let logs_end = Exit {
            shared: true,
            ..Exit::line(t.across(0.0, -12.0, WIDE + 1.0)).reach([0.0, ALT_OUT])
        };
        st.iter_mut().find(|s| s.key == "logs").unwrap().exit = Some(logs_end);
        let s_home = t.s;
        let home = START[1] - t.p[1];
        plain(&mut t, Bend::Straight, home, WIDE);
        let length = t.s;
        // The log steps' joker: off the home straight's left edge, east into the infield,
        // a hairpin (the station's line across it at its middle), west and back onto the
        // straight. Their B line: the ramped lane, the hairpin and the straight to here,
        // the joker.
        {
            const KEY: &str = "circuit-b-logs-joker";
            let r = JOKER_R;
            let flat = |t: &mut Turtle, len: f64| {
                lane(t, Bend::Straight, len, KEY, Look::Gravel, gravel())
            };
            let mut j = Turtle::at(t.ahead(-LOGS_JOKER_AT, -WIDE - LANE), t.th);
            corner(&mut j, -90.0, r, KEY);
            flat(&mut j, LOGS_JOKER_OUT);
            corner(&mut j, 90.0, r, KEY);
            let line = j.across(0.0, -LANE - 1.0, LANE + 1.0);
            corner(&mut j, 90.0, r, KEY);
            flat(&mut j, LOGS_JOKER_OUT);
            corner(&mut j, -90.0, r, KEY);
            let logs = st.iter_mut().find(|s| s.key == "logs").unwrap();
            logs.alt = Some(line);
            let s_fork = length - LOGS_JOKER_AT;
            let lane_end = *logs_lane.last().unwrap();
            let from = t
                .path
                .iter()
                .filter(|q| q.0 < s_home)
                .min_by(|a, b| {
                    let d = |q: &(f64, [f64; 2], f64)| {
                        (q.1[0] - lane_end[0]).hypot(q.1[1] - lane_end[1])
                    };
                    d(a).total_cmp(&d(b))
                })
                .unwrap()
                .0;
            let pts = logs_lane
                .iter()
                .copied()
                .chain(
                    t.path
                        .iter()
                        .filter(|q| q.0 > from + 2.0 && q.0 < s_fork - 1.0)
                        .map(|q| q.1),
                )
                .chain(j.path.iter().map(|q| q.1))
                .collect();
            t.pieces.extend(j.pieces);
            t.rows.extend(j.rows);
            b_routes.push(Route { key: "b-logs", pts });
        }

        // The way in from the gate: gravel from the wall to the home straight.
        t.pieces.push(Piece::grid(
            "circuit-gate",
            Kind::Course,
            Look::Gravel,
            gravel(),
            vec![BOUNDS[0], START[0] - WIDE],
            vec![GATE_Z[0], GATE_Z[1]],
            vec![0.0; 4],
            None,
            None,
        ));
        // Start/finish line and posts.
        let s0 = &st[0];
        lines.push((s0.a, s0.b));
        let posts = [
            [START[0] - WIDE - 1.5, START[1]],
            [START[0] + WIDE + 1.5, START[1]],
        ];
        Circuit {
            area: {
                let mut pieces = t.pieces;
                // (Tests measure the cuts across the land as it was too: no windrows, the
                // land the scrub's bottomless loam.)
                if cfg!(test) && std::env::var_os("M7_TEST_NO_ROWS").is_some() {
                    Area::with_pieces(pieces, BOUNDS, scrub(), Look::Scrub)
                } else {
                    lay_rows(&mut pieces, &t.rows, BOUNDS);
                    Area::with_pieces(pieces, BOUNDS, infield(), Look::Scrub)
                }
            },
            stations: st,
            cones,
            gates,
            lines,
            posts,
            length,
            routes: std::iter::once(Route {
                key: "main",
                pts: t.path.iter().map(|q| q.1).collect(),
            })
            .chain(b_routes)
            .collect(),
        }
    }

    /// Named start points: "circuit" (on the home straight before the line, facing
    /// south) and "circuit-KEY" before each station after the start line (one name for
    /// each place: the line's own is "circuit").
    pub fn start(&self, name: &str) -> Option<([f64; 2], f64)> {
        let name = name.trim().to_ascii_lowercase();
        let key = if name == "circuit" {
            self.stations[0].key
        } else {
            name.strip_prefix("circuit-")
                .filter(|k| *k != self.stations[0].key)?
        };
        self.stations
            .iter()
            .find(|s| s.key == key)
            .map(|s| (s.start, s.yaw))
    }

    pub fn start_names(&self) -> Vec<String> {
        std::iter::once("circuit".to_string())
            .chain(
                self.stations[1..]
                    .iter()
                    .map(|s| format!("circuit-{}", s.key)),
            )
            .collect()
    }
}

impl Default for Circuit {
    fn default() -> Self {
        Circuit::new()
    }
}

/// The hill's long profile (s from the frame's start, north).
/// The hill's stop box (its middle) and the ruts' end, along the straight from the hill's
/// station line [m] (for the tests that drive it).
#[cfg(test)]
pub fn hill_stop_box_u() -> f64 {
    let h = Hill::new();
    h.climb_mid() - h.foot
}

#[cfg(test)]
pub fn hill_ruts_end_u() -> f64 {
    let h = Hill::new();
    h.ruts[1] - h.foot
}

struct Hill {
    len: f64,
    foot: f64,
    ease: f64,
    climb_run: f64,
    crest_run: f64,
    top: f64,
    descent_run: f64,
    /// The ruts' run: from, to.
    ruts: [f64; 2],
}

impl Hill {
    fn new() -> Hill {
        let (foot, ease, climb_run, crest_run, descent_run) = (20.0, 4.0, 24.0, 2.5, 36.0);
        let top = foot + ease + climb_run + crest_run;
        let down_end = top + crest_run + descent_run + ease;
        Hill {
            len: down_end + 97.0,
            foot,
            ease,
            climb_run,
            crest_run,
            top,
            descent_run,
            ruts: [top + crest_run + 3.0, top + crest_run + descent_run],
        }
    }

    fn climb_mid(&self) -> f64 {
        self.foot + self.ease + 0.5 * self.climb_run
    }

    /// Long profile: (s, y) breakpoints, linear between.
    fn profile(&self) -> Vec<(f64, f64)> {
        let mut p = vec![(0.0, 0.0), (self.foot, 0.0)];
        let mut s = self.foot;
        let mut y = 0.0;
        for (run, g) in [
            (self.ease, 0.5 * CLIMB),
            (self.climb_run, CLIMB),
            (self.crest_run, CREST),
            (self.crest_run, -CREST),
            (self.descent_run, -DESCENT),
        ] {
            s += run;
            y += run * g;
            p.push((s, y));
        }
        // Ease out to the land.
        s += self.ease;
        p.push((s, 0.0));
        p.push((self.len, 0.0));
        p
    }

    fn build(&self, t: &mut Turtle) {
        let prof = self.profile();
        let peak = prof.iter().fold(0.0f64, |a, p| a.max(p.1));
        let down = self.top + self.crest_run;
        let hill_end = prof[prof.len() - 2].0;
        let half = move |s: f64| if s > down { SINGLE } else { STD };
        // Ruts: the training area's track and bottoms, `LOOP_RUT_D` deep, deepening over
        // 3 m at either end. (Tests try other depths.)
        let rut_d = if cfg!(test) {
            std::env::var("M7_TEST_RUT_D")
                .ok()
                .and_then(|x| x.parse().ok())
                .unwrap_or(LOOP_RUT_D)
        } else {
            LOOP_RUT_D
        };
        let (a, b) = (
            0.5 * RUT_TRACK - 0.5 * RUT_BOTTOM,
            0.5 * RUT_TRACK + 0.5 * RUT_BOTTOM,
        );
        let wall = 0.10;
        let ruts = self.ruts;
        let rut = move |s: f64, w: f64| {
            let along = ((s - ruts[0]) / 3.0)
                .min((ruts[1] - s) / 3.0)
                .clamp(0.0, 1.0);
            let x = w.abs();
            let across = if x <= a - wall || x >= b + wall {
                0.0
            } else if x < a {
                (x - (a - wall)) / wall
            } else if x <= b {
                1.0
            } else {
                (b + wall - x) / wall
            };
            -rut_d * along * across
        };
        let ys: Vec<(f64, f64)> = prof.clone();
        let y = move |s: f64| {
            for w in ys.windows(2) {
                if s <= w[1].0 {
                    let t = ((s - w[0].0) / (w[1].0 - w[0].0)).clamp(0.0, 1.0);
                    return w[0].1 + t * (w[1].1 - w[0].1);
                }
            }
            0.0
        };
        // The banks: from the track's edge straight down to the land at a fixed line
        // either side (as wide as the 1 : 1.5 bank under the peak needs), so the toe is
        // the piece's straight edge and no fold runs diagonally across the lattice (a
        // bank clamped at the land's level, its toe moving with the height, would meet
        // the land in a saw edge of 1 m teeth). Steepest under the peak (1 : 1.5 or
        // gentler, the width rounded up to a metre), gentler as the hill falls away.
        let bank = (peak / BANK).ceil();
        let edge = STD + bank;
        let h = move |s: f64, w: f64| {
            let hw = half(s);
            if w.abs() <= hw {
                y(s) + rut(s, w)
            } else {
                y(s) * ((edge - w.abs()) / (edge - hw)).clamp(0.0, 1.0)
            }
        };
        let mut w = vec![-(b + wall), -b, -a, -(a - wall), a - wall, a, b, b + wall];
        let mut k = SINGLE;
        while k <= STD + bank + 1e-9 {
            w.extend([-k, k]);
            k += 1.0;
        }
        w.extend([-STD, STD]);
        let mut sb: Vec<f64> = prof.iter().map(|p| p.0).collect();
        sb.extend(ruts);
        sb.extend([ruts[0] + 3.0, ruts[1] - 3.0]);
        let (f, hl) = (self.foot, hill_end);
        let zones = [
            zone(
                [0.0, f],
                [-STD, STD],
                "circuit-track",
                Look::Gravel,
                gravel(),
            ),
            zone(
                [f, down],
                [-STD, STD],
                "circuit-hill",
                Look::Loam,
                hill_loam(),
            ),
            zone(
                [down, hl],
                [-SINGLE, SINGLE],
                "circuit-ruts",
                Look::Loam,
                Ground::loose(Cover::Grass.mu(), SoilKind::WetLoam.soil()),
            ),
            zone(
                [hl, self.len],
                [-STD, STD],
                "circuit-track",
                Look::Gravel,
                gravel(),
            ),
            zone(
                [f, down],
                [-edge, -STD],
                "circuit-bank",
                Look::Scrub,
                scrub(),
            ),
            zone([f, down], [STD, edge], "circuit-bank", Look::Scrub, scrub()),
            zone(
                [down, hl],
                [-edge, -SINGLE],
                "circuit-bank",
                Look::Scrub,
                scrub(),
            ),
            zone(
                [down, hl],
                [SINGLE, edge],
                "circuit-bank",
                Look::Scrub,
                scrub(),
            ),
        ];
        t.frame(Bend::Straight, self.len, 1.0, &sb, &w, h, &zones);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Layout;
    use m7_physics::Terrain;

    #[test]
    fn lap_closes_and_measures() {
        let c = Circuit::new();
        println!("lap {:.1} m, {} pieces", c.length, c.area.pieces.len());
        for s in &c.stations {
            println!("  {:10} at {:7.1} m  start {:?}", s.key, s.s, s.start);
        }
        assert!((1200.0..1400.0).contains(&c.length), "{}", c.length);
        assert_eq!(c.stations.len(), 10);
        // The last frame ends on the line: the home straight's last piece reaches it.
        let home = c
            .area
            .pieces
            .iter()
            .filter(|p| p.key == "circuit-track")
            .last()
            .unwrap();
        let end = home.world(*home.xs.last().unwrap(), 0.0);
        assert!(
            (end[0] - START[0]).abs() < 1e-6 && (end[1] - START[1]).abs() < 1e-6,
            "{end:?}"
        );
    }

    /// Points on a lattice offset from round figures (never on a piece's edge).
    fn samples(c: &Circuit, step: f64) -> Vec<[f64; 2]> {
        let b = c.area.bounds;
        let mut v = Vec::new();
        let mut x = b[0] + 0.0137;
        while x < b[1] {
            let mut z = b[2] + 0.0291;
            while z < b[3] {
                v.push([x, z]);
                z += step;
            }
            x += step;
        }
        v
    }

    #[test]
    fn pieces_do_not_overlap_and_stay_inside() {
        let c = Circuit::new();
        let b = c.area.bounds;
        for p in &c.area.pieces {
            let r = p.rect();
            assert!(
                r[0] >= b[0] - 1e-9 && r[1] <= b[1] && r[2] >= b[2] && r[3] <= b[3],
                "{} {r:?}",
                p.key
            );
        }
        let mut n = 0;
        for q in samples(&c, 0.37) {
            let k = c
                .area
                .pieces
                .iter()
                .filter(|p| p.contains(q[0], q[1]))
                .count();
            assert!(k <= 1, "{k} pieces at {q:?}");
            n += k;
        }
        assert!(n > 10_000, "{n}");
    }

    #[test]
    fn ground_is_continuous() {
        // Next to every sample, 5 mm east and south. On the log steps: no jump bigger
        // than their faces (a 25 cm step over 2 cm: 6.25 cm in 5 mm). Everywhere else
        // the ground is held tight: the steepest there is the ruts' walls (20 cm over
        // 10 cm: 1 cm in 5 mm), so 12 mm allows nothing steeper.
        let c = Circuit::new();
        let t = Layout::parking_lot().terrain();
        let on_logs = |x: f64, z: f64| {
            c.area
                .piece_at(x, z)
                .is_some_and(|p| p.key == "circuit-logs")
        };
        let mut worst: [(f64, [f64; 2]); 2] = [(0.0, [0.0; 2]); 2];
        for q in samples(&c, 0.29) {
            let h = t.height(q[0], q[1]);
            for d in [[0.005, 0.0], [0.0, 0.005]] {
                let p = [q[0] + d[0], q[1] + d[1]];
                let j = (t.height(p[0], p[1]) - h).abs();
                let k = (on_logs(q[0], q[1]) || on_logs(p[0], p[1])) as usize;
                if j > worst[k].0 {
                    worst[k] = (j, q);
                }
            }
        }
        println!(
            "largest change over 5 mm: {:.4} m at {:?}; on the log steps {:.4} m at {:?}",
            worst[0].0, worst[0].1, worst[1].0, worst[1].1
        );
        assert!(worst[0].0 < 0.012, "off the logs: {:?}", worst[0]);
        assert!(worst[1].0 < 0.07, "the logs: {:?}", worst[1]);
        // The log steps themselves, walked up their middle every millimetre: each face
        // its step over 2 cm and no more, the top the three steps' sum.
        let lg = c.stations.iter().find(|s| s.key == "logs").unwrap();
        let m = [0.5 * (lg.a[0] + lg.b[0]), 0.5 * (lg.a[1] + lg.b[1])];
        let f = [lg.yaw.cos(), -lg.yaw.sin()];
        let at = |s: f64| t.height(m[0] + s * f[0], m[1] + s * f[1]);
        assert!(on_logs(m[0] + 4.0 * f[0], m[1] + 4.0 * f[1]));
        let mut steepest: f64 = 0.0;
        let mut s = 0.0;
        while s < 40.0 {
            steepest = steepest.max((at(s + 0.005) - at(s)).abs());
            s += 0.001;
        }
        let face = LOGS.iter().fold(0.0, |a: f64, &d| a.max(d)) * 0.005 / FACE;
        println!("log steps: steepest {steepest:.4} m in 5 mm (a face: {face:.4})");
        assert!((steepest - face).abs() < 1e-6, "{steepest} {face}");
        let rise = at(39.0) - at(1.0);
        assert!((rise - LOGS.iter().sum::<f64>()).abs() < 1e-9, "{rise}");
        // Across the place's border and the gate: the lot's level.
        assert_eq!(t.height(BOUNDS[0] + 1e-3, -8.0), 0.0);
        assert_eq!(t.height(BOUNDS[1] - 1e-3, 0.0), 0.0);
    }

    #[test]
    fn heights_and_grounds() {
        let c = Circuit::new();
        let t = Layout::parking_lot().terrain();
        let at = |key: &str| c.stations.iter().find(|s| s.key == key).unwrap().clone();
        // Hill: north along x = 490 from z = 85; its peak about 9 m.
        let hill = at("hill");
        let x = hill.a[0] + 0.5 * (hill.b[0] - hill.a[0]);
        let mut peak: f64 = 0.0;
        let mut z = hill.a[1];
        while z > hill.a[1] - 90.0 {
            peak = peak.max(t.height(x, z));
            z -= 0.1;
        }
        println!("hill peak {peak:.2} m");
        assert!((8.5..9.5).contains(&peak), "{peak}");
        // 30 % on the climb, either side of the stop box.
        let z0 = hill.a[1] - 4.0 - 6.0;
        let g = (t.height(x, z0 - 4.0) - t.height(x, z0)) / 4.0;
        assert!((g - CLIMB).abs() < 1e-9, "{g}");
        // Ruts 20 cm deep on the way down.
        let ruts = at("ruts");
        let zr = ruts.a[1] - 10.0;
        let floor = t.height(x, zr);
        let groove = t.height(x + 0.5 * RUT_TRACK, zr);
        assert!(
            (floor - groove - LOOP_RUT_D).abs() < 1e-6,
            "{floor} {groove}"
        );
        // Splash 30 cm down in the middle, its wet gravel bed rigid.
        let sp = at("splash");
        let m = [sp.a[0] + 10.0 + SPLASH_MARGIN, 0.5 * (sp.a[1] + sp.b[1])];
        assert!((t.height(m[0], m[1]) + SPLASH_D).abs() < 1e-9);
        assert!(t.ground_near(m[0], m[1], 0.0).soil.is_none());
        // Camber 25 % across.
        let cb = at("camber");
        let (xm, zm) = (cb.a[0] - 25.0, 0.5 * (cb.a[1] + cb.b[1]));
        let cg = (t.height(xm, zm - 1.0) - t.height(xm, zm + 1.0)) / 2.0;
        assert!((cg - CAMBER).abs() < 1e-9, "{cg}");
        // Logs: three steps up, 60 cm in all.
        let lg = at("logs");
        let xl = 0.5 * (lg.a[0] + lg.b[0]);
        let top = t.height(xl, lg.a[1] - 30.0);
        assert!((top - 0.60).abs() < 1e-9, "{top}");
        // Mud 15 cm deep, the land loose gravel and soil (a sandy loam layer), the track
        // rigid gravel.
        let md = at("mud");
        let g = t.ground_near(0.5 * (md.a[0] + md.b[0]), md.a[1] + 20.0, 0.0);
        assert_eq!(g.soil.unwrap().depth, MUD_PIT_DEPTH);
        assert_eq!(t.ground_near(300.0, 0.0, 0.0), infield());
        assert_eq!(t.ground_near(START[0], START[1] + 20.0, 0.0), gravel());
    }

    #[test]
    fn start_points_on_the_track() {
        let c = Circuit::new();
        for n in c.start_names() {
            let (p, _) = c.start(&n).unwrap();
            assert!(c.area.piece_at(p[0], p[1]).is_some(), "{n} at {p:?}");
        }
        assert!(c.start("circuit-nowhere").is_none());
        // One name for each place: the start line's is "circuit".
        assert!(c.start("circuit-start").is_none());
        assert!(!c.start_names().iter().any(|n| n == "circuit-start"));
    }
}
