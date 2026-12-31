//! The Scrub Loop: an off-road circuit outside the parking lot's east wall, through a gate
//! in it (plain data, no Bevy). A closed dirt lap of about 1.4 km over rolling land, in
//! the manner of a club motocross or rallycross track: sweeping bends of changing radius,
//! esses, two hairpins, a ford, a banked sandy bowl, a row of whoops, a climb to a
//! hilltop and a drop from it, a short rutted stretch, and one harder way for those who
//! want it (the Trial: through a bog and straight over the knoll the lap goes round).
//!
//! The ground is one height field (`field::Field`): the open land in 4 m facets, the
//! track and what lies along it cut finer. Its triangles are both the physics' ground
//! and the drawn ground. The lap is a smooth closed curve (a uniform cubic B-spline
//! through hand-set points: position, height, half width); the field's heights come from
//! where a point lies across the nearest way (`Geo::height`):
//!
//! - on the track, the way's own height there, leaning into a bend (`BANK_MAX`), with
//!   the stretch's own shape on it (the ford's dip, the whoops, the ruts);
//! - beyond its edge a verge, then a windrow (the low bank of loose dirt a grader leaves
//!   along a dirt track), which on the outside of a tight bend grows into a berm;
//! - under and beyond the windrow the ground blends over to the land (`BLEND`), which is
//!   higher here and lower there: the track runs in shallow cuts and on low fills.
//!
//! The land is made from the ways themselves (their heights spread by distance, `Geo::land`)
//! with broad swells on top, and falls to the lot's level (0) at the place's bounds.
//! Edges, verges and windrows wander a little along the way (`wander`), so no edge is
//! ruled.
//!
//! Coordinates: world X east, Z south, as the lot. The lap runs south down the home
//! straight past the gate, east along the south side, back west and east again through
//! the infield, north up the hill in the east, and west down it and round the knoll.
//!
//! Figures and their basis (the place is designed here: these are course-design choices
//! unless said; nothing is a sourced measurement of a real track):
//! - Track widths: 9 m on the home straight and in the bowl, 7 to 8 m elsewhere, 4.8 m
//!   on the Trial (choices).
//! - Track: rigid, dry packed gravel (`PACKED_GRAVEL_MU`), as the training area's yard.
//! - Land and verges: loose gravel and soil over a firm bed (`INFIELD_DEPTH` of the sandy
//!   loam; ESTIMATE, read off a photo of such a track).
//! - Windrows: `ROW_H` high on a `ROW_W` base a verge out from the edge, the height and
//!   the line varying along (ESTIMATE, see the constants); berms `BERM_H` high.
//! - Ford: `FORD_D` deep. NOT MODELLED: water (the physics has none: no drag, buoyancy
//!   or wading depth), so it drives as a dip with a firm wet bed of the gravel's friction
//!   (ASSUMED: no figure for wet gravel found).
//! - Grades: set by the heights given to the lap's points; the steepest of the lap and
//!   of the Trial are measured in the tests, not set here.
//! - Soft ground on the lap is thin over a firm bed (the sand of the bowl, the wet loam
//!   after the ford and in the ruts): depths are choices, to be settled by driving every
//!   car round (`course_tests`). The Trial's bog is the training mud pit's mud.

use crate::field::{Field, Surface, BLOCK};
use crate::training::{Area, Look, MUD_PIT_DEPTH, RUT_BOTTOM, RUT_TRACK};
use m7_physics::{Ground, SoilKind};
use m7_scene::format::Cover;

/// x of the lot's east wall, inner face.
pub const WALL_X: f64 = 100.0;
/// The gate in the east wall (z range) [m]: clear of the self-test's run into the wall
/// at z = 4 (`selftest`, "wall").
pub const GATE_Z: [f64; 2] = [-14.0, -2.0];
/// The place: x0, x1, z0, z1 (x0 the wall's outer face).
pub const BOUNDS: [f64; 4] = [WALL_X + 0.6, 520.0, -165.0, 150.0];
/// The start/finish line: on the home straight, south of the gate's way in.
pub const START: [f64; 2] = [128.0, 10.0];
/// Half width of the home straight [m].
pub const WIDE: f64 = 4.5;
/// Radius of a start/finish post [m] (a steel post, as drawn).
pub const POST_R: f64 = 0.15;

/// The Scrub Loop in the table of timed places (`challenges`): laps from the start box,
/// stations along the lap.
pub const PLACE: crate::challenges::PlaceDef = crate::challenges::PlaceDef {
    place: crate::challenges::Place::Circuit,
    key: "circuit",
    label: "SCRUB LOOP",
    record_word: "LOOP",
    missed: ["STATION", "STATIONS"],
    armed: "cross the line to start",
    lot: Some(crate::challenges::Challenge {
        area: || &Circuit::shared().area,
        // (The course, the starts and the board from the loop's file, `circuit.json`; the
        // ways the spots lie on are the ground's, `place_ground`.)
        course: |at| crate::challenges::lot_course(crate::challenges::Place::Circuit, at),
        starts: || {
            crate::challenge_file::lot(crate::challenges::Place::Circuit)
                .starts
                .clone()
        },
        board: || crate::challenges::lot_board(crate::challenges::Place::Circuit),
    }),
};

/// Windrows: the low rounded banks of loose graded dirt along both edges of every way
/// (the spoil a grader pushes to the sides of a dirt track): mean height and width at
/// the base [m]. ESTIMATE: club motocross and grass-track practice puts them a few tens
/// of centimetres high and 1 to 2 m wide; 0.4 m on 2.5 m was measured on the lap before
/// this one as the size a car running wide is not trapped by, and the owner accepted it.
/// Here the height varies along the way by `ROW_VARY` of it (a choice, for the look).
// (As the field has them, on 1 m cells: a crest stands at 71 to 100 % of its height,
// by where the cells' nodes fall across its 2.5 m base; with `ROW_VARY`, about 0.15 to
// 0.39 m.)
pub const ROW_H: f64 = 0.30;
pub const ROW_W: f64 = 2.5;
const ROW_VARY: f64 = 0.30;
/// The verge between a way's edge and its windrow's foot [m], and how much it varies
/// (choices; the spoil lies a little off the running line's edge).
pub const ROW_VERGE: f64 = 1.0;
const VERGE_VARY: f64 = 0.35;
/// How far a track edge wanders either way [m] (a choice, for the look).
const EDGE_VARY: f64 = 0.30;
/// Loose dirt depth of a windrow [m] (ESTIMATE: graded spoil, not compacted).
const ROW_DEPTH: f64 = 0.10;
/// Berms, on the outside of bends tighter than `BERM_R[0]` (full from `BERM_R[1]`) [m]:
/// the windrow grown to this height on this base, its foot `BERM_VERGE` from the edge.
/// ESTIMATE of a worn-in motocross berm; choices.
pub const BERM_H: f64 = 0.6;
const BERM_W: f64 = 6.0;
const BERM_VERGE: f64 = 0.2;
const BERM_R: [f64; 2] = [45.0, 24.0];
/// Past a windrow's foot the ground is the land's within this [m] (a choice).
pub const BLEND: f64 = 4.0;
/// The track leans into a bend by its curvature times this, at most `BANK_MAX` (rise
/// over run across; choices: a graded dirt bend is laid a little in).
const BANK_GAIN: f64 = 1.6;
const BANK_MAX: f64 = 0.05;
/// The land's loose layer [m]. ESTIMATE: graded ground beside a dirt track, loose gravel
/// and soil a few centimetres deep over the compacted bed (read off a
/// photo: gravel and soil). The sandy loam stands in for it (no tabled gravel soil).
/// ASSUMED: 3 cm, no source gives the depth of such a layer.
pub const INFIELD_DEPTH: f64 = 0.03;
/// The ford's depth [m] (a choice).
pub const FORD_D: f64 = 0.15;
/// The whoops: rollers this high from trough to crest, this far apart [m] (choices: low
/// enough for every car at a careful pace, to be checked by driving them).
pub const WHOOP_H: f64 = 0.13;
pub const WHOOP_PITCH: f64 = 6.0;
/// The ruts' depth [m], with the training area's track and bottoms (`RUT_TRACK`,
/// `RUT_BOTTOM`). A course-design choice after the owner's note "too deep" on the lap
/// before this one: a hand's depth, as a dry track's are. Their walls run over
/// `RUT_WALL` [m] (a choice: the field's finest cells are 0.25 m).
pub const LOOP_RUT_D: f64 = 0.05;
const RUT_WALL: f64 = 0.25;
/// The off-camber stretch of the drop: the track leans out of its bend by this (rise
/// over run; a choice).
pub const SIDEHILL: f64 = 0.08;
/// Thin soft layers on the lap, over a firm bed [m] (choices, see the module notes).
const SAND_DEPTH: f64 = 0.04;
const WET_LOAM_DEPTH: f64 = 0.03;
/// The Trial's climb: loam this deep over firm ground [m] (a choice).
pub const LOAM_DEPTH: f64 = 0.10;
/// The spectators' bank east of the home straight: where its ridge runs (x; z from, to),
/// how high and how wide at the base [m] (choices).
pub const BANK_RIDGE: (f64, [f64; 2]) = (153.0, [-38.0, 26.0]);
pub const BANK_H: f64 = 1.8;
const BANK_HALF: f64 = 8.0;
/// The spectators' rail on the bank: its x and its ends (z) [m]; the marshals' hut: its
/// middle and half its size (x, z) [m] (choices; `circuit_view` draws them, `solids`
/// makes them solid).
pub const RAIL: (f64, [f64; 2]) = (
    BANK_RIDGE.0 - 2.5,
    [BANK_RIDGE.1[0] + 10.0, BANK_RIDGE.1[1] - 14.0],
);
pub const HUT: ([f64; 2], [f64; 2]) = ([BANK_RIDGE.0, BANK_RIDGE.1[1] - 7.0], [1.0, 1.2]);
/// The dry land's outline: it gives way to the grass outside between `OUTLINE[0]` and
/// `OUTLINE[1]` m inside the bounds (wandering, `outside`), over `OUTLINE[2]` m
/// (choices, for the look: no ruled edge).
const OUTLINE: [f64; 3] = [10.0, 46.0, 9.0];
/// The land's swells [m]: (height either way, length) of each layer (choices).
const SWELLS: [(f64, f64); 2] = [(0.7, 38.0), (0.22, 13.0)];
/// The land falls to the lot's level within this of the place's bounds [m] (a choice).
const EDGE_FADE: f64 = 35.0;
/// The windrows end within this of the bounds (the gate's, at the lot's wall) [m].
const ROW_FADE: f64 = 6.0;
/// The ways' points are this far apart [m].
const STEP: f64 = 0.5;
/// How finely the blocks along a way are cut (cells a side of a 4 m block): the way and
/// its windrows; the whoops and the ford; the ruts.
const CUT_WAY: usize = 4;
const CUT_SHAPED: usize = 8;
const CUT_RUTS: usize = 16;

/// The surfaces of the field (`Field::surfaces`), by index.
pub const S_LAND: u8 = 0;
pub const S_WINDROW: u8 = 1;
pub const S_TRACK: u8 = 2;
pub const S_FORD: u8 = 3;
pub const S_WET: u8 = 4;
pub const S_SAND: u8 = 5;
pub const S_RUTS: u8 = 6;
pub const S_BERM: u8 = 7;
pub const S_TRIAL: u8 = 8;
pub const S_BOG: u8 = 9;
pub const S_STEEP: u8 = 10;

pub fn gravel() -> Ground {
    Ground::unpaved(m7_scene::terrain::PACKED_GRAVEL_MU)
}
/// The land inside and around the lap, off the track: loose gravel and soil over a firm
/// bed (the sandy loam as a layer `INFIELD_DEPTH` deep, the scrub's grip).
fn infield() -> Ground {
    Ground::loose(
        Cover::Scrub.mu(),
        SoilKind::SandyLoam.soil().with_depth(INFIELD_DEPTH),
    )
}

fn surfaces() -> Vec<Surface> {
    let s = |look, ground, line| Surface { look, ground, line };
    let a = Some("A");
    let t = Some("trial");
    vec![
        s(Look::Scrub, infield(), None),
        s(
            Look::Windrow,
            Ground::loose(
                Cover::Grass.mu(),
                SoilKind::SandyLoam.soil().with_depth(ROW_DEPTH),
            ),
            None,
        ),
        s(Look::Gravel, gravel(), a),
        s(Look::WetGravel, gravel(), a),
        s(
            Look::Loam,
            Ground::loose(
                Cover::Grass.mu(),
                SoilKind::WetLoam.soil().with_depth(WET_LOAM_DEPTH),
            ),
            a,
        ),
        s(
            Look::DrySand,
            Ground::loose(
                Cover::Sand.mu(),
                SoilKind::DrySand.soil().with_depth(SAND_DEPTH),
            ),
            a,
        ),
        s(
            Look::Loam,
            Ground::loose(
                Cover::Grass.mu(),
                SoilKind::WetLoam.soil().with_depth(LOOP_RUT_D),
            ),
            a,
        ),
        s(Look::Gravel, gravel(), a),
        s(Look::Gravel, gravel(), t),
        s(
            Look::Mud,
            Ground::loose(
                Cover::Wetland.mu(),
                SoilKind::Mud.soil().with_depth(MUD_PIT_DEPTH),
            ),
            t,
        ),
        s(
            Look::Loam,
            Ground::loose(
                Cover::Grass.mu(),
                SoilKind::SandyLoam.soil().with_depth(LOAM_DEPTH),
            ),
            t,
        ),
    ]
}

/// One station of the lap: where its line crosses the track (from `a` on the left of
/// the way round to `b` on the right) and the lap distance there.
#[derive(Clone, Debug)]
pub struct Station {
    /// Its key (the tests find a station by it; its name is the loop's file's).
    #[cfg_attr(not(test), allow(dead_code))]
    pub key: &'static str,
    /// Along the lap from the start line [m] (for the tests).
    #[cfg_attr(not(test), allow(dead_code))]
    pub s: f64,
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// Its line across the Trial (left to right of the way along it), where the Trial
    /// passes the station by: crossing it counts as crossing the station's line.
    #[cfg_attr(not(test), allow(dead_code))] // (the tests; the course's is the file's)
    pub alt: Option<[[f64; 2]; 2]>,
    /// How far past `a` and past `b` crossing counts as coming to the station [m]
    /// (`courses::NEAR`, a wide line).
    #[cfg_attr(not(test), allow(dead_code))]
    pub reach: [f64; 2],
    /// The same for `alt`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub alt_reach: [f64; 2],
}

/// Something standing on the land, drawn only (`circuit_view`): where, how big, which.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prop {
    pub kind: PropKind,
    pub p: [f64; 2],
    /// Height of a tree, width of a bush or rock [m].
    pub size: f64,
    pub seed: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropKind {
    Tree,
    Pine,
    Bush,
    Rock,
}

/// The circuit: its ground, its stations in lap order, its marks.
#[derive(Clone, Debug)]
pub struct Circuit {
    pub area: Area,
    pub stations: Vec<Station>,
    /// Start/finish posts (also obstacles).
    pub posts: [[f64; 2]; 2],
    /// The start/finish line between the posts, painted chequered with the start
    /// (`world::spawn_start`).
    pub start_line: [[f64; 2]; 2],
    /// The lap's length along the centre line [m] (checked by the tests only).
    #[cfg(test)]
    pub length: f64,
    /// The ways round, each a centre line with a point every metre in the way of travel:
    /// the lap's (first, from the start line) and the Trial's (`Route`).
    pub routes: Vec<Route>,
    /// The ways and the shape of the ground along them (the view colours by it).
    pub geo: Geo,
    /// Bushes, rocks and trees on the land.
    pub props: Vec<Prop>,
    /// What stands solid besides the posts: the trees' trunks and the rocks (circles),
    /// the rail and the hut (boxes). Bushes are soft: a car goes through one.
    pub solids: Vec<crate::layout::Shape>,
}

/// A way round: its centre line, a point every metre in the way of travel (the R key's
/// safe spots lie on these: `courses::Course::safe_spot`).
#[derive(Clone, Debug)]
pub struct Route {
    #[cfg_attr(not(test), allow(dead_code))]
    pub key: &'static str,
    pub pts: Vec<[f64; 2]>,
}

// ---- Small tools ----------------------------------------------------------------------

/// 0 below 0, 1 above 1, smooth between.
#[inline]
fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A hash of two integers and a seed, 0 to 1 (integer arithmetic only: the same on
/// every machine).
fn hash(i: i64, k: i64, seed: u64) -> f64 {
    let mut x = (i as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((k as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
        .wrapping_add(seed.wrapping_mul(0x1656_67B1_9E37_79F9));
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// Smooth noise over the plane, −1 to 1, on a lattice of `cell` m.
fn noise2(x: f64, z: f64, cell: f64, seed: u64) -> f64 {
    let (u, v) = (x / cell, z / cell);
    let (i, k) = (u.floor(), v.floor());
    let (fu, fv) = (smooth(u - i), smooth(v - k));
    let (i, k) = (i as i64, k as i64);
    let g = |a: i64, b: i64| 2.0 * hash(a, b, seed) - 1.0;
    let a = g(i, k) + fu * (g(i + 1, k) - g(i, k));
    let b = g(i, k + 1) + fu * (g(i + 1, k + 1) - g(i, k + 1));
    a + fv * (b - a)
}

/// Smooth noise along a way, −1 to 1, of about `len` m a swing; `period`: the way's
/// length when it closes on itself (the noise then closes too).
fn noise1(s: f64, len: f64, period: Option<f64>, seed: u64) -> f64 {
    let (n, cell) = match period {
        Some(p) => {
            let n = (p / len).round().max(1.0);
            (Some(n as i64), p / n)
        }
        None => (None, len),
    };
    let u = s / cell;
    let i = u.floor();
    let f = smooth(u - i);
    let at = |j: i64| {
        let j = n.map_or(j, |n| j.rem_euclid(n));
        2.0 * hash(j, 0, seed) - 1.0
    };
    let i = i as i64;
    at(i) + f * (at(i + 1) - at(i))
}

// ---- The ways --------------------------------------------------------------------------

/// A point a way is drawn through: x, z, height, half width [m].
type Ctrl = [f64; 4];

/// The lap, from the home straight (north of the gate) round: the points its B-spline is
/// drawn by (the curve passes near them, not through). Course-design choices throughout.
const LAP: [Ctrl; 59] = [
    // The home straight, south.
    [128.0, -95.0, 0.0, 4.5],
    [128.0, -50.0, 0.0, 4.5],
    [128.0, -10.0, 0.0, 4.5],
    [128.0, 10.0, 0.0, 4.5],
    [128.0, 32.0, 0.0, 4.5],
    // The first sweep, left, onto the south side.
    [133.3, 75.5, 0.0, 4.0],
    [150.5, 92.7, 0.0, 4.0],
    [174.0, 99.0, 0.0, 4.0],
    // Down to the ford and up again.
    [200.0, 102.0, -0.3, 3.5],
    [218.0, 104.0, -1.3, 3.5],
    [236.0, 102.0, -0.2, 3.5],
    // The esses.
    [262.0, 90.0, 0.8, 3.5],
    [292.0, 116.0, 0.3, 3.5],
    [322.0, 90.0, 1.2, 3.5],
    [352.0, 114.0, 0.6, 3.5],
    [382.0, 104.0, 1.0, 3.5],
    // The bowl: left, half way round.
    [410.0, 106.0, 1.0, 4.5],
    [431.2, 97.2, 1.12, 4.5],
    [440.0, 76.0, 1.25, 4.5],
    [431.2, 54.8, 1.38, 4.5],
    [410.0, 46.0, 1.5, 4.5],
    // West through the infield: the whoops.
    [385.0, 46.0, 1.5, 4.0],
    [355.0, 50.0, 1.2, 4.0],
    [325.0, 47.0, 1.0, 4.0],
    // The hairpin, right.
    [300.0, 48.0, 0.8, 4.0],
    [288.0, 43.0, 0.8, 4.0],
    [283.0, 31.0, 0.8, 4.0],
    [288.0, 19.0, 0.8, 4.0],
    [300.0, 14.0, 0.8, 4.0],
    // East again and up the hill.
    [328.0, 13.0, 1.2, 3.5],
    [358.0, 15.0, 2.0, 3.5],
    [388.0, 11.0, 4.0, 3.5],
    [418.0, 2.0, 7.0, 3.5],
    [442.0, -16.0, 9.8, 3.5],
    [456.0, -42.0, 11.5, 3.5],
    [459.0, -68.0, 12.3, 3.5],
    // The hilltop bend, left.
    [458.0, -88.0, 12.5, 4.0],
    [452.1, -102.1, 12.43, 4.0],
    [438.0, -108.0, 12.37, 4.0],
    [423.9, -102.1, 12.3, 4.0],
    // The drop: off-camber, then the ruts.
    [398.0, -88.0, 10.6, 3.5],
    [374.0, -68.0, 8.6, 3.5],
    [345.0, -62.0, 6.4, 3.5],
    [328.0, -62.0, 5.2, 3.5],
    [311.0, -62.0, 4.0, 3.5],
    // Round the knoll: the carousel, right. (Its way in is eased and widened: the minibus
    // ran wide of a tighter one at the careful pace.)
    [293.0, -61.0, 3.0, 4.0],
    [279.0, -51.0, 2.4, 4.2],
    [272.5, -33.0, 2.0, 4.0],
    [257.6, -9.8, 1.73, 3.5],
    [234.0, 0.6, 1.5, 3.5],
    [208.6, -3.3, 1.27, 3.5],
    [189.2, -20.3, 1.03, 3.5],
    [182.0, -45.0, 0.8, 3.5],
    // North to the last hairpin, left, onto the home straight.
    [178.0, -85.0, 0.5, 3.5],
    [172.0, -112.0, 0.2, 3.5],
    [165.6, -133.6, 0.0, 4.5],
    [150.0, -140.0, 0.0, 4.5],
    [134.4, -133.6, 0.0, 4.5],
    [128.0, -118.0, 0.0, 4.5],
];

/// The Trial: off the lap before the knoll, through the bog, straight up the knoll's
/// east face, over its top and down its north-west side back onto the lap. Its ends are
/// set on the lap's own line (`Geo::new`).
const TRIAL: [Ctrl; 10] = [
    // (Rising all the way from the fork: no hollow at the climb's foot, so the firm
    // landing between the bog and the climb is a place R can put a car.)
    [286.0, -63.5, 3.25, 2.4],
    [272.0, -63.0, 3.3, 2.4],
    [262.0, -62.5, 3.45, 2.4],
    [254.0, -62.0, 4.2, 2.4],
    [246.0, -62.0, 6.2, 2.4],
    [238.0, -62.0, 8.0, 2.4],
    [230.0, -62.0, 8.6, 2.4],
    [218.0, -66.0, 7.6, 2.4],
    [204.0, -74.0, 4.4, 2.4],
    [190.0, -88.0, 1.6, 2.4],
];
/// Where the Trial leaves the lap and comes back onto it (the nearest points of the
/// lap's line).
pub const TRIAL_ENDS: [[f64; 2]; 2] = [[300.0, -64.0], [174.0, -106.0]];

/// One point of a way.
#[derive(Clone, Copy, Debug)]
pub struct Pt {
    pub p: [f64; 2],
    pub y: f64,
    /// Unit, along the way.
    pub t: [f64; 2],
    /// Curvature [1/m], + to the right, smoothed over the bends' run.
    pub k: f64,
    /// Rise to the right across the track (rise over run).
    pub fall: f64,
    /// The left and the right side.
    pub side: [Side; 2],
}

/// One side of a way at a point: the edge's offset from the centre line, the verge,
/// the windrow's base and height [m], and how much of a berm it is (0 to 1).
#[derive(Clone, Copy, Debug, Default)]
pub struct Side {
    pub half: f64,
    pub verge: f64,
    pub row_w: f64,
    pub row_h: f64,
    pub berm: f64,
}

/// A windrow stands from this height up [m]: a hand's thickness, the lowest that is
/// drawn and counted as one (a choice).
const ROW_STANDS: f64 = 0.04;

impl Side {
    /// Its windrow's or berm's height `u` past the track's edge [m].
    fn row(&self, u: f64) -> f64 {
        let t = (u - self.verge) / self.row_w;
        if (0.0..1.0).contains(&t) {
            self.row_h * (16.0 * t * t * (1.0 - t) * (1.0 - t))
        } else {
            0.0
        }
    }
}

/// A stretch of a way with a shape or a ground of its own: round `c` along the way,
/// `half` either side, easing in over `taper` [m].
#[derive(Clone, Copy, Debug)]
pub struct Span {
    pub c: f64,
    pub half: f64,
    pub taper: f64,
}

impl Span {
    /// 0 outside, 1 inside, easing over `taper` at either end (`len`: a closed way's).
    pub fn amount(&self, s: f64, len: Option<f64>) -> f64 {
        let mut d = s - self.c;
        if let Some(l) = len {
            d -= l * (d / l).round();
        }
        smooth((self.half - d.abs()) / self.taper)
    }
}

#[derive(Clone, Debug)]
pub struct Way {
    pub closed: bool,
    pub pts: Vec<Pt>,
    pub len: f64,
    /// Sample indices per cell of the search lattice (`Geo::cell`).
    near: Vec<Vec<u32>>,
    /// That lattice's cells along z.
    nz: usize,
}

/// Where a point lies by a way.
#[derive(Clone, Copy, Debug)]
pub struct Sec {
    pub way: usize,
    /// Along the way [m], to the right of its line [m] (signed).
    pub s: f64,
    pub w: f64,
    /// Beyond the track's edge on that side [m] (negative on the track).
    pub u: f64,
    pub side: Side,
    pub k: f64,
    /// The track's height there carried across (its lean, its own shape).
    pub plane: f64,
    /// The stretch's own shape alone [m] (the ford's dip, a whoop, a rut).
    pub shape: f64,
    /// How much of the land's height the ground takes there (0 on the track and verge,
    /// 1 past the blend).
    pub land: f64,
    /// The windrow's height there [m].
    pub row: f64,
}

/// The search lattice's cell [m]: at least the farthest a way's ground reaches from its
/// line.
const SEARCH: f64 = 16.0;

/// The ways and the shape of the ground along them.
#[derive(Clone, Debug)]
pub struct Geo {
    pub ways: Vec<Way>,
    /// Heights the land is spread from: (x, z, y).
    sources: Vec<[f64; 3]>,
    nx: usize,
    nz: usize,
    /// The lap's stretches (`Span`, along the lap).
    pub ford: Span,
    pub wet: Span,
    pub sand: Span,
    pub whoops: Span,
    pub sidehill: Span,
    /// (+1 or −1: which way the off-camber stretch leans.)
    sidehill_sign: f64,
    pub ruts: Span,
    /// The Trial's (along it).
    pub bog: Span,
    pub steep: Span,
}

/// A uniform cubic B-spline through `c`, 32 points a span.
fn spline(c: &[Ctrl], closed: bool) -> Vec<Ctrl> {
    let n = c.len();
    let spans = if closed { n } else { n - 3 };
    let per = 32;
    let mut out = Vec::with_capacity(spans * per + 1);
    for i in 0..spans {
        let q: [Ctrl; 4] = std::array::from_fn(|k| c[(i + k) % n]);
        let last = !closed && i + 1 == spans;
        for j in 0..per + usize::from(last) {
            let t = j as f64 / per as f64;
            let (t2, t3) = (t * t, t * t * t);
            let b = [
                (1.0 - t) * (1.0 - t) * (1.0 - t) / 6.0,
                (3.0 * t3 - 6.0 * t2 + 4.0) / 6.0,
                (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) / 6.0,
                t3 / 6.0,
            ];
            out.push(std::array::from_fn(|m| {
                b[0] * q[0][m] + b[1] * q[1][m] + b[2] * q[2][m] + b[3] * q[3][m]
            }));
        }
    }
    out
}

/// `dense` at even steps of about `STEP` along it (on the ground plane): the points and
/// the length. A closed way's points start at the one nearest `first`.
fn resample(dense: &[Ctrl], closed: bool, first: Option<[f64; 2]>) -> (Vec<Ctrl>, f64) {
    let mut d = dense.to_vec();
    if closed {
        d.push(dense[0]);
    }
    let mut s = vec![0.0];
    for w in d.windows(2) {
        let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        s.push(s.last().unwrap() + l);
    }
    let len = *s.last().unwrap();
    let n = (len / STEP).round() as usize;
    let count = if closed { n } else { n + 1 };
    let mut out = Vec::with_capacity(count);
    let mut j = 0;
    for i in 0..count {
        let t = len * i as f64 / n as f64;
        while j + 2 < s.len() && s[j + 1] < t {
            j += 1;
        }
        let f = ((t - s[j]) / (s[j + 1] - s[j]).max(1e-12)).clamp(0.0, 1.0);
        out.push(std::array::from_fn(|m| {
            d[j][m] + f * (d[j + 1][m] - d[j][m])
        }));
    }
    if let (true, Some(q)) = (closed, first) {
        let dist = |p: &Ctrl| (p[0] - q[0]).hypot(p[1] - q[1]);
        let k = (0..out.len())
            .min_by(|&a, &b| dist(&out[a]).total_cmp(&dist(&out[b])))
            .unwrap();
        out.rotate_left(k);
    }
    (out, len)
}

impl Way {
    /// (`key` seeds the wander of its edges, verges and windrows.)
    fn new(key: &'static str, ctrl: &[Ctrl], closed: bool, first: Option<[f64; 2]>) -> Way {
        let (c, len) = resample(&spline(ctrl, closed), closed, first);
        let n = c.len();
        let ds = if closed {
            len / n as f64
        } else {
            len / (n - 1) as f64
        };
        let at = |i: isize| -> usize {
            if closed {
                i.rem_euclid(n as isize) as usize
            } else {
                i.clamp(0, n as isize - 1) as usize
            }
        };
        let tan = |i: usize| {
            let (a, b) = (c[at(i as isize - 1)], c[at(i as isize + 1)]);
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dz).max(1e-12);
            [dx / l, dz / l]
        };
        let t: Vec<[f64; 2]> = (0..n).map(tan).collect();
        // Curvature, + to the right (the heading turning from +X towards +Z), then
        // smoothed over 8 m either way.
        let raw: Vec<f64> = (0..n)
            .map(|i| {
                let (a, b) = (t[at(i as isize - 1)], t[at(i as isize + 1)]);
                (a[0] * b[1] - a[1] * b[0]) / (2.0 * ds)
            })
            .collect();
        let m = (8.0 / ds).round() as isize;
        let k: Vec<f64> = (0..n as isize)
            .map(|i| (-m..=m).map(|j| raw[at(i + j)]).sum::<f64>() / (2 * m + 1) as f64)
            .collect();
        let period = closed.then_some(len);
        let seed = key.len() as u64 * 101;
        let pts = (0..n)
            .map(|i| {
                let s = i as f64 * ds;
                let side = |right: bool| {
                    let sd = seed + u64::from(right) * 7;
                    // (A berm stands on the outside: the left of a right-hand bend.)
                    let out = if right { -k[i] } else { k[i] };
                    let b = smooth((out - 1.0 / BERM_R[0]) / (1.0 / BERM_R[1] - 1.0 / BERM_R[0]));
                    let verge = ROW_VERGE + VERGE_VARY * noise1(s, 11.0, period, sd + 1);
                    let row_h = ROW_H * (1.0 + ROW_VARY * noise1(s, 7.0, period, sd + 2));
                    Side {
                        half: c[i][3] + EDGE_VARY * noise1(s, 17.0, period, sd + 3),
                        verge: verge + b * (BERM_VERGE - verge),
                        row_w: ROW_W + b * (BERM_W - ROW_W),
                        row_h: row_h + b * (BERM_H - row_h),
                        berm: b,
                    }
                };
                Pt {
                    p: [c[i][0], c[i][1]],
                    y: c[i][2],
                    t: t[i],
                    k: k[i],
                    fall: -(k[i] * BANK_GAIN).clamp(-BANK_MAX, BANK_MAX),
                    side: [side(false), side(true)],
                }
            })
            .collect();
        Way {
            closed,
            pts,
            len,
            near: Vec::new(),
            nz: 0,
        }
    }

    /// The step between its points [m].
    pub fn ds(&self) -> f64 {
        if self.closed {
            self.len / self.pts.len() as f64
        } else {
            self.len / (self.pts.len() - 1) as f64
        }
    }

    /// Along the way, of its point nearest `q` [m].
    pub fn along(&self, q: [f64; 2]) -> f64 {
        let d = |p: &Pt| (p.p[0] - q[0]).hypot(p.p[1] - q[1]);
        let i = (0..self.pts.len())
            .min_by(|&a, &b| d(&self.pts[a]).total_cmp(&d(&self.pts[b])))
            .unwrap();
        i as f64 * self.ds()
    }

    /// Its point nearest (x, z) and the distance squared, if within `SEARCH`.
    fn nearest(&self, x: f64, z: f64) -> Option<(f64, usize)> {
        let (cx, cz) = cell(x, z);
        let mut best = (f64::MAX, usize::MAX);
        for a in cx - 1..=cx + 1 {
            for b in cz - 1..=cz + 1 {
                if a < 0 || b < 0 || b as usize >= self.nz {
                    continue;
                }
                let at = a as usize * self.nz + b as usize;
                for &i in self.near.get(at).into_iter().flatten() {
                    let p = &self.pts[i as usize].p;
                    let d = (p[0] - x) * (p[0] - x) + (p[1] - z) * (p[1] - z);
                    if d < best.0 {
                        best = (d, i as usize);
                    }
                }
            }
        }
        (best.0 <= SEARCH * SEARCH).then_some(best)
    }

    /// How far `q` is past the nearer edge of the way's track [m] (negative: within it),
    /// and whether it is on a berm's face there, which is packed (by the way's own shape:
    /// where another way joins, the ground's berm is lower). None: not near the way.
    pub fn past_edge(&self, q: [f64; 2]) -> Option<(f64, bool)> {
        let s = self.nearest(q[0], q[1])?.1 as f64 * self.ds();
        let near = self.at(s);
        // (On from the nearest of its points to the foot of `q` on the way.)
        let on = (q[0] - near.p[0]) * near.t[0] + (q[1] - near.p[1]) * near.t[1];
        let c = self.at(s + on.clamp(-self.ds(), self.ds()));
        let (dx, dz) = (q[0] - c.p[0], q[1] - c.p[1]);
        let right = dz * c.t[0] - dx * c.t[1] >= 0.0;
        let side = &c.side[usize::from(right)];
        let u = dx.hypot(dz) - side.half;
        Some((u, side.berm > 0.5 && side.row(u) >= ROW_STANDS))
    }

    /// The point at `s` along (between its points): place, heading, the point's figures.
    pub fn at(&self, s: f64) -> Pt {
        let n = self.pts.len();
        let u = s / self.ds();
        let (i, f) = if self.closed {
            let u = u.rem_euclid(n as f64);
            ((u.floor() as usize).min(n - 1), u - u.floor())
        } else {
            let u = u.clamp(0.0, (n - 1) as f64);
            let i = (u.floor() as usize).min(n - 2);
            (i, u - i as f64)
        };
        let (a, b) = (&self.pts[i], &self.pts[(i + 1) % n]);
        let l = |x: f64, y: f64| x + f * (y - x);
        let t = [l(a.t[0], b.t[0]), l(a.t[1], b.t[1])];
        let tl = t[0].hypot(t[1]).max(1e-12);
        let side = |j: usize| Side {
            half: l(a.side[j].half, b.side[j].half),
            verge: l(a.side[j].verge, b.side[j].verge),
            row_w: l(a.side[j].row_w, b.side[j].row_w),
            row_h: l(a.side[j].row_h, b.side[j].row_h),
            berm: l(a.side[j].berm, b.side[j].berm),
        };
        Pt {
            p: [l(a.p[0], b.p[0]), l(a.p[1], b.p[1])],
            y: l(a.y, b.y),
            t: [t[0] / tl, t[1] / tl],
            k: l(a.k, b.k),
            fall: l(a.fall, b.fall),
            side: [side(0), side(1)],
        }
    }

    /// The line across the way at `s`, from `out` past its left edge to `out` past its
    /// right.
    pub fn across(&self, s: f64, out: f64) -> [[f64; 2]; 2] {
        let q = self.at(s);
        let r = [-q.t[1], q.t[0]];
        let (l, rt) = (q.side[0].half + out, q.side[1].half + out);
        [
            [q.p[0] - l * r[0], q.p[1] - l * r[1]],
            [q.p[0] + rt * r[0], q.p[1] + rt * r[1]],
        ]
    }
}

/// The search lattice's cell at (x, z).
fn cell(x: f64, z: f64) -> (isize, isize) {
    (
        ((x - BOUNDS[0]) / SEARCH).floor() as isize,
        ((z - BOUNDS[2]) / SEARCH).floor() as isize,
    )
}

impl Geo {
    pub fn new() -> Geo {
        let lap = Way::new("main", &LAP, true, Some(START));
        // The Trial from the lap's line and back onto it: its ends three times over, so
        // the curve starts and stops on them.
        let end = |q: [f64; 2]| -> Ctrl {
            let p = lap.at(lap.along(q));
            [p.p[0], p.p[1], p.y, TRIAL[0][3]]
        };
        let (e0, e1) = (end(TRIAL_ENDS[0]), end(TRIAL_ENDS[1]));
        let mut c = vec![e0; 3];
        c.extend(TRIAL);
        c.extend([e1; 3]);
        let trial = Way::new("trial", &c, false, None);
        // The way in from the gate: from the wall straight to the home straight's edge.
        let zg = 0.5 * (GATE_Z[0] + GATE_Z[1]);
        let hg = 0.5 * (GATE_Z[1] - GATE_Z[0]);
        let xe = START[0] - WIDE + 1.5;
        let mut g: Vec<Ctrl> = vec![[BOUNDS[0], zg, 0.0, hg]; 3];
        g.extend((1..4).map(|i| [BOUNDS[0] + (xe - BOUNDS[0]) * i as f64 / 4.0, zg, 0.0, hg]));
        g.extend([[xe, zg, 0.0, hg]; 3]);
        let mut gate = Way::new("gate", &g, false, None);
        // (Its edges are the gate's own: ruled, as the wall's opening is.)
        for p in &mut gate.pts {
            for s in &mut p.side {
                s.half = hg;
                s.berm = 0.0;
            }
            p.fall = 0.0;
        }
        let span = |w: &Way, q: [f64; 2], back: f64, on: f64, taper: f64| {
            let s = w.along(q);
            Span {
                c: s + 0.5 * (on - back),
                half: 0.5 * (on + back),
                taper,
            }
        };
        let sidehill = span(&lap, [386.0, -78.0], 24.0, 24.0, 10.0);
        let mut geo = Geo {
            sources: Vec::new(),
            nx: ((BOUNDS[1] - BOUNDS[0]) / SEARCH).ceil() as usize,
            nz: ((BOUNDS[3] - BOUNDS[2]) / SEARCH).ceil() as usize,
            ford: span(&lap, [218.0, 104.0], 7.0, 7.0, 5.0),
            wet: span(&lap, [218.0, 104.0], -8.0, 30.0, 3.0),
            sand: span(&lap, [440.0, 76.0], 36.0, 36.0, 4.0),
            whoops: span(&lap, [356.0, 49.0], 24.0, 24.0, 6.0),
            sidehill_sign: lap.at(sidehill.c).k.signum(),
            sidehill,
            ruts: span(&lap, [328.0, -62.0], 15.0, 15.0, 6.0),
            // (The bog ends 8 m before the climb: a firm, level landing between them,
            // where R can put a car that stopped on the climb.)
            bog: span(&trial, [273.0, -63.0], 6.0, 6.0, 2.0),
            steep: span(&trial, [247.0, -62.0], 11.0, 11.0, 2.0),
            ways: vec![lap, trial, gate],
        };
        for j in 0..geo.ways.len() {
            let mut near = vec![Vec::new(); geo.nx * geo.nz];
            for (i, p) in geo.ways[j].pts.iter().enumerate() {
                let (cx, cz) = cell(p.p[0], p.p[1]);
                if cx >= 0 && cz >= 0 && (cx as usize) < geo.nx && (cz as usize) < geo.nz {
                    near[cx as usize * geo.nz + cz as usize].push(i as u32);
                }
            }
            geo.ways[j].near = near;
            geo.ways[j].nz = geo.nz;
        }
        // The land's heights: the ways' own, every 6 m.
        for w in &geo.ways {
            let every = (6.0 / w.ds()).round() as usize;
            geo.sources
                .extend(w.pts.iter().step_by(every).map(|p| [p.p[0], p.p[1], p.y]));
        }
        geo
    }

    /// The shape of the lap's or the Trial's own stretch at `s` along, `w` across [m]:
    /// the ford's dip, the whoops, the ruts.
    fn shape(&self, way: usize, s: f64, w: f64) -> f64 {
        if way != 0 {
            return 0.0;
        }
        let len = Some(self.ways[0].len);
        let mut h = -FORD_D * self.ford.amount(s, len);
        let a = self.whoops.amount(s, len);
        if a > 0.0 {
            // (Set off a quarter of a roller from one edge to the other.)
            let ph = (s - self.whoops.c) / WHOOP_PITCH + 0.03 * w;
            h += a * 0.5 * WHOOP_H * (std::f64::consts::TAU * ph).sin();
        }
        let a = self.ruts.amount(s, len);
        if a > 0.0 {
            let x = (w.abs() - 0.5 * RUT_TRACK).abs() - 0.5 * RUT_BOTTOM;
            h -= a * LOOP_RUT_D * (1.0 - x / RUT_WALL).clamp(0.0, 1.0);
        }
        h
    }

    /// Where (x, z) lies by way `j`, if within `SEARCH` of its line.
    fn sec(&self, j: usize, x: f64, z: f64) -> Option<Sec> {
        let way = &self.ways[j];
        let (_, i) = way.nearest(x, z)?;
        // On the segment before or after the nearest point, whichever is nearer.
        let n = way.pts.len();
        let ds = way.ds();
        let seg = |a: usize, b: usize| {
            let (p, q) = (way.pts[a].p, way.pts[b].p);
            let (ex, ez) = (q[0] - p[0], q[1] - p[1]);
            let f = (((x - p[0]) * ex + (z - p[1]) * ez) / (ex * ex + ez * ez)).clamp(0.0, 1.0);
            let (dx, dz) = (x - p[0] - f * ex, z - p[1] - f * ez);
            (dx * dx + dz * dz, a as f64 + f)
        };
        let (before, after) = if way.closed {
            (Some(seg((i + n - 1) % n, i)), Some(seg(i, (i + 1) % n)))
        } else {
            (
                (i > 0).then(|| seg(i - 1, i)),
                (i + 1 < n).then(|| seg(i, i + 1)),
            )
        };
        let (_, u) = [before, after]
            .into_iter()
            .flatten()
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        let s = if way.closed {
            (u * ds).rem_euclid(way.len)
        } else {
            u * ds
        };
        let q = way.at(s);
        let (dx, dz) = (x - q.p[0], z - q.p[1]);
        let d = dx.hypot(dz);
        let w = if dx * -q.t[1] + dz * q.t[0] >= 0.0 {
            d
        } else {
            -d
        };
        let side = q.side[usize::from(w > 0.0)];
        let u = d - side.half;
        let shape = self.shape(j, s, w) * smooth((0.3 - u) / 1.0);
        let lean = if j == 0 {
            let a = self.sidehill.amount(s, Some(way.len));
            q.fall + a * (self.sidehill_sign * SIDEHILL - q.fall)
        } else {
            q.fall
        };
        let wc = w.clamp(-q.side[0].half, q.side[1].half);
        Some(Sec {
            way: j,
            s,
            w,
            u,
            side,
            k: q.k,
            plane: q.y + lean * wc + shape,
            shape,
            land: smooth((u - side.verge) / (side.row_w + BLEND)),
            row: side.row(u),
        })
    }

    /// Where (x, z) lies by each way near it (at most the three).
    pub fn secs(&self, x: f64, z: f64) -> ([Option<Sec>; 3], usize) {
        let mut out = [None; 3];
        let mut n = 0;
        for j in 0..self.ways.len() {
            if let Some(s) = self.sec(j, x, z) {
                // (Beyond its blend a way has no say.)
                if s.land < 1.0 {
                    out[n] = Some(s);
                    n += 1;
                }
            }
        }
        (out, n)
    }

    /// The windrow's height at a point by `secs`: each way's own, none on another way's
    /// track, rising over that way's verge.
    pub fn row(secs: &[Option<Sec>; 3], n: usize, x: f64, z: f64) -> f64 {
        Geo::row_inside(secs, n) * smooth((Geo::inside(x, z) - BLOCK) / ROW_FADE)
    }

    /// How far inside the place's bounds (x, z) is [m].
    pub fn inside(x: f64, z: f64) -> f64 {
        (x - BOUNDS[0])
            .min(BOUNDS[1] - x)
            .min(z - BOUNDS[2])
            .min(BOUNDS[3] - z)
    }

    /// The windrows' height at a point with these sections, away from the bounds.
    fn row_inside(secs: &[Option<Sec>; 3], n: usize) -> f64 {
        let mut row = 0.0f64;
        for a in 0..n {
            let s = secs[a].unwrap();
            let mut r = s.row;
            for (b, o) in secs.iter().take(n).enumerate() {
                if a != b {
                    let o = o.unwrap();
                    r *= smooth(o.u / o.side.verge.max(0.3));
                }
            }
            row = row.max(r);
        }
        row
    }

    /// The land's height at (x, z), with no way cut into it: the ways' heights spread by
    /// distance, the swells, the spectators' bank; falling to 0 at the place's bounds.
    pub fn land(&self, x: f64, z: f64) -> f64 {
        let (mut sum, mut wsum) = (0.0, 0.0);
        for q in &self.sources {
            let d2 = (q[0] - x) * (q[0] - x) + (q[1] - z) * (q[1] - z) + 36.0;
            let w = 1.0 / (d2 * d2.sqrt());
            sum += w * q[2];
            wsum += w;
        }
        let mut h = sum / wsum;
        for (k, &(a, l)) in SWELLS.iter().enumerate() {
            h += a * noise2(x, z, l, 40 + k as u64);
        }
        let (bx, bz) = BANK_RIDGE;
        let along = smooth((z - bz[0]) / 8.0) * smooth((bz[1] - z) / 8.0);
        h += BANK_H * along * smooth(1.0 - (x - bx).abs() / BANK_HALF);
        // (Level over the last block, so the blocks the bounds cut are level too.)
        let edge = Geo::inside(x, z) - BLOCK;
        h * smooth(edge / EDGE_FADE)
    }

    /// The ground's height at (x, z).
    pub fn height(&self, x: f64, z: f64) -> f64 {
        let land = self.land(x, z);
        let (secs, n) = self.secs(x, z);
        if n == 0 {
            return land;
        }
        let (mut wsum, mut psum, mut share) = (0.0, 0.0, 1.0f64);
        for s in secs.iter().take(n).flatten() {
            let om = (1.0 - s.land) * (1.0 - s.land) + 1e-9;
            wsum += om;
            psum += om * s.plane;
            share = share.min(s.land);
        }
        let plane = psum / wsum;
        plane + share * (land - plane) + Geo::row(&secs, n, x, z)
    }

    /// The surface at (x, z) (`S_…`).
    pub fn surface(&self, x: f64, z: f64) -> u8 {
        let (secs, n) = self.secs(x, z);
        let Some(s) = secs
            .iter()
            .take(n)
            .flatten()
            .min_by(|a, b| a.u.total_cmp(&b.u))
        else {
            return S_LAND;
        };
        if s.u > 0.0 {
            // A windrow where it stands; a berm's face is packed.
            let row = Geo::row(&secs, n, x, z);
            return if row < ROW_STANDS {
                S_LAND
            } else if s.side.berm > 0.5 {
                S_BERM
            } else {
                S_WINDROW
            };
        }
        let on = |sp: &Span| sp.amount(s.s, Some(self.ways[0].len)) > 0.5;
        match s.way {
            0 if on(&self.ruts) => S_RUTS,
            0 if on(&self.ford) => S_FORD,
            0 if on(&self.wet) => S_WET,
            0 if on(&self.sand) => S_SAND,
            1 if self.bog.amount(s.s, None) > 0.5 => S_BOG,
            1 if self.steep.amount(s.s, None) > 0.5 => S_STEEP,
            1 => S_TRIAL,
            _ => S_TRACK,
        }
    }

    /// How a 4 m block at (x0, z0) is cut (cells a side).
    fn cut(&self, x0: f64, z0: f64) -> usize {
        let mut n = 1;
        for a in 0..3 {
            for b in 0..3 {
                let (x, z) = (x0 + 0.5 * BLOCK * a as f64, z0 + 0.5 * BLOCK * b as f64);
                let (secs, m) = self.secs(x, z);
                for s in secs.iter().take(m).flatten() {
                    n = n.max(CUT_WAY);
                    if s.way == 0 && s.u < 2.0 {
                        let len = Some(self.ways[0].len);
                        if self.ruts.amount(s.s, len) > 0.0 && s.w.abs() < 4.0 {
                            n = n.max(CUT_RUTS);
                        }
                        if self.whoops.amount(s.s, len) > 0.0 || self.ford.amount(s.s, len) > 0.0 {
                            n = n.max(CUT_SHAPED);
                        }
                    }
                }
            }
        }
        n
    }
}

impl Default for Geo {
    fn default() -> Self {
        Geo::new()
    }
}

/// How much of the ground at (x, z) is the grass outside the place (0: the loop's dry
/// land; 1: the grass, as it is everywhere within a metre of the bounds): the land's
/// outline wanders, so the place has no straight edge.
pub fn outside(x: f64, z: f64) -> f64 {
    let n = 0.5 + 0.36 * noise2(x, z, 48.0, 90) + 0.14 * noise2(x, z, 15.0, 91);
    let reach = OUTLINE[0] + (OUTLINE[1] - OUTLINE[0]) * n.clamp(0.0, 1.0);
    1.0 - smooth((Geo::inside(x, z) - (reach - OUTLINE[2])) / OUTLINE[2])
}

/// A tree's trunk (`world::tree`'s) and a rock's body (the middle of `circuit_view`'s
/// lump) as a circle [m].
fn solid_r(p: &Prop) -> Option<f64> {
    match p.kind {
        PropKind::Tree | PropKind::Pine => Some(0.03 * p.size + 0.08),
        PropKind::Rock => Some(0.4 * p.size),
        PropKind::Bush => None,
    }
}

/// The loop's ways (`courses::PlaceGround`), each with the line it is: the lap's is "A",
/// the way in from the gate's too, the Trial's its own key; and the centre lines of the
/// lap ("A") and the Trial, a point a metre, which the R key's ways in `circuit.json`
/// name; and all that is solid on the land, which R keeps clear of (a box as the circle
/// round it). They are the ground's: a course read from its file takes them from here.
pub fn place_ground(c: &Circuit) -> crate::courses::PlaceGround {
    let line = |w: usize| match c.routes.get(w) {
        Some(r) if w > 0 => r.key,
        _ => "A",
    };
    crate::courses::PlaceGround {
        ways: (c.geo.ways.iter().enumerate())
            .map(|(w, way)| (line(w), way.clone()))
            .collect(),
        lines: (c.routes.iter().enumerate())
            .map(|(w, r)| (line(w), r.pts.clone()))
            .collect(),
        solids: (c.solids.iter())
            .filter_map(|sh| match *sh {
                crate::layout::Shape::Circle { c, r } => Some((c, r)),
                crate::layout::Shape::Aabb { c, half } => Some((c, half[0].hypot(half[1]))),
                crate::layout::Shape::Turned { .. } | crate::layout::Shape::Segment { .. } => None,
            })
            .collect(),
        posts: Some(c.posts),
    }
}

impl Circuit {
    /// The circuit, built once (it never changes while the game runs).
    pub fn shared() -> &'static Circuit {
        static C: std::sync::OnceLock<Circuit> = std::sync::OnceLock::new();
        C.get_or_init(Circuit::new)
    }

    /// A lap ends where it began: the finish line is the start line.
    #[cfg_attr(not(test), allow(dead_code))] // (the lines' test; one line is painted)
    pub fn finish_line(&self) -> [[f64; 2]; 2] {
        self.start_line
    }

    pub fn new() -> Circuit {
        let geo = Geo::new();
        let nx = ((BOUNDS[1] - BOUNDS[0]) / BLOCK).ceil() as usize;
        let nz = ((BOUNDS[3] - BOUNDS[2]) / BLOCK).ceil() as usize;
        let origin = [BOUNDS[0], BOUNDS[2]];
        let field = Field::new(
            origin,
            nx,
            nz,
            surfaces(),
            |i, k| geo.cut(origin[0] + BLOCK * i as f64, origin[1] + BLOCK * k as f64),
            |x, z| geo.height(x, z),
            |x, z| geo.surface(x, z),
        );
        let lap = &geo.ways[0];
        let trial = &geo.ways[1];
        // Stations: (key, a point of the lap by it); their names and start points are
        // the loop's file's.
        let list: [(&str, [f64; 2]); 11] = [
            ("start", START),
            ("ford", [210.0, 103.0]),
            ("esses", [277.0, 103.0]),
            ("bowl", [440.0, 76.0]),
            ("whoops", [381.0, 47.0]),
            ("hairpin", [284.0, 31.0]),
            ("climb", [385.0, 11.0]),
            ("hilltop", [440.0, -106.0]),
            ("ruts", [343.0, -62.0]),
            ("knoll", [228.0, -1.0]),
            ("last", [150.0, -138.0]),
        ];
        let near = [crate::courses::NEAR; 2];
        let stations: Vec<Station> = list
            .iter()
            .map(|&(key, q)| {
                let s = if key == "start" { 0.0 } else { lap.along(q) };
                let [a, b] = lap.across(s, 1.0);
                Station {
                    key,
                    s,
                    a,
                    b,
                    // The knoll's line runs on across the Trial at the knoll's top.
                    alt: (key == "knoll").then(|| trial.across(trial.along([230.0, -62.0]), 1.0)),
                    reach: near,
                    alt_reach: if key == "knoll" { near } else { [0.0; 2] },
                }
            })
            .collect();
        // The start/finish line (painted chequered with the start box,
        // `world::spawn_start`).
        let s0 = &stations[0];
        let start_line = [s0.a, s0.b];
        let posts = [
            [START[0] - WIDE - 1.5, START[1]],
            [START[0] + WIDE + 1.5, START[1]],
        ];
        let every = (1.0 / lap.ds()).round() as usize;
        let route = |w: &Way| w.pts.iter().step_by(every).map(|p| p.p).collect();
        let routes = vec![
            Route {
                key: "main",
                pts: route(lap),
            },
            Route {
                key: "trial",
                pts: route(trial),
            },
        ];
        let props = props(&geo);
        use crate::layout::Shape;
        let mut solids: Vec<Shape> = props
            .iter()
            .filter_map(|p| {
                Some(Shape::Circle {
                    c: p.p,
                    r: solid_r(p)?,
                })
            })
            .collect();
        solids.push(Shape::Aabb {
            c: [RAIL.0, 0.5 * (RAIL.1[0] + RAIL.1[1])],
            half: [0.06, 0.5 * (RAIL.1[1] - RAIL.1[0]) + 0.06],
        });
        solids.push(Shape::Aabb {
            c: HUT.0,
            half: HUT.1,
        });
        Circuit {
            area: Area::with_field(field, BOUNDS, infield()),
            stations,
            posts,
            start_line,
            #[cfg(test)]
            length: lap.len,
            routes,
            props,
            solids,
            geo,
        }
    }
}

impl Default for Circuit {
    fn default() -> Self {
        Circuit::new()
    }
}

/// Bushes, rocks and trees scattered over the land (drawn only): on a lattice of 7 m,
/// each point moved about in its cell, thicker in patches, none within reach of a way
/// (a bush 3 m beyond the windrows' feet, a rock 5 m, a tree 8 m; choices) or on the
/// spectators' bank.
fn props(geo: &Geo) -> Vec<Prop> {
    let cell = 7.0;
    let mut out = Vec::new();
    let (nx, nz) = (
        ((BOUNDS[1] - BOUNDS[0]) / cell) as i64,
        ((BOUNDS[3] - BOUNDS[2]) / cell) as i64,
    );
    for i in 0..nx {
        for k in 0..nz {
            let x = BOUNDS[0] + cell * (i as f64 + 0.15 + 0.7 * hash(i, k, 71));
            let z = BOUNDS[2] + cell * (k as f64 + 0.15 + 0.7 * hash(i, k, 72));
            let edge = (x - BOUNDS[0])
                .min(BOUNDS[1] - x)
                .min(z - BOUNDS[2])
                .min(BOUNDS[3] - z);
            if edge < 3.0 {
                continue;
            }
            let (bx, bz) = BANK_RIDGE;
            if (x - bx).abs() < BANK_HALF + 1.0 && z > bz[0] - 2.0 && z < bz[1] + 2.0 {
                continue;
            }
            // Thick in patches, thin between; and a loose belt of trees and bushes along
            // the land's outline, where it gives way to the grass.
            let thick = 0.5 + 0.5 * noise2(x, z, 55.0, 73);
            let o = outside(x, z);
            let belt = smooth(o / 0.15) * (1.0 - 0.6 * smooth((o - 0.9) / 0.1));
            let roll = hash(i, k, 74);
            if roll > 0.12 + 0.55 * thick * thick + 0.45 * belt {
                continue;
            }
            // (More trees in the belt.)
            let pick = hash(i, k, 75) * (1.0 - 0.45 * belt) + 0.45 * belt;
            let (kind, clear) = if pick < 0.62 {
                (PropKind::Bush, 3.0)
            } else if pick < 0.80 {
                (PropKind::Rock, 5.0)
            } else if pick < 0.93 {
                (PropKind::Tree, 8.0)
            } else {
                (PropKind::Pine, 8.0)
            };
            // (Each way's own section, out to `SEARCH`: `secs` leaves a way out past its
            // blend, nearer than the trees' and the rocks' room.)
            let free = (0..geo.ways.len())
                .filter_map(|j| geo.sec(j, x, z))
                .all(|s| s.u > s.side.verge + s.side.row_w + clear);
            if !free {
                continue;
            }
            let v = hash(i, k, 76);
            let size = match kind {
                PropKind::Bush => 0.9 + 1.3 * v,
                PropKind::Rock => 0.5 + 1.1 * v,
                PropKind::Tree => 4.0 + 2.5 * v,
                PropKind::Pine => 5.0 + 3.0 * v,
            };
            out.push(Prop {
                kind,
                p: [x, z],
                size,
                seed: (hash(i, k, 77) * 1e9) as u64,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lap closes, starts on the line, and is the length the notes say; its grades,
    /// radii and the room between its legs printed and held.
    #[test]
    fn the_lap_measures() {
        let c = Circuit::new();
        let lap = &c.geo.ways[0];
        let ds = lap.ds();
        let p0 = lap.pts[0].p;
        assert!((p0[0] - START[0]).hypot(p0[1] - START[1]) < 0.3, "{p0:?}");
        let n = lap.pts.len();
        let mut grade = (0.0f64, 0.0);
        let mut tight = (f64::MAX, 0.0);
        for i in 0..n {
            let (a, b) = (&lap.pts[i], &lap.pts[(i + 1) % n]);
            let g = (b.y - a.y) / ds;
            if g.abs() > grade.0.abs() {
                grade = (g, i as f64 * ds);
            }
            let r = 1.0 / a.k.abs().max(1e-9);
            if r < tight.0 {
                tight = (r, i as f64 * ds);
            }
        }
        // Legs: points more than 60 m apart along the lap, how near across the land.
        let mut legs = (f64::MAX, 0.0, 0.0);
        for i in (0..n).step_by(4) {
            for j in (i..n).step_by(4) {
                let along = ((j - i) as f64 * ds).min(lap.len - (j - i) as f64 * ds);
                if along > 60.0 {
                    let (p, q) = (lap.pts[i].p, lap.pts[j].p);
                    let d = (p[0] - q[0]).hypot(p[1] - q[1]);
                    if d < legs.0 {
                        legs = (d, i as f64 * ds, j as f64 * ds);
                    }
                }
            }
        }
        let trial = &c.geo.ways[1];
        let mut tg = (0.0f64, 0.0f64);
        for w in trial.pts.windows(2) {
            let g = (w[1].y - w[0].y) / trial.ds();
            tg = (tg.0.max(g), tg.1.min(g));
        }
        println!(
            "lap {:.1} m; steepest {:+.1} % at {:.0} m; tightest bend {:.1} m at {:.0} m \
             (smoothed over 16 m); nearest legs {:.1} m (at {:.0} and {:.0} m); heights \
             {:.2} to {:.2} m. Trial {:.1} m, {:+.1} % up, {:+.1} % down",
            lap.len,
            100.0 * grade.0,
            grade.1,
            tight.0,
            tight.1,
            legs.0,
            legs.1,
            legs.2,
            lap.pts.iter().map(|p| p.y).fold(f64::MAX, f64::min),
            lap.pts.iter().map(|p| p.y).fold(f64::MIN, f64::max),
            trial.len,
            100.0 * tg.0,
            100.0 * tg.1,
        );
        for s in &c.stations {
            println!("  {:10} at {:6.1} m", s.key, s.s);
        }
        // (The lap's profile every 10 m: `M7_LAP_PROFILE=1`.)
        if std::env::var("M7_LAP_PROFILE").is_ok() {
            for i in (0..n).step_by((10.0 / ds).round() as usize) {
                let (a, b) = (&lap.pts[i], &lap.pts[(i + 1) % n]);
                println!(
                    "  {:6.0} m  ({:6.1}, {:6.1})  y {:5.2}  {:+5.1} %  R {:6.0}  half {:.1}/{:.1}",
                    i as f64 * ds,
                    a.p[0],
                    a.p[1],
                    a.y,
                    100.0 * (b.y - a.y) / ds,
                    1.0 / a.k,
                    a.side[0].half,
                    a.side[1].half,
                );
            }
        }
        assert!((1300.0..1800.0).contains(&lap.len), "{}", lap.len);
        // Room for both legs' windrows and blends between any two legs.
        assert!(
            legs.0 > 2.0 * (4.5 + ROW_VERGE + VERGE_VARY + ROW_W + BLEND),
            "{legs:?}"
        );
        assert!(tight.0 > 12.0, "{tight:?}");
        assert!(c.stations.windows(2).all(|w| w[0].s < w[1].s));
    }

    /// The ground has no step: between points 5 mm apart, at most 1 cm of height on the
    /// field (the ground driven and drawn). The shape the field is cut from is held too,
    /// to 2.5 cm: it does jump, on the inside of a bend, where the nearest point of a
    /// way's 1 m polyline skips from one piece to the next (up to its offset times the
    /// turn between pieces along the way; measured 1.2 cm of height at the hairpin after
    /// the whoops, in the windrow's wandering height). The field takes the shape at its
    /// nodes, so no step comes of it, only a facet a centimetre off. ROUGH: a projection
    /// on the spline itself would have none.
    #[test]
    fn ground_is_continuous() {
        let c = Circuit::new();
        let a = &c.area;
        let mut worst = [(0.0f64, [0.0; 2]); 2];
        let d = 0.005;
        // Along and across every way, and over the land on a lattice.
        let mut probe = |x: f64, z: f64| {
            if !(x > BOUNDS[0] + 0.1
                && x < BOUNDS[1] - 0.1
                && z > BOUNDS[2] + 0.1
                && z < BOUNDS[3] - 0.1)
            {
                return;
            }
            let (h, g) = (a.height(x, z), c.geo.height(x, z));
            for (dx, dz) in [(d, 0.0), (0.0, d), (d, d)] {
                let s = [
                    (a.height(x + dx, z + dz) - h).abs(),
                    (c.geo.height(x + dx, z + dz) - g).abs(),
                ];
                for k in 0..2 {
                    if s[k] > worst[k].0 {
                        worst[k] = (s[k], [x, z]);
                    }
                }
            }
        };
        for w in &c.geo.ways {
            for (i, p) in w.pts.iter().enumerate() {
                let r = [-p.t[1], p.t[0]];
                for k in -60..=60 {
                    let o = 0.25 * k as f64 + 0.013 * (i % 7) as f64;
                    probe(p.p[0] + o * r[0], p.p[1] + o * r[1]);
                }
            }
        }
        let mut x = BOUNDS[0] + 0.37;
        while x < BOUNDS[1] {
            let mut z = BOUNDS[2] + 0.41;
            while z < BOUNDS[3] {
                probe(x, z);
                z += 1.03;
            }
            x += 1.07;
        }
        println!(
            "largest step over 5 mm: the field {:?}, its shape {:?}",
            worst[0], worst[1]
        );
        assert!(worst[0].0 < 0.01 && worst[1].0 < 0.025, "{worst:?}");
    }

    /// The ground meets the lot's level at the place's bounds, and the gate's way in is
    /// level with the lot.
    #[test]
    fn the_edges_meet_the_lot() {
        let c = Circuit::new();
        let a = &c.area;
        let mut worst = 0.0f64;
        let mut x = BOUNDS[0];
        while x <= BOUNDS[1] {
            worst = worst
                .max(a.height(x, BOUNDS[2]).abs())
                .max(a.height(x, BOUNDS[3]).abs());
            x += 0.5;
        }
        let mut z = BOUNDS[2];
        while z <= BOUNDS[3] {
            worst = worst
                .max(a.height(BOUNDS[0], z).abs())
                .max(a.height(BOUNDS[1], z).abs());
            z += 0.5;
        }
        assert!(worst < 1e-9, "{worst}");
        for k in 0..=20 {
            let x = BOUNDS[0] + (START[0] - BOUNDS[0]) * k as f64 / 20.0;
            for z in [GATE_Z[0] + 1.0, -8.0, GATE_Z[1] - 1.0] {
                assert!(
                    a.height(x, z).abs() < 0.02,
                    "({x}, {z}): {}",
                    a.height(x, z)
                );
                assert_eq!(a.ground(x, z), gravel(), "({x}, {z})");
            }
        }
    }

    /// Every start point of the loop's file is on the track, and the routes' points too.
    #[test]
    fn start_points_on_the_track() {
        let c = Circuit::new();
        let f = c.area.field.as_ref().unwrap();
        for (name, p, _) in &crate::challenge_file::lot(crate::challenges::Place::Circuit).starts {
            assert_eq!(f.surface(p[0], p[1]).line, Some("A"), "{name}");
        }
        for r in &c.routes {
            let off = r
                .pts
                .iter()
                .filter(|p| f.surface(p[0], p[1]).line.is_none())
                .count();
            assert_eq!(off, 0, "{}", r.key);
        }
        println!(
            "field: {} triangles; {} props",
            f.triangle_count(),
            c.props.len()
        );
    }

    /// The start box: on the home straight's track, before the line, level with the gate,
    /// the "circuit" start point at its middle; drawn (`world::lot_start`, the one path's
    /// placing) with all four of its sides painted plain, the start line being the posts'.
    #[test]
    fn the_start_box_is_on_the_home_straight() {
        let c = Circuit::new();
        // The box from the loop's file (`circuit.json`): 6 m by 6 m.
        let course = crate::courses::Course::lot(crate::challenges::Place::Circuit, 0);
        let [x0, x1, z0, z1] = course.start_box;
        assert_eq!((x1 - x0, z1 - z0), (6.0, 6.0));
        // On the way's own ground every half metre over it, edges included: the plain
        // track (no windrow, verge, land or ford), the lap's line (A), in the place.
        for i in 0..=12 {
            for k in 0..=12 {
                let (x, z) = (x0 + 0.5 * i as f64, z0 + 0.5 * k as f64);
                assert_eq!(c.geo.surface(x, z), S_TRACK, "({x}, {z}) on the track");
                assert_eq!(course.line_at([x, z]), Some("A"), "({x}, {z})");
                assert!(course.holds([x, z]), "({x}, {z}) in the place");
            }
        }
        for x in [x0, x1] {
            assert!((x - START[0]).abs() < WIDE, "within the straight's width");
        }
        assert!(z1 < START[1], "before the line");
        assert!(z0 >= GATE_Z[0] && z1 <= GATE_Z[1], "level with the gate");
        // The "circuit" start point (where the restart key puts the car) at its middle,
        // facing down the straight: within 0.2 m (it lies 15 m back along the lap's
        // curve from the line, which runs straight here only to within that).
        let (p, yaw) = crate::challenges::lot_start("circuit").unwrap();
        let centre = [0.5 * (x0 + x1), 0.5 * (z0 + z1)];
        assert!((p[0] - centre[0]).hypot(p[1] - centre[1]) < 0.2, "{p:?}");
        assert!((yaw + std::f64::consts::FRAC_PI_2).abs() < 0.01, "{yaw}");
        let starts = crate::world::lot_starts();
        let s = starts
            .iter()
            .find(|s| s.place == crate::challenges::Place::Circuit)
            .expect("the loop's start drawn");
        let drawn: Vec<_> = crate::world::plain_sides(s)
            .into_iter()
            .map(|d| d.2)
            .collect();
        assert_eq!(drawn.len(), 4, "{drawn:?}");
        for side in [
            [[x0, z0], [x1, z0]],
            [[x1, z0], [x1, z1]],
            [[x1, z1], [x0, z1]],
            [[x0, z1], [x0, z0]],
        ] {
            assert!(
                drawn.iter().any(|&d| crate::world::same_segment(d, side)),
                "{side:?} painted"
            );
        }
    }
}
