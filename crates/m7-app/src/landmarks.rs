//! The landmarks of one region of a set of bricks: what its text files say stands there (`overrides::Places`), in
//! the region's own metres, and which bricks that reaches
//! (docs/superpowers/plans/2026-12-29-landmarks-in-the-world.md). Working it out reads nothing: a model is asked
//! for when a brick it can reach is joined, and so is what goes of the map for it.
//!
//! - **What goes** ([`Region::gone`]): a file of the map's part names no landmark, and none names it. What links
//!   them is where they lie alone, so a house or a wall goes only for a solid shape that is there: where the model
//!   does not read, or the part has no shape a car hits, the map's thing stays, also with another landmark near by
//!   ([`Region::stands_for`]).
//! - **What is kept clear** ([`Region::clear`]): the outlines of the shapes, and a place's own plan. The lidar saw
//!   what stands there, and the map's outline that told it from a wood is gone.
//! - **No open house stands in one** ([`Region::shapes`]): the open ground's houses know no landmark either, so the game
//!   leaves out those a landmark that is there stands on (`join::left_open`).

use crate::landmark_models::{Landmark, LandmarkPart, REACH};
use crate::layout::Obstacle;
use crate::overrides::Places;
use crate::placed::{obstacles, over_ground, stand, Stand};
use m7_osm_format::Brick;
use m7_scene::join;
use m7_scene::overrides::Part;
use m7_scene::placed::{self, Seat};
use m7_scene::s2cell::{xyz_of_latlon, Cell};
use m7_scene::s2frame::S2Frame;
use m7_scene::taken::{Taken, What};
use m7_scene::world::grow;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

type P2 = [f64; 2];

/// How far from the landmark's solid shapes what goes for it may lie [m]: a building's point, and every point of a
/// wall's line, or a long one that touches a landmark at its end would take walls far from it. (Our choice. The
/// drafts of the castle's lie up to 14.6 m off, as the map draws its summit some 13 m from where the lidar has it.)
const LINK: f64 = 20.0;
/// The steps a line is looked at in [m].
const STEP: f64 = 0.5;
/// How far from what goes the bricks are that may hold it [m]: a house is in the one that holds its middle.
/// (Our choice: more than half of any house.)
const ROUND: f64 = 100.0;

/// A part as a place's file tells of it.
pub(crate) struct Told {
    /// The file's name in the set and the place's label, for the log.
    pub name: String,
    pub part: placed::Part,
    /// Its model: of which part of the overrides, and its key.
    pub model: (Part, String),
    /// Where it stands, its foot at height 0: what a brick knows of it before the ground is there.
    pub at: Stand,
    /// The brick that holds its foot: that one seats it.
    pub home: Cell,
    /// Its place's plan, where the place has this part alone: of several no plan says which of them it is.
    plan: Vec<P2>,
    /// Which of the region's plans is its place's, however many parts that has.
    place: Option<usize>,
}

impl Told {
    pub fn foot(&self) -> P2 {
        [self.at.foot[0], self.at.foot[2]]
    }

    fn name(&self) -> String {
        format!("{}, {}", self.name, self.part.node)
    }

    /// How far a place is from the part: from its solid shapes and its place's plan, or from its foot where it has neither.
    fn far(&self, p: P2, solids: &[Vec<P2>]) -> f64 {
        let near = solids.iter().chain((!self.plan.is_empty()).then_some(&self.plan)).map(|r| off(p, r)).fold(f64::INFINITY, f64::min);
        if near.is_finite() { near } else { dist(p, self.foot()) }
    }
}

/// A part with its model.
pub(crate) struct Planned {
    /// Its number among the region's (`Region::told`).
    pub told: usize,
    pub model: Arc<Landmark>,
    /// Its number in the model.
    pub part: usize,
    /// The outlines of its solid shapes, seen from above.
    pub solids: Vec<Vec<P2>>,
}

/// A part on the joined ground.
pub(crate) struct Standing {
    /// For the log.
    pub name: String,
    pub plan: Arc<Planned>,
    pub at: Stand,
    /// What a car hits of it there.
    pub obstacles: Vec<Obstacle>,
}

impl Standing {
    pub fn part(&self) -> &LandmarkPart {
        self.plan.part()
    }
}

impl Planned {
    pub fn part(&self) -> &LandmarkPart {
        &self.model.parts[self.part]
    }
}

/// The chunk that a part comes and goes with, by its foot: near by it is drawn while that one is shown, and from far with
/// that one's patch of the middle view, which is left out while it is. So it is drawn once.
pub(crate) fn chunk_of(frame: &S2Frame, at: &Stand) -> Cell {
    frame.cell(at.foot[0], at.foot[2], crate::world_bricks::CHUNK_LEVEL)
}

/// What goes of a brick's map.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Gone {
    pub houses: BTreeSet<u64>,
    pub walls: Vec<(Vec<P2>, f64)>,
}

impl Gone {
    pub fn is_empty(&self) -> bool {
        self.houses.is_empty() && self.walls.is_empty()
    }
}

/// What goes, as a file tells of it, with its places in the frame.
struct Selector {
    /// For the log.
    name: String,
    what: What,
    pts: Vec<P2>,
    /// Whether it lies in the region's own cell. The region beside it looks for it too, for its bricks at the side, but
    /// among its own maps alone: what it does not find is not said there.
    own: bool,
    /// What it takes, once it was looked for.
    found: Mutex<Option<Gone>>,
}

pub(crate) struct Region {
    places: Arc<Places>,
    frame: S2Frame,
    pub told: Vec<Told>,
    /// Those whose foot has no ground in the set: they never stand.
    lost: Vec<Told>,
    planned: Vec<Mutex<Option<Option<Arc<Planned>>>>>,
    plans: Vec<Vec<P2>>,
    goes: Vec<Selector>,
}

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// How far a place is from an outline (0: in it).
pub(crate) fn off(p: P2, ring: &[P2]) -> f64 {
    let sides = || (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()]));
    let crossed = |(a, b): &(P2, P2)| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
    if sides().filter(crossed).count() % 2 == 1 {
        return 0.0;
    }
    let to = |(a, b): (P2, P2)| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let t = ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(f64::MIN_POSITIVE);
        let t = t.clamp(0.0, 1.0);
        dist(p, [a[0] + t * d[0], a[1] + t * d[1]])
    };
    sides().map(to).fold(f64::INFINITY, f64::min)
}

/// Whether two convex outlines meet.
pub(crate) fn meet(a: &[P2], b: &[P2]) -> bool {
    let apart = |ring: &[P2]| {
        (0..ring.len()).any(|i| {
            let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
            let n = [q[1] - p[1], p[0] - q[0]];
            let span = |r: &[P2]| r.iter().map(|v| v[0] * n[0] + v[1] * n[1]).fold((f64::INFINITY, f64::NEG_INFINITY), |s, x| (s.0.min(x), s.1.max(x)));
            let (s, t) = (span(a), span(b));
            s.1 < t.0 || t.1 < s.0
        })
    };
    !(apart(a) || apart(b))
}

/// The box round points [x0, x1, z0, z1].
pub(crate) fn bounds(p: &[P2]) -> [f64; 4] {
    p.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])])
}

/// How far apart two boxes are.
fn between(a: [f64; 4], b: [f64; 4]) -> f64 {
    let gap = |lo: f64, hi: f64, lo2: f64, hi2: f64| (lo2 - hi).max(lo - hi2).max(0.0);
    gap(a[0], a[1], b[0], b[1]).hypot(gap(a[2], a[3], b[2], b[3]))
}

/// A line's places every `STEP`.
fn walk(line: &[P2]) -> Vec<P2> {
    let mut out: Vec<P2> = line.first().copied().into_iter().collect();
    for w in line.windows(2) {
        let n = (dist(w[0], w[1]) / STEP).ceil().max(1.0) as usize;
        out.extend((1..=n).map(|k| [0, 1].map(|d| w[0][d] + (w[1][d] - w[0][d]) * k as f64 / n as f64)));
    }
    out
}

impl Region {
    /// What `places` say of the region of level-5 cell `home`, in its frame. (And of the cells beside it: a brick at
    /// its side has what stands over the line.) `grounded`: whether a brick of the region has ground. A part whose foot
    /// lies in one without is left out, or a house of the brick beside it would go for a landmark that never stands. (Of
    /// the bricks of the cells beside it nothing is known here: they are taken to have ground.)
    pub fn of(home: Cell, frame: S2Frame, places: Arc<Places>, grounded: &dyn Fn(Cell) -> bool) -> Region {
        let near: Vec<Cell> = home.neighbours().into_iter().flatten().chain([home]).collect();
        let here = |p: &P2| near.contains(&Cell::of_latlon(p[0], p[1], home.level));
        let local = |p: &P2| frame.local_of(xyz_of_latlon(p[0], p[1]));
        let (mut told, mut lost, mut plans, mut goes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (file, (of, f)) in &places.files {
            for p in &f.places {
                let name = format!("{file}: {}", p.label);
                let plan: Vec<P2> = if p.plan.iter().all(here) { p.plan.iter().map(local).collect() } else { Vec::new() };
                let place = (!plan.is_empty()).then_some(plans.len());
                plans.extend(place.map(|_| plan.clone()));
                for part in p.parts.iter().filter(|q| here(&q.at)) {
                    let brick = Cell::of_latlon(part.at[0], part.at[1], crate::world_bricks::BRICK_LEVEL);
                    let level = placed::Part { seat: Seat::Height(0.0), ..part.clone() };
                    let plan = if p.parts.len() == 1 { plan.clone() } else { Vec::new() };
                    let one = Told { name: name.clone(), part: part.clone(), model: (*of, p.model.clone()), at: stand(&frame, &level, &|_| 0.0), home: brick, plan, place };
                    if brick.parent(home.level) == home && !grounded(brick) {
                        bevy::log::warn!("{}: no ground of the set there: left out, and what it would stand for stays", one.name());
                        lost.push(one);
                    } else {
                        told.push(one);
                    }
                }
            }
        }
        for (file, all) in &places.taken {
            for t in all {
                let pts: &[P2] = match &t.what {
                    What::Building(p) => std::slice::from_ref(p),
                    What::Wall { line, .. } => line,
                };
                if pts.iter().all(here) {
                    goes.push(Selector { name: format!("{file}: {}", Taken::name(t)), what: t.what.clone(), pts: pts.iter().map(local).collect(), own: pts.iter().any(|p| Cell::of_latlon(p[0], p[1], home.level) == home), found: Mutex::default() });
                }
            }
        }
        let planned = told.iter().map(|_| Mutex::default()).collect();
        Region { places, frame, told, lost, planned, plans, goes }
    }

    /// Part `i` with its model; None where the model is not there, has a fault or lacks the part, which is said once.
    fn plan(&self, i: usize) -> Result<Option<Arc<Planned>>, String> {
        let mut slot = self.planned[i].lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = &*slot {
            return Ok(p.clone());
        }
        let t = &self.told[i];
        let made = self.places.model(t.model.0, &t.model.1)?.and_then(|model| {
            let Some(part) = model.parts.iter().position(|p| p.name == t.part.node) else {
                bevy::log::warn!("{}: \"{}\" is no part of the model {}: left out", t.name, t.part.node, t.model.1);
                return None;
            };
            let flat = |s: &crate::landmark_models::Solid| s.outline.iter().map(|p| t.at.seen(*p)).collect();
            let solids = model.parts[part].solids.iter().map(flat).collect();
            Some(Arc::new(Planned { told: i, part, solids, model }))
        });
        *slot = Some(made.clone());
        Ok(made)
    }

    /// The parts whose reach comes within `by` [m] of a box, each with its model.
    fn within(&self, b: [f64; 4], by: f64) -> Result<Vec<Arc<Planned>>, String> {
        let near = |i: &usize| between(b, bounds(&[self.told[*i].foot()])) <= REACH + by;
        (0..self.told.len()).filter(near).filter_map(|i| self.plan(i).transpose()).collect()
    }

    /// The parts that can reach brick `c` or its margin.
    pub fn near(&self, c: Cell) -> Result<Vec<Arc<Planned>>, String> {
        self.within(self.frame.bbox(c), join::MARGIN)
    }

    /// The parts whose foot lies in brick `b`, on its ground (`ground`: its height at a place). That brick alone seats
    /// them: a part may reach further than a brick knows its neighbour's ground.
    pub fn stood(&self, b: Cell, ground: &dyn Fn(P2) -> f64) -> Result<Vec<Arc<Standing>>, String> {
        let known = join::known(b);
        let one = |p: Arc<Planned>| {
            let t = &self.told[p.told];
            let at = stand(&self.frame, &t.part, ground);
            let hit = obstacles(&p.model.parts[p.part], &at);
            let all = hit.len();
            let obstacles = over_ground(hit, &|p| known(p).then(|| ground(p)));
            let name = t.name();
            bevy::log::info!("{name}: stands at {:.1} m, {} obstacles ({} under the ground)", at.foot[1], obstacles.len(), all - obstacles.len());
            Arc::new(Standing { name, at, obstacles, plan: p })
        };
        Ok(self.near(b)?.into_iter().filter(|p| self.told[p.told].home == b).map(one).collect())
    }

    /// The parts that are seen from far and can reach brick `c` or its margin.
    pub fn from_far(&self, c: Cell) -> Result<Vec<Arc<Planned>>, String> {
        let far = |p: &Arc<Planned>| self.told[p.told].part.shown == placed::Shown::Always;
        Ok(self.near(c)?.into_iter().filter(far).collect())
    }

    /// A part with its foot on this ground.
    pub fn on(&self, p: &Planned, ground: &dyn Fn(P2) -> f64) -> Stand {
        stand(&self.frame, &self.told[p.told].part, ground)
    }

    /// The outlines kept clear of trees in and round brick `c` (`join::Records::clear`).
    pub fn clear(&self, c: Cell) -> Result<Vec<Vec<P2>>, String> {
        let b = grow(self.frame.bbox(c), join::MARGIN);
        let of = |p: &Vec<P2>| between(b, bounds(p)) == 0.0;
        let solids = self.near(c)?.into_iter().flat_map(|p| p.solids.clone());
        Ok(solids.chain(self.plans.iter().cloned()).filter(of).collect())
    }

    /// The outlines of what stands in and round brick `c`: the shapes a car hits of each part, and the plan of each place
    /// that has such a part. (Of all that can reach the brick, wherever they lie: a house of it reaches over its side.)
    pub fn shapes(&self, c: Cell) -> Result<Vec<Vec<P2>>, String> {
        let there: Vec<_> = self.near(c)?.into_iter().filter(|p| !p.solids.is_empty()).collect();
        let plans: BTreeSet<usize> = there.iter().filter_map(|p| self.told[p.told].place).collect();
        Ok(there.iter().flat_map(|p| &p.solids).chain(plans.iter().map(|i| &self.plans[*i])).cloned().collect())
    }

    /// What goes of the map of brick `c`. `raw`: a brick's map as it is read.
    pub fn gone(&self, c: Cell, raw: &dyn Fn(Cell) -> Result<Arc<Brick>, String>) -> Result<Gone, String> {
        let b = self.frame.bbox(c);
        let mut out = Gone::default();
        for s in self.goes.iter().filter(|s| between(b, bounds(&s.pts)) <= ROUND) {
            let one = self.found(s, raw)?;
            out.houses.extend(one.houses);
            out.walls.extend(one.walls);
        }
        Ok(out)
    }

    /// What `s` takes, looked for the first time it is asked, and what is wrong with it said then.
    fn found(&self, s: &Selector, raw: &dyn Fn(Cell) -> Result<Arc<Brick>, String>) -> Result<Gone, String> {
        let mut slot = s.found.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(g) = &*slot {
            return Ok(g.clone());
        }
        let gone = self.look(s, raw)?.unwrap_or_else(|e| {
            if s.own {
                bevy::log::warn!("{}: {e}: the map's stays", s.name);
            }
            Gone::default()
        });
        *slot = Some(gone.clone());
        Ok(gone)
    }

    /// What `s` takes, or why it takes nothing.
    fn look(&self, s: &Selector, raw: &dyn Fn(Cell) -> Result<Arc<Brick>, String>) -> Result<Result<Gone, String>, String> {
        if let Err(e) = self.stands_for(&s.pts)? {
            return Ok(Err(e));
        }
        let cells = self.frame.cells_in(grow(bounds(&s.pts), ROUND), crate::world_bricks::BRICK_LEVEL, 500.0);
        let maps = cells.iter().map(|c| Ok((*c, raw(*c)?))).collect::<Result<Vec<_>, String>>()?;
        let maps: Vec<(Cell, &Brick)> = maps.iter().map(|m| (m.0, &*m.1)).collect();
        Ok(match &s.what {
            What::Building(_) => match join::houses_at(s.pts[0], &maps)[..] {
                [id] => Ok(Gone { houses: [id].into(), walls: Vec::new() }),
                [] => Err("no building of the map holds the point".into()),
                ref more => Err(format!("{} buildings of the map hold the point", more.len())),
            },
            What::Wall { within, .. } => {
                let walls = vec![(s.pts.clone(), *within)];
                let took: f64 = maps.iter().map(|m| join::without(m.1, &BTreeSet::new(), &walls).1[0]).sum();
                if took > 0.0 { Ok(Gone { houses: BTreeSet::new(), walls }) } else { Err("no free-standing wall of the map runs along the line".into()) }
            }
        })
    }

    /// Whether a landmark stands for what lies at a point or along a line, or why none does. At each place of the line the
    /// nearest one is asked, those that failed too, and it has to stand: another near by does not stand for what the failed
    /// one should have. One that failed has no shapes to measure from, so `Told::far` takes its place's plan, or its foot.
    /// (A landmark whose places' file did not read is not known at all.) Of two as near as each other the failed one counts.
    fn stands_for(&self, pts: &[P2]) -> Result<Result<(), String>, String> {
        let b = bounds(pts);
        let near = |t: &Told| between(b, bounds(&[t.foot()])) <= REACH + LINK;
        let (mut stand, mut failed) = (Vec::new(), Vec::new());
        for (i, t) in self.told.iter().enumerate().filter(|t| near(t.1)) {
            match self.plan(i)? {
                Some(p) if p.solids.is_empty() => failed.push((t, "has no shape that a car hits")),
                Some(p) => stand.push((t, p)),
                None => failed.push((t, "does not stand")),
            }
        }
        failed.extend(self.lost.iter().filter(|t| near(t)).map(|t| (t, "does not stand")));
        let mut furthest = 0.0;
        for p in walk(pts) {
            let nearest = stand.iter().map(|(t, q)| t.far(p, &q.solids)).fold(f64::INFINITY, f64::min);
            let first = failed.iter().map(|(t, why)| (t.far(p, &[]), t, why)).min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, t, why)) = first.filter(|f| f.0 <= LINK.min(nearest)) {
                return Ok(Err(format!("the landmark nearest to it, {}, {why}", t.name())));
            }
            let solids = stand.iter().flat_map(|s| &s.1.solids).map(|r| off(p, r));
            furthest = solids.fold(f64::INFINITY, f64::min).max(furthest);
        }
        if furthest > LINK {
            let where_ = if furthest.is_finite() { format!("it lies {furthest:.0} m from the nearest, at most {LINK}") } else { "there is none near it".into() };
            return Ok(Err(format!("no landmark that a car can hit stands for it: {where_}")));
        }
        Ok(Ok(()))
    }

    /// What nothing of the map answers to, of all the region's (a set's check asks: `M7_WORLD`).
    #[cfg(test)]
    pub fn idle(&self, raw: &dyn Fn(Cell) -> Result<Arc<Brick>, String>) -> Result<Vec<String>, String> {
        let none = |s: &&Selector| self.found(s, raw).map(|g| g.is_empty());
        self.goes.iter().map(|s| Ok((none(&s)?, s.name.clone()))).filter_map(|r: Result<_, String>| r.map(|(n, name)| n.then_some(name)).transpose()).collect()
    }
}

/// Those of the landmarks that stand on a road's paving: the road's middle line within its half width of a solid shape,
/// at a height the shape has. They stand there all the same, as told.
pub(crate) fn on_a_road<'a>(all: &'a [Arc<Standing>], scene: &m7_scene::Scene) -> Vec<&'a str> {
    let on = |s: &&Arc<Standing>| {
        let shapes = || s.plan.solids.iter().zip(&s.part().solids);
        scene.roads.iter().flat_map(|r| &r.samples).any(|q| shapes().any(|(ring, h)| (s.at.foot[1] + h.foot..=s.at.foot[1] + h.top).contains(&(q.y + 0.3)) && off(q.p, ring) < q.hw[0].min(q.hw[1])))
    };
    all.iter().filter(on).map(|s| s.name.as_str()).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::made::{cell, middle};
    use crate::overrides::tests::{mill, places};
    use m7_osm_format::{barrier, Line};
    use std::cell::RefCell;

    /// Latitude and longitude of a place `d` [m] (x, z) from the made-up brick's middle.
    pub(crate) fn latlon(d: P2) -> P2 {
        let (f, m) = (m7_open_format::frame_of(cell()), middle(cell()));
        m7_scene::s2cell::latlon_of_xyz(f.xyz(m[0] + d[0], m[1] + d[1]))
    }

    fn words(p: P2) -> String {
        format!("\"lat\": {:.7}, \"lon\": {:.7}", p[0], p[1])
    }

    /// A region with the mill (4 m square) at the brick's middle and these elements of the map's part.
    fn region(model: Option<Vec<u8>>, elements: &[String]) -> (Region, Arc<Mutex<Vec<String>>>) {
        let at = latlon([0.0, 0.0]);
        let place = format!("(drawn_from: \"a test\", places: [(label: \"a mill\", model: \"mill\", parts: [(node: \"walls\", at: ({:.7}, {:.7}), heading_deg: 0.0)])])", at[0], at[1]);
        let gone = format!("{{\"drawn_from\": \"a test\", \"elements\": [{}]}}", elements.join(","));
        let (p, faults, asked) = places(vec![(Part::Osm, "mill.json", Some(gone.into())), (Part::Open, "mill.ron", Some(place.into())), (Part::Open, "models/mill.glb", model)]);
        assert!(faults.is_empty(), "{faults:?}");
        let home = cell().parent(5);
        (Region::of(home, m7_open_format::frame_of(cell()), Arc::new(p), &|_| true), asked)
    }

    pub(crate) fn building(d: P2) -> String {
        format!("{{\"type\": \"node\", \"id\": -1, {}, \"tags\": {{\"7m:replaced\": \"building\"}}}}", words(latlon(d)))
    }

    pub(crate) fn wall(id: i32, a: P2, b: P2) -> String {
        format!("{{\"type\": \"way\", \"id\": {id}, \"geometry\": [{{{}}}, {{{}}}], \"tags\": {{\"7m:replaced\": \"wall\", \"7m:within\": \"1\"}}}}", words(latlon(a)), words(latlon(b)))
    }

    fn cm(p: &[P2]) -> Vec<[i32; 2]> {
        let m = middle(cell());
        p.iter().map(|p| [0, 1].map(|k| ((p[k] + m[k]) * 100.0).round() as i32)).collect()
    }

    /// A map with a house 10 m square round `d` and a wall 60 m long from the middle to the east.
    fn map(d: P2) -> Arc<Brick> {
        let [x, z] = d;
        let house = Line { id: 7, pts: cm(&[[x - 5.0, z - 5.0], [x - 5.0, z + 5.0], [x + 5.0, z + 5.0], [x + 5.0, z - 5.0]]), ..Default::default() };
        let wall = Line { id: 8, kind: barrier::WALL, pts: cm(&[[0.0, 0.0], [60.0, 0.0]]), ..Default::default() };
        Arc::new(Brick { houses: vec![house], barriers: vec![wall], ..Default::default() })
    }

    #[test]
    fn a_house_goes_only_for_a_landmark_that_stands() {
        let gone = |r: &Region, at: P2| r.gone(cell(), &|c| Ok(if c == cell() { map(at) } else { Arc::default() })).unwrap();
        let (r, _) = region(Some(mill()), &[building([3.0, 0.0])]);
        assert_eq!(gone(&r, [0.0, 0.0]).houses, [7].into());
        // (its walls are 2 m from the foot: 20 m more is as far as it may lie)
        assert_eq!(gone(&region(Some(mill()), &[building([21.5, 0.0])]).0, [21.5, 0.0]).houses, [7].into());
        assert!(gone(&region(Some(mill()), &[building([23.0, 0.0])]).0, [23.0, 0.0]).is_empty());
        // No building there, and no landmark: a model with a fault, one without a shape a car hits.
        assert!(gone(&region(Some(mill()), &[building([3.0, 0.0])]).0, [15.0, 0.0]).is_empty());
        let mut bare = crate::glb::read(&mill());
        bare.nodes.retain(|n| !n.name.starts_with("solid_"));
        for model in [b"no model".to_vec(), crate::glb::write(&bare)] {
            assert!(gone(&region(Some(model), &[building([3.0, 0.0])]).0, [0.0, 0.0]).is_empty());
        }
        // One that does not answer is asked for again: nothing is settled without it.
        let (r, _) = region(None, &[building([3.0, 0.0])]);
        assert!(r.gone(cell(), &|_| Ok(map([0.0, 0.0]))).unwrap_err().contains("no connection"));
    }

    /// Two landmarks, the shed at the brick's middle and the mill 16 m east of it, each 4 m square: 14 m from the middle to
    /// the mill's wall. `shed`: its model; `plan`: its place's plan; `ground`: whether its brick has any.
    fn two(shed: Option<&[u8]>, plan: &[P2], grounded: bool) -> Region {
        let part = |label: &str, key: &str, d: P2, plan: &[P2]| {
            let (at, plan) = (latlon(d), plan.iter().map(|p| latlon(*p)).map(|p| format!("({:.9}, {:.9})", p[0], p[1])).collect::<Vec<_>>());
            format!("(label: \"{label}\", model: \"{key}\", parts: [(node: \"walls\", at: ({:.9}, {:.9}), heading_deg: 0.0)], plan: [{}])", at[0], at[1], plan.join(", "))
        };
        let file = |parts: &str| Some(format!("(drawn_from: \"a test\", places: [{parts}])").into_bytes());
        let mut files = vec![
            (Part::Open, "mill.ron", file(&part("the mill", "mill", [16.0, 0.0], &[]))),
            (Part::Open, "models/mill.glb", Some(mill())),
            (Part::Ours, "shed.ron", file(&part("the shed", "shed", [0.0, 0.0], plan))),
        ];
        files.extend(shed.map(|m| (Part::Ours, "models/shed.glb", Some(m.to_vec()))));
        let mut r = Region::of(cell().parent(5), m7_open_format::frame_of(cell()), Arc::new(places(files).0), &|_| true);
        if !grounded {
            // (both stand in one brick: the shed is taken out by hand, as `Region::of` does)
            let i = r.told.iter().position(|t| t.model.1 == "shed").unwrap();
            r.lost.push(r.told.remove(i));
        }
        r
    }

    fn shed() -> Vec<u8> {
        let mut s = crate::glb::read(&mill());
        s.nodes.iter_mut().filter(|n| n.name == "mill").for_each(|n| n.name = "shed".into());
        crate::glb::write(&s)
    }

    /// Why nothing goes for a landmark at these places [m] from the brick's middle, if nothing does.
    fn why(r: &Region, pts: &[P2]) -> Option<String> {
        let m = middle(cell());
        r.stands_for(&pts.iter().map(|p| [m[0] + p[0], m[1] + p[1]]).collect::<Vec<_>>()).unwrap().err()
    }

    /// A house goes for the landmark nearest to it, and only if that one stands: another near by does not stand for it.
    #[test]
    fn a_house_goes_for_the_landmark_nearest_to_it() {
        let whole = shed();
        let mut bare = crate::glb::read(&whole);
        bare.nodes.retain(|n| !n.name.starts_with("solid_"));
        let mut other = crate::glb::read(&whole);
        other.nodes.iter_mut().filter(|n| n.name.contains("walls")).for_each(|n| n.name = n.name.replace("walls", "roof"));
        let (bare, other) = (crate::glb::write(&bare), crate::glb::write(&other));
        assert_eq!(why(&two(Some(&whole), &[], true), &[[1.0, 0.0]]), None);
        // No model, one with a fault, one without the part, one that no car hits, one without ground under it.
        for (shed, ground, says) in [(None, true, "does not stand"), (Some(&b"no model"[..]), true, "does not stand"), (Some(&other), true, "does not stand"), (Some(&bare), true, "no shape that a car hits"), (Some(&whole), false, "does not stand")] {
            let r = two(shed, &[], ground);
            let said = why(&r, &[[1.0, 0.0]]).expect("the house goes for the mill");
            assert!(said.contains("the shed, walls") && said.contains(says), "{said}");
            // What lies nearer to the mill goes for the mill.
            assert_eq!(why(&r, &[[12.0, 0.0]]), None);
        }
    }

    /// Of a part without a model its place's plan says how far it reaches, and its foot where there is none.
    #[test]
    fn a_plan_says_where_a_landmark_without_a_model_is() {
        let long = [[-2.0, -2.0], [-2.0, 2.0], [12.0, 2.0], [12.0, -2.0]];
        let at = [[11.0, 0.0]];
        assert_eq!(why(&two(None, &[], true), &at), None);
        assert!(why(&two(None, &long, true), &at).is_some());
        assert_eq!(why(&two(Some(&shed()), &long, true), &at), None);
        // Nor does a small thing that failed keep what lies in the plan of one that stands, as a table under a canopy.
        for (plan, stays) in [(&long[..], false), (&[], true)] {
            let r = two(Some(&shed()), plan, true);
            let mill = r.told.iter().position(|t| t.model.1 == "mill").unwrap();
            *r.planned[mill].lock().unwrap() = Some(None);
            assert_eq!(why(&r, &at).is_some(), stays);
        }
    }

    /// No open house stands in the plan of a place, also where it has several parts; where the model cannot be read
    /// nothing stands there.
    #[test]
    fn a_places_plan_counts_with_all_its_parts() {
        let words = |d: P2| format!("({:.9}, {:.9})", latlon(d)[0], latlon(d)[1]);
        let parts = [("walls", [0.0, 0.0]), ("barn", [30.0, 0.0])].map(|(n, d)| format!("(node: \"{n}\", at: {}, heading_deg: 0.0)", words(d))).join(", ");
        let plan = [[-10.0, -10.0], [-10.0, 10.0], [40.0, 10.0], [40.0, -10.0]].map(words).join(", ");
        let place = format!("(drawn_from: \"a test\", places: [(label: \"a mill and its barn\", model: \"mill\", parts: [{parts}], plan: [{plan}])])");
        // (the barn is a second part of the mill's model, with the same shape)
        let mut both = crate::glb::read(&mill());
        for (of, name) in [("walls", "barn"), ("solid_walls", "solid_barn")] {
            let n = both.nodes.iter().find(|n| n.name == of).unwrap().clone();
            both.nodes.push(crate::glb::Node { name: name.into(), ..n });
        }
        for (model, there) in [(crate::glb::write(&both), 1), (b"no model".to_vec(), 0)] {
            let (p, faults, _) = places(vec![(Part::Open, "mill.ron", Some(place.clone().into())), (Part::Open, "models/mill.glb", Some(model))]);
            let r = Region::of(cell().parent(5), m7_open_format::frame_of(cell()), Arc::new(p), &|_| true);
            assert!(faults.is_empty(), "{faults:?}");
            let (m, all) = (middle(cell()), r.shapes(cell()).unwrap());
            let holds = |d: P2| all.iter().filter(|s| off([m[0] + d[0], m[1] + d[1]], s) == 0.0).count();
            // (between the two: in the plan alone, and once; at each of them in its shape too)
            assert_eq!([[15.0, 0.0], [0.0, 0.0], [30.0, 0.0]].map(holds), [there, 2 * there, 2 * there]);
        }
    }

    /// A wall's line goes if at each of its places the nearest landmark stands.
    #[test]
    fn a_line_stays_for_a_landmark_that_fails_at_one_place_of_it() {
        let line = [[0.0, 0.0], [20.0, 0.0]];
        assert_eq!(why(&two(Some(&shed()), &[], true), &line), None);
        assert!(why(&two(None, &[], true), &line).is_some());
        assert_eq!(why(&two(None, &[], true), &[[10.0, 0.0], [30.0, 0.0]]), None);
    }

    #[test]
    fn an_outline_may_bend_inwards() {
        let ring = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [8.0, 10.0], [8.0, 2.0], [0.0, 2.0]];
        for ring in [ring.to_vec(), ring.into_iter().rev().collect()] {
            assert_eq!([[9.0, 9.0], [1.0, 1.0], [4.0, 5.0], [13.0, 4.0]].map(|p| off(p, &ring)), [0.0, 0.0, 3.0, 3.0]);
        }
    }

    #[test]
    fn a_line_counts_by_its_farthest_point() {
        let gone = |a: P2, b: P2| region(Some(mill()), &[wall(-1, a, b)]).0.gone(cell(), &|c| Ok(if c == cell() { map([0.0, 90.0]) } else { Arc::default() })).unwrap();
        assert_eq!(gone([0.0, 0.0], [21.5, 0.0]).walls.len(), 1);
        assert!(gone([0.0, 0.0], [60.0, 0.0]).is_empty(), "a long wall that begins at the landmark");
        assert!(gone([0.0, 9.0], [15.0, 9.0]).is_empty(), "no wall runs there");
    }

    /// Puts the mill into the set at `root`, `d` [m] (x, z) from the made-up brick's middle, turned by 30 degrees, and
    /// `elements` of the map's part.
    pub(crate) fn put_mill(root: &std::path::Path, d: P2, seat: &str, elements: &[String]) {
        put(root, d, seat, elements, &mill());
    }

    /// The mill's walls as one that runs 99 m to the east: three stretches, the middle one higher and less deep, so that at
    /// 40 and at 80 m a piece of a side lies 2 m and more under the foot and one stands over the lower tops.
    pub(crate) fn long_wall() -> Vec<u8> {
        use crate::models::tests::a_box;
        let mut s = crate::glb::read(&mill());
        let (root, kept) = (s.nodes[0].clone(), s.meshes[0].clone());
        (s.nodes, s.meshes) = (vec![root], Vec::new());
        for (name, x, y) in [("walls", [0.0, 99.0], [-2.5, 5.0]), ("solid_walls_1", [0.0, 40.0], [-2.5, 3.0]), ("solid_walls_2", [40.0, 80.0], [-2.0, 5.0]), ("solid_walls_3", [80.0, 99.0], [-2.5, 3.0])] {
            let mut mesh = kept.clone();
            (mesh.primitives[0].pos, mesh.primitives[0].nor) = a_box([x[0], y[0], -0.5], [x[1], y[1], 0.5]);
            let mut n = crate::glb::Node::new(name, Some(0));
            n.mesh = Some(s.meshes.len());
            s.meshes.push(mesh);
            s.nodes.push(n);
        }
        crate::glb::write(&s)
    }

    pub(crate) fn put(root: &std::path::Path, d: P2, seat: &str, elements: &[String], model: &[u8]) {
        let at = latlon(d);
        let place = format!("(drawn_from: \"a test\", places: [(label: \"a mill\", model: \"mill\", parts: [(node: \"walls\", at: ({:.9}, {:.9}), heading_deg: 30.0, seat: {seat})])])", at[0], at[1]);
        let open = root.join("overrides/open");
        std::fs::create_dir_all(open.join("models")).unwrap();
        std::fs::write(open.join("mill.ron"), place).unwrap();
        std::fs::write(open.join("models/mill.glb"), model).unwrap();
        if !elements.is_empty() {
            std::fs::create_dir_all(root.join("overrides/osm")).unwrap();
            std::fs::write(root.join("overrides/osm/mill.json"), format!("{{\"drawn_from\": \"a test\", \"elements\": [{}]}}", elements.join(","))).unwrap();
        }
        m7_scene::overrides::write_lists(&root.join("overrides")).unwrap();
    }

    /// The open country with its villages as a set that has the mill `d` [m] (x, z) from its middle, turned by
    /// 30 degrees, and `elements` of the map's part.
    pub(crate) fn country_with_mill(name: &str, d: P2, seat: &str, elements: &[String]) -> std::path::PathBuf {
        let (map, ground) = crate::made::country_records();
        let root = crate::world_folders::set_of(name, crate::world_folders::with_villages(map), ground);
        put_mill(&root, d, seat, elements);
        root
    }

    /// The triangles of a distant object's ground patches, by the patch, in the frame: a height is the middle number.
    fn patches(o: &m7_scene::picture::MeshObject) -> std::collections::BTreeMap<u64, Vec<[[f64; 3]; 3]>> {
        let p = &o.parts[0];
        let at = |i: usize| [0, 1, 2].map(|k| o.reference[k] + p.pos[i][k] as f64);
        p.ranges.iter().map(|r| (r.2, (r.0 as usize..(r.0 + r.1) as usize).map(|t| [0, 1, 2].map(|k| at(3 * t + k))).collect())).collect()
    }

    /// The height of the ground drawn by these triangles at a place, if it is in one (skirts, which stand upright, apart).
    pub(crate) fn drawn_at(tris: &[[[f64; 3]; 3]], p: P2) -> Option<f64> {
        tris.iter().find_map(|t| {
            let d = |a: [f64; 3], b: [f64; 3], q: P2| (b[0] - a[0]) * (q[1] - a[2]) - (b[2] - a[2]) * (q[0] - a[0]);
            let all = d(t[0], t[1], [t[2][0], t[2][2]]);
            let w = [d(t[1], t[2], p) / all, d(t[2], t[0], p) / all, d(t[0], t[1], p) / all];
            (all.abs() > 0.5 && w.iter().all(|w| *w > -1e-6)).then(|| (0..3).map(|k| w[k] * t[k][1]).sum())
        })
    }

    /// A landmark called to be seen from far is in the middle view's ground, in the patch of the chunk under its foot, on the
    /// brick's measured heights; the patches round it are on finer cells, which go over into the coarse ground beside them.
    /// The rest is the same to the bit, as all of it is without such a landmark.
    #[test]
    fn what_is_seen_from_far_stands_in_the_distant_ground() {
        use crate::world_bricks::CHUNK_LEVEL;
        use crate::world_bake::{FINE_CELL, FINE_ROUND};
        use crate::brick_pictures::Pictures;
        // (on the ridge, 40 m over the ground beside it, 22 m from where that falls)
        let d = [230.0, 400.0];
        let c = cell();
        let open = |name: &str, seat: &str| {
            let root = country_with_mill(name, d, seat, &[]);
            (Pictures::open_uncached(&root).unwrap(), root)
        };
        let (near, r0) = open("far-near", "Ground");
        assert!(near.carries_nothing(c) && near.carries(c) == Ok(0));
        assert!(near.carried(c).unwrap().is_none() && near.distant(c).unwrap() == near.distant_in(c, &None, None).unwrap());
        let (b, r1) = open("far-always", "Ground, shown: Always");
        assert!(!b.carries_nothing(c) && b.carries(c) != Ok(0));
        let carried = b.carried(c).unwrap().unwrap();
        let (all, bare) = (patches(&b.distant(c).unwrap()), patches(&b.distant_in(c, &None, None).unwrap()));
        let m = middle(c);
        let foot = [m[0] + d[0], m[1] + d[1]];
        // The part: whole, in its chunk's patch alone, its foot on the measured ground.
        let own = b.frame.cell(foot[0], foot[1], CHUNK_LEVEL).id();
        let ground = b.two.measured(c).unwrap().unwrap();
        assert!((ground.at(foot) - 70.0).abs() < 0.01);
        let [(at, s)] = &carried.parts[..] else { panic!("{} parts", carried.parts.len()) };
        assert_eq!((*at, s.corners.len()), (own, 36));
        let same = |a: &[f64; 3], b: &[f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 0.02);
        let has = |tris: &[[[f64; 3]; 3]], t: &[[f64; 3]]| tris.iter().any(|q| (0..3).all(|k| same(&q[k], &t[k])));
        for (id, tris) in &all {
            assert!(s.corners.chunks_exact(3).all(|t| has(tris, t) == (*id == own)), "in patch {id:x}");
        }
        let top = s.corners.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
        assert!((top - 79.0).abs() < 0.05, "{top}");
        // The patches: finer ones round it, of the measured heights, and no other is touched.
        let (mut nodes, mut most, mut border) = (0, 0.0f64, 0);
        for (id, tris) in &all {
            let here = Cell::from_id(*id).unwrap();
            let ring = b.frame.corners(here);
            let fine = carried.fine.contains(id);
            assert!(fine || off(foot, &ring) > FINE_ROUND, "a coarse patch {:.0} m from it", off(foot, &ring));
            if !fine {
                assert_eq!(tris, &bare[id]);
                continue;
            }
            let beside: Vec<_> = here.neighbours().into_iter().flatten().filter(|n| !carried.fine.contains(&n.id())).map(|n| b.frame.corners(n)).collect();
            let far = |p: P2| beside.iter().map(|k| off(p, k)).fold(f64::INFINITY, f64::min);
            for p in tris.iter().flatten() {
                let q = [p[0], p[2]];
                if q.iter().all(|v| (v / FINE_CELL).fract() == 0.0) && far(q) > FINE_ROUND && p[1] > 0.0 {
                    let want = ground.at(q);
                    if (p[1] - want).abs() < 0.02 {
                        nodes += 1;
                    } else {
                        // (a corner of the mill's or of a skirt's foot)
                        assert!(p[1] < want, "{:.2} for {want:.2}", p[1]);
                    }
                }
            }
            // Along the border with a coarse patch: the coarse ground's height, but for its folds.
            for k in &beside {
                for (a, e) in (0..4).map(|n| (k[n], k[(n + 1) % 4])) {
                    for n in 0..=40 {
                        let p = [0, 1].map(|j| a[j] + (e[j] - a[j]) * n as f64 / 40.0);
                        if let (true, Some(y), Some(want)) = (off(p, &ring) < 1e-3, drawn_at(tris, p), drawn_at(&bare[id], p)) {
                            most = most.max((y - want).abs());
                            border += 1;
                        }
                    }
                }
            }
        }
        println!("{} patches on finer cells, {nodes} corners on measured nodes; {border} places along the border, {most:.2} m off at the most", carried.fine.len());
        assert!(nodes > 1000 && border > 50 && most < 3.0, "{nodes}, {border}, {most}");
        [r0, r1].iter().for_each(|r| std::fs::remove_dir_all(r).unwrap());
    }

    /// Where nothing was measured the near ground is the coarser model's, and from far a landmark stands on that same ground: a
    /// foot without a height would leave nothing of it to be seen.
    #[test]
    fn a_landmark_in_a_hole_of_the_survey_is_seen_from_far() {
        use crate::brick_pictures::Pictures;
        let (c, d) = (cell(), [150.0, 90.0]);
        let m = middle(c);
        let foot = [m[0] + d[0], m[1] + d[1]];
        let (map, mut ground) = crate::made::country_records();
        // (100 m round it nothing is measured, and the coarser model lies 5 m over the ground)
        let n = &mut ground.nodes;
        for at in 0..n.v.len() {
            let p = [n.i0 + (at % n.ni) as i64, n.k0 + (at / n.ni) as i64].map(|v| v as f64 * m7_open_format::NODE);
            if dist(p, foot) < 100.0 {
                n.v[at] = m7_open_format::NONE;
            }
        }
        ground.posts.v.iter_mut().filter(|v| **v != m7_open_format::NONE).for_each(|v| *v += 500);
        let root = crate::world_folders::set_of("far-hole", crate::world_folders::with_villages(map), ground);
        put_mill(&root, d, "Ground, shown: Always", &[]);
        let b = Pictures::open_uncached(&root).unwrap();
        let near = b.full(c).unwrap().landmarks[0].at.foot[1];
        assert!((near - 35.0).abs() < 0.1, "near by it stands at {near:.2}");
        let carried = b.carried(c).unwrap().unwrap();
        let top = carried.parts[0].1.corners.iter().map(|p| p[1]).fold(f64::NAN, f64::max);
        assert!((top - near - 9.0).abs() < 0.05, "its top is at {top:.2}, and near by at {:.2}", near + 9.0);
        // (and the ground drawn under it from far is the same)
        let own = patches(&b.distant(c).unwrap()).remove(&b.frame.cell(foot[0], foot[1], crate::world_bricks::CHUNK_LEVEL).id()).unwrap();
        let there = drawn_at(&own, [foot[0] + 6.0, foot[1] + 6.0]).unwrap();
        assert!((there - near).abs() < 0.1, "the ground beside it is at {there:.2}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The brick that holds the foot has the part, on its own ground; the one beside it knows of it in plan alone.
    #[test]
    fn a_part_is_seated_by_the_brick_of_its_foot() {
        use crate::brick_pictures::Pictures;
        for (seat, name) in [("Ground", "mill-on-the-ground"), ("Height(431.5)", "mill-at-a-height")] {
            let root = country_with_mill(name, [150.0, 90.0], seat, &[]);
            let b = Pictures::open_uncached(&root).unwrap();
            let full = b.full(cell()).unwrap();
            let [mill] = &full.landmarks[..] else { panic!("{} landmarks", full.landmarks.len()) };
            let m = middle(cell());
            let p = [m[0] + 150.0, m[1] + 90.0];
            assert!(dist([mill.at.foot[0], mill.at.foot[2]], p) < 0.01);
            let ground = m7_scene::SceneTerrain::new(&full.scene).ground_at(p[0], p[1]);
            let want = if seat == "Ground" { ground } else { 431.5 };
            assert!((mill.at.foot[1] - want).abs() < 0.01, "{} for {want}", mill.at.foot[1]);
            assert_eq!(mill.obstacles.len(), 4);
            let beside = b.two.landmarks().unwrap().stood(cell().neighbours()[0].unwrap(), &|_| panic!("its ground is asked for"));
            assert!(beside.unwrap().is_empty());
            // No tree of the lidar stands on it, nor within 2 m of it.
            assert!(full.scene.trees.iter().all(|t| off([t.p[0] as f64, t.p[2] as f64], &mill.plan.solids[0]) > 2.0));
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn a_landmark_on_a_road_is_said() {
        use crate::world_bricks::Bricks;
        let (m, s) = (middle(cell()), &crate::made::country().0);
        let q = s.roads[0].samples[s.roads[0].samples.len() / 2].p;
        for (name, off, said) in [("mill-on-a-road", 0.0, 1), ("mill-by-a-road", 25.0, 0)] {
            let root = country_with_mill(name, [q[0] - m[0], q[1] - m[1] + off], "Ground", &[]);
            let full = Bricks::open_uncached(&root).unwrap().full(cell()).unwrap();
            assert_eq!((full.landmarks.len(), on_a_road(&full.landmarks, &full.scene).len()), (1, said), "{name}");
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    /// A brick that nothing of it reaches asks for no model and no map.
    #[test]
    fn a_brick_out_of_reach_asks_for_nothing() {
        let (r, asked) = region(Some(mill()), &[building([3.0, 0.0])]);
        let before = asked.lock().unwrap().len();
        let maps = RefCell::new(Vec::new());
        let raw = |c: Cell| {
            maps.borrow_mut().push(c);
            Ok(map([0.0, 0.0]))
        };
        let far = cell().neighbours()[0].unwrap();
        assert!(r.gone(far, &raw).unwrap().is_empty() && r.clear(far).unwrap().is_empty());
        assert!(maps.borrow().is_empty() && asked.lock().unwrap().len() == before);
        // (nor does any brick when the region is opened; the one it stands in asks once)
        for _ in 0..2 {
            assert_eq!(r.clear(cell()).unwrap().len(), 1);
            assert!(!r.gone(cell(), &raw).unwrap().is_empty());
        }
        assert_eq!((maps.borrow().len(), asked.lock().unwrap().len()), (1, before + 1));
        assert_eq!(r.told[0].home, cell());
    }

    /// The regions that the repository's own places stand in, each with its parts (a part beside a region's side is in
    /// both, and counted where it stands).
    fn ours() -> Vec<Region> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/overrides");
        let (places, faults) = crate::overrides::places_for(Some(&dir), std::path::Path::new("no set"));
        assert_eq!((faults, places.check()), (Vec::new(), Vec::new()));
        let places = Arc::new(places);
        let parts = places.files.values().flat_map(|f| &f.1.places).flat_map(|p| &p.parts);
        let cells: BTreeSet<Cell> = parts.map(|p| Cell::of_latlon(p.at[0], p.at[1], m7_scene::geo::FRAME_LEVEL)).collect();
        cells.into_iter().map(|c| Region::of(c, m7_open_format::frame_of(c), places.clone(), &|_| true)).collect()
    }

    /// The parts of a region that stand in it, on level ground at `y`: the model's key and the part there.
    fn on_level_ground(r: &Region, y: f64) -> Vec<(String, Arc<Standing>)> {
        let homes: BTreeSet<Cell> = r.told.iter().map(|t| t.home).filter(|h| r.frame == m7_open_format::frame_of(*h)).collect();
        let all = homes.into_iter().flat_map(|h| r.stood(h, &|_| y).unwrap());
        all.map(|s| (r.told[s.plan.told].model.1.clone(), s)).collect()
    }

    /// Every place of the repository without a brick: its model is found and has the part, it stands on its ground, and
    /// what a car hits of it is there. On level ground, so what of the castle climbs its rock is not counted right.
    #[test]
    fn the_repositorys_places_stand() {
        let mut count = std::collections::BTreeMap::<String, (usize, usize, usize)>::new();
        for r in ours() {
            for (key, s) in on_level_ground(&r, 100.0) {
                assert!(s.at.foot[1] == 100.0 && !s.plan.solids.is_empty(), "{}", s.name);
                let points = s.obstacles.iter().filter(|o| matches!(o.shape, crate::layout::Shape::Segment { a, b, .. } if a == b)).count();
                // (nothing of it that is hit lies out of the reach by which its bricks are known)
                for o in &s.obstacles {
                    let crate::layout::Shape::Segment { a, b, y, .. } = o.shape else { panic!("{}", s.name) };
                    let foot = [s.at.foot[0], s.at.foot[2]];
                    assert!(dist(a, foot) <= REACH && dist(b, foot) <= REACH && y[1] > 100.0, "{}", s.name);
                }
                let c = count.entry(key).or_default();
                *c = (c.0 + 1, c.1 + s.obstacles.len(), c.2 + points);
            }
        }
        for (key, (parts, hit, points)) in &count {
            println!("{key}: {parts} part(s), {hit} obstacles, {points} of them posts");
        }
        let of = |key: &str| count.get(key).copied().unwrap_or_default();
        assert_eq!(of("arco-castle").0, 5);
        // A table is its top, a box, and four stools, each a post as the restaurant's and the canopy's are: as thick as
        // they are drawn.
        let (tables, hit, points) = of("table");
        assert_eq!((hit, points), (8 * tables, 4 * tables));
    }

    /// What the canopy and its eight tables cost a step of the physics, a car standing among them: printed, on a quiet
    /// machine.
    #[test]
    #[ignore]
    fn what_the_tables_cost_a_step() {
        let r = ours().into_iter().find(|r| r.told.iter().any(|t| t.model.1 == "table")).unwrap();
        let all = on_level_ground(&r, 0.0);
        let (canopy, tables): (Vec<_>, Vec<_>) = all.into_iter().filter(|s| ["table", "open-canopy"].contains(&s.0.as_str())).partition(|s| s.0 == "open-canopy");
        // (beside the second table of a row)
        let at = &tables[1].1.at.foot;
        let hit = |of: &[(String, Arc<Standing>)]| of.iter().flat_map(|s| s.1.obstacles.clone()).collect::<Vec<_>>();
        for (what, hit) in [("without", Vec::new()), ("the tables", hit(&tables)), ("the tables and the canopy", [hit(&tables), hit(&canopy)].concat())] {
            crate::landmark_drive_tests::time_a_step(what, hit, [at[0] + 1.6, at[2]]);
        }
    }

    /// The made-up area in the game (`tools/test-made-up-area.sh` bakes it): with its overrides the tower stands in the
    /// place of the house it was made for, on the ground, with no tree and no parked car on it, and a car that runs into it
    /// is stopped; without them the house is there.
    #[test]
    #[ignore = "reads the made-up area's bricks: M7_MADE_UP and M7_MADE_UP_PLAIN"]
    fn a_landmark_stands_in_the_made_up_village() {
        use m7_physics::nalgebra::Vector3;
        let area = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/made-up-area/expected.json");
        let want: serde_json::Value = serde_json::from_slice(&std::fs::read(area).unwrap()).unwrap();
        let want = &want["landmark"];
        let at = [0, 1].map(|k| want["at"][k].as_f64().unwrap());
        let (side, high) = (want["side"].as_f64().unwrap(), want["high"].as_f64().unwrap());
        for (set, there) in [("M7_MADE_UP", true), ("M7_MADE_UP_PLAIN", false)] {
            let root = std::path::PathBuf::from(std::env::var(set).expect(set));
            let mut sim = crate::road_bricks_tests::in_world(&root, None);
            let w = sim.world.clone().unwrap();
            let foot = w.frame.local_of(xyz_of_latlon(at[0], at[1]));
            assert!(w.read_round(foot, &mut sim.layout), "{set}");
            let brick = w.frame.cell(foot[0], foot[1], crate::world_bricks::BRICK_LEVEL);
            let full = crate::world_bricks::of(&root, brick).unwrap().full(brick).unwrap();
            let houses = full.scene.buildings.iter().filter(|h| dist(foot, h.pts[0]) < 40.0 && off(foot, &h.pts) == 0.0).count();
            assert_eq!((full.landmarks.len(), houses), if there { (1, 0) } else { (0, 1) }, "{set}");
            if !there {
                continue;
            }
            let tower = &full.landmarks[0];
            let ground = m7_physics::Terrain::height(&*w.terrain, foot[0], foot[1]);
            assert!((tower.at.foot[1] - ground).abs() < 0.05 && tower.part().solids[0].top == high);
            let ring = &tower.plan.solids[0];
            assert!((dist(ring[0], ring[1]) - side).abs() < 0.01);
            assert!(full.scene.trees.iter().all(|t| off([t.p[0] as f64, t.p[2] as f64], ring) > 2.0));
            assert!(full.parked.iter().all(|p| !meet(&p.corners(0.0), ring)));
            // From 12 m off, at 10 m/s, from whichever side has nothing else in the way.
            let raw = crate::controls::shaping::RawInput { direct_pedals: true, direct_steer: true, ..Default::default() };
            let near = (0..8).map(|k| {
                let yaw = k as f64 * std::f64::consts::FRAC_PI_4;
                sim.teleport(0, [foot[0] - 12.0 * yaw.cos(), foot[1] + 12.0 * yaw.sin()], yaw);
                sim.cars[0].car.set_motion(Vector3::new(10.0, 0.0, 0.0), Vector3::zeros());
                (0..(2.0 / crate::sim::DT) as usize).fold(f64::INFINITY, |near, _| {
                    sim.tick(&raw);
                    let p = sim.cars[0].car.chassis_pose().translation;
                    near.min(off([p.x, p.z], ring))
                })
            });
            let near: Vec<f64> = near.collect();
            println!("a car's middle came to {near:.2?} m of it");
            assert!(near.iter().all(|n| *n > 0.5) && near.iter().any(|n| *n < 3.0));
        }
    }

    /// Everything the overrides of the set of `M7_WORLD` say goes is there to go, near the landmark it goes for: those of
    /// the folder `M7_LANDMARKS`, where it is set, else the set's own.
    #[test]
    #[ignore = "reads a set of bricks: M7_WORLD"]
    fn every_selector_of_a_set_finds_its_thing() {
        let root = crate::world_fetch::home().expect("M7_WORLD: a set of bricks");
        let given = std::env::var_os("M7_LANDMARKS").map(std::path::PathBuf::from);
        let (places, faults) = crate::overrides::places_for(given.as_deref(), &root);
        assert_eq!((faults, places.check()), (Vec::new(), Vec::new()));
        let places = Arc::new(places);
        let (mut idle, mut looked) = (Vec::new(), 0);
        for b in crate::world_bricks::regions(&root).unwrap().iter() {
            let r = Region::of(b.cell, b.frame, places.clone(), &|_| true);
            // (of the region's own: what lies in the one beside it is that one's to find)
            let own = r.goes.iter().filter(|s| s.own).count();
            looked += own;
            println!("{}: {} parts, {own} things that go", b.cell.token(), r.told.len());
            if own > 0 {
                idle.extend(r.idle(&|c| b.two.raw(c)).unwrap());
            }
        }
        assert!(looked > 0, "no landmark of these stands in the set");
        assert!(idle.is_empty(), "nothing goes for:\n{}", idle.join("\n"));
    }
}
