//! The coast road's timed run: from the restaurant on the Lampare (the fishing beach
//! below the castle at Castel di Tusa), up the village's streets to the SS113, west along
//! it to Cefalù and through the town to its finish line, with splits at named places on
//! the way (plain data, no Bevy; timed by `courses::Run`, kept by `road_records`).
//!
//! The course is its file's (`assets/challenges/coast.json`, `challenge_file`), where every
//! point is on the earth: its lines, its start box and the centre lines it is driven along,
//! put into the metres of the ground open now (`place`). It is timed and measured along the
//! file's own lines, so it is the same on a scene file and on scene bricks, whatever ground
//! is in memory. The roads (`m7_scene::roads::Roads`) are asked for what only they know: the
//! street the car is on (`Resolved::on_course`) and whether the file fits them
//! (`Resolved::fits`), both where there is ground. Nothing is searched by name here: the
//! names were turned into points once, by the tool that wrote the file (`challenge_fix`, a
//! test). A line that lies off its street is refused with the file, the line and the field:
//! a scene file goes on without its run, scene bricks (whose ground comes later) without
//! that line's band (`course_view`).
//!
//! The start stands off the route: its box, its line and the streets climbed from there to
//! the route (`Resolved::climb`). The finish stands off the route in the same way, with the
//! ways in to it from the route (`WayIn`), any of which the run may take; the course is
//! measured along the first. In the towns it passes through any street will do.
//!
//! The course's version is the file's (`challenge_file`: a fingerprint of its course), or
//! the earlier version the file names as the same course (`same_as`), so times saved
//! under it stay current (`road_records`).

use crate::data_file::FileError;
use m7_scene::format::{RoadKind, RoadSample, Scene};
use m7_scene::roads::{Roads, Spot, Stretch, Which};
use m7_scene::SceneTerrain;
use std::any::Any;
use std::sync::{Arc, Mutex, Weak};

/// The scene file the course is on.
pub const SCENE_KEY: &str = "tusa-cefalu";

/// The coast road's run in the table of timed places (`challenges`): one way, on its
/// ground, its course built when the ground is opened (`course`); no challenge of the lot.
/// (It has no cards: its finish is a line of its readout; the record word and what is
/// missed are a card's.)
pub const PLACE: crate::challenges::PlaceDef = crate::challenges::PlaceDef {
    place: crate::challenges::Place::Coast,
    key: "coast",
    label: "LAMPARE - CEFALÙ",
    record_word: "COAST",
    missed: ["SPLIT", "SPLITS"],
    armed: "go when ready",
    lot: None,
};

/// Every gate's posts (start and finish): their half side [m]. (Estimate: a light
/// banner's gantry stands on 100 to 150 mm square steel posts; 120 mm here.)
pub const POST_HALF: f64 = 0.06;
/// The start box's side [m] (as the lot's challenges': 6 m by 6 m).
pub const BOX_SIDE: f64 = 6.0;
/// The START board stands at least this far beyond the start box's side, level with its
/// far side, on the right-hand side for the run's way, else on the left [m] (a choice),
/// moved out by up to `BOARD_SEARCH` until it is off every road and `BOARD_CLEAR` from
/// every building and wall (`board_spot`).
#[cfg(test)]
pub const BOARD_OUT: f64 = 1.0;
#[cfg(test)]
pub const BOARD_SEARCH: f64 = 6.0;
/// ... its foot's distance from a building's or a wall's line [m] (a choice: half the
/// board's 2.5 m width and a little).
pub const BOARD_CLEAR: f64 = 1.5;
/// The car is on the route while within this distance of the course's centre line [m]
/// (a choice: the road's width, its verges and a lay-by or a forecourt beside it);
/// farther, the readout says it is off the route (the run goes on).
pub const OFF_ROUTE: f64 = 60.0;
/// Before a start the HUD shows the run's panel only this near the start box [m] (a
/// choice: the box and a few car lengths around it, as the loop's panel shows on the
/// loop's own ground).
pub const SHOW_NEAR: f64 = 40.0;

/// A named point of the course: how far along it from the start line [m], and where its
/// name comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub name: String,
    pub m: f64,
    pub from: String,
}

/// A line of points (x, z) and the distance along it: the nearest place on it is found by
/// boxes of `Path::RUN` pieces, so the 24 km are asked at every step.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub pts: Vec<[f64; 2]>,
    /// Along the line at each point [m].
    at: Vec<f64>,
    /// The bounds of each run of pieces (x0, x1, z0, z1).
    boxes: Vec<[f64; 4]>,
}

impl Path {
    /// Pieces to a box (a choice: about the square root of the route's 2,552).
    const RUN: usize = 48;

    pub fn new(pts: Vec<[f64; 2]>) -> Path {
        let mut at = Vec::with_capacity(pts.len());
        let mut u = 0.0;
        for (i, p) in pts.iter().enumerate() {
            if i > 0 {
                u += (p[0] - pts[i - 1][0]).hypot(p[1] - pts[i - 1][1]);
            }
            at.push(u);
        }
        let boxes = (0..pts.len().saturating_sub(1))
            .step_by(Path::RUN)
            .map(|i| {
                let none = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
                let run = &pts[i..(i + Path::RUN + 1).min(pts.len())];
                run.iter().fold(none, |b, p| {
                    [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]
                })
            })
            .collect();
        Path { pts, at, boxes }
    }

    /// Its length [m].
    pub fn len(&self) -> f64 {
        self.at.last().copied().unwrap_or(0.0)
    }

    /// The place on the line nearest `p`: along it and from `p` [m].
    pub fn nearest(&self, p: [f64; 2]) -> Option<(f64, f64)> {
        self.nearest_from(0.0, p)
    }

    /// `nearest`, on the pieces that end past `from` [m] along the line.
    fn nearest_from(&self, from: f64, p: [f64; 2]) -> Option<(f64, f64)> {
        let mut best: Option<(f64, f64)> = None;
        for (k, b) in self.boxes.iter().enumerate() {
            let dx = (b[0] - p[0]).max(p[0] - b[1]).max(0.0);
            let dz = (b[2] - p[1]).max(p[1] - b[3]).max(0.0);
            if best.is_some_and(|b| dx.hypot(dz) >= b.1) {
                continue;
            }
            let i = k * Path::RUN;
            for i in i..(i + Path::RUN).min(self.pts.len() - 1) {
                if self.at[i + 1] < from {
                    continue;
                }
                let (a, b) = (self.pts[i], self.pts[i + 1]);
                let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
                let l = self.at[i + 1] - self.at[i];
                let f = if l > 0.0 {
                    (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / (l * l)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let d = (a[0] + f * dx - p[0]).hypot(a[1] + f * dz - p[1]);
                if best.is_none_or(|b| d < b.1) {
                    best = Some((self.at[i] + f * l, d));
                }
            }
        }
        best
    }

    /// The line's point at `u` [m] along it.
    fn point(&self, u: f64) -> [f64; 2] {
        let i = self.at.partition_point(|&a| a <= u).clamp(1, self.pts.len() - 1);
        let (a, w) = (self.pts[i - 1], self.way(u));
        [a[0] + (u - self.at[i - 1]) * w[0], a[1] + (u - self.at[i - 1]) * w[1]]
    }

    /// The way the line runs at `u` [m] along it (a unit vector, x, z).
    fn way(&self, u: f64) -> [f64; 2] {
        let i = self.at.partition_point(|&a| a <= u).clamp(1, self.pts.len() - 1);
        let (a, b) = (self.pts[i - 1], self.pts[i]);
        let l = (self.at[i] - self.at[i - 1]).max(1e-9);
        [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
    }

    /// Where the line `l` crosses it, along it [m]: the crossing nearest `l`'s middle.
    fn cross(&self, l: [[f64; 2]; 2]) -> Option<f64> {
        let (ex, ez) = (l[1][0] - l[0][0], l[1][1] - l[0][1]);
        let mut best: Option<(f64, f64)> = None;
        for (i, w) in self.pts.windows(2).enumerate() {
            let (dx, dz) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
            let k = dx * ez - dz * ex;
            if k == 0.0 {
                continue;
            }
            let (qx, qz) = (l[0][0] - w[0][0], l[0][1] - w[0][1]);
            // (Along the piece, and along the line, as shares of each.)
            let (f, g) = ((qx * ez - qz * ex) / k, (qx * dz - qz * dx) / k);
            if (0.0..=1.0).contains(&f)
                && (0.0..=1.0).contains(&g)
                && best.is_none_or(|b| (g - 0.5).abs() < b.1)
            {
                best = Some((self.at[i] + f * (self.at[i + 1] - self.at[i]), (g - 0.5).abs()));
            }
        }
        best.map(|b| b.0)
    }
}

/// A way from the route to the finish line: its name, its line from the route's centre
/// line to the finish line's middle, and where it leaves the route, along the course [m].
#[derive(Clone, Debug, PartialEq)]
pub struct WayIn {
    pub name: String,
    pub path: Path,
    pub from: f64,
}

/// Which of the course's lines a street of it is driven along.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Of {
    Climb,
    Route,
    WayIn(usize),
}

/// A street of the course as driven: its OpenStreetMap way (none: the route) and its part
/// of the line, from and to [m] along it.
#[derive(Clone, Debug, PartialEq)]
struct Driven {
    way: Option<u64>,
    of: Of,
    span: [f64; 2],
}

/// What must be so for the file to fit the ground: a point on its street's centre line, or
/// a line across it (`way` none: the route's), and the error at its field if it is not.
#[derive(Clone, Debug, PartialEq)]
struct Fit {
    way: Option<u64>,
    line: Vec<[f64; 2]>,
    refused: FileError,
}

/// The course in the metres of one ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub start: Point,
    pub splits: Vec<Point>,
    pub finish: Point,
    /// From the start box's middle over the start line, along the streets' centre lines to
    /// the route's; the line's distance along it, and from the line to the route [m].
    pub climb: Path,
    pub at_line: f64,
    pub climb_len: f64,
    /// The route, the way the run goes: from the climb's end to where the course's own way
    /// in leaves it.
    pub route: Path,
    /// The ways in from the route to the finish, the course's own first.
    pub ins: Vec<WayIn>,
    streets: Vec<Driven>,
    fits: Vec<Fit>,
    /// The towns' stretches of the course: name, along the course from and to [m], and
    /// their reach (`challenge_file::Town`).
    pub towns: Vec<(String, [f64; 2], f64)>,
    /// The lines as timed: the start's, each split's (as `splits`), the finish's (oriented
    /// for a run by the course's own way in).
    pub start_line: [[f64; 2]; 2],
    pub split_lines: Vec<[[f64; 2]; 2]>,
    pub finish_line: [[f64; 2]; 2],
    /// The OpenStreetMap ways of the streets the start's and the finish's lines cross.
    pub line_ways: [u64; 2],
    /// The start box's middle (x, z) and its turn (a car's yaw: facing the start line).
    pub box_at: ([f64; 2], f64),
    /// The START board's foot (x, z), if a clear spot was found for it.
    pub board: Option<[f64; 2]>,
    /// The gates' posts' middles (x, z), left and right: the start's, the finish's.
    pub posts: [[[f64; 2]; 2]; 2],
    /// The route hint's cones, across the side roads meeting the route.
    pub hints: Vec<[f64; 2]>,
    /// How far from the course the readout says the car is off it [m] (the file's
    /// `rules.off_route_m`, else `OFF_ROUTE`).
    pub off_route: f64,
    /// Whether the finish counts crossed either way (the file's `finish.either_way`).
    pub finish_either_way: bool,
    /// Each split's band and flags drawn (the file's `visible`), as `splits`.
    pub split_shown: Vec<bool>,
    /// The course's version: the fingerprint of the file's course, or the earlier version
    /// it names as the same course (`challenge_file::Challenge::version`, `same_as`).
    pub version: String,
    /// The ground's identity, kept with a time (`scene_id`; bricks', their region).
    pub scene: String,
}

/// How far from the car the course's own street is looked for [m] (a choice: past any
/// road's half width with its verge, well short of the next leg of a hairpin's middle).
const STREET_REACH: f64 = 30.0;
/// How far from a line's end its street is looked for in memory, to say how far off it is
/// [m] (a choice).
const FIT_REACH: f64 = 200.0;

impl Resolved {
    /// Start to finish along the course [m].
    pub fn length(&self) -> f64 {
        self.finish.m
    }

    /// Where the point `p` is on the course: along it [m] (negative in the box, before the
    /// line) and how far off it [m]: on the climb, the route or a way in to the finish,
    /// whichever is nearest.
    ///
    /// On a way in to the finish: along the course's own, from where it leaves the route;
    /// along another, the finish less what is left of that way (so the readout's distance
    /// to the finish is that way's).
    pub fn locate(&self, p: [f64; 2]) -> Option<(f64, f64)> {
        self.nearest(p).map(|(m, d, _)| (m, d))
    }

    /// `locate`, and a third figure: along the course as a stretch of it sees it (on a
    /// way in other than the course's own, from where it leaves the route to the finish
    /// in proportion to the way's length: no jump where it leaves).
    fn nearest(&self, p: [f64; 2]) -> Option<(f64, f64, f64)> {
        let on = |path: &Path, from: f64| path.nearest(p).map(|(u, d)| (from + u, d, from + u));
        let ins = self.ins.iter().enumerate().filter_map(|(k, w)| {
            if k == 0 {
                return on(&w.path, w.from);
            }
            let (u, d) = w.path.nearest(p)?;
            let f = u / w.path.len().max(1.0);
            Some((
                self.finish.m - (w.path.len() - u),
                d,
                w.from + f * (self.finish.m - w.from),
            ))
        });
        on(&self.route, self.climb_len)
            .into_iter()
            .chain(on(&self.climb, -self.at_line))
            .chain(ins)
            // (Where a way leaves the route both lie at the point, each within 5 cm of its
            // street's centre line: the route, unless another is nearer by more than both.)
            .enumerate()
            .min_by(|(i, a), (j, b)| {
                let key = |i: usize, d: f64| if i == 0 { d - 0.1 } else { d };
                key(*i, a.1).total_cmp(&key(*j, b.1))
            })
            .map(|(_, found)| found)
    }

    /// The town the point `p` is in, if any: within its reach of the course's centre line,
    /// along the course in its stretch.
    pub fn town_at(&self, p: [f64; 2]) -> Option<&str> {
        let (_, d, m) = self.nearest(p)?;
        self.towns
            .iter()
            .find(|(_, r, reach)| d <= *reach && (r[0]..=r[1]).contains(&m))
            .map(|(n, _, _)| n.as_str())
    }

    /// The course's own street under `p` (on its asphalt, kerbs or verge), where the run
    /// drives it; the nearest of them, `None` when `p` is on none (off the road, on
    /// another street, on a one-way road against its way, or no ground in memory there).
    pub fn on_course(&self, roads: &dyn Roads, p: [f64; 2]) -> Option<OnCourse> {
        let on = |st: &Driven| {
            let path = match st.of {
                Of::Climb => &self.climb,
                Of::Route => &self.route,
                Of::WayIn(k) => &self.ins[k].path,
            };
            if path.nearest(p)?.1 > STREET_REACH {
                return None;
            }
            let on = street_beside(roads, p, st.way)?;
            // (The street's centre beside the car lies on the part of the line driven
            // along it, a metre past either end at most.)
            let n = on.at.n;
            let c = [p[0] - on.d * n[0], p[1] - on.d * n[1]];
            let (u, off) = path.nearest_from(st.span[0] - ON_LINE, c)?;
            let q = path.point(u);
            if u > st.span[1] + ON_LINE || !(off <= ON_LINE || bears(&on, q) || other_carriageway(roads, &on, q).is_some()) {
                return None;
            }
            let w = path.way(u);
            let dir = if w[0] * n[1] - w[1] * n[0] >= 0.0 { 1.0 } else { -1.0 };
            if dir > 0.0 || !on.road().oneway {
                return Some((on, dir));
            }
            // The carriageway that comes against the run is not the course's (a car put there would face its
            // traffic): the other is, where it holds the car too, as at the fork where the two part.
            let mut other = other_carriageway(roads, &on, path.point(u))?;
            let (c, n) = (other.at.p, other.at.n);
            other.d = (p[0] - c[0]) * n[0] + (p[1] - c[1]) * n[1];
            holds(&other).then_some((other, 1.0))
        };
        self.streets
            .iter()
            .filter_map(on)
            .min_by(|a, b| a.0.d.abs().total_cmp(&b.0.d.abs()))
            .filter(|(on, _)| holds(on))
            .map(|(on, dir)| OnCourse {
                road: on.whole().id,
                s: on.s,
                dir,
                lane: roads.lane(&on, dir > 0.0),
            })
    }

    /// Along the course at `p` without a jump anywhere (`nearest`'s third figure: on a way
    /// in other than the course's own, in proportion to it), for comparing two points
    /// near each other (a reset in place).
    pub fn steady_along(&self, p: [f64; 2]) -> Option<f64> {
        self.nearest(p).map(|(_, _, m)| m)
    }

    /// Whether the file fits the ground: every street's points on its centre line, every
    /// line across its street, as `street` finds them (`Street`); `near`: only what lies
    /// within `ON_LINE` of this point (a line's middle), where the rest has no ground yet.
    /// `Err` is the first that does not fit, at its field.
    pub fn fits(&self, street: Street, near: Option<[f64; 2]>) -> Result<(), FileError> {
        for f in &self.fits {
            let at = middle(&f.line);
            if near.is_some_and(|p| (p[0] - at[0]).hypot(p[1] - at[1]) > ON_LINE) {
                continue;
            }
            let (m, fits) = lies_on(street, f.way, &f.line);
            if !fits {
                let what = match m {
                    Some(m) => format!("{:.0} m off its street: not this ground's", m.abs()),
                    None => "its street is not on this ground".into(),
                };
                return Err(FileError {
                    what,
                    ..f.refused.clone()
                });
            }
        }
        Ok(())
    }

    /// One line per point, for the board and the record file's course notes.
    pub fn describe(&self) -> String {
        let mut out = format!(
            "{} to {}, {:.2} km, {} splits",
            self.start.name,
            self.finish.name,
            self.length() / 1000.0,
            self.splits.len()
        );
        for p in &self.splits {
            out += &format!("\n  {:5.2} km  {}", p.m / 1000.0, p.name);
        }
        out
    }
}

/// Whether the point `p` a street was found for is on its asphalt, kerbs or verge.
fn holds(on: &Stretch) -> bool {
    let k = usize::from(on.d > 0.0);
    on.d.abs() <= on.at.hw[k] + on.at.kerb[k] + on.at.verge
}

/// How far along a street from the nearest of its points a car is still beside it, not past its end [m]: its points
/// are up to 1.25 m apart (measured on the bricks), so a car beside it is within 0.63 m of one, and a little more on
/// the inside of a bend.
const PAST: f64 = 2.0;

fn beside(on: &Stretch, p: [f64; 2]) -> bool {
    let past = (p[0] - on.at.p[0]) * on.at.n[1] - (p[1] - on.at.p[1]) * on.at.n[0];
    past.abs() <= PAST
}

/// The street of the way (none: the route) that the point `p` is beside. `Roads::street_at` goes by the offset across
/// a road, also past its end: in a junction, on a side street's ground, that may be a carriageway that ended behind
/// the car. Then it is the nearest of those that have not ended, if there is one.
pub(crate) fn street_beside(roads: &dyn Roads, p: [f64; 2], way: Option<u64>) -> Option<Stretch> {
    let on = roads.street_at(p[0], p[1], STREET_REACH, which(way))?;
    if beside(&on, p) {
        return Some(on);
    }
    let mut ids = Vec::new();
    for part in roads.parts_near(p[0], p[1], STREET_REACH) {
        for (ri, r) in part.scene().roads.iter().enumerate() {
            if way.map_or(r.kind == RoadKind::Main, |w| r.osm.contains(&w)) {
                ids.push(part.terrain().piece(ri).id);
            }
        }
    }
    ids.sort();
    ids.dedup();
    ids.into_iter()
        .filter_map(|id| roads.street_at(p[0], p[1], STREET_REACH, Which::Road(id)))
        .filter(|s| beside(s, p))
        .min_by(|a, b| a.d.abs().total_cmp(&b.d.abs()))
        .or(Some(on))
}

/// Whether the point `q` of the course's line lies on the asphalt of the street found, and not past its end: a baker
/// may have moved the street a little to pass a house, and at a roundabout the map draws a road's arms apart.
pub(crate) fn bears(on: &Stretch, q: [f64; 2]) -> bool {
    let (c, n) = (on.at.p, on.at.n);
    let d = (q[0] - c[0]) * n[0] + (q[1] - c[1]) * n[1];
    d.abs() <= on.at.hw[usize::from(d > 0.0)] && beside(on, q)
}

/// The other carriageway, where the point `q` of the course's line lies between the two of a divided main road, `on`
/// one of them: a one-way main road, and across the line from it another of the same name, one way against it.
/// (The course has one line for both; the map draws each carriageway on its own.)
pub(crate) fn other_carriageway(roads: &dyn Roads, on: &Stretch, q: [f64; 2]) -> Option<Stretch> {
    let c = on.at.p;
    let across = [2.0 * q[0] - c[0], 2.0 * q[1] - c[1]];
    let other = roads.street_at(across[0], across[1], STREET_REACH, Which::Route)?;
    let (a, b) = (on.road(), other.road());
    let side = |s: &Stretch| (q[0] - s.at.p[0]) * on.at.n[0] + (q[1] - s.at.p[1]) * on.at.n[1];
    let one_road = a.kind == RoadKind::Main && b.kind == RoadKind::Main && a.oneway && b.oneway && a.name == b.name;
    let against = on.at.n[0] * other.at.n[0] + on.at.n[1] * other.at.n[1] < 0.0;
    (one_road && against && side(on) * side(&other) < 0.0).then_some(other)
}

/// Whether a point lies on its street's centre line, or a line across its street, and how far off the
/// street the point or the line's middle is [m]. The whole line is held to one road, the one under its
/// middle: where the road is divided, its ends may lie nearer to the other carriageway.
pub(crate) fn lies_on(street: Street, way: Option<u64>, line: &[[f64; 2]]) -> (Option<f64>, bool) {
    let at = middle(line);
    let points: Vec<[f64; 2]> = std::iter::once(at).chain(line.iter().copied()).collect();
    let Some(found) = street(at, way, &points) else { return (None, false) };
    // (To its right positive; past its end, all the way to it.)
    let off: Vec<f64> = points
        .iter()
        .zip(found)
        .map(|(p, (at, d))| {
            let far = (p[0] - at.p[0]).hypot(p[1] - at.p[1]);
            if far * far > d * d + 1.0 { far } else { d }
        })
        .collect();
    let fits = match off[..] {
        // (Its ends on either side, its middle no farther off than they are.)
        [m, a, b] => a.signum() != b.signum() && m.abs() < a.abs().max(b.abs()),
        _ => off[0].abs() <= ON_LINE,
    };
    (Some(off[0]), fits)
}

/// How `Resolved::fits` finds a street: of the way's roads (none: the route's) the one nearest the
/// first point, its cross-section nearest each of the others, and their offsets across it [m].
pub type Street<'a> = &'a dyn Fn([f64; 2], Option<u64>, &[[f64; 2]]) -> Option<Vec<(RoadSample, f64)>>;

/// `Street` on the roads in memory.
pub fn street_of(roads: &dyn Roads) -> impl Fn([f64; 2], Option<u64>, &[[f64; 2]]) -> Option<Vec<(RoadSample, f64)>> + '_ {
    |at, way, points| {
        let road = Which::Road(roads.street_at(at[0], at[1], FIT_REACH, which(way))?.whole().id);
        let near = |p: &[f64; 2]| roads.street_at(p[0], p[1], FIT_REACH, road).map(|on| (on.at, on.d));
        points.iter().map(near).collect()
    }
}

/// `Street` on a scene file's roads, its first the route.
fn street_in(road: &crate::scene::RoadScene) -> impl Fn([f64; 2], Option<u64>, &[[f64; 2]]) -> Option<Vec<(RoadSample, f64)>> + '_ {
    |at, way, points| {
        let t = &road.terrain;
        let is = |k: usize, r: &m7_scene::Road| match way {
            None => k == 0,
            Some(w) => k > 0 && r.osm.contains(&w),
        };
        let near = |k: usize, p: [f64; 2]| {
            let (s, d, _) = t.nearest_on(k, p[0], p[1])?;
            Some((*sample_on(t, k, s), d))
        };
        let far = |k: usize| near(k, at).map(|(q, _)| (q.p[0] - at[0]).hypot(q.p[1] - at[1]));
        let roads = road.scene.roads.iter().enumerate().filter(|(k, r)| is(*k, r));
        let (k, _) = roads.filter_map(|(k, _)| Some((k, far(k)?))).min_by(|a, b| a.1.total_cmp(&b.1))?;
        points.iter().map(|p| near(k, *p)).collect()
    }
}

/// The sample of road `road` nearest station `s`.
pub fn sample_on(t: &SceneTerrain, road: usize, s: f64) -> &RoadSample {
    let ss = t.samples(road);
    let k = ss.partition_point(|q| q.s < s).min(ss.len() - 1);
    if k > 0 && (ss[k - 1].s - s).abs() < (ss[k].s - s).abs() {
        &ss[k - 1]
    } else {
        &ss[k]
    }
}

/// The road of an OpenStreetMap way, or the route.
pub fn which(way: Option<u64>) -> Which<'static> {
    way.map_or(Which::Route, Which::Way)
}

/// A point, or a line's middle.
fn middle(l: &[[f64; 2]]) -> [f64; 2] {
    let (a, b) = (l[0], l[l.len() - 1]);
    [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])]
}

/// A spot on the course's own streets (`Resolved::on_course`): the road's number, its
/// station, the run's way along it (+1: the station growing), and where the reset key puts
/// the car from there: the right-hand lane, heading along the run (`Roads::lane`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnCourse {
    pub road: u32,
    pub s: f64,
    pub dir: f64,
    pub lane: Spot,
}

/// FNV-1a, 64 bits (a fingerprint, not a checksum against tampering).
#[derive(Clone, Copy)]
pub struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    pub fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.0 ^= x as u64;
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }
    pub fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
        self.bytes(&[0]);
    }
    /// A length rounded to `q` metres.
    pub fn metres(&mut self, v: f64, q: f64) {
        self.bytes(&((v / q).round() as i64).to_le_bytes());
    }
    pub fn hex(self) -> String {
        format!("{:08x}", (self.0 ^ (self.0 >> 32)) as u32)
    }
}

/// The scene's identity: its name and a fingerprint of what it holds (every road's
/// samples to the centimetre, the places, and how many buildings, walls, trees and
/// props). The same bake gives the same identity on every platform (the web build has
/// no file to hash: this is read from the scene itself).
pub fn scene_id(scene: &Scene) -> String {
    let mut h = Fnv::default();
    h.str(&scene.name);
    for r in &scene.roads {
        h.str(&r.name);
        for smp in &r.samples {
            h.metres(smp.p[0], 0.01);
            h.metres(smp.p[1], 0.01);
            h.metres(smp.y, 0.01);
        }
    }
    for p in &scene.places {
        h.str(&p.name);
        h.metres(p.s, 0.01);
    }
    for n in [
        scene.buildings.len(),
        scene.walls.len(),
        scene.trees.len(),
        scene.props.len(),
    ] {
        h.bytes(&(n as u64).to_le_bytes());
    }
    format!("{} {}", scene.name, h.hex())
}

/// The run's course for the timer (`courses::Course`): the start line, a line per split
/// and the finish line, one way (the finish either way).
pub fn course(r: &Resolved) -> crate::courses::Course {
    use crate::courses::{Course, Lie, Place, Start, Step};
    use crate::test_yard::Check;
    let mut steps = Vec::new();
    let mut stations = vec![r.start.name.clone()];
    for (p, &[a, b]) in r.splits.iter().zip(&r.split_lines) {
        stations.push(p.name.clone());
        steps.push(Step {
            check: Check::Gate { a, b },
            entry: None,
            near: None,
            alt: None,
            alt_near: None,
            station: stations.len() - 1,
        });
    }
    // The finish: crossed either way (the ways in reach it from both ends of its
    // street): its line, and the same line the other way round as its `alt`.
    stations.push(r.finish.name.clone());
    let [a, b] = r.finish_line;
    steps.push(Step {
        check: Check::Gate { a, b },
        entry: None,
        near: None,
        alt: r.finish_either_way.then_some([b, a]),
        alt_near: None,
        station: stations.len() - 1,
    });
    let (bc, box_yaw) = r.box_at;
    let h = 0.5 * BOX_SIDE;
    Course {
        place: Place::Coast,
        bounds: [f64::MIN, f64::MAX, f64::MIN, f64::MAX],
        start: Start::Line(r.start_line),
        steps,
        stations,
        laps: false,
        one_way: true,
        cones: Vec::new(),
        cone_offset: 0,
        home: r.box_at,
        // (The box turned with the road, `box_yaw`.)
        start_box: [bc[0] - h, bc[0] + h, bc[1] - h, bc[1] + h],
        box_yaw,
        // (No R spots on the road: the reset key resets in place there.)
        spots: Vec::new(),
        obstacles: Vec::new(),
        ways: Vec::new(),
        lie: Lie::Level,
    }
}

/// The scene file's own start and `--at lampare` there: the car in the start box's middle,
/// facing the start line's middle: (x, z), yaw, the ground's level there
/// (`Sim::teleport_level`).
pub fn home(t: &SceneTerrain, r: &Resolved) -> ([f64; 2], f64, f64) {
    let (p, yaw) = r.box_at;
    (p, yaw, t.height_at_bare(p[0], p[1]))
}

/// Whether `q` lies within `clear` of the line through `pts` (`closed`: a footprint, `q`
/// inside it too).
#[cfg(test)]
pub fn near_line(pts: &[[f64; 2]], closed: bool, q: [f64; 2], clear: f64) -> bool {
    let n = pts.len();
    // (Far off: not near. A footprint or a wall is a few hundred metres at most.)
    if n == 0
        || pts
            .iter()
            .all(|p| (p[0] - q[0]).abs().max((p[1] - q[1]).abs()) > 500.0)
    {
        return false;
    }
    let segs = if closed { n } else { n - 1 };
    let mut inside = false;
    for i in 0..segs.max(1) {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dz * dz;
        let f = if l2 > 0.0 {
            (((q[0] - a[0]) * dx + (q[1] - a[1]) * dz) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if (a[0] + f * dx - q[0]).hypot(a[1] + f * dz - q[1]) < clear {
            return true;
        }
        if closed && (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) / dz * dx {
            inside = !inside;
        }
    }
    inside
}

/// The start names `--at` knows on this scene (the course's start, as its file names it).
pub fn start_names(scene_key: &str) -> Vec<String> {
    if scene_key != SCENE_KEY {
        return Vec::new();
    }
    start_name().into_iter().collect()
}

/// The course's start as its file names it.
pub fn start_name() -> Option<String> {
    let (_, text) = crate::challenge_file::load(PLACE.key)?;
    let v = serde_json::from_str::<serde_json::Value>(&text).ok()?;
    v["start"]["name"].as_str().map(str::to_string)
}

/// The coast run on the ground open now: a scene file's (`for_scene`), or that of a world
/// of bricks (`for_world`); none elsewhere.
pub fn here(sim: &crate::sim::Sim) -> Option<Arc<Resolved>> {
    match (&sim.road, &sim.world) {
        (Some(road), _) => for_scene(road),
        (None, Some(w)) => for_world(w),
        (None, None) => None,
    }
}

/// The run as placed on a ground, and the region of the world of bricks that holds it whole
/// (scene files have none).
#[derive(Clone, Default)]
struct Placed {
    run: Option<Arc<Resolved>>,
    region: Option<String>,
}

/// The run placed on a ground once (its file read and parsed once) and handed to every part
/// that needs it: the run (`course_run`), the marks on the road (`course_view`), the scene's
/// first spawn (`layout`) and `--at`. A file that does not fit is reported here, once, and
/// then no part has the run: none can show a run another has not got. (Kept while the
/// ground's terrain lives; a rebuilt scene, as `--watch-challenges` makes, is placed again, and
/// so is the file read again by `--watch-challenges`.)
fn once(
    terrain: Arc<dyn Any + Send + Sync>,
    place: impl FnOnce() -> Result<Placed, String>,
) -> Placed {
    type Done = Vec<(Weak<dyn Any + Send + Sync>, u64, Placed)>;
    static DONE: Mutex<Done> = Mutex::new(Vec::new());
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    // (Placed again after the file was read again, `challenge_list::file_generation`.)
    let generation = crate::challenge_list::file_generation();
    done.retain(|(w, g, _)| w.strong_count() > 0 && *g == generation);
    let this = Arc::as_ptr(&terrain);
    if let Some((_, _, r)) = done.iter().find(|(w, _, _)| std::ptr::addr_eq(w.as_ptr(), this)) {
        return r.clone();
    }
    let placed = place().unwrap_or_else(|e| {
        bevy::log::warn!("no timed run on this ground: {e}");
        Placed::default()
    });
    if let Some(r) = &placed.run {
        bevy::log::info!("timed run: {}", r.describe());
    }
    done.push((Arc::downgrade(&terrain), generation, placed.clone()));
    placed
}

/// The coast run on a scene file (`once`; the coast road's: other scene files have none).
pub fn for_scene(road: &crate::scene::RoadScene) -> Option<Arc<Resolved>> {
    if road.scene.name != SCENE_KEY {
        return None;
    }
    let run = || Ok(Some(Arc::new(from_file(road)?)));
    let placed = || run().map(|run| Placed { run, region: None });
    once(road.terrain.clone(), placed).run
}

/// The coast run in the region of a world of bricks open now, when that is the one that
/// holds it (`region`). Its ground need not be in memory: what is there is checked as it
/// comes (`course_view::course_marks`).
pub fn for_world(w: &Arc<crate::world_store::World>) -> Option<Arc<Resolved>> {
    in_world(w).run
}

/// The region of a world of bricks that holds the coast run: a brick under its start box
/// and under every line of it, so that a run started there can be finished. The open region
/// before the others.
pub fn region(w: &crate::world_store::World) -> Option<String> {
    in_world(w).region
}

/// The same of a folder's `areas`, no world of it open (the globe's other side).
pub fn region_of(areas: &[crate::world_store::AreaFrame]) -> Option<String> {
    placed_in(areas, "").ok()?.1
}

fn in_world(w: &crate::world_store::World) -> Placed {
    let placed = || {
        let (r, region) = placed_in(&w.areas, &w.area)?;
        let run = (region.as_ref() == Some(&w.area)).then(|| Arc::new(r));
        Ok(Placed { run, region })
    };
    once(w.terrain.clone(), placed)
}

/// The coast run's course from its file in the metres of the region that holds it, with that
/// region's name; with none that does, in the first region's its file fits. Each region is
/// tried in its own metres (a frame is flat: hundreds of km from its middle its metres are no
/// longer the ground's, and the file's lengths do not fit them), the `open` one first.
fn placed_in(areas: &[crate::world_store::AreaFrame], open: &str) -> Result<(Resolved, Option<String>), String> {
    let (file, text) = crate::challenge_file::load(PLACE.key).ok_or("no coast.json")?;
    let mut areas: Vec<_> = areas.iter().collect();
    areas.sort_by_key(|a| a.name != open);
    let (mut placed, mut refused) = (None, None);
    for a in areas {
        let g = m7_scene::geo::Georef::World(a.frame);
        // (Its identity is the region a time is driven on.)
        let r = match place(&g, &file, &text, format!("bricks {}", a.name)) {
            Ok(r) => r,
            Err(e) => {
                refused.get_or_insert(e);
                continue;
            }
        };
        let holds = |p: [f64; 2]| a.holds(a.frame.xyz(p[0], p[1])).is_some();
        let lines = [r.start_line, r.finish_line];
        let whole = r.split_lines.iter().chain(&lines).all(|l| holds(middle(l)));
        match (holds(r.box_at.0), whole) {
            (true, true) => return Ok((r, Some(a.name.clone()))),
            (true, false) => bevy::log::warn!(
                "the coast run is not offered: the bricks of {} hold its start box and not all \
                 of its lines",
                a.name
            ),
            _ => {}
        }
        placed.get_or_insert(r);
    }
    match (placed, refused) {
        (Some(r), _) => Ok((r, None)),
        (None, Some(e)) => Err(e.to_string()),
        (None, None) => Err("a world of no region".into()),
    }
}

/// The coast run's course in a world of bricks' metres, from its file (its roads are not
/// asked: their ground may not be in memory).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn from_file_in(w: &crate::world_store::World) -> Result<Resolved, String> {
    placed_in(&w.areas, &w.area).map(|r| r.0)
}

/// The coast run's course on a scene file's ground, from its file (`challenge_file::load`:
/// the user's copy if there is one, else the game's own). `Err` names the file, the line
/// and the field of what does not fit the scene (`FileError`), or says the scene is another.
pub fn from_file(road: &crate::scene::RoadScene) -> Result<Resolved, String> {
    if road.scene.name != SCENE_KEY {
        return Err(format!(
            "the timed run is on {SCENE_KEY}, not {}",
            road.scene.name
        ));
    }
    let (file, text) = crate::challenge_file::load(PLACE.key).ok_or("no coast.json")?;
    on_scene(road, &file, &text).map_err(|e| e.to_string())
}

/// A file's course on a scene file's ground, all of it checked against its roads.
pub fn on_scene(
    road: &crate::scene::RoadScene,
    file: &str,
    text: &str,
) -> Result<Resolved, FileError> {
    let g = m7_scene::world::georef(&road.scene);
    let r = place(&g, file, text, scene_id(&road.scene))?;
    r.fits(&street_in(road), None)?;
    Ok(r)
}

/// A file's point on a street's centre line is this near it [m] (a choice: the file's
/// points are written to the millimetre from the same centre line; a metre takes in a
/// rebake's small moves and nothing of a neighbouring street).
const ON_LINE: f64 = 1.0;

/// The file's course in the metres of a ground, `scene` its identity: checked for itself
/// (against the roads: `Resolved::fits`).
pub fn place(
    g: &m7_scene::geo::Georef,
    file: &str,
    text: &str,
    scene: String,
) -> Result<Resolved, FileError> {
    let to = |lat: f64, lon: f64| g.latlon_to_local(lat, lon);
    let c = crate::challenge_file::read(file, text, Some(&to))?;
    let at = crate::data_file::Reader { file, text };
    let (Some(finish), [climb_leg, route_leg], false) =
        (&c.finish, &c.legs[..], c.ways_in.is_empty())
    else {
        return Err(at.at(
            "legs",
            "the coast run has two legs (the climb, the route), ways in and a finish".into(),
        ));
    };
    let mut fits = Vec::new();
    let mut fit = |way: Option<u64>, line: &[[f64; 2]], field: String| {
        fits.push(Fit {
            way,
            line: line.to_vec(),
            refused: at.at(&field, String::new()),
        })
    };
    let climb = Path::new(climb_leg.line.clone());
    let at_line = climb.nearest(middle(&c.start.line)).map_or(0.0, |(u, _)| u);
    let climb_len = climb.len() - at_line;
    let ins: Vec<Path> = c.ways_in.iter().map(|w| Path::new(w.line.clone())).collect();
    // The route the way the run goes, whichever way the file writes it: from the climb's end
    // to the course's own way in.
    let route = {
        let whole = Path::new(route_leg.line.clone());
        let (end, turn) = (climb.pts[climb.pts.len() - 1], ins[0].pts[0]);
        let near = |p: [f64; 2]| whole.nearest(p).filter(|n| n.1 <= ON_LINE).map(|n| n.0);
        let (Some(a), Some(b)) = (near(end), near(turn)) else {
            return Err(at.at(
                "legs[1].line",
                "does not run from the climb's end to where the first way in leaves it".into(),
            ));
        };
        let between = |&(i, _): &(usize, &[f64; 2])| {
            whole.at[i] > a.min(b) + 1e-6 && whole.at[i] < a.max(b) - 1e-6
        };
        let mut pts: Vec<_> = whole.pts.iter().enumerate().filter(between).map(|q| *q.1).collect();
        if b < a {
            pts.reverse();
        }
        pts.insert(0, end);
        pts.push(turn);
        Path::new(pts)
    };
    let along = |p: [f64; 2]| route.nearest(p).map(|(u, _)| climb_len + u);

    // The streets as driven, each on from where the one before it was left.
    let mut streets = vec![Driven {
        way: None,
        of: Of::Route,
        span: [0.0, route.len()],
    }];
    let legs = std::iter::once((Of::Climb, climb_leg, &climb, "legs[0]".to_string())).chain(
        c.ways_in
            .iter()
            .zip(&ins)
            .enumerate()
            .map(|(k, (w, p))| (Of::WayIn(k), w, p, format!("ways_in[{k}]"))),
    );
    for (of, leg, path, field) in legs {
        if leg.streets.is_empty() {
            return Err(at.at(&format!("{field}.streets"), "has no streets".into()));
        }
        let mut from = 0.0;
        for (k, st) in leg.streets.iter().enumerate() {
            let f = format!("{field}.streets[{k}]");
            let near = path.nearest_from(from, st.enter).filter(|n| n.1 <= ON_LINE);
            let Some((a, _)) = near else {
                return Err(at.at(&format!("{f}.enter"), format!("not on {field}.line")));
            };
            let b = path.nearest_from(a + st.length - ON_LINE, st.leave);
            let Some((b, _)) = b.filter(|n| n.1 <= ON_LINE && n.0 <= a + st.length + ON_LINE) else {
                return Err(at.at(
                    &format!("{f}.leave"),
                    format!("not on {field}.line, `length_m` from its entry"),
                ));
            };
            fit(Some(st.way), &[st.enter], format!("{f}.enter"));
            fit(Some(*st.goes_on_as.last().unwrap_or(&st.way)), &[st.leave], format!("{f}.leave"));
            let ways = std::iter::once(&st.way).chain(&st.goes_on_as);
            streets.extend(ways.map(|w| Driven { way: Some(*w), of, span: [a, b] }));
            from = b - ON_LINE;
        }
    }
    let line_ways = [
        climb_leg.streets[0].way,
        c.ways_in[0].streets[c.ways_in[0].streets.len() - 1].way,
    ];
    fit(Some(line_ways[0]), &c.start.line, "start.line".into());
    fit(Some(line_ways[1]), &finish.line, "finish.line".into());

    let ins: Vec<WayIn> = c
        .ways_in
        .iter()
        .zip(ins)
        .enumerate()
        .map(|(k, (w, path))| {
            let on = route.nearest(path.pts[0]).filter(|n| n.1 <= ON_LINE);
            let Some((u, _)) = on else {
                let f = format!("ways_in[{k}].line");
                return Err(at.at(&f, "does not leave the route".into()));
            };
            Ok(WayIn {
                name: w.name.clone(),
                path,
                from: climb_len + u,
            })
        })
        .collect::<Result<_, FileError>>()?;
    // The splits, in order along the route between the climb's end and the first way in
    // to leave it (a split past it is not on every way in).
    let fork = ins.iter().map(|w| w.from).fold(f64::INFINITY, f64::min);
    let mut splits = Vec::new();
    let mut split_lines = Vec::new();
    for (k, cp) in c.checkpoints.iter().enumerate() {
        let f = format!("checkpoints[{k}].line");
        let crate::test_yard::Check::Gate { a, b } = cp.check else {
            return Err(at.at(
                &format!("checkpoints[{k}].kind"),
                "a split on the road is a gate".into(),
            ));
        };
        let m = climb_len
            + route.cross([a, b]).ok_or_else(|| at.at(&f, "does not cross the route".into()))?;
        let before = splits.last().map_or(climb_len, |p: &Point| p.m);
        if m <= before || m >= fork {
            return Err(at.at(
                &f,
                format!(
                    "{:.2} km along the course: out of order, or not on the route between \
                     the climb's end and the first way in ({:.2} to {:.2} km)",
                    m / 1000.0,
                    climb_len / 1000.0,
                    fork / 1000.0
                ),
            ));
        }
        fit(None, &[a, b], f);
        splits.push(Point {
            name: cp.name.clone(),
            m,
            from: cp.from.clone(),
        });
        split_lines.push([a, b]);
    }
    let end = |p: Option<[f64; 2]>, open: f64| p.and_then(along).unwrap_or(open);
    let towns = c
        .towns
        .iter()
        .map(|tw| {
            let r = [end(tw.from, f64::NEG_INFINITY), end(tw.to, f64::INFINITY)];
            (tw.name.clone(), r, tw.reach)
        })
        .collect();
    if c.box_size != [BOX_SIDE, BOX_SIDE] {
        return Err(at.at(
            "start.box.size_m",
            format!("a start box on the road is {BOX_SIDE} m by {BOX_SIDE} m"),
        ));
    }
    let posts = |g: &crate::challenge_file::Gate, f: &str| {
        g.posts
            .ok_or_else(|| at.at(f, "a gate's posts are missing".into()))
    };
    Ok(Resolved {
        start: Point {
            name: c.start.name.clone(),
            m: 0.0,
            from: c.start.from.clone(),
        },
        finish: Point {
            name: finish.name.clone(),
            m: ins[0].from + ins[0].path.len(),
            from: finish.from.clone(),
        },
        posts: [posts(&c.start, "start")?, posts(finish, "finish")?],
        start_line: c.start.line,
        finish_line: finish.line,
        split_shown: c.checkpoints.iter().map(|cp| cp.visible).collect(),
        splits,
        climb,
        at_line,
        climb_len,
        route,
        ins,
        streets,
        fits,
        towns,
        split_lines,
        line_ways,
        box_at: (c.box_at, c.box_yaw),
        board: c.board.map(|b| b.0),
        hints: c.cones,
        off_route: c.off_route.unwrap_or(OFF_ROUTE),
        finish_either_way: c.finish_either_way,
        version: c.same_as.first().cloned().unwrap_or(c.version),
        scene,
    })
}
