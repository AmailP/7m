//! What a drive changes in the place, in one list for every car (`sim::Sim::changes`): how
//! far each rail is bent, the marks the tyres lay, where the cones lie. The scene is as it
//! was baked; what is drawn and met is the scene and this list.
//!
//! A change names its thing by its place in the world (a rail by its two ends, a cone by its
//! spot), not by a number that depends on the order the ground was read in. The later change
//! of a thing takes the place of the earlier one, which is kept for as long as the replay
//! may show it (`At`). A reader keeps the number it has read up to (`Changes::seq`).

use crate::effects::Mark;
use crate::layout::{Obstacle, ObstacleKind, Shape};
use std::collections::{BTreeMap, VecDeque};

/// A rail piece: the bits of its two ends (x, z each) and of its height range, as the
/// layout has them. (One rail over another on the same two points differs by its heights.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RailId([u64; 6]);

impl RailId {
    /// The name of `o`, if it is a rail.
    pub fn of(o: &Obstacle) -> Option<RailId> {
        match (o.kind, o.shape) {
            (ObstacleKind::Rail, Shape::Segment { a, b, y, .. }) => Some(RailId(
                [a[0], a[1], b[0], b[1], y[0], y[1]].map(f64::to_bits),
            )),
            _ => None,
        }
    }

    /// Its two ends (x, z).
    pub fn ends(&self) -> [[f64; 2]; 2] {
        let v = self.0.map(f64::from_bits);
        [[v[0], v[1]], [v[2], v[3]]]
    }
}

/// The thing a change is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Id {
    /// A node of a rail piece, counted from its first end (`contact::RAIL_NODE` apart).
    Node(RailId, u32),
    /// The cone of a spot (the bits of its x, z).
    Cone([u64; 2]),
    /// A parked car, by the middle of its footprint where it was parked (the bits of its x, z).
    Car([u64; 2]),
    /// A tyre mark, numbered as they are laid.
    Mark(u64),
}

impl Id {
    pub fn cone(spot: [f64; 2]) -> Id {
        Id::Cone(spot.map(f64::to_bits))
    }
}

/// How a cone lies or a parked car stands: the middle of its base, and its turn (x, y, z, w).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    pub base: [f64; 3],
    pub q: [f64; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    /// How far the node is pushed [m], to the left of its piece from its first end to its
    /// second (`contact::rail_left`), negative to the right: the way the car pushed that last
    /// pushed it further. The contact reads how far, the picture also which way.
    Bend(f64),
    Rest(Rest),
    /// As the scene has it: a parked car put back.
    Home,
    Mark(Mark),
}

/// A thing as it is from tick `tick` on.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Change {
    seq: u64,
    tick: u64,
    what: What,
}

/// The moment things are asked for: as they are now, or as they were after a tick (`Rewind`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum At {
    #[default]
    Now,
    Tick(u64),
}

impl At {
    /// The moment on screen. Paused, or at the end of the replay: now (a cone in the air
    /// hangs there).
    pub fn shown(rewind: &crate::telemetry::Rewind) -> At {
        let t = rewind.head.t;
        match (rewind.shown(), rewind.ring.span()) {
            (Some(_), Some((_, end))) if t < end => {
                At::Tick((t / crate::sim::DT).round().max(0.0) as u64)
            }
            _ => At::Now,
        }
    }

    fn after(self, tick: u64) -> bool {
        match self {
            At::Now => true,
            At::Tick(t) => t >= tick,
        }
    }
}

/// How long what a thing was before is kept [ticks]: as far back as the replay goes.
const KEPT: u64 = (crate::rewind::SECONDS / crate::sim::DT) as u64;
/// Changes of one thing closer together than this are one [ticks]: a frame of the replay's 60
/// a second. (A bend grows at every tick of a hit.)
const STEP: u64 = (1.0 / crate::rewind::RATE_HZ / crate::sim::DT) as u64;

#[derive(Clone, Debug, Default)]
pub struct Changes {
    /// Every changed thing as it is now.
    now: BTreeMap<Id, Change>,
    /// What it was before, oldest first, as far back as `KEPT` from its last change.
    past: BTreeMap<Id, VecDeque<Change>>,
    /// The things by their last change.
    order: BTreeMap<u64, Id>,
    seq: u64,
    /// The tick what is written is stamped with (`from_tick`).
    tick: u64,
    /// `seq` when the list was last cleared.
    cleared: u64,
    /// The next mark's number, the quads the marks kept have in all, and `seq` when a rubber
    /// mark, or a print, was last laid, grown or dropped.
    marks: u64,
    quads: usize,
    marks_seq: [u64; 2],
    /// `seq` when a rail was last bent.
    bends_seq: u64,
}

impl Changes {
    /// What is written from here on holds from tick `tick` on.
    pub fn from_tick(&mut self, tick: u64) {
        self.tick = tick;
    }

    /// Writes how `id` is from now on.
    pub fn put(&mut self, id: Id, what: What) {
        self.seq += 1;
        let (seq, tick) = (self.seq, self.tick);
        self.order.insert(seq, id);
        if let Id::Node(..) = id {
            self.bends_seq = seq;
        }
        let Some(old) = self.now.insert(id, Change { seq, tick, what }) else {
            return;
        };
        self.order.remove(&old.seq);
        let past = self.past.entry(id).or_default();
        // (the earlier one goes unless it was the last of its frame)
        if old.tick / STEP != tick / STEP {
            past.push_back(old);
        }
        while past.get(1).is_some_and(|c| c.tick + KEPT < tick) {
            past.pop_front();
        }
    }

    /// How `id` was at that moment; `None`: as the scene has it.
    pub fn get(&self, id: Id, at: At) -> Option<&What> {
        self.change(id, self.now.get(&id)?, at).map(|c| &c.what)
    }

    /// The change of `id`, now `now`, that held at that moment.
    fn change<'a>(&'a self, id: Id, now: &'a Change, at: At) -> Option<&'a Change> {
        if at.after(now.tick) {
            return Some(now);
        }
        let past = self.past.get(&id)?;
        past.iter().rev().find(|c| at.after(c.tick))
    }

    /// How far node `k` of `rail` is pushed to the left of its piece [m].
    pub fn bend(&self, rail: RailId, k: usize, at: At) -> f64 {
        match self.get(Id::Node(rail, k as u32), at) {
            Some(What::Bend(q)) => *q,
            _ => 0.0,
        }
    }

    /// Counts the changes: nothing is new to a reader while it is the same.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// The things changed after a reader's `n`, in that order; `None` when the list was cleared
    /// since: everything is as the scene has it but for what `since(0)` gives.
    pub fn since(&self, n: u64) -> Option<impl Iterator<Item = Id> + '_> {
        (n == 0 || n >= self.cleared).then(|| self.order.range(n + 1..).map(|(_, &id)| id))
    }

    /// The bent rail nodes with their push now, in the order of their names.
    pub fn bends(&self) -> impl Iterator<Item = (RailId, f64)> + '_ {
        self.now.iter().map_while(|(id, c)| match (id, c.what) {
            (Id::Node(r, _), What::Bend(q)) => Some((*r, q)),
            _ => None,
        })
    }

    /// Everything is as the scene has it: another scene, or the scene read again.
    pub fn clear(&mut self) {
        let seq = self.seq + 1;
        *self = Changes {
            seq,
            cleared: seq,
            marks: self.marks,
            marks_seq: [seq; 2],
            bends_seq: seq,
            tick: self.tick,
            ..Changes::default()
        };
    }

    /// Lays a mark, dropping the oldest while there are more than `max` quads; its number.
    pub fn lay(&mut self, m: Mark, max: usize) -> u64 {
        let n = self.marks;
        self.marks += 1;
        self.quads += m.quads();
        self.put(Id::Mark(n), What::Mark(m));
        self.marks_seq[m.print as usize] = self.seq;
        while self.quads > max {
            let Some((&id, c)) = self.now.range(Id::Mark(0)..).next() else {
                break;
            };
            let What::Mark(old) = c.what else { break };
            self.order.remove(&c.seq);
            self.now.remove(&id);
            self.past.remove(&id);
            self.quads -= old.quads();
            self.marks_seq[old.print as usize] = self.seq;
        }
        n
    }

    /// Mark `n`, if it is still kept.
    pub fn mark(&self, n: u64) -> Option<&Mark> {
        match self.get(Id::Mark(n), At::Now) {
            Some(What::Mark(m)) => Some(m),
            _ => None,
        }
    }

    /// Mark `n` goes on to `b`.
    pub fn grow(&mut self, n: u64, b: bevy::math::DVec3) {
        if let Some(&m) = self.mark(n) {
            self.put(Id::Mark(n), What::Mark(Mark { b, ..m }));
            self.marks_seq[m.print as usize] = self.seq;
        }
    }

    /// The marks at that moment, in the order they were begun.
    pub fn marks(&self, at: At) -> impl Iterator<Item = &Mark> + '_ {
        self.now.range(Id::Mark(0)..).filter_map(move |(&id, now)| {
            match &self.change(id, now, at)?.what {
                What::Mark(m) => Some(m),
                _ => None,
            }
        })
    }

    /// The same number while the rubber marks (`print` false) or the prints are the same at
    /// the moments asked for: `seq` when one was last laid, grown or dropped, and the last
    /// change of one by that moment.
    pub fn marks_seq(&self, print: bool, at: At) -> (u64, u64) {
        let last = self.marks_seq[print as usize];
        if at == At::Now {
            return (last, last);
        }
        let of = |c: &Change| matches!(c.what, What::Mark(m) if m.print == print);
        let marks = self.now.range(Id::Mark(0)..);
        let shown = marks.filter_map(|(&id, now)| self.change(id, now, at));
        (
            last,
            shown.filter(|c| of(c)).map(|c| c.seq).max().unwrap_or(0),
        )
    }

    /// `seq` when a rail was last bent, or the list cleared.
    pub fn bends_seq(&self) -> u64 {
        self.bends_seq
    }

    /// The rails that are not the same at the two moments.
    pub fn bent_between(&self, a: At, b: At) -> impl Iterator<Item = RailId> + '_ {
        let nodes = self.now.keys().map_while(|id| match id {
            Id::Node(r, _) => Some((*id, *r)),
            _ => None,
        });
        (a != b)
            .then_some(nodes)
            .into_iter()
            .flatten()
            .filter(move |(id, _)| self.get(*id, a) != self.get(*id, b))
            .map(|(_, r)| r)
    }

    /// The quads of the marks kept.
    #[cfg(test)]
    pub fn quads(&self) -> usize {
        self.quads
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No two rails of a scene have the same name.
    #[test]
    fn every_rail_has_a_name_of_its_own() {
        let road = crate::scene::RoadScene::made(crate::made::country());
        let layout = crate::layout::Layout::road_scene(&road);
        let mut names: Vec<RailId> = layout.obstacles.iter().filter_map(RailId::of).collect();
        let n = names.len();
        names.sort();
        let twice: Vec<_> = names.windows(2).filter(|w| w[0] == w[1]).map(|w| w[0].ends()).collect();
        assert!(n > 300 && twice.is_empty(), "{n} rails, sharing a name: {twice:?}");
    }

    fn node(k: u32) -> Id {
        Id::Node(RailId([1; 6]), k)
    }

    /// The later change of a thing takes the place of the earlier one; each is what a reader
    /// gets for its own time; a reader is told what it has not read, once, and that the list
    /// was cleared.
    #[test]
    fn a_reader_gets_what_is_new_and_a_replay_what_was() {
        let mut c = Changes::default();
        c.from_tick(100);
        c.put(node(0), What::Bend(0.1));
        c.put(node(1), What::Bend(0.2));
        let read = c.seq();
        assert_eq!(c.since(read).unwrap().count(), 0);
        c.from_tick(200);
        c.put(node(0), What::Bend(0.3));
        assert_eq!(c.since(read).unwrap().collect::<Vec<_>>(), [node(0)]);
        assert_eq!(c.since(0).unwrap().collect::<Vec<_>>(), [node(1), node(0)]);
        let r = RailId([1; 6]);
        let was = |t| c.bend(r, 0, At::Tick(t));
        assert_eq!(
            [was(99), was(100), was(199), was(200)],
            [0.0, 0.1, 0.1, 0.3]
        );
        assert_eq!(c.bend(r, 0, At::Now), 0.3);
        assert_eq!(c.bent_between(At::Tick(150), At::Now).count(), 1);
        assert_eq!(c.bent_between(At::Tick(50), At::Now).count(), 2);
        assert_eq!(c.bent_between(At::Now, At::Now).count(), 0);
        let read = c.seq();
        c.clear();
        assert!(
            c.since(read).is_none() && c.seq() > read,
            "told that it was cleared"
        );
        assert!(c.since(c.seq()).is_some_and(|mut s| s.next().is_none()));
        assert_eq!(c.bend(r, 0, At::Now), 0.0);
    }

    /// A bend growing at every tick for ten minutes keeps one change a frame, as far back as
    /// the replay goes and no further.
    #[test]
    fn what_was_is_kept_as_far_back_as_the_replay_goes() {
        let mut c = Changes::default();
        let end = 2 * KEPT;
        for t in 1..=end {
            c.from_tick(t);
            c.put(node(0), What::Bend(t as f64));
        }
        let r = RailId([1; 6]);
        assert!(
            c.past[&node(0)].len() as u64 <= KEPT / STEP + 2,
            "{}",
            c.past[&node(0)].len()
        );
        assert_eq!((c.now.len(), c.order.len()), (1, 1));
        for back in [1, 1000, KEPT - STEP] {
            let got = c.bend(r, 0, At::Tick(end - back));
            assert!(
                got <= (end - back) as f64 && got > (end - back - 2 * STEP) as f64,
                "{back}: {got}"
            );
        }
    }

    /// Marks past the cap go oldest first; one that grows keeps its place and is as long as it
    /// was at an earlier moment; laying a print tells the rubber's reader nothing.
    #[test]
    fn marks_are_kept_in_order_up_to_the_cap() {
        use bevy::math::DVec3;
        let m = |x: f64, print| Mark {
            a: DVec3::X * x,
            b: DVec3::X * (x + 1.0),
            half: 0.1,
            colour: [0.0; 4],
            lines: 1,
            print,
        };
        let mut c = Changes::default();
        c.from_tick(20);
        let first = c.lay(m(0.0, true), 3);
        let rubber = c.marks_seq(false, At::Now);
        c.from_tick(40);
        c.grow(first, DVec3::X * 2.0);
        assert_eq!(c.marks_seq(false, At::Now), rubber);
        let prints = |t| c.marks_seq(true, At::Tick(t));
        assert!(prints(20) == prints(39) && prints(39) != prints(40) && prints(19) != prints(20));
        assert_eq!(c.marks(At::Tick(30)).next().unwrap().b.x, 1.0);
        assert_eq!(c.marks(At::Now).next().unwrap().b.x, 2.0);
        assert_eq!(c.marks(At::Tick(10)).count(), 0);
        for x in 1..4 {
            c.lay(m(x as f64, false), 3);
        }
        assert!(c.mark(first).is_none(), "the oldest is gone");
        assert_eq!(
            c.marks(At::Now).map(|m| m.a.x).collect::<Vec<_>>(),
            [1.0, 2.0, 3.0]
        );
        assert_eq!((c.quads(), c.order.len()), (3, 3));
        assert_eq!(
            c.marks_seq(true, At::Now).0,
            c.seq(),
            "the prints' reader is told of the one dropped"
        );
    }

    /// A pause shows things as they are; the replay's cursor moved back, as they were.
    #[test]
    fn a_pause_is_now_and_the_cursor_back_is_then() {
        use crate::rewind::{Frame, Pose, NCH};
        let mut r = crate::telemetry::Rewind::default();
        let p = Pose {
            p: bevy::math::Vec3::ZERO,
            q: bevy::math::Quat::IDENTITY,
        };
        for t in [1.0, 1.5, 2.0] {
            let f = Frame::new(t, p, [0.0; 3], p.p, [p; 4], &[], [0.0; NCH], false);
            r.ring.push(f);
        }
        assert_eq!(At::shown(&r), At::Now, "live");
        r.enter(false);
        r.view = r.ring.view_at(r.head.t, [0.0; 2]);
        assert!(r.shown().is_some());
        assert_eq!(At::shown(&r), At::Now, "paused");
        r.head.t = 1.5;
        assert_eq!(At::shown(&r), At::Tick(1500));
    }
}
