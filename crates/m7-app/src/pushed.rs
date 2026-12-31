//! The parked cars that something has touched (`Pushed`, the simulation's): a parked vehicle is one of
//! the layout's obstacles like a wall, until a car meets it; then it is a body on its tyres
//! (`m7_physics::standing`) that the contact pushes (`contact::resolve_among`).
//!
//! Its obstacle keeps its number, and its shape goes with it (`Layout::moved`): whoever asks the layout
//! what stands where finds it where it is now. It meets walls, rails and other parked cars by the same
//! contact as a driven car, and what it is pushed with is what pushes back.
//!
//! It costs nothing until it is touched, and nothing again once it has come to rest (`Car::asleep`).
//! Where it stood on the way is in the place's list of changes (`Id::Car`), from which it is drawn, now
//! and in the replay.

use crate::changes::{At, Changes, Id, Rest, What};
use crate::contact::{face_of, resolve_among, CarKin, CarShape, ContactForce, ContactState};
use crate::layout::{Layout, ObstacleKind, Shape};
use crate::vehicle_kinds::{self, VehicleKind};
use crate::world_store::World;
use m7_physics::nalgebra::{Isometry3, Matrix3, Point3, Rotation3, Translation3, UnitQuaternion, Vector3};
use m7_physics::standing::{Push, Slider, Standing};
use m7_physics::Terrain;

/// Slower than this [m/s; rad/s] for this long [s], and pushed by no driven car, it has come to rest.
/// (Assumed: at that speed it goes 8 mm in that time, and a car rocking on its tyres' give, some Hz, turns
/// round within it.)
const STILL: f64 = 0.02;
const STILL_FOR: f64 = 0.4;
/// Moved by less than this from where it was last written [m; rad], it is where it was: a touch that its
/// tyres hold leaves it in the picture of its street. (Assumed: less than is seen from a car's length.)
const MOVED: f64 = 0.003;
/// Written down once in so many ticks as it moves: a frame of the replay (`changes`).
const WRITTEN: u64 = 16;

/// Which vehicle an obstacle is: its kind, the middle of its footprint and its heading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stood {
    pub kind: VehicleKind,
    pub c: [f64; 2],
    pub yaw: f64,
}

/// A parked car that was touched.
pub struct Car {
    /// Its number among the layout's obstacles.
    pub obstacle: u32,
    /// As it was parked.
    pub stood: Stood,
    home: Shape,
    /// The middle of its obstacle's box, forward and right of the middle of its wheelbase, and how much
    /// the box is turned against its heading.
    box_at: [f64; 2],
    box_turn: f64,
    body: &'static Standing,
    shape: CarShape,
    pub slider: Slider,
    /// Its crush, and the contacts it has itself with what it was pushed against.
    state: ContactState,
    contacts: Vec<ContactForce>,
    pushes: Vec<Push>,
    /// A driven car pushed it this tick.
    driven: bool,
    /// How long it has been still [s].
    still: f64,
    pub asleep: bool,
    /// Where it was written last: the middle of its wheelbase, its heading.
    written: ([f64; 2], f64),
}

/// The parked cars that were touched since the scene was entered or put back.
#[derive(Default)]
pub struct Pushed {
    pub cars: Vec<Car>,
}

/// What the contact needs to push parked cars: those touched so far, and where to look up another.
pub struct Others<'a> {
    pub pushed: &'a mut Pushed,
    pub world: Option<&'a World>,
    pub terrain: &'a dyn Terrain,
}

impl Id {
    /// A parked car, by where it was parked.
    pub fn car(stood: &Stood) -> Id {
        Id::Car(stood.c.map(f64::to_bits))
    }
}

/// A place over the ground (forward, right) of a car with its nose at `yaw`.
fn out(yaw: f64, d: [f64; 2]) -> [f64; 2] {
    let (s, c) = yaw.sin_cos();
    [d[0] * c + d[1] * s, -d[0] * s + d[1] * c]
}

fn own(yaw: f64, d: [f64; 2]) -> [f64; 2] {
    let (s, c) = yaw.sin_cos();
    [d[0] * c - d[1] * s, d[0] * s + d[1] * c]
}

/// The middle of a kind's wheelbase, forward of the middle of its footprint [m].
fn wheels_ahead(kind: VehicleKind) -> f64 {
    let [f, r] = vehicle_kinds::spec(kind).axle_x();
    0.5 * (f + r) as f64
}

impl Others<'_> {
    /// Which vehicle obstacle `o` is: the lot's from its list, a road's from the ground's record.
    fn find(&self, layout: &Layout, o: u32) -> Option<Stood> {
        let ob = layout.obstacles.get(o as usize).filter(|ob| ob.kind == ObstacleKind::ParkedCar)?;
        match ob.shape {
            Shape::Turned { c, .. } => {
                let bits = crate::world_store::bits(ob);
                let is_it = |s: &Stood| crate::world_store::bits(&vehicle_kinds::obstacle(s.kind, s.c, s.yaw)) == bits;
                let mut own = layout.parked.iter().map(|p| Stood { kind: p.kind, c: p.at, yaw: p.yaw });
                own.find(is_it).or_else(|| {
                    let tile = self.world?.terrain.tile_at(c[0], c[1])?;
                    let of = |p: &m7_scene::format::ParkedRec| Some(Stood { kind: VehicleKind::read().nth(p.kind.into())?, c: p.c, yaw: p.yaw });
                    let there = tile.scene.world.parked.iter().filter_map(of).find(is_it);
                    there
                })
            }
            Shape::Aabb { c, .. } => {
                // (The lot's box is a bay's: its car stands in it along the bay. On its brick the lot is
                // moved as a whole.)
                let lot = crate::layout::lot_cars();
                let off = layout.lot_props.as_ref().map_or([0.0; 2], |l| l.at.offset);
                let q = [c[0] - off[0], c[1] - off[1]];
                let far = |p: &crate::layout::ParkedCar| (p.at[0] - q[0]).hypot(p.at[1] - q[1]);
                let p = lot.iter().min_by(|a, b| far(a).total_cmp(&far(b))).filter(|p| far(p) < 1.0)?;
                Some(Stood { kind: p.kind, c: [p.at[0] + off[0], p.at[1] + off[1]], yaw: p.yaw })
            }
            _ => None,
        }
    }

    /// The parked car that obstacle `o` is, from now on one that can be pushed. None: it is none, or
    /// nothing says which (it stands like a wall).
    pub fn meet(&mut self, layout: &Layout, o: u32) -> Option<usize> {
        if let Some(i) = self.pushed.at(o) {
            return Some(i);
        }
        let stood = self.find(layout, o)?;
        let (home, d) = (layout.obstacles[o as usize].shape, vehicle_kinds::spec(stood.kind));
        let (c, half, turn) = match home {
            Shape::Turned { c, half, turn } => (c, half, turn),
            Shape::Aabb { c, half } => (c, half, 0.0),
            _ => return None,
        };
        let ahead = out(stood.yaw, [wheels_ahead(stood.kind), 0.0]);
        let mid = [stood.c[0] + ahead[0], stood.c[1] + ahead[1]];
        let box_at = own(stood.yaw, [c[0] - mid[0], c[1] - mid[1]]);
        let box_turn = turn - stood.yaw;
        // (The box is square to the car: the half of it along the car.)
        let along = if box_turn.sin().abs() > 0.5 { [half[1], half[0]] } else { half };
        let shape = CarShape::whole(
            (box_at[0] - along[0], box_at[0] + along[0], box_at[1] - along[1], box_at[1] + along[1]),
            (d.ground_clearance as f64, d.height as f64),
        );
        let body = stood.kind.folder().body();
        let y = self.terrain.height(mid[0], mid[1]);
        let mut car = Car {
            obstacle: o,
            stood,
            home,
            box_at,
            box_turn,
            body,
            shape,
            slider: Slider::new(body, mid, stood.yaw, y, self.terrain),
            state: ContactState::default(),
            contacts: Vec::new(),
            pushes: Vec::new(),
            driven: false,
            still: 0.0,
            asleep: true,
            written: (mid, stood.yaw),
        };
        // What it already stands in (a bay's box is a little larger than its car, a corner may be in a
        // hedge's wall) does not push it: it is as if pressed in there.
        let mut state = ContactState::default();
        crate::contact::settle_into(&car.kin(), layout, o, &mut state);
        car.state = state;
        self.pushed.cars.push(car);
        Some(self.pushed.cars.len() - 1)
    }

    /// The speed of parked car `o` at a point [m/s].
    pub fn speed(&self, o: u32, p: &Point3<f64>) -> Vector3<f64> {
        let v = self.pushed.at(o).map_or([0.0; 2], |i| self.pushed.cars[i].slider.speed_at([p.x, p.z]));
        Vector3::new(v[0], 0.0, v[1])
    }

    /// Which face of parked car `o` a push along `n` (over the ground, away from it) is on.
    pub fn face(&self, o: u32, n: [f64; 2]) -> usize {
        self.pushed.at(o).map_or(0, |i| {
            let d = own(self.pushed.cars[i].slider.yaw, n);
            face_of(d[0], d[1])
        })
    }

    /// How far that face is pressed in [m].
    pub fn crush(&self, o: u32, face: usize) -> f64 {
        self.pushed.at(o).map_or(0.0, |i| self.pushed.cars[i].state.crush[0][face])
    }

    pub fn press(&mut self, o: u32, face: usize, crush: f64) {
        if let Some(i) = self.pushed.at(o) {
            self.pushed.cars[i].state.crush[0][face] = crush;
        }
    }
}

impl Car {
    /// As the contact sees a car.
    fn kin(&self) -> CarKin<'_> {
        let (y, _, rot) = self.pose();
        let mid = self.slider.mid(self.body);
        let s = &self.slider;
        CarKin {
            pose: Isometry3::from_parts(Translation3::new(mid[0], y, mid[1]), rot),
            cg: Point3::new(s.at[0], y + self.body.cg[1], s.at[1]),
            v: Vector3::new(s.v[0], 0.0, s.v[1]),
            w: Vector3::new(0.0, s.w, 0.0),
            shape: &self.shape,
            // (Its outline is one body: it has no wheel corner to let go.)
            soft: crate::contact::LEAST_SOFT,
        }
    }

    /// The ground's height under the middle of its wheelbase, how it rises (forward, right), and how
    /// the car is turned.
    fn pose(&self) -> (f64, [f64; 2], UnitQuaternion<f64>) {
        let (s, b) = (&self.slider, self.body);
        let (h, rise) = s.plane(b);
        let y = h - rise[0] * b.cg[0] - rise[1] * b.cg[2];
        let (f, r) = (s.out([1.0, 0.0]), s.out([0.0, 1.0]));
        let fwd = Vector3::new(f[0], rise[0], f[1]).normalize();
        let right = Vector3::new(r[0], rise[1], r[1]);
        let up = right.cross(&fwd).normalize();
        let rot = Rotation3::from_matrix_unchecked(Matrix3::from_columns(&[fwd, up, fwd.cross(&up)]));
        (y, rise, UnitQuaternion::from_rotation_matrix(&rot))
    }

    /// Where it is drawn: the middle of its footprint on the ground, and its turn.
    pub fn rest(&self) -> Rest {
        let (y, rise, q) = self.pose();
        let back = -wheels_ahead(self.stood.kind);
        let (mid, d) = (self.slider.mid(self.body), self.slider.out([back, 0.0]));
        Rest { base: [mid[0] + d[0], y + rise[0] * back, mid[1] + d[1]], q: [q.i, q.j, q.k, q.w] }
    }

    /// Its box now, as the layout has it.
    fn boxed(&self) -> Shape {
        let half = match self.home {
            Shape::Turned { half, .. } | Shape::Aabb { half, .. } => half,
            _ => [0.0; 2],
        };
        let (mid, d) = (self.slider.mid(self.body), self.slider.out(self.box_at));
        Shape::Turned { c: [mid[0] + d[0], mid[1] + d[1]], half, turn: self.slider.yaw + self.box_turn }
    }

    /// Its box's corners over the ground.
    fn corners(&self) -> [[f64; 2]; 4] {
        match self.boxed() {
            Shape::Turned { c, half, turn } => crate::layout::turned_corners(c, half, turn),
            _ => unreachable!("`boxed` gives a turned box"),
        }
    }

    /// Its box's corners as it was parked.
    fn home_corners(&self) -> [[f64; 2]; 4] {
        match self.home {
            Shape::Turned { c, half, turn } => crate::layout::turned_corners(c, half, turn),
            Shape::Aabb { c, half } => crate::layout::turned_corners(c, half, 0.0),
            _ => unreachable!("`meet` takes boxes alone"),
        }
    }

    /// Kinetic energy, and energy in gravity from height 0 [J].
    #[cfg(test)]
    pub fn energy(&self) -> (f64, f64) {
        self.slider.energy(self.body)
    }

    #[cfg(test)]
    pub fn mass(&self) -> f64 {
        self.body.mass
    }

    /// Its greatest crush on a side [m].
    #[cfg(test)]
    pub fn crush(&self) -> [f64; crate::contact::N_FACES] {
        self.state.crush[0]
    }

    fn write(&mut self, changes: &mut Changes) {
        self.written = (self.slider.mid(self.body), self.slider.yaw);
        changes.put(Id::car(&self.stood), What::Rest(self.rest()));
    }

    /// Whether it is somewhere else than where it was last written.
    fn has_moved(&self) -> bool {
        let (m, (w, yaw)) = (self.slider.mid(self.body), self.written);
        (m[0] - w[0]).hypot(m[1] - w[1]) > MOVED || (self.slider.yaw - yaw).abs() > MOVED
    }
}

impl Pushed {
    fn at(&self, o: u32) -> Option<usize> {
        self.cars.iter().position(|c| c.obstacle == o)
    }

    /// What a driven car's contacts push, pushed back with the same force.
    pub fn push_back(&mut self, contacts: &[ContactForce]) {
        self.turn_round(contacts, true);
    }

    fn turn_round(&mut self, contacts: &[ContactForce], driven: bool) {
        for f in contacts {
            if let Some(i) = self.at(f.obstacle) {
                let c = &mut self.cars[i];
                c.pushes.push(Push { at: f.point.coords, force: -f.force });
                c.asleep = false;
                c.driven |= driven;
            }
        }
    }

    /// Which cars have come to rest: still for long enough, with no driven car pushing, and those they
    /// lean on or that lean on them as well. (One of a pair alone would be woken by the other.)
    fn at_rest(&self) -> Vec<bool> {
        let mut rest: Vec<bool> = self.cars.iter().map(|c| c.asleep || (c.still >= STILL_FOR && !c.driven)).collect();
        let links: Vec<(usize, usize)> = (self.cars.iter().enumerate())
            .filter(|(_, c)| !c.asleep)
            .flat_map(|(i, c)| c.contacts.iter().filter_map(move |f| Some((i, self.at(f.obstacle)?))))
            .collect();
        while let Some(&(i, j)) = links.iter().find(|&&(i, j)| rest[i] != rest[j]) {
            (rest[i], rest[j]) = (false, false);
        }
        rest
    }

    /// Every car that is pushed or still moving, a tick further.
    pub fn step(&mut self, layout: &mut Layout, changes: &mut Changes, world: Option<&World>, terrain: &dyn Terrain, tick: u64, dt: f64) {
        if self.cars.iter().all(|c| c.asleep) {
            return;
        }
        // Their own contacts. (One that a car wakes on its way comes after it in the list or has had its
        // turn: then it moves from this tick's push and meets its own surroundings at the next.)
        let mut i = 0;
        while i < self.cars.len() {
            if !self.cars[i].asleep {
                let me = self.cars[i].obstacle;
                // Two parked cars that touch are one contact: that of the one that has it already.
                let skip: Vec<u32> = std::iter::once(me).chain(self.cars.iter().filter(|c| !c.asleep && c.state.touches(me)).map(|c| c.obstacle)).collect();
                let mut state = std::mem::take(&mut self.cars[i].state);
                let mut contacts = std::mem::take(&mut self.cars[i].contacts);
                let shape = self.cars[i].shape;
                let kin = CarKin { shape: &shape, ..self.cars[i].kin() };
                resolve_among(&kin, layout, &skip, &mut Others { pushed: self, world, terrain }, changes, &mut state, &mut contacts);
                self.turn_round(&contacts, false);
                let c = &mut self.cars[i];
                c.pushes.extend(contacts.iter().map(|f| Push { at: f.point.coords, force: f.force }));
                (c.state, c.contacts) = (state, contacts);
            }
            i += 1;
        }
        let mut lost = Vec::new();
        for (i, c) in self.cars.iter_mut().enumerate().filter(|(_, c)| !c.asleep) {
            // (Part of it over ground that is not in memory, a tile let go or the end of the bricks: it
            // stops where it is. The ground's own word for that is a depth, `NO_GROUND`.)
            let y = c.slider.ground[0];
            if c.corners().iter().any(|p| terrain.height_near(p[0], p[1], y) < 0.5 * m7_scene::world::NO_GROUND) {
                c.slider.stop();
            } else {
                c.slider.step(c.body, terrain, &c.pushes, dt);
            }
            if !c.slider.is_finite() {
                lost.push(i);
                continue;
            }
            let v = c.slider.v[0].hypot(c.slider.v[1]);
            c.still = if v < STILL && c.slider.w.abs() < STILL { c.still + dt } else { 0.0 };
            c.pushes.clear();
        }
        let rest = self.at_rest();
        for (c, rest) in self.cars.iter_mut().zip(rest).filter(|(c, _)| !c.asleep) {
            c.driven = false;
            if rest {
                c.slider.stop();
                (c.asleep, c.still) = (true, 0.0);
            }
            layout.moved(c.obstacle, c.boxed());
            if (c.asleep || tick % WRITTEN == 0) && c.has_moved() {
                c.write(changes);
            }
        }
        // (A step came to no number: back to its place.)
        for i in lost.into_iter().rev() {
            self.put_back(i, layout, changes);
        }
    }

    /// Car `i` as it was parked, unhurt.
    fn put_back(&mut self, i: usize, layout: &mut Layout, changes: &mut Changes) {
        let c = self.cars.remove(i);
        layout.moved(c.obstacle, c.home);
        let id = Id::car(&c.stood);
        if changes.get(id, At::Now).is_some() {
            changes.put(id, What::Home);
        }
    }

    /// All of them as they were parked.
    pub fn reset(&mut self, layout: &mut Layout, changes: &mut Changes) {
        while !self.cars.is_empty() {
            self.put_back(self.cars.len() - 1, layout, changes);
        }
    }

    /// Whether car `i`'s own place is free of the driven cars (their outlines' corners over the ground)
    /// and of the other pushed ones.
    fn home_is_free(&self, i: usize, driven: &[[[f64; 2]; 4]]) -> bool {
        let home = self.cars[i].home_corners();
        let others = self.cars.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, c)| c.corners());
        !driven.iter().copied().chain(others).any(|q| crate::parking::rects_overlap(&home, &q))
    }

    /// As they were parked, all whose places are free: the others stay where they are.
    pub fn reset_free(&mut self, driven: &[[[f64; 2]; 4]], layout: &mut Layout, changes: &mut Changes) {
        // (One that goes home may leave another's place.)
        while let Some(i) = (0..self.cars.len()).rev().find(|&i| self.home_is_free(i, driven)) {
            self.put_back(i, layout, changes);
        }
    }

    /// Those that stand where a car is put down (its outline's corners over the ground), as they were
    /// parked, and with each whoever stands in its place. One that would stand in the car there too stays:
    /// it was pushed a little way, and touches the car as it did.
    pub fn make_room(&mut self, corners: &[[f64; 2]; 4], layout: &mut Layout, changes: &mut Changes) {
        use crate::parking::rects_overlap;
        let in_it: Vec<u32> = self.cars.iter().filter(|c| rects_overlap(&c.corners(), corners)).map(|c| c.obstacle).collect();
        for o in in_it {
            let Some(first) = self.at(o) else { continue };
            let mut go = vec![first];
            let mut k = 0;
            while k < go.len() {
                let home = self.cars[go[k]].home_corners();
                let there = (0..self.cars.len()).filter(|j| !go.contains(j) && rects_overlap(&home, &self.cars[*j].corners()));
                go.extend(there.collect::<Vec<_>>());
                k += 1;
            }
            if go.iter().any(|&i| rects_overlap(&self.cars[i].home_corners(), corners)) {
                continue;
            }
            go.sort_unstable();
            for i in go.into_iter().rev() {
                self.put_back(i, layout, changes);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::shaping::RawInput;
    use crate::layout::{Obstacle, ObstacleGrid, ParkedCar};
    use crate::sim::{Sim, DT};
    use std::sync::Arc;

    /// A plane that rises by `0` along x, and as slippery as `1` says.
    #[derive(Debug)]
    struct Plane(f64, f64);
    impl Terrain for Plane {
        fn height(&self, x: f64, _z: f64) -> f64 {
            self.0 * x
        }
        fn mu_scale(&self, _x: f64, _z: f64) -> f64 {
            self.1
        }
    }

    fn kind(name: &str) -> VehicleKind {
        VehicleKind::parse(name).unwrap()
    }

    /// The player's car on a plane, and vehicles parked on it: (kind, place, heading).
    fn on_a_plane(ground: Plane, parked: &[(&str, [f64; 2], f64)], more: &[Obstacle]) -> Sim {
        let mut sim = Sim::new();
        let mut l = Layout { spawn: ([-60.0, 0.0], 0.0), ..Default::default() };
        for &(k, at, yaw) in parked {
            l.parked.push(ParkedCar { c: at, yaw, kind: kind(k), colour: 0, at });
            l.obstacles.push(vehicle_kinds::obstacle(kind(k), at, yaw));
        }
        l.obstacles.extend_from_slice(more);
        l.grid = Some(ObstacleGrid::build(&l.obstacles));
        sim.layout = l;
        sim.terrain = Arc::new(ground);
        for c in &mut sim.cars {
            c.car.set_terrain(sim.terrain.clone());
        }
        sim.reset_cones();
        sim.reset_to_start(0);
        sim
    }

    /// The car set going at (x, z), its nose at `yaw`, at `v` [m/s], clutch in.
    fn go(sim: &mut Sim, p: [f64; 2], yaw: f64, v: f64) {
        sim.teleport(0, p, yaw);
        sim.cars[0].car.set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
    }

    fn coast() -> RawInput {
        RawInput { clutch: 1.0, ..Default::default() }
    }

    /// Kinetic energy of the driven car, turning in yaw and all [J].
    fn kinetic(sim: &Sim) -> f64 {
        let c = &sim.cars[0].car;
        let (m, i) = (c.info().total_mass, c.info().sprung_inertia[(1, 1)]);
        0.5 * m * c.velocity().norm_squared() + 0.5 * i * c.angular_velocity().y.powi(2)
    }

    /// On ice (next to no grip) nothing but the hit acts: what the driven car loses the parked one
    /// gets, and the energy of the two only falls, by what both are crushed.
    #[test]
    fn a_hit_shares_the_momentum_and_makes_no_energy() {
        for (what, yaw, z) in [("its side", std::f64::consts::FRAC_PI_2, 0.0), ("its tail", 0.0, 0.0), ("its tail, off centre", 0.1, 0.7), ("its corner", 0.8, 0.4)] {
            for v in [2.0, 8.0, 20.0] {
                let mut sim = on_a_plane(Plane(0.0, 0.001), &[("lepre", [0.0, z], yaw)], &[]);
                go(&mut sim, [-6.0, 0.0], 0.0, v);
                let m = sim.cars[0].car.info().total_mass;
                // (From the last tick before the hit to 0.1 s after it: the driven car's own drag on the way
                // there and back is not the hit's.)
                let (mut p0, mut e0) = (m * sim.cars[0].car.velocity(), kinetic(&sim));
                let (mut top, mut touched, mut since) = (f64::MIN, 0, 0);
                for _ in 0..(12.0 / v / DT) as usize {
                    if touched == 0 {
                        top = f64::MIN;
                        (p0, e0) = (m * sim.cars[0].car.velocity(), kinetic(&sim));
                    }
                    sim.tick(&coast());
                    since = if touched == 0 || !sim.cars[0].contacts.is_empty() { 0 } else { since + 1 };
                    if since > 100 {
                        break;
                    }
                    let e = kinetic(&sim) + sim.pushed.cars.iter().map(|c| c.energy().0).sum::<f64>();
                    top = top.max(e);
                    touched += !sim.cars[0].contacts.is_empty() as usize;
                }
                let c = &sim.pushed.cars[0];
                let (vd, vp) = (sim.cars[0].car.velocity(), c.slider.v);
                let p1 = [m * vd.x + c.mass() * vp[0], m * vd.z + c.mass() * vp[1]];
                let e1 = kinetic(&sim) + c.energy().0;
                println!(
                    "{what} at {v} m/s: {touched} ms of contact; driven {:.2}, parked {:.2} m/s; momentum {:.0} -> {:.0}, {:.0} N s; energy {:.1} -> {:.1} kJ (most {:.1}); crush {:.2?} and {:.2?}",
                    vd.x, vp[0], p0.x, p1[0], p1[1], e0 / 1e3, e1 / 1e3, top / 1e3, sim.cars[0].contact_state.max_crush(), c.crush()
                );
                assert!(touched > 5 && vp[0] > 0.2 * v, "{what}");
                assert!((p1[0] - p0.x).abs() < 0.03 * p0.x && p1[1].abs() < 0.03 * p0.x, "{what} at {v}: {p1:?} of {p0:?}");
                assert!(top < e0 * 1.01 && e1 < e0, "{what} at {v}: {top} of {e0}");
            }
        }
    }

    /// Pushed against a wall it is held between the two: nothing goes through, nothing is made.
    #[test]
    fn a_car_against_a_wall_is_held_by_it() {
        for gap in [0.05, 1.5] {
            // (Tail to the driven car, nose to a wall 0.2 m thick.)
            let len = kind("lepre").dims().x as f64;
            let x = 0.5 * len + gap;
            let wall = Obstacle { shape: Shape::Segment { a: [x + 0.1, -8.0], b: [x + 0.1, 8.0], r: 0.1, y: [-1.0, 3.0] }, kind: ObstacleKind::Wall };
            let mut sim = on_a_plane(Plane(0.0, 1.0), &[("lepre", [0.0, 0.0], 0.0)], &[wall]);
            go(&mut sim, [-6.0, 0.0], 0.0, 12.0);
            let e0 = kinetic(&sim);
            let mut top = f64::MIN;
            for _ in 0..4000 {
                sim.tick(&coast());
                top = top.max(kinetic(&sim) + sim.pushed.cars.iter().map(|c| c.energy().0).sum::<f64>());
            }
            let c = &sim.pushed.cars[0];
            let nose = c.corners().iter().map(|p| p[0]).fold(f64::MIN, f64::max);
            let v = sim.cars[0].car.velocity();
            println!("{gap} m from the wall: nose {:.2} m past it, crush {:.2?}; driven car {:.2} at {:.2} m/s", nose - x, c.crush(), sim.cars[0].contact_state.max_crush(), v.x);
            assert!(nose - x <= c.crush()[0] + 0.06, "{} m into the wall", nose - x);
            // (It rolls back from it, clutch in: the springing back of what was crushed.)
            assert!(top < 1.01 * e0 && v.x > -1.5 && v.x < 0.1 && c.asleep, "{top} of {e0} J; {v:?}");
        }
    }

    /// One parked car pushes the next; the pair is one contact, whichever of them has it.
    #[test]
    fn a_row_of_cars_passes_the_push_on() {
        let row = [("lepre", [0.0, 0.0], 0.0), ("codamozza", [5.0, 0.1], 0.0), ("piera", [9.5, -0.1], 0.0)];
        let mut sim = on_a_plane(Plane(0.0, 0.001), &row, &[]);
        go(&mut sim, [-6.0, 0.0], 0.0, 15.0);
        let m = sim.cars[0].car.info().total_mass;
        let (p0, e0) = (m * sim.cars[0].car.velocity().x, kinetic(&sim));
        let mut top = f64::MIN;
        for _ in 0..2500 {
            sim.tick(&coast());
            top = top.max(kinetic(&sim) + sim.pushed.cars.iter().map(|c| c.energy().0).sum::<f64>());
        }
        let p1 = m * sim.cars[0].car.velocity().x + sim.pushed.cars.iter().map(|c| c.mass() * c.slider.v[0]).sum::<f64>();
        let v: Vec<f64> = sim.pushed.cars.iter().map(|c| c.slider.v[0]).collect();
        println!("driven {:.2}, the row {v:.2?} m/s; momentum {p0:.0} -> {p1:.0}; energy {:.1} -> most {:.1} kJ", sim.cars[0].car.velocity().x, e0 / 1e3, top / 1e3);
        assert_eq!(sim.pushed.cars.len(), 3);
        assert!((p1 - p0).abs() < 0.04 * p0 && top < 1.01 * e0);
        assert!(v.windows(2).all(|w| w[0] <= w[1] + 0.05), "{v:?}");
    }

    /// Cars left pressed together against a wall come to rest together, and stay asleep.
    #[test]
    fn a_row_against_a_wall_comes_to_rest() {
        let wall = Obstacle { shape: Shape::Aabb { c: [12.0, 0.0], half: [0.5, 10.0] }, kind: ObstacleKind::Wall };
        let mut sim = on_a_plane(Plane(0.0, 1.0), &[("lepre", [4.0, 0.0], 0.0), ("codamozza", [8.5, 0.1], 0.0)], &[wall]);
        go(&mut sim, [-3.0, 0.0], 0.0, 16.0);
        let brake = RawInput { clutch: 1.0, brake: 1.0, ..Default::default() };
        for k in 0..6000 {
            sim.tick(&if k < 600 { coast() } else { brake });
        }
        sim.teleport(0, [-40.0, 0.0], 0.0);
        for _ in 0..2000 {
            sim.tick(&brake);
        }
        assert_eq!(sim.pushed.cars.len(), 2);
        for _ in 0..1500 {
            sim.tick(&brake);
            assert!(sim.pushed.cars.iter().all(|c| c.asleep), "{:?}", sim.pushed.cars.iter().map(|c| (c.asleep, c.still, c.contacts.len())).collect::<Vec<_>>());
        }
    }

    /// Reset where it stands against a car it pushed a little way, the car is not put back into it; nor
    /// does the start of a run put one there. One pushed well away goes home.
    #[test]
    fn a_car_is_not_put_back_into_another() {
        let mut sim = on_a_plane(Plane(0.0, 1.0), &[("codamozza", [6.0, 0.0], std::f64::consts::FRAC_PI_2)], &[]);
        go(&mut sim, [2.0, 0.0], 0.0, 5.0);
        let brake = RawInput { clutch: 1.0, brake: 1.0, ..Default::default() };
        for k in 0..4000 {
            sim.tick(&if k < 400 { coast() } else { brake });
        }
        let at = sim.pushed.cars[0].slider.at[0];
        let mine = sim.cars[0].car.chassis_pose().translation.vector;
        assert!(at > 6.1, "pushed to {at}");
        // (Put down with its nose a centimetre in the car's side, whatever gap the hit left.)
        let nose = sim.driven_corners()[0].iter().map(|p| p[0]).fold(f64::MIN, f64::max);
        let side = sim.pushed.cars[0].corners().iter().map(|p| p[0]).fold(f64::MAX, f64::min);
        sim.teleport(0, [mine.x + side - nose + 0.01, mine.z], 0.0);
        sim.reset_in_place(0);
        sim.reset_parked_free();
        assert_eq!(sim.pushed.cars.len(), 1, "it stays");
        for _ in 0..500 {
            sim.tick(&brake);
        }
        let crush = sim.cars[0].contact_state.max_crush();
        assert!(crush < 0.02 && sim.cars[0].car.velocity().norm() < 0.2, "{crush} m");
        sim.teleport(0, [-20.0, 0.0], 0.0);
        sim.reset_parked_free();
        assert!(sim.pushed.cars.is_empty());
    }

    /// Put down on a car that was pushed out of its place by another, which stands there now: both go home.
    #[test]
    fn who_stands_in_its_place_goes_home_with_it() {
        let mut sim = on_a_plane(Plane(0.0, 1.0), &[("lepre", [0.0, 0.0], 0.0), ("codamozza", [4.6, 0.0], 0.0)], &[]);
        go(&mut sim, [-7.0, 0.0], 0.0, 20.0);
        let brake = RawInput { clutch: 1.0, brake: 1.0, ..Default::default() };
        for k in 0..6000 {
            sim.tick(&if k < 500 { coast() } else { brake });
        }
        let (a, b) = (&sim.pushed.cars[0], &sim.pushed.cars[1]);
        assert!(crate::parking::rects_overlap(&a.corners(), &b.home_corners()), "{:?}", a.slider.at);
        let at = b.slider.at;
        sim.teleport(0, at, 0.0);
        assert!(sim.pushed.cars.is_empty(), "{} left, put down at {at:?}", sim.pushed.cars.len());
    }

    /// Ground on one side of x = 0 only, as at the end of the bricks or of the tiles in memory.
    #[derive(Debug)]
    struct Edge;
    impl Terrain for Edge {
        fn height(&self, x: f64, _z: f64) -> f64 {
            if x < 0.0 { 0.0 } else { m7_scene::world::NO_GROUND }
        }
    }

    /// Pushed to where there is no ground, a car stops at the edge of it.
    #[test]
    fn a_car_stops_where_the_ground_ends() {
        let mut sim = on_a_plane(Plane(0.0, 0.2), &[("codamozza", [-6.0, 0.0], 0.0)], &[]);
        go(&mut sim, [-14.0, 0.0], 0.0, 12.0);
        for _ in 0..500 {
            sim.tick(&coast());
        }
        assert!(sim.pushed.cars[0].slider.v[0] > 1.0);
        let Sim { pushed, layout, changes, .. } = &mut sim;
        for t in 0..4000 {
            pushed.step(layout, changes, None, &Edge, t, DT);
            let s = &pushed.cars[0].slider;
            assert!(s.v[0].hypot(s.v[1]) < 12.0 && s.ground == [0.0; 4], "{s:?}");
        }
        let c = &pushed.cars[0];
        let front = c.corners().iter().map(|p| p[0]).fold(f64::MIN, f64::max);
        assert!(c.asleep && front > -0.01 && front < 0.02, "{front}");
    }

    /// On a slope of ten degrees a car that is hit slides, stops and stays; one that nobody touches is
    /// not even looked at.
    #[test]
    fn on_a_slope_it_stops_and_stays() {
        let slope = 10f64.to_radians().tan();
        for yaw in [0.0, std::f64::consts::FRAC_PI_2, 2.5] {
            let mut sim = on_a_plane(Plane(slope, 1.0), &[("lepre", [0.0, 0.0], yaw), ("bus", [0.0, 12.0], yaw)], &[]);
            // (down the slope into it, from above)
            go(&mut sim, [5.0, 0.0], std::f64::consts::PI, 6.0);
            let brake = RawInput { clutch: 1.0, brake: 1.0, ..Default::default() };
            for k in 0..8000 {
                sim.tick(&if k < 500 { coast() } else { brake });
            }
            assert_eq!(sim.pushed.cars.len(), 1, "the other was never touched");
            let at = sim.pushed.cars[0].slider.at;
            let down = -at[0];
            sim.teleport(0, [40.0, 0.0], 0.0);
            for _ in 0..5000 {
                sim.tick(&brake);
            }
            let c = &sim.pushed.cars[0];
            let crept = (c.slider.at[0] - at[0]).hypot(c.slider.at[1] - at[1]);
            println!("at {yaw:.1}: pushed {down:.2} m down, then moves {:.1} mm in 5 s, asleep {}", crept * 1e3, c.asleep);
            assert!(down > 0.1 && crept < 0.01 && c.asleep, "{down} m, {crept} m");
        }
    }

    /// Its obstacle goes with it and is found where it is; put back, all is as it was.
    #[test]
    fn it_is_solid_where_it_went_and_goes_back_home() {
        let mut sim = on_a_plane(Plane(0.0, 1.0), &[("codamozza", [14.0, 0.0], std::f64::consts::FRAC_PI_2)], &[]);
        let home = crate::world_store::bits(&sim.layout.obstacles[0]);
        let from = sim.changes.seq();
        go(&mut sim, [6.0, 0.0], 0.0, 18.0);
        for _ in 0..6000 {
            sim.tick(&coast());
        }
        let c = &sim.pushed.cars[0];
        assert!(c.asleep && c.slider.at[0] > 16.0, "{:?}", c.slider);
        let (at, id) = (c.slider.at, Id::car(&c.stood));
        assert!(sim.layout.grid.as_ref().unwrap().query(at[0], at[1]).contains(&0));
        let Some(What::Rest(r)) = sim.changes.get(id, At::Now) else { panic!("not written") };
        assert!((r.base[0] - at[0]).hypot(r.base[2] - at[1]) < 0.6 && sim.changes.seq() > from);
        // Put on the spot where it is, the car sends it home; so does a restart.
        for restart in [false, true] {
            match restart {
                false => sim.teleport(0, at, 0.0),
                true => sim.reset_parked(),
            }
            assert!(sim.pushed.cars.is_empty());
            assert_eq!(crate::world_store::bits(&sim.layout.obstacles[0]), home);
            assert_eq!(sim.changes.get(id, At::Now), Some(&What::Home));
        }
    }

    /// The cars of the lot are found by their bays.
    #[test]
    fn every_car_of_the_lot_can_be_pushed() {
        let sim = Sim::new();
        let mut pushed = Pushed::default();
        let mut n = 0;
        for (o, _) in sim.layout.obstacles.iter().enumerate().filter(|(_, ob)| ob.kind == ObstacleKind::ParkedCar) {
            let mut others = Others { pushed: &mut pushed, world: None, terrain: sim.terrain.as_ref() };
            let i = others.meet(&sim.layout, o as u32).unwrap_or_else(|| panic!("obstacle {o}"));
            let (c, home) = (&pushed.cars[i], sim.layout.obstacles[o].shape);
            let p = &sim.layout.parked[n];
            assert_eq!((c.stood.kind, c.stood.c), (p.kind, p.at), "obstacle {o}");
            let (Shape::Aabb { c: a, half }, Shape::Turned { c: b, half: h, turn }) = (home, c.boxed()) else { panic!() };
            assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9 && half == h && turn.abs() < 1e-12, "{home:?} {:?}", c.boxed());
            n += 1;
        }
        assert_eq!(n, sim.layout.parked.len());
    }

    /// The self-test's drive into a parked car of the lot, tail on, by the momentum: while the two are together
    /// what they have between them is what the driven car brought, less what the ground took by
    /// the brakes and the tyres of both.
    #[test]
    fn the_self_tests_parked_car_by_hand() {
        let mut sim = Sim::new();
        let pc = *sim.layout.parked.iter().find(|p| p.c[1] > 50.0).unwrap();
        sim.teleport(0, [pc.c[0], 44.0], -std::f64::consts::FRAC_PI_2);
        sim.cars[0].car.set_motion(Vector3::new(12.0, 0.0, 0.0), Vector3::zeros());
        let (m, mut p0, mut t, mut push, mut peak) = (sim.cars[0].car.info().total_mass, 0.0, 0, 0.0, 0.0f64);
        for _ in 0..3000 {
            if t == 0 {
                p0 = m * sim.cars[0].car.velocity().z;
            }
            sim.tick(&RawInput { brake: if t > 0 { 1.0 } else { 0.0 }, clutch: 1.0, ..Default::default() });
            let f: f64 = sim.cars[0].contacts.iter().map(|c| -c.force.z).sum();
            (push, peak) = (push + f * DT, peak.max(f));
            t += (t > 0 || f != 0.0) as usize;
            if t > 5 && f == 0.0 {
                break;
            }
        }
        let c = &sim.pushed.cars[0];
        let (v, w) = (sim.cars[0].car.velocity().z, c.slider.v[1]);
        println!(
            "{:?}, {:.0} kg, met by {m:.0} kg at {:.2} m/s: together {:.2} m/s by hand; apart after {t} ms at {v:.2} and {w:.2} m/s; momentum {p0:.0} -> {:.0} + {:.0} N s, pushed with {push:.0} N s, at most {:.1} kN",
            c.stood.kind, c.mass(), p0 / m, p0 / (m + c.mass()), m * v, c.mass() * w, peak / 1e3
        );
        // (No more than their weight on dry asphalt for as long as they touched, either way: the driven car's
        // wheels still turn as fast as before the hit and push it on until the brakes have stopped them.)
        let ground = 9.81 * t as f64 * DT;
        let (own, other) = (p0 - push - m * v, push - c.mass() * w);
        assert!(own.abs() < 1.1 * m * ground, "the driven car lost {own:.0} N s to the ground");
        assert!(other.abs() < 1.1 * c.mass() * ground, "the parked one {other:.0} N s");
        assert!(v <= w + 0.01);
    }

    /// What sliding cars cost a tick: run it alone on a quiet machine
    /// (`cargo test --release -p m7-app --bin 7m -- --ignored what_sliding_cars_cost --nocapture`).
    #[test]
    #[ignore = "a timing: alone, on a quiet machine"]
    fn what_sliding_cars_cost() {
        for (n, row) in [(0, false), (1, false), (5, false), (5, true)] {
            // (Apart from each other, or bumper to bumper; pushed again as soon as they are slow.)
            let gap = if row { kind("lepre").dims().x as f64 + 0.02 } else { 12.0 };
            let cars: Vec<_> = (0..n).map(|k| ("lepre", [gap * k as f64, 30.0], 0.0)).collect();
            let mut sim = on_a_plane(Plane(0.0, 1.0), &cars, &[]);
            sim.teleport(0, [0.0, -30.0], 0.0);
            for o in 0..n as u32 {
                Others { pushed: &mut sim.pushed, world: None, terrain: sim.terrain.as_ref() }.meet(&sim.layout, o);
            }
            let (ticks, mut spent, mut awake) = (20_000, 0.0, 0);
            for _ in 0..ticks {
                for c in &mut sim.pushed.cars {
                    if c.slider.v[0].hypot(c.slider.v[1]) < 1.0 {
                        (c.slider.v, c.asleep) = ([3.0, 1.0], false);
                    }
                }
                awake += sim.pushed.cars.iter().filter(|c| !c.asleep).count();
                let t = bevy::platform::time::Instant::now();
                sim.tick(&coast());
                spent += t.elapsed().as_secs_f64();
            }
            println!("{n} sliding{}: {:.2} us a tick ({:.1} awake)", if row { " in a row" } else { "" }, spent / ticks as f64 * 1e6, awake as f64 / ticks as f64);
        }
    }
}
