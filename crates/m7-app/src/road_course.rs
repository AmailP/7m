//! A race on the roads as a ground has it: a start box, a line that starts the clock, the route
//! from there over the splits to the finish line, and the ways in (plain data, no Bevy; timed by
//! `courses::Run`, kept by `road_records`).
//!
//! The course is made of two things (`place`). The race's file (`race_file`) says where the box
//! and the lines are, on the earth, and which streets are driven, by their numbers in the map.
//! The bricks' map has those streets: the route is found along them from line to line
//! (`race_route`) and laid as the join lays the roads. No line of a road is in the file. The
//! route is found once for a region of a set of bricks (`Found`), from the map of the bricks
//! round the lines, whatever ground is in memory. The roads
//! (`m7_scene::roads::Roads`) are asked for what only they know: the street the car is on
//! (`Resolved::on_course`) and whether a line lies across its street (`Resolved::fits`), both
//! where there is ground. Nothing is searched by name here.
//! A line that lies off its street is refused with the file, the line and the field,
//! and drawn without its band (`course_view`).
//!
//! The start box stands off the route: the way from its middle to the start line is
//! `Resolved::climb`. The finish is reached by the ways in to it (`WayIn`), any of which the
//! run may take; the course is measured along the first. In the towns it passes through any
//! street will do.
//!
//! A race's version is its file's (`race_file`), so times saved under it stay current
//! (`road_records`) on any set of bricks: the clock runs from line to line, whatever the map
//! makes of the road between them.

use crate::data_file::FileError;
use crate::race_route::{self, Stop, Streets};
use crate::races::{Loaded, Races};
use crate::world_store::{AreaFrame, World};
use m7_scene::format::{RoadKind, RoadSample};
use m7_scene::roads::{Roads, Spot, Stretch, Which};
use m7_scene::SceneTerrain;
use std::collections::HashSet;
use std::path::{Path as File, PathBuf};
use std::sync::{Arc, Mutex};

/// Every gate's posts (start and finish): their half side [m]. (Estimate: a light
/// banner's gantry stands on 100 to 150 mm square steel posts; 120 mm here.)
pub const POST_HALF: f64 = 0.06;
/// The start box's side [m] (as the lot's challenges': 6 m by 6 m).
pub const BOX_SIDE: f64 = 6.0;
/// The car is on the route while within this distance of the course's centre line [m]
/// (a choice: the road's width, its verges and a lay-by or a forecourt beside it);
/// farther, the readout says it is off the route (the run goes on).
pub const OFF_ROUTE: f64 = 60.0;
/// Before a start the HUD shows the run's panel only this near the start box [m] (a
/// choice: the box and a few car lengths around it, as the loop's panel shows on the
/// loop's own ground).
pub const SHOW_NEAR: f64 = 40.0;

/// A named point of the course: how far along it from the start line [m].
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub name: String,
    pub m: f64,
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
                bounds(&pts[i..(i + Path::RUN + 1).min(pts.len())])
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

    /// The line's point at `u` [m] along it (past an end: on along the last piece; `spot`
    /// stays at the end).
    fn point(&self, u: f64) -> [f64; 2] {
        let i = self.at.partition_point(|&a| a <= u).clamp(1, self.pts.len() - 1);
        let (a, w) = (self.pts[i - 1], self.way(u));
        [a[0] + (u - self.at[i - 1]) * w[0], a[1] + (u - self.at[i - 1]) * w[1]]
    }

    /// The point at `u` [m] along it (past an end: that end; `None`: no line).
    pub fn spot(&self, u: f64) -> Option<[f64; 2]> {
        let (first, last) = (*self.pts.first()?, *self.pts.last()?);
        if u <= 0.0 || self.pts.len() < 2 {
            return Some(first);
        }
        if u >= self.len() {
            return Some(last);
        }
        let i = self.at.partition_point(|&a| a <= u).clamp(1, self.pts.len() - 1);
        let (a, b) = (self.pts[i - 1], self.pts[i]);
        let f = (u - self.at[i - 1]) / (self.at[i] - self.at[i - 1]).max(1e-9);
        Some([a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])])
    }

    /// The way the line runs at `u` [m] along it (a unit vector, x, z).
    pub fn way(&self, u: f64) -> [f64; 2] {
        let i = self.at.partition_point(|&a| a <= u).clamp(1, self.pts.len() - 1);
        let (a, b) = (self.pts[i - 1], self.pts[i]);
        let l = (self.at[i] - self.at[i - 1]).max(1e-9);
        [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
    }

    /// Its points from `a` to `b` [m] along it.
    pub fn part(&self, a: f64, b: f64) -> Vec<[f64; 2]> {
        let inner = self.pts.iter().zip(&self.at).filter(|(_, &u)| u > a + 1e-6 && u < b - 1e-6).map(|(p, _)| *p);
        self.spot(a).into_iter().chain(inner).chain(self.spot(b)).collect()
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
    Route,
    WayIn(usize),
}

/// A street of the course as driven: its number in the map, its part of the line, from and to
/// [m] along it, and the box round that part (x0, x1, z0, z1).
#[derive(Clone, Debug, PartialEq)]
struct Driven {
    way: u64,
    of: Of,
    span: [f64; 2],
    bounds: [f64; 4],
}

/// What must be so for the course to fit the ground: a line across its street, and the error at
/// its field if it is not.
#[derive(Clone, Debug, PartialEq)]
struct Fit {
    way: u64,
    line: [[f64; 2]; 2],
    refused: FileError,
}

/// The course in the metres of one ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    /// Which race it is, and what its times are kept under (`race_file::Race::runs_key`).
    pub place: crate::challenges::Place,
    pub runs_key: String,
    pub start: Point,
    pub splits: Vec<Point>,
    pub finish: Point,
    /// From the start box's middle to the start line, and that line's distance along it [m].
    pub climb: Path,
    pub at_line: f64,
    /// The route, the way the run goes: from the start line to where the last of the ways in to
    /// leave it does.
    pub route: Path,
    /// The ways in from the route to the finish, the course's own first.
    pub ins: Vec<WayIn>,
    streets: Vec<Driven>,
    fits: Vec<Fit>,
    /// The towns' stretches of the course: name, along the course from and to [m], and
    /// their reach (`race_file::Town`).
    pub towns: Vec<(String, [f64; 2], f64)>,
    /// The lines as timed: the start's, each split's (as `splits`), the finish's (oriented
    /// for a run by the course's own way in).
    pub start_line: [[f64; 2]; 2],
    pub split_lines: Vec<[[f64; 2]; 2]>,
    pub finish_line: [[f64; 2]; 2],
    /// The streets the lines cross, by their numbers in the map: the start's, the splits', the
    /// finish's.
    pub line_ways: Vec<u64>,
    /// The start box's middle (x, z) and its turn (a car's yaw: facing the start line).
    pub box_at: ([f64; 2], f64),
    /// The START board's foot (x, z), if the file has one.
    pub board: Option<[f64; 2]>,
    /// The gates' posts' middles (x, z), left and right, where the file gives them: the start's,
    /// the finish's.
    pub posts: [Option<[[f64; 2]; 2]>; 2],
    /// The route hint's cones, across the side roads meeting the run, along the ways in too.
    pub hints: Vec<[f64; 2]>,
    /// Whether the finish counts crossed either way (the file's `either_way`).
    pub finish_either_way: bool,
    /// The race's version (`race_file::Race::version`).
    pub version: String,
    /// The ground's identity, kept with a time (the bricks' region).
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

    /// The point `m` metres along the course (negative: in the box, before the line) and the
    /// way the run goes there (a unit vector, x, z): on the climb, the route or the course's
    /// own way in. Past an end, that end. What `locate` finds again.
    pub fn point_at(&self, m: f64) -> Option<([f64; 2], [f64; 2])> {
        let own = self.ins.first()?;
        let (path, u) = if m < 0.0 {
            (&self.climb, m + self.at_line)
        } else if m < own.from {
            (&self.route, m)
        } else {
            (&own.path, m - own.from)
        };
        if path.pts.len() < 2 {
            return None;
        }
        Some((path.spot(u)?, path.way(u)))
    }

    /// The course's own line from the box to the finish: the climb, the route and its own way
    /// in, in one.
    pub fn main_way(&self) -> Path {
        let own = self.ins.first().map_or(&[][..], |w| &w.path.pts[..]);
        let mut pts: Vec<[f64; 2]> = Vec::new();
        for p in self.climb.pts.iter().chain(&self.route.pts).chain(own) {
            if pts.last().is_none_or(|q| (q[0] - p[0]).hypot(q[1] - p[1]) > 1e-3) {
                pts.push(*p);
            }
        }
        Path::new(pts)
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
        on(&self.route, 0.0)
            .into_iter()
            .chain(on(&self.climb, -self.at_line))
            .chain(ins)
            // (Where a way leaves the route both lie at the point, the corner of each smoothed by
            // itself: the route, unless another is nearer by more than 10 cm, a choice.)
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
            // (the race's streets are many: those far off are not asked)
            let far = |v: f64, a: f64, b: f64| (a - v).max(v - b);
            let b = st.bounds;
            if far(p[0], b[0], b[1]).max(far(p[1], b[2], b[3])) > STREET_REACH {
                return None;
            }
            let path = match st.of {
                Of::Route => &self.route,
                Of::WayIn(k) => &self.ins[k].path,
            };
            if path.nearest(p)?.1 > STREET_REACH {
                return None;
            }
            // (not past the street's end: beside the car runs another, where the road divides the carriageway
            // against the run, and it would be put far ahead, where the two are one again)
            let on = street_beside(roads, p, Some(st.way)).filter(|on| beside(on, p))?;
            // (The street's centre beside the car lies on the part of the line driven
            // along it, a metre past either end at most.)
            let n = on.at.n;
            let c = [p[0] - on.d * n[0], p[1] - on.d * n[1]];
            let (u, off) = path.nearest_from(st.span[0] - ON_LINE, c)?;
            let q = path.point(u);
            if u > st.span[1] + ON_LINE || !(off <= ON_LINE || bears(&on, q)) {
                return None;
            }
            let w = path.way(u);
            let dir = if w[0] * n[1] - w[1] * n[0] >= 0.0 { 1.0 } else { -1.0 };
            // (against a one-way street: a car put there would face its traffic)
            (dir > 0.0 || !on.road().oneway).then_some((on, dir))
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

    /// Whether the course fits the ground: every line across its street, as `street` finds it
    /// (`Street`); `near`: only the line whose middle lies within `ON_LINE` of this point,
    /// where the rest has no ground yet.
    /// `Err` is the first that does not fit, at its field.
    pub fn fits(&self, street: Street, near: Option<[f64; 2]>) -> Result<(), FileError> {
        for f in &self.fits {
            let at = middle(&f.line);
            if near.is_some_and(|p| (p[0] - at[0]).hypot(p[1] - at[1]) > ON_LINE) {
                continue;
            }
            let (m, fits) = lies_on(street, Some(f.way), &f.line);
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

/// The other carriageway, where the middle `q` of a line of the race lies between the two of a divided main road, `on`
/// one of them: a one-way main road, and across the line from it another of the same name, one way against it.
/// (Such a line is painted across both.)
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
    pub fn hex(self) -> String {
        format!("{:08x}", (self.0 ^ (self.0 >> 32)) as u32)
    }
}

/// A race's course for the timer (`courses::Course`): the start line, a line per split
/// and the finish line, one way (the finish either way).
pub fn course(r: &Resolved) -> crate::courses::Course {
    use crate::courses::{Course, Lie, Start, Step};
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
        place: r.place,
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

/// The races on the ground open now (`for_world`); none on the lot.
pub fn here(sim: &crate::sim::Sim) -> Vec<Arc<Resolved>> {
    sim.world.as_ref().map_or(Vec::new(), |w| for_world(w))
}

/// The region of a world of bricks that holds the race `l` whole: a brick under its start box and
/// under every line of it, so that a run started there can be finished. The `open` region before
/// the others. (Its route is not asked for: the bricks may not be read yet.)
pub fn region_of(areas: &[AreaFrame], open: &str, l: &Loaded) -> Option<String> {
    let mut areas: Vec<_> = areas.iter().collect();
    areas.sort_by_key(|a| a.name != open);
    areas.into_iter().find(|a| has(a, l)).map(|a| a.name.clone())
}

fn has(a: &AreaFrame, l: &Loaded) -> bool {
    let on = |p: [f64; 2]| a.holds(m7_scene::s2cell::xyz_of_latlon(p[0], p[1])).is_some();
    if !on(l.race.box_at.at) {
        return false;
    }
    let whole = l.race.lines().all(|c| on(c.spot.at));
    if !whole {
        // (asked again and again: said once for each race and region)
        static SAID: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
        let this = (l.race.id.clone(), a.name.clone());
        let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if !said.contains(&this) {
            bevy::log::warn!("the race {} is not offered: the bricks of {} hold its start box and not all of its lines", this.0, this.1);
            said.push(this);
        }
    }
    whole
}

/// `region_of` in the world `w`.
pub fn region(w: &World, l: &Loaded) -> Option<String> {
    region_of(&w.areas, &w.area, l)
}

/// The start box of the race `l` in the open region of `w`, where that holds the race.
pub fn box_in(w: &World, l: &Loaded) -> Option<([f64; 2], f64)> {
    (region(w, l)? == w.area).then(|| local(&w.frame, &l.race.box_at))
}

/// The races found on a region of a set of bricks, and the reading of the files they were found for.
struct Found {
    root: PathBuf,
    area: String,
    races: Races,
    runs: Vec<Arc<Resolved>>,
}

/// So many regions' races are kept found (a choice: those gone back and forth between).
const KEPT: usize = 8;

static FOUND: Mutex<Vec<Found>> = Mutex::new(Vec::new());

/// How many times a download's races have been found (`for_world`): the timer builds its courses
/// again when it moves.
static TIMES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn times_found() -> u64 {
    TIMES.load(std::sync::atomic::Ordering::Relaxed)
}

/// The races whose region is the one open in `w`, on its ground: found once, from the files and the
/// bricks' map. One that cannot be found is said in the log, once, and no part of the game has it.
/// Of bricks that come over the network the races are found beside the game: until then only those found
/// before are here, and then `times_found` moves. A race whose file is as it was is not looked for again when
/// another's changes.
pub fn for_world(w: &World) -> Vec<Arc<Resolved>> {
    let races = crate::races::races();
    let same = |f: &Found| f.root == w.root && f.area == w.area && Arc::ptr_eq(&f.races, &races);
    if let Some(f) = FOUND.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|f| same(f)) {
        return f.runs.clone();
    }
    let before = found_before(w, &races);
    #[cfg(not(target_arch = "wasm32"))]
    let known: Vec<Arc<Resolved>> = before.iter().filter_map(|b| b.1.clone()).collect();
    let (root, areas, area) = (w.root.clone(), w.areas.to_vec(), w.area.clone());
    // (bricks on this machine that cannot be read are not read again at every frame: a race that needs them is not there)
    let fetched = crate::world_fetch::is_fetched(&w.root);
    #[cfg(not(target_arch = "wasm32"))]
    let all_known = races.iter().all(|l| before.iter().any(|b| Arc::ptr_eq(&b.0, l)));
    let find = move || {
        let runs = find_all(&root, &areas, &area, &races, &before, fetched)?;
        let mut all = FOUND.lock().unwrap_or_else(|e| e.into_inner());
        // (found meanwhile by another who asked: those are the ones there are)
        if let Some(f) = all.iter().find(|f| f.root == root && f.area == area && Arc::ptr_eq(&f.races, &races)) {
            return Ok(f.runs.clone());
        }
        all.push(Found { root, area, races, runs: runs.clone() });
        if all.len() > KEPT {
            all.remove(0);
        }
        Ok::<_, String>(runs)
    };
    #[cfg(not(target_arch = "wasm32"))]
    if fetched && !all_known {
        find_beside(w, find);
        return known;
    }
    find().unwrap_or_else(|e| {
        bevy::log::warn!("no race on this ground: {e}");
        Vec::new()
    })
}

/// Those of `races` that were looked for in the region open in `w` before, with what was found (None: not
/// offered there).
fn found_before(w: &World, races: &Races) -> Vec<(Arc<Loaded>, Option<Arc<Resolved>>)> {
    let all = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    let here = || all.iter().rev().filter(|f| f.root == w.root && f.area == w.area);
    let look = |l: &Arc<Loaded>| {
        let f = here().find(|f| f.races.iter().any(|r| Arc::ptr_eq(r, l)))?;
        Some((l.clone(), f.runs.iter().find(|r| r.place == l.place).cloned()))
    };
    races.iter().filter_map(look).collect()
}

/// Runs `find` for the region open in `w` on a thread of its own, one at a time for a region; after a
/// failure (no network) it may be asked for again half a minute later (a choice).
#[cfg(not(target_arch = "wasm32"))]
fn find_beside(w: &World, find: impl FnOnce() -> Result<Vec<Arc<Resolved>>, String> + Send + 'static) {
    static BUSY: Mutex<Vec<(PathBuf, String)>> = Mutex::new(Vec::new());
    let this = (w.root.clone(), w.area.clone());
    let mut busy = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    if busy.contains(&this) {
        return;
    }
    busy.push(this.clone());
    std::thread::spawn(move || {
        if let Err(e) = find() {
            bevy::log::warn!("the races on this ground are not found yet: {e}");
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
        BUSY.lock().unwrap_or_else(|e| e.into_inner()).retain(|b| *b != this);
        TIMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    });
}

/// The races of the region `open`, found. Bricks that cannot be read: `fetched`, all are asked for again later; on this machine, the race that
/// needs them is not there, and the others are.
fn find_all(root: &File, areas: &[AreaFrame], open: &str, races: &Races, before: &[(Arc<Loaded>, Option<Arc<Resolved>>)], fetched: bool) -> Result<Vec<Arc<Resolved>>, String> {
    let mut out = Vec::new();
    for l in races.iter() {
        if let Some((_, r)) = before.iter().find(|b| Arc::ptr_eq(&b.0, l)) {
            out.extend(r.clone());
            continue;
        }
        if region_of(areas, open, l).as_deref() != Some(open) {
            continue;
        }
        let found = match find(root, open, l) {
            Err(e) if fetched => return Err(e),
            Err(e) => Err(e),
            Ok(r) => r.map_err(|e| e.to_string()),
        };
        match found {
            Ok(r) => {
                bevy::log::info!("race {}: {}", l.race.id, r.describe());
                out.push(Arc::new(r));
            }
            Err(e) => bevy::log::warn!("the race {} is not offered on this ground: {e}", l.race.id),
        }
    }
    Ok(out)
}

/// How far round a race's lines its streets are looked for [m]: first near by, then farther out for a
/// road that goes a long way round between two lines (choices).
const ROUND: [f64; 2] = [3_000.0, 12_000.0];

/// The race `l` on the bricks of `area` at `root`: `Err` where they cannot be read, else the course,
/// or why its file gives none there.
fn find(root: &File, area: &str, l: &Loaded) -> Result<Result<Resolved, FileError>, String> {
    let bricks = crate::world_bricks::area(root, area).ok_or_else(|| format!("no bricks of {area}"))?;
    let at: Vec<[f64; 2]> = l.race.lines().map(|c| local(&bricks.frame, &c.spot).0).collect();
    let ways: HashSet<u64> = l.race.ways.iter().chain(l.race.ways_in.iter().flat_map(|w| &w.ways)).copied().collect();
    let mut out = None;
    for by in ROUND {
        let mut streets = Streets::default();
        bricks.two.maps_in(m7_scene::world::grow(bounds(&at), by), |m| streets.add(m, &ways))?;
        // (its identity is the region a time is driven on)
        let r = place(&bricks.frame, l, &streets, format!("bricks {area}"));
        if r.is_ok() {
            return Ok(r);
        }
        out.get_or_insert(r);
    }
    Ok(out.expect("looked for once"))
}

/// Whether the race `l`, as read again, can be driven on the ground open in `w`: `Err` says why not.
/// (Not asked of another region, nor of bricks that come over the network.)
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (`--watch-challenges` is native)
pub fn check(w: &World, l: &Loaded) -> Result<(), String> {
    if crate::world_fetch::is_fetched(&w.root) || region(w, l).as_ref() != Some(&w.area) {
        return Ok(());
    }
    find(&w.root, &w.area, l)?.map(|_| ()).map_err(|e| e.to_string())
}

/// A line's middle is this near the point asked for [m] (`Resolved::fits`), and a car beside a street
/// this near the course's line (a choice: past what the smoothing moves a corner, short of a
/// neighbouring street).
const ON_LINE: f64 = 1.0;

/// A line's heading is no further off its street's than this [cosine] (a choice: 60 degrees; a line that lies
/// along its street is never crossed).
const ACROSS: f64 = 0.5;

/// A point and a bearing in the metres of `f`: (x, z), and the yaw (`[cos, -sin]` forward).
pub fn local(f: &m7_scene::s2frame::S2Frame, s: &crate::race_file::Spot) -> ([f64; 2], f64) {
    let g = m7_scene::geo::Georef::World(*f);
    let to = |lat: f64, lon: f64| g.latlon_to_local(lat, lon);
    (to(s.at[0], s.at[1]), crate::challenge_file::bearing_yaw(&to, s.at[0], s.at[1], s.deg))
}

/// The race `l` in the metres of the ground whose frame is `f`, driven along `streets` (the map's, those
/// its file names among them), `scene` the ground's identity.
pub fn place(f: &m7_scene::s2frame::S2Frame, l: &Loaded, streets: &Streets, scene: String) -> Result<Resolved, FileError> {
    let r = &l.race;
    let at = crate::data_file::Reader { file: &l.file, text: &l.text };
    let field = crate::race_file::Race::field_of;
    let point = |p: [f64; 2]| local(f, &crate::race_file::Spot { at: p, deg: 0.0 }).0;

    // The lines: each its middle, the way it is crossed, and its two ends, left first.
    let mut stops = Vec::new();
    let mut lines = Vec::new();
    for c in r.lines() {
        let (m, yaw) = local(f, &c.spot);
        let dir = [yaw.cos(), -yaw.sin()];
        let off = |d: f64| [m[0] - d * dir[1], m[1] + d * dir[0]];
        stops.push(Stop { at: m, dir, either: c.either_way });
        let posts = c.posts.map(|[left, right]| [off(-left), off(right)]);
        lines.push(([off(-0.5 * c.width), off(0.5 * c.width)], posts));
    }

    // The route from line to line, and the other ways from the last split to the finish.
    let no = |f: String| move |e: race_route::NoRoute| at.at(&f, e.what);
    let own = race_route::find(&streets.of(&r.ways), &stops).map_err(|e| at.at(&field(e.stop), e.what))?;
    if let Some(k) = own.stops.windows(2).position(|w| w[1] - w[0] < ON_LINE) {
        return Err(at.at(&field(k + 1), "it lies on the line before it".into()));
    }
    for (k, (c, u)) in r.lines().zip(&own.stops).enumerate() {
        let i = own.at.partition_point(|a| *a < u - 1e-9);
        let q = own.pts[i];
        let d = (q[0] - stops[k].at[0]).hypot(q[1] - stops[k].at[1]);
        if d >= 0.5 * c.width {
            return Err(at.at(&field(k), format!("its street is {d:.1} m from the middle of the line, which reaches {:.1} m to each side", 0.5 * c.width)));
        }
        // (the street over the line's middle, or the piece that ends there)
        let over = |i: usize| {
            let (a, b) = (own.pts.get(i.checked_sub(1)?)?, own.pts.get(i)?);
            let d = [b[0] - a[0], b[1] - a[1]];
            Some((d[0] * stops[k].dir[0] + d[1] * stops[k].dir[1]).abs() / d[0].hypot(d[1]))
        };
        let across = over(i).into_iter().chain(over(i + 1)).fold(0.0, f64::max);
        if across < ACROSS {
            return Err(at.at(&field(k), "its heading is not the street's: the line lies along it, not across it".into()));
        }
    }
    let n = stops.len();
    let (split, end) = (own.stops[n - 2], own.stops[n - 1]);
    let others = r.ways_in.iter().enumerate().map(|(k, w)| {
        let way = race_route::find(&streets.of(&w.ways), &stops[n - 2..]).map_err(no(format!("ways_in[{k}].ways")))?;
        let parts = own.parts_from(split, &way);
        if way.stops[1] - parts.1 < ON_LINE {
            return Err(at.at(&format!("ways_in[{k}].ways"), "they lead to the finish the race's own way".into()));
        }
        Ok((w, way, parts))
    });
    let others: Vec<_> = others.collect::<Result<_, FileError>>()?;

    // It laid whole, and cut where the last of the others leaves it (with none: between the last split
    // and the finish).
    let laid = own.laid(0.0);
    let main = Path::new(laid.pts.clone());
    let along = |u: f64| laid_at(&main, &laid.found_at, u);
    let fork = along(others.iter().map(|o| o.2 .0).reduce(f64::max).unwrap_or(0.5 * (split + end)));
    let mut driven = Vec::new();
    for (way, span) in own.stretches() {
        let [a, b] = span.map(along);
        for (of, from, to, off) in [(Of::Route, a, b.min(fork), 0.0), (Of::WayIn(0), a.max(fork), b, fork)] {
            if from < to {
                driven.push(Driven { way, of, span: [from - off, to - off], bounds: bounds(&main.part(from, to)) });
            }
        }
    }
    let mut ins = vec![WayIn { name: r.steps[n - 2].name.clone(), path: Path::new(main.part(fork, main.len())), from: fork }];
    for (k, (w, way, (u, v))) in others.iter().enumerate() {
        let mut laid = way.laid(*v);
        let from = along(*u);
        if let (Some(p), Some(q)) = (laid.pts.first_mut(), main.spot(from)) {
            *p = q;
        }
        let path = Path::new(laid.pts.clone());
        for (street, [a, b]) in way.stretches() {
            let [a, b] = [a, b].map(|u| laid_at(&path, &laid.found_at, u));
            if a < b {
                driven.push(Driven { way: street, of: Of::WayIn(k + 1), span: [a, b], bounds: bounds(&path.part(a, b)) });
            }
        }
        ins.push(WayIn { name: w.name.clone(), path, from });
    }

    let way_at = |u: f64| own.ways[own.at.partition_point(|a| *a < u - 1e-9).clamp(1, own.ways.len()) - 1];
    let line_ways: Vec<u64> = own.stops.iter().map(|u| way_at(*u)).collect();
    let fits = (0..n).map(|k| Fit { way: line_ways[k], line: lines[k].0, refused: at.at(&field(k), String::new()) }).collect();
    let towns = r.towns.iter().map(|t| {
        let end = |p: Option<[f64; 2]>, open: f64| p.and_then(|p| main.nearest(point(p))).map_or(open, |n| n.0);
        (t.name.clone(), [end(t.from, f64::NEG_INFINITY), end(t.to, f64::INFINITY)], t.reach)
    });
    let box_at = local(f, &r.box_at);
    let climb = Path::new(vec![box_at.0, main.pts[0]]);
    let named = |k: usize| Point { name: r.steps[k].name.clone(), m: along(own.stops[k + 1]) };
    Ok(Resolved {
        place: l.place,
        runs_key: r.runs_key().into(),
        start: Point { name: r.start.clone(), m: 0.0 },
        splits: (0..n - 2).map(named).collect(),
        finish: named(n - 2),
        at_line: climb.len(),
        climb,
        route: Path::new(main.part(0.0, fork)),
        ins,
        streets: driven,
        fits,
        towns: towns.collect(),
        start_line: lines[0].0,
        split_lines: lines[1..n - 1].iter().map(|l| l.0).collect(),
        finish_line: lines[n - 1].0,
        line_ways,
        box_at,
        board: r.board.map(point),
        posts: [lines[0].1, lines[n - 1].1],
        hints: r.cones.iter().map(|c| point(*c)).collect(),
        finish_either_way: r.steps[n - 2].cross.either_way,
        version: r.version.clone(),
        scene,
    })
}

/// Along the line `p` as laid, where the route as found is at `u` [m] (`race_route::Laid`).
fn laid_at(p: &Path, found_at: &[f64], u: f64) -> f64 {
    let i = found_at.partition_point(|&a| a <= u).clamp(1, found_at.len() - 1);
    let (a, b) = (found_at[i - 1], found_at[i]);
    p.at[i - 1] + ((u - a) / (b - a).max(1e-9)).clamp(0.0, 1.0) * (p.at[i] - p.at[i - 1])
}

pub fn bounds(pts: &[[f64; 2]]) -> [f64; 4] {
    let none = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
    pts.iter().fold(none, |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])])
}

/// The race `id` of the game's own on a made-up ground, for tests with no bricks: straight streets from
/// line to line, and to the finish another way in for each its file has.
#[cfg(test)]
pub(crate) fn made(id: &str) -> Resolved {
    use m7_scene::geo::Tangent;
    let l = crate::races::races().iter().find(|l| l.race.id == id).cloned().expect("the game's race");
    let mut race = l.race.clone();
    let [lat, lon] = race.box_at.at;
    let f = m7_scene::s2frame::S2Frame::of(&Tangent::new(lat, lon));
    let mut pts = Vec::new();
    for c in race.lines() {
        let (p, yaw) = local(&f, &c.spot);
        // (over each line its own way)
        pts.extend([-50.0, 0.0, 50.0].map(|u| [p[0] + u * yaw.cos(), p[1] - u * yaw.sin()]));
    }
    let n = pts.len();
    let (leave, meet) = (pts[n - 4], pts[n - 3]);
    // (they leave the route 50 m past the last split and come back to it 50 m before the finish)
    let mut all: Vec<(u64, Vec<[f64; 2]>)> = vec![(1, pts[..n - 3].to_vec()), (2, vec![leave, meet]), (3, pts[n - 3..].to_vec())];
    for (k, w) in race.ways_in.iter_mut().enumerate() {
        let way = 4 + k as u64;
        let to = [meet[0] - leave[0], meet[1] - leave[1]];
        let by = 0.4 / (1.0 + k as f64);
        let mid = [leave[0] + 0.5 * to[0] - by * to[1], leave[1] + 0.5 * to[1] + by * to[0]];
        all.push((way, vec![leave, mid, meet]));
        w.ways = vec![1, way, 3];
    }
    race.ways = vec![1, 2, 3];
    let all: Vec<_> = all.iter().map(|(n, p)| (*n, p.as_slice(), false)).collect();
    let l = Loaded { place: l.place, file: l.file.clone(), text: l.text.clone(), race };
    place(&f, &l, &Streets::made(&all), "made up".into()).expect("the race on made-up streets")
}
