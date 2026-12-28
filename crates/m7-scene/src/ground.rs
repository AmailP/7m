//! The ground set: ground surfaces made once, as triangles, that are both drawn and felt
//! (the design: `docs/superpowers/specs/2026-12-17-drawn-is-felt-design.md`).
//!
//! Stage 1 carries one thing, the railway's bed: ballast, its shoulders, the bank's sides
//! down to the ground, the sleepers and the rails, along every line of `Scene::railway`
//! (the track on the ground and on its bridges; the lines stop at the tunnels). The game
//! draws these triangles (`m7-app`, `road_view`) and the wheels feel them: `SceneTerrain`
//! takes the higher of the level its own model picks and the set's highest ground at or
//! under the asking height plus its level margin (so the road under a rail bridge is not
//! felt as the bed over it). At a level crossing the rails are flush with the road: over
//! its asphalt (and `XING_HOLD` beyond) the bed is held at or under the road and left out
//! where it is wholly there, so the road alone is felt (`XING_HOLD`, `XING_PIECE`).
//!
//! Stage 2 adds the kerbed pavements beside the roads in town (`wall::KERB`, `kerb_segment`):
//! the slab's top, its sides ramps 1 cm wide inside the slab down to their foot under the
//! model's ground (the bank's rule), felt by the same rule. A kerb never lies on asphalt:
//! where its slab would lie on a road's carriageway (more than `KERB_SEAT` inside its edge),
//! that part is left out, cut at the asphalt's edge.
//!
//! It adds the station platforms (`Platform`, `platform_tris`): a slab beside the track
//! nearest each station building, 1.75 to 4.75 m off its centre line, its top 0.9 m over
//! the formation, its faces ramps down by the bank's rule like a kerb's, left out where it
//! would lie over another track's bed (a line continuing its own track end to end is that
//! track). No platform lies on a road or a level crossing (a test holds it), so none is cut
//! there. The level platforms' tops (`crate::decks`). And the railway bridge decks' tops
//! (`deck_tris`): girder, arch and street decks
//! flat across at the formation from parapet to parapet (`PARAPET`), felt where they stand
//! over the bed (past its shoulder's crossing of the formation, 2.16 m out); their sides
//! are the parapets (drawn walls, not felt); behind each end a fill (`deck_end_tris`) falls
//! from the deck's level to the bed's shoulder over `DECK_FILL`, so a wheel leaving the
//! deck beside the track rolls onto ground (beyond the shoulders' foot it still leaves the
//! embankment, over the fill's side or back). The concrete road viaducts carry no track (a
//! test holds it) and are not in the set.
//!
//! The earth behind walls that hold ground (`backfill`: the strip behind the wall and the
//! wall's top band, `Part::Fill` and `Part::WallTop`) is in the set too, kept by its own
//! rule: where the level picked is the ground, the higher of the two, whatever its height
//! (`SceneTerrain::level_height`), the same bits as when it had an index of its own. Its
//! triangles are in the one set and drawn from it. Two pieces of that old index stay, only
//! to reproduce main's bits: its grid's cell test (`FillGrid`, `FillMeta`) and, at level
//! crossings, a direct read from the walls (`GroundSets::fill_direct`). They change an
//! answer only within 44 nm of a 2 m grid line on tusa-cefalu, 27 nm on busa (below), and
//! go when the earth moves to the set's general rule (stage 6 of *drawn is felt*, with the
//! other agreement adjustments).
//! Each wall's earth is made once when the set is made, with the road roughness at
//! `backfill::ROUGHNESS` (the one kind not made at 0).
//!
//! A chunk's set is built on first use (by the picture's worker threads ahead of the car,
//! or on the spot by a lookup) and kept. It is a pure function of the scene file: the same
//! bits whatever asked for it first, in whatever order, on any thread, at any graphics
//! setting. Lookups away from the track cost one slot load and a branch.
//!
//! The bed's shape is the one the game drew before this set existed (`road_view::railway`
//! up to stage 1), offsets from the track's formation level (the line's points), but for
//! the rails (below):
//! - ballast top +0.45 m over +-1.5 m (the old picture's figure, kept; flagged: it has no
//!   basis of its own, and leaves the rails 0.15 m over the ballast);
//! - shoulders from there straight down to -0.30 m at +-2.6 m (the drawn bank);
//! - the bank's sides from the shoulders' foot down to 0.5 m under the lowest ground at
//!   the foot and 3.5 m out, at least 0.6 m (the drawn skirts' rule), none on a railway
//!   bridge deck nor over ground more than 15 m down (an unmodelled structure); on a
//!   deck the deck's own top lies beside the shoulders, at the formation (`deck_tris`);
//! - sleepers' tops +0.49 m (0.04 m over the ballast), 2.6 m long, 0.26 m wide, every
//!   0.6 m of track length (the drawn concrete sleepers);
//! - rails' tops +0.60 m, `terrain::RAIL_TOP` (the level a level
//!   crossing's road lies at in a scene, so the rails
//!   are flush with it; the old picture had them 1 cm higher), heads 8 cm wide (the old
//!   picture's figure, kept; flagged: a real head is about 7 cm), their inner faces the
//!   standard gauge's 1.435 m apart (published standard; the old picture had the heads'
//!   centres +-0.72 m, inner faces 1.36 m apart).
//!
//! Vertical faces are ramps `FACE` wide in plan (the physics needs heights that change
//! continuously, `m7_physics::terrain`): a rail's and a sleeper's sides fall from the top's
//! drawn edge to `SINK` under the ballast's top, `FACE` further out; the bank's sides fall
//! `FACE` outwards from the shoulders' foot. Changes from the old picture, by construction:
//! at a bend the cross-sections of two segments meet on the bisector (mitred; the old
//! quads overlapped on the inside of a bend and left a wedge open on the outside, up to
//! 9 cm at the shoulders' foot at the sharpest bend of the scene's track, 0.036 rad), the
//! sleepers keep their pitch along the whole line (they restarted at each 2 m segment),
//! and a line's ends close with a ramp.

use crate::backfill::Backfill;
use crate::shapes::DeckFrame;
use crate::format::{roof, scenery, wall, Building, Cover, Scene, Scenery, Wall};
use crate::terrain::{SceneTerrain, Surface, LEVEL_MARGIN};
use std::sync::OnceLock;

/// Size of a chunk [m] (the game streams its picture in the same squares).
pub const CHUNK: f64 = 256.0;

/// A chunk: (floor(x / CHUNK), floor(z / CHUNK)).
pub type Key = (i32, i32);

/// The chunk holding (x, z).
#[inline]
pub fn key_of(x: f64, z: f64) -> Key {
    ((x / CHUNK).floor() as i32, (z / CHUNK).floor() as i32)
}

/// What made a ground triangle (the picture's colour and layer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The ballast's top and shoulders.
    Ballast,
    /// The bank's sides under the shoulders' foot (drawn as the old skirts were: not on
    /// `low`).
    Bank,
    Sleeper,
    Rail,
    /// A kerbed pavement's slab (`wall::KERB`): its top and its faces' ramps, and which
    /// of them (the picture's colour, drawn from the set).
    Kerb(SlabFace),
    /// A station's platform (`Platform`): its top, its pale edge and its faces' ramps.
    Platform(SlabFace),
    /// A railway bridge deck's top beside the bed (`deck_tris`), and whether the deck is a
    /// masonry arch's (the picture's stone; else concrete).
    Deck {
        arch: bool,
    },
    /// The fill behind a railway bridge deck's end (`deck_end_tris`): its top (`side`
    /// false) and its sides' ramps down to the ground (true; drawn as the bank's sides are:
    /// not on `low`).
    DeckEnd {
        side: bool,
    },
    /// A level platform's top (`crate::decks`), of asphalt or of concrete.
    Level {
        asphalt: bool,
    },
    /// The earth behind a wall that holds ground (`backfill`, `Backfill::surface`): felt by
    /// its own rule (`GroundSets::fill_at`), never by `top`.
    Fill,
    /// That wall's top between its faces where the earth lies behind it (`Backfill::top`;
    /// drawn by the wall's own mesh, under its coping): felt with the earth.
    WallTop,
}

impl Part {
    /// The surface a wheel on this part grips on. Every part of the bed takes the
    /// ballast's grip: rail steel and concrete sleepers are not modelled apart (flagged; a
    /// rail's head is 8 cm of a tyre's width, a sleeper 26 cm).
    pub fn surface(self) -> Surface {
        match self {
            // (the fill behind a deck's end: the formation's earth with the bed's ballast
            // spread over it, the ballast's grip; assumed, flagged)
            Part::Ballast | Part::Bank | Part::Sleeper | Part::Rail | Part::DeckEnd { .. } => {
                Surface::Ground(Cover::Ballast)
            }
            // (the pavement's own surface as the model has it on a street's kerbed
            // pavement: the slab's paving and its kerbstones alike; the kerbstone's own
            // grip is not modelled apart, flagged)
            Part::Kerb(_) => Surface::Pavement,
            // (a platform's concrete and paving: the pavement's surface, assumed; flagged)
            Part::Platform(_) => Surface::Pavement,
            // (drawn as concrete or stone: the paved cover's grip, assumed; flagged)
            Part::Deck { .. } => Surface::Ground(Cover::Paved),
            Part::Level { asphalt: true } => Surface::Asphalt,
            // (concrete: the paved cover's grip, assumed; flagged)
            Part::Level { asphalt: false } => Surface::Ground(Cover::Paved),
            // (the one caller, `SceneTerrain::surface_near`, asks for the part `top` gives,
            // and `top` never yields the earth behind walls (tested on every chunk of the
            // scene: `top_never_gives_the_earth`): there a wheel reports the model's own
            // surface, `surface_near_model`, as before the earth joined the set. A caller
            // asking for these is a mistake: loud in a debug build; in a release bare
            // earth's grip (`Cover::Grass`: dry grass, bare earth; assumed, flagged) rather
            // than a panic in the physics' step.)
            Part::Fill | Part::WallTop => {
                debug_assert!(
                    false,
                    "the earth behind walls has no surface of its own: it reports the model's"
                );
                Surface::Ground(Cover::Grass)
            }
        }
    }
}

/// Where a triangle of the set comes from: what `GroundSets` builds a chunk from, kind by
/// kind, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Src {
    /// Segment `seg` of railway line `line`: its bed (`GroundSets::segment_tris`).
    Bed { line: u32, seg: u32 },
    /// Segment `seg` of kerbed pavement `wall` (`GroundSets::kerbs`): its slab
    /// (`kerb_segment`).
    Kerb { wall: u32, seg: u32 },
    /// Segment `seg` of station platform `plat` (`GroundSets::platforms`): its slab
    /// (`platform_tris`).
    Platform { plat: u32, seg: u32 },
    /// Segment `seg` of railway bridge deck `deck` (`GroundSets::deck_records`): its top
    /// (`deck_tris`).
    Deck { deck: u32, seg: u32 },
    /// End `end` (0 at its first point, 1 at its last) of railway bridge deck `deck`: the
    /// fill behind it (`deck_end_tris`). After every deck segment among a chunk's sources.
    DeckEnd { deck: u32, end: u32 },
    /// Part `part` of the level platforms' tops (`GroundSets::levels`).
    Level { part: u32 },
    /// Segment `seg` of the wall holding ground `wall` (`GroundSets::fills`, by its number
    /// there): its earth and its top (`fill_tris`). Always the last of a chunk's sources.
    Fill { wall: u32, seg: u32 },
}

/// One ground triangle (world coordinates). All of them face upwards (a face is a steep
/// ramp, never vertical), so each is a height over its plan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundTri {
    pub p: [[f64; 3]; 3],
    pub part: Part,
    /// Its source starts in this chunk (a track or kerb segment's first point, a platform
    /// segment's `Platform::anchor`, a deck segment's first corner, `deck_quad`, a wall
    /// segment's first point for the earth behind it): the picture draws each triangle
    /// once, in its own chunk (a triangle reaching into other chunks is in their sets too).
    pub own: bool,
}

/// Ballast top over the formation [m] (see the module notes).
pub const BALLAST_TOP: f64 = 0.45;
/// Half width of the ballast's flat top [m].
pub const BALLAST_HALF: f64 = 1.5;
/// Half width at the shoulders' foot [m] and its level under the formation [m].
pub const SHOULDER_HALF: f64 = 2.6;
pub const SHOULDER_FOOT: f64 = -0.30;
/// Sleepers: top over the formation, half length (across the track), half width (along
/// it), pitch along the track [m].
pub const SLEEPER_TOP: f64 = 0.49;
pub const SLEEPER_HALF: f64 = 1.3;
pub const SLEEPER_HALF_W: f64 = 0.13;
pub const SLEEPER_PITCH: f64 = 0.6;
/// Rails: top over the formation (`terrain::RAIL_TOP`), half width of the head, distance
/// of each rail's centre from the track's centre line (half the standard gauge, 1.435 m
/// between the heads' inner faces, plus half a head) [m]. See the module notes.
pub const RAIL_TOP: f64 = crate::terrain::RAIL_TOP;
pub const RAIL_HALF_W: f64 = 0.04;
pub const GAUGE: f64 = 1.435;
pub const RAIL_OFF: f64 = 0.5 * GAUGE + RAIL_HALF_W;
/// Width in plan of the ramp standing for a vertical face [m] (the physics' "about a
/// centimetre", `m7_physics::terrain`).
pub const FACE: f64 = 0.01;
/// How far under the ballast's top a rail's or sleeper's side ramp ends [m] (so that the
/// ballast covers its foot and the felt height has no step there; a choice, flagged: any
/// depth over the 1.7 mm the ballast rises along a sleeper's width at the line's steepest
/// 1.2 % works).
const SINK: f64 = 0.01;
/// The bank's sides (the drawn skirts' rule, `bank`): ground sampled this far out [m],
/// the side reaching this far under it at its ends and at least this far between them [m],
/// at least this deep [m], none over ground deeper than this under the foot [m]; their end held this far off a deck's reach [m].
const BANK_OUT: f64 = 3.5;
const BANK_UNDER: f64 = 0.5;
const BANK_DIP: f64 = 0.2;
const BANK_MIN: f64 = 0.6;
const BANK_MAX_DROP: f64 = 15.0;
const DECK_GAP: f64 = 0.05;
/// Near a level crossing the bed is made in pieces this long, and where it reaches the
/// crossing road's asphalt its ballast and sleepers are cut across into pieces this wide
/// [m], so that where the bed leaves the road it rises to its own height within this of
/// the asphalt's edge (a choice, flagged: the road's crossfall leaves the asphalt up to
/// 13 cm under the rails' tops there; the smaller the piece, the steeper and closer to the
/// edge the rise, and the more triangles).
pub const XING_PIECE: f64 = 0.1;
/// At a level crossing the rails are flush with the road (the baker lays the road at the
/// rails' tops): every corner of the bed on the crossing road's asphalt
/// or within this of its edge [m] is held at or under the road there, and what is then
/// wholly at or under it is left out, so that over the asphalt the road alone is felt
/// (the rails' heads across it are a drawn mark, as paint is). Two pieces, so that every
/// piece reaching over the asphalt has all its corners held.
pub const XING_HOLD: f64 = 2.0 * XING_PIECE;
/// How far from a segment its bed reaches in plan [m]: the shoulders' foot 2.6 m, the
/// bank's ramp 1 cm, a sleeper's corner 0.14 m along past the segment's end, mitring at
/// the sharpest bend (0.036 rad: 0.04 %); rounded up.
pub const REACH: f64 = 3.0;
/// A kerb's triangle marks every cell it overlaps grown by this on every side [m] (so that
/// a point on its edge, which `GroundChunk::top` takes within 1e-9 of its barycentric
/// bounds, is in a marked cell whichever side of a cell line it falls).
const KERB_MARK: f64 = 1e-6;
/// 1 m cells in blocks of 8 x 8 (as the earth behind walls is indexed, `backfill`).
const CELL: f64 = 1.0;
// (`GroundSets::marked` takes a cell's index from metres)
const _: () = assert!(CELL == 1.0);
const SUB: usize = 8;
const NB: usize = (CHUNK / CELL) as usize / SUB;

/// The ballast's cross-section: (offset from the centre line, height over the formation).
const BALLAST: [(f64, f64); 4] = [
    (-SHOULDER_HALF, SHOULDER_FOOT),
    (-BALLAST_HALF, BALLAST_TOP),
    (BALLAST_HALF, BALLAST_TOP),
    (SHOULDER_HALF, SHOULDER_FOOT),
];

/// A rail's cross-section around its centre `c`.
fn rail_section(c: f64) -> [(f64, f64); 4] {
    let foot = BALLAST_TOP - SINK;
    [
        (c - RAIL_HALF_W - FACE, foot),
        (c - RAIL_HALF_W, RAIL_TOP),
        (c + RAIL_HALF_W, RAIL_TOP),
        (c + RAIL_HALF_W + FACE, foot),
    ]
}

/// A segment's left normal in plan (x, z), unit; zero for a segment without length.
fn normal(a: [f64; 3], b: [f64; 3]) -> [f64; 2] {
    let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
    let l = dx.hypot(dz);
    if l < 1e-9 {
        return [0.0, 0.0];
    }
    [-dz / l, dx / l]
}

/// Per point of a line, the vector (x, z) to offset its cross-section by: the segment's
/// unit normal at the ends, the mitre between two segments elsewhere (on the bisector,
/// scaled so that its component along either segment's normal is 1: the bed keeps its
/// width across both). A segment without length takes its neighbour's normal.
pub fn miters(pts: &[[f64; 3]]) -> Vec<[f64; 2]> {
    let n = pts.len();
    if n < 2 {
        return vec![[0.0, 0.0]; n];
    }
    let mut ns: Vec<[f64; 2]> = pts.windows(2).map(|w| normal(w[0], w[1])).collect();
    for i in 1..ns.len() {
        if ns[i] == [0.0, 0.0] {
            ns[i] = ns[i - 1];
        }
    }
    for i in (0..ns.len() - 1).rev() {
        if ns[i] == [0.0, 0.0] {
            ns[i] = ns[i + 1];
        }
    }
    (0..n)
        .map(|i| {
            if i == 0 {
                return ns[0];
            }
            if i == n - 1 {
                return ns[n - 2];
            }
            let (p, q) = (ns[i - 1], ns[i]);
            let c = 1.0 + p[0] * q[0] + p[1] * q[1];
            // (a turn of more than about 145 degrees: no mitre, the next segment's normal;
            // the scene's sharpest is 2 degrees)
            if c < 0.2 {
                return q;
            }
            [(p[0] + q[0]) / c, (p[1] + q[1]) / c]
        })
        .collect()
}

/// The point of cross-section `(d, h)` at line point `a` with offset vector `m`.
#[inline]
fn at(a: [f64; 3], m: [f64; 2], d: f64, h: f64) -> [f64; 3] {
    [a[0] + m[0] * d, a[1] + h, a[2] + m[1] * d]
}

/// The strip of cross-section `sec` between line points a and b.
fn strip(
    a: [f64; 3],
    b: [f64; 3],
    ma: [f64; 2],
    mb: [f64; 2],
    sec: &[(f64, f64)],
    part: Part,
    out: &mut Vec<([[f64; 3]; 3], Part)>,
) {
    for w in sec.windows(2) {
        let (p, q) = (w[0], w[1]);
        let (a0, a1) = (at(a, ma, p.0, p.1), at(a, ma, q.0, q.1));
        let (b0, b1) = (at(b, mb, p.0, p.1), at(b, mb, q.0, q.1));
        out.push(([a0, b0, b1], part));
        out.push(([a0, b1, a1], part));
    }
}

/// The bed of one track segment a -> b (formation-level points) with the offset vectors
/// of its ends (`miters`), `[s0, s1)` the distances along the line at a and b and `total`
/// the line's length: the ballast and its shoulders, the rails, and the sleepers whose
/// centre lies on it (at `SLEEPER_PITCH / 2 + k SLEEPER_PITCH` along the line, none
/// sticking out of its ends). Ground faces only; the bank's sides need the ground (`bank`).
/// Within the ranges of offsets `fine` (from the centre line, across), the ballast's and
/// the sleepers' tops are cut across every `XING_PIECE` (none: not cut; the shape is the
/// same).
#[allow(clippy::too_many_arguments)]
pub fn bed_segment(
    a: [f64; 3],
    b: [f64; 3],
    ma: [f64; 2],
    mb: [f64; 2],
    s0: f64,
    s1: f64,
    total: f64,
    fine: &[(f64, f64)],
    out: &mut Vec<([[f64; 3]; 3], Part)>,
) {
    let len = (b[0] - a[0]).hypot(b[2] - a[2]);
    if len < 1e-9 || s1 <= s0 {
        return;
    }
    let mut sec = vec![BALLAST[0]];
    for w in BALLAST.windows(2) {
        for d in cuts(w[0].0, w[1].0, fine) {
            let f = (d - w[0].0) / (w[1].0 - w[0].0);
            sec.push((d, w[0].1 + f * (w[1].1 - w[0].1)));
        }
        sec.push(w[1]);
    }
    strip(a, b, ma, mb, &sec, Part::Ballast, out);
    for c in [-RAIL_OFF, RAIL_OFF] {
        strip(a, b, ma, mb, &rail_section(c), Part::Rail, out);
    }
    let dir = [(b[0] - a[0]) / len, (b[2] - a[2]) / len];
    let n = [-dir[1], dir[0]];
    let k0 = ((s0 - 0.5 * SLEEPER_PITCH) / SLEEPER_PITCH).ceil().max(0.0) as i64;
    for k in k0.. {
        let s = 0.5 * SLEEPER_PITCH + k as f64 * SLEEPER_PITCH;
        if s >= s1 {
            break;
        }
        if s < s0 || s - SLEEPER_HALF_W - FACE < 0.0 || s + SLEEPER_HALF_W + FACE > total {
            continue;
        }
        let f = (s - s0) / (s1 - s0);
        let c = [
            a[0] + f * (b[0] - a[0]),
            a[1] + f * (b[1] - a[1]),
            a[2] + f * (b[2] - a[2]),
        ];
        sleeper(c, dir, n, (b[1] - a[1]) / len, fine, out);
    }
}

/// The offsets strictly between `lo` and `hi` (lo < hi) at multiples of `XING_PIECE` that
/// lie within one of the ranges `fine`, in order.
fn cuts(lo: f64, hi: f64, fine: &[(f64, f64)]) -> Vec<f64> {
    let mut v = Vec::new();
    if fine.is_empty() {
        return v;
    }
    let mut k = (lo / XING_PIECE).floor() as i64 + 1;
    loop {
        let d = k as f64 * XING_PIECE;
        if d >= hi - 1e-9 {
            break;
        }
        if d > lo + 1e-9 && fine.iter().any(|r| d >= r.0 && d <= r.1) {
            v.push(d);
        }
        k += 1;
    }
    v
}

/// A sleeper centred over line point c (formation level), along `dir`, across `n`, lying
/// on the line's `grade` as the ballast does: its top and four side ramps (a frustum), the
/// top and the long sides cut across as `bed_segment`'s `fine` says.
fn sleeper(
    c: [f64; 3],
    dir: [f64; 2],
    n: [f64; 2],
    grade: f64,
    fine: &[(f64, f64)],
    out: &mut Vec<([[f64; 3]; 3], Part)>,
) {
    let corner = |u: f64, v: f64, h: f64| {
        [
            c[0] + n[0] * u + dir[0] * v,
            c[1] + h + grade * v,
            c[2] + n[1] * u + dir[1] * v,
        ]
    };
    let (u, v) = (SLEEPER_HALF, SLEEPER_HALF_W);
    let (uf, vf) = (u + FACE, v + FACE);
    let foot = BALLAST_TOP - SINK;
    let top = [
        corner(-u, -v, SLEEPER_TOP),
        corner(u, -v, SLEEPER_TOP),
        corner(u, v, SLEEPER_TOP),
        corner(-u, v, SLEEPER_TOP),
    ];
    let low = [
        corner(-uf, -vf, foot),
        corner(uf, -vf, foot),
        corner(uf, vf, foot),
        corner(-uf, vf, foot),
    ];
    let mut us = vec![-u];
    us.extend(cuts(-u, u, fine));
    us.push(u);
    for w in us.windows(2) {
        let (u0, u1) = (w[0], w[1]);
        let (w0, w1) = (u0 * uf / u, u1 * uf / u);
        let t = [
            corner(u0, -v, SLEEPER_TOP),
            corner(u1, -v, SLEEPER_TOP),
            corner(u1, v, SLEEPER_TOP),
            corner(u0, v, SLEEPER_TOP),
        ];
        out.push(([t[0], t[1], t[2]], Part::Sleeper));
        out.push(([t[0], t[2], t[3]], Part::Sleeper));
        // (the two long sides' ramps)
        let (l0, l1) = (corner(w0, -vf, foot), corner(w1, -vf, foot));
        out.push(([l0, l1, t[1]], Part::Sleeper));
        out.push(([l0, t[1], t[0]], Part::Sleeper));
        let (l2, l3) = (corner(w1, vf, foot), corner(w0, vf, foot));
        out.push(([l2, l3, t[3]], Part::Sleeper));
        out.push(([l2, t[3], t[2]], Part::Sleeper));
    }
    // (the two ends' ramps)
    for (i, j) in [(1, 2), (3, 0)] {
        out.push(([low[i], low[j], top[j]], Part::Sleeper));
        out.push(([low[i], top[j], top[i]], Part::Sleeper));
    }
}

/// The ramp closing a line's end at point p (offset vector m; `out_dir` the unit direction
/// away from the line): the ballast's section falls `FACE` further out to under the ground
/// there by the bank's rule (`bank`: `BANK_UNDER` under the lowest ground at the centre
/// and the shoulders' foot, at least `BANK_MIN` under the foot), and the rails' heads to
/// the same.
fn line_end(
    ground: &dyn Fn(f64, f64) -> f64,
    p: [f64; 3],
    m: [f64; 2],
    out_dir: [f64; 2],
    out: &mut Vec<([[f64; 3]; 3], Part)>,
) {
    let q = [p[0] + out_dir[0] * FACE, p[1], p[2] + out_dir[1] * FACE];
    let foot = p[1] + SHOULDER_FOOT;
    let g = [0.0, -SHOULDER_HALF, SHOULDER_HALF]
        .map(|d| ground(p[0] + m[0] * d, p[2] + m[1] * d))
        .into_iter()
        .fold(f64::INFINITY, f64::min);
    let bottom = SHOULDER_FOOT - (foot - g + BANK_UNDER).max(BANK_MIN);
    for w in BALLAST.windows(2) {
        let (a0, a1) = (at(p, m, w[0].0, w[0].1), at(p, m, w[1].0, w[1].1));
        let (b0, b1) = (at(q, m, w[0].0, bottom), at(q, m, w[1].0, bottom));
        out.push(([a0, b0, b1], Part::Ballast));
        out.push(([a0, b1, a1], Part::Ballast));
    }
    for c in [-RAIL_OFF, RAIL_OFF] {
        let s = rail_section(c);
        // (the head's end and the two corners between it and the side ramps, down with the
        // ballast's end)
        let (h0, h1) = (at(p, m, s[1].0, s[1].1), at(p, m, s[2].0, s[2].1));
        let (e0, e1) = (at(q, m, s[1].0, bottom), at(q, m, s[2].0, bottom));
        out.push(([h0, e0, e1], Part::Rail));
        out.push(([h0, e1, h1], Part::Rail));
        out.push(([h0, at(p, m, s[0].0, s[0].1), e0], Part::Rail));
        out.push(([h1, e1, at(p, m, s[3].0, s[3].1)], Part::Rail));
    }
}

/// The railway's bridge decks (girder, arch and street decks) in plan: centre line and
/// half width.
pub fn rail_decks(scene: &Scene) -> Vec<(Vec<[f64; 2]>, f64)> {
    decks_of(&deck_records(scene))
}

/// The plans of deck records `recs` (`rail_decks`).
fn decks_of(recs: &[Scenery]) -> Vec<(Vec<[f64; 2]>, f64)> {
    recs.iter()
        .map(|s| (s.pts.iter().map(|p| [p[0], p[2]]).collect(), s.half))
        .collect()
}

/// Whether (x, z) lies on one of the railway's bridge decks (`rail_decks`, 1 m margin
/// across, not past its ends).
pub fn on_rail_deck(decks: &[(Vec<[f64; 2]>, f64)], x: f64, z: f64) -> bool {
    decks.iter().any(|(l, half)| {
        l.windows(2).any(|w| {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let l2 = d[0] * d[0] + d[1] * d[1];
            if l2 < 1e-12 {
                return false;
            }
            let u = ((x - w[0][0]) * d[0] + (z - w[0][1]) * d[1]) / l2;
            (0.0..=1.0).contains(&u)
                && (x - w[0][0] - u * d[0]).hypot(z - w[0][1] - u * d[1]) < half + 1.0
        })
    })
}

#[inline]
fn lerp3(a: [f64; 3], b: [f64; 3], f: f64) -> [f64; 3] {
    [
        a[0] + (b[0] - a[0]) * f,
        a[1] + (b[1] - a[1]) * f,
        a[2] + (b[2] - a[2]) * f,
    ]
}

#[inline]
fn lerp2(a: [f64; 2], b: [f64; 2], f: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
}

/// Where along p(f), f in 0..1, the deck test `on` changes, approached from the side
/// that is on it: (last f on the deck, first f off it), by halving (24 times).
fn deck_edge(on: &dyn Fn(f64) -> bool, start_on: bool) -> (f64, f64) {
    let (mut lo, mut hi) = if start_on {
        (0.0f64, 1.0f64)
    } else {
        (1.0, 0.0)
    };
    for _ in 0..24 {
        let m = 0.5 * (lo + hi);
        if on(m) {
            lo = m;
        } else {
            hi = m;
        }
    }
    (lo, hi)
}

/// The part of segment a-b off the railway's bridge decks that has a bank (its centre
/// line): (from, to) as fractions along it, and where a segment running onto a deck is
/// cut, the cut's fraction (the bank stops `DECK_GAP` short of the deck's reach). `None`
/// when the whole segment is on a deck or both its ends are.
pub fn bank_span(
    decks: &[(Vec<[f64; 2]>, f64)],
    a: [f64; 3],
    b: [f64; 3],
) -> Option<(f64, f64, Option<f64>)> {
    let on = |f: f64| {
        let p = lerp3(a, b, f);
        on_rail_deck(decks, p[0], p[2])
    };
    match (on(0.0), on(1.0)) {
        (false, false) => Some((0.0, 1.0, None)),
        (true, true) => None,
        (a_on, _) => {
            let (lo, hi) = deck_edge(&on, a_on);
            let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2))
                .sqrt()
                .max(1e-6);
            let c = (hi + (hi - lo).signum() * DECK_GAP / len).clamp(0.0, 1.0);
            Some(if a_on {
                (c, 1.0, Some(c))
            } else {
                (0.0, c, Some(c))
            })
        }
    }
}

/// The bank's side on side `sd` (-1 or 1, along the offset vectors) of the part a-b of a
/// segment off the decks (`bank_span`; ma, mb the offset vectors there): from the
/// shoulders' foot down to `BANK_UNDER` under the lowest ground (`ground`) at the foot and
/// `BANK_OUT` out (at least `BANK_MIN`; between the ends at least `BANK_DIP` under it), its
/// bottom `FACE` further out than its top; `None` with an end on a deck or over ground more
/// than `BANK_MAX_DROP` down. Its top at a and b, then its bottom at b and a.
pub fn bank(
    ground: &dyn Fn(f64, f64) -> f64,
    decks: &[(Vec<[f64; 2]>, f64)],
    a: [f64; 3],
    b: [f64; 3],
    ma: [f64; 2],
    mb: [f64; 2],
    sd: f64,
) -> Option<[[f64; 3]; 4]> {
    let on = |p: [f64; 3]| on_rail_deck(decks, p[0], p[2]);
    if on(a) || on(b) {
        return None;
    }
    let (mut a, mut b, mut ma, mut mb) = (a, b, ma, mb);
    let foot = |p: [f64; 3], m: [f64; 2]| at(p, m, SHOULDER_HALF * sd, SHOULDER_FOOT);
    // (where the deck's end runs at a skew to the track, the foot's line reaches it before
    // the centre line does: shortened on that side to `DECK_GAP` from the deck)
    let (fa, fb) = (foot(a, ma), foot(b, mb));
    match (on(fa), on(fb)) {
        (true, true) => return None,
        (false, false) => {}
        (fa_on, _) => {
            let (lo, hi) = deck_edge(&|f| on(lerp3(fa, fb, f)), fa_on);
            let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2))
                .sqrt()
                .max(1e-6);
            let f = (hi + (hi - lo).signum() * DECK_GAP / len).clamp(0.0, 1.0);
            let (c, mc) = (lerp3(a, b, f), lerp2(ma, mb, f));
            if fa_on {
                (a, ma) = (c, mc);
            } else {
                (b, mb) = (c, mc);
            }
        }
    }
    let (fa, fb) = (foot(a, ma), foot(b, mb));
    let g = |p: [f64; 3]| ground(p[0], p[2]);
    let (ga, gb) = (
        g(at(a, ma, BANK_OUT * sd, 0.0)).min(g(fa)),
        g(at(b, mb, BANK_OUT * sd, 0.0)).min(g(fb)),
    );
    if fa[1] - ga > BANK_MAX_DROP || fb[1] - gb > BANK_MAX_DROP {
        return None;
    }
    let (da, db) = (
        (fa[1] - ga + BANK_UNDER).max(BANK_MIN),
        (fb[1] - gb + BANK_UNDER).max(BANK_MIN),
    );
    // (the bottom runs straight between the ends: where the ground dips between them the
    // whole side goes down until it is `BANK_DIP` under it there too)
    let short = [0.25, 0.5, 0.75]
        .iter()
        .map(|&f| {
            let (c, m) = (lerp3(a, b, f), lerp2(ma, mb, f));
            let bottom = fa[1] - da + f * (fb[1] - db - fa[1] + da);
            bottom + BANK_DIP - g(at(c, m, BANK_OUT * sd, 0.0)).min(g(foot(c, m)))
        })
        .fold(0.0, f64::max);
    let (da, db) = (da + short, db + short);
    let out = |m: [f64; 2]| {
        let l = m[0].hypot(m[1]).max(1e-12);
        [m[0] / l * sd * FACE, m[1] / l * sd * FACE]
    };
    let (oa, ob) = (out(ma), out(mb));
    Some([
        fa,
        fb,
        [fb[0] + ob[0], fb[1] - db, fb[2] + ob[1]],
        [fa[0] + oa[0], fa[1] - da, fa[2] + oa[1]],
    ])
}

/// Width of a kerbstone across the slab's top [m] (the drawn kerbstones' figure, kept from
/// the picture: `0.15 m` or 0.3 of the half width if narrower; flagged, no basis of its
/// own). The slab's top is three strips: kerbstone, paving, kerbstone (where the slab is
/// cut at a road's asphalt, the kerbstone runs along the cut).
const KERBSTONE: f64 = 0.15;

/// How far a kerb's slab may lie over a road's asphalt before it is cut there [m]: `FACE`,
/// the width of the slab's own road-side face. (The baker lays the slab's road-side edge on
/// its road's asphalt edge at points 2 m apart; on a bend the straight edge between them
/// runs over the asphalt by the chord's sagitta, (2 m)^2 / (8 r): up to 3 cm on the scene's
/// kerbs, measured. An overlap within the face's width is the face itself standing on the
/// asphalt's edge; deeper, the slab would lie on the carriageway and is cut.)
pub const KERB_SEAT: f64 = FACE;
/// Spacing of the cross lines a kerb segment is made of where it is cut [m] (chosen: the
/// cut runs straight between them; on the asphalt's edges here, bending at radii of 10 m
/// and more, it departs from the edge by under 0.1^2 / 80 m, about 0.1 mm).
const KERB_STATION: f64 = 0.1;
/// Spacing of the points along a slab's edges and across it where asphalt is looked for
/// [m] (chosen: a fifth of the narrowest slab's paving; the cut's edge is then found to
/// 5 um between two of them by halving).
const KERB_PROBE: f64 = 0.02;
/// Halvings that find a cut's edge between two probes (0.02 m / 2^12, 5 um).
const KERB_HALVINGS: usize = 12;

/// What a triangle of a slab is (`slab_segment`: `Part::Kerb`, `Part::Platform`; the
/// picture's colour). A paving triangle's third corner is the middle of its quad (the
/// picture's shade per quad).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlabFace {
    /// The strips along the slab's edges (`SlabLine::stone`): a kerb's kerbstones (and
    /// along a cut), a platform's pale edge.
    Stone,
    /// The paving between them.
    Paving,
    /// A long side's ramp, `FACE` wide inside the slab, down to its foot.
    Side,
    /// An end's ramp (the slab's ends, `FACE` beyond them; a cut across the slab, `FACE`
    /// inside what remains) and its corners.
    End,
}

/// A slab along a line, as `slab_segment` makes it: a kerbed pavement's (`kerb_line`) or a
/// station platform's (`Platform`).
pub struct SlabLine<'a> {
    /// The line's points (plan; two or more) and the slab top's height at each.
    pub pts: &'a [[f64; 2]],
    pub top: &'a [f64],
    /// The unit normal (x, z) at point i: the direction the offsets across are taken along.
    pub nrm: &'a dyn Fn(usize) -> [f64; 2],
    /// The slab across: from offset `lo` to `hi` (lo < hi) along the normals.
    pub lo: f64,
    pub hi: f64,
    /// The width of the edge strip (`SlabFace::Stone`) along the lo and the hi edge.
    pub stone: [f64; 2],
}

/// A kerbed pavement's slab line: `w.thick` wide centred on its line, its top at `w.top`,
/// kerbstones `KERBSTONE` wide (0.3 of the half width if narrower) along both edges; `nrm`
/// is `kerb_normal` over `w`.
fn kerb_line<'a>(w: &'a Wall, nrm: &'a dyn Fn(usize) -> [f64; 2]) -> SlabLine<'a> {
    let h = 0.5 * w.thick;
    SlabLine {
        pts: &w.pts,
        top: &w.top,
        nrm,
        lo: -h,
        hi: h,
        stone: [KERBSTONE.min(0.3 * h); 2],
    }
}

/// The unit normal (x, z) of a kerbed pavement's line at its point `i` (from its two
/// neighbours, the ends from their one segment: as the slab was drawn before it was felt).
fn kerb_normal(w: &Wall, i: usize) -> [f64; 2] {
    let n = w.pts.len();
    let (a, b) = (w.pts[i.saturating_sub(1)], w.pts[(i + 1).min(n - 1)]);
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
}

/// Whether segment `i` of kerbed pavement `w` folds over itself: its slab, `w.thick` wide
/// between the cross lines at its two points, is not a convex quadrilateral, so somewhere
/// between them it would lie inside out (the pavement's line on the inside of a bend
/// tighter than its width, as on the hairpin of Via Dante Alighieri). (The slab's points
/// are bilinear in the fraction along and the offset across; the map's Jacobian is linear
/// in each, so it keeps its sign over the slab if it is positive at the four corners.)
pub fn kerb_folds(w: &Wall, i: usize) -> bool {
    slab_folds(&kerb_line(w, &|k| kerb_normal(w, k)), i)
}

/// `kerb_folds` for any slab line: segment `i` of `l` is not a convex quadrilateral.
fn slab_folds(l: &SlabLine, i: usize) -> bool {
    let (na, nb) = ((l.nrm)(i), (l.nrm)(i + 1));
    let (pa, pb) = (l.pts[i], l.pts[i + 1]);
    let cross = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
    [l.lo, l.hi].iter().any(|&o| {
        let along = [
            pb[0] + o * nb[0] - pa[0] - o * na[0],
            pb[1] + o * nb[1] - pa[1] - o * na[1],
        ];
        cross(along, na) <= 0.0 || cross(along, nb) <= 0.0
    })
}

/// A cross line of a kerb segment: where along it (0 to 1; beyond at the pavement's ends),
/// what part of the slab across is kept (offsets from its line), and what it is.
#[derive(Clone, Copy, PartialEq)]
enum SlabCross {
    /// The slab's top, its sides' ramps at the kept part's two edges.
    Top,
    /// The foot of an end's ramp: the slab starts after it (`out` the way away from the
    /// slab along the segment).
    Entry,
    /// The foot of an end's ramp: the slab stops before it.
    Exit,
}

/// The slab of segment `i` (points i and i + 1) of kerbed pavement `w` (`wall::KERB`, at
/// least two points): `w.thick` wide centred on its line, its top at `w.top`, but for what
/// would lie on a road's asphalt (`asphalt(x, z, y)`: (x, z) more than `KERB_SEAT` inside
/// the asphalt's edge of a road at the level of the slab's top `y`), which is left out, cut
/// at the asphalt's edge; and for a segment that folds over itself (`kerb_folds`), left
/// out whole, its neighbours ending at the points they share with it.
///
/// Its sides are ramps `FACE` wide inside what is kept, from the top down to their foot on
/// the kept part's edge: by the bank's rule (`bank`), `BANK_UNDER` under the lowest ground
/// (`ground`) at the foot and `BANK_OUT` out (the road side's out is over its asphalt), at
/// least `BANK_MIN` under the top. Nothing outside the slab changes height, the asphalt
/// beside it included. On the first and the last segment the end's ramp reaches `FACE`
/// beyond the end; where the cut crosses the slab, the end's ramp lies `FACE` inside what
/// is kept. Where less than `2 FACE` is kept across, the two ramps meet under the top.
///
/// The asphalt is looked for every `KERB_PROBE` along both edges and across both ends;
/// where none is found the segment is the two cross lines at its points (12 triangles),
/// else cross lines every `KERB_STATION` and at the cut's ends (found by halving).
/// Assumed: across one cross line the asphalt leaves one kept part (the longest is kept
/// if not; on this scene's kerbs it does), and the kept parts of two cross lines in a row
/// overlap across (the quad between them would cross the asphalt if not). Returns the
/// number of cross lines in a row whose kept parts do not overlap (none on this scene:
/// `where_kerbs_are_cut` asserts it).
pub fn kerb_segment(
    w: &Wall,
    i: usize,
    ground: &dyn Fn(f64, f64) -> f64,
    asphalt: &dyn Fn(f64, f64, f64) -> bool,
    out: &mut Vec<([[f64; 3]; 3], SlabFace)>,
) -> usize {
    slab_segment(
        &kerb_line(w, &|k| kerb_normal(w, k)),
        i,
        ground,
        asphalt,
        out,
    )
}

/// `kerb_segment` for any slab line (`SlabLine`): segment `i` of `l`, from `l.lo` to
/// `l.hi` across, its edge strips `l.stone` wide; the ends' ramps on its first and last
/// segment; what `asphalt` says is left out, cut.
pub fn slab_segment(
    l: &SlabLine,
    i: usize,
    ground: &dyn Fn(f64, f64) -> f64,
    asphalt: &dyn Fn(f64, f64, f64) -> bool,
    out: &mut Vec<([[f64; 3]; 3], SlabFace)>,
) -> usize {
    let n = l.pts.len();
    if n < 2 || i + 1 >= n || slab_folds(l, i) {
        return 0;
    }
    let (lo, hi) = (l.lo, l.hi);
    let (na, nb) = ((l.nrm)(i), (l.nrm)(i + 1));
    let (pa, pb) = (l.pts[i], l.pts[i + 1]);
    let len = (pb[0] - pa[0]).hypot(pb[1] - pa[1]).max(1e-9);
    let tng = [(pb[0] - pa[0]) / len, (pb[1] - pa[1]) / len];
    // (the plan point `o` across at `u` along: between the two points' cross lines, exact
    // on them, so two segments meet bit for bit)
    let pt = |u: f64, o: f64| -> [f64; 2] {
        let a = [pa[0] + o * na[0], pa[1] + o * na[1]];
        let b = [pb[0] + o * nb[0], pb[1] + o * nb[1]];
        if u == 0.0 {
            a
        } else if u == 1.0 {
            b
        } else {
            [a[0] + u * (b[0] - a[0]), a[1] + u * (b[1] - a[1])]
        }
    };
    let top = |u: f64| {
        if u <= 0.0 {
            l.top[i]
        } else if u >= 1.0 {
            l.top[i + 1]
        } else {
            l.top[i] + u * (l.top[i + 1] - l.top[i])
        }
    };
    let on = |u: f64, o: f64| {
        let p = pt(u, o);
        asphalt(p[0], p[1], top(u))
    };
    // (the bank's rule: `BANK_UNDER` under the lowest ground at `p` and `BANK_OUT` out along
    // `dir`, at least `BANK_MIN` under the top `y`)
    let foot = |p: [f64; 2], dir: [f64; 2], y: f64| {
        let g = ground(p[0], p[1]).min(ground(p[0] + BANK_OUT * dir[0], p[1] + BANK_OUT * dir[1]));
        (g - BANK_UNDER).min(y - BANK_MIN)
    };
    let m = ((hi - lo) / KERB_PROBE).ceil().max(1.0) as usize;
    let oq = |q: usize| {
        if q == m {
            hi
        } else {
            lo + (hi - lo) * q as f64 / m as f64
        }
    };
    // (the part kept across at `u`: off the asphalt)
    let kept = |u: f64| -> Option<(f64, f64)> {
        let off: Vec<bool> = (0..=m).map(|q| !on(u, oq(q))).collect();
        let (mut best, mut start) = (None::<(usize, usize)>, None);
        for q in 0..=m + 1 {
            match (q <= m && off[q], start) {
                (true, None) => start = Some(q),
                (false, Some(a)) => {
                    if best.is_none_or(|(b0, b1)| q - 1 - a > b1 - b0) {
                        best = Some((a, q - 1));
                    }
                    start = None;
                }
                _ => {}
            }
        }
        let (a, b) = best?;
        let edge = |on_o: f64, off_o: f64| {
            let (mut x, mut y) = (on_o, off_o);
            for _ in 0..KERB_HALVINGS {
                let mid = 0.5 * (x + y);
                if on(u, mid) {
                    x = mid
                } else {
                    y = mid
                }
            }
            y
        };
        let a = if a == 0 { lo } else { edge(oq(a - 1), oq(a)) };
        let b = if b == m { hi } else { edge(oq(b + 1), oq(b)) };
        Some((a, b))
    };
    let whole = Some((lo, hi));
    // (a folded neighbour is left out: the slab ends at the point they share)
    let ka = if i > 0 && slab_folds(l, i - 1) {
        None
    } else {
        kept(0.0)
    };
    let kb = if i + 2 < n && slab_folds(l, i + 1) {
        None
    } else {
        kept(1.0)
    };
    let k2 = (len / KERB_PROBE).ceil().max(1.0) as usize;
    let clear = ka == whole
        && kb == whole
        && !(0..=k2).any(|j| {
            let u = j as f64 / k2 as f64;
            on(u, lo) || on(u, hi)
        });
    let d = FACE / len;
    let mut st: Vec<(f64, (f64, f64), SlabCross)> = Vec::new();
    if i == 0 {
        if let Some(v) = ka {
            st.push((-d, v, SlabCross::Entry));
        }
    }
    if clear {
        st.push((0.0, (lo, hi), SlabCross::Top));
        st.push((1.0, (lo, hi), SlabCross::Top));
    } else {
        let k = (len / KERB_STATION).ceil().max(1.0) as usize;
        let mut prev: Option<(f64, bool)> = None;
        for j in 0..=k {
            let u = j as f64 / k as f64;
            let v = if j == 0 {
                ka
            } else if j == k {
                kb
            } else {
                kept(u)
            };
            if let Some((u0, had)) = prev {
                if had != v.is_some() {
                    // (where the cut crosses: halved to the last place with the slab)
                    let (mut x, mut y) = if had { (u0, u) } else { (u, u0) };
                    for _ in 0..KERB_HALVINGS {
                        let mid = 0.5 * (x + y);
                        if kept(mid).is_some() {
                            x = mid
                        } else {
                            y = mid
                        }
                    }
                    if had {
                        if x - d > u0 {
                            if let Some(c) = kept(x - d) {
                                st.push((x - d, c, SlabCross::Top));
                            }
                        }
                        if let Some(c) = kept(x) {
                            st.push((x, c, SlabCross::Exit));
                        }
                    } else {
                        if let Some(c) = kept(x) {
                            st.push((x, c, SlabCross::Entry));
                        }
                        if x + d < u {
                            if let Some(c) = kept(x + d) {
                                st.push((x + d, c, SlabCross::Top));
                            }
                        }
                    }
                }
            }
            if let Some(c) = v {
                st.push((u, c, SlabCross::Top));
            }
            prev = Some((u, v.is_some()));
        }
        // (between two cross lines the kept part's edges run straight: where a corner of
        // the asphalt reaches over one of them, as on the inside of a hairpin, a cross line
        // is put halfway, down to 1 mm apart)
        let over = |a: &(f64, (f64, f64), SlabCross), b: &(f64, (f64, f64), SlabCross)| {
            [(a.1 .0, b.1 .0), (a.1 .1, b.1 .1)]
                .iter()
                .any(|&(oa, ob)| {
                    let (p, q) = (pt(a.0, oa), pt(b.0, ob));
                    let k =
                        ((q[0] - p[0]).hypot(q[1] - p[1]) / (0.25 * KERB_PROBE)).ceil() as usize;
                    (1..k).any(|j| {
                        let f = j as f64 / k as f64;
                        let y = top(a.0 + f * (b.0 - a.0));
                        asphalt(p[0] + f * (q[0] - p[0]), p[1] + f * (q[1] - p[1]), y)
                    })
                })
        };
        let mut j = 0;
        while j + 1 < st.len() {
            let (a, b) = (st[j], st[j + 1]);
            if a.2 != SlabCross::Exit && (b.0 - a.0) * len > 1e-3 && over(&a, &b) {
                let u = 0.5 * (a.0 + b.0);
                if let Some(c) = kept(u) {
                    st.insert(j + 1, (u, c, SlabCross::Top));
                    continue;
                }
            }
            j += 1;
        }
    }
    if i + 2 == n {
        if let Some(v) = kb {
            st.push((1.0 + d, v, SlabCross::Exit));
        }
    }
    // (each cross line's six points: the two feet, the top's edges, the kerbstones' inner
    // edges)
    let cross = |&(u, (lo, hi), kind): &(f64, (f64, f64), SlabCross)| -> [[f64; 3]; 6] {
        let r = FACE.min(0.5 * (hi - lo));
        let mid = |o: f64| o.max(lo + r).min(hi - r);
        let os = [
            lo,
            lo + r,
            mid(lo + l.stone[0]),
            mid(hi - l.stone[1]),
            hi - r,
            hi,
        ];
        let y = top(u);
        let p = os.map(|o| pt(u, o));
        let ys = if kind == SlabCross::Top {
            // (at a point, its own normal, bit for bit: two segments' feet meet there)
            let nm = if u <= 0.0 {
                na
            } else if u >= 1.0 {
                nb
            } else {
                let nm = [na[0] + u * (nb[0] - na[0]), na[1] + u * (nb[1] - na[1])];
                let l = nm[0].hypot(nm[1]).max(1e-12);
                [nm[0] / l, nm[1] / l]
            };
            let (fl, fh) = (foot(p[0], [-nm[0], -nm[1]], y), foot(p[5], nm, y));
            let ym = if r >= FACE {
                y
            } else {
                y.min(fl + (y - fl) * r / FACE)
                    .min(fh + (y - fh) * r / FACE)
            };
            [fl, ym, ym, ym, ym, fh]
        } else {
            let dir = if kind == SlabCross::Exit {
                tng
            } else {
                [-tng[0], -tng[1]]
            };
            p.map(|q| foot(q, dir, y))
        };
        std::array::from_fn(|c| [p[c][0], ys[c], p[c][1]])
    };
    const ACROSS: [SlabFace; 5] = [
        SlabFace::Side,
        SlabFace::Stone,
        SlabFace::Paving,
        SlabFace::Stone,
        SlabFace::Side,
    ];
    let mut tri = |p: [[f64; 3]; 3], f: SlabFace| {
        let det =
            (p[1][0] - p[0][0]) * (p[2][2] - p[0][2]) - (p[2][0] - p[0][0]) * (p[1][2] - p[0][2]);
        if det.abs() > 1e-12 {
            out.push((p, f));
        }
    };
    let mut switched = 0;
    for s in st.windows(2) {
        if s[0].2 == SlabCross::Exit {
            continue;
        }
        if s[0].1 .1 < s[1].1 .0 || s[1].1 .1 < s[0].1 .0 {
            switched += 1;
        }
        let end = s[0].2 != SlabCross::Top || s[1].2 != SlabCross::Top;
        let (a, b) = (cross(&s[0]), cross(&s[1]));
        for c in 0..5 {
            let f = if end { SlabFace::End } else { ACROSS[c] };
            if f == SlabFace::Paving {
                // (the paving, wide, about its middle: on a bend its quad is not flat, and
                // two triangles would leave its top up to 1 mm off the slab's line, measured)
                let q = [a[c], b[c], b[c + 1], a[c + 1]];
                let m: [f64; 3] =
                    std::array::from_fn(|k| 0.25 * q.iter().map(|v| v[k]).sum::<f64>());
                for k in 0..4 {
                    tri([q[k], q[(k + 1) % 4], m], f);
                }
            } else {
                // (split along the diagonal inside the quad: on a cut, its corners need not
                // make a convex one)
                let turn = |p: [f64; 3], q: [f64; 3], r: [f64; 3]| {
                    (q[0] - p[0]) * (r[2] - p[2]) - (r[0] - p[0]) * (q[2] - p[2])
                };
                if turn(a[c], b[c], b[c + 1]) * turn(a[c], b[c + 1], a[c + 1]) >= 0.0 {
                    tri([a[c], b[c], b[c + 1]], f);
                    tri([a[c], b[c + 1], a[c + 1]], f);
                } else {
                    tri([a[c], b[c], a[c + 1]], f);
                    tri([b[c], b[c + 1], a[c + 1]], f);
                }
            }
        }
    }
    switched
}

/// `kerb_segment` over `t`'s model: its ground with the road roughness at scale 0 for the
/// feet, and for the cut its roads' asphalt more than `KERB_SEAT` inside the edge at a level
/// within `LEVEL_MARGIN` of the slab's top (a road at another level is never felt with the
/// kerb's top: `SceneTerrain::level_height`).
pub fn kerb_tris(
    t: &SceneTerrain,
    w: &Wall,
    i: usize,
    out: &mut Vec<([[f64; 3]; 3], SlabFace)>,
) -> usize {
    kerb_segment(
        w,
        i,
        &|x, z| t.ground_at_with(x, z, 0.0),
        &|x, z, y| kerb_on_asphalt(t, x, z, y, KERB_SEAT),
        out,
    )
}

/// Whether a kerb's slab at (x, z), its top at `y`, would lie more than `inside` inside the
/// asphalt's edge of a road at its level (`kerb_tris`'s test, with `KERB_SEAT`).
pub fn kerb_on_asphalt(t: &SceneTerrain, x: f64, z: f64, y: f64, inside: f64) -> bool {
    t.on_asphalt_with(x, z, y, inside, LEVEL_MARGIN, 0.0)
}

/// A station building (the baker gives `building=train_station` a hipped roof and the
/// stations' ochre; Castel di Tusa's is cream).
pub fn is_station(b: &Building) -> bool {
    matches!(b.wall_rgb, [222, 176, 100] | [236, 226, 198]) && b.roof == roof::HIP
}

/// Mean of a footprint's points.
pub fn centre(pts: &[[f64; 2]]) -> [f64; 2] {
    let n = pts.len().max(1) as f64;
    [
        pts.iter().map(|p| p[0]).sum::<f64>() / n,
        pts.iter().map(|p| p[1]).sum::<f64>() / n,
    ]
}

/// A platform's track-side edge and its back, off the track's centre line [m], and its top
/// over the formation [m]: the figures of the platform the game drew before it was felt
/// (`structures_view::station`), kept; flagged: they have no basis of their own (the top
/// stands 0.3 m over the rails' tops, `RAIL_TOP`; not checked against a period figure).
pub const PLATFORM_EDGE: f64 = 1.75;
pub const PLATFORM_BACK: f64 = 4.75;
pub const PLATFORM_TOP: f64 = 0.9;
/// The pale strip along a platform's edge [m] (the old picture's, kept; flagged).
const PLATFORM_STRIP: f64 = 0.3;
/// A platform's length either side of the track's point nearest its building [m] (the old
/// picture's 150 m, kept; flagged), and how near the building the track must pass (40 m).
const PLATFORM_HALF: f64 = 75.0;
const PLATFORM_REACH: f64 = 40.0;

/// A station's platform: a slab along the track nearest the station building (within
/// `PLATFORM_REACH` of its footprint's centre), on the building's side, from
/// `PLATFORM_EDGE` to `PLATFORM_BACK` off the track's centre line, its top `PLATFORM_TOP`
/// over the formation, `PLATFORM_HALF` either side of the track's point nearest the
/// building (in whole steps of the line's first segment, as drawn before). Its track-side
/// face, its back and its ends are ramps `FACE` wide inside it, down to their foot by the
/// bank's rule (`slab_segment`). It never lies over another track's bed: where it would
/// (within `SHOULDER_HALF` of another line's centre line at its level, as where a second
/// track runs in beside it at a station's end), that part is left out, cut there as a kerb
/// is at the asphalt (`platform_tris`). A line that continues its own track end to end
/// (`continues`) is that track, not another.
pub struct Platform {
    /// The line (`Scene::railway`) and its points the platform runs along (i0 to i1).
    pub line: usize,
    pub i0: usize,
    /// The side of the line it is on (1: along the line's left normal, `[-dz, dx]`).
    pub side: f64,
    pts: Vec<[f64; 2]>,
    top: Vec<f64>,
    nrm: Vec<[f64; 2]>,
    /// The other lines' segments that pass within `SHOULDER_HALF` + 1 m of its plan box
    /// (not those of a line continuing its own, `continues`).
    others: Vec<[[f64; 3]; 2]>,
}

/// How far another track's formation may lie above or below a platform's formation and
/// still have its bed kept clear of the platform [m] (assumed, flagged: the tracks at a
/// station run at one level; a line crossing on a bridge or in a cutting would not).
const PLATFORM_LEVEL: f64 = 2.0;

impl Platform {
    /// Whether (x, z) lies over another track's bed at the platform's level: within
    /// `SHOULDER_HALF` of its centre line, its formation within `PLATFORM_LEVEL` of the
    /// platform's (top `y` less `PLATFORM_TOP`).
    fn over_other_bed(&self, x: f64, z: f64, y: f64) -> bool {
        self.near_other_bed(x, z, y, SHOULDER_HALF)
    }

    /// `over_other_bed` within `reach` of the other line's centre line.
    fn near_other_bed(&self, x: f64, z: f64, y: f64, reach: f64) -> bool {
        let f = y - PLATFORM_TOP;
        self.others.iter().any(|[a, b]| {
            // (a segment whose box, grown by `reach`, misses the point: at once)
            if x < a[0].min(b[0]) - reach
                || x > a[0].max(b[0]) + reach
                || z < a[2].min(b[2]) - reach
                || z > a[2].max(b[2]) + reach
            {
                return false;
            }
            let d = [b[0] - a[0], b[2] - a[2]];
            let dd = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
            let u = (((x - a[0]) * d[0] + (z - a[2]) * d[1]) / dd).clamp(0.0, 1.0);
            (x - a[0] - u * d[0]).hypot(z - a[2] - u * d[1]) < reach
                && (a[1] + u * (b[1] - a[1]) - f).abs() < PLATFORM_LEVEL
        })
    }

    /// Its slab line (offsets along the track's own normals; its point k is the line's
    /// point i0 + k).
    pub fn slab<'a>(&'a self, nrm: &'a dyn Fn(usize) -> [f64; 2]) -> SlabLine<'a> {
        let (lo, hi, stone) = if self.side > 0.0 {
            (PLATFORM_EDGE, PLATFORM_BACK, [PLATFORM_STRIP, 0.0])
        } else {
            (-PLATFORM_BACK, -PLATFORM_EDGE, [0.0, PLATFORM_STRIP])
        };
        SlabLine {
            pts: &self.pts,
            top: &self.top,
            nrm,
            lo,
            hi,
            stone,
        }
    }

    /// The track's unit normal at the platform's point k (from the line's neighbours of
    /// its point i0 + k, as the track's frame).
    pub fn normal(&self, k: usize) -> [f64; 2] {
        self.nrm[k]
    }

    /// The point segment `k` is drawn from (`GroundTri::own`: its chunk): the segment's
    /// first corner on the track side, a corner of its slab (the track's own point may lie
    /// in another chunk than all of the slab).
    pub fn anchor(&self, k: usize) -> [f64; 2] {
        let o = self.side * PLATFORM_EDGE;
        [
            self.pts[k][0] + o * self.nrm[k][0],
            self.pts[k][1] + o * self.nrm[k][1],
        ]
    }

    /// Its points (plan) along the track and the platform top's height at each.
    pub fn points(&self) -> (&[[f64; 2]], &[f64]) {
        (&self.pts, &self.top)
    }
}

/// The track's point nearest a station building `b` (line, point), if one lies within
/// `PLATFORM_REACH` of its footprint's centre (the platform's and the station's furniture's
/// track, `structures_view::station`).
pub fn station_track(scene: &Scene, b: &Building) -> Option<(usize, usize)> {
    let c = centre(&b.pts);
    let mut best = (f64::INFINITY, 0usize, 0usize);
    for (li, l) in scene.railway.iter().enumerate() {
        for (i, q) in l.pts.iter().enumerate() {
            let d = (q[0] - c[0]).hypot(q[2] - c[1]);
            if d < best.0 {
                best = (d, li, i);
            }
        }
    }
    (best.0 <= PLATFORM_REACH).then_some((best.1, best.2))
}

/// Whether line `o` continues line `l` end to end, the same track in another record: an end
/// of one within 1 mm of an end of the other (in plan and level), the two running on from
/// there in one direction (within about 8 degrees: cos 0.99). Both figures are chosen, not
/// derived (flagged): 1 mm because records split from one track share the point where they
/// meet, so their ends agree to rounding, while two tracks' centre lines lie about 4 m apart;
/// 8 degrees because a track bends by a degree or two between points a few metres apart on
/// its curves, while a track that ends where another ends and runs back beside it points the
/// other way. A second track that leaves at a switch from a point inside the line is not
/// excluded. One that starts at the line's very end and runs on within 8 degrees of it (a
/// switch at the record's end) counts as the line's own: harmless, as it runs on beyond that
/// end, so beyond the platform's end too, and never beside the platform.
#[doc(hidden)] // (public for the tests' own judge of another track, `other_track`)
pub fn continues(l: &[[f64; 3]], o: &[[f64; 3]]) -> bool {
    if l.len() < 2 || o.len() < 2 {
        return false;
    }
    // (each end and the direction from it into its line)
    let ends = |v: &[[f64; 3]]| {
        let n = v.len();
        [(v[0], v[1]), (v[n - 1], v[n - 2])].map(|(a, b)| {
            let d = [b[0] - a[0], b[2] - a[2]];
            let len = d[0].hypot(d[1]).max(1e-12);
            (a, [d[0] / len, d[1] / len])
        })
    };
    ends(l).iter().any(|(p, dp)| {
        ends(o).iter().any(|(q, dq)| {
            (p[0] - q[0]).hypot(p[2] - q[2]) < 1e-3
                && (p[1] - q[1]).abs() < 1e-3
                && dp[0] * dq[0] + dp[1] * dq[1] < -0.99
        })
    })
}

/// The scene's station platforms (`Platform`), one per station building that has a track
/// within `PLATFORM_REACH`, in the buildings' order.
pub fn platforms(scene: &Scene) -> Vec<Platform> {
    let mut out = Vec::new();
    for b in scene.buildings.iter().filter(|b| is_station(b)) {
        let c = centre(&b.pts);
        let Some((bl, bi)) = station_track(scene, b) else {
            continue;
        };
        let l = &scene.railway[bl].pts;
        let n = l.len();
        if n < 2 {
            continue;
        }
        let nrm = |i: usize| {
            let (a, b) = (l[i.saturating_sub(1)], l[(i + 1).min(n - 1)]);
            let len = (b[0] - a[0]).hypot(b[2] - a[2]).max(1e-9);
            [-(b[2] - a[2]) / len, (b[0] - a[0]) / len]
        };
        let (p0, n0) = (l[bi], nrm(bi));
        let side = if (c[0] - p0[0]) * n0[0] + (c[1] - p0[2]) * n0[1] >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let step = (l[1][0] - l[0][0]).hypot(l[1][2] - l[0][2]).max(0.5);
        let half = (PLATFORM_HALF / step) as usize;
        let (i0, i1) = (bi.saturating_sub(half), (bi + half).min(n - 1));
        if i1 <= i0 {
            continue;
        }
        let (mut bx, mut bz) = (
            [f64::INFINITY, f64::NEG_INFINITY],
            [f64::INFINITY, f64::NEG_INFINITY],
        );
        for q in &l[i0..=i1] {
            bx = [bx[0].min(q[0]), bx[1].max(q[0])];
            bz = [bz[0].min(q[2]), bz[1].max(q[2])];
        }
        let m = PLATFORM_BACK + SHOULDER_HALF + 1.0;
        let others = scene
            .railway
            .iter()
            .enumerate()
            .filter(|(li, o)| *li != bl && !continues(l, &o.pts))
            .flat_map(|(_, o)| o.pts.windows(2).map(|w| [w[0], w[1]]))
            .filter(|[a, b]| {
                a[0].max(b[0]) > bx[0] - m
                    && a[0].min(b[0]) < bx[1] + m
                    && a[2].max(b[2]) > bz[0] - m
                    && a[2].min(b[2]) < bz[1] + m
            })
            .collect();
        out.push(Platform {
            others,
            line: bl,
            i0,
            side,
            pts: (i0..=i1).map(|i| [l[i][0], l[i][2]]).collect(),
            top: (i0..=i1).map(|i| l[i][1] + PLATFORM_TOP).collect(),
            nrm: (i0..=i1).map(nrm).collect(),
        });
    }
    out
}

/// Segment `seg` of platform `p` over `t`'s model (`slab_segment`): its feet by the
/// ground with the road roughness at scale 0; cut where it would lie over another track's
/// bed (`Platform::over_other_bed`).
pub fn platform_tris(
    t: &SceneTerrain,
    p: &Platform,
    seg: usize,
    out: &mut Vec<([[f64; 3]; 3], SlabFace)>,
) -> usize {
    let nrm = |k: usize| p.nrm[k];
    slab_segment(
        &p.slab(&nrm),
        seg,
        &|x, z| t.ground_at_with(x, z, 0.0),
        &|x, z, y| p.over_other_bed(x, z, y),
        out,
    )
}

/// How far a railway bridge deck's parapet reaches in from the deck's edge [m] (the
/// picture's parapet, `structures_view::rail_bridge`: 0.35 m thick; kept, flagged).
pub const PARAPET: f64 = 0.35;

/// The railway's bridge decks that carry a top (`rail_decks`' records: girder, arch and
/// street decks, two points or more), in the scene's order.
pub fn deck_records(scene: &Scene) -> Vec<Scenery> {
    scene
        .scenery
        .iter()
        .filter(|s| {
            matches!(
                s.kind,
                scenery::RAIL_GIRDER | scenery::RAIL_ARCH | scenery::RAIL_DECK
            ) && s.pts.len() >= 2
        })
        .cloned()
        .collect()
}

/// The plan corners of segment `i` of rail deck `sc`'s top (its points i and i + 1), as the
/// picture lays the deck (`DeckFrame::edge`: a skewed deck's ends along its abutments),
/// from `PARAPET` inside one edge to `PARAPET` inside the other, at the formation level:
/// (left at i, right at i, right at i + 1, left at i + 1). `None` for a deck too narrow.
pub fn deck_quad(sc: &Scenery, i: usize) -> Option<[[f64; 3]; 4]> {
    let df = DeckFrame::new(sc)?;
    let inn = sc.half - PARAPET;
    if inn <= 0.0 || i + 1 >= sc.pts.len() {
        return None;
    }
    let at = |s: f64, k: usize| {
        let (p, y) = df.edge(s, df.lam(k));
        [p[0], y, p[1]]
    };
    Some([at(inn, i), at(-inn, i), at(-inn, i + 1), at(inn, i + 1)])
}

/// Segment `i` of rail deck `sc`'s top (`deck_quad`): two triangles at the formation level,
/// flat across. Its sides have no ramp: the parapets stand on them (walls: drawn, not
/// felt). Nor do its ends: past each end lies the fill behind it (`deck_end_tris`), which
/// starts at the deck's end edge at its level and falls to the bed's shoulder (the
/// abutments are drawn, not felt; `the_step_off_a_decks_end`).
/// Like the rest of the set it is felt from at most `LEVEL_MARGIN` under it, so not from a
/// road or valley under the bridge deeper than that (`a_deck_is_never_felt_from_below`).
/// Where the bed stands higher (its ballast and shoulders, out to 2.16 m from the centre
/// line) the bed is felt; beyond, the deck.
pub fn deck_tris(sc: &Scenery, i: usize, out: &mut Vec<([[f64; 3]; 3], Part)>) {
    let Some([a, b, c, d]) = deck_quad(sc, i) else {
        return;
    };
    let part = Part::Deck {
        arch: sc.kind == scenery::RAIL_ARCH,
    };
    out.push(([a, b, c], part));
    out.push(([a, c, d], part));
}

/// How far the fill behind a rail deck's end reaches along the track past the deck's
/// farther end corner [m] (chosen, flagged; no published or drawn figure behind it: the
/// length over which the fill's fall from the deck's level to under the shoulders' foot,
/// 0.31 m, is about 14 %, 8 degrees, a slope a car's wheel rolls down without bottoming,
/// while the fill stays short beside the embankment. The drawn abutment block,
/// `DeckFrame::abutment`, lies under the deck, from 0.2 m outside the end face to 2.2 m
/// inward, so it is not the basis.)
pub const DECK_FILL: f64 = 2.2;

/// How far under the shoulders' foot the fill's back edge lies [m] (chosen, flagged: as
/// `SINK`, 1 cm, so that the bed's shoulder there stands over it although the fill's level
/// comes from the deck's last segment's grade, not the track's beyond the end).
const DECK_FILL_SINK: f64 = 0.01;

/// The top of the fill behind end `end` (0 at the deck's first point, 1 at its last) of rail
/// deck `sc`: [A, B, B', A'], A and B the deck top's end corners (`deck_quad`'s, the same
/// bits: the fill shares the deck's end edge), A' and B' straight out from them along the
/// deck's end segment to one line square to it, `DECK_FILL` past the farther of the two
/// (on a skewed deck the corner farther out; past the deck's last point if both lie short
/// of it), at the deck's last point's level carried on its end segment's grade
/// `DECK_FILL_SINK` under the shoulders' foot. And the outward direction (plan, unit).
/// `None` for a deck without a top.
pub fn deck_fill_quad(sc: &Scenery, end: usize) -> Option<([[f64; 3]; 4], [f64; 2])> {
    let n = sc.pts.len();
    if n < 2 {
        return None;
    }
    let (a, b) = if end == 0 {
        let q = deck_quad(sc, 0)?;
        (q[0], q[1])
    } else {
        let q = deck_quad(sc, n - 2)?;
        (q[3], q[2])
    };
    let (p, q) = if end == 0 {
        (sc.pts[0], sc.pts[1])
    } else {
        (sc.pts[n - 1], sc.pts[n - 2])
    };
    let len = (p[0] - q[0]).hypot(p[2] - q[2]);
    if len < 1e-9 {
        return None;
    }
    let o = [(p[0] - q[0]) / len, (p[2] - q[2]) / len];
    let grade = (p[1] - q[1]) / len;
    let d = |v: [f64; 3]| (v[0] - p[0]) * o[0] + (v[2] - p[2]) * o[1];
    let reach = d(a).max(d(b)).max(0.0) + DECK_FILL;
    let y = p[1] + grade * reach + SHOULDER_FOOT - DECK_FILL_SINK;
    let back = |v: [f64; 3]| {
        let k = reach - d(v);
        [v[0] + o[0] * k, y, v[2] + o[1] * k]
    };
    Some(([a, b, back(b), back(a)], o))
}

/// The fill's three outer edges (`deck_fill_quad`): (top corner, top corner, outward unit
/// direction in plan): the side from A to A', the back from A' to B', the side from B' to B.
fn deck_fill_edges(qd: &[[f64; 3]; 4], o: [f64; 2]) -> [([f64; 3], [f64; 3], [f64; 2]); 3] {
    let [a, b, bb, ab] = *qd;
    // (across from B to A, less its part along the track: A's side outwards)
    let c = [a[0] - b[0], a[2] - b[2]];
    let along = c[0] * o[0] + c[1] * o[1];
    let s = [c[0] - along * o[0], c[1] - along * o[1]];
    let l = s[0].hypot(s[1]).max(1e-12);
    let s = [s[0] / l, s[1] / l];
    [(a, ab, s), (ab, bb, o), (bb, b, [-s[0], -s[1]])]
}

/// The fill behind end `end` of rail deck `sc` (`deck_fill_quad`), closing the drop off the
/// deck's end beside the track: its top, two triangles from the deck's end edge (at the
/// deck's level, where the deck's top ends) falling to its back edge under the shoulders'
/// foot, so that a wheel leaving the deck over the shoulder rolls down it onto the shoulder
/// (felt where it stands over the bed; under the ballast it is buried), and on a skewed deck
/// it covers the gap between the deck's drawn end and the bank's side at the corner farther
/// back. On a skewed deck the top's two triangles are two planes with a crease (the back
/// edge is square to the line, the end edge skewed): up to about 15 % across in one of them
/// on the longest fill (8.1 m), nowhere over the formation.
/// Its two sides and its back fall to the ground by the bank's rule (`bank`: `BANK_UNDER`
/// under the lowest ground at the top's corner and `BANK_OUT` out, at least `BANK_MIN`, none
/// over ground more than `BANK_MAX_DROP` down), `FACE` outwards. Within the deck's width:
/// beyond the shoulders' foot (2.6 m) a wheel still leaves the embankment, now over the
/// fill's side or back, lower by up to 0.31 m than off the deck's end before.
pub fn deck_end_tris(
    ground: &dyn Fn(f64, f64) -> f64,
    sc: &Scenery,
    end: usize,
    out: &mut Vec<([[f64; 3]; 3], Part)>,
) {
    let Some((qd, o)) = deck_fill_quad(sc, end) else {
        return;
    };
    let [a, b, bb, ab] = qd;
    let top = Part::DeckEnd { side: false };
    out.push(([a, b, bb], top));
    out.push(([a, bb, ab], top));
    let depth = |p: [f64; 3], u: [f64; 2]| {
        let g = ground(p[0], p[2]).min(ground(p[0] + u[0] * BANK_OUT, p[2] + u[1] * BANK_OUT));
        (p[1] - g <= BANK_MAX_DROP).then(|| (p[1] - g + BANK_UNDER).max(BANK_MIN))
    };
    for (p, q, u) in deck_fill_edges(&qd, o) {
        let (Some(dp), Some(dq)) = (depth(p, u), depth(q, u)) else {
            continue;
        };
        let lp = [p[0] + u[0] * FACE, p[1] - dp, p[2] + u[1] * FACE];
        let lq = [q[0] + u[0] * FACE, q[1] - dq, q[2] + u[1] * FACE];
        let side = Part::DeckEnd { side: true };
        out.push(([p, q, lq], side));
        out.push(([p, lq, lp], side));
    }
}

/// The plan outline the fill behind end `end` of rail deck `sc` marks on the coarse map: the
/// convex hull of its top's corners and its sides' feet (`FACE` out, a little more for
/// rounding), counter-clockwise.
pub fn deck_end_hull(sc: &Scenery, end: usize) -> Option<Vec<[f64; 2]>> {
    let (qd, o) = deck_fill_quad(sc, end)?;
    let mut v: Vec<[f64; 2]> = qd.iter().map(|q| [q[0], q[2]]).collect();
    for (p, q, u) in deck_fill_edges(&qd, o) {
        for c in [p, q] {
            v.push([c[0] + u[0] * 1.01 * FACE, c[2] + u[1] * 1.01 * FACE]);
        }
    }
    Some(convex_hull(v))
}

/// The plan outline of segment `i` of slab line `l` with any cut left uncut: its four
/// corners, and on the first and the last segment the end's ramp `FACE` beyond (no
/// terrain: every triangle `slab_segment` makes lies in their convex hull).
fn slab_outline(l: &SlabLine, i: usize) -> Vec<[f64; 2]> {
    let n = l.pts.len();
    let (na, nb) = ((l.nrm)(i), (l.nrm)(i + 1));
    let (pa, pb) = (l.pts[i], l.pts[i + 1]);
    let len = (pb[0] - pa[0]).hypot(pb[1] - pa[1]).max(1e-9);
    let at = |u: f64, o: f64| {
        let a = [pa[0] + o * na[0], pa[1] + o * na[1]];
        let b = [pb[0] + o * nb[0], pb[1] + o * nb[1]];
        [a[0] + u * (b[0] - a[0]), a[1] + u * (b[1] - a[1])]
    };
    let mut v = Vec::with_capacity(8);
    let d = FACE / len;
    // (a little more than `FACE` beyond, for rounding)
    let (u0, u1) = (
        if i == 0 { -1.01 * d } else { 0.0 },
        if i + 2 == n { 1.0 + 1.01 * d } else { 1.0 },
    );
    for u in [u0, u1] {
        for o in [l.lo, l.hi] {
            v.push(at(u, o));
        }
    }
    v
}

/// The plan outline segment `i` of kerbed pavement `w` marks on the coarse map: the convex
/// hull of `slab_outline`, counter-clockwise (every triangle `kerb_segment` makes lies in
/// it: `every_kerb_in_every_chunk_it_reaches`).
pub fn kerb_hull(w: &Wall, i: usize) -> Vec<[f64; 2]> {
    slab_hull(&kerb_line(w, &|k| kerb_normal(w, k)), i)
}

/// `kerb_hull` for any slab line.
pub fn slab_hull(l: &SlabLine, i: usize) -> Vec<[f64; 2]> {
    convex_hull(slab_outline(l, i))
}

/// The convex hull of plan points `v`, counter-clockwise (monotone chain; collinear
/// points dropped).
fn convex_hull(mut v: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    v.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    v.dedup();
    if v.len() < 3 {
        return v;
    }
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut hull: Vec<[f64; 2]> = Vec::with_capacity(2 * v.len());
    for pass in 0..2 {
        let start = hull.len();
        let pts: Vec<[f64; 2]> = if pass == 0 {
            v.clone()
        } else {
            v.iter().rev().copied().collect()
        };
        for p in pts {
            while hull.len() >= start + 2
                && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0
            {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    hull
}

/// Whether the triangle `p` (plan: x, z) overlaps the square cell `[x0, x0 + CELL] x
/// [z0, z0 + CELL]` grown by `eps` on every side (separating axes: the square's two and
/// the triangle's three edges' normals).
fn tri_meets_cell(p: &[[f64; 3]; 3], x0: f64, z0: f64, eps: f64) -> bool {
    let (lo, hi) = ([x0 - eps, z0 - eps], [x0 + CELL + eps, z0 + CELL + eps]);
    let q = p.map(|v| [v[0], v[2]]);
    for a in 0..2 {
        if q.iter().all(|v| v[a] < lo[a]) || q.iter().all(|v| v[a] > hi[a]) {
            return false;
        }
    }
    let corners = [
        [lo[0], lo[1]],
        [hi[0], lo[1]],
        [hi[0], hi[1]],
        [lo[0], hi[1]],
    ];
    for k in 0..3 {
        let (a, b, c) = (q[k], q[(k + 1) % 3], q[(k + 2) % 3]);
        let nrm = [-(b[1] - a[1]), b[0] - a[0]];
        let side = |v: [f64; 2]| (v[0] - a[0]) * nrm[0] + (v[1] - a[1]) * nrm[1];
        let s = side(c);
        if s == 0.0 {
            continue;
        }
        if corners.iter().all(|&v| side(v) * s.signum() < 0.0) {
            return false;
        }
    }
    true
}

/// The earth behind walls is felt exactly as it was before it joined the set, when it had
/// an index of its own: over 8 m blocks of 2 m cells from the corner of its extent, a
/// triangle counted at a point only where the point's 2 m cell lay in the triangle's plan
/// box (its corners as `a`, `a + e1`, `a + e2`) and the point passed its barycentric test
/// (1e-9 tolerance). A point within that tolerance of a triangle but outside its box in
/// another 2 m cell was not on it. `FillGrid` keeps that grid, and each fill triangle its
/// box's 2 m cells (`FillMeta`), so that the set answers the same bits at every point.
///
/// This is a leftover of the old index, kept only to reproduce main's bits. A point in a
/// triangle's box is always in one of its cells, so the cell test turns away only points
/// outside the box that the barycentric tolerance lets in: at most about 5e-9 of the
/// triangle's longest plan edge out (the longest 8.78 m on tusa-cefalu of scene pack 3: 44
/// nm; 5.43 m on busa: 27 nm), and only
/// where a 2 m grid line passes that close. It goes, with `fill_direct`, when the earth moves
/// to the set's general rule (stage 6 of *drawn is felt*, with the other agreement
/// adjustments).
#[derive(Clone, Copy, Debug)]
struct FillGrid {
    x0: f64,
    z0: f64,
    /// The grid's size in 2 m cells (0: no earth).
    nx: usize,
    nz: usize,
}

/// The old index's block [m] and cells per block side.
const FILL_BLOCK: f64 = 8.0;
const FILL_SUB: usize = 4;

impl FillGrid {
    const NONE: FillGrid = FillGrid {
        x0: 0.0,
        z0: 0.0,
        nx: 0,
        nz: 0,
    };

    /// The grid over the plan boxes `bbs` ([x0, x1, z0, z1]) of every fill triangle.
    fn over(bbs: impl Iterator<Item = [f64; 4]>) -> FillGrid {
        let mut any = false;
        let ext = bbs.fold(
            [
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ],
            |e, b| {
                any = true;
                [
                    e[0].min(b[0]),
                    e[1].max(b[1]),
                    e[2].min(b[2]),
                    e[3].max(b[3]),
                ]
            },
        );
        if !any {
            return FillGrid::NONE;
        }
        let c = FILL_BLOCK;
        let (x0, z0) = ((ext[0] / c).floor() * c, (ext[2] / c).floor() * c);
        let nx = ((ext[1] - x0) / c).floor() as usize + 1;
        let nz = ((ext[3] - z0) / c).floor() as usize + 1;
        FillGrid {
            x0,
            z0,
            nx: nx * FILL_SUB,
            nz: nz * FILL_SUB,
        }
    }

    /// The 2 m cell of (x, z), `None` outside the grid.
    #[inline]
    fn cell(&self, x: f64, z: f64) -> Option<(u32, u32)> {
        let n = FILL_SUB as f64;
        let (fx, fz) = (
            (x - self.x0) / FILL_BLOCK * n,
            (z - self.z0) / FILL_BLOCK * n,
        );
        if !(fx >= 0.0 && fz >= 0.0 && fx < self.nx as f64 && fz < self.nz as f64) {
            return None;
        }
        Some((fx as usize as u32, fz as usize as u32))
    }

    /// The 2 m cells (columns i0..=i1, rows k0..=k1) of the plan box `bb`.
    fn cells(&self, bb: [f64; 4]) -> [u32; 4] {
        let f = FILL_BLOCK / FILL_SUB as f64;
        [
            ((bb[0] - self.x0) / f).floor() as usize as u32,
            (((bb[1] - self.x0) / f).floor() as usize).min(self.nx - 1) as u32,
            ((bb[2] - self.z0) / f).floor() as usize as u32,
            (((bb[3] - self.z0) / f).floor() as usize).min(self.nz - 1) as u32,
        ]
    }
}

/// A fill triangle's plan box as the old index took it: corner a and a + its edges.
fn fill_box(p: &[[f64; 3]; 3]) -> [f64; 4] {
    let (a, e1, e2) = (
        [p[0][0], p[0][2]],
        [p[1][0] - p[0][0], p[1][2] - p[0][2]],
        [p[2][0] - p[0][0], p[2][2] - p[0][2]],
    );
    let xs = [a[0], a[0] + e1[0], a[0] + e2[0]];
    let zs = [a[1], a[1] + e1[1], a[1] + e2[1]];
    [
        xs.iter().copied().fold(f64::INFINITY, f64::min),
        xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        zs.iter().copied().fold(f64::INFINITY, f64::min),
        zs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    ]
}

/// 1 / the determinant of `p`'s plan edges, `None` for a triangle standing on edge in plan
/// (under 1e-9: nothing to feel, as the old index left it out).
#[inline]
fn fill_inv(p: &[[f64; 3]; 3]) -> Option<f64> {
    let e1 = [p[1][0] - p[0][0], p[1][2] - p[0][2]];
    let e2 = [p[2][0] - p[0][0], p[2][2] - p[0][2]];
    let det = e1[0] * e2[1] - e2[0] * e1[1];
    if det.abs() < 1e-9 {
        return None;
    }
    Some(1.0 / det)
}

/// The height of fill triangle `p` over (x, z) if the point is on it (edges included, 1e-9
/// of the barycentric weights), in the old index's arithmetic.
#[inline]
fn fill_y(p: &[[f64; 3]; 3], inv: f64, x: f64, z: f64) -> Option<f64> {
    let (dx, dz) = (x - p[0][0], z - p[0][2]);
    let (e1, e2) = (
        [p[1][0] - p[0][0], p[1][2] - p[0][2]],
        [p[2][0] - p[0][0], p[2][2] - p[0][2]],
    );
    let u = (dx * e2[1] - e2[0] * dz) * inv;
    let v = (e1[0] * dz - dx * e1[1]) * inv;
    if u < -1e-9 || v < -1e-9 || u + v > 1.0 + 1e-9 {
        return None;
    }
    Some(p[0][1] + u * (p[1][1] - p[0][1]) + v * (p[2][1] - p[0][1]))
}

/// How far around a fill triangle its cells are taken [m]. A point the triangle is felt at
/// may lie outside it, by at most a few 1e-9 of its size (the 1e-9 tolerance on each of its
/// barycentric weights; 5e-9 of its longest plan edge allowed for): its cells are taken
/// twice that out, 1e-8 of the longest edge, and at least `KERB_MARK`.
fn fill_eps(p: &[[f64; 3]; 3]) -> f64 {
    let l = (0..3)
        .map(|k| {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            (b[0] - a[0]).hypot(b[2] - a[2])
        })
        .fold(0.0, f64::max);
    KERB_MARK.max(1e-8 * l)
}

/// Segment `i` of wall `w`'s earth `bf`: its strip's triangles (`Part::Fill`), then the
/// wall's top (`Part::WallTop`), those standing on edge in plan left out (`fill_inv`), in
/// the order the old index held them.
pub fn fill_tris<'a>(
    w: &'a Wall,
    bf: &'a Backfill,
    i: usize,
) -> impl Iterator<Item = ([[f64; 3]; 3], Part)> + 'a {
    bf.surface(i)
        .map(|p| (p, Part::Fill))
        .chain(
            bf.top(w, i)
                .into_iter()
                .flatten()
                .map(|p| (p, Part::WallTop)),
        )
        .filter(|(p, _)| fill_inv(p).is_some())
}

/// Per fill triangle of a chunk: its 2 m cells in the old grid (`FillGrid::cells` of its
/// `fill_box`), and its scene wall and segment (the picture's shade).
#[derive(Clone, Copy, Debug)]
struct FillMeta {
    cells: [u32; 4],
    wall: u32,
    seg: u32,
}

/// Whether the 2 m cells `cells` (columns i0..=i1, rows k0..=k1, `FillGrid::cells`) hold
/// cell `c`.
#[inline]
fn cells_hold(cells: [u32; 4], c: (u32, u32)) -> bool {
    c.0 >= cells[0] && c.0 <= cells[1] && c.1 >= cells[2] && c.1 <= cells[3]
}

impl FillMeta {
    #[inline]
    fn holds(&self, c: (u32, u32)) -> bool {
        cells_hold(self.cells, c)
    }
}

/// A chunk's ground triangles and their index.
pub struct GroundChunk {
    x0: f64,
    z0: f64,
    tris: Vec<GroundTri>,
    /// Per triangle: 1 / the determinant of its plan edges (barycentric weights).
    inv: Vec<f64>,
    /// Per 8 m block (row-major, z rows): its number among the occupied ones, `u32::MAX`
    /// if empty.
    block: Vec<u32>,
    /// Per 1 m cell of the occupied blocks (`SUB * SUB` each, row-major): the start of its
    /// run in `items`; one more at the end.
    start: Vec<u32>,
    items: Vec<u32>,
    /// The earth behind walls: the triangles from `fill0` on, one `FillMeta` each, and the
    /// old index's grid they are felt by (`FillGrid`).
    fill0: u32,
    fill: Vec<FillMeta>,
    grid: FillGrid,
    /// Per kerb segment among its sources, in order: its triangles (from, to) and its
    /// kerb (`GroundSets::kerbs`) and segment, for the picture's paving shade
    /// (`kerb_source`).
    kerb_runs: Vec<[u32; 4]>,
    /// Per source with triangles, in order: its first triangle and where it starts (the
    /// point that says which chunk draws it, `GroundTri::own`), for `anchor`.
    anchors: Vec<(u32, [f64; 2])>,
}

impl GroundChunk {
    /// The index of `tris` over the chunk with corner (x0, z0) (triangles reaching out of
    /// the chunk are kept whole and indexed where they lie in it).
    pub fn new(x0: f64, z0: f64, tris: Vec<GroundTri>) -> GroundChunk {
        GroundChunk::with_fill(x0, z0, tris, Vec::new(), FillGrid::NONE, Vec::new(), Vec::new())
    }

    /// `new`, the last `fill.len()` of `tris` the earth behind walls: each is indexed in
    /// the 1 m cells it meets grown by `fill_eps` (`tri_meets_cell`), the cells the coarse
    /// map marks for it, not by its plan box.
    fn with_fill(
        x0: f64,
        z0: f64,
        tris: Vec<GroundTri>,
        fill: Vec<FillMeta>,
        grid: FillGrid,
        kerb_runs: Vec<[u32; 4]>,
        anchors: Vec<(u32, [f64; 2])>,
    ) -> GroundChunk {
        let fill0 = tris.len() - fill.len();
        // (the earth's sources are a chunk's last, `Src::Fill`: its triangles are the last
        // `fill.len()`, and only they; once per chunk built, so in a release too)
        assert!(
            tris.iter()
                .enumerate()
                .all(|(j, t)| (j >= fill0) == matches!(t.part, Part::Fill | Part::WallTop)),
            "the earth's triangles not last in a chunk"
        );
        let n = NB * SUB;
        let inv: Vec<f64> = tris
            .iter()
            .map(|t| {
                let p = &t.p;
                let d = (p[1][0] - p[0][0]) * (p[2][2] - p[0][2])
                    - (p[2][0] - p[0][0]) * (p[1][2] - p[0][2]);
                if d.abs() < 1e-14 {
                    0.0
                } else {
                    1.0 / d
                }
            })
            .collect();
        // (the cells a triangle's plan box covers in the chunk, as (block, cell in it))
        let span = |t: &GroundTri, eps: f64| -> Option<[usize; 4]> {
            let xs = t.p.map(|q| q[0] - x0);
            let zs = t.p.map(|q| q[2] - z0);
            let (xl, xh) = (
                xs.iter().copied().fold(f64::INFINITY, f64::min),
                xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            );
            let (zl, zh) = (
                zs.iter().copied().fold(f64::INFINITY, f64::min),
                zs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            );
            if xh < -eps || zh < -eps || xl > CHUNK + eps || zl > CHUNK + eps {
                return None;
            }
            let c = |v: f64| ((v / CELL).floor().max(0.0) as usize).min(n - 1);
            Some([c(xl - eps), c(xh + eps), c(zl - eps), c(zh + eps)])
        };
        // (per triangle: its cells' span, and for the earth the grown distance it meets
        // them by)
        let spans: Vec<Option<([usize; 4], f64)>> = tris
            .iter()
            .zip(&inv)
            .enumerate()
            .map(|(j, (t, &v))| {
                let eps = if j >= fill0 { fill_eps(&t.p) } else { 0.0 };
                if v == 0.0 {
                    None
                } else {
                    span(t, eps).map(|s| (s, eps))
                }
            })
            .collect();
        let cells = |j: usize, s: [usize; 4], eps: f64| {
            let p = tris[j].p;
            (s[2]..=s[3])
                .flat_map(move |k| (s[0]..=s[1]).map(move |i| (i, k)))
                .filter(move |&(i, k)| {
                    j < fill0 || tri_meets_cell(&p, x0 + i as f64 * CELL, z0 + k as f64 * CELL, eps)
                })
                .map(|(i, k)| ((k / SUB) * NB + i / SUB, (k % SUB) * SUB + i % SUB))
        };
        let mut block = vec![u32::MAX; NB * NB];
        let mut nb = 0u32;
        for (j, s) in spans.iter().enumerate() {
            let Some((s, eps)) = *s else { continue };
            for (b, _) in cells(j, s, eps) {
                if block[b] == u32::MAX {
                    block[b] = nb;
                    nb += 1;
                }
            }
        }
        let m = nb as usize * SUB * SUB;
        let mut start = vec![0u32; m + 1];
        for (j, s) in spans.iter().enumerate() {
            let Some((s, eps)) = *s else { continue };
            for (b, k) in cells(j, s, eps) {
                start[block[b] as usize * SUB * SUB + k + 1] += 1;
            }
        }
        for k in 0..m {
            start[k + 1] += start[k];
        }
        let mut next = start.clone();
        let mut items = vec![0u32; start[m] as usize];
        for (j, s) in spans.iter().enumerate() {
            let Some((s, eps)) = *s else { continue };
            for (b, k) in cells(j, s, eps) {
                let c = block[b] as usize * SUB * SUB + k;
                items[next[c] as usize] = j as u32;
                next[c] += 1;
            }
        }
        GroundChunk {
            x0,
            z0,
            tris,
            inv,
            block,
            start,
            items,
            fill0: fill0 as u32,
            fill,
            grid,
            kerb_runs,
            anchors,
        }
    }

    /// Every triangle of the track segments that reach the chunk.
    pub fn tris(&self) -> &[GroundTri] {
        &self.tris
    }

    /// Highest ground at or under `ymax` at (x, z) (a point in the chunk), with its part.
    #[inline]
    pub fn top(&self, x: f64, z: f64, ymax: f64) -> Option<(f64, Part)> {
        let (a, e) = self.run(x, z)?;
        self.top_over(&self.items[a..e], x, z, ymax).0
    }

    /// The run of `items` listing the cell of (x, z), `None` where it lists nothing.
    #[inline]
    fn run(&self, x: f64, z: f64) -> Option<(usize, usize)> {
        let (i, k) = cell_of(self.x0, self.z0, x, z)?;
        let b = self.block[(k / SUB) * NB + i / SUB];
        if b == u32::MAX {
            return None;
        }
        let c = b as usize * SUB * SUB + (k % SUB) * SUB + i % SUB;
        Some((self.start[c] as usize, self.start[c + 1] as usize))
    }

    /// `top` over a cell's `items`, and how many of them came before the earth behind walls
    /// (a cell's items rise; that earth, last, is not this rule's).
    #[inline]
    fn top_over(&self, items: &[u32], x: f64, z: f64, ymax: f64) -> (Option<(f64, Part)>, usize) {
        let mut best: Option<(f64, Part)> = None;
        for (n, &j) in items.iter().enumerate() {
            if j >= self.fill0 {
                return (best, n);
            }
            let t = &self.tris[j as usize];
            let p = &t.p;
            let (dx, dz) = (x - p[0][0], z - p[0][2]);
            let (e1x, e1z, e2x, e2z) = (
                p[1][0] - p[0][0],
                p[1][2] - p[0][2],
                p[2][0] - p[0][0],
                p[2][2] - p[0][2],
            );
            let inv = self.inv[j as usize];
            let w1 = (dx * e2z - e2x * dz) * inv;
            let w2 = (e1x * dz - dx * e1z) * inv;
            const EPS: f64 = 1e-9;
            if w1 >= -EPS && w2 >= -EPS && w1 + w2 <= 1.0 + EPS {
                let y = p[0][1] + w1 * (p[1][1] - p[0][1]) + w2 * (p[2][1] - p[0][1]);
                if y <= ymax && best.is_none_or(|q| y > q.0) {
                    best = Some((y, t.part));
                }
            }
        }
        (best, items.len())
    }

    /// The highest earth behind walls at (x, z) (a point in the chunk), by the old index's
    /// rule (`FillGrid`), whatever its height.
    #[inline]
    pub fn fill_at(&self, x: f64, z: f64) -> Option<f64> {
        let (a, e) = self.run(x, z)?;
        let items = &self.items[a..e];
        let from = items.partition_point(|&j| j < self.fill0);
        if from == items.len() {
            return None;
        }
        self.fill_over(&items[from..], x, z)
    }

    /// The fill triangles `items` (from `fill0` on, rising) at (x, z): their highest, as
    /// the old index found it (in its order).
    #[inline]
    fn fill_over(&self, items: &[u32], x: f64, z: f64) -> Option<f64> {
        let cell = self.grid.cell(x, z)?;
        let mut best: Option<f64> = None;
        for &j in items {
            if !self.fill[(j - self.fill0) as usize].holds(cell) {
                continue;
            }
            if let Some(y) = fill_y(&self.tris[j as usize].p, self.inv[j as usize], x, z) {
                best = Some(best.map_or(y, |b: f64| b.max(y)));
            }
        }
        best
    }

    /// `top` and `fill_at` in one look at the cell.
    #[inline]
    pub fn tops(&self, x: f64, z: f64, ymax: f64) -> (Option<(f64, Part)>, Option<f64>) {
        let Some((a, e)) = self.run(x, z) else {
            return (None, None);
        };
        let items = &self.items[a..e];
        let (best, n) = self.top_over(items, x, z, ymax);
        if n == items.len() {
            return (best, None);
        }
        (best, self.fill_over(&items[n..], x, z))
    }

    /// Where the earth behind walls starts in `tris`: its triangles (`Part::Fill`,
    /// `Part::WallTop`) are those from here on, and only they.
    pub fn earth_start(&self) -> usize {
        self.fill0 as usize
    }

    /// The scene wall and segment fill triangle `j` (of `tris`) belongs to, `None` for a
    /// triangle of another part.
    pub fn fill_source(&self, j: usize) -> Option<(usize, usize)> {
        let m = self.fill.get(j.checked_sub(self.fill0 as usize)?)?;
        Some((m.wall as usize, m.seg as usize))
    }

    /// The kerb (`GroundSets::kerbs`) and segment kerb triangle `j` (of `tris`) belongs
    /// to, `None` for a triangle of another part.
    pub fn kerb_source(&self, j: usize) -> Option<(usize, usize)> {
        let j = j as u32;
        let r = self.kerb_runs[..self.kerb_runs.partition_point(|r| r[0] <= j)].last()?;
        (j < r[1]).then_some((r[2] as usize, r[3] as usize))
    }

    /// Where the source of triangle `j` (of `tris`) starts (a wall's, kerb's or track's
    /// segment, a platform, a deck): inside this chunk for a triangle it draws (`own`), and
    /// the same whichever cut of the scene holds the source. `None` for a chunk made from
    /// bare triangles (`new`).
    pub fn anchor(&self, j: usize) -> Option<[f64; 2]> {
        let n = self.anchors.partition_point(|a| a.0 as usize <= j);
        Some(self.anchors[n.checked_sub(1)?].1)
    }

    /// Bytes it takes (triangles and index).
    pub fn bytes(&self) -> usize {
        self.tris.capacity() * std::mem::size_of::<GroundTri>()
            + 8 * self.inv.capacity()
            + 4 * (self.block.capacity() + self.start.capacity() + self.items.capacity())
            + self.fill.capacity() * std::mem::size_of::<FillMeta>()
            + 16 * self.kerb_runs.capacity()
            + self.anchors.capacity() * std::mem::size_of::<(u32, [f64; 2])>()
    }
}

/// One railway line as the set reads it: its points, the distance along it at each, and
/// the offset vectors (`miters`).
struct LineRt {
    pts: Vec<[f64; 3]>,
    s: Vec<f64>,
    m: Vec<[f64; 2]>,
}

/// The ground sets of a scene's chunks, built on first use: a flat grid of slots over the
/// chunks the set's sources reach (empty ones filled from the start).
pub struct GroundSets {
    lines: Vec<LineRt>,
    /// The scene's kerbed pavements (`wall::KERB`, two points or more), in its order.
    kerbs: Vec<Wall>,
    /// The scene's station platforms (`platforms`).
    platforms: Vec<Platform>,
    /// The railway's bridge decks' records (`deck_records`), and their plans (`rail_decks`).
    deck_records: Vec<Scenery>,
    decks: Vec<(Vec<[f64; 2]>, f64)>,
    /// The level platforms' tops in parts of one chunk each (`Deck::parts`), with their height and
    /// whether they are asphalt.
    levels: Vec<(Vec<[f64; 2]>, f64, bool)>,
    /// The walls that hold ground with their earth (`backfill`), in the scene's order, made
    /// once with the set; per scene wall its number among them (`u32::MAX`: none); the old
    /// index's grid the earth is felt by (`FillGrid`); the walls' segments whose earth can
    /// lie at a level crossing (`fill_direct`).
    fills: Vec<(Wall, Backfill)>,
    fill_wi: Vec<u32>,
    fill_of: Vec<u32>,
    fill_grid: FillGrid,
    xing_fill: Vec<(u32, u32, [u32; 4])>,
    k0: Key,
    nx: usize,
    nz: usize,
    slots: Vec<OnceLock<Option<Box<GroundChunk>>>>,
    /// Per slot: the sources whose triangles reach it, kind by kind (`Src`).
    segs: Vec<Vec<Src>>,
    /// The coarse map, made from the segments alone (before any chunk is built): one bit
    /// per 8 m block over the slots' grid (row-major, z rows of `nx * NB` blocks), set
    /// where a 1 m cell of it is marked; per set bit, in order, the block's 64 cells as a
    /// mask (`cells`), the count of set bits before each word of `occ` (`rank`). A cell is
    /// marked where a segment's bed may lie in it: its centre within `REACH` of the
    /// segment plus half its diagonal (and 5 cm). Every point of a triangle lies within
    /// `REACH` of its segment (test `every_segment_in_every_chunk_it_reaches`). A kerb's
    /// triangles, made from its record alone, mark the cells they overlap (each cell grown
    /// by 1 um: `KERB_MARK`), not a reach around their line, so that the carriageway
    /// beside a kerb stays unmarked but for the cells its edge runs through. The earth
    /// behind walls marks the cells each of its triangles meets grown by `fill_eps`. So
    /// `top` and `fill_at` answer a point in an unmarked cell at once, without the chunk.
    occ: Vec<u64>,
    rank: Vec<u32>,
    cells: Vec<u64>,
    /// The grid's corner [m] and its size in cells (0 with no set): `marked`'s bounds.
    g0: [f64; 2],
    gsize: [u64; 2],
}

/// The (cell column, cell row) of (x, z) in the chunk with corner (x0, z0), as
/// `GroundChunk::top` takes it (`None` outside the chunk).
#[inline]
fn cell_of(x0: f64, z0: f64, x: f64, z: f64) -> Option<(usize, usize)> {
    let n = NB * SUB;
    let (fx, fz) = ((x - x0) / CELL, (z - z0) / CELL);
    if !(fx >= 0.0 && fz >= 0.0 && fx < n as f64 + 1e-9 && fz < n as f64 + 1e-9) {
        return None;
    }
    Some(((fx as usize).min(n - 1), (fz as usize).min(n - 1)))
}

/// Marks on the coarse map's `mask` (blocks of `row` per z row of blocks, over the grid
/// with corner `g0` and size `gs` in cells) every cell triangle `p` meets grown by `eps`.
fn mark_tri(mask: &mut [u64], p: &[[f64; 3]; 3], eps: f64, g0: [f64; 2], gs: [i64; 2], row: usize) {
    let c = |v: f64, o: f64| ((v - o) / CELL).floor() as i64;
    let (xl, xh, zl, zh) = (
        p.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min),
        p.iter().map(|q| q[0]).fold(f64::NEG_INFINITY, f64::max),
        p.iter().map(|q| q[2]).fold(f64::INFINITY, f64::min),
        p.iter().map(|q| q[2]).fold(f64::NEG_INFINITY, f64::max),
    );
    for cz in c(zl - eps, g0[1]).max(0)..=c(zh + eps, g0[1]).min(gs[1] - 1) {
        for cx in c(xl - eps, g0[0]).max(0)..=c(xh + eps, g0[0]).min(gs[0] - 1) {
            let (x0, z0) = (g0[0] + cx as f64 * CELL, g0[1] + cz as f64 * CELL);
            if tri_meets_cell(p, x0, z0, eps) {
                let (cx, cz) = (cx as usize, cz as usize);
                mask[(cz / SUB) * row + cx / SUB] |= 1 << ((cz % SUB) * SUB + cx % SUB);
            }
        }
    }
}

/// The coarse map from its blocks' cell masks: `occ`, `rank` and `cells` (`GroundSets`).
fn compress(mask: &[u64]) -> (Vec<u64>, Vec<u32>, Vec<u64>) {
    let mut occ = vec![0u64; mask.len().div_ceil(64)];
    let mut rank = vec![0u32; occ.len()];
    let mut cells = Vec::new();
    for (q, &m) in mask.iter().enumerate() {
        if q % 64 == 0 {
            rank[q / 64] = cells.len() as u32;
        }
        if m != 0 {
            occ[q / 64] |= 1 << (q % 64);
            cells.push(m);
        }
    }
    (occ, rank, cells)
}

/// A slot per chunk, an empty one filled from the start.
fn slots_for(segs: &[Vec<Src>]) -> Vec<OnceLock<Option<Box<GroundChunk>>>> {
    segs.iter()
        .map(|v| {
            if v.is_empty() {
                OnceLock::from(None)
            } else {
                OnceLock::new()
            }
        })
        .collect()
}

/// The earth behind each of `walls` ([`crate::backfill::backfill`]), in their order. Each wall's is its
/// own, so they are shared out over the threads there are.
fn earth(t: &SceneTerrain, walls: &[Wall], pav: &crate::backfill::Paving) -> Vec<Option<Backfill>> {
    let one = |w: &Wall| crate::backfill::backfill(t, w, pav, crate::backfill::ROUGHNESS);
    #[cfg(not(target_arch = "wasm32"))]
    {
        /// Walls taken at a time: a brick has thousands, most of them quick.
        const TAKEN: usize = 16;
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(walls.len() / TAKEN);
        if threads > 1 {
            let next = std::sync::atomic::AtomicUsize::new(0);
            let work = || {
                let mut done = Vec::new();
                loop {
                    let from = TAKEN * next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if from >= walls.len() {
                        return done;
                    }
                    let to = (from + TAKEN).min(walls.len());
                    done.push((from, walls[from..to].iter().map(one).collect::<Vec<_>>()));
                }
            };
            let mut parts: Vec<_> = std::thread::scope(|sc| {
                let all: Vec<_> = (0..threads).map(|_| sc.spawn(work)).collect();
                all.into_iter().flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
            });
            parts.sort_by_key(|p| p.0);
            return parts.into_iter().flat_map(|p| p.1).collect();
        }
    }
    walls.iter().map(one).collect()
}

impl GroundSets {
    /// No ground set: a scene with no railway line, no kerbed pavement and no wall holding
    /// ground, or a terrain built without the set.
    pub fn empty() -> GroundSets {
        GroundSets {
            lines: Vec::new(),
            kerbs: Vec::new(),
            platforms: Vec::new(),
            deck_records: Vec::new(),
            decks: Vec::new(),
            levels: Vec::new(),
            fills: Vec::new(),
            fill_wi: Vec::new(),
            fill_of: Vec::new(),
            fill_grid: FillGrid::NONE,
            xing_fill: Vec::new(),
            k0: (0, 0),
            nx: 0,
            nz: 0,
            slots: Vec::new(),
            segs: Vec::new(),
            occ: Vec::new(),
            rank: Vec::new(),
            cells: Vec::new(),
            g0: [0.0; 2],
            gsize: [0; 2],
        }
    }

    /// The sets of `scene`'s chunks over terrain `t` (whose own set is still empty); cheap
    /// but for the earth behind walls, made here once per wall (`backfill`, against the
    /// ground without the set, with the road roughness at `backfill::ROUGHNESS`): it notes
    /// which chunks each source reaches and marks the coarse map.
    pub fn new(t: &SceneTerrain, scene: &Scene) -> GroundSets {
        let lines: Vec<LineRt> = scene
            .railway
            .iter()
            .filter(|l| l.pts.len() >= 2)
            .map(|l| {
                let mut s = Vec::with_capacity(l.pts.len());
                let mut acc = 0.0;
                for (i, p) in l.pts.iter().enumerate() {
                    if i > 0 {
                        let q = l.pts[i - 1];
                        acc += (p[0] - q[0]).hypot(p[2] - q[2]);
                    }
                    s.push(acc);
                }
                LineRt {
                    pts: l.pts.clone(),
                    s,
                    m: miters(&l.pts),
                }
            })
            .collect();
        let kerbs: Vec<Wall> = scene
            .walls
            .iter()
            .filter(|w| w.kind == wall::KERB && w.pts.len() >= 2)
            .cloned()
            .collect();
        let platforms = platforms(scene);
        let deck_records = deck_records(scene);
        let pav = crate::backfill::Paving::new(scene, &|_| true);
        let mut fill_of = vec![u32::MAX; scene.walls.len()];
        let mut fills: Vec<(Wall, Backfill)> = Vec::new();
        let mut fill_wi = Vec::new();
        for (wi, bf) in earth(t, &scene.walls, &pav).into_iter().enumerate() {
            if let Some(bf) = bf {
                let w = &scene.walls[wi];
                fill_of[wi] = fills.len() as u32;
                fill_wi.push(wi as u32);
                fills.push((w.clone(), bf));
            }
        }
        // (no line, no kerb, no level platform and no earth: no set. A platform needs a railway line, and the
        // baker lays a rail deck along a line's own points: none is dropped)
        let levels: Vec<(Vec<[f64; 2]>, f64, bool)> = scene
            .world
            .decks
            .iter()
            .flat_map(|d| d.parts().into_iter().map(|p| (p, d.top, d.asphalt)))
            .collect();
        if lines.is_empty() && kerbs.is_empty() && fills.is_empty() && levels.is_empty() {
            return GroundSets::empty();
        }
        let fill_grid = FillGrid::over(fills.iter().flat_map(|(w, bf)| {
            (0..w.pts.len() - 1).flat_map(move |i| fill_tris(w, bf, i).map(|(p, _)| fill_box(&p)))
        }));
        // (each wall segment's earth: its triangles, the distance they mark cells by and
        // their plan box grown by it)
        let mut fill_srcs: Vec<(Src, Vec<([[f64; 3]; 3], f64)>, [f64; 4])> = Vec::new();
        for (fi, (w, bf)) in fills.iter().enumerate() {
            for si in 0..w.pts.len() - 1 {
                let v: Vec<([[f64; 3]; 3], f64)> = fill_tris(w, bf, si)
                    .map(|(p, _)| (p, fill_eps(&p)))
                    .collect();
                if v.is_empty() {
                    continue;
                }
                let mut b = [
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                ];
                for (p, e) in &v {
                    for q in p {
                        b = [
                            b[0].min(q[0] - e),
                            b[1].max(q[0] + e),
                            b[2].min(q[2] - e),
                            b[3].max(q[2] + e),
                        ];
                    }
                }
                let src = Src::Fill {
                    wall: fi as u32,
                    seg: si as u32,
                };
                fill_srcs.push((src, v, b));
            }
        }
        // (the segments whose earth reaches a level crossing's box, in the old grid's
        // cells: the only earth `crossing_road_with` can ask for)
        let xing_cells: Vec<[i64; 4]> = t
            .crossings()
            .iter()
            .map(|c| {
                let g = &fill_grid;
                let f = |v: f64, o: f64| ((v - o) / FILL_BLOCK * FILL_SUB as f64).floor() as i64;
                [
                    f(c.bb[0], g.x0),
                    f(c.bb[1], g.x0),
                    f(c.bb[2], g.z0),
                    f(c.bb[3], g.z0),
                ]
            })
            .collect();
        // (with the 2 m cells all its triangles' lie in, for a quick look first)
        let xing_fill: Vec<(u32, u32, [u32; 4])> = fill_srcs
            .iter()
            .filter_map(|(src, v, _)| {
                let Src::Fill { wall, seg } = *src else {
                    return None;
                };
                let rs: Vec<[u32; 4]> = v
                    .iter()
                    .map(|(p, _)| fill_grid.cells(fill_box(p)))
                    .collect();
                let near = rs.iter().any(|r| {
                    let r = r.map(|c| c as i64);
                    xing_cells
                        .iter()
                        .any(|x| r[0] <= x[1] && r[1] >= x[0] && r[2] <= x[3] && r[3] >= x[2])
                });
                let all = rs.iter().fold([u32::MAX, 0, u32::MAX, 0], |a, r| {
                    [
                        a[0].min(r[0]),
                        a[1].max(r[1]),
                        a[2].min(r[2]),
                        a[3].max(r[3]),
                    ]
                });
                near.then_some((wall, seg, all))
            })
            .collect();
        // (every kerb's and platform's segment's plan outline, as the triangles of its convex
        // hull, and their plan box: the cells and chunks its slab can reach, whatever the
        // cut leaves)
        let mut outlines: Vec<(Src, Vec<[[f64; 3]; 3]>, [f64; 4])> = Vec::new();
        let mut hulls: Vec<(Src, Vec<[f64; 2]>)> = Vec::new();
        for (wi, w) in kerbs.iter().enumerate() {
            for si in 0..w.pts.len() - 1 {
                let src = Src::Kerb {
                    wall: wi as u32,
                    seg: si as u32,
                };
                hulls.push((src, kerb_hull(w, si)));
            }
        }
        for (pi, p) in platforms.iter().enumerate() {
            let nrm = |k: usize| p.nrm[k];
            for si in 0..p.pts.len() - 1 {
                let src = Src::Platform {
                    plat: pi as u32,
                    seg: si as u32,
                };
                hulls.push((src, slab_hull(&p.slab(&nrm), si)));
            }
        }
        for (di, sc) in deck_records.iter().enumerate() {
            for si in 0..sc.pts.len() - 1 {
                if let Some(q) = deck_quad(sc, si) {
                    let src = Src::Deck {
                        deck: di as u32,
                        seg: si as u32,
                    };
                    hulls.push((src, convex_hull(q.iter().map(|v| [v[0], v[2]]).collect())));
                }
            }
        }
        // (the fills behind the decks' ends after every deck segment, so that every other
        // triangle keeps its place in its chunk; the earth behind walls stays last)
        for (di, sc) in deck_records.iter().enumerate() {
            for end in 0..2 {
                if let Some(h) = deck_end_hull(sc, end) {
                    let src = Src::DeckEnd {
                        deck: di as u32,
                        end: end as u32,
                    };
                    hulls.push((src, h));
                }
            }
        }
        for (n, l) in levels.iter().enumerate() {
            hulls.push((Src::Level { part: n as u32 }, l.0.clone()));
        }
        for (src, hull) in hulls {
            let v: Vec<[[f64; 3]; 3]> = (1..hull.len().saturating_sub(1))
                .map(|k| [hull[0], hull[k], hull[k + 1]].map(|q| [q[0], 0.0, q[1]]))
                .collect();
            let mut b = [
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ];
            for q in &hull {
                b = [
                    b[0].min(q[0]),
                    b[1].max(q[0]),
                    b[2].min(q[1]),
                    b[3].max(q[1]),
                ];
            }
            outlines.push((src, v, b));
        }
        let bb = |a: [f64; 3], b: [f64; 3]| {
            [
                a[0].min(b[0]) - REACH,
                a[0].max(b[0]) + REACH,
                a[2].min(b[2]) - REACH,
                a[2].max(b[2]) + REACH,
            ]
        };
        let mut ext = [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ];
        for l in &lines {
            for w in l.pts.windows(2) {
                let b = bb(w[0], w[1]);
                ext = [
                    ext[0].min(b[0]),
                    ext[1].max(b[1]),
                    ext[2].min(b[2]),
                    ext[3].max(b[3]),
                ];
            }
        }
        for b in outlines
            .iter()
            .map(|o| &o.2)
            .chain(fill_srcs.iter().map(|f| &f.2))
        {
            ext = [
                ext[0].min(b[0]),
                ext[1].max(b[1]),
                ext[2].min(b[2]),
                ext[3].max(b[3]),
            ];
        }
        let (k0, k1) = (key_of(ext[0], ext[2]), key_of(ext[1], ext[3]));
        let (nx, nz) = ((k1.0 - k0.0 + 1) as usize, (k1.1 - k0.1 + 1) as usize);
        let mut segs: Vec<Vec<Src>> = vec![Vec::new(); nx * nz];
        // (per block of the grid, its cells' mask, while it is made)
        let row = nx * NB;
        let mut mask = vec![0u64; row * nz * NB];
        let (gx0, gz0) = (k0.0 as f64 * CHUNK, k0.1 as f64 * CHUNK);
        let (gw, gh) = ((row * SUB) as i64, (nz * NB * SUB) as i64);
        for (li, l) in lines.iter().enumerate() {
            for (si, w) in l.pts.windows(2).enumerate() {
                let b = bb(w[0], w[1]);
                let (lo, hi) = (key_of(b[0], b[2]), key_of(b[1], b[3]));
                for kz in lo.1..=hi.1 {
                    for kx in lo.0..=hi.0 {
                        let c = (kz - k0.1) as usize * nx + (kx - k0.0) as usize;
                        segs[c].push(Src::Bed {
                            line: li as u32,
                            seg: si as u32,
                        });
                    }
                }
                // (its cells: centre within REACH of the segment, plus half a cell's
                // diagonal and 5 cm)
                let lim = REACH + 0.5 * std::f64::consts::SQRT_2 * CELL + 0.05;
                let (p, q) = ([w[0][0], w[0][2]], [w[1][0], w[1][2]]);
                let d = [q[0] - p[0], q[1] - p[1]];
                let dd = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
                let c = |v: f64, o: f64| ((v - o) / CELL).floor() as i64;
                for cz in c(b[2], gz0).max(0)..=c(b[3], gz0).min(gh - 1) {
                    for cx in c(b[0], gx0).max(0)..=c(b[1], gx0).min(gw - 1) {
                        let m = [
                            gx0 + (cx as f64 + 0.5) * CELL,
                            gz0 + (cz as f64 + 0.5) * CELL,
                        ];
                        let u =
                            (((m[0] - p[0]) * d[0] + (m[1] - p[1]) * d[1]) / dd).clamp(0.0, 1.0);
                        let e = (m[0] - p[0] - u * d[0]).hypot(m[1] - p[1] - u * d[1]);
                        if e <= lim {
                            let (cx, cz) = (cx as usize, cz as usize);
                            mask[(cz / SUB) * row + cx / SUB] |= 1 << ((cz % SUB) * SUB + cx % SUB);
                        }
                    }
                }
            }
        }
        for (src, v, b) in &outlines {
            let (lo, hi) = (key_of(b[0], b[2]), key_of(b[1], b[3]));
            for kz in lo.1..=hi.1 {
                for kx in lo.0..=hi.0 {
                    let c = (kz - k0.1) as usize * nx + (kx - k0.0) as usize;
                    segs[c].push(*src);
                }
            }
            for p in v {
                mark_tri(&mut mask, p, KERB_MARK, [gx0, gz0], [gw, gh], row);
            }
        }
        // (the earth behind walls, last in every slot: each triangle marks the cells it
        // meets grown by `fill_eps`, as its chunk indexes it)
        for (src, v, b) in &fill_srcs {
            let (lo, hi) = (key_of(b[0], b[2]), key_of(b[1], b[3]));
            for kz in lo.1..=hi.1 {
                for kx in lo.0..=hi.0 {
                    let c = (kz - k0.1) as usize * nx + (kx - k0.0) as usize;
                    segs[c].push(*src);
                }
            }
            for (p, e) in v {
                mark_tri(&mut mask, p, *e, [gx0, gz0], [gw, gh], row);
            }
        }
        let (occ, rank, cells) = compress(&mask);
        let decks = decks_of(&deck_records);
        GroundSets {
            lines,
            kerbs,
            platforms,
            deck_records,
            decks,
            levels,
            fills,
            fill_wi,
            fill_of,
            fill_grid,
            xing_fill,
            k0,
            nx,
            nz,
            slots: slots_for(&segs),
            segs,
            occ,
            rank,
            cells,
            g0: [gx0, gz0],
            gsize: [gw as u64, gh as u64],
        }
    }

    /// The same set holding the earth behind walls alone (`SceneTerrain::without_ground_set`):
    /// its sources and its marks on the coarse map, its chunks built anew on first use. The
    /// other parts' sources go with their triangles: `kerbs`, `platforms`, `deck_records` and
    /// `decks` are empty here, and the railway's lines dropped (the baker, which samples this
    /// set, asks for none of them; only a chunk's build of those parts reads them).
    pub fn fill_only(mut self) -> GroundSets {
        self.lines = Vec::new();
        self.kerbs = Vec::new();
        self.platforms = Vec::new();
        self.deck_records = Vec::new();
        self.decks = Vec::new();
        self.levels = Vec::new();
        if self.slots.is_empty() {
            return self;
        }
        for v in self.segs.iter_mut() {
            v.retain(|s| matches!(s, Src::Fill { .. }));
        }
        let row = self.nx * NB;
        let mut mask = vec![0u64; row * self.nz * NB];
        let gs = [self.gsize[0] as i64, self.gsize[1] as i64];
        for (w, bf) in &self.fills {
            for si in 0..w.pts.len() - 1 {
                for (p, _) in fill_tris(w, bf, si) {
                    mark_tri(&mut mask, &p, fill_eps(&p), self.g0, gs, row);
                }
            }
        }
        (self.occ, self.rank, self.cells) = compress(&mask);
        self.slots = slots_for(&self.segs);
        self
    }

    /// The earth behind scene wall `wi` (`backfill`), if it holds ground.
    pub fn backfill(&self, wi: usize) -> Option<&Backfill> {
        let k = *self.fill_of.get(wi)?;
        self.fills.get(k as usize).map(|f| &f.1)
    }

    /// Scene wall `wi` if it holds ground (`backfill`).
    pub fn fill_wall(&self, wi: usize) -> Option<&Wall> {
        let k = *self.fill_of.get(wi)?;
        self.fills.get(k as usize).map(|f| &f.0)
    }

    /// The walls that hold ground and their earth, in the scene's order (`Src::Fill`'s
    /// numbers).
    pub fn fills(&self) -> &[(Wall, Backfill)] {
        &self.fills
    }

    /// The highest earth behind walls at (x, z) (`GroundChunk::fill_at`), whatever its
    /// height; the coarse map first.
    #[inline]
    pub fn fill_at(&self, t: &SceneTerrain, x: f64, z: f64) -> Option<f64> {
        self.chunk_at(t, x, z)?.fill_at(x, z)
    }

    /// `top` and `fill_at` in one look (`GroundChunk::tops`).
    #[inline]
    pub fn tops(
        &self,
        t: &SceneTerrain,
        x: f64,
        z: f64,
        ymax: f64,
    ) -> (Option<(f64, Part)>, Option<f64>) {
        match self.chunk_at(t, x, z) {
            Some(c) => c.tops(x, z, ymax),
            None => (None, None),
        }
    }

    /// The chunk of (x, z) where the coarse map marks its cell (built now if it was not).
    #[inline]
    fn chunk_at(&self, t: &SceneTerrain, x: f64, z: f64) -> Option<&GroundChunk> {
        if !self.marked(x, z) {
            return None;
        }
        let (fx, fz) = ((x * (1.0 / CHUNK)).floor(), (z * (1.0 / CHUNK)).floor());
        if !(fx >= self.k0.0 as f64 && fz >= self.k0.1 as f64) {
            return None;
        }
        let c = self.slot(fx as i64, fz as i64)?;
        self.slots[c]
            .get_or_init(|| self.build(t, (fx as i32, fz as i32), c))
            .as_deref()
    }

    /// `fill_at` read from the walls, not from the chunks, for a point within a level
    /// crossing's box (`SceneTerrain::crossing_road_with`, which the bed asks while its
    /// chunk is being built): the earth of the segments that reach such a box
    /// (`xing_fill`), by the same rule and in the same order, so the same bits. A leftover
    /// of the old index, kept only to reproduce main's bits at a crossing (`FillGrid`'s
    /// note); it goes with the old grid's cell test at stage 6.
    pub fn fill_direct(&self, x: f64, z: f64) -> Option<f64> {
        if self.xing_fill.is_empty() {
            return None;
        }
        let cell = self.fill_grid.cell(x, z)?;
        let mut best: Option<f64> = None;
        for &(fi, si, all) in &self.xing_fill {
            if !cells_hold(all, cell) {
                continue;
            }
            let (w, bf) = &self.fills[fi as usize];
            for (p, _) in fill_tris(w, bf, si as usize) {
                if !cells_hold(self.fill_grid.cells(fill_box(&p)), cell) {
                    continue;
                }
                let inv = fill_inv(&p).expect("fill_tris keeps these");
                if let Some(y) = fill_y(&p, inv, x, z) {
                    best = Some(best.map_or(y, |b: f64| b.max(y)));
                }
            }
        }
        best
    }

    /// The segments of walls whose earth can lie at a level crossing (`fill_direct`).
    pub fn xing_fill_count(&self) -> usize {
        self.xing_fill.len()
    }

    /// The scene's kerbed pavements the set holds (`wall::KERB`, in the scene's order).
    pub fn kerbs(&self) -> &[Wall] {
        &self.kerbs
    }

    /// The scene's station platforms (`platforms`).
    pub fn platforms(&self) -> &[Platform] {
        &self.platforms
    }

    /// The railway's bridge decks' records whose tops are in the set (`deck_records`).
    pub fn deck_records(&self) -> &[Scenery] {
        &self.deck_records
    }

    /// The railway's bridge decks (`rail_decks`).
    pub fn decks(&self) -> &[(Vec<[f64; 2]>, f64)] {
        &self.decks
    }

    #[inline]
    fn slot(&self, kx: i64, kz: i64) -> Option<usize> {
        let (i, k) = (kx - self.k0.0 as i64, kz - self.k0.1 as i64);
        (i >= 0 && k >= 0 && (i as usize) < self.nx && (k as usize) < self.nz)
            .then(|| k as usize * self.nx + i as usize)
    }

    /// Chunk `key`'s set (built now if it was not yet), `None` where the track does not
    /// reach. `t` is the terrain the set belongs to (the bank's sides reach under its
    /// ground, `SceneTerrain::ground_at`).
    pub fn chunk(&self, t: &SceneTerrain, key: Key) -> Option<&GroundChunk> {
        let c = self.slot(key.0 as i64, key.1 as i64)?;
        self.slots[c]
            .get_or_init(|| self.build(t, key, c))
            .as_deref()
    }

    /// Highest ground of the set at or under `ymax` at (x, z), with its part (never the
    /// earth behind walls: `fill_at`).
    ///
    /// Away from the bed it reads the coarse map only (`marked`): a chunk is looked at, and
    /// built, only for a point in a cell the bed may lie in.
    #[inline]
    pub fn top(&self, t: &SceneTerrain, x: f64, z: f64, ymax: f64) -> Option<(f64, Part)> {
        self.top_with(t, x, z, ymax, true)
    }

    /// `top`, with the coarse map's check (`coarse`) or without it (the chunk's own index
    /// only; for the test that the two agree).
    #[inline]
    pub fn top_with(
        &self,
        t: &SceneTerrain,
        x: f64,
        z: f64,
        ymax: f64,
        coarse: bool,
    ) -> Option<(f64, Part)> {
        if coarse {
            return self.chunk_at(t, x, z)?.top(x, z, ymax);
        }
        if self.slots.is_empty() {
            return None;
        }
        let (fx, fz) = ((x * (1.0 / CHUNK)).floor(), (z * (1.0 / CHUNK)).floor());
        if !(fx >= self.k0.0 as f64 && fz >= self.k0.1 as f64) {
            return None;
        }
        let c = self.slot(fx as i64, fz as i64)?;
        let ch = self.slots[c]
            .get_or_init(|| self.build(t, (fx as i32, fz as i32), c))
            .as_deref()?;
        ch.top(x, z, ymax)
    }

    /// Chunks built so far and the bytes they take.
    pub fn built(&self) -> (usize, usize) {
        let v: Vec<&GroundChunk> = self
            .slots
            .iter()
            .filter_map(|s| s.get().and_then(|c| c.as_deref()))
            .collect();
        (v.len(), v.iter().map(|c| c.bytes()).sum())
    }

    /// Whether the coarse map marks the 1 m cell of (x, z) as one the bed may lie in
    /// (`occ`; a point outside the slots' grid, or NaN, is not).
    #[inline]
    pub fn marked(&self, x: f64, z: f64) -> bool {
        // (CELL is 1 m: the offset from the grid's corner, truncated, is the cell. A
        // point under 1 m short of the corner, or NaN, is taken to cell 0 and a point
        // further short to a huge index, out of the grid: the first is only a marked
        // cell's check more, which `top` then answers from the chunk as before.)
        let cx = (x - self.g0[0]) as i64 as u64;
        let cz = (z - self.g0[1]) as i64 as u64;
        if cx >= self.gsize[0] || cz >= self.gsize[1] {
            return false;
        }
        let (cx, cz) = (cx as usize, cz as usize);
        let q = (cz / SUB) * (self.nx * NB) + cx / SUB;
        let w = self.occ[q / 64];
        let bit = 1u64 << (q % 64);
        if w & bit == 0 {
            return false;
        }
        let r = self.rank[q / 64] as usize + (w & (bit - 1)).count_ones() as usize;
        self.cells[r] & (1 << ((cz % SUB) * SUB + cx % SUB)) != 0
    }

    /// Cells the coarse map marks and blocks it marks (`marked`).
    pub fn marked_counts(&self) -> (usize, usize) {
        (
            self.cells.iter().map(|m| m.count_ones() as usize).sum(),
            self.cells.len(),
        )
    }

    /// The keys of the chunks the set's sources reach (the track's bed, kerbs, platforms,
    /// decks, the earth behind walls).
    pub fn keys(&self) -> Vec<Key> {
        (0..self.slots.len())
            .filter(|&c| !self.segs[c].is_empty())
            .map(|c| {
                (
                    self.k0.0 + (c % self.nx) as i32,
                    self.k0.1 + (c / self.nx) as i32,
                )
            })
            .collect()
    }

    /// Every triangle of segment `si` of line `li` (its bed, its line's end ramps if it is
    /// a first or last segment, and its banks). At a level crossing, every corner of them
    /// on the road's asphalt or within `XING_HOLD` of its edge is held at or under the
    /// road there, and those then wholly at or under it are left out.
    ///
    /// Made from the model without the road roughness (its heights asked with the
    /// roughness at 0: `ground_at_with`, `crossing_road_with`): the same bits whatever the
    /// roughness setting.
    pub fn segment_tris(
        &self,
        t: &SceneTerrain,
        li: usize,
        si: usize,
        out: &mut Vec<([[f64; 3]; 3], Part)>,
    ) {
        let from = out.len();
        let l = &self.lines[li];
        let (a, b) = (l.pts[si], l.pts[si + 1]);
        let (ma, mb) = (l.m[si], l.m[si + 1]);
        let total = *l.s.last().unwrap();
        // Near a level crossing, in pieces of `XING_PIECE` along, and cut across every
        // `XING_PIECE` where they lie on the crossing road's asphalt (within `XING_HOLD`
        // of it; sampled every `XING_PIECE` across, at both ends), so that the bed held to
        // the road follows the asphalt's edge and its crown; runs of pieces wholly on the
        // asphalt joined up to 1 m, runs wholly off it joined whole.
        let near_xing = t.crossings().iter().any(|c| {
            [a, b]
                .iter()
                .any(|p| p[0] >= c.bb[0] && p[0] <= c.bb[1] && p[2] >= c.bb[2] && p[2] <= c.bb[3])
        });
        let (s0, s1) = (l.s[si], l.s[si + 1]);
        // (pieces: from, to (fractions of the segment), the ranges cut across)
        let mut pieces: Vec<(f64, f64, Vec<(f64, f64)>)> = Vec::new();
        if near_xing {
            let k = ((s1 - s0) / XING_PIECE).ceil().max(1.0) as usize;
            let on = |f: f64, d: f64| {
                let (p, m) = (lerp3(a, b, f), lerp2(ma, mb, f));
                let (x, z) = (p[0] + m[0] * d, p[2] + m[1] * d);
                t.crossing_road_with(x, z, p[1], XING_HOLD, 0.0).is_some()
            };
            // (0: wholly off, 1: wholly on, 2: partly)
            let mut prev: Option<(u8, f64)> = None;
            for j in 0..k {
                let (fa, fb) = (j as f64 / k as f64, (j + 1) as f64 / k as f64);
                let n = [(fa, -1.0), (fa, 1.0), (fb, -1.0), (fb, 1.0)]
                    .iter()
                    .filter(|&&(f, sd)| on(f, sd * SHOULDER_HALF))
                    .count();
                let kind = match n {
                    0 => 0u8,
                    4 => 1,
                    _ => 2,
                };
                match (prev, pieces.last_mut()) {
                    (Some((pk, from)), Some(last))
                        if pk == kind
                            && kind != 2
                            && (kind == 0 || (fb - from) * (s1 - s0) <= 1.0 + 1e-9) =>
                    {
                        last.1 = fb;
                    }
                    _ => {
                        let mut fine = Vec::new();
                        if kind == 1 {
                            fine.push((-SHOULDER_HALF - 1e-6, SHOULDER_HALF + 1e-6));
                        }
                        if kind == 2 {
                            let n = (2.0 * SHOULDER_HALF / XING_PIECE).round() as i64;
                            let d = |i: i64| -SHOULDER_HALF + i as f64 * XING_PIECE;
                            for f in [fa, fb] {
                                let st: Vec<bool> = (0..=n).map(|i| on(f, d(i))).collect();
                                for i in 0..n as usize {
                                    if st[i] || st[i + 1] {
                                        let (lo, hi) = (
                                            d(i as i64) - XING_PIECE,
                                            d(i as i64 + 1) + XING_PIECE,
                                        );
                                        fine.push((lo - 1e-6, hi + 1e-6));
                                    }
                                }
                            }
                        }
                        pieces.push((fa, fb, fine));
                        prev = Some((kind, fa));
                    }
                }
            }
        } else {
            pieces.push((0.0, 1.0, Vec::new()));
        }
        for (fa, fb, fine) in &pieces {
            let (fa, fb) = (*fa, *fb);
            bed_segment(
                lerp3(a, b, fa),
                lerp3(a, b, fb),
                lerp2(ma, mb, fa),
                lerp2(ma, mb, fb),
                s0 + fa * (s1 - s0),
                s0 + fb * (s1 - s0),
                total,
                fine,
                out,
            );
        }
        let last = l.pts.len() - 2;
        let away = |p: [f64; 3], q: [f64; 3]| {
            let d = (p[0] - q[0]).hypot(p[2] - q[2]).max(1e-12);
            [(p[0] - q[0]) / d, (p[2] - q[2]) / d]
        };
        let ground = |x: f64, z: f64| t.ground_at_with(x, z, 0.0);
        if si == 0 {
            line_end(&ground, a, ma, away(a, b), out);
        }
        if si == last {
            line_end(&ground, b, mb, away(b, a), out);
        }
        if let Some((f0, f1, _)) = bank_span(&self.decks, a, b) {
            let (pa, pb, qa, qb) = (
                lerp3(a, b, f0),
                lerp3(a, b, f1),
                lerp2(ma, mb, f0),
                lerp2(ma, mb, f1),
            );
            for sd in [-1.0, 1.0] {
                if let Some([p, q, r, s]) = bank(&ground, &self.decks, pa, pb, qa, qb, sd) {
                    out.push(([p, q, r], Part::Bank));
                    out.push(([p, r, s], Part::Bank));
                }
            }
        }
        if !t.crossings().is_empty() {
            // (a triangle with every corner on or under the road is neither felt nor seen
            // there: left out)
            let mut keep = Vec::with_capacity(out.len() - from);
            for &(mut tri, part) in &out[from..] {
                let mut under = true;
                for v in tri.iter_mut() {
                    match t.crossing_road_with(v[0], v[2], v[1], XING_HOLD, 0.0) {
                        Some(r) => {
                            v[1] = v[1].min(r);
                        }
                        None => under = false,
                    }
                }
                if !under {
                    keep.push((tri, part));
                }
            }
            out.truncate(from);
            out.extend(keep);
        }
    }

    /// Every triangle of the fill behind end `end` (0 or 1) of rail deck `deck`
    /// (`deck_records`, `deck_end_tris`), its sides made from the model without the road
    /// roughness (`ground_at_with` at 0): the same bits whatever the roughness setting.
    pub fn deck_end_tris(
        &self,
        t: &SceneTerrain,
        deck: usize,
        end: usize,
        out: &mut Vec<([[f64; 3]; 3], Part)>,
    ) {
        let ground = |x: f64, z: f64| t.ground_at_with(x, z, 0.0);
        deck_end_tris(&ground, &self.deck_records[deck], end, out);
    }

    fn build(&self, t: &SceneTerrain, key: Key, c: usize) -> Option<Box<GroundChunk>> {
        let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
        let mut tris = Vec::new();
        let mut fill = Vec::new();
        let mut kerb_runs = Vec::new();
        let mut anchors = Vec::new();
        let (mut buf, mut kbuf) = (Vec::new(), Vec::new());
        for &src in &self.segs[c] {
            buf.clear();
            let a = match src {
                Src::Bed { line, seg } => {
                    self.segment_tris(t, line as usize, seg as usize, &mut buf);
                    let a = self.lines[line as usize].pts[seg as usize];
                    [a[0], a[2]]
                }
                Src::Kerb { wall, seg } => {
                    let w = &self.kerbs[wall as usize];
                    kerb_tris(t, w, seg as usize, &mut kbuf);
                    let j = tris.len() as u32;
                    kerb_runs.push([j, j + kbuf.len() as u32, wall, seg]);
                    buf.extend(kbuf.drain(..).map(|(p, f)| (p, Part::Kerb(f))));
                    w.pts[seg as usize]
                }
                Src::Platform { plat, seg } => {
                    let p = &self.platforms[plat as usize];
                    platform_tris(t, p, seg as usize, &mut kbuf);
                    buf.extend(kbuf.drain(..).map(|(q, f)| (q, Part::Platform(f))));
                    p.anchor(seg as usize)
                }
                Src::Deck { deck, seg } => {
                    let sc = &self.deck_records[deck as usize];
                    deck_tris(sc, seg as usize, &mut buf);
                    match buf.first() {
                        Some(q) => [q.0[0][0], q.0[0][2]],
                        None => continue,
                    }
                }
                Src::DeckEnd { deck, end } => {
                    self.deck_end_tris(t, deck as usize, end as usize, &mut buf);
                    match buf.first() {
                        Some(q) => [q.0[0][0], q.0[0][2]],
                        None => continue,
                    }
                }
                Src::Level { part } => {
                    let (p, y, asphalt) = &self.levels[part as usize];
                    let v = |k: usize| [p[k][0], *y, p[k][1]];
                    let of = Part::Level { asphalt: *asphalt };
                    buf.extend((2..p.len()).map(|k| ([v(0), v(k - 1), v(k)], of)));
                    crate::decks::middle(p)
                }
                Src::Fill { wall, seg } => {
                    let (w, bf) = &self.fills[wall as usize];
                    let n = buf.len();
                    buf.extend(fill_tris(w, bf, seg as usize));
                    let sw = self.fill_wi[wall as usize];
                    fill.extend(buf[n..].iter().map(|(p, _)| FillMeta {
                        cells: self.fill_grid.cells(fill_box(p)),
                        wall: sw,
                        seg,
                    }));
                    w.pts[seg as usize]
                }
            };
            // (drawn from the chunk its source starts in)
            let own = key_of(a[0], a[1]) == key;
            if !buf.is_empty() {
                anchors.push((tris.len() as u32, a));
            }
            tris.extend(buf.iter().map(|&(p, part)| GroundTri { p, part, own }));
        }
        Some(Box::new(GroundChunk::with_fill(
            x0,
            z0,
            tris,
            fill,
            self.fill_grid,
            kerb_runs,
            anchors,
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scene of flat ground with railway lines `railway` and one station building, a
    /// 10 x 6 m footprint whose centre is at (cx, cz).
    fn station_scene(railway: Vec<Vec<[f64; 3]>>, cx: f64, cz: f64) -> Scene {
        use crate::format::*;
        Scene {
            name: "t".into(),
            title: "t".into(),
            attribution: vec![],
            notes: vec![],
            zone: 33,
            origin_utm: [0.0, 0.0],
            origin_latlon: [0.0, 0.0],
            start: [0.0, 0.0, 0.0],
            sea_level: 0.0,
            drawing: 0,
            waters: Vec::new(),
            water: Default::default(),
            grid: Grid::dense(-200.0, -200.0, 4.0, 101, 101, vec![10.0; 101 * 101]),
            cover: CoverGrid::dense(-200.0, -200.0, 8.0, 50, 50, vec![3; 2500]),
            roads: vec![],
            rails: vec![],
            barriers: vec![],
            railway: railway.into_iter().map(|pts| Line3 { pts }).collect(),
            minor: vec![],
            trees: vec![],
            structures: vec![],
            patches: vec![],
            islands: vec![],
            paint: vec![],
            buildings: vec![Building {
                pts: vec![
                    [cx - 5.0, cz - 3.0],
                    [cx + 5.0, cz - 3.0],
                    [cx + 5.0, cz + 3.0],
                    [cx - 5.0, cz + 3.0],
                ],
                foot: 10.0,
                floor: 10.0,
                height: 6.0,
                roof: roof::HIP,
                roof_h: 2.0,
                ridge: 0.0,
                wall_rgb: [222, 176, 100],
                roof_rgb: [150, 80, 60],
                marks: Default::default(),
            }],
            walls: vec![],
            props: vec![],
            scenery: vec![],
            bridge_groups: vec![],
            places: vec![],
            panorama: Default::default(),
            rough: RoughSpec::default(),
            world: Default::default(),
        }
    }

    /// A platform's own track continuing in another record end to end (both ways round)
    /// does not cut it; a second track beside it, or one running on from its end the other
    /// way (back beside it), does.
    #[test]
    fn a_track_continuing_end_to_end_is_the_platforms_own() {
        // (along +x at z = 0, 2 m points; the station 10 m off on the left normal, -z)
        let run = |x0: f64, x1: f64| -> Vec<[f64; 3]> {
            let n = ((x1 - x0) / 2.0).abs().round() as usize;
            (0..=n)
                .map(|i| [x0 + (x1 - x0) * i as f64 / n as f64, 10.0, 0.0])
                .collect()
        };
        let beside = |x0: f64, x1: f64| -> Vec<[f64; 3]> {
            run(x0, x1)
                .into_iter()
                .map(|p| [p[0], p[1], -4.0])
                .collect()
        };
        let back = vec![[0.0, 10.0, 0.0], [-20.0, 10.0, -3.0], [-60.0, 10.0, -3.5]];
        // (whether the platform is cut 1 m in from its start, x = -100, and from its end)
        for (name, other, cut) in [
            ("on from its end", run(0.0, 120.0), [false, false]),
            (
                "on from its end, drawn the other way",
                run(120.0, 0.0),
                [false, false],
            ),
            ("on from its start", run(-220.0, -100.0), [false, false]),
            // (from 10 m past the station, farther from it than the platform's track)
            ("beside it", beside(-40.0, 0.0), [false, true]),
            ("back beside it from its end", back, [false, true]),
        ] {
            let sc = station_scene(vec![run(-100.0, 0.0), other], -50.0, -10.0);
            let ps = platforms(&sc);
            assert_eq!(ps.len(), 1, "{name}");
            let p = &ps[0];
            assert_eq!(p.line, 0, "{name}");
            let (pts, top) = p.points();
            assert_eq!((pts[0][0], pts[pts.len() - 1][0]), (-100.0, 0.0), "{name}");
            for (e, k, dx) in [(0, 0, 1.0), (1, pts.len() - 1, -1.0)] {
                // (on its track-side strip, 0.5 m in from its edge)
                let o = p.side * (PLATFORM_EDGE + 0.5);
                let (x, z) = (pts[k][0] + dx, pts[k][1] + o * p.normal(k)[1]);
                assert_eq!(p.over_other_bed(x, z, top[k]), cut[e], "{name}: ({x}, {z})");
            }
        }
    }

    /// A chunk from hand-made segments over flat ground at `g` (banks included).
    fn chunk_of(lines: &[Vec<[f64; 3]>], g: f64, key: Key) -> GroundChunk {
        let mut tris = Vec::new();
        for pts in lines {
            let m = miters(pts);
            let mut s = vec![0.0];
            for w in pts.windows(2) {
                s.push(s.last().unwrap() + (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2]));
            }
            let total = *s.last().unwrap();
            let mut out = Vec::new();
            let away = |p: [f64; 3], q: [f64; 3]| {
                let d = (p[0] - q[0]).hypot(p[2] - q[2]);
                [(p[0] - q[0]) / d, (p[2] - q[2]) / d]
            };
            let k = pts.len() - 1;
            line_end(&|_, _| g, pts[0], m[0], away(pts[0], pts[1]), &mut out);
            line_end(&|_, _| g, pts[k], m[k], away(pts[k], pts[k - 1]), &mut out);
            for i in 0..pts.len() - 1 {
                bed_segment(
                    pts[i],
                    pts[i + 1],
                    m[i],
                    m[i + 1],
                    s[i],
                    s[i + 1],
                    total,
                    &[],
                    &mut out,
                );
                for sd in [-1.0, 1.0] {
                    if let Some([p, q, r, w]) =
                        bank(&|_, _| g, &[], pts[i], pts[i + 1], m[i], m[i + 1], sd)
                    {
                        out.push(([p, q, r], Part::Bank));
                        out.push(([p, r, w], Part::Bank));
                    }
                }
            }
            tris.extend(
                out.into_iter()
                    .map(|(p, part)| GroundTri { p, part, own: true }),
            );
        }
        GroundChunk::new(key.0 as f64 * CHUNK, key.1 as f64 * CHUNK, tris)
    }

    /// A straight line along +x at formation level 10 m from x = 10 to x = 30 (2 m
    /// segments), z = 100.
    fn straight() -> Vec<[f64; 3]> {
        (0..=10)
            .map(|i| [10.0 + 2.0 * i as f64, 10.0, 100.0])
            .collect()
    }

    fn felt(c: &GroundChunk, x: f64, z: f64, g: f64) -> f64 {
        c.top(x, z, f64::INFINITY).map_or(g, |q| q.0.max(g))
    }

    #[test]
    fn heights_across_the_bed() {
        let c = chunk_of(&[straight()], 10.0, (0, 0));
        let h = |x: f64, d: f64| c.top(x, 100.0 + d, f64::INFINITY).map(|q| q.0 - 10.0);
        // (sleepers' centres at 0.3 + 0.6 k along the line: x = 10.3, 10.9, ...)
        let on_sleeper = 10.0 + 0.3 + 0.6 * 7.0;
        let between = on_sleeper + 0.3;
        assert!(
            (h(on_sleeper, 0.0).unwrap() - SLEEPER_TOP).abs() < 1e-9,
            "{:?}",
            h(on_sleeper, 0.0)
        );
        assert!(
            (h(between, 0.0).unwrap() - BALLAST_TOP).abs() < 1e-9,
            "{:?}",
            h(between, 0.0)
        );
        for d in [-RAIL_OFF, RAIL_OFF, RAIL_OFF + 0.03, -RAIL_OFF - 0.03] {
            assert!(
                (h(between, d).unwrap() - RAIL_TOP).abs() < 1e-9,
                "{d}: {:?}",
                h(between, d)
            );
            assert!((h(on_sleeper, d).unwrap() - RAIL_TOP).abs() < 1e-9);
        }
        // The shoulder: linear from +0.45 at 1.5 m to -0.30 at 2.6 m.
        for d in [1.6f64, 2.0, 2.5, -1.8, -2.4] {
            let want = BALLAST_TOP
                + (SHOULDER_FOOT - BALLAST_TOP) * (d.abs() - BALLAST_HALF)
                    / (SHOULDER_HALF - BALLAST_HALF);
            assert!(
                (h(between, d).unwrap() - want).abs() < 1e-9,
                "{d}: {:?} want {want}",
                h(between, d)
            );
        }
        // Beyond the bank's ramp: nothing.
        assert_eq!(h(between, 2.62), None);
        assert_eq!(h(between, -2.62), None);
        // Under the bed: nothing at or under a height below its lowest point.
        assert_eq!(
            c.top(between, 100.0, 10.0 + SHOULDER_FOOT - BANK_MIN - 0.01),
            None
        );
        // At or under a height between the ballast and the rails' tops: the ballast.
        let q = c.top(between, 100.0 + RAIL_OFF, 10.0 + 0.5).unwrap();
        assert!(
            (q.0 - 10.0 - BALLAST_TOP).abs() < 0.011 && q.1 == Part::Ballast,
            "{q:?}"
        );
    }

    /// Samples `f` from u0 to u1 every 1 mm: no step over 2 cm, except across a face's
    /// ramp, which is checked again every 10 um there (a ramp 1 cm wide of up to 20 m
    /// passes; a jump does not).
    fn assert_continuous(f: &dyn Fn(f64) -> f64, u0: f64, u1: f64, what: &str) {
        let n = ((u1 - u0) / 0.001).round() as usize;
        let mut prev = f(u0);
        for j in 1..=n {
            let u = u0 + j as f64 * 0.001;
            let y = f(u);
            if (y - prev).abs() > 0.02 {
                let mut p = prev;
                for k in 1..=100 {
                    let q = f(u - 0.001 + k as f64 * 0.00001);
                    assert!((q - p).abs() <= 0.02, "{what}: jump {:.3} at {u:.5}", q - p);
                    p = q;
                }
            }
            prev = y;
        }
    }

    #[test]
    fn felt_height_is_continuous() {
        // A rising line with a bend (0.03 rad per point, near the scene's sharpest), over
        // ground under the bank's foot at the start and over it at the end.
        let mut pts = vec![[10.0, 10.0, 100.0]];
        let mut a: f64 = 0.0;
        for _ in 0..20 {
            let p = *pts.last().unwrap();
            pts.push([p[0] + 2.0 * a.cos(), p[1] + 0.02, p[2] + 2.0 * a.sin()]);
            a += 0.03;
        }
        let g = 9.8;
        let c = chunk_of(&[pts.clone()], g, (0, 0));
        // Across the track at many places along it (on sleepers, between them, at the
        // joints between segments).
        for k in 0..200 {
            let i = k * 20 / 200;
            let f = (k % 10) as f64 / 10.0;
            let (p, q) = (pts[i], pts[i + 1]);
            let o = [p[0] + f * (q[0] - p[0]), p[2] + f * (q[2] - p[2])];
            let n = normal(p, q);
            assert_continuous(
                &|d| felt(&c, o[0] + n[0] * d, o[1] + n[1] * d, g),
                -3.5,
                3.5,
                &format!("across at {k}"),
            );
        }
        // Along the centre line, a rail, a rail's side ramp, the shoulder and near its
        // foot, through the joints, and on past the line's ends (the end ramps).
        let m = miters(&pts);
        let along = |d: f64, u: f64| {
            let i = ((u / 2.0).floor() as i64).clamp(0, pts.len() as i64 - 2) as usize;
            let f = u / 2.0 - i as f64;
            let (p, q) = (pts[i], pts[i + 1]);
            let mm = lerp2(m[i], m[i + 1], f.clamp(0.0, 1.0));
            felt(
                &c,
                p[0] + f * (q[0] - p[0]) + mm[0] * d,
                p[2] + f * (q[2] - p[2]) + mm[1] * d,
                g,
            )
        };
        for d in [0.0, RAIL_OFF, -RAIL_OFF - 0.045, 2.0, -2.59] {
            assert_continuous(&|u| along(d, u), -0.1, 40.1, &format!("along d {d}"));
        }
    }

    #[test]
    fn sleepers_keep_their_pitch_across_segments() {
        // Segments of uneven length (1.7 and 2.3 m).
        let pts: Vec<[f64; 3]> = vec![
            [0.0, 5.0, 50.0],
            [1.7, 5.0, 50.0],
            [4.0, 5.0, 50.0],
            [5.7, 5.0, 50.0],
            [8.0, 5.0, 50.0],
        ];
        let c = chunk_of(&[pts], 5.0, (0, 0));
        // Sleepers' centres: the middles of the runs at the sleepers' top level.
        let mut runs = Vec::new();
        let mut from: Option<f64> = None;
        for j in 0..=8000 {
            let x = j as f64 * 0.001;
            let on = c
                .top(x, 50.0, f64::INFINITY)
                .is_some_and(|q| (q.0 - 5.0 - SLEEPER_TOP).abs() < 1e-6);
            match (on, from) {
                (true, None) => from = Some(x),
                (false, Some(f)) => {
                    runs.push(0.5 * (f + x - 0.001));
                    from = None;
                }
                _ => {}
            }
        }
        assert!(runs.len() >= 12, "{runs:?}");
        for w in runs.windows(2) {
            assert!((w[1] - w[0] - SLEEPER_PITCH).abs() < 0.002, "{runs:?}");
        }
        assert!((runs[0] - 0.3).abs() < 0.002, "{runs:?}");
    }

    /// A kerbed pavement by hand: along +x from x = 250 to 262 at z = `z` (2 m segments,
    /// so it crosses the border of chunks (0, 0) and (1, 0)), 1.6 m wide, its top at `top`
    /// rising 1 cm per metre, its foot 0.19 m under the top.
    fn kerb_wall(z: f64, top: f64) -> Wall {
        let pts: Vec<[f64; 2]> = (0..=6).map(|i| [250.0 + 2.0 * i as f64, z]).collect();
        let tops: Vec<f64> = pts.iter().map(|p| top + 0.01 * (p[0] - 250.0)).collect();
        Wall {
            foot: tops.iter().map(|t| t - 0.19).collect(),
            top: tops,
            pts,
            thick: 1.6,
            kind: wall::KERB,
        }
    }

    /// The ground under `kerb_wall`'s slab: 0.2 m under its top, rising with it.
    fn kerb_ground(x: f64) -> f64 {
        10.14 - 0.20 + 0.01 * (x - 250.0)
    }

    /// `kerb_wall`'s slab over `kerb_ground`, no asphalt.
    fn hand_kerb(w: &Wall) -> Vec<GroundTri> {
        let mut out = Vec::new();
        for i in 0..w.pts.len() - 1 {
            kerb_segment(w, i, &|x, _| kerb_ground(x), &|_, _, _| false, &mut out);
        }
        out.into_iter()
            .map(|(p, f)| GroundTri {
                p,
                part: Part::Kerb(f),
                own: true,
            })
            .collect()
    }

    /// A platform's slab by hand: along `kerb_wall`'s line (+x, z = 100, its top 10.14
    /// rising 1 cm per metre), from 1.75 to 4.75 m to its left (+z), its pale strip 0.3 m
    /// along the track-side edge; a second track's centre line runs at z = 106 from x = 256
    /// on, its bed (2.6 m) over the platform's back part there.
    #[test]
    fn a_platform_is_its_top_ramps_inside_it_and_keeps_off_another_bed() {
        let w = kerb_wall(100.0, 10.14);
        let nrm = |_: usize| [0.0, 1.0];
        let l = SlabLine {
            pts: &w.pts,
            top: &w.top,
            nrm: &nrm,
            lo: PLATFORM_EDGE,
            hi: PLATFORM_BACK,
            stone: [PLATFORM_STRIP, 0.0],
        };
        let other = |x: f64, z: f64, _: f64| {
            (if x >= 256.0 {
                (z - 106.0).abs()
            } else {
                (x - 256.0).hypot(z - 106.0)
            }) < SHOULDER_HALF
        };
        let mut out = Vec::new();
        for i in 0..w.pts.len() - 1 {
            assert_eq!(
                slab_segment(&l, i, &|x, _| kerb_ground(x), &other, &mut out),
                0
            );
        }
        let tris: Vec<GroundTri> = out
            .iter()
            .map(|&(p, f)| GroundTri {
                p,
                part: Part::Platform(f),
                own: true,
            })
            .collect();
        let cs = [0.0, CHUNK].map(|x0| GroundChunk::new(x0, 0.0, tris.clone()));
        let at = |x: f64, z: f64| cs[(x >= CHUNK) as usize].top(x, z, f64::INFINITY);
        let y = |x: f64, z: f64| at(x, z).map(|q| q.0);
        let top = |x: f64| 10.14 + 0.01 * (x - 250.0);
        // The top, its pale strip along the track-side edge, nothing off the slab.
        assert!((y(253.0, 103.0).unwrap() - top(253.0)).abs() < 1e-9);
        assert_eq!(at(253.0, 101.9).unwrap().1, Part::Platform(SlabFace::Stone));
        assert_eq!(
            at(253.0, 102.2).unwrap().1,
            Part::Platform(SlabFace::Paving)
        );
        assert_eq!(
            at(253.0, 104.7).unwrap().1,
            Part::Platform(SlabFace::Paving)
        );
        assert!(y(253.0, 101.7499).is_none());
        assert!(y(253.0, 104.7501).is_none());
        // The track-side face and the back: ramps inside the slab, down under the ground.
        assert!(y(253.0, 101.7501).unwrap() < kerb_ground(253.0));
        assert!(y(253.0, 104.7499).unwrap() < kerb_ground(253.0));
        // The end's ramp `FACE` beyond the first point.
        assert!(y(249.995, 103.0).unwrap() < top(250.0));
        assert!(y(249.989, 103.0).is_none());
        // Kept off the other track's bed: cut at 2.6 m from its line (z = 103.4), the cut's
        // ramp inside what is kept.
        for x in [257.0, 259.0, 261.5] {
            assert!(y(x, 103.41).is_none_or(|g| g < kerb_ground(x)), "{x}");
            assert!(y(x, 104.5).is_none_or(|g| g < kerb_ground(x)), "{x}");
            assert!((y(x, 103.38).unwrap() - top(x)).abs() < 1e-9, "{x}");
        }
        // Felt over its ground: continuous across and along.
        let f = |x: f64, z: f64| y(x, z).map_or(kerb_ground(x), |v| v.max(kerb_ground(x)));
        for x in [250.0, 253.0, 255.9, 256.5, 258.0, 262.0] {
            assert_continuous(&|u| f(x, u), 100.0, 106.0, &format!("across at {x}"));
        }
        for z in [101.76, 103.0, 103.395, 104.0, 104.74] {
            assert_continuous(&|u| f(u, z), 249.0, 263.0, &format!("along at {z}"));
        }
        assert!(tris.iter().all(|t| t.part.surface() == Surface::Pavement));
    }

    #[test]
    fn a_kerb_is_its_top_and_ramps_inside_it() {
        let w = kerb_wall(100.0, 10.14);
        let cs = [0.0, CHUNK].map(|x0| GroundChunk::new(x0, 0.0, hand_kerb(&w)));
        let y = |x: f64, z: f64| {
            cs[(x >= CHUNK) as usize]
                .top(x, z, f64::INFINITY)
                .map(|q| q.0)
        };
        let c = &cs[0];
        // The top, across and along (1 cm per metre along).
        for d in [-0.79, -0.7, 0.0, 0.5, 0.79] {
            let g = y(253.0, 100.0 + d).unwrap();
            assert!((g - 10.17).abs() < 1e-9, "{d}: {g}");
        }
        // The faces' ramps lie inside the slab: nothing at 0.8 m from its line and beyond,
        // the ramp's foot on the edge itself.
        assert!(y(253.0, 100.0 + 0.8001).is_none());
        assert!(y(253.0, 100.0 - 0.8001).is_none());
        let g = y(253.0, 100.0 + 0.7999).unwrap();
        assert!(g < 10.17 - 0.18, "{g}");
        // The ends' ramps reach `FACE` beyond the end.
        assert!(y(249.995, 100.0).unwrap() < 10.14);
        assert!(y(249.989, 100.0).is_none());
        // Felt over its ground: continuous across and along.
        let g0 = kerb_ground;
        let f = |x: f64, z: f64| y(x, z).map_or(g0(x), |v| v.max(g0(x)));
        for x in [250.0, 251.0, 255.5, 262.0] {
            assert_continuous(&|u| f(x, 100.0 + u), -1.5, 1.5, &format!("across at {x}"));
        }
        for d in [-0.795, -0.5, 0.0, 0.795] {
            assert_continuous(&|u| f(u, 100.0 + d), 249.0, 263.0, &format!("along at {d}"));
        }
        assert!(c
            .tris()
            .iter()
            .all(|t| t.part.surface() == Surface::Pavement));
    }

    /// Where the slab would lie on asphalt it is cut at the asphalt's edge, its ramps
    /// `FACE` inside what is kept: along its road side (asphalt reaching 0.3 m into the
    /// slab from x = 253.3 to 256.7) and right across it (from x = 258 to 259).
    #[test]
    fn a_kerb_is_cut_at_the_asphalt() {
        let w = kerb_wall(100.0, 10.14);
        let asphalt = |x: f64, z: f64, _: f64| {
            (z < 99.5 && (253.3..=256.7).contains(&x)) || (258.0..=259.0).contains(&x)
        };
        let mut out = Vec::new();
        for i in 0..w.pts.len() - 1 {
            kerb_segment(&w, i, &|x, _| kerb_ground(x), &asphalt, &mut out);
        }
        let tris: Vec<GroundTri> = out
            .iter()
            .map(|&(p, f)| GroundTri {
                p,
                part: Part::Kerb(f),
                own: true,
            })
            .collect();
        let cs = [0.0, CHUNK].map(|x0| GroundChunk::new(x0, 0.0, tris.clone()));
        let y = |x: f64, z: f64| {
            cs[(x >= CHUNK) as usize]
                .top(x, z, f64::INFINITY)
                .map(|q| q.0)
        };
        let top = |x: f64| 10.14 + 0.01 * (x - 250.0);
        // Nothing on the asphalt, the top beside it, the ramp between.
        assert!(y(255.0, 99.49).is_none_or(|g| g < kerb_ground(255.0)));
        assert!((y(255.0, 99.52).unwrap() - top(255.0)).abs() < 1e-9);
        assert!(y(255.0, 99.505).unwrap() < top(255.0) - 0.1);
        for x in [258.01, 258.5, 258.99] {
            assert!(y(x, 100.0).is_none_or(|g| g < kerb_ground(x)), "{x}");
        }
        assert!((y(257.98, 100.0).unwrap() - top(257.98)).abs() < 1e-9);
        assert!(y(257.995, 100.0).unwrap() < top(257.995) - 0.1);
        assert!((y(259.02, 100.0).unwrap() - top(259.02)).abs() < 1e-9);
        // Felt over its ground: continuous across and along.
        let f = |x: f64, z: f64| y(x, z).map_or(kerb_ground(x), |v| v.max(kerb_ground(x)));
        for x in [253.0, 253.3, 254.0, 256.7, 257.995, 258.5, 259.005] {
            assert_continuous(&|u| f(x, 100.0 + u), -1.5, 1.5, &format!("across at {x}"));
        }
        for d in [-0.795, -0.5, -0.31, 0.0, 0.795] {
            assert_continuous(&|u| f(u, 100.0 + d), 249.0, 263.0, &format!("along at {d}"));
        }
        // The kerbstone runs along the cut.
        let stone_at = |x: f64, z: f64| {
            out.iter().any(|(p, k)| {
                *k == SlabFace::Stone
                    && GroundChunk::new(
                        0.0,
                        0.0,
                        vec![GroundTri {
                            p: *p,
                            part: Part::Kerb(*k),
                            own: true,
                        }],
                    )
                    .top(x, z, f64::INFINITY)
                    .is_some()
            })
        };
        assert!(stone_at(255.0, 99.55));
        assert!(!stone_at(255.0, 99.75));
    }

    /// Two kinds in one cell (a kerb's slab over a bed's shoulder) and across a chunk's
    /// border: the higher at or under the asking height is felt, the same bits from the
    /// chunks on both sides of the border.
    #[test]
    fn two_kinds_in_one_cell_and_across_a_border() {
        // (the bed along x at z = 100, formation 10; the kerb's line 2.9 m off it, its slab
        // from 2.1 to 3.7 m: over the shoulder from 2.1 to 2.6 m, its top 0.2 m over the
        // formation)
        let bed: Vec<[f64; 3]> = (0..=10)
            .map(|i| [246.0 + 2.0 * i as f64, 10.0, 100.0])
            .collect();
        let w = kerb_wall(102.9, 10.2);
        let both = |key: Key| {
            let mut c = chunk_of(&[bed.clone()], 9.0, key);
            c = GroundChunk::new(
                c.x0,
                c.z0,
                c.tris.iter().copied().chain(hand_kerb(&w)).collect(),
            );
            c
        };
        let (a, b) = (both((0, 0)), both((1, 0)));
        let mut n = 0;
        for k in 0..400 {
            let z = 100.0 + 1.9 + 0.002 * k as f64;
            for ymax in [f64::INFINITY, 10.2, 10.0, 9.0] {
                let (p, q) = (a.top(256.0, z, ymax), b.top(256.0, z, ymax));
                assert_eq!(
                    p.map(|v| (v.0.to_bits(), v.1)),
                    q.map(|v| (v.0.to_bits(), v.1)),
                    "{z} {ymax}"
                );
                // (the higher of the two at or under ymax)
                let only = |tris: &[GroundTri]| {
                    GroundChunk::new(256.0, 0.0, tris.to_vec()).top(256.0, z, ymax)
                };
                let kb: Vec<GroundTri> = hand_kerb(&w);
                let bd: Vec<GroundTri> = b
                    .tris
                    .iter()
                    .copied()
                    .filter(|t| !matches!(t.part, Part::Kerb(_)))
                    .collect();
                let want = match (only(&kb), only(&bd)) {
                    (Some(u), Some(v)) => Some(if u.0 >= v.0 { u } else { v }),
                    (u, v) => u.or(v),
                };
                assert_eq!(
                    p.map(|v| v.0.to_bits()),
                    want.map(|v| v.0.to_bits()),
                    "{z} {ymax}"
                );
                if let (Some(u), Some(v)) = (only(&kb), only(&bd)) {
                    if u.0 != v.0 {
                        n += 1;
                    }
                }
            }
        }
        assert!(n > 100, "{n} points where both kinds lie");
    }

    #[test]
    fn bank_reaches_under_the_ground() {
        // Ground 3 m under the formation beside the track: the bank's side reaches 0.5 m
        // under it, 1 cm out from the shoulders' foot.
        let c = chunk_of(&[straight()], 7.0, (0, 0));
        let h = |d: f64| c.top(20.3, 100.0 + d, f64::INFINITY).map(|q| q.0);
        let foot = 10.0 + SHOULDER_FOOT;
        assert!((h(2.6).unwrap() - foot).abs() < 1e-6);
        let y = h(2.605).unwrap();
        assert!(y < foot && y > 7.0 - BANK_UNDER, "{y}");
        assert!(h(2.611).is_none());
    }
}
