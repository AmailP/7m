//! The signs along the roads: those the map has at a point (towns' names, limits, stops, crossings),
//! and those a road calls for by itself, where its limit changes and where a street ends.
//!
//! A sign stands on the right of the traffic it is for and faces it, just off the road or on the
//! raised pavement, clear of walls, houses and other roads. Where there is no such place none is put.

use super::laid::{Boxes, Class, Laid};
use super::land::Land;
use super::meets::Plan;
use super::plan::{bounds, dist, inside, metres, to_piece, P2};
use super::roads::Roads;
use super::things::heading;
use crate::format::{prop, Place, Prop, Wall};
use crate::world::grow;
use m7_osm_format::{key, thing, Brick, Thing};

/// So far past the road's edge a sign stands [m] (an estimate: the verge's posts).
const PAST: f64 = 0.3;
/// So far back along its road it moves to a free place [m], and so far on where a street begins.
const BACK: usize = 30;
/// So near to its road's edge a sign of the map belongs to it [m].
const BESIDE: f64 = 15.0;
/// A limit that holds for less than this has no sign [m].
const LONG: f64 = 60.0;
/// Two signs that say the same this near to one another are one [m].
const SAME: f64 = 40.0;
/// How far along a road, and how far from it, the houses are counted that tell where the town is [m].
const TOWN: [usize; 2] = [150, 60];
/// So near to its end a street has room to turn if a paved square lies there [m].
const TURN: f64 = 5.0;

struct Signs<'a> {
    map: &'a Brick,
    land: &'a Land,
    roads: &'a Roads,
    plan: &'a Plan,
    walls: Vec<[P2; 2]>,
    near: Boxes,
    /// The roads by their stretches of sixteen points.
    along: Boxes,
    out: Vec<Prop>,
}

/// The signs of a brick, and the names on them (`Prop::value` counts them).
pub fn signs(map: &Brick, land: &Land, roads: &Roads, plan: &Plan, walls: &[Wall], town: impl Fn(P2) -> bool) -> (Vec<Prop>, Vec<Place>) {
    let walls: Vec<[P2; 2]> = walls.iter().flat_map(|w| w.pts.windows(2)).map(|w| [w[0], w[1]]).collect();
    let mut near = Boxes::new(8.0);
    walls.iter().enumerate().for_each(|(n, w)| near.add(n, grow(bounds(w), 0.5)));
    let mut along = Boxes::new(32.0);
    for (n, r) in plan.roads.iter().enumerate() {
        r.pts.chunks(16).for_each(|c| along.add(n, bounds(c)));
    }
    let mut s = Signs { map, land, roads, plan, walls, near, along, out: Vec::new() };
    let names = s.mapped();
    s.limits();
    s.ends(town);
    (s.out, names)
}

impl Signs<'_> {
    /// Whether a sign of road `me` can stand at `q`; on the road's own pavement if it has one.
    fn free(&self, me: &Laid, q: P2, on_walk: bool) -> bool {
        let own = |r: usize, _: usize| on_walk && self.roads.pieces[r].id == me.key;
        self.land.at(q).is_finite()
            && self.roads.gap(q, own) >= 0.2
            && self.plan.paving(q) > 0.0
            && self.near.find(bounds([&q])).iter().all(|n| to_piece(q, self.walls[*n][0], self.walls[*n][1]) > 0.35)
            && !self.plan.houses().near.find(bounds([&q])).iter().any(|h| inside(&self.plan.houses().rings[*h], q))
    }

    /// Puts a sign at point `i` of a road for its traffic along (`on`) or against its points, or at
    /// the first free place `steps` points from there.
    fn stand(&mut self, me: &Laid, i: usize, on: bool, steps: impl Iterator<Item = i64>, kind: u8, value: f32) -> bool {
        let k = on as usize;
        for n in steps {
            let i = i as i64 + if on { n } else { -n };
            if i < 0 || i >= me.pts.len() as i64 || me.off_ground[i as usize] {
                return false;
            }
            let i = i as usize;
            let walk = me.walk[k][i];
            let off = me.half[k][i] + if walk > 0.0 { walk - PAST } else { me.verge + PAST };
            let q = me.beside(i, if on { off } else { -off });
            if self.free(me, q, walk > 0.0) {
                let (n, s) = (me.normals[i], if on { 1.0 } else { -1.0 });
                // (against the traffic, which goes along (n.z, -n.x))
                self.out.push(Prop { kind, p: [q[0], self.land.at(q), q[1]], yaw: heading([-s * n[1], s * n[0]]), value });
                return true;
            }
        }
        false
    }

    fn back() -> impl Iterator<Item = i64> {
        (0..=BACK as i64).map(|n| -n)
    }

    /// The road a thing of the map stands on or beside, and the point of it.
    fn road_of(&self, t: &Thing) -> Option<(usize, usize)> {
        let p = metres(&[t.at])[0];
        let far = |r: &Laid, i: usize| dist(r.pts[i], p) - r.widest(i);
        let one = |r: &Laid| (0..r.pts.len()).map(|i| far(r, i)).enumerate().min_by(|a, b| a.1.total_cmp(&b.1));
        let near = self.along.find(grow(bounds([&p]), BESIDE + 8.0));
        near.into_iter().filter_map(|n| one(&self.plan.roads[n]).map(|(i, d)| (n, i, d))).filter(|b| b.2 < BESIDE).min_by(|a, b| a.2.total_cmp(&b.2)).map(|b| (b.0, b.1))
    }

    fn mapped(&mut self) -> Vec<Place> {
        let mut names: Vec<Place> = Vec::new();
        let (map, plan) = (self.map, self.plan);
        for t in &map.things {
            let on_road = matches!(t.kind, thing::STOP | thing::GIVE_WAY | thing::CROSSING);
            if !on_road && !matches!(t.kind, thing::TOWN_SIGN | thing::SPEED_SIGN) || t.tags.is(key::PAINTED, 0) {
                continue;
            }
            let Some((r, i)) = self.road_of(t) else { continue };
            let me = &plan.roads[r];
            let p = metres(&[t.at])[0];
            let right = (p[0] - me.pts[i][0]) * me.normals[i][0] + (p[1] - me.pts[i][1]) * me.normals[i][1] >= 0.0;
            // (one that stands beside the road is for the traffic on its side)
            let way = me.forward(i, t.tags.get(key::TRAFFIC).or(t.tags.get(key::FACES).map(|a| a + 180)), !on_road && right);
            match t.kind {
                thing::STOP => _ = self.stand(me, i, way, Self::back(), prop::STOP, 0.0),
                thing::GIVE_WAY => _ = self.stand(me, i, way, Self::back(), prop::GIVE_WAY, 0.0),
                thing::CROSSING => {
                    for on in [true, false].into_iter().filter(|on| *on || !me.oneway) {
                        self.stand(me, i, on, Self::back(), prop::CROSSING, 0.0);
                    }
                }
                thing::SPEED_SIGN => {
                    if let Some(v) = t.tags.get(key::SPEED) {
                        self.stand(me, i, way, Self::back(), prop::SPEED_LIMIT, v as f32);
                    }
                }
                _ => {
                    let name = map.text(&t.tags, key::NAME);
                    if name.is_empty() {
                        continue;
                    }
                    let known = names.iter().position(|q| q.name == name);
                    if self.out.iter().any(|q| q.kind == prop::TOWN_IN && known == Some(q.value as usize) && dist([q.p[0], q.p[2]], me.pts[i]) < SAME) {
                        continue;
                    }
                    let n = known.unwrap_or(names.len());
                    if known.is_none() {
                        names.push(Place { name: name.into(), kind: "city_limit".into(), s: 0.0, p, start: None });
                    }
                    let into = self.houses(me, i, true) >= self.houses(me, i, false);
                    self.stand(me, i, into, Self::back(), prop::TOWN_IN, n as f32);
                    if !me.oneway {
                        self.stand(me, i, !into, Self::back(), prop::TOWN_OUT, n as f32);
                    }
                }
            }
        }
        names
    }

    /// How many houses lie along a road on one side of a point.
    fn houses(&self, me: &Laid, i: usize, on: bool) -> usize {
        let mut all: Vec<usize> = (25..=TOWN[0])
            .step_by(25)
            .filter_map(|k| if on { Some(i + k).filter(|i| *i < me.pts.len()) } else { i.checked_sub(k) })
            .flat_map(|i| self.plan.houses().near.find(grow(bounds([&me.pts[i]]), TOWN[1] as f64)))
            .collect();
        all.sort_unstable();
        all.dedup();
        all.len()
    }

    /// Where a road's limit changes to another the map tells: one for the traffic that enters it.
    fn limits(&mut self) {
        let plan = self.plan;
        let map: Vec<Prop> = self.out.iter().filter(|p| p.kind == prop::SPEED_LIMIT).cloned().collect();
        for me in &plan.roads {
            let mut runs: Vec<(usize, usize)> = Vec::new();
            for i in 0..me.pts.len() {
                match runs.last_mut() {
                    Some(r) if me.limit[r.0] == me.limit[i] => r.1 = i,
                    _ => runs.push((i, i)),
                }
            }
            // (a run at an end of what is at hand may go on)
            let whole = me.ends();
            let count = runs.len();
            let mut n = 0;
            runs.retain(|r| {
                n += 1;
                (r.1 - r.0) as f64 * me.ds >= LONG || n == 1 && !whole[0] || n == count && !whole[1]
            });
            for w in runs.windows(2) {
                let limit = [me.limit[w[0].0], me.limit[w[1].0]];
                if limit[0] == limit[1] {
                    continue;
                }
                for (on, i, v) in [(true, w[1].0, limit[1]), (false, w[0].1, limit[0])] {
                    let stands = map.iter().any(|p| p.value == v as f32 && dist([p.p[0], p.p[2]], me.pts[i]) < SAME);
                    if v > 0 && (on || !me.oneway) && !stands {
                        self.stand(me, i, on, 0..=BACK as i64, prop::SPEED_LIMIT, v as f32);
                    }
                }
            }
        }
    }

    /// At the mouth of each street of a town that no other road goes on from, where no square and no
    /// other road's paving lies at its end.
    fn ends(&mut self, town: impl Fn(P2) -> bool) {
        let plan = self.plan;
        for me in plan.roads.iter().filter(|r| r.class == Class::Street && !r.oneway && r.ends() == [true; 2] && r.meets[0] != r.meets[1]) {
            let last = me.pts.len() - 1;
            let (mouth, end) = if me.meets[0] { (0, last) } else { (last, 0) };
            let ends_here = |r: usize| self.roads.roads[r].samples.first().into_iter().chain(self.roads.roads[r].samples.last()).any(|s| dist(s.p, me.pts[end]) < 0.1);
            if self.roads.standing(me.pts[end], 1.0).any(|(r, i, _)| !self.roads.off_ground[r][i] && !ends_here(r)) {
                continue;
            }
            // (a street with no part at hand has its sign in another brick)
            let Some(street) = self.roads.pieces.iter().position(|p| p.id == me.key) else { continue };
            if town(me.pts[mouth]) && plan.paving(me.pts[end]) > TURN && last > 2 * BACK / 3 {
                self.stand(me, mouth, me.meets[0], 0..=(last / 2).min(BACK) as i64, prop::NO_EXIT, street as f32);
            }
        }
    }
}
