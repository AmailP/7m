//! The parked cars that were pushed (`pushed`), as they are drawn. A parked car is part of its place's
//! mesh, body and glass merged with its neighbours'. The first time one moves it gets a drawing of its
//! own, which then stands wherever the list of changes says it was at the moment on screen (now, or in
//! the replay), and its triangles are blanked in the place's meshes, where they lie on the graphics
//! card: nothing is built or uploaded again, however large the mesh. Put back, it keeps its own drawing
//! until the scene is left, and stands in it as it was parked.
//!
//! While none has moved nothing is drawn differently: a mesh with parked cars says where in it they are
//! (`Holds`), and that is all.

use crate::changes::{At, Id, Rest, What};
use crate::meshes::MeshBuilder;
use crate::parking::Parked;
use crate::pushed::Stood;
use crate::sim::Sim;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::render::mesh::allocator::MeshAllocator;
use bevy::render::mesh::RenderMesh;
use bevy::render::render_asset::RenderAssets;
use bevy::render::renderer::RenderQueue;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use std::ops::Range;

/// The parked cars merged into an entity's mesh: which, and their vertices.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct Holds(pub Vec<(Id, Range<u32>)>);

/// A vertex of a car built from another origin than the search's is this near to it [m]: some f32 steps
/// at the few km a brick is built within (`world_bake::build_origin`).
const SAME: f32 = 0.004;

/// Where the triangles of `cars` are in mesh `m`, drawn round `at`.
pub fn holds(m: &Mesh, at: [f64; 3], cars: &[Parked]) -> Holds {
    let Some(VertexAttributeValues::Float32x3(pos)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else {
        return Holds::default();
    };
    // A body's and a glass's vertices lie one after the other as `parking_view::append` puts them: known by
    // the first, the last and how many there are.
    let mut wanted: Vec<(Vec3, Vec3, usize, Id)> = Vec::new();
    for p in cars {
        let vm = crate::parking_view::mesh(p.kind, p.colour);
        let from = Vec3::new((p.pos[0] - at[0]) as f32, (p.pos[1] - at[1]) as f32, (p.pos[2] - at[2]) as f32);
        for b in [&vm.body, &vm.glass] {
            if let (Some(a), Some(z)) = (b.pos.first(), b.pos.last()) {
                let on = |v: &[f32; 3]| p.rot * Vec3::from(*v) + from;
                wanted.push((on(a), on(z), b.pos.len(), Id::car(&Stood { kind: p.kind, c: p.c, yaw: p.yaw })));
            }
        }
    }
    if wanted.is_empty() {
        return Holds::default();
    }
    wanted.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let same = |v: Option<&[f32; 3]>, w: Vec3| v.is_some_and(|v| (Vec3::from(*v) - w).abs().max_element() <= SAME);
    let mut found = Vec::new();
    for i in (0..pos.len()).step_by(3) {
        let first = wanted.partition_point(|w| w.0.x < pos[i][0] - SAME);
        for w in wanted[first..].iter().take_while(|w| w.0.x <= pos[i][0] + SAME) {
            if same(Some(&pos[i]), w.0) && same(pos.get(i + w.2 - 1), w.1) {
                found.push((w.3, i as u32..(i + w.2) as u32));
            }
        }
    }
    Holds(found)
}

/// Where the lot's parked cars are in its indexed mesh `m`: `runs` gives each one's corners in the
/// triangles it was made from (three each, in order).
pub fn indexed(m: &Mesh, runs: &[(Id, Range<usize>)]) -> Holds {
    let Some(idx) = m.indices() else { return Holds::default() };
    let of = |r: &Range<usize>| {
        let all = idx.iter().skip(r.start).take(r.len());
        let (lo, hi) = all.fold((usize::MAX, 0), |(lo, hi), i| (lo.min(i), hi.max(i + 1)));
        (lo < hi).then_some(lo as u32..hi as u32)
    };
    Holds(runs.iter().filter_map(|(id, r)| Some((*id, of(r)?))).collect())
}

/// A pushed car's own drawing.
struct Own {
    id: Id,
    stood: Stood,
    colour: usize,
    /// Parked along a road, not on the lot.
    street: bool,
    /// As it was parked.
    home: Rest,
    entity: Entity,
}

/// The pushed cars drawn, for which scene and in which look.
#[derive(Resource, Default)]
pub struct Drawn {
    scene: u32,
    look: Option<crate::quality::Preset>,
    /// How far the changes were read.
    seq: u64,
    cars: Vec<Own>,
    /// The paint and the glass, as the lot's and the streets' (`world_view::Mats`).
    materials: Option<[Handle<StandardMaterial>; 2]>,
}

/// Vertices to be blanked on the graphics card: this frame's in the game, those not done yet in the
/// render world, each with the frames it has waited.
#[derive(Resource, Default)]
struct Blank(Vec<(AssetId<Mesh>, Range<u32>, u32)>);

pub struct PushedViewPlugin;

impl Plugin for PushedViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Drawn>()
            .init_resource::<Blank>()
            .add_systems(Update, draw.after(crate::world_view::show).in_set(crate::Stage::View));
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .init_resource::<Blank>()
                .add_systems(ExtractSchedule, take_over)
                .add_systems(Render, blank.in_set(RenderSystems::PrepareResources));
        }
    }
}

/// The colour car `stood` was parked in, whether that is along a road, and where it is drawn there.
fn parked(sim: &Sim, stood: &Stood) -> Option<(usize, bool, Rest)> {
    let flat = |p: &crate::layout::ParkedCar, street: bool, lift: f64| {
        let q = Quat::from_rotation_y(p.yaw as f32).as_dquat();
        (p.colour, street, Rest { base: [stood.c[0], lift, stood.c[1]], q: q.to_array() })
    };
    if let Some(p) = sim.layout.parked.iter().find(|p| p.at == stood.c) {
        return Some(flat(p, !sim.in_lot(), 0.0));
    }
    let w = sim.world.as_ref()?;
    if let Some(l) = &sim.layout.lot_props {
        if let Some(p) = crate::layout::lot_cars().iter().find(|p| l.at.to_frame(p.at) == stood.c) {
            return Some(flat(p, false, l.at.lift));
        }
    }
    let bricks = crate::world_bricks::area(&w.root, &w.area)?;
    let there = bricks.cars_at(stood.c)?;
    let p = there.iter().find(|p| p.c == stood.c)?;
    Some((p.colour, true, Rest { base: p.pos, q: p.rot.as_dquat().to_array() }))
}

/// Where a car stands on screen.
fn placed(r: &Rest) -> Transform {
    Transform {
        translation: crate::origin::to_render(r.base[0], r.base[1], r.base[2]),
        rotation: Quat::from_array(r.q.map(|v| v as f32)),
        scale: Vec3::ONE,
    }
}

/// One normal a triangle, its first corner's: a street's mesh keeps no more (`m7_scene::picture`), and a
/// car should not change its look as it is hit.
fn flat(b: &mut MeshBuilder) {
    for t in b.nor.chunks_exact_mut(3) {
        (t[1], t[2]) = (t[0], t[0]);
    }
}

fn spawn(commands: &mut Commands, meshes: &mut Assets<Mesh>, paint: &[Handle<StandardMaterial>; 2], (stood, colour): (&Stood, usize), at: Transform, look: crate::quality::Preset, street: bool) -> Entity {
    use crate::parking_view::{LAYER_VEHICLES, LAYER_VEHICLE_GLASS};
    let vm = crate::parking_view::mesh(stood.kind, colour);
    // (as its place draws it: a street's near bricks whole on every level, the lot's on `low` in one
    // opaque mesh)
    let low = !street && look.light_lot();
    let parts: Vec<(u8, Mesh)> = if low {
        let mut b = MeshBuilder::new();
        crate::parking_view::append_low(&mut b, vm, Vec3::ZERO, Quat::IDENTITY);
        vec![(crate::scenery_view::LAYER_BUILDINGS, b.build())]
    } else {
        let as_there = |b: &MeshBuilder| {
            let mut b = b.clone();
            if street {
                flat(&mut b);
            }
            b.build()
        };
        vec![(LAYER_VEHICLES, as_there(&vm.body)), (LAYER_VEHICLE_GLASS, as_there(&vm.glass))]
    };
    let root = commands.spawn((Name::new("a pushed car"), at, Visibility::default())).id();
    for (group, m) in parts {
        let material = paint[(group == LAYER_VEHICLE_GLASS) as usize].clone();
        let mut e = commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(material), ChildOf(root)));
        if street {
            crate::stream::style_chunk_entity(&mut e, group, look);
        }
    }
    root
}

/// Draws the cars that were pushed where they are at the moment on screen.
#[allow(clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    sim: Res<crate::SimRes>,
    rewind: Res<crate::replay::Rewind>,
    mut drawn: ResMut<Drawn>,
    mut blank: ResMut<Blank>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    places: Query<(Ref<Holds>, Ref<Mesh3d>)>,
    mut stands: Query<&mut Transform>,
) {
    if !blank.0.is_empty() {
        blank.0.clear();
    }
    let sim = &sim.0;
    let changes = &sim.changes;
    if drawn.cars.is_empty() && changes.seq() == drawn.seq && drawn.scene == sim.scene_gen {
        return;
    }
    let drawn = &mut *drawn;
    let look = crate::quality::current();
    let other = drawn.scene != sim.scene_gen;
    if other || drawn.look != Some(look) {
        for c in &drawn.cars {
            commands.entity(c.entity).despawn();
        }
        if other {
            drawn.cars.clear();
            drawn.seq = 0;
        }
    }
    let paint = drawn.materials.get_or_insert_with(|| {
        let of = |perceptual_roughness, reflectance| StandardMaterial { base_color: Color::WHITE, perceptual_roughness, reflectance, ..default() };
        [materials.add(of(0.5, StandardMaterial::default().reflectance)), materials.add(of(0.12, 0.7))]
    });
    let at = At::shown(&rewind);
    // (Now it is where it is this tick, as the driven car is; the list has it once in some ticks.)
    let live = |id: Id| sim.pushed.cars.iter().find(|c| at == At::Now && Id::car(&c.stood) == id);
    let now = |id: Id, home: &Rest| match (changes.get(id, at), live(id)) {
        (Some(What::Rest(_)), Some(c)) => placed(&c.rest()),
        (Some(What::Rest(r)), None) => placed(r),
        _ => placed(home),
    };
    if !other && drawn.look != Some(look) {
        for c in &mut drawn.cars {
            c.entity = spawn(&mut commands, &mut meshes, paint, (&c.stood, c.colour), now(c.id, &c.home), look, c.street);
        }
    }
    (drawn.scene, drawn.look) = (sim.scene_gen, Some(look));

    // Those that moved for the first time.
    let known = drawn.cars.len();
    let new = changes.since(drawn.seq).or_else(|| changes.since(0));
    for id in new.into_iter().flatten().filter(|id| matches!(id, Id::Car(_))) {
        if drawn.cars.iter().any(|c| c.id == id) {
            continue;
        }
        // (one put back before it was ever drawn has nothing to show)
        let Some(stood) = sim.pushed.cars.iter().map(|c| c.stood).find(|s| Id::car(s) == id) else { continue };
        let Some((colour, street, home)) = parked(sim, &stood) else {
            warn!("pushed cars: {stood:?} is in no list of its place; it is drawn where it was parked");
            continue;
        };
        let entity = spawn(&mut commands, &mut meshes, paint, (&stood, colour), now(id, &home), look, street);
        drawn.cars.push(Own { id, stood, colour, street, home, entity });
    }
    drawn.seq = changes.seq();
    if drawn.cars.is_empty() {
        return;
    }
    for c in &drawn.cars {
        if let Ok(mut t) = stands.get_mut(c.entity) {
            t.set_if_neq(now(c.id, &c.home));
        }
    }
    // Out of the meshes of their places: the new ones out of all, the others out of a mesh just shown.
    for (holds, mesh) in &places {
        let shown = holds.is_added() || mesh.is_changed();
        for (id, r) in &holds.0 {
            if drawn.cars.iter().position(|c| c.id == *id).is_some_and(|k| shown || k >= known) {
                blank.0.push((mesh.id(), r.clone(), 0));
            }
        }
    }
}

fn take_over(from: Extract<Res<Blank>>, mut to: ResMut<Blank>) {
    to.0.extend(from.0.iter().cloned());
}

/// Puts every corner of the triangles in one point: nothing of them is drawn, in the picture or in a
/// shadow. A mesh not uploaded yet waits; one that is gone is forgotten.
fn blank(mut todo: ResMut<Blank>, meshes: Res<RenderAssets<RenderMesh>>, places: Res<MeshAllocator>, queue: Res<RenderQueue>) {
    if todo.0.is_empty() {
        return;
    }
    let left = std::mem::take(&mut todo.0).into_iter().filter(|(id, r, _)| {
        let (Some(m), Some(s)) = (meshes.get(*id), places.mesh_vertex_slice(id)) else { return true };
        let size = m.layout.0.layout().array_stride;
        // (a vertex is whole words, as a write must be)
        let nothing = vec![0u8; r.len() * size as usize];
        queue.write_buffer(s.buffer, (s.range.start + r.start) as u64 * size, &nothing);
        false
    });
    todo.0 = left.map(|(id, r, waited)| (id, r, waited + 1)).filter(|b| b.2 <= WAIT).collect();
}

/// Frames an upload is waited for: a mesh is on the card in its first or its second; one dropped before
/// it got there never is. An assumed figure.
const WAIT: u32 = 600;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicles::VehicleMesh;
    use std::collections::BTreeMap;

    /// The triangles of `id`'s car in `m`, by what `holds` says.
    fn of(m: &Mesh, holds: &Holds, id: Id) -> usize {
        let Some(VertexAttributeValues::Float32x3(pos)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!() };
        let mine = holds.0.iter().filter(|h| h.0 == id);
        mine.map(|(_, r)| {
            assert!(r.end as usize <= pos.len());
            r.len() / 3
        })
        .sum()
    }

    fn triangles(vm: &VehicleMesh) -> usize {
        (vm.body.pos.len() + vm.glass.pos.len()) / 3
    }

    /// Every parked car of a village's brick is found whole, body and glass, once in its chunk drawn whole
    /// and once in every detail and size of place the chunk is cut in, on every level. The village lies high up, where a
    /// chunk's meshes are measured from a height of its own.
    #[test]
    fn a_places_meshes_say_which_cars_they_hold() {
        use crate::quality::Preset;
        use m7_scene::picture::Kind;
        let (map, mut ground) = crate::parking::tests::village();
        for n in [&mut ground.nodes, &mut ground.posts, &mut ground.flat] {
            n.v.iter_mut().filter(|v| **v != m7_open_format::NONE).for_each(|v| *v += 160_000);
        }
        let root = crate::world_folders::set_of("parked-held", map, ground);
        let bricks = crate::brick_pictures::Pictures::open_uncached(&root).unwrap();
        let f = bricks.frame;
        let parked = bricks.full(crate::made::cell()).unwrap().parked.clone();
        assert!(parked.len() > 5, "{} parked", parked.len());
        let mut by_chunk: BTreeMap<u64, (m7_scene::s2cell::Cell, Vec<Parked>)> = BTreeMap::new();
        for p in &parked {
            let c = f.cell(p.c[0], p.c[1], crate::world_bricks::CHUNK_LEVEL);
            by_chunk.entry(c.id()).or_insert((c, Vec::new())).1.push(p.clone());
        }
        let mut took = 0.0;
        for (c, mine) in by_chunk.into_values() {
            let cars = bricks.cars_in(c);
            assert_eq!(cars.len(), mine.len());
            let origin = crate::world_bake::build_origin(&f, c);
            for kind in [Kind::ChunkFull, Kind::ChunkLow] {
                let (at, list) = crate::world_view::whole_read(&bricks, bricks.chunk(c, kind).unwrap(), origin, "");
                let t = bevy::platform::time::Instant::now();
                let held: Vec<Holds> = list.iter().map(|(_, m, ..)| holds(m, at, &cars)).collect();
                took += t.elapsed().as_secs_f64();
                for p in &mine {
                    let id = Id::car(&Stood { kind: p.kind, c: p.c, yaw: p.yaw });
                    let n: usize = list.iter().zip(&held).map(|((_, m, ..), h)| of(m, h, id)).sum();
                    assert_eq!(n, triangles(crate::parking_view::mesh(p.kind, p.colour)), "{kind:?}: {p:?}");
                }
            }
            for preset in [Preset::Low, Preset::High] {
                let (_, _, at, parts) = crate::world_view::cut_read(&bricks, c, origin, (preset, 0));
                let parts = parts.unwrap();
                let held: Vec<Holds> = parts.iter().map(|(_, _, m, _)| holds(m, at, &cars)).collect();
                for p in &mine {
                    let id = Id::car(&Stood { kind: p.kind, c: p.c, yaw: p.yaw });
                    let mut there: BTreeMap<String, usize> = BTreeMap::new();
                    for ((place, _, m, _), h) in parts.iter().zip(&held) {
                        let a = place.area;
                        let inside = p.c[0] >= a[0] && p.c[0] < a[1] && p.c[1] >= a[2] && p.c[1] < a[3];
                        let n = of(m, h, id);
                        if inside || n > 0 {
                            *there.entry(format!("{place:?}")).or_default() += n;
                        }
                    }
                    let whole = triangles(crate::parking_view::mesh(p.kind, p.colour));
                    // (its brick near, its brick mid, the quarter; a cell's box may take in a neighbour's edge)
                    let full = there.values().filter(|n| **n == whole).count();
                    assert!(full == 3 && there.values().all(|n| *n == whole || *n == 0), "{preset:?}: {there:?}, of {whole}");
                }
            }
        }
        println!("{} cars; {:.1} ms to look through every chunk drawn whole, twice", parked.len(), took * 1e3);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A pushed car of the lot is taken out of the lot's meshes, once, and drawn where it is; in the replay
    /// where it was; put back, as it was parked. Nothing is asked of the graphics card while none has moved.
    #[test]
    fn a_pushed_car_is_drawn_where_it_is() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Drawn>()
            .init_resource::<Blank>()
            .init_resource::<crate::replay::Rewind>()
            .insert_resource(crate::SimRes(Sim::new()))
            .add_systems(Update, draw);
        let sim = &app.world().resource::<crate::SimRes>().0;
        let cars: Vec<Stood> = sim.layout.parked.iter().map(|p| Stood { kind: p.kind, c: p.at, yaw: p.yaw }).collect();
        let held = Holds(cars.iter().zip(0..).map(|(s, k)| (Id::car(s), 30 * k..30 * k + 30)).collect());
        app.world_mut().spawn((held, Mesh3d::default()));
        app.update();
        app.update();
        assert!(app.world().resource::<Blank>().0.is_empty() && app.world().resource::<Drawn>().cars.is_empty());
        // One is pushed (as the simulation does it, by a car driven into it).
        let me = cars[2];
        let into = |sim: &mut Sim| {
            let (s, c) = me.yaw.sin_cos();
            sim.teleport(0, [me.c[0] - 6.0 * c, me.c[1] + 6.0 * s], me.yaw);
            // (ahead, as the car has it)
            let v = m7_physics::nalgebra::Vector3::new(8.0, 0.0, 0.0);
            sim.cars[0].car.set_motion(v, Default::default());
            for _ in 0..3000 {
                sim.tick(&crate::controls::shaping::RawInput { clutch: 1.0, ..Default::default() });
            }
        };
        into(&mut app.world_mut().resource_mut::<crate::SimRes>().0);
        app.update();
        let sim = &app.world().resource::<crate::SimRes>().0;
        let moved: Vec<(Id, Rest)> = sim.pushed.cars.iter().filter(|c| sim.changes.get(Id::car(&c.stood), At::Now).is_some()).map(|c| (Id::car(&c.stood), c.rest())).collect();
        assert!(moved.iter().any(|m| m.0 == Id::car(&me)), "{moved:?}");
        let drawn = app.world().resource::<Drawn>();
        assert_eq!(drawn.cars.len(), moved.len());
        for c in &drawn.cars {
            let r = moved.iter().find(|m| m.0 == c.id).unwrap().1;
            let at = app.world().get::<Transform>(c.entity).unwrap().translation;
            assert!(at.distance(placed(&r).translation) < 0.004, "{at} for {r:?}");
        }
        let first = drawn.cars.iter().find(|c| c.id == Id::car(&me)).unwrap().entity;
        assert!(app.world().get::<Transform>(first).unwrap().translation.distance(Vec3::new(me.c[0] as f32, 0.0, me.c[1] as f32)) > 0.3);
        let blank = &app.world().resource::<Blank>().0;
        assert!(blank.len() == moved.len() && blank.iter().any(|b| b.1 == (60..90)), "{blank:?}");
        app.update();
        assert!(app.world().resource::<Blank>().0.is_empty(), "taken out once");
        // Another mesh of the place (a level changed): out of that one too.
        let held = Holds(vec![(Id::car(&me), 3..9), (Id::car(&cars[7]), 9..12)]);
        app.world_mut().spawn((held, Mesh3d::default()));
        app.update();
        assert_eq!(app.world().resource::<Blank>().0.iter().map(|b| b.1.clone()).collect::<Vec<_>>(), [3..9]);
        // Put back.
        app.world_mut().resource_mut::<crate::SimRes>().0.reset_parked();
        app.update();
        let at = app.world().get::<Transform>(first).unwrap().translation;
        assert!(at.distance(Vec3::new(me.c[0] as f32, 0.0, me.c[1] as f32)) < 1e-4, "{at}");
    }

    /// In the lot's indexed meshes each car's vertices are its own.
    #[test]
    fn the_lots_cars_share_no_vertex() {
        let lot = crate::layout::Layout::parking_lot().parked;
        let mut b = MeshBuilder::new();
        let runs: Vec<(Id, Range<usize>)> = lot
            .iter()
            .map(|p| {
                let from = b.pos.len();
                crate::parking_view::append(&mut b, &crate::parking_view::mesh(p.kind, p.colour).body, Vec3::new(p.at[0] as f32, 0.0, p.at[1] as f32), Quat::from_rotation_y(p.yaw as f32));
                (Id::car(&Stood { kind: p.kind, c: p.at, yaw: p.yaw }), from..b.pos.len())
            })
            .collect();
        let (m, n) = crate::meshes::indexed(&b, 0..b.pos.len() / 3, None);
        let h = indexed(&m, &runs);
        assert_eq!(h.0.len(), lot.len());
        assert!(h.0[0].1.start == 0 && h.0.windows(2).all(|w| w[0].1.end == w[1].1.start) && h.0.last().unwrap().1.end as usize == n);
    }
}
