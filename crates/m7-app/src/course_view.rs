//! The coast road's timed run in the world (`road_course`): a band painted across the
//! carriageway at the start line, at each split and at the finish line, and a gate over
//! the road at the start and at the finish: two posts beyond the verges and a plain
//! banner between them, green at the start, chequered at the finish. Plain surfaces, no
//! lettering. Built in code into the streamed chunks, as the parked vehicles are
//! (`road_view::build_chunk`), from the course as it is found in the scene: a rebake that
//! moves a point moves its marks with it.
//!
//! Drawn only, not solid: the posts stand beyond the verge and its kerb, where a car that
//! runs wide is already on the scene's own ground and walls, and the contact model's
//! obstacles all come from the baked scene (a gate made solid here would be a thing the
//! scene file does not know, and a post hit would end a run that the timing line
//! already judges).

use crate::road_view::{Tiles, PAINT_LIFT};
use crate::scene::RoadScene;
use bevy::prelude::*;
use m7_scene::SceneTerrain;
use std::sync::{Arc, Mutex};

/// What a mark is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Start,
    Split,
    Finish,
}

/// A line of the course as drawn: its station on the route and what it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub s: f64,
    pub kind: Kind,
}

/// The painted band's depth along the road [m] (a choice: a wide band that reads at
/// speed; the timing line is its middle). Start and finish: two rows of squares.
pub const BAND: f64 = 1.0;
/// The squares of the start and finish bands, and of the finish banner [m] (a choice).
pub const SQUARE: f64 = 0.5;
/// The banner's lowest edge above the highest point of the carriageway and verges under
/// it [m] (a choice: the usual headroom of a gantry over a road; the tallest car, the bus,
/// stands 1.94 m, so 3 m clear of it, and of a car over a crest).
pub const HEADROOM: f64 = 5.0;
/// The banner's height and thickness [m] (a choice).
pub const BANNER_H: f64 = 1.0;
pub const BANNER_T: f64 = 0.12;
/// The posts' half side [m] (a choice: a steel box post).
pub const POST_HALF: f64 = 0.12;
/// The posts stand this far beyond the asphalt, the verge and the kerbed pavement [m] (a
/// choice), moved out by up to `POST_SEARCH` in 0.5 m steps when that spot lies on
/// another road (a side road's mouth).
pub const POST_OUT: f64 = 1.0;
pub const POST_SEARCH: f64 = 6.0;

const START_GREEN: [f32; 4] = [0.16, 0.52, 0.27, 1.0];
const WHITE: [f32; 4] = [0.93, 0.93, 0.91, 1.0];
const BLACK: [f32; 4] = [0.08, 0.08, 0.09, 1.0];
/// The splits' band: a yellow apart from the road's white lines.
const SPLIT_YELLOW: [f32; 4] = [0.93, 0.78, 0.18, 1.0];
const POST_GREY: [f32; 4] = [0.55, 0.56, 0.58, 1.0];

/// The course's lines in this scene (none off the coast road's scene), found once per
/// scene.
pub fn marks(road: &RoadScene) -> Arc<Vec<Mark>> {
    static CACHE: Mutex<Vec<(usize, Arc<Vec<Mark>>)>> = Mutex::new(Vec::new());
    let key = Arc::as_ptr(&road.terrain) as usize;
    if let Some((_, v)) = CACHE.lock().unwrap().iter().find(|(k, _)| *k == key) {
        return v.clone();
    }
    let v = Arc::new(
        match crate::road_course::resolve(&road.scene, &road.terrain) {
            Ok(r) => std::iter::once(Mark {
                s: r.start.s,
                kind: Kind::Start,
            })
            .chain(r.splits.iter().map(|p| Mark {
                s: p.s,
                kind: Kind::Split,
            }))
            .chain([Mark {
                s: r.finish.s,
                kind: Kind::Finish,
            }])
            .collect(),
            Err(_) => Vec::new(),
        },
    );
    let mut c = CACHE.lock().unwrap();
    if let Some((_, v)) = c.iter().find(|(k, _)| *k == key) {
        return v.clone();
    }
    c.push((key, v.clone()));
    v
}

/// The route's sample a line is drawn at: the timing line's own (`road_course::line`).
fn sample(t: &SceneTerrain, s: f64) -> &m7_scene::format::RoadSample {
    let ss = t.samples(0);
    &ss[(s.round().max(0.0) as usize).min(ss.len() - 1)]
}

/// Where a gate's posts stand: lateral offsets from the route's centre line [m], left
/// (negative) and right, each moved out until it is off every other road's formation.
pub fn post_offsets(t: &SceneTerrain, s: f64) -> [f64; 2] {
    let smp = sample(t, s);
    let mut out = [0.0; 2];
    for (k, sign) in [(0usize, -1.0), (1, 1.0)] {
        let base = smp.hw[k] + smp.verge + smp.kerb[k] + POST_OUT;
        let clear = |d: f64| {
            let p = [smp.p[0] + smp.n[0] * d, smp.p[1] + smp.n[1] * d];
            t.owner_road(p[0], p[1]).is_none_or(|o| o == 0)
        };
        let mut d = base;
        while d < base + POST_SEARCH && !clear(sign * d) {
            d += 0.5;
        }
        out[k] = sign * d;
    }
    out
}

/// The lowest edge of a gate's banner (world y): `HEADROOM` over the highest point of the
/// formation between the posts.
pub fn banner_bottom(t: &SceneTerrain, s: f64) -> f64 {
    let smp = sample(t, s);
    let [l, r] = post_offsets(t, s);
    let n = ((r - l) / 0.5).ceil() as usize;
    (0..=n)
        .map(|i| {
            let d = l + (r - l) * i as f64 / n as f64;
            let p = [smp.p[0] + smp.n[0] * d, smp.p[1] + smp.n[1] * d];
            surface_y(t, s, d, p)
        })
        .fold(f64::MIN, f64::max)
        + HEADROOM
}

/// The drawn surface's height at (s, d) of the route (`road_view::road_y`), or the
/// ground's beyond the formation.
fn surface_y(t: &SceneTerrain, s: f64, d: f64, p: [f64; 2]) -> f64 {
    let smp = sample(t, s);
    let edge = if d < 0.0 {
        smp.hw[0] + smp.verge + smp.kerb[0]
    } else {
        smp.hw[1] + smp.verge + smp.kerb[1]
    };
    if d.abs() <= edge {
        // (The level nearest the road's design height, 0.3 m up as `road_view::road_y`
        // asks: the deck on a bridge, not the valley under it.)
        t.level_height_bare(p[0], p[1], t.design_y(0, s, d) + 0.3)
    } else {
        t.height_at_bare(p[0], p[1])
    }
}

/// The marks whose middle lies in the chunk being built.
pub(crate) fn draw(tiles: &mut Tiles, road: &RoadScene) {
    let list = marks(road);
    let t = road.terrain.as_ref();
    for m in list.iter() {
        let smp = sample(t, m.s);
        if !tiles.near(smp.p[0], smp.p[1], 0.0) {
            continue;
        }
        band(tiles, t, m);
        if m.kind != Kind::Split {
            gate(tiles, t, m);
        }
    }
}

/// The band across the asphalt, draped on the surface: squares of `SQUARE`, chequered at
/// the start and finish, yellow at a split.
fn band(tiles: &mut Tiles, t: &SceneTerrain, m: &Mark) {
    let smp = sample(t, m.s);
    let (p, n) = (smp.p, smp.n);
    let tng = [n[1], -n[0]];
    let at = |d: f64, a: f64| {
        let q = [p[0] + n[0] * d + tng[0] * a, p[1] + n[1] * d + tng[1] * a];
        // (As `surface_y`; lifted over the road's own paint, at `PAINT_LIFT`, so the
        // band is drawn over a centre line it crosses: a choice.)
        let y = t.level_height_bare(q[0], q[1], t.design_y(0, m.s, d) + 0.3);
        Vec3::new(q[0] as f32, (y + 1.6 * PAINT_LIFT) as f32, q[1] as f32)
    };
    let b = tiles.at(p[0], p[1], 1);
    let (l, r) = (-smp.hw[0], smp.hw[1]);
    let cols = ((r - l) / SQUARE).round().max(1.0) as usize;
    let rows = (BAND / SQUARE).round().max(1.0) as usize;
    for i in 0..cols {
        let (d0, d1) = (
            l + (r - l) * i as f64 / cols as f64,
            l + (r - l) * (i + 1) as f64 / cols as f64,
        );
        for j in 0..rows {
            let (a0, a1) = (
                -0.5 * BAND + BAND * j as f64 / rows as f64,
                -0.5 * BAND + BAND * (j + 1) as f64 / rows as f64,
            );
            b.colour = match m.kind {
                Kind::Split => SPLIT_YELLOW,
                _ if (i + j) % 2 == 0 => WHITE,
                _ => BLACK,
            };
            let c = at(0.5 * (d0 + d1), 0.5 * (a0 + a1));
            b.quad(
                at(d0, a0),
                at(d1, a0),
                at(d1, a1),
                at(d0, a1),
                Some(c - Vec3::Y),
            );
        }
    }
}

/// Two posts beyond the verges and the banner between them.
fn gate(tiles: &mut Tiles, t: &SceneTerrain, m: &Mark) {
    let smp = sample(t, m.s);
    let (p, n) = (smp.p, smp.n);
    let [l, r] = post_offsets(t, m.s);
    let bottom = banner_bottom(t, m.s) as f32;
    let top = bottom + BANNER_H as f32;
    let across = Vec3::new(n[0] as f32, 0.0, n[1] as f32);
    let rot = Quat::from_rotation_arc(Vec3::X, across);
    let b = tiles.at(p[0], p[1], crate::structures_view::LAYER_STRUCTURES);
    let pt = |d: f64| [p[0] + n[0] * d, p[1] + n[1] * d];
    // The posts, from 0.2 m into the ground (no gap on a slope) to 0.1 m over the
    // banner's top (choices).
    b.colour = POST_GREY;
    for d in [l, r] {
        let q = pt(d);
        let g = t.height_at_bare(q[0], q[1]) as f32 - 0.2;
        let h = 0.5 * (top + 0.1 - g);
        let half = POST_HALF as f32;
        b.cuboid(
            Vec3::new(q[0] as f32, g + h, q[1] as f32),
            Vec3::new(half, h, half),
            rot,
        );
    }
    // The banner: a panel between the posts' inner faces.
    let (l_in, r_in) = (l + POST_HALF, r - POST_HALF);
    let span = r_in - l_in;
    let mid = pt(0.5 * (l_in + r_in));
    let centre = Vec3::new(mid[0] as f32, 0.5 * (bottom + top), mid[1] as f32);
    let half = Vec3::new(
        0.5 * span as f32,
        0.5 * BANNER_H as f32,
        0.5 * BANNER_T as f32,
    );
    match m.kind {
        Kind::Start => {
            // Green, a white band 0.12 m deep along its top and bottom edges (a choice).
            b.colour = START_GREEN;
            b.cuboid(centre, half, rot);
            b.colour = WHITE;
            for k in [-1.0f32, 1.0] {
                let c = centre + Vec3::Y * k * (0.5 * BANNER_H as f32 - 0.06);
                b.cuboid(c, Vec3::new(half.x + 0.005, 0.06, half.z + 0.01), rot);
            }
        }
        _ => {
            // Chequered: two rows of squares about `SQUARE` wide.
            let cols = (span / SQUARE).round().max(1.0) as usize;
            let w = span / cols as f64;
            for i in 0..cols {
                for j in 0..2 {
                    b.colour = if (i + j) % 2 == 0 { WHITE } else { BLACK };
                    let d = l_in + w * (i as f64 + 0.5);
                    let q = pt(d);
                    let y = bottom + (BANNER_H as f32) * (0.25 + 0.5 * j as f32);
                    b.cuboid(
                        Vec3::new(q[0] as f32, y, q[1] as f32),
                        Vec3::new(0.5 * w as f32, 0.25 * BANNER_H as f32, half.z),
                        rot,
                    );
                }
            }
        }
    }
}

/// One of the route hints' cones on screen (its index in `Sim::hint_cones`).
#[derive(Component)]
pub struct HintCone(pub usize);

/// The route hints' cones are drawn this far from the camera at most [m] (a choice: they
/// matter at a junction ahead; past it a cone is a few pixels).
pub const HINT_RANGE: f32 = 350.0;

/// The route hints' cones (`Sim::hint_cones`) on screen: spawned when they are put out,
/// gone when they are taken in, moved with the physics every frame (render space).
pub(crate) fn show_hint_cones(
    mut commands: Commands,
    sim: Res<crate::SimRes>,
    mut seen: Local<Option<u32>>,
    mut assets: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut q: Query<(Entity, &HintCone, &mut Transform)>,
) {
    let sim = &sim.0;
    if *seen != Some(sim.hint_gen) {
        *seen = Some(sim.hint_gen);
        for (e, _, _) in &q {
            commands.entity(e).despawn();
        }
        let (mesh, mat) = assets
            .get_or_insert_with(|| {
                (
                    meshes.add(crate::world::cone_mesh()),
                    materials.add(StandardMaterial {
                        base_color: Color::WHITE,
                        perceptual_roughness: 0.5,
                        ..default()
                    }),
                )
            })
            .clone();
        for (i, c) in sim.hint_cones.iter().enumerate() {
            let p = c.base_position();
            commands.spawn((
                HintCone(i),
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(crate::origin::to_render(p.x, p.y, p.z)),
                bevy::camera::visibility::VisibilityRange::abrupt(0.0, HINT_RANGE),
            ));
        }
        return;
    }
    for (_, h, mut t) in &mut q {
        if let Some(c) = sim.hint_cones.get(h.0) {
            let p = c.base_position();
            let r = c.q.quaternion();
            let at = crate::origin::to_render(p.x, p.y, p.z);
            let rot = Quat::from_xyzw(r.i as f32, r.j as f32, r.k as f32, r.w as f32);
            if t.translation != at || t.rotation != rot {
                t.translation = at;
                t.rotation = rot;
            }
        }
    }
}
