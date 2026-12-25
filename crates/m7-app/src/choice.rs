//! What each view shows of the scene: one pass over the lists of things Bevy found in a
//! view, and in its shadow cascades, that keeps what the quality level's rules
//! (`levels::Level`: `detail`, `Casters`) allow by how visible each brick is to that view.
//!
//! Visible is distance and line of sight. The distance is measured from the car the view
//! follows for the detail, and from its eye for the rest. The line of sight (`sight`) is from
//! its eye, over the scene's ground. As much of it is asked in a frame as `READS` allows, and
//! an answer counts while the eye is near where it was asked from (`HOLDS`): a brick without
//! an answer is seen, so a view that jumps shows everything at once.
//!
//! The bricks (meshes on their entities) are shared: they are built and uploaded once, every
//! detail of them, and each view picks from them. So a view that comes, goes or moves builds
//! nothing, and two views may show one place in two details.

use crate::levels::Cast;
use crate::place::{Area, Chosen, Place};
use crate::views::Follows;
use bevy::camera::visibility::{CascadesVisibleEntities, VisibilitySystems, VisibleEntities};
use bevy::camera::primitives::Aabb;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use crate::sight::Openings;
use std::any::TypeId;

/// Heights of the ground read for each view's lines of sight in a frame. An assumed figure,
/// timed by `what_the_lines_of_sight_cost`.
const READS: usize = 10_000;
/// An answer counts while the eye is within this of where it was asked from [m]: the ground
/// hides with 2 m to spare (`sight`). It is asked again from half as far. An assumed figure.
const HOLDS: f64 = 4.0;
/// A brick shown near stays so this much farther out [m]: a car standing or turning about on
/// the edge does not switch it to and fro. An assumed figure, half a terrain piece.
pub const HYSTERESIS: f64 = 16.0;

/// A brick of the scene, on its mesh's entity: what the rules ask of it.
#[derive(Component, Clone, Copy, Debug)]
pub struct Brick {
    pub casts: Cast,
}

/// What a view knows of the bricks, kept from frame to frame.
#[derive(Component, Default)]
pub struct Known {
    places: Chosen,
    /// What is out of its sight, and whose shadow is too.
    pictures: Answers,
    shades: Answers,
    /// The sun's direction, and the shadows' reach, that `shades` was asked for.
    sun: Option<([f64; 3], f64)>,
}

/// Answers of the line of sight, by brick: whether it is hidden, and the eye it was asked from.
#[derive(Default)]
struct Answers {
    of: HashMap<Entity, ([f64; 3], bool)>,
    /// Where the next round of questions begins.
    next: usize,
}

fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2])
}

impl Answers {
    /// Asks `ask` of the bricks in `list` whose answers grow old, while `go` allows.
    fn renew(&mut self, list: &[Entity], eye: [f64; 3], mut go: impl FnMut() -> bool, mut ask: impl FnMut(Entity) -> Option<bool>) {
        for _ in 0..list.len() {
            if !go() {
                break;
            }
            self.next = (self.next + 1) % list.len();
            let e = list[self.next];
            if self.of.get(&e).is_some_and(|a| apart(a.0, eye) < 0.5 * HOLDS) {
                continue;
            }
            if let Some(h) = ask(e) {
                self.of.insert(e, (eye, h));
            }
        }
    }

    fn hidden(&self, e: Entity, eye: [f64; 3]) -> bool {
        self.of.get(&e).is_some_and(|a| a.1 && apart(a.0, eye) < HOLDS)
    }
}

/// The openings of the grounds in memory (`sight::Openings`): the scene's, or a world tile's
/// by its cell. The ground they were made for is known by its weak reference.
#[derive(Default)]
pub struct Grounds(HashMap<(u32, u32), (std::sync::Weak<dyn std::any::Any + Send + Sync>, Openings)>);

impl Grounds {
    /// Brings them up to date with the grounds loaded: one world tile a frame, whose ground
    /// hides nothing before.
    fn follow(&mut self, sim: &crate::sim::Sim) {
        type Ground = std::sync::Arc<dyn std::any::Any + Send + Sync>;
        let tiles: Vec<_> = sim.world.iter().flat_map(|w| w.terrain.loaded().into_iter().filter_map(|c| w.tile(c))).collect();
        let there: Vec<((u32, u32), Ground, &m7_scene::SceneTerrain)> = match &sim.road {
            Some(r) => vec![((0, 0), r.terrain.clone() as Ground, &*r.terrain)],
            None => tiles.iter().map(|t| ((t.cell.i, t.cell.j), t.clone() as Ground, &t.terrain)).collect(),
        };
        let same = |o: &std::sync::Weak<dyn std::any::Any + Send + Sync>, g: &Ground| std::sync::Weak::ptr_eq(o, &std::sync::Arc::downgrade(g));
        self.0.retain(|k, o| there.iter().any(|(t, g, _)| t == k && same(&o.0, g)));
        if let Some((k, g, t)) = there.iter().find(|t| !self.0.contains_key(&t.0)) {
            self.0.insert(*k, (std::sync::Arc::downgrade(g), Openings::of(t)));
        }
    }
}

/// The ground distance from `p` to the box `area` [x0, x1, z0, z1] [m].
pub fn distance(area: Area, p: [f64; 2]) -> f64 {
    (p[0] - p[0].clamp(area[0], area[1])).hypot(p[1] - p[1].clamp(area[2], area[3]))
}

/// Whether the place over `area` is shown near from `p` with near reaching `reach` m (`None`:
/// everywhere), given whether it `was`.
pub fn near(area: Area, p: [f64; 2], reach: Option<f32>, was: bool) -> bool {
    reach.is_none_or(|r| distance(area, p) <= r as f64 + if was { HYSTERESIS } else { 0.0 })
}

/// Whether a thing at `d` m from a view's eye casts a shadow in that view.
pub fn casts(rule: Cast, d: f64) -> bool {
    match rule {
        Cast::Never => false,
        Cast::Always => true,
        Cast::Within(r) => d <= r as f64,
    }
}

/// The box the shadow of what stands over `area` up to `top` falls in, itself included: along
/// the light's travel `light` (unit, y down) until it meets the ground `y`, no farther than
/// `reach` m. Lines `STEP` apart along the box's edge are followed.
pub fn shade(y: impl Fn(f64, f64) -> f64, area: Area, top: f64, light: [f64; 3], reach: f64) -> [f64; 4] {
    const STEP: f64 = 16.0;
    let flat = light[0].hypot(light[2]);
    if flat < 1e-6 {
        return area;
    }
    let (ux, uz, drop) = (light[0] / flat, light[2] / flat, (-light[1]).max(0.0) / flat);
    let mut far = 0.0f64;
    let n = |a: f64, b: f64| ((b - a) / STEP).ceil().max(1.0) as usize;
    let (nx, nz) = (n(area[0], area[1]), n(area[2], area[3]));
    for (i, k) in (0..=nx).flat_map(|i| [(i, 0), (i, nz)]).chain((0..=nz).flat_map(|k| [(0, k), (nx, k)])) {
        let x = area[0] + (area[1] - area[0]) * i as f64 / nx as f64;
        let z = area[2] + (area[3] - area[2]) * k as f64 / nz as f64;
        let mut s = 0.0;
        // (below the ground only 2 m down: `sight`'s own clearance)
        while s < reach && y(x + s * ux, z + s * uz) - 2.0 < top - s * drop {
            s += STEP;
        }
        far = far.max(s.min(reach));
    }
    let (dx, dz) = (far * ux, far * uz);
    [area[0] + dx.min(0.0), area[1] + dx.max(0.0), area[2] + dz.min(0.0), area[3] + dz.max(0.0)]
}

/// Where the car a view follows is, as it is shown (in a replay the replayed one).
pub(crate) fn followed(sim: &crate::sim::Sim, rewind: &crate::telemetry::Rewind, car: usize) -> Option<[f64; 2]> {
    let c = sim.cars.get(car)?;
    Some(match rewind.shown_of(car) {
        Some(s) => [s.world[0], s.world[2]],
        None => {
            let p = c.car.chassis_pose().translation.vector;
            [p.x, p.z]
        }
    })
}

/// The box [x0, x1, z0, z1] of a brick's mesh in the world, and its top.
fn boxed(at: &GlobalTransform, bb: &Aabb) -> ([f64; 4], f64) {
    let c = crate::origin::to_world(at.translation() + Vec3::from(bb.center));
    let h = Vec3::from(bb.half_extents).as_dvec3();
    ([c[0] - h.x, c[0] + h.x, c[2] - h.z, c[2] + h.z], c[1] + h.y)
}

/// Keep in every view's lists what its rules allow (the module's words).
#[allow(clippy::type_complexity)]
pub fn choose(
    mut commands: Commands,
    (sim, rewind, place): (Res<crate::SimRes>, Res<crate::telemetry::Rewind>, Option<Res<crate::view_place::ViewPlace>>),
    bricks: Query<(&Brick, Option<&Place>, &GlobalTransform, &Aabb)>,
    mut views: Query<(Entity, &Follows, &Camera, Option<&Projection>, &GlobalTransform, &mut VisibleEntities, Option<&mut Known>)>,
    mut suns: Query<(&DirectionalLight, &GlobalTransform, &mut CascadesVisibleEntities)>,
    mut grounds: Local<Grounds>,
) {
    if bricks.is_empty() {
        return;
    }
    let sim = &sim.0;
    grounds.follow(sim);
    let grounds = &grounds.0;
    let level = crate::quality::current().level();
    let reads = std::cell::Cell::new(0);
    // (the grid's height and with the openings; no ground, no hiding)
    let grid = |x: f64, z: f64| {
        reads.set(reads.get() + 1);
        let none = m7_scene::world::NO_GROUND;
        match (&sim.road, &sim.world) {
            (Some(r), _) => grounds.get(&(0, 0)).map_or((none, none), |o| {
                let y = r.terrain.grid().sample(x, z);
                (y, o.1.ground(x, z, y))
            }),
            (_, Some(w)) => w.terrain.tile_at(x, z).and_then(|t| Some((t.terrain.grid().sample(x, z), grounds.get(&(t.cell.i, t.cell.j))?))).map_or((none, none), |(y, o)| (y, o.1.ground(x, z, y))),
            _ => (none, none),
        }
    };
    let ground = |x: f64, z: f64| grid(x, z).1;
    let sun = suns.iter().find(|s| s.0.shadow_maps_enabled).map(|s| s.1.forward().as_dvec3().to_array());
    let reach = crate::quality::current().shadow().map_or(0.0, |s| s.distance as f64);
    for (view, follows, camera, projection, at, mut seen, known) in &mut views {
        if !camera.is_active {
            continue;
        }
        let Some(mut known) = known else {
            // (from the next frame on; in this one the whole chunks)
            commands.entity(view).insert(Known::default());
            seen.get_mut(TypeId::of::<Mesh3d>()).retain(|e| bricks.get(*e).map_or(true, |b| b.1.is_none_or(|p| p.within.is_empty())));
            continue;
        };
        let known = &mut *known;
        let eye = crate::origin::to_world(at.translation());
        // (A held place, `view_place`, is where the view is: its near detail is there.)
        let car = crate::view_place::held(place.as_deref()).or_else(|| followed(sim, &rewind, follows.car)).unwrap_or([eye[0], eye[2]]);
        // The detail and the size of the pieces, by the distance to the car.
        known.places = known.places.next(bricks.iter().filter_map(|b| b.1), |a, was| near(a, car, level.near, was), |a| distance(a, car) <= crate::place::OPEN);
        let shown = |p: &Place| known.places.shows(p);
        let seen = seen.get_mut(TypeId::of::<Mesh3d>());
        seen.retain(|e| bricks.get(*e).map_or(true, |b| b.1.is_none_or(shown)));
        for (_, _, mut lists) in &mut suns {
            for list in lists.entities.get_mut(&view).into_iter().flatten() {
                list.entities.retain(|e| {
                    bricks.get(*e).map_or(true, |(brick, place, at, bb)| place.is_none_or(shown) && casts(brick.casts, distance(boxed(at, bb).0, [eye[0], eye[2]])))
                });
            }
        }
        // The lines of sight: first of what is in the picture, then of what casts into it.
        // From under the ground, in a tunnel or by its mouth nothing is hidden; nor in a map,
        // which looks straight down on every spot.
        if matches!(projection, Some(Projection::Orthographic(_))) || grid(eye[0], eye[2]).0 > eye[1] || grounds.values().any(|o| o.1.at(eye[0], eye[2])) {
            continue;
        }
        if known.pictures.of.len() + known.shades.of.len() > 4 * bricks.iter().len() {
            known.pictures.of.retain(|e, _| bricks.contains(*e));
            known.shades.of.retain(|e, _| bricks.contains(*e));
        }
        reads.set(0);
        let go = || reads.get() < READS;
        let out = |area: [f64; 4], top: f64| !grounds.values().any(|o| o.1.bored(area)) && crate::sight::hidden(ground, eye, area, top);
        known.pictures.renew(seen, eye, go, |e| bricks.get(e).ok().map(|(_, _, at, bb)| boxed(at, bb)).map(|(area, top)| out(area, top)));
        seen.retain(|e| !known.pictures.hidden(*e, eye));
        let Some(light) = sun else { continue };
        if known.sun.is_none_or(|s| apart(s.0, light) > 0.01 || s.1 != reach) {
            known.shades = Answers::default();
            known.sun = Some((light, reach));
        }
        for (_, _, mut lists) in &mut suns {
            for list in lists.entities.get_mut(&view).into_iter().flatten() {
                known.shades.renew(&list.entities, eye, go, |e| {
                    let (area, top) = bricks.get(e).ok().map(|(_, _, at, bb)| boxed(at, bb))?;
                    Some(out(area, top) && out(shade(ground, area, top, light, reach), top))
                });
                list.entities.retain(|e| !known.shades.hidden(*e, eye));
            }
        }
    }
}

pub struct ChoicePlugin;

impl Plugin for ChoicePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            choose
                .after(VisibilitySystems::CheckVisibility)
                .after(bevy::light::SimulationLightSystems::CheckLightVisibility),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::Detail;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn near_is_a_distance_with_a_margin_to_leave_it() {
        let area = [0.0, 128.0, 0.0, 128.0];
        assert!(near(area, [64.0, 64.0], Some(0.5), false), "under the wheels always");
        assert!(near(area, [178.0, 64.0], Some(50.0), false) && !near(area, [179.0, 64.0], Some(50.0), false));
        assert!(near(area, [190.0, 64.0], Some(50.0), true) && !near(area, [195.0, 64.0], Some(50.0), true));
        assert!(near(area, [1e6, 64.0], None, false), "no limit");
    }

    #[test]
    fn a_shadow_rule_is_never_always_or_a_distance() {
        assert!(!casts(Cast::Never, 0.0) && casts(Cast::Always, 1e6));
        assert!(casts(Cast::Within(60.0), 60.0) && !casts(Cast::Within(60.0), 61.0));
    }

    /// The box a shadow falls in reaches from the thing to where the light over its top meets
    /// the ground, down a slope farther than on the flat, and never beyond the shadows' reach.
    #[test]
    fn a_shadow_falls_as_far_as_the_light_takes_it() {
        let area = [0.0, 10.0, 0.0, 10.0];
        let down = 10f64.to_radians();
        let light = [down.cos(), -down.sin(), 0.0];
        let flat = shade(|_, _| 0.0, area, 10.0, light, 650.0);
        let want = 10.0 / down.tan();
        assert!(flat[1] >= 10.0 + want && flat[1] < 10.0 + want + 32.0, "{flat:?}");
        assert_eq!([flat[0], flat[2], flat[3]], [0.0, 0.0, 10.0]);
        assert!(shade(|x, _| -0.1 * x, area, 10.0, light, 650.0)[1] > flat[1]);
        assert_eq!(shade(|x, _| -x, area, 10.0, light, 100.0)[1], 110.0);
    }

    /// Two views far apart over the same bricks: each draws every spot of the ground once, near
    /// round its own car only, and the bricks stay as they are.
    #[test]
    fn each_view_has_its_own_detail_of_the_same_bricks() {
        // (the level whose near detail has a reach)
        let _low = crate::quality::here(crate::quality::Preset::Low);
        let mut sim = crate::sim::Sim::new();
        let a = sim.cars[0].car.chassis_pose().translation.vector;
        // (the second view follows no car there is, so its own eye counts)
        let far = [a.x + 5000.0, a.z];
        let mut app = App::new();
        sim.road = None;
        app.insert_resource(crate::SimRes(sim)).init_resource::<crate::telemetry::Rewind>();
        let mut all: Vec<(Entity, Place)> = Vec::new();
        for p in [[a.x, a.z], far] {
            let o = p.map(|v| (v / 256.0).floor() * 256.0);
            let area = |l: u8, i: u32, k: u32| {
                let s = 256.0 / (1 << l) as f64;
                [o[0] + i as f64 * s, o[0] + (i + 1) as f64 * s, o[1] + k as f64 * s, o[1] + (k + 1) as f64 * s]
            };
            let bricks: std::collections::BTreeMap<(u32, u32), Vec<()>> = (0..16).map(|n| ((n % 4, n / 4), vec![()])).collect();
            for p in crate::place::tree(area, bricks.clone(), bricks).into_iter().map(|p| p.0).chain([Place::whole(area(0, 0, 0))]) {
                let e = app.world_mut().spawn((Brick { casts: Cast::Always }, p.clone(), GlobalTransform::default(), Aabb::default(), Mesh3d::default())).id();
                all.push((e, p));
            }
        }
        let list: Vec<Entity> = all.iter().map(|p| p.0).collect();
        let at = |app: &mut App, car: usize, x: f64, z: f64| {
            let t = GlobalTransform::from_translation(crate::origin::to_render(x, 2.0, z));
            app.world_mut().spawn((Follows { car }, Camera::default(), t, VisibleEntities::default(), Known::default())).id()
        };
        let views = [at(&mut app, 0, a.x, a.z), at(&mut app, 99, far[0], far[1])];
        for _ in 0..2 {
            for v in views {
                let mut seen = app.world_mut().get_mut::<VisibleEntities>(v).unwrap();
                *seen.get_mut(TypeId::of::<Mesh3d>()) = list.clone();
            }
            app.world_mut().run_system_once(choose).unwrap();
        }
        let reach = crate::quality::current().level().near;
        assert!(reach.is_some());
        for (v, p) in views.iter().zip([[a.x, a.z], far]) {
            let seen = app.world().get::<VisibleEntities>(*v).unwrap().get(TypeId::of::<Mesh3d>());
            for (_, brick) in all.iter().filter(|b| b.1.detail == Detail::Near) {
                let c = [0.5 * (brick.area[0] + brick.area[1]), 0.5 * (brick.area[2] + brick.area[3])];
                let over: Vec<&Place> = all.iter().filter(|b| seen.contains(&b.0) && distance(b.1.area, c) == 0.0).map(|b| &b.1).collect();
                assert_eq!(over.len(), 1, "{c:?} from {p:?}: {over:?}");
                assert_eq!(over[0].detail == Detail::Near, near(brick.area, p, reach, false), "{c:?} from {p:?}");
            }
            for d in [Detail::Near, Detail::Mid] {
                assert!(all.iter().any(|b| b.1.detail == d && seen.contains(&b.0)), "{d:?} from {p:?}");
            }
        }
    }

    /// An answer counts near where it was asked from and nowhere else; a brick without one is
    /// seen, and one whose answer is fresh is not asked again.
    #[test]
    fn a_view_that_jumps_sees_everything() {
        let mut w = World::new();
        let list: Vec<Entity> = (0..5).map(|_| w.spawn_empty().id()).collect();
        let mut a = Answers::default();
        let mut asked = 0;
        let mut ask = |a: &mut Answers, x: f64, most: i32| {
            let mut left = most;
            a.renew(&list, [x, 0.0, 0.0], || { left -= 1; left >= 0 }, |_| { asked += 1; Some(true) });
            let n = list.iter().filter(|e| a.hidden(**e, [x, 0.0, 0.0])).count();
            (n, std::mem::take(&mut asked))
        };
        assert_eq!(ask(&mut a, 0.0, 3), (3, 3), "as many as the frame allows");
        assert_eq!(ask(&mut a, 0.0, 99), (5, 2), "the rest, no fresh one again");
        assert_eq!(ask(&mut a, 3.0, 0), (5, 0), "near by they count");
        assert_eq!(ask(&mut a, 900.0, 0), (0, 0), "after a jump none does");
        assert_eq!(ask(&mut a, 900.0, 99), (5, 5));
    }

    /// A view behind a ridge drops what the ridge hides, a map over the same place nothing.
    /// Needs the baked scene (skipped without it).
    #[test]
    fn a_ridge_hides_from_a_driver_and_not_from_the_map() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("no tusa-cefalu scene: skipped");
            return;
        };
        let t = road.terrain.clone();
        let y = |x: f64, z: f64| t.grid().sample(x, z);
        // (places round a spot of the main road, 12 m high: the spot where most are hidden)
        let round = |s: f64| {
            let (p, _, h) = t.road_point(0, s, 0.0);
            let eye = [p[0], h + 2.0, p[1]];
            let places: Vec<([f64; 3], bool)> = (0..400)
                .map(|k| {
                    let (a, r) = (k as f64 * 0.7, 100.0 + 2.0 * k as f64);
                    let c = [p[0] + r * a.cos(), p[1] + r * a.sin()];
                    let g = y(c[0], c[1]);
                    ([c[0], g, c[1]], crate::sight::hidden(y, eye, [c[0] - 32.0, c[0] + 32.0, c[1] - 32.0, c[1] + 32.0], g + 12.0))
                })
                .collect();
            (eye, places)
        };
        let open = Openings::of(&t);
        let (eye, places) = (0..200)
            .map(|k| round(100.0 * k as f64))
            .filter(|r| !open.at(r.0[0], r.0[2]))
            .max_by_key(|r| r.1.iter().filter(|p| p.1).count())
            .unwrap();
        let mut sim = crate::sim::Sim::new();
        sim.road = Some(road);
        let mut w = World::new();
        w.insert_resource(crate::SimRes(sim));
        w.init_resource::<crate::telemetry::Rewind>();
        let list: Vec<Entity> = places
            .iter()
            .map(|(c, _)| {
                let at = GlobalTransform::from_translation(crate::origin::to_render(c[0], c[1], c[2]));
                w.spawn((Brick { casts: Cast::Always }, at, Aabb { center: Vec3::ZERO.into(), half_extents: Vec3::new(32.0, 12.0, 32.0).into() })).id()
            })
            .collect();
        let at = |x: f64, y: f64, z: f64| GlobalTransform::from_translation(crate::origin::to_render(x, y, z));
        let mut view = |p: Projection, t: GlobalTransform| {
            let mut seen = VisibleEntities::default();
            *seen.get_mut(TypeId::of::<Mesh3d>()) = list.clone();
            w.spawn((Follows { car: 0 }, Camera::default(), p, t, seen, Known::default())).id()
        };
        let driver = view(Projection::default(), at(eye[0], eye[1], eye[2]));
        let map = view(Projection::Orthographic(OrthographicProjection::default_3d()), at(eye[0], eye[1] + 300.0, eye[2]));
        w.run_system_once(choose).unwrap();
        let left = |v: Entity| w.get::<VisibleEntities>(v).unwrap().get(TypeId::of::<Mesh3d>()).len();
        let hidden = places.iter().filter(|p| p.1).count();
        eprintln!("{hidden} of {} places hidden, {} left to the driver", places.len(), left(driver));
        assert!(hidden > 20 && left(driver) < places.len() - hidden / 2);
        assert_eq!(left(map), places.len());
    }

    /// The time one view's lines of sight take when all of a frame's reads are spent, over a
    /// real scene. Printed. Needs the baked scene (skipped without it).
    #[test]
    fn what_the_lines_of_sight_cost() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else { return };
        let t = &road.terrain;
        let t0 = std::time::Instant::now();
        let open = Openings::of(t);
        eprintln!("openings of the scene in {:.1} ms", t0.elapsed().as_secs_f64() * 1e3);
        let n = std::cell::Cell::new(0usize);
        let y = |x: f64, z: f64| {
            n.set(n.get() + 1);
            open.ground(x, z, t.grid().sample(x, z))
        };
        let t0 = std::time::Instant::now();
        let (mut hid, mut all) = (0, 0);
        for s in 0..200 {
            let (p, _, h) = t.road_point(0, 100.0 * s as f64, 0.0);
            for k in 0..36 {
                let (a, r) = (k as f64 * 0.7, 60.0 + 20.0 * k as f64);
                let c = [p[0] + r * a.cos(), p[1] + r * a.sin()];
                all += 1;
                hid += crate::sight::hidden(y, [p[0], h + 2.0, p[1]], [c[0] - 32.0, c[0] + 32.0, c[1] - 32.0, c[1] + 32.0], t.grid().sample(c[0], c[1]) + 8.0) as usize;
            }
        }
        let ns = t0.elapsed().as_secs_f64() * 1e9 / n.get() as f64;
        eprintln!("{hid} of {all} bricks hidden, {} heights read, {ns:.1} ns each: {:.3} ms for a frame's {READS}", n.get(), ns * READS as f64 * 1e-6);
    }
}
