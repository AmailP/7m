//! The roads here: what the game asks of a scene's roads, answered the same by a scene
//! pack and by scene bricks.
//!
//! A scene is one or more parts of ground in memory ([`Part`]): a pack is one part, a run
//! on scene bricks has a part per felt tile, coming and going round the car. The two
//! differ only in which parts they hold ([`Roads::part_at`], [`Roads::parts_near`]); the
//! rules (which road is nearest, where its lanes are) are here once. No answer names a
//! road by its place in a part's list: a road is known by its own number
//! (`format::RoadPiece::id`), its OpenStreetMap ways and its stations, the same in both.

use crate::format::{cut, flags, Place, Road, RoadPiece, RoadSample, Scene};
use crate::geo::Georef;
use crate::terrain::SceneTerrain;
use crate::RoadKind;
use std::sync::Arc;

/// A part of a scene's ground: its data and the surface over it.
pub trait Part: Send + Sync {
    fn scene(&self) -> &Scene;
    fn terrain(&self) -> &SceneTerrain;
}

/// Which roads a question is about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Which<'a> {
    Any,
    /// The scene's route (`RoadKind::Main`).
    Route,
    /// A road that leads through (the route or another public road, `RoadKind::Side`) with traffic both
    /// ways: no street, no slip road, no motorway.
    Through,
    /// The road of this number (`Stretch::whole`).
    Road(u32),
    /// Those of this name.
    Named(&'a str),
    /// Those built from this OpenStreetMap way.
    Way(u64),
}

/// Distance kept from a road's end, or from where it is closed off, when a car is put on
/// it [m]: a barrier stands there.
pub const END_CLEAR: f64 = 8.0;
/// How far round the car scene bricks have their ground in memory [m]: what is asked for by
/// distance alone looks no farther, so that a pack and its bricks answer the same.
pub const AROUND: f64 = 2000.0;
/// An asphalt narrower than this is one car's: its middle is driven [m].
const ONE_CAR: f64 = 5.2;
/// A side of the road narrower than this (a house or a wall stands in it) has no lane of its own: half of
/// it would be less than half a car, 0.85 m, and 0.25 m to spare from the edge [m].
const ONE_LANE: f64 = 2.2;

/// A road at a point: the cross-section nearest to it.
#[derive(Clone)]
pub struct Stretch {
    part: Arc<dyn Part>,
    index: usize,
    /// The cross-section: its centre, half widths of asphalt, kerbed pavement and verge.
    pub at: RoadSample,
    /// The station along the whole road [m].
    pub s: f64,
    /// The point's offset across it, positive to the right [m].
    pub d: f64,
    /// The road's heading there (radians, 0 = +X, positive towards -Z).
    pub yaw: f64,
}

impl Stretch {
    /// Road `index` of a part at station `s`, brought onto its open length.
    pub fn on(part: Arc<dyn Part>, index: usize, s: f64) -> Option<Stretch> {
        let ss = part.terrain().samples(index);
        let at = *ss.iter().filter(|q| open(q)).min_by(|a, b| (a.s - s).abs().total_cmp(&(b.s - s).abs()))?;
        let (_, d, yaw) = SceneTerrain::section_at(&at, at.p[0], at.p[1]);
        // (between two sections the station itself; off the open length, its end)
        let s = if (at.s - s).abs() <= 1.0 { s } else { at.s };
        Some(Stretch { part, index, at, s, d, yaw })
    }

    /// Its name, kind, OpenStreetMap ways, lanes.
    pub fn road(&self) -> &Road {
        &self.part.scene().roads[self.index]
    }

    /// The road's own number and the whole road's ends.
    pub fn whole(&self) -> &RoadPiece {
        self.part.terrain().piece(self.index)
    }

    /// The part's surface and the road's place in it (`SceneTerrain::road_point`), for what
    /// follows the road from here: a part has a road for `world::MARGIN` past its ground.
    pub fn on_part(&self) -> (&SceneTerrain, usize) {
        (self.part.terrain(), self.index)
    }

    /// The cross-section nearest station `s`, of those in this part.
    pub fn section(&self, s: f64) -> &RoadSample {
        let ss = self.part.terrain().samples(self.index);
        let i = ss.partition_point(|q| q.s < s).min(ss.len() - 1);
        &ss[if i > 0 && s - ss[i - 1].s <= ss[i].s - s { i - 1 } else { i }]
    }

    /// The first and last station of the road's open length (where the part has it only to
    /// a cut, the whole road's end).
    pub fn open_ends(&self) -> [f64; 2] {
        let (ss, w) = (self.part.terrain().samples(self.index), self.whole());
        let first = ss.iter().find(|q| open(q)).map_or(self.s, |q| q.s);
        let last = ss.iter().rev().find(|q| open(q)).map_or(self.s, |q| q.s);
        [if w.cut & cut::FIRST == 0 { first } else { w.s0 }, if w.cut & cut::LAST == 0 { last } else { w.s1 }]
    }

    /// The offset of the right-hand lane for a car facing along the road (`along`:
    /// increasing station) or against it, at station `s`: on a road of two lanes the lane's
    /// middle, on a street, or where a house or a wall takes one of the lanes, a quarter of its asphalt to the right of the middle, on one with
    /// room for one car its middle.
    fn lane_offset(&self, s: f64, along: bool) -> f64 {
        let q = self.section(s);
        let total = q.hw[0] + q.hw[1];
        let (even, main) = (q.hw[0] == q.hw[1], self.road().kind == RoadKind::Main);
        if main && (even || q.hw[0].min(q.hw[1]) >= ONE_LANE) || even && q.kerb == [0.0; 2] {
            return if along { crate::shapes::lane_offset(q) } else { -crate::shapes::lane_offset_left(q) };
        }
        let side = if total < ONE_CAR { 0.0 } else { (0.25 * total).min(1.3) };
        0.5 * (q.hw[1] - q.hw[0]) + if along { side } else { -side }
    }
}

fn open(q: &RoadSample) -> bool {
    q.flags & flags::CLOSED == 0
}

/// A place for a car: the point, the heading, the height of the road's own level there (a
/// bridge's deck, a tunnel's floor).
pub type Spot = ([f64; 2], f64, f64);

pub trait Roads: Send + Sync {
    /// The part that answers for the point (x, z), if it is in memory.
    fn part_at(&self, x: f64, z: f64) -> Option<Arc<dyn Part>>;
    /// Every part in memory with ground within `reach` of (x, z).
    fn parts_near(&self, x: f64, z: f64, reach: f64) -> Vec<Arc<dyn Part>>;
    /// Where the scene's metres lie on the earth.
    fn georef(&self) -> Georef;
    /// The scene's named places, in memory whole.
    fn places(&self) -> &[Place];
    /// The outlines of the scene's routes from end to end, in memory whole
    /// (`world::outline`): each one's number and cross-sections.
    fn routes(&self) -> Vec<(u32, &[RoadSample])>;

    /// About where station `s` of a route lies (exactly at its cross-sections, straight
    /// between them): the route `id`, or of those that have such a station the one where it
    /// is nearest `by` (none has: the nearest end).
    fn route_point(&self, id: Option<u32>, s: f64, by: [f64; 2]) -> Option<(u32, [f64; 2])> {
        let far = |p: [f64; 2]| (p[0] - by[0]).hypot(p[1] - by[1]);
        let routes = self.routes().into_iter().filter(|r| id.is_none_or(|i| i == r.0) && !r.1.is_empty());
        routes
            .map(|(id, ss)| {
                let i = ss.partition_point(|q| q.s < s);
                let (a, b) = (&ss[i.saturating_sub(1)], &ss[i.min(ss.len() - 1)]);
                let t = if b.s > a.s { ((s - a.s) / (b.s - a.s)).clamp(0.0, 1.0) } else { 0.0 };
                let beyond = s < ss[0].s - 1.0 || s > ss[ss.len() - 1].s + 1.0;
                (beyond, id, [a.p[0] + t * (b.p[0] - a.p[0]), a.p[1] + t * (b.p[1] - a.p[1])])
            })
            .min_by(|a, b| a.0.cmp(&b.0).then(far(a.2).total_cmp(&far(b.2))))
            .map(|(_, id, p)| (id, p))
    }

    /// The route a place's station is counted along, and where that is: the route whose
    /// station `s` is nearest it, if no other part of that route is nearer by more than the
    /// outline's step (a place of a scene that has no route is on none).
    fn route_of(&self, place: &Place) -> Option<(u32, [f64; 2])> {
        let far = |p: [f64; 2]| (p[0] - place.p[0]).hypot(p[1] - place.p[1]);
        let (id, at) = self.route_point(None, place.s, place.p)?;
        let (_, ss) = self.routes().into_iter().find(|r| r.0 == id)?;
        let nearest = ss.iter().map(|q| far(q.p)).fold(f64::INFINITY, f64::min);
        let on = place.s <= ss[ss.len() - 1].s + 1.0 && far(at) <= nearest + crate::world::OUTLINE_STEP;
        on.then_some((id, at))
    }

    /// Where (x, z) is along the scene's route: its number, the station and the route's
    /// heading there; farther from it than `AROUND`, by its outline.
    fn along_route(&self, x: f64, z: f64) -> Option<(u32, f64, f64)> {
        if let Some(on) = self.street_at(x, z, AROUND, Which::Route) {
            return Some((on.whole().id, on.s, on.yaw));
        }
        let mut best: Option<(f64, (u32, f64, f64))> = None;
        for (id, ss) in self.routes() {
            for (q, r) in ss.iter().zip(&ss[1..]) {
                let (a, u) = (q.p, [r.p[0] - q.p[0], r.p[1] - q.p[1]]);
                let l2 = (u[0] * u[0] + u[1] * u[1]).max(1e-9);
                let t = (((x - a[0]) * u[0] + (z - a[1]) * u[1]) / l2).clamp(0.0, 1.0);
                let d = (x - a[0] - t * u[0]).hypot(z - a[1] - t * u[1]);
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, (id, q.s + t * (r.s - q.s), (-u[1]).atan2(u[0]))));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// The road of number `id` at station `s`, near `by`; None if its ground there is not
    /// in memory.
    fn road_at(&self, id: u32, s: f64, by: [f64; 2]) -> Option<Stretch> {
        let near = self.street_at(by[0], by[1], crate::world::OUTLINE_STEP, Which::Road(id))?;
        let mut on = Stretch::on(near.part, near.index, s)?;
        // (on into the part whose ground the station is on)
        for _ in 0..4 {
            let Some(o) = self.street_at(on.at.p[0], on.at.p[1], 1.0, Which::Road(id)) else { break };
            let next = Stretch::on(o.part, o.index, s)?;
            let there = next.at.p == on.at.p;
            on = next;
            if there {
                break;
            }
        }
        Some(on)
    }

    /// The road at (x, z): the one whose formation holds the point, else the nearest
    /// within `reach` (`terrain::nearest`). None where no such road is in memory; whether
    /// the point's own ground is there says `part_at`.
    fn street_at(&self, x: f64, z: f64, reach: f64, which: Which) -> Option<Stretch> {
        let parts = self.parts_near(x, z, reach);
        let here = self.part_at(x, z);
        let owner = here.as_ref().and_then(|h| {
            let k = parts.iter().position(|p| std::ptr::addr_eq(Arc::as_ptr(p), Arc::as_ptr(h)))?;
            Some((k, h.terrain().owner_road(x, z)?))
        });
        let terrains: Vec<&SceneTerrain> = parts.iter().map(|p| p.terrain()).collect();
        let takes = |k: usize, ri: usize| match which {
            Which::Any => true,
            Which::Route => parts[k].scene().roads[ri].kind == RoadKind::Main,
            Which::Through => matches!(parts[k].scene().roads[ri], Road { kind: RoadKind::Main | RoadKind::Side, oneway: false, .. }),
            Which::Road(id) => terrains[k].piece(ri).id == id,
            Which::Named(n) => parts[k].scene().roads[ri].name == n,
            Which::Way(w) => parts[k].scene().roads[ri].osm.contains(&w),
        };
        let (k, index, i) = crate::terrain::nearest(&terrains, owner, x, z, reach, &takes)?;
        let at = terrains[k].samples(index)[i];
        let (s, d, yaw) = SceneTerrain::section_at(&at, x, z);
        // (the part that answers where the section is: it has the road whole for its margin
        // both ways, another part may have it to just past there)
        let id = terrains[k].piece(index).id;
        let own = self.part_at(at.p[0], at.p[1]).and_then(|p| {
            let ri = (0..p.terrain().road_count()).find(|&r| p.terrain().piece(r).id == id)?;
            Some((p, ri))
        });
        let (part, index) = own.unwrap_or_else(|| (parts[k].clone(), index));
        Some(Stretch { part, index, at, s, d, yaw })
    }

    /// The right-hand lane of a road (`Stretch::lane_offset`), `END_CLEAR` from its ends.
    fn lane(&self, on: &Stretch, along: bool) -> Spot {
        let [lo, hi] = on.open_ends();
        let s = if hi - lo > 2.0 * END_CLEAR { on.s.clamp(lo + END_CLEAR, hi - END_CLEAR) } else { on.s };
        let d = on.lane_offset(s, along);
        let (t, ri) = on.on_part();
        let (p, yaw, level) = t.road_point(ri, s, d);
        // (the ground there is the part's that answers there)
        let level = self.part_at(p[0], p[1]).map_or(level, |h| h.terrain().level_height(p[0], p[1], t.design_y(ri, s, d) + 0.3));
        (p, if along { yaw } else { yaw + std::f64::consts::PI }, level)
    }

    /// The height of the ground the roads and the things on them are drawn on.
    fn height(&self, x: f64, z: f64) -> Option<f64> {
        Some(self.part_at(x, z)?.terrain().height_at_bare(x, z))
    }
}

impl Part for crate::world::Tile {
    fn scene(&self) -> &Scene {
        &self.scene
    }
    fn terrain(&self) -> &SceneTerrain {
        &self.terrain
    }
}

/// A scene in one part (a scene pack): it answers everywhere.
impl<P: Part + 'static> Roads for Arc<P> {
    fn part_at(&self, _: f64, _: f64) -> Option<Arc<dyn Part>> {
        Some(self.clone())
    }
    fn parts_near(&self, _: f64, _: f64, _: f64) -> Vec<Arc<dyn Part>> {
        vec![self.clone()]
    }
    fn georef(&self) -> Georef {
        crate::world::georef(self.scene())
    }
    fn places(&self) -> &[Place] {
        &self.scene().places
    }
    fn routes(&self) -> Vec<(u32, &[RoadSample])> {
        self.terrain().routes().iter().map(|(id, ss)| (*id, &ss[..])).collect()
    }
}
