//! Scenery of a baked road scene: buildings, walls and roadside props, in the same flat-
//! shaded vertex-colour low-poly style as the road (see `road_view`). Heights come from
//! the baked data (buildings and walls) and the physics surface (props, shelter posts).

use crate::meshes::{cylinder, MeshBuilder};
use crate::road_view::{hash, shade, v3, Tiles};
use bevy::prelude::*;
use m7_scene::shapes::{dir_of, roof_planes, roof_rise, shelter_posts};
use m7_scene::format::{prop, roof, wall, Building, Marks, Prop, Wall, STONE_WALLS};
use m7_scene::geo::Georef;
use m7_scene::{Scene, SceneTerrain};

/// Mesh layers (after the road view's terrain 0, road 1, rails 2, trees 3).
pub(crate) const LAYER_BUILDINGS: u8 = 4;
pub(crate) const LAYER_WALLS: u8 = 5;
pub(crate) const LAYER_PROPS: u8 = 6;
/// Masonry faces of walls: drawn near the car only and casting no shadow (the plain face
/// 2 cm behind them, in `LAYER_WALLS`, casts the wall's shadow and shows beyond).
pub(crate) const LAYER_MASONRY: u8 = 14;

type P2 = [f64; 2];

fn rgb(c: [u8; 3]) -> [f32; 4] {
    [
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
        1.0,
    ]
}

fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        1.0,
    ]
}

/// What the drawing of a scene brick (`world_bricks`) stores beside its cut of the map:
/// each building's and tree's own number (`world::building_key`, `world::tree_key`: the same
/// in every brick that holds them; their looks are seeded by their places on the earth,
/// `look_key` and `road_view::tree_calls`, as in every scene), the church porches (by their
/// numbers) and the village core found where the brick was baked, and the names of the
/// places its town signs name: what a brick cannot find from its own part of the map. A
/// whole scene is drawn without one, by the same rules, and finds them itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Look {
    /// The own number of each building, then of each tree, of the part.
    pub buildings: Vec<u32>,
    pub trees: Vec<u32>,
    /// The church porches (`church_porches`), by their own numbers.
    pub porches: Vec<u32>,
    pub core: Option<Core>,
    /// The places its signs name: (the number its signs carry, name).
    pub places: Vec<(u32, String)>,
}

impl Look {
    /// The look of `part`, cut from `whole` where it was baked: its buildings' and trees' own
    /// numbers, those of the porches found over `whole` that it holds, the core, and the places its signs name,
    /// numbered in the part (its signs renumbered to match).
    pub(crate) fn of(whole: &Scene, part: &mut Scene) -> Look {
        let buildings: Vec<u32> = part.buildings.iter().map(m7_scene::world::building_key).collect();
        let mut porches: Vec<u32> = if crate::scene::town_look(whole) {
            church_porches(&whole.buildings).into_iter().map(|k| m7_scene::world::building_key(&whole.buildings[k])).filter(|k| buildings.contains(k)).collect()
        } else {
            Vec::new()
        };
        porches.sort_unstable();
        // (the core only where a building of the part is within the core's reach)
        let core = Core::of(whole).filter(|c| c.kept_by(&part.buildings));
        let sign = |p: &m7_scene::format::Prop| matches!(p.kind, prop::TOWN_IN | prop::TOWN_OUT | prop::NAME_SIGN) && p.value >= 0.0;
        let mut names: Vec<String> = part.props.iter().filter(|p| sign(p)).filter_map(|p| whole.places.get(p.value as usize).map(|pl| pl.name.clone())).collect();
        names.sort();
        names.dedup();
        for p in part.props.iter_mut().filter(|p| sign(p)) {
            p.value = whole.places.get(p.value as usize).and_then(|pl| names.iter().position(|n| *n == pl.name)).map_or(-1.0, |k| k as f32);
        }
        Look {
            buildings,
            trees: part.trees.iter().map(m7_scene::world::tree_key).collect(),
            porches,
            core,
            places: names.into_iter().enumerate().map(|(k, n)| (k as u32, n)).collect(),
        }
    }

    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut b = Vec::new();
        let list = |b: &mut Vec<u8>, v: &[u32]| {
            b.extend_from_slice(&(v.len() as u32).to_le_bytes());
            v.iter().for_each(|x| b.extend_from_slice(&x.to_le_bytes()));
        };
        let pts = |b: &mut Vec<u8>, v: &[P2]| {
            b.extend_from_slice(&(v.len() as u32).to_le_bytes());
            v.iter().flatten().for_each(|x| b.extend_from_slice(&x.to_le_bytes()));
        };
        list(&mut b, &self.buildings);
        list(&mut b, &self.trees);
        list(&mut b, &self.porches);
        match &self.core {
            None => b.push(0),
            Some(c) => {
                b.push(1);
                pts(&mut b, &[c.at]);
                pts(&mut b, c.keep.as_slice());
                pts(&mut b, &c.rail);
            }
        }
        b.extend_from_slice(&(self.places.len() as u32).to_le_bytes());
        for (k, n) in &self.places {
            b.extend_from_slice(&k.to_le_bytes());
            b.extend_from_slice(&(n.len() as u32).to_le_bytes());
            b.extend_from_slice(n.as_bytes());
        }
        b
    }

    pub(crate) fn from_bytes(b: &[u8]) -> Result<Look, String> {
        let mut rd = Reader { b, at: 0 };
        let buildings = rd.list()?;
        let trees = rd.list()?;
        let porches = rd.list()?;
        let core = match rd.bytes(1)?[0] {
            0 => None,
            _ => {
                let at = *rd.pts()?.first().ok_or("look: a core without its place")?;
                let keep = rd.pts()?.first().copied();
                let rail = rd.pts()?;
                Some(Core { at, keep, rail })
            }
        };
        let n = rd.u32()? as usize;
        let mut places = Vec::with_capacity(n.min(1 << 16));
        for _ in 0..n {
            let k = rd.u32()?;
            let l = rd.u32()? as usize;
            places.push((k, String::from_utf8(rd.bytes(l)?.to_vec()).map_err(|_| "look: a place name not in UTF-8")?));
        }
        if rd.at != b.len() {
            return Err("look: bytes after its end".into());
        }
        Ok(Look { buildings, trees, porches, core, places })
    }
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let r = self.b.get(self.at..self.at + n).ok_or("look: cut short")?;
        self.at += n;
        Ok(r)
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn list(&mut self) -> Result<Vec<u32>, String> {
        let n = self.u32()? as usize;
        (0..n).map(|_| self.u32()).collect()
    }
    fn pts(&mut self) -> Result<Vec<P2>, String> {
        let n = self.u32()? as usize;
        (0..n)
            .map(|_| {
                let x = f64::from_le_bytes(self.bytes(8)?.try_into().unwrap());
                let z = f64::from_le_bytes(self.bytes(8)?.try_into().unwrap());
                Ok([x, z])
            })
            .collect()
    }
}

thread_local! {
    /// The look of the part drawn on this thread (`with_look`).
    static LOOK: std::cell::RefCell<Option<std::sync::Arc<Look>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` with the scene being drawn on this thread taken as a scene brick (`Look`).
///
/// The look before is put back however `f` ends (a panic caught on the thread too).
pub(crate) fn with_look<R>(look: Option<std::sync::Arc<Look>>, f: impl FnOnce() -> R) -> R {
    struct Back(Option<std::sync::Arc<Look>>);
    impl Drop for Back {
        fn drop(&mut self) {
            let before = self.0.take();
            LOOK.with(|c| *c.borrow_mut() = before);
        }
    }
    let _back = Back(LOOK.with(|c| c.replace(look)));
    f()
}

/// The look of the scene drawn on this thread, if it is a scene brick.
fn look() -> Option<std::sync::Arc<Look>> {
    LOOK.with(|c| c.borrow().clone())
}

/// Draw every building, wall (bore walls excepted: the tunnel draws those) and prop.
///
/// `sink(x, z)`: how far the drawn terrain at (x, z) lies under the 2 m lattice of terrain
/// heights (`road_view::ChunkGround::below`): buildings' and walls' feet, shelter posts and
/// the posts and feet of props reach that much further down, and beached boats lie that
/// much lower, so none stands over a gap where the terrain is drawn lowered. Nothing else
/// moves (a sign on the verge stays on the verge).
pub(crate) fn spawn_scenery(
    tiles: &mut Tiles,
    scene: &Scene,
    t: &SceneTerrain,
    sink: &dyn Fn(f64, f64) -> f64,
) {
    let look = look();
    let core = match &look {
        Some(l) => l.core.clone(),
        None => Core::of(scene),
    };
    let geo = m7_scene::world::georef(scene);
    // (the town work's look: `scene::town_look`)
    let town = crate::scene::town_look(scene);
    let porches: Vec<usize> = match &look {
        Some(l) => l.porches.iter().map(|&k| k as usize).collect(),
        None if town => church_porches(&scene.buildings),
        None => Vec::new(),
    };
    for (k, b) in scene.buildings.iter().enumerate() {
        // (a part's porches are listed by the buildings' own numbers)
        let k = look.as_ref().and_then(|l| l.buildings.get(k)).map_or(k, |&n| n as usize);
        if b.pts.len() < 3 {
            continue;
        }
        let c = centroid(&b.pts);
        if !tiles.near(c[0], c[1], 0.0) {
            continue;
        }
        // (the foot under the lowered terrain along its walls, every metre)
        let deepest = along(&b.pts, true)
            .map(|p| sink(p[0], p[1]))
            .fold(0.0, f64::max);
        let lowered;
        let b = if deepest > 0.0 {
            let mut c = b.clone();
            c.foot -= deepest;
            lowered = c;
            &lowered
        } else {
            b
        };
        building_mesh(
            tiles.at(c[0], c[1], LAYER_BUILDINGS),
            b,
            core.as_ref(),
            &geo,
            t,
            sink,
            match () {
                _ if !town => Monuments::Off,
                _ if porches.contains(&k) => Monuments::Porch,
                _ => Monuments::On,
            },
        );
        if !crate::road_view::low_geometry() {
            building_details(tiles.at(c[0], c[1], LAYER_PROPS), b, core.as_ref(), t, sink);
        }
    }
    for (wi, w) in scene.walls.iter().enumerate() {
        if w.kind == wall::BORE
            || w.pts.len() < 2
            || !tiles.overlaps(crate::road_view::bbox2(w.pts.iter().copied()), 4.0)
        {
            continue;
        }
        if w.kind == wall::KERB {
            // (drawn from the ground set's chunk: `road_view::ground_set`)
        } else if w.kind == wall::RAILING {
            railing_mesh(tiles, w);
        } else {
            wall_mesh(tiles, t, w, &geo, sink, town);
            // (every wall that holds ground, terraces too: the earth up to its top, on every
            // geometry setting: it is the ground the physics feels there)
            wall_backfill(tiles, t, wi, w);
        }
    }
    for p in &scene.props {
        if !tiles.near(p.p[0], p.p[2], 0.0) {
            continue;
        }
        // A town sign's name: the place its value indexes.
        let name = if matches!(p.kind, prop::TOWN_IN | prop::TOWN_OUT | prop::NAME_SIGN)
            && p.value >= 0.0
        {
            match &look {
                Some(l) => l.places.iter().find(|(k, _)| *k == p.value as u32).map(|(_, n)| n.as_str()),
                None => scene.places.get(p.value as usize).map(|pl| pl.name.as_str()),
            }
        } else {
            None
        };
        let d = sink(p.p[0], p.p[2]);
        placed_prop(
            tiles.at(p.p[0], p.p[2], LAYER_PROPS),
            p,
            name,
            d,
            t.sea_level(),
        );
    }
}

/// Prop `p` (a town or name sign's `name`) as drawn where the drawn terrain lies `d` under
/// the lattice (`spawn_scenery`'s `sink`; `sea`: the sea level): its posts' and feet's
/// vertices at and under its foot reach `d` further down; a beached boat lies `d` lower,
/// never under the sea; nothing else moves.
pub(crate) fn placed_prop(b: &mut MeshBuilder, p: &Prop, name: Option<&str>, d: f64, sea: f64) {
    if p.kind == prop::BOAT {
        // (one afloat stays on the water)
        let mut q = *p;
        if p.value < 4.0 {
            q.p[1] -= d.min(p.p[1] - sea).max(0.0);
        }
        prop_mesh(b, &q, name);
        return;
    }
    let start = b.pos.len();
    prop_mesh(b, p, name);
    if d > 0.0 {
        let foot = (p.p[1] + 1e-3) as f32;
        for v in &mut b.pos[start..] {
            if v[1] <= foot {
                v[1] -= d as f32;
            }
        }
    }
}

/// Points every metre or less along a polyline (closed: back to its first point).
fn along(pts: &[[f64; 2]], closed: bool) -> impl Iterator<Item = [f64; 2]> + '_ {
    let n = pts.len();
    let segs = if closed { n } else { n.saturating_sub(1) };
    (0..segs).flat_map(move |i| {
        let (a, c) = (pts[i], pts[(i + 1) % n]);
        let m = dist(a, c).ceil().max(1.0) as usize;
        (0..=m).map(move |j| lerp2(a, c, j as f64 / m as f64))
    })
}

/// How `building_mesh` draws a tall bare-stone building (`is_monument`); `Off` only in a
/// scene without the town work's look (`Monuments::town_look`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Monuments {
    /// As any other building (a house or a row of houses): the scenes without the town
    /// work's look (`scene::town_look`).
    Off,
    /// As a monument (`monument`).
    On,
    /// As a monument that is a church porch (`church_porches`).
    Porch,
}

impl Monuments {
    /// Whether the scene is drawn with the town work's look (`scene::town_look`): with it a
    /// monument is drawn as one, and a long block's cuts keep clear of its corners
    /// (`long_block`).
    pub(crate) fn town_look(self) -> bool {
        self != Monuments::Off
    }
}

/// Building `b` as drawn, by its marks (`core`: a scene file's village core, which marks its houses).
///
/// `sink`: as `spawn_scenery`'s (a shelter's posts). `monuments`: see `Monuments`. Its
/// drawn variety (a core house's extra storeys, facade colours, window spacing, shading,
/// a ruin's or a rock's shape) is drawn from `look_key`, the building's own place on the
/// earth (`geo`: where the scene's metres lie, `m7_scene::world::georef`), so a house
/// looks the same in every bake and every frame that keeps its outline, wherever it
/// stands in the scene's list.
pub(crate) fn building_mesh(
    bld: &mut MeshBuilder,
    b: &Building,
    core: Option<&Core>,
    geo: &Georef,
    t: &SceneTerrain,
    sink: &dyn Fn(f64, f64) -> f64,
    monuments: Monuments,
) {
    // (the skirt's foot under the lowest ground along the walls, sampled every metre: the
    // baked foot, from the footprint's cells, lay up to 0.4 m above it on steep slopes)
    let mut b = b.clone();
    let n = b.pts.len();
    for i in 0..n {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        let m = dist(a, c).ceil().max(1.0) as usize;
        for j in 0..m {
            let p = lerp2(a, c, j as f64 / m as f64);
            b.foot = b.foot.min(t.ground_at(p[0], p[1]));
        }
    }
    let b = &b;
    let k = look_key(&b.pts, geo);
    match b.roof {
        roof::SHELTER => shelter(bld, b, t, sink),
        roof::NONE => ruin(bld, b, k),
        roof::TOWER => watchtower(bld, b),
        roof::ROCK => rock(bld, b, k),
        roof::KEEP => keep(bld, b),
        roof::BASTION => bastion(bld, b),
        roof::OCTAGON => octagon_tower(bld, b),
        // (drawn in the far field, from every distance: `stream::far_builder`)
        roof::PYRAMID | roof::SCULPTURE => {}
        roof::RESTAURANT => {
            let mut hb = b.clone();
            hb.roof = roof::HIP;
            house(bld, &hb, k, false, None, &TOWN, false);
        }
        _ => {
            // (drawn only: footprint, floor and the colliders stay as baked)
            // (the same shape and colours in both details: a house does not change as the car
            // comes near. The mid one leaves out its shutters and balconies)
            let marks = marks_of(b, core);
            let mut hb = b.clone();
            if marks.raised {
                hb.height += core_lift(k);
            }
            // (ochre, tan and buff walls, weathered brown-orange tiles; not walls of dark stone,
            // a castle's, no house colour)
            let pal = if marks.ochre && b.wall_rgb[0] >= STONE_DARK {
                hb.wall_rgb = to_u8(mix(
                    rgb(b.wall_rgb),
                    HEADLAND_FACADES[(hash(k as i64, 713) * HEADLAND_FACADES.len() as f32) as usize % HEADLAND_FACADES.len()],
                    0.85,
                ));
                if b.roof != roof::FLAT {
                    hb.roof_rgb = to_u8(mix(rgb(b.roof_rgb), WEATHERED_TILES, 0.6));
                }
                &HEADLAND
            } else {
                &TOWN
            };
            match long_axis(b) {
                // (a monument is one building, not a row of houses)
                _ if monuments.town_look() && is_monument(&hb) => {
                    monument(bld, &hb, k, pal, monuments == Monuments::Porch)
                }
                Some(axis) => long_block(bld, &hb, k, axis, pal, monuments.town_look()),
                None => house(bld, &hb, k, marks.in_rows, None, pal, false),
            }
        }
    }
}

/// Façade detail drawn with the props (their shorter visibility range; near only): the
/// balconies of a house marked for them (a slab and a dark railing per upper storey on each
/// wall that faces their way), and the seafront restaurant's balconied
/// windows, big doors and lean-to canopy (`roof::RESTAURANT`).
fn building_details(bld: &mut MeshBuilder, b: &Building, core: Option<&Core>, t: &SceneTerrain, sink: &dyn Fn(f64, f64) -> f64) {
    let n = b.pts.len();
    let area2: f64 = (0..n).map(|i| b.pts[i][0] * b.pts[(i + 1) % n][1] - b.pts[(i + 1) % n][0] * b.pts[i][1]).sum();
    let ring_s = if area2 > 0.0 { -1.0 } else { 1.0 };
    let outw = |i: usize| {
        let o = out_normal(b.pts[i], b.pts[(i + 1) % n]);
        [ring_s * o[0], ring_s * o[1]]
    };
    const RAIL: [f32; 4] = [0.14, 0.14, 0.15, 1.0];
    // One balcony on wall `i` from `u0` to `u1` (fractions), its slab at `y`.
    let balcony = |bld: &mut MeshBuilder, i: usize, u0: f64, u1: f64, y: f64, slab_c: [f32; 4]| {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        let o = outw(i);
        let p0 = lerp2(a, c, u0);
        let p1 = lerp2(a, c, u1);
        let d = 0.85;
        let q0 = [p0[0] + d * o[0], p0[1] + d * o[1]];
        let q1 = [p1[0] + d * o[0], p1[1] + d * o[1]];
        let inside = v3(0.5 * (p0[0] + p1[0]) - o[0], y, 0.5 * (p0[1] + p1[1]) - o[1]);
        bld.colour = slab_c;
        // Slab: top, underside, front edge.
        bld.quad(v3(p0[0], y, p0[1]), v3(p1[0], y, p1[1]), v3(q1[0], y, q1[1]), v3(q0[0], y, q0[1]), Some(inside - Vec3::Y));
        bld.quad(v3(p0[0], y - 0.15, p0[1]), v3(p1[0], y - 0.15, p1[1]), v3(q1[0], y - 0.15, q1[1]), v3(q0[0], y - 0.15, q0[1]), Some(inside + Vec3::Y * 2.0));
        bld.quad(v3(q0[0], y - 0.15, q0[1]), v3(q1[0], y - 0.15, q1[1]), v3(q1[0], y, q1[1]), v3(q0[0], y, q0[1]), Some(inside));
        // Railing: front and ends, both faces.
        bld.colour = RAIL;
        let r = 1.0;
        for (e0, e1) in [(q0, q1), (p0, q0), (q1, p1)] {
            let m = v3(0.5 * (e0[0] + e1[0]), y + 0.5, 0.5 * (e0[1] + e1[1]));
            let nn = out_normal(e0, e1);
            for s in [-1.0, 1.0] {
                bld.quad(v3(e0[0], y, e0[1]), v3(e1[0], y, e1[1]), v3(e1[0], y + r, e1[1]), v3(e0[0], y + r, e0[1]), Some(m + v3(s * nn[0], 0.0, s * nn[1]) - v3(0.0, 0.0, 0.0)));
            }
        }
    };
    if b.roof == roof::RESTAURANT {
        // The facade facing the beach (east): the edge whose outward normal points most east.
        let i = (0..n).max_by(|&p, &q| outw(p)[0].total_cmp(&outw(q)[0])).unwrap_or(0);
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        let len = dist(a, c);
        let o = outw(i);
        let at = |u: f64, out: f64, y: f64| {
            let p = lerp2(a, c, u);
            v3(p[0] + out * o[0], y, p[1] + out * o[1])
        };
        let inside = |u: f64, y: f64| at(u, -1.0, y);
        let y0 = b.floor;
        // Three big doors below.
        bld.colour = [0.16, 0.13, 0.11, 1.0];
        for k in 0..3 {
            let u = (k as f64 + 0.5) / 3.0;
            let hw = (1.1 / len).min(0.12);
            bld.quad(at(u - hw, 0.04, y0), at(u + hw, 0.04, y0), at(u + hw, 0.04, y0 + 2.7), at(u - hw, 0.04, y0 + 2.7), Some(inside(u, y0 + 1.0)));
        }
        // Lean-to canopy over the doors on four timber posts: reed mats, one stretch of
        // green corrugated sheet, on a beam along the post tops, with a fascia board at its
        // front edge. (Sizes estimated: a shop-front lean-to, its front a head height over
        // the street.)
        let (cy0, cy1, depth) = (y0 + 3.0, y0 + 2.5, 3.0);
        // (the canopy's thickness: mats on battens, an estimate)
        let thick = 0.08;
        let below = |u: f64| at(u, 1.0, cy0 - 3.0);
        let above = |u: f64| at(u, 1.0, cy0 + 3.0);
        for (u0, u1, c) in [(0.04, 0.62, [0.66, 0.56, 0.38, 1.0]), (0.62, 0.80, [0.30, 0.46, 0.32, 1.0]), (0.80, 0.96, [0.66, 0.56, 0.38, 1.0])] {
            bld.colour = c;
            bld.quad(at(u0, 0.0, cy0), at(u1, 0.0, cy0), at(u1, depth, cy1), at(u0, depth, cy1), Some(below(0.5 * (u0 + u1))));
            bld.colour = shade(c, 0.7);
            bld.quad(at(u0, 0.0, cy0 - thick), at(u1, 0.0, cy0 - thick), at(u1, depth, cy1 - thick), at(u0, depth, cy1 - thick), Some(above(0.5 * (u0 + u1))));
            // The reed mats' seams: darker bands across them, about every 1.2 m.
            if c[1] > 0.5 {
                let m = ((u1 - u0) * len / 1.2).round().max(1.0) as usize;
                bld.colour = shade(c, 0.8);
                for k in 1..m {
                    let u = u0 + (u1 - u0) * k as f64 / m as f64;
                    // (a seam 0.12 m wide in all, an estimate: a mat's bound edge)
                    let w = 0.06 / len;
                    let lift = 0.01;
                    bld.quad(at(u - w, 0.0, cy0 + lift), at(u + w, 0.0, cy0 + lift), at(u + w, depth, cy1 + lift), at(u - w, depth, cy1 + lift), Some(below(u)));
                }
            }
        }
        // Fascia: a board 0.25 m deep along the front edge, both faces.
        bld.colour = [0.40, 0.31, 0.22, 1.0];
        let fascia = 0.25;
        bld.quad(at(0.04, depth, cy1), at(0.96, depth, cy1), at(0.96, depth, cy1 - fascia), at(0.04, depth, cy1 - fascia), Some(at(0.5, depth - 1.0, cy1)));
        bld.quad(at(0.04, depth - 0.02, cy1), at(0.96, depth - 0.02, cy1), at(0.96, depth - 0.02, cy1 - fascia), at(0.04, depth - 0.02, cy1 - fascia), Some(at(0.5, depth + 1.0, cy1)));
        // Posts from the street under each one to the beam under the canopy's front; the
        // beam along their tops.
        bld.colour = [0.36, 0.28, 0.20, 1.0];
        let top = cy1 - thick;
        // (the beam's depth, an estimate: a 14 cm timber over a 3-4 m span between posts)
        let beam = 0.14;
        for k in 0..4 {
            let u = 0.06 + 0.88 * k as f64 / 3.0;
            let p = at(u, depth - 0.15, 0.0);
            let foot = t.height_at_bare(crate::meshes::wx(p.x), crate::meshes::wz(p.z)) - 0.2 - sink(crate::meshes::wx(p.x), crate::meshes::wz(p.z));
            let post_top = top - beam;
            if post_top > foot {
                bld.cuboid(Vec3::new(p.x, (0.5 * (foot + post_top)) as f32, p.z), Vec3::new(0.07, (0.5 * (post_top - foot)) as f32, 0.07), Quat::IDENTITY);
            }
        }
        let (b0, b1) = (at(0.04, depth - 0.15, top - 0.5 * beam), at(0.96, depth - 0.15, top - 0.5 * beam));
        let mid = 0.5 * (b0 + b1);
        let along = b1 - b0;
        let yaw = (-along.z).atan2(along.x);
        bld.cuboid(mid, Vec3::new(0.5 * along.length(), 0.5 * beam as f32, 0.06), Quat::from_rotation_y(yaw));
        // Upstairs: two balcony doors behind white shutters folded back, each on its own
        // balcony.
        let wy = y0 + 4.0;
        for u in [0.3, 0.7] {
            let hw = 0.5 / len;
            bld.colour = [0.16, 0.15, 0.14, 1.0];
            bld.quad(at(u - hw, 0.03, wy), at(u + hw, 0.03, wy), at(u + hw, 0.03, wy + 2.2), at(u - hw, 0.03, wy + 2.2), Some(inside(u, wy + 1.0)));
            bld.colour = [0.92, 0.92, 0.88, 1.0];
            for (s0, s1) in [(-2.0 * hw, -hw), (hw, 2.0 * hw)] {
                bld.quad(at(u + s0, 0.05, wy), at(u + s1, 0.05, wy), at(u + s1, 0.05, wy + 2.2), at(u + s0, 0.05, wy + 2.2), Some(inside(u, wy + 1.0)));
            }
            balcony(bld, i, u - 2.4 * hw, u + 2.4 * hw, wy, [0.78, 0.70, 0.56, 1.0]);
        }
        return;
    }
    let Some(way) = marks_of(b, core).balconies else { return };
    // (houses with a storey over the ground's)
    if !matches!(b.roof, roof::FLAT | roof::GABLE | roof::HIP) || b.height < 5.0 {
        return;
    }
    let storeys = (b.height / 2.9).floor() as usize;
    let slab_c = shade(rgb(b.wall_rgb), 0.85);
    for i in 0..n {
        let o = outw(i);
        let len = dist(b.pts[i], b.pts[(i + 1) % n]);
        // (within 63 degrees of it)
        if o[0] * way[0] + o[1] * way[1] < 0.45 || len < 5.0 {
            continue;
        }
        let m = ((len / 7.0).round() as usize).max(1);
        for s in 1..storeys {
            let y = b.floor + 2.9 * s as f64 - 0.05;
            for k in 0..m {
                let (u0, u1) = ((k as f64 + 0.15) / m as f64, (k as f64 + 0.85) / m as f64);
                balcony(bld, i, u0, u1, y, slab_c);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// 2-D polygon helpers (rings counter-clockwise seen from above, not closed)
// ---------------------------------------------------------------------------------------

/// Twice the signed area (positive: counter-clockwise from above, i.e. +X towards -Z).
pub(crate) fn orient(a: P2, b: P2, c: P2) -> f64 {
    (b[1] - a[1]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[1] - a[1])
}

pub(crate) fn area2(pts: &[P2]) -> f64 {
    let n = pts.len();
    (0..n)
        .map(|i| pts[i][1] * pts[(i + 1) % n][0] - pts[i][0] * pts[(i + 1) % n][1])
        .sum()
}

pub(crate) fn centroid(pts: &[P2]) -> P2 {
    let n = pts.len() as f64;
    let s = pts
        .iter()
        .fold([0.0, 0.0], |a, p| [a[0] + p[0], a[1] + p[1]]);
    [s[0] / n, s[1] / n]
}

/// Outward unit normal of edge a -> b of a counter-clockwise ring.
pub(crate) fn out_normal(a: P2, b: P2) -> P2 {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let l = dx.hypot(dz).max(1e-12);
    [-dz / l, dx / l]
}

/// Ring offset outwards by `d` (negative: inwards), mitred (miters capped at 3 d).
pub(crate) fn offset(pts: &[P2], d: f64) -> Vec<P2> {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            let (n1, n2) = (out_normal(a, b), out_normal(b, c));
            let m = [n1[0] + n2[0], n1[1] + n2[1]];
            let ml = m[0].hypot(m[1]);
            if ml < 1e-9 {
                return [b[0] + d * n1[0], b[1] + d * n1[1]];
            }
            let m = [m[0] / ml, m[1] / ml];
            let k = (d / (m[0] * n1[0] + m[1] * n1[1]).max(1.0 / 3.0))
                .clamp(-3.0 * d.abs(), 3.0 * d.abs());
            [b[0] + k * m[0], b[1] + k * m[1]]
        })
        .collect()
}

/// Sutherland-Hodgman: the part of a ring where `a x + b z + c <= 0`.
pub(crate) fn clip(pts: &[P2], h: [f64; 3]) -> Vec<P2> {
    let f = |p: P2| h[0] * p[0] + h[1] * p[1] + h[2];
    let n = pts.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        let (fp, fq) = (f(p), f(q));
        if fp <= 0.0 {
            out.push(p);
        }
        if (fp <= 0.0) != (fq <= 0.0) {
            let t = fp / (fp - fq);
            out.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
        }
    }
    out.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-7);
    if out.len() > 1
        && (out[0][0] - out[out.len() - 1][0]).hypot(out[0][1] - out[out.len() - 1][1]) < 1e-7
    {
        out.pop();
    }
    out
}

/// The part of a ring where `a x + b z + c <= 0` as separate simple rings: where the line
/// crosses a concave ring more than twice, `clip` joins the pieces by edges running along
/// the line through the gap between them (walls in the air, a roof over the gap); here the
/// crossings, sorted along the line, pair up as the stretches of the line inside the ring,
/// and each piece is closed along its own stretch only.
pub(crate) fn clip_parts(pts: &[P2], h: [f64; 3]) -> Vec<Vec<P2>> {
    let f = |p: P2| h[0] * p[0] + h[1] * p[1] + h[2];
    let n = pts.len();
    // (nodes: kept vertices and crossings; per crossing its node, its place along the line
    // and whether the ring leaves the kept side there)
    let mut nodes: Vec<(P2, Option<usize>)> = Vec::new();
    let mut cross: Vec<(usize, f64, bool)> = Vec::new();
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        let (fp, fq) = (f(p), f(q));
        if fp <= 0.0 {
            nodes.push((p, None));
        }
        if (fp <= 0.0) != (fq <= 0.0) {
            let t = fp / (fp - fq);
            let x = [p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])];
            cross.push((nodes.len(), -h[1] * x[0] + h[0] * x[1], fp <= 0.0));
            nodes.push((x, Some(cross.len() - 1)));
        }
    }
    if cross.is_empty() {
        return if nodes.len() == n && n >= 3 {
            vec![pts.to_vec()]
        } else {
            Vec::new()
        };
    }
    let mut order: Vec<usize> = (0..cross.len()).collect();
    order.sort_by(|&a, &b| cross[a].1.total_cmp(&cross[b].1));
    let mut partner = vec![usize::MAX; cross.len()];
    for w in order.chunks(2) {
        if let [a, b] = *w {
            partner[a] = b;
            partner[b] = a;
        }
    }
    let len = nodes.len();
    let mut used = vec![false; len];
    let mut out = Vec::new();
    for start in 0..len {
        let Some(ci) = nodes[start].1 else { continue };
        if used[start] || cross[ci].2 {
            continue;
        }
        let mut poly = Vec::new();
        let mut k = start;
        for _ in 0..2 * len + 2 {
            used[k] = true;
            poly.push(nodes[k].0);
            if let Some(c) = nodes[k].1.filter(|&c| cross[c].2) {
                let Some(&(j, _, _)) = cross.get(partner[c]) else {
                    break;
                };
                if j == start {
                    break;
                }
                k = j;
                continue;
            }
            k = (k + 1) % len;
            if k == start {
                break;
            }
        }
        poly.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-7);
        if poly.len() > 1
            && (poly[0][0] - poly[poly.len() - 1][0]).hypot(poly[0][1] - poly[poly.len() - 1][1])
                < 1e-7
        {
            poly.pop();
        }
        if poly.len() >= 3 {
            out.push(poly);
        }
    }
    out
}

/// Ring with each edge moved outwards by its own distance (`d[i]` for edge i -> i + 1;
/// mitred, a miter capped at 3 times the larger distance).
pub(crate) fn offset_edges(pts: &[P2], d: &[f64]) -> Vec<P2> {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let ip = (i + n - 1) % n;
            let (a, b, c) = (pts[ip], pts[i], pts[(i + 1) % n]);
            let (n1, n2) = (out_normal(a, b), out_normal(b, c));
            let (d1, d2) = (d[ip], d[i]);
            // b + x solves x.n1 = d1, x.n2 = d2.
            let det = n1[0] * n2[1] - n1[1] * n2[0];
            let cap = 3.0 * d1.abs().max(d2.abs());
            if det.abs() < 1e-6 {
                return [b[0] + d2 * n2[0], b[1] + d2 * n2[1]];
            }
            let x = [
                (d1 * n2[1] - d2 * n1[1]) / det,
                (n1[0] * d2 - n2[0] * d1) / det,
            ];
            let l = x[0].hypot(x[1]);
            let k = if l > cap && l > 1e-12 { cap / l } else { 1.0 };
            [b[0] + k * x[0], b[1] + k * x[1]]
        })
        .collect()
}

/// Ear-clipping triangulation of a simple ring (either orientation); falls back to a fan.
pub(crate) fn triangulate(pts: &[P2]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    let sign = if area2(pts) >= 0.0 { 1.0 } else { -1.0 };
    let mut idx: Vec<usize> = (0..n).collect();
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < 4 * n * n {
        guard += 1;
        let m = idx.len();
        let mut found = false;
        for k in 0..m {
            let (ia, ib, ic) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            if sign * orient(a, b, c) <= 1e-12 {
                continue;
            }
            let blocked = idx.iter().any(|&j| {
                if j == ia || j == ib || j == ic {
                    return false;
                }
                let p = pts[j];
                sign * orient(a, b, p) >= 0.0
                    && sign * orient(b, c, p) >= 0.0
                    && sign * orient(c, a, p) >= 0.0
            });
            if blocked {
                continue;
            }
            out.push([ia, ib, ic]);
            idx.remove(k);
            found = true;
            break;
        }
        if !found {
            break;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    } else {
        for k in 1..idx.len().saturating_sub(1) {
            out.push([idx[0], idx[k], idx[k + 1]]);
        }
    }
    out
}

/// Parameters in (0, 1) along a -> b where the active roof plane changes.
fn roof_breaks(planes: &[[f64; 3]], a: P2, b: P2) -> Vec<f64> {
    let mut ts = vec![0.0, 1.0];
    let val = |p: &[f64; 3], q: P2| p[0] * q[0] + p[1] * q[1] + p[2];
    for i in 0..planes.len() {
        for j in i + 1..planes.len() {
            let (fa, fb) = (
                val(&planes[i], a) - val(&planes[j], a),
                val(&planes[i], b) - val(&planes[j], b),
            );
            if (fa > 0.0) != (fb > 0.0) && (fa - fb).abs() > 1e-12 {
                let t = fa / (fa - fb);
                if t > 1e-6 && t < 1.0 - 1e-6 {
                    ts.push(t);
                }
            }
        }
    }
    ts.sort_by(|x, y| x.total_cmp(y));
    ts.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
    ts
}

fn lerp2(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
}

// ---------------------------------------------------------------------------------------
// Buildings
// ---------------------------------------------------------------------------------------

/// How far a house's foundation skirt reaches under the lowest ground of its footprint [m]
/// (0.3 m left the downhill wall of some houses on slopes standing over the drawn ground:
/// at least 0.5 m under the ground along the walls, test `buildings_are_closed`).
const SKIRT_DEPTH: f64 = 0.6;

const WINDOW: [f32; 4] = [0.17, 0.19, 0.18, 1.0];
const SHUTTER: [f32; 4] = [0.24, 0.32, 0.24, 1.0];
const DOOR: [f32; 4] = [0.33, 0.22, 0.14, 1.0];

/// The village whose shore-side core is drawn denser and taller (see `in_core`).
const CORE_PLACE: &str = "Castel di Tusa";

/// Whether house `b` is in the shore-side core of the village at `p`: within 320 m of
/// the place's point, its floor under 30 m above the sea, at most four storeys as baked.
fn in_core(b: &Building, p: P2) -> bool {
    let c = centroid(&b.pts);
    dist(c, p) < 320.0
        && b.floor < 30.0
        && b.height < 12.5
        && !crate::structures_view::is_station(b)
}

/// How `b` is drawn: its own marks, or those a scene file's `core` gives it.
fn marks_of(b: &Building, core: Option<&Core>) -> Marks {
    let Some(core) = core else { return b.marks };
    let (c, in_town) = (centroid(&b.pts), in_core(b, core.at));
    Marks {
        in_rows: in_town,
        // (not the low-lying seafront rows: their lidar heights hold, 2-3 storeys)
        raised: in_town && b.floor >= 9.0,
        balconies: (b.floor < 9.0 && dist(c, core.at) <= 1600.0).then_some([0.0, -1.0]),
        ochre: core.headland(c),
    }
}

/// The grid a house's place is taken on for its look (`look_key`): per degree of latitude
/// and of longitude, 222,640 steps of 0.5 / 111,320 degree (0.5 m north-south; east-west
/// 0.39 m at Tusa, 0.35 m at the Busa). Not a round number of micro-degrees: the map's
/// corners are whole tenths of a micro-degree, and on a grid of 5 micro-degrees the
/// corners' mean of 8 of tusa-cefalu's houses lay exactly on a cell's edge, where the last
/// bits of the frame's arithmetic pick the side.
const LOOK_STEPS_PER_DEG: f64 = 222_640.0;

/// The seed of a building's drawn variety (`building_mesh`): the mean of its outline's
/// corners, turned into latitude and longitude through the scene's georeference (`geo`),
/// on a fixed grid of 0.5 / 111,320 degree (`LOOK_STEPS_PER_DEG`), hashed to 24 bits. It is the
/// building's own place on the earth: a bake that adds or drops other buildings, changes
/// its heights, moves the scene's origin or keeps it in another frame (a scene pack's UTM
/// metres, scene bricks' world frame) leaves it as it was.
pub(crate) fn look_key(pts: &[P2], geo: &Georef) -> usize {
    let n = pts.len().max(1) as f64;
    let m = pts.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0], a[1] + p[1]]);
    point_key([m[0] / n, m[1] / n], geo)
}

/// The seed of a drawn look kept by one point (a wall's first point: its faces', its
/// masonry's, its kerb's paving's and its earth's shades; a tree's foot): the point turned
/// into latitude and longitude through the scene's georeference (`geo`), on `look_key`'s
/// grid, hashed to 24 bits. The same point on the earth gets the same key in every frame
/// and about every origin.
pub(crate) fn point_key(p: P2, geo: &Georef) -> usize {
    let ll = geo.latlon(p);
    let q = |v: f64| (v * LOOK_STEPS_PER_DEG).round() as i64;
    (hash(q(ll[0]), q(ll[1])) * (1u32 << 24) as f32) as usize
}

/// The seed of wall `w`'s look (its faces' shades, its masonry, a kerb's paving, the earth
/// behind it): its first point's `point_key`.
pub(crate) fn wall_key(w: &Wall, geo: &Georef) -> i64 {
    point_key(w.pts[0], geo) as i64
}

/// Extra wall height of a raised house [m]: none, one or two storeys (0.2 / 0.55 / 0.25:
/// about one storey on average; the real houses by the shore are 2-4 storeys, the
/// lidar-fitted boxes often a storey short of that).
fn core_lift(k: usize) -> f64 {
    let h = hash(k as i64, 901);
    if h < 0.2 {
        0.0
    } else if h < 0.75 {
        2.9
    } else {
        5.8
    }
}

/// The village core (`CORE_PLACE`) and its old headland: the castle's keep and the
/// railway that runs along the foot of the headland (from the scene's data).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Core {
    /// The core's place point.
    pub(crate) at: P2,
    /// The castle's keep (`roof::KEEP`, the nearest within 600 m of the place), if any.
    keep: Option<P2>,
    /// The stretch within the core's reach of the railway line passing nearest the place (x, z).
    rail: Vec<P2>,
}

/// Within this distance of the keep a house is on the old headland whichever side of the
/// railway it stands (the houses round the castle rock, over the railway's tunnel) [m].
const HEADLAND_KEEP_R: f64 = 110.0;

/// The farthest from the core's place a house takes anything from it (the taller
/// houses of `building_details`, 1600 m), with room [m].
const CORE_REACH: f64 = 1700.0;

impl Core {
    /// Whether a part holding `buildings` keeps the core: a building of it within the
    /// core's reach.
    pub(crate) fn kept_by(&self, buildings: &[Building]) -> bool {
        buildings.iter().any(|b| b.pts.len() >= 3 && dist(centroid(&b.pts), self.at) <= CORE_REACH)
    }

    /// A core at `at` with neither keep nor railway (for tests).
    #[cfg(test)]
    pub(crate) fn at(at: P2) -> Core {
        Core { at, keep: None, rail: Vec::new() }
    }

    pub(crate) fn of(scene: &Scene) -> Option<Core> {
        let at = scene.places.iter().find(|p| p.name == CORE_PLACE)?.p;
        let keep = scene
            .buildings
            .iter()
            .filter(|b| b.roof == roof::KEEP && b.pts.len() >= 3)
            .map(|b| centroid(&b.pts))
            .filter(|c| dist(*c, at) < 600.0)
            .min_by(|a, b| dist(*a, at).total_cmp(&dist(*b, at)));
        let rail = scene
            .railway
            .iter()
            .map(|l| l.pts.iter().map(|p| [p[0], p[2]]).collect::<Vec<P2>>())
            .filter(|l| l.len() >= 2)
            .min_by(|a, b| {
                let d = |l: &Vec<P2>| l.iter().map(|q| dist(*q, at)).fold(f64::INFINITY, f64::min);
                d(a).total_cmp(&d(b))
            })
            .unwrap_or_default();
        Some(Core { at, keep, rail: Core::near_rail(&rail, at) })
    }

    /// The stretch of the line `rail` within the core's reach of the place `at` (round its
    /// nearest point, a point more at each end): what `rail_side` needs for the core's
    /// houses, and the same however far the line runs in the scene it was found in.
    fn near_rail(rail: &[P2], at: P2) -> Vec<P2> {
        let Some(k) = (0..rail.len()).min_by(|&a, &b| dist(rail[a], at).total_cmp(&dist(rail[b], at))) else {
            return Vec::new();
        };
        let near = |i: &usize| dist(rail[*i], at) <= CORE_REACH;
        let lo = (0..=k).rev().take_while(near).last().unwrap_or(k).saturating_sub(1);
        let hi = ((k..rail.len()).take_while(near).last().unwrap_or(k) + 1).min(rail.len() - 1);
        rail[lo..=hi].to_vec()
    }

    /// Which side of the railway (x, z) lies on (by the nearest segment's line: past the
    /// line's ends, its end segments run on straight).
    fn rail_side(&self, p: P2) -> f64 {
        let near = self.rail.windows(2).min_by(|a, b| {
            let d = |s: &[P2]| seg_dist2(s[0], s[1], p);
            d(a).total_cmp(&d(b))
        });
        near.map_or(0.0, |s| orient(s[0], s[1], p).signum())
    }

    /// Whether a house at `c` (its centroid) is on the old headland: near the castle's keep,
    /// or nearer the keep than the place and on the keep's side of the railway (the dense
    /// houses between the railway and the point; not the seafront rows east and west, nor
    /// the newer houses up the slope behind the railway).
    fn headland(&self, c: P2) -> bool {
        let Some(k) = self.keep else { return false };
        dist(c, k) < HEADLAND_KEEP_R
            || (dist(c, k) < dist(c, self.at) && self.rail.len() >= 2 && self.rail_side(c) == self.rail_side(k))
    }
}

/// Squared distance from `p` to segment a-b.
fn seg_dist2(a: P2, b: P2, p: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
    let u = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
    let q = [a[0] + u * d[0] - p[0], a[1] + u * d[1] - p[1]];
    q[0] * q[0] + q[1] * q[1]
}

/// The facade colours a house draws its fronts from and the tiles of its pitched roofs:
/// `core` for the party-walled rows of a core house, `long` for the fronts of a long block.
pub(crate) struct Palette {
    core: &'static [[f32; 4]],
    long: &'static [[f32; 4]],
    roof: [f32; 4],
}

/// The town (every village house but the old headland's).
const TOWN: Palette = Palette {
    core: &CORE_FACADES,
    long: &LONG_FACADES,
    roof: TERRACOTTA,
};

/// The old headland round the castle (`Core::headland`).
const HEADLAND: Palette = Palette {
    core: &HEADLAND_FACADES,
    long: &HEADLAND_FACADES,
    roof: WEATHERED_TILES,
};

/// Facade colours of the old houses on the headland, as photographs of the village from the
/// hill and from the breakwater show them: ochre, tan and warm buff, one white and one pale
/// salmon as the rare exceptions (one pick in ten each), no pink or yellow. Ordered so that
/// neighbours in the list differ clearly (light and dark alternate).
const HEADLAND_FACADES: [[f32; 4]; 10] = [
    [0.80, 0.62, 0.40, 1.0],
    [0.88, 0.80, 0.66, 1.0],
    [0.74, 0.62, 0.48, 1.0],
    [0.86, 0.74, 0.56, 1.0],
    [0.77, 0.65, 0.50, 1.0],
    [0.92, 0.90, 0.85, 1.0],
    [0.83, 0.68, 0.48, 1.0],
    [0.89, 0.82, 0.70, 1.0],
    [0.76, 0.60, 0.44, 1.0],
    [0.88, 0.72, 0.62, 1.0],
];

/// A wall colour whose red is under this is stone (the castle's), not a house's render
/// (the baker's house colours all have 214 or more).
const STONE_DARK: u8 = 180;

/// Pitched roofs of the old headland: the tiles a browner, more weathered orange than the
/// newer houses' (`TERRACOTTA`).
const WEATHERED_TILES: [f32; 4] = [0.64, 0.42, 0.29, 1.0];

/// Facade colours of the village houses: cream, ochre, pale yellow, white, an occasional
/// pink.
const CORE_FACADES: [[f32; 4]; 6] = [
    [0.90, 0.85, 0.72, 1.0],
    [0.84, 0.68, 0.45, 1.0],
    [0.93, 0.86, 0.60, 1.0],
    [0.93, 0.92, 0.88, 1.0],
    [0.88, 0.80, 0.66, 1.0],
    [0.88, 0.72, 0.64, 1.0],
];

/// Facade colours of the fronts of a long block, ordered so that neighbours in the list
/// differ clearly: white, ochre, cream, pink, pale yellow, light ochre.
const LONG_FACADES: [[f32; 4]; 6] = [
    [0.94, 0.93, 0.89, 1.0],
    [0.84, 0.62, 0.36, 1.0],
    [0.90, 0.83, 0.68, 1.0],
    [0.90, 0.70, 0.63, 1.0],
    [0.93, 0.85, 0.62, 1.0],
    [0.87, 0.72, 0.50, 1.0],
];
/// Pitched roofs of the fronts of a long block.
// (Orange-tan, as the tiled roofs read in photographs of the village from the hill and
// from the breakwater; the pinks and the yellow of the fronts are pale there too.)
const TERRACOTTA: [f32; 4] = [0.74, 0.44, 0.27, 1.0];

fn to_u8(c: [f32; 4]) -> [u8; 3] {
    [
        (c[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (c[2].clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

/// Footprint extent [min, max] along unit direction `d`.
fn extent(pts: &[P2], d: P2) -> [f64; 2] {
    pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY], |r, p| {
        let u = p[0] * d[0] + p[1] * d[1];
        [r[0].min(u), r[1].max(u)]
    })
}

/// A long block (house roof, not a station, over 18 m along its longest side's direction):
/// that direction, else None.
fn long_axis(b: &Building) -> Option<P2> {
    if !matches!(b.roof, roof::FLAT | roof::GABLE | roof::HIP)
        || crate::structures_view::is_station(b)
    {
        return None;
    }
    let n = b.pts.len();
    let i = (0..n).max_by(|&i, &j| {
        dist(b.pts[i], b.pts[(i + 1) % n]).total_cmp(&dist(b.pts[j], b.pts[(j + 1) % n]))
    })?;
    let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
    let l = dist(a, c);
    if l < 1e-6 {
        return None;
    }
    let d = [(c[0] - a[0]) / l, (c[1] - a[1]) / l];
    let e = extent(&b.pts, d);
    (e[1] - e[0] > 18.0).then_some(d)
}

/// How far a cut across a long block stays from every corner of its footprint, along the
/// block [m], with the town work's look (`scene::town_look`): the farthest a corner of a
/// front's offset rings moves from the corner (the eaves' `OVERHANG` out and the coping's
/// 0.25 m in, each mitre capped at 3 times its distance, `offset_edges`), so no ring of a
/// front reaches across its cut. A cut 1-15 cm from a corner left a front a sliver or a
/// narrow wedge there, its coping's inner face standing in the neighbour across the cut,
/// turned inward (two Cefalù blocks in a bake of the coast road with the town, test
/// `buildings_are_closed`). Geometry, not a fit.
const CUT_CLEAR: f64 = 3.0 * OVERHANG;

/// A pitched roof's overhang past the walls (eaves) [m].
const OVERHANG: f64 = 0.35;

/// The shortest front a moved cut leaves [m]: half the shortest spacing of the cuts (6 m).
const MIN_FRONT: f64 = 3.0;

/// A long block drawn as a row of fronts: cut across `axis` every 6-10 m, each front its
/// own facade colour from the town palette, its eaves 0-0.8 m above the block's, and part
/// of the fronts of a flat-roofed block under a terracotta gable (the rest a tinted flat
/// roof). Drawn only: footprint, floor and colliders stay as baked. With the town work's
/// look (`town`, `scene::town_look`) each cut keeps `CUT_CLEAR` from every corner; without
/// it the cuts stand where they fall, as before it.
fn long_block(bld: &mut MeshBuilder, b: &Building, k: usize, d: P2, pal: &Palette, town: bool) {
    let e = extent(&b.pts, d);
    let len = e[1] - e[0];
    let m = (len / (6.0 + 4.0 * hash(k as i64, 707) as f64))
        .round()
        .max(2.0) as usize;
    let mut nominal = vec![e[0]];
    for j in 1..m {
        nominal.push(
            e[0] + len * (j as f64 + 0.3 * (hash(k as i64, 710 + j as i64) as f64 - 0.5))
                / m as f64,
        );
    }
    nominal.push(e[1]);
    // (with the town's look, each cut `CUT_CLEAR` or more from every corner along the block:
    // moved to the nearest place that is, leaving fronts of `MIN_FRONT` or more, else left
    // out - the two fronts one; without it, the nominal cuts)
    let mut cuts = vec![e[0]];
    // (the nominal cut each slice starts at)
    let mut from = vec![0];
    if town {
        let us: Vec<f64> = b.pts.iter().map(|p| p[0] * d[0] + p[1] * d[1]).collect();
        let clear = |u: f64| us.iter().all(|&c| (c - u).abs() >= CUT_CLEAR - 1e-9);
        for j in 1..m {
            let (c, lo, hi) = (
                nominal[j],
                cuts[cuts.len() - 1] + MIN_FRONT,
                nominal[j + 1] - MIN_FRONT,
            );
            let at = std::iter::once(c)
                .chain(us.iter().flat_map(|&u| [u - CUT_CLEAR, u + CUT_CLEAR]))
                .filter(|&u| u >= lo && u <= hi && clear(u))
                .min_by(|a, b| (a - c).abs().total_cmp(&(b - c).abs()));
            if let Some(u) = at {
                cuts.push(u);
                from.push(j);
            }
        }
    } else {
        cuts.extend_from_slice(&nominal[1..m]);
        from.extend(1..m);
    }
    cuts.push(e[1]);
    let inner: Vec<f64> = cuts[1..cuts.len() - 1].to_vec();
    let v = [-d[1], d[0]];
    let pitched_share = if b.roof == roof::FLAT {
        0.3 + 0.4 * hash(k as i64, 720)
    } else {
        1.0
    };
    let nf = pal.long.len();
    // (each front's look - facade colour, eaves, gable or flat - is that of the front at the
    // same nominal cut and piece: where a cut moved or was left out, the block's other
    // fronts keep theirs, and a block whose cuts all stay draws as before)
    let nominal_fronts = front_pieces(b, k, d, &nominal, nf);
    let pieces = if cuts == nominal {
        nominal_fronts
    } else {
        let mut out: Vec<(usize, Vec<P2>, i64, usize)> = Vec::new();
        for (j, poly, _, _) in front_pieces(b, k, d, &cuts, nf) {
            let jn = from[j];
            let q = out.iter().filter(|o| o.0 == jn).count();
            let (seed, colour) = nominal_fronts
                .iter()
                .filter(|o| o.0 == jn)
                .nth(q)
                .map(|o| (o.2, o.3))
                .unwrap_or_else(|| {
                    let seed = k as i64 * 131 + jn as i64 + 1000 * (q as i64 + 1);
                    (seed, (hash(seed, 731) * nf as f32) as usize % nf)
                });
            out.push((jn, poly, seed, colour));
        }
        out
    };
    let mut fronts: Vec<(i64, Building)> = Vec::new();
    for (_, poly, seed, colour) in pieces {
        let mut s = b.clone();
        s.pts = poly;
        s.wall_rgb = to_u8(mix(rgb(b.wall_rgb), pal.long[colour], 0.9));
        s.height += 0.4 * ((hash(seed, 732) * 3.0) as usize).min(2) as f64;
        if hash(seed, 740) < pitched_share {
            let depth = extent(&s.pts, v);
            if s.roof == roof::FLAT {
                s.roof = roof::GABLE;
                s.roof_h = (0.22 * (depth[1] - depth[0])).clamp(1.2, 2.6);
            }
            s.ridge = m7_scene::shapes::yaw_of(d);
            s.roof_rgb = to_u8(shade(pal.roof, 0.9 + 0.2 * hash(seed, 741)));
        } else {
            s.roof_rgb = to_u8(mix(
                rgb(b.roof_rgb),
                pal.roof,
                0.25 + 0.3 * hash(seed, 742),
            ));
        }
        fronts.push((seed, s));
    }
    // (a party wall is drawn only where its front stands over the neighbour across the cut:
    // the neighbour's eaves and roof planes at a point just across it)
    let tops: Vec<(f64, Vec<[f64; 3]>)> = fronts
        .iter()
        .map(|(_, s)| (s.floor + s.height, m7_scene::shapes::roof_planes(s)))
        .collect();
    for (i, (seed, s)) in fronts.iter().enumerate() {
        let across = |p: P2| -> Option<(f64, Vec<[f64; 3]>)> {
            fronts
                .iter()
                .enumerate()
                .find(|(j, (_, o))| *j != i && inside_ring(&o.pts, p))
                .map(|(j, _)| tops[j].clone())
        };
        house(
            bld,
            s,
            *seed as usize,
            true,
            Some((d, &inner, &across)),
            pal,
            false,
        );
    }
}

/// The fronts of a long block cut at `cuts` (from end to end along `d`): per front its
/// slice, footprint, seed and facade colour (of the `nf` in the palette), in order along
/// the block. Each slice of a concave block may fall apart into separate pieces, each its
/// own front, closed along its own stretch of the cut (`clip_parts`), seeded apart; slivers
/// under 1 m2 are left out. The colours step on from front to front.
fn front_pieces(
    b: &Building,
    k: usize,
    d: P2,
    cuts: &[f64],
    nf: usize,
) -> Vec<(usize, Vec<P2>, i64, usize)> {
    let mut slices = Vec::new();
    for j in 0..cuts.len() - 1 {
        for a in clip_parts(&b.pts, [-d[0], -d[1], cuts[j]]) {
            for poly in clip_parts(&a, [d[0], d[1], -cuts[j + 1]]) {
                slices.push((j, poly));
            }
        }
    }
    let mut prev = (hash(k as i64, 711) * nf as f32) as usize % nf;
    let mut last = usize::MAX;
    let mut out = Vec::new();
    for (pi, (j, poly)) in slices.into_iter().enumerate() {
        if poly.len() < 3 || area2(&poly).abs() < 2.0 {
            continue;
        }
        // (a second piece of one slice: a front of its own, seeded apart)
        let seed = k as i64 * 131 + j as i64 + if j == last { 1000 * pi as i64 } else { 0 };
        last = j;
        prev = (prev + 2 + (hash(seed, 731) * 3.0) as usize) % nf;
        out.push((j, poly, seed, prev));
    }
    out
}

/// Whether point `p` lies inside ring `pts` (even-odd rule).
pub(crate) fn inside_ring(pts: &[P2], p: P2) -> bool {
    let n = pts.len();
    let mut c = false;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            c = !c;
        }
    }
    c
}

/// A monument: a building of bare stone (`STONE_WALLS`: the baker's colours for castles,
/// ruins, historic buildings and the cathedral) 10 m or more to its eaves. In the scenes
/// today: Cefalù's cathedral and its old town's tall historic buildings (the Osterio Magno,
/// the Osterio piccolo and others mapped as historic); Castel di Tusa's castle is drawn as
/// a ruin before this test, and its headland houses are re-coloured. Drawn whole (not as a
/// row of houses), without a house's windows or door: a row of narrow openings high up on
/// each wall.
fn is_monument(b: &Building) -> bool {
    STONE_WALLS.contains(&b.wall_rgb) && b.height >= 10.0
}

/// The church porches among the buildings (by index): a flat-roofed monument
/// (`is_monument`) whose ends each touch a bell tower (`roof::KEEP`, `BELFRY_MIN` or taller;
/// a tower's corner within 1 m of its outline) - Cefalù's cathedral, where the baker puts
/// the porch between its towers (`Building::roof` of a cathedral).
pub(crate) fn church_porches(bs: &[Building]) -> Vec<usize> {
    let towers: Vec<&Building> = bs.iter().filter(|b| b.roof == roof::KEEP && b.height >= BELFRY_MIN).collect();
    let near = |b: &Building, p: P2| {
        let n = b.pts.len();
        (0..n).any(|i| {
            let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
            let l2 = (c[0] - a[0]).powi(2) + (c[1] - a[1]).powi(2);
            let f = (((p[0] - a[0]) * (c[0] - a[0]) + (p[1] - a[1]) * (c[1] - a[1])) / l2.max(1e-9)).clamp(0.0, 1.0);
            dist(p, [a[0] + f * (c[0] - a[0]), a[1] + f * (c[1] - a[1])]) < 1.0
        })
    };
    if towers.len() < 2 {
        return Vec::new();
    }
    bs.iter()
        .enumerate()
        .filter(|(_, b)| b.roof == roof::FLAT && b.pts.len() >= 3 && is_monument(b))
        .filter(|(_, b)| towers.iter().filter(|t| t.pts.iter().any(|&p| near(b, p))).count() >= 2)
        .map(|(k, _)| k)
        .collect()
}

/// A monument (`is_monument`): drawn as a house of its own (no row of fronts), in its stone.
/// A church porch (`church_porches`) has three round arches on each long wall, from its
/// floor to two thirds of its height (Cefalù's: three arches on four columns, public photos;
/// the proportions estimated), dark under them.
fn monument(bld: &mut MeshBuilder, b: &Building, k: usize, pal: &Palette, porch: bool) {
    house(bld, b, k, false, None, pal, true);
    if !porch {
        return;
    }
    let n = b.pts.len();
    // (the walls: runs of edges within 5 degrees of each other's direction, a wall cut by a
    // corner of the outline on its line being one wall)
    let heading = |i: usize| {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        (c[1] - a[1]).atan2(c[0] - a[0])
    };
    let turn = |i: usize| {
        let d = heading((i + 1) % n) - heading(i);
        d.sin().atan2(d.cos()).abs()
    };
    let Some(start) = (0..n).find(|&i| turn((i + n - 1) % n) > 5f64.to_radians()) else {
        return;
    };
    let mut walls: Vec<(P2, P2)> = Vec::new();
    let mut i = start;
    loop {
        let a = b.pts[i];
        while turn(i) <= 5f64.to_radians() {
            i = (i + 1) % n;
        }
        walls.push((a, b.pts[(i + 1) % n]));
        i = (i + 1) % n;
        if i == start {
            break;
        }
    }
    walls.sort_by(|p, q| dist(q.0, q.1).total_cmp(&dist(p.0, p.1)));
    let c2 = centroid(&b.pts);
    let inside = v3(c2[0], b.floor + 0.5 * b.height, c2[1]);
    bld.colour = [0.16, 0.14, 0.12, 1.0];
    for &(a, c) in walls.iter().take(2) {
        let len = dist(a, c);
        let dir = [(c[0] - a[0]) / len, (c[1] - a[1]) / len];
        let o = {
            let q = out_normal(a, c);
            // (outward: away from the centroid)
            let m = [0.5 * (a[0] + c[0]), 0.5 * (a[1] + c[1])];
            if (m[0] - c2[0]) * q[0] + (m[1] - c2[1]) * q[1] < 0.0 { [-q[0], -q[1]] } else { q }
        };
        let hw = 0.33 * len / 3.0;
        let spring = b.floor + (2.0 / 3.0) * b.height - hw;
        for j in 0..3 {
            let u = len * (j as f64 + 0.5) / 3.0;
            let m = [a[0] + u * dir[0] + 0.04 * o[0], a[1] + u * dir[1] + 0.04 * o[1]];
            let (p, q) = ([m[0] - hw * dir[0], m[1] - hw * dir[1]], [m[0] + hw * dir[0], m[1] + hw * dir[1]]);
            bld.quad(v3(p[0], b.floor, p[1]), v3(q[0], b.floor, q[1]), v3(q[0], spring, q[1]), v3(p[0], spring, p[1]), Some(inside));
            for s in 0..8 {
                let (t0, t1) = (std::f64::consts::PI * s as f64 / 8.0, std::f64::consts::PI * (s + 1) as f64 / 8.0);
                let pt = |t: f64| v3(m[0] + hw * t.cos() * dir[0], spring + hw * t.sin(), m[1] + hw * t.cos() * dir[1]);
                bld.tri(v3(m[0], spring, m[1]), pt(t0), pt(t1), Some(inside));
            }
        }
    }
}

/// A house (or a flat-roofed block): foundation skirt, walls up to the roof line,
/// windows and a door, the roof with a small overhang (gable / hip) or a coping (flat).
/// Marked `in_rows` (`core`) a long wall reads as a row of houses: every 6-10 m its own
/// facade colour, with a pilaster at each party wall. `inner` (axis, cut positions along
/// it): walls on those cuts are party walls between fronts of one long block, drawn
/// plain (no skirt, openings, pilasters or coping) where a neighbour may stand lower.
/// `monument`: a monument's walls (`monument`): a row of narrow openings high up, no
/// windows or door.
/// The neighbour across a party wall at a point just across it: its eaves and roof planes.
type Across<'a> = &'a dyn Fn(P2) -> Option<(f64, Vec<[f64; 3]>)>;

fn house(
    bld: &mut MeshBuilder,
    b: &Building,
    k: usize,
    core: bool,
    inner: Option<(P2, &[f64], Across)>,
    pal: &Palette,
    monument: bool,
) {
    let is_inner = |a: P2, c: P2| {
        inner.is_some_and(|(d, cuts, _)| {
            let (ua, uc) = (a[0] * d[0] + a[1] * d[1], c[0] * d[0] + c[1] * d[1]);
            cuts.iter()
                .any(|&u| (ua - u).abs() < 1e-4 && (uc - u).abs() < 1e-4)
        })
    };
    let planes = roof_planes(b);
    let eave = b.floor + b.height;
    let wall_c = rgb(b.wall_rgb);
    let skirt_c = shade(mix(wall_c, [0.55, 0.50, 0.44, 1.0], 0.6), 0.8);
    let roof_c = rgb(b.roof_rgb);
    let n = b.pts.len();
    let c2 = centroid(&b.pts);
    // (each wall's faces turned away from a point 1 m inside that wall, and its outward
    // normal from the ring's turning sense: the centroid of an L- or U-shaped footprint lies
    // outside it or behind another wing, and faces turned by it pointed into the house,
    // culled from outside - see-through; test `buildings_are_closed`)
    let area2: f64 = (0..n)
        .map(|i| {
            let (p, q) = (b.pts[i], b.pts[(i + 1) % n]);
            p[0] * q[1] - q[0] * p[1]
        })
        .sum();
    let ring_s = if area2 > 0.0 { -1.0 } else { 1.0 };
    let outw = |a: P2, c: P2| {
        let o = out_normal(a, c);
        [ring_s * o[0], ring_s * o[1]]
    };
    let ins = |a: P2, c: P2| {
        let o = outw(a, c);
        v3(
            0.5 * (a[0] + c[0]) - o[0],
            b.floor + 0.5 * b.height,
            0.5 * (a[1] + c[1]) - o[1],
        )
    };
    let top = |p: P2| eave + roof_rise(&planes, p[0], p[1]);
    let longest = (0..n)
        .max_by(|&i, &j| {
            dist(b.pts[i], b.pts[(i + 1) % n]).total_cmp(&dist(b.pts[j], b.pts[(j + 1) % n]))
        })
        .unwrap_or(0);
    // (a station: white string course and surrounds, three round-arched doors on each
    // long side, shuttered windows above; a two-storey one, 7 m or more to the eaves, its
    // storeys taller and its upper windows tall, as the railway's buildings are)
    let station = crate::structures_view::is_station(b);
    let tall_station = station && b.height >= 7.0;
    let monument = monument && !station;
    let (storeys, storey_h, win_h) = if tall_station {
        (2, 0.5 * (b.height - 0.4), 2.0)
    } else {
        (((b.height - 0.3) / 2.9).floor().max(1.0) as usize, 2.9, 1.2)
    };
    let long_len = dist(b.pts[longest], b.pts[(longest + 1) % n]);
    for i in 0..n {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        if station {
            let o = outw(a, c);
            let (oa, oc) = (
                [a[0] + 0.06 * o[0], a[1] + 0.06 * o[1]],
                [c[0] + 0.06 * o[0], c[1] + 0.06 * o[1]],
            );
            bld.colour = [0.94, 0.93, 0.89, 1.0];
            let y = if tall_station { b.floor + storey_h - 0.15 } else { b.floor + 3.0 };
            bld.quad(
                v3(oa[0], y, oa[1]),
                v3(oc[0], y, oc[1]),
                v3(oc[0], y + 0.25, oc[1]),
                v3(oa[0], y + 0.25, oa[1]),
                Some(ins(a, c)),
            );
        }
        let mut ts = roof_breaks(&planes, a, c);
        if is_inner(a, c) {
            // A party wall inside a long block: plain, drawn only where this front stands
            // over the neighbour across it (from the neighbour's roof line up to this
            // front's; the full height where there is none), facing out of this front.
            bld.colour = shade(wall_c, 0.9);
            let o = outw(a, c);
            let m = lerp2(a, c, 0.5);
            let nb = inner.and_then(|(_, _, f)| f([m[0] + 0.05 * o[0], m[1] + 0.05 * o[1]]));
            let mut ts = ts.clone();
            if let Some((_, np)) = &nb {
                ts.extend(roof_breaks(np, a, c));
                ts.sort_by(|x, y| x.total_cmp(y));
                ts.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
            }
            let lo = |p: P2| {
                nb.as_ref().map_or(b.floor, |(e, np)| {
                    (e + roof_rise(np, p[0], p[1])).max(b.floor)
                })
            };
            for w in ts.windows(2) {
                let (pa, pb) = (lerp2(a, c, w[0]), lerp2(a, c, w[1]));
                let (la, lb, ha, hb) = (lo(pa), lo(pb), top(pa), top(pb));
                let (da, db) = (ha - la, hb - lb);
                if da <= 1e-3 && db <= 1e-3 {
                    continue;
                }
                if da > 1e-3 && db > 1e-3 {
                    bld.quad(
                        v3(pa[0], la, pa[1]),
                        v3(pb[0], lb, pb[1]),
                        v3(pb[0], hb, pb[1]),
                        v3(pa[0], ha, pa[1]),
                        Some(ins(a, c)),
                    );
                } else {
                    // (the two roof lines cross inside the piece: the triangle over the lower)
                    let f = da / (da - db);
                    let pm = lerp2(pa, pb, f);
                    let ym = la + f * (lb - la);
                    if da > db {
                        bld.tri(
                            v3(pa[0], la, pa[1]),
                            v3(pm[0], ym, pm[1]),
                            v3(pa[0], ha, pa[1]),
                            Some(ins(a, c)),
                        );
                    } else {
                        bld.tri(
                            v3(pm[0], ym, pm[1]),
                            v3(pb[0], lb, pb[1]),
                            v3(pb[0], hb, pb[1]),
                            Some(ins(a, c)),
                        );
                    }
                }
            }
            continue;
        }
        // (core: party walls every 6-10 m along a wall over 12 m long)
        let wall_len = dist(a, c);
        let rows = if core && !station && wall_len > 12.0 {
            (wall_len / (6.0 + 4.0 * hash(k as i64, 707) as f64))
                .round()
                .max(2.0) as usize
        } else {
            1
        };
        for q in 1..rows {
            ts.push(q as f64 / rows as f64);
        }
        ts.sort_by(|x, y| x.total_cmp(y));
        ts.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
        for w in ts.windows(2) {
            let (pa, pb) = (lerp2(a, c, w[0]), lerp2(a, c, w[1]));
            bld.colour = skirt_c;
            bld.quad(
                v3(pa[0], b.foot - SKIRT_DEPTH, pa[1]),
                v3(pb[0], b.foot - SKIRT_DEPTH, pb[1]),
                v3(pb[0], b.floor, pb[1]),
                v3(pa[0], b.floor, pa[1]),
                Some(ins(a, c)),
            );
            let row = ((0.5 * (w[0] + w[1])) * rows as f64).floor() as i64;
            let wc = if rows > 1 && (row + k as i64) % 3 != 0 {
                mix(
                    wall_c,
                    pal.core[(hash(k as i64 * 31 + i as i64, row + 5)
                        * pal.core.len() as f32) as usize
                        % pal.core.len()],
                    0.75,
                )
            } else {
                wall_c
            };
            bld.colour = shade(wc, 0.97 + 0.06 * hash(k as i64, i as i64));
            bld.quad(
                v3(pa[0], b.floor, pa[1]),
                v3(pb[0], b.floor, pb[1]),
                v3(pb[0], top(pb), pb[1]),
                v3(pa[0], top(pa), pa[1]),
                Some(ins(a, c)),
            );
        }
        if rows > 1 {
            // Pilasters at the party walls (a shade darker, standing 5 cm proud).
            let o = outw(a, c);
            let dir = [(c[0] - a[0]) / wall_len, (c[1] - a[1]) / wall_len];
            bld.colour = shade(wall_c, 0.8);
            for q in 1..rows {
                let m = lerp2(a, c, q as f64 / rows as f64);
                let (p0, p1) = (
                    [
                        m[0] - 0.2 * dir[0] + 0.05 * o[0],
                        m[1] - 0.2 * dir[1] + 0.05 * o[1],
                    ],
                    [
                        m[0] + 0.2 * dir[0] + 0.05 * o[0],
                        m[1] + 0.2 * dir[1] + 0.05 * o[1],
                    ],
                );
                bld.quad(
                    v3(p0[0], b.floor, p0[1]),
                    v3(p1[0], b.floor, p1[1]),
                    v3(p1[0], top(m) - 0.05, p1[1]),
                    v3(p0[0], top(m) - 0.05, p0[1]),
                    Some(ins(a, c)),
                );
            }
        }
        // Windows (with shutters) on each storey, a door in the middle of the longest side.
        let len = dist(a, c);
        let nw = (len / 3.2).floor() as usize;
        if nw == 0 {
            continue;
        }
        let dir = [(c[0] - a[0]) / len, (c[1] - a[1]) / len];
        let o = outw(a, c);
        let face = |u: f64, y0: f64, y1: f64, hw: f64, off: f64, bld: &mut MeshBuilder| {
            let m = [
                a[0] + u * dir[0] + off * o[0],
                a[1] + u * dir[1] + off * o[1],
            ];
            let (p, q) = (
                [m[0] - hw * dir[0], m[1] - hw * dir[1]],
                [m[0] + hw * dir[0], m[1] + hw * dir[1]],
            );
            bld.quad(
                v3(p[0], y0, p[1]),
                v3(q[0], y0, q[1]),
                v3(q[0], y1, q[1]),
                v3(p[0], y1, p[1]),
                Some(ins(a, c)),
            );
        };
        if monument {
            // Narrow openings every 5 m or so, 2.4 m tall, their heads 3 m under the eaves.
            let m = (len / 5.0).floor() as usize;
            bld.colour = WINDOW;
            for wi in 0..m {
                let u = len * (wi as f64 + 0.5) / m as f64;
                face(u, eave - 5.4, eave - 3.0, 0.32, 0.035, bld);
            }
            continue;
        }
        for s in 0..storeys {
            let y0 = b.floor + 0.95 + storey_h * s as f64;
            if y0 + win_h + 0.05 > eave - 0.15 {
                break;
            }
            if station && s == 0 && len > 0.7 * long_len {
                // Three round-arched doors, white surrounds.
                for di in 0..3 {
                    let u = len * (di as f64 + 0.5) / 3.0;
                    for (hw, off, col) in [
                        (0.78, 0.03, [0.94, 0.93, 0.89, 1.0]),
                        (0.58, 0.045, [0.30, 0.19, 0.12, 1.0]),
                    ] {
                        bld.colour = col;
                        let spring = b.floor + if tall_station { 2.4 } else { 2.0 };
                        face(u, b.floor, spring, hw, off, bld);
                        let m = [
                            a[0] + u * dir[0] + off * o[0],
                            a[1] + u * dir[1] + off * o[1],
                        ];
                        for q in 0..5 {
                            let (t0, t1) = (
                                std::f64::consts::PI * q as f64 / 5.0,
                                std::f64::consts::PI * (q + 1) as f64 / 5.0,
                            );
                            let pt = |t: f64| {
                                v3(
                                    m[0] + hw * t.cos() * dir[0],
                                    spring + hw * t.sin(),
                                    m[1] + hw * t.cos() * dir[1],
                                )
                            };
                            bld.tri(v3(m[0], spring, m[1]), pt(t0), pt(t1), Some(ins(a, c)));
                        }
                    }
                }
                continue;
            }
            for wi in 0..nw {
                let u = len * (wi as f64 + 0.5) / nw as f64;
                if station {
                    bld.colour = [0.94, 0.93, 0.89, 1.0];
                    face(u, y0 - 0.2, y0 + win_h + 0.2, 0.75, 0.02, bld);
                }
                if s == 0 && i == longest && wi == nw / 2 {
                    bld.colour = DOOR;
                    face(u, b.floor, b.floor + 2.15, 0.5, 0.03, bld);
                    continue;
                }
                // (the mid detail: the window without its shutters)
                if !crate::road_view::low_geometry() {
                    bld.colour = SHUTTER;
                    face(u, y0 - 0.05, y0 + win_h + 0.05, 0.6, 0.025, bld);
                }
                bld.colour = WINDOW;
                face(u, y0, y0 + win_h, 0.36, 0.035, bld);
            }
        }
    }
    if b.roof == roof::FLAT || planes.is_empty() {
        // Flat roof and a coping round its edge.
        bld.colour = roof_c;
        for tri in triangulate(&b.pts) {
            let p = tri.map(|j| v3(b.pts[j][0], eave, b.pts[j][1]));
            bld.tri(p[0], p[1], p[2], Some(v3(c2[0], eave - 1.0, c2[1])));
        }
        bld.colour = shade(wall_c, 0.9);
        // (the coping's faces mitred at the corners, and ending on a party wall's line: an
        // unmitred end poked into the neighbour, a face turned inward there)
        let edge_d = |d: f64| -> Vec<f64> {
            (0..n)
                .map(|i| {
                    if is_inner(b.pts[i], b.pts[(i + 1) % n]) {
                        0.0
                    } else {
                        d * ring_s
                    }
                })
                .collect()
        };
        let (outer, inner_r) = (
            offset_edges(&b.pts, &edge_d(0.06)),
            offset_edges(&b.pts, &edge_d(-0.25)),
        );
        for i in 0..n {
            let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
            if is_inner(a, c) {
                continue;
            }
            let o = outw(a, c);
            let (oa, oc) = (outer[i], outer[(i + 1) % n]);
            let (ia, ic) = (inner_r[i], inner_r[(i + 1) % n]);
            let (y0, y1) = (eave - 0.1, eave + 0.3);
            bld.quad(
                v3(oa[0], y0, oa[1]),
                v3(oc[0], y0, oc[1]),
                v3(oc[0], y1, oc[1]),
                v3(oa[0], y1, oa[1]),
                Some(ins(a, c)),
            );
            bld.quad(
                v3(ia[0], eave, ia[1]),
                v3(ic[0], eave, ic[1]),
                v3(ic[0], y1, ic[1]),
                v3(ia[0], y1, ia[1]),
                Some(v3(c2[0] + 100.0 * o[0], y1, c2[1] + 100.0 * o[1])),
            );
            bld.quad(
                v3(oa[0], y1, oa[1]),
                v3(oc[0], y1, oc[1]),
                v3(ic[0], y1, ic[1]),
                v3(ia[0], y1, ia[1]),
                Some(v3(c2[0], y0, c2[1])),
            );
        }
        return;
    }
    // Pitched roof over the footprint grown by the overhang: each plane over the part of
    // it where that plane is the lowest.
    // (no overhang over a party wall: it stood 0.35 m over the neighbour, its underside
    // seen from beside a lower one with nothing under it - a sliver of back face)
    let ds: Vec<f64> = (0..n)
        .map(|i| {
            if is_inner(b.pts[i], b.pts[(i + 1) % n]) {
                0.0
            } else {
                OVERHANG * ring_s
            }
        })
        .collect();
    let over = offset_edges(&b.pts, &ds);
    for (pi, p) in planes.iter().enumerate() {
        let mut region = over.clone();
        for (pj, q) in planes.iter().enumerate() {
            if pi != pj && region.len() >= 3 {
                region = clip(&region, [p[0] - q[0], p[1] - q[1], p[2] - q[2]]);
            }
        }
        if region.len() < 3 {
            continue;
        }
        bld.colour = shade(roof_c, 0.95 + 0.1 * hash(k as i64, 50 + pi as i64));
        for tri in triangulate(&region) {
            let v = tri.map(|j| {
                v3(
                    region[j][0],
                    eave + p[0] * region[j][0] + p[1] * region[j][1] + p[2],
                    region[j][1],
                )
            });
            let c = (v[0] + v[1] + v[2]) / 3.0;
            bld.tri(v[0], v[1], v[2], Some(c - Vec3::Y));
        }
    }
    // Eaves: underside from the wall top to the roof edge, and a fascia.
    let fascia = 0.14;
    for i in 0..n {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        let (oa, oc) = (over[i], over[(i + 1) % n]);
        if is_inner(a, c) {
            // (no eave on a party wall: it stood inside the taller neighbour, facing into it)
            continue;
        }
        for w in roof_breaks(&planes, a, c).windows(2) {
            let (pa, pb) = (lerp2(a, c, w[0]), lerp2(a, c, w[1]));
            let (qa, qb) = (lerp2(oa, oc, w[0]), lerp2(oa, oc, w[1]));
            let (ya, yb) = (top(qa) - fascia, top(qb) - fascia);
            bld.colour = shade(roof_c, 0.6);
            bld.quad(
                v3(pa[0], top(pa), pa[1]),
                v3(pb[0], top(pb), pb[1]),
                v3(qb[0], yb, qb[1]),
                v3(qa[0], ya, qa[1]),
                Some(v3(c2[0], eave + 50.0, c2[1])),
            );
            bld.colour = shade(roof_c, 0.8);
            bld.quad(
                v3(qa[0], ya, qa[1]),
                v3(qb[0], yb, qb[1]),
                v3(qb[0], yb + fascia, qb[1]),
                v3(qa[0], ya + fascia, qa[1]),
                Some(ins(a, c)),
            );
        }
    }
}

pub(crate) fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// A ruin: thick stone walls with broken, uneven tops (a slow wave along the perimeter
/// plus rubble noise, a few gaps down to the foundations), no roof. Only the top `BROKEN` of a
/// taller one is broken.
fn ruin(bld: &mut MeshBuilder, b: &Building, k: usize) {
    // (our own choice, no measurement behind it: the most a ruin's height is guessed to be where nothing gives
    // it, `join::things`, so a guessed ruin is broken over its whole height)
    const BROKEN: f64 = 3.2;
    let broken = b.height.min(BROKEN);
    let stone = rgb(b.wall_rgb);
    let inner = offset(&b.pts, -0.45);
    let n = b.pts.len();
    let phase = 6.28 * hash(k as i64, 991) as f64;
    let mut along = 0.0;
    let top_at = |u: f64, j: i64| {
        let r = hash(k as i64 * 131 + j, 17) as f64;
        let h = if r < 0.08 {
            0.2
        } else {
            0.62 + 0.3 * (u * 0.33 + phase).sin() + 0.16 * (r - 0.5)
        };
        b.floor + (b.height - broken) + broken * h.clamp(0.15, 1.0)
    };
    let mut j = 0i64;
    for i in 0..n {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        let (ia, ic) = (inner[i], inner[(i + 1) % n]);
        let len = dist(a, c);
        let pieces = (len / 1.2).ceil().max(1.0) as usize;
        let o = out_normal(a, c);
        // Corners share their height so the walls meet.
        let mut prev = top_at(along, j);
        for m in 0..pieces {
            let (t0, t1) = (m as f64 / pieces as f64, (m + 1) as f64 / pieces as f64);
            j += 1;
            let y1b = top_at(along + len * t1, j);
            let y1a = prev;
            prev = y1b;
            let (pa, pb, qa, qb) = (
                lerp2(a, c, t0),
                lerp2(a, c, t1),
                lerp2(ia, ic, t0),
                lerp2(ia, ic, t1),
            );
            let y0 = b.foot - 0.3;
            let midc = [0.5 * (pa[0] + qb[0]), 0.5 * (pa[1] + qb[1])];
            let r = hash(k as i64, j) as f32;
            bld.colour = shade(stone, 0.92 + 0.12 * r);
            bld.quad(
                v3(pa[0], y0, pa[1]),
                v3(pb[0], y0, pb[1]),
                v3(pb[0], y1b, pb[1]),
                v3(pa[0], y1a, pa[1]),
                Some(v3(midc[0] - o[0], b.floor, midc[1] - o[1])),
            );
            bld.quad(
                v3(qa[0], b.floor - 0.2, qa[1]),
                v3(qb[0], b.floor - 0.2, qb[1]),
                v3(qb[0], y1b, qb[1]),
                v3(qa[0], y1a, qa[1]),
                Some(v3(midc[0] + o[0], b.floor, midc[1] + o[1])),
            );
            bld.colour = shade(stone, 1.08);
            bld.quad(
                v3(pa[0], y1a, pa[1]),
                v3(pb[0], y1b, pb[1]),
                v3(qb[0], y1b, qb[1]),
                v3(qa[0], y1a, qa[1]),
                Some(v3(midc[0], y1a.min(y1b) - 1.0, midc[1])),
            );
        }
        along += len;
    }
}

/// An open shelter: a flat roof slab on posts.
fn shelter(bld: &mut MeshBuilder, b: &Building, t: &SceneTerrain, sink: &dyn Fn(f64, f64) -> f64) {
    let eave = b.floor + b.height;
    let slab = b.roof_h.max(0.15);
    let over = offset(&b.pts, 0.3);
    let c2 = centroid(&b.pts);
    bld.colour = rgb(b.wall_rgb);
    for p in shelter_posts(b) {
        let g = t.height_at_bare(p[0], p[1]);
        let foot = g - 0.2 - sink(p[0], p[1]);
        cylinder(
            bld,
            v3(p[0], foot, p[1]),
            Vec3::Y,
            (eave - foot) as f32,
            0.14,
            6,
        );
    }
    let roof_c = rgb(b.roof_rgb);
    let tris = triangulate(&over);
    bld.colour = roof_c;
    for tri in &tris {
        let v = tri.map(|j| v3(over[j][0], eave + slab, over[j][1]));
        bld.tri(v[0], v[1], v[2], Some(v3(c2[0], eave - 5.0, c2[1])));
    }
    bld.colour = shade(roof_c, 0.55);
    for tri in &tris {
        let v = tri.map(|j| v3(over[j][0], eave, over[j][1]));
        bld.tri(v[0], v[1], v[2], Some(v3(c2[0], eave + 5.0, c2[1])));
    }
    bld.colour = shade(rgb(b.wall_rgb), 1.1);
    let n = over.len();
    for i in 0..n {
        let (a, c) = (over[i], over[(i + 1) % n]);
        bld.quad(
            v3(a[0], eave, a[1]),
            v3(c[0], eave, c[1]),
            v3(c[0], eave + slab, c[1]),
            v3(a[0], eave + slab, a[1]),
            Some(v3(c2[0], eave, c2[1])),
        );
    }
}

// ---------------------------------------------------------------------------------------
// Walls
// ---------------------------------------------------------------------------------------

/// Stone tones of a masonry face (sRGB): warm limestone, grey, ochre.
const STONES: [[f32; 4]; 3] = [
    [0.70, 0.65, 0.56, 1.0],
    [0.65, 0.63, 0.58, 1.0],
    [0.71, 0.64, 0.52, 1.0],
];
/// The top course of a masonry face (greyer, a little darker).
const CAP_STONE: [f32; 4] = [0.60, 0.59, 0.56, 1.0];
/// The railway's masonry (`wall::RAIL`: a bridge's abutment and wing walls along a road
/// under it): grey-beige limestone, a little greyer than the village's walls, like the
/// abutments of its girder and street decks (`structures_view::ABUTMENT`; red-brown brick
/// only on the arch viaducts: a 5 m brick wall closing the view under the street deck at
/// Via Nazario Sauro was the one brick wall in the village), the top course a lighter
/// stone.
const RAIL_STONES: [[f32; 4]; 3] = [
    [0.67, 0.63, 0.56, 1.0],
    [0.63, 0.61, 0.57, 1.0],
    [0.69, 0.64, 0.55, 1.0],
];
const RAIL_CAP_STONE: [f32; 4] = [0.76, 0.74, 0.69, 1.0];
/// Masonry course height [m] (each course 0.42-0.58 m) and block length [m].
const COURSE: f64 = 0.5;
const BLOCK: f64 = 1.5;

/// `masonry`'s arguments (a recorded call of the picture bake, `road_view::Call`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MasonryArgs {
    pub seed: i64,
    pub a: P2,
    pub b: P2,
    pub u0: f64,
    pub u1: f64,
    pub foot: [f64; 2],
    pub top: [f64; 2],
    pub out: Vec3,
    pub rail: bool,
}

pub(crate) fn masonry_of(bld: &mut MeshBuilder, m: &MasonryArgs) {
    masonry(bld, m.seed, m.a, m.b, m.u0, m.u1, m.foot, m.top, m.out, m.rail);
}

/// A masonry face over a wall segment: coursed blocks in nearby stone tones, staggered
/// joints (all from a hash of the wall, the course and the block, so a wall looks the same
/// on every build), a greyer top course, and darker damp stone near the foot. `a`, `b`:
/// the face's ends; `u0`, `u1`: their distance along the wall [m]; `foot`, `top`: heights
/// at the ends; `out`: a point behind the face (the wall's middle); `rail`: the railway's
/// stone (`RAIL_STONES`).
#[allow(clippy::too_many_arguments)]
fn masonry(
    bld: &mut MeshBuilder,
    seed: i64,
    a: P2,
    b: P2,
    u0: f64,
    u1: f64,
    foot: [f64; 2],
    top: [f64; 2],
    out: Vec3,
    rail: bool,
) {
    let (stones, cap_stone) = if rail {
        (&RAIL_STONES, RAIL_CAP_STONE)
    } else {
        (&STONES, CAP_STONE)
    };
    let len = u1 - u0;
    if len < 1e-3 {
        return;
    }
    let at = |u: f64, v: f64, cap: bool| {
        // (u along the wall, v above the foot line; at most the top, or the cap's foot.)
        let t = ((u - u0) / len).clamp(0.0, 1.0);
        let (f, tp) = (
            foot[0] + t * (foot[1] - foot[0]),
            top[0] + t * (top[1] - top[0]),
        );
        let cap_h = 0.32f64.min(0.3 * (tp - f).max(0.0));
        let y = if cap {
            (tp - cap_h).max(f)
        } else {
            (f + v).min(tp - cap_h).max(f)
        };
        (
            v3(a[0] + t * (b[0] - a[0]), y, a[1] + t * (b[1] - a[1])),
            y - f,
        )
    };
    let damp = |h: f64| (0.74 + 0.26 * (h / 0.9).clamp(0.0, 1.0)) as f32;
    let tint = |c: [f32; 4], h: f64| {
        let k = damp(h);
        // (Damp stone: darker and a touch greener.)
        [c[0] * k * 0.98, c[1] * k, c[2] * k * 0.97, 1.0]
    };
    let hmax = (top[0] - foot[0]).max(top[1] - foot[1]);
    let mut v = 0.0;
    let mut course = 0i64;
    while v < hmax {
        let ch = COURSE * (0.84 + 0.32 * hash(seed + course, 7) as f64);
        // Blocks of this course: joints from the course's own stagger.
        let shift = BLOCK * hash(seed, course) as f64;
        // (One block early: a joint wandering right of `u0` leaves no gap.)
        let mut j = ((u0 - shift) / BLOCK).floor() as i64 - 1;
        loop {
            let (ja, jb) = (shift + j as f64 * BLOCK, shift + (j + 1) as f64 * BLOCK);
            // (Joints wander a little per block.)
            let wob = |k: i64| BLOCK * 0.35 * (hash(seed + course * 131, k) as f64 - 0.5);
            let (ba, bb) = ((ja + wob(j)).max(u0), (jb + wob(j + 1)).min(u1));
            if ba >= u1 {
                break;
            }
            if bb > ba + 0.02 {
                let (p0, h0) = at(ba, v, false);
                let (p1, h1) = at(bb, v, false);
                let (p2, h2) = at(bb, v + ch, false);
                let (p3, h3) = at(ba, v + ch, false);
                if (p3.y - p0.y) > 0.01 || (p2.y - p1.y) > 0.01 {
                    let r = hash(seed * 7 + course, j);
                    let base = stones[(r * 3.0) as usize % 3];
                    let c = shade(base, 0.95 + 0.08 * hash(j, seed + course * 17));
                    let n0 = bld.pos.len();
                    bld.quad(p0, p1, p2, p3, Some(out));
                    let hs = [h0, h1, h2, h3];
                    let ps = [p0, p1, p2, p3];
                    for k in n0..bld.pos.len() {
                        let q = Vec3::from(bld.pos[k]);
                        let i = (0..4)
                            .min_by(|&x, &y| {
                                q.distance_squared(ps[x])
                                    .total_cmp(&q.distance_squared(ps[y]))
                            })
                            .unwrap_or(0);
                        bld.col[k] = tint(c, hs[i]);
                    }
                }
            }
            j += 1;
        }
        v += ch;
        course += 1;
    }
    // The top course: one grey band of cap stones (joints every block).
    let mut j = (u0 / BLOCK).floor() as i64;
    while (j as f64) * BLOCK < u1 {
        let (ba, bb) = ((j as f64 * BLOCK).max(u0), ((j + 1) as f64 * BLOCK).min(u1));
        if bb > ba + 0.02 {
            let (p0, _) = at(ba, 0.0, true);
            let (p1, _) = at(bb, 0.0, true);
            let tp = |p: Vec3, u: f64| {
                let t = ((u - u0) / len).clamp(0.0, 1.0);
                p.with_y((top[0] + t * (top[1] - top[0])) as f32)
            };
            bld.colour = shade(cap_stone, 0.95 + 0.08 * hash(j, seed + 999));
            bld.quad(p0, p1, tp(p1, bb), tp(p0, ba), Some(out));
        }
        j += 1;
    }
}

/// How far a wall's faces may reach under its foot to meet lower ground beside it [m].
const WALL_SINK: f64 = 1.5;

/// The bottom of wall `w`'s faces on segment `i` (both ends): 0.3 m under its foot or under
/// the lowest level beside either face along the segment (sampled every metre, 0.15 m off
/// the faces; the ground, a road's formation or a deck), whichever is lower, but at most
/// `WALL_SINK` under the foot (a parapet's outer face over a valley stays at its deck). The
/// faces stopped 0.3 m under the foot line between the baked points, and on uneven or
/// sloping ground a slot of sky showed under free and retaining walls (test
/// `walls_stand_in_the_ground`).
/// The lowest level 0.3 m past end point `i` (first or last) of wall `w`, at either face
/// and the middle (ground, formation or deck: the level near the wall's foot).
pub(crate) fn end_ground(t: &SceneTerrain, w: &Wall, i: usize) -> f64 {
    let n = w.pts.len();
    let j = if i == 0 { 1 } else { n - 2 };
    let (p, q) = (w.pts[i], w.pts[j]);
    let l = dist(p, q).max(1e-9);
    let u = [(p[0] - q[0]) / l, (p[1] - q[1]) / l];
    let nr = [-u[1], u[0]];
    let h = 0.5 * w.thick;
    [-h, 0.0, h]
        .iter()
        .map(|&o| {
            t.level_height_bare(
                p[0] + 0.3 * u[0] + o * nr[0],
                p[1] + 0.3 * u[1] + o * nr[1],
                w.foot[i] + 0.3,
            )
        })
        .fold(f64::INFINITY, f64::min)
}

pub(crate) fn wall_bottom(t: &SceneTerrain, w: &Wall, i: usize) -> (f64, f64) {
    let (a, b) = (w.pts[i], w.pts[i + 1]);
    let l = dist(a, b);
    let h = 0.5 * w.thick;
    let nrm = if l > 1e-9 {
        [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
    } else {
        [0.0, 0.0]
    };
    let m = l.ceil().max(1.0) as usize;
    let mut low = [w.foot[i], w.foot[i + 1]];
    for j in 0..=m {
        let f = j as f64 / m as f64;
        let p = lerp2(a, b, f);
        let foot = w.foot[i] + f * (w.foot[i + 1] - w.foot[i]);
        for sd in [-1.0, 1.0] {
            let g = t.level_height_bare(
                p[0] + sd * (h + 0.15) * nrm[0],
                p[1] + sd * (h + 0.15) * nrm[1],
                foot + 0.3,
            );
            if g < foot && g > foot - WALL_SINK {
                low = [low[0].min(g), low[1].min(g)];
            }
        }
    }
    (low[0].min(w.foot[i]) - 0.3, low[1].min(w.foot[i + 1]) - 0.3)
}

/// The drawn top of wall `w` at its point `i`.

/// `sink`: as `spawn_scenery`'s (the foot lowered by its deepest along each segment: on its
/// line and both faces, the end faces with it, with the town work's look, `town`; on its
/// line alone without it, `scene::town_look`). Its faces' shades and its masonry are
/// seeded by its first point's place on the earth (`point_key`, `geo`: as `building_mesh`'s).
pub(crate) fn wall_mesh(
    tiles: &mut Tiles,
    t: &SceneTerrain,
    w: &Wall,
    geo: &Georef,
    sink: &dyn Fn(f64, f64) -> f64,
    town: bool,
) {
    let (face, cap) = match w.kind {
        wall::FREE => ([0.70, 0.64, 0.55, 1.0], [0.80, 0.78, 0.73, 1.0]),
        wall::RETAINING => ([0.62, 0.58, 0.52, 1.0], [0.70, 0.69, 0.66, 1.0]),
        wall::RAIL => ([0.64, 0.43, 0.32, 1.0], [0.80, 0.73, 0.60, 1.0]),
        wall::TERRACE => ([0.64, 0.60, 0.52, 1.0], [0.68, 0.64, 0.56, 1.0]),
        wall::PARAPET => ([0.80, 0.77, 0.69, 1.0], [0.86, 0.84, 0.78, 1.0]),
        wall::BOARDWALK => ([0.50, 0.41, 0.31, 1.0], [0.64, 0.54, 0.41, 1.0]),
        wall::RENDERED => ([0.93, 0.92, 0.88, 1.0], [0.95, 0.94, 0.91, 1.0]),
        _ => ([0.74, 0.73, 0.70, 1.0], [0.82, 0.81, 0.78, 1.0]),
    };
    let n = w.pts.len();
    let h = 0.5 * w.thick;
    // Mitred side normals per point.
    let nrm: Vec<P2> = (0..n)
        .map(|i| {
            let (a, b) = (w.pts[i.saturating_sub(1)], w.pts[(i + 1).min(n - 1)]);
            let l = dist(a, b).max(1e-9);
            [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
        })
        .collect();
    let side = |i: usize, s: f64| {
        [
            w.pts[i][0] + s * h * nrm[i][0],
            w.pts[i][1] + s * h * nrm[i][1],
        ]
    };
    // Masonry (not on `low`, not on short posts and bollards): on both faces of a free
    // wall, on the open face of a retaining wall (the other is against the earth).
    let stone = !crate::road_view::low_geometry()
        && matches!(
            w.kind,
            wall::FREE | wall::RETAINING | wall::RAIL | wall::TERRACE | wall::PARAPET
        )
        && w.thick >= 0.2;
    // The foot of segment `i` lowered by the deepest `sink` along its line and both faces
    // (on the line alone, a terrace wall's face in Cefalù on `low`, x -9024.0 z -979.3,
    // stood 0.38 m over the drawn terrain, which fell 1.02 m within its 0.25 m
    // half-thickness: `drawn_ground_is_never_over_the_physics_ground` on the full bake of
    // 2026-12-17). Without the town work's look (`town`), along its line alone.
    let deepest_at = |i: usize| {
        if !town {
            return along(&w.pts[i..i + 2], false)
                .map(|p| sink(p[0], p[1]))
                .fold(0.0, f64::max);
        }
        [-1.0, 0.0, 1.0]
            .iter()
            .flat_map(|&s| {
                let seg = [side(i, s), side(i + 1, s)];
                along(&seg, false).collect::<Vec<_>>()
            })
            .map(|p| sink(p[0], p[1]))
            .fold(0.0, f64::max)
    };
    let seed = wall_key(w, geo);
    let mut u = 0.0;
    for i in 0..n - 1 {
        let (y0a, y0b) = wall_bottom(t, w, i);
        let deepest = deepest_at(i);
        let (y0a, y0b) = (y0a - deepest, y0b - deepest);
        let (y1a, y1b) = (w.top[i], w.top[i + 1]);
        let mid = v3(
            0.5 * (w.pts[i][0] + w.pts[i + 1][0]),
            0.5 * (y0a + y1a),
            0.5 * (w.pts[i][1] + w.pts[i + 1][1]),
        );
        let jit = hash(i as i64, seed);
        let seg = dist(w.pts[i], w.pts[i + 1]);
        for s in [-1.0, 1.0] {
            let (a, b) = (side(i, s), side(i + 1, s));
            // (A retaining wall's earth side: the ground 1 m off it stands near its top.)
            let earth = wall::holds_ground(w.kind) && {
                let c = [
                    0.5 * (a[0] + b[0]) + s * 1.0 * nrm[i][0],
                    0.5 * (a[1] + b[1]) + s * 1.0 * nrm[i][1],
                ];
                t.ground_at(c[0], c[1]) > 0.5 * (y1a + y1b) - 0.6
            };
            let (a, b) = if stone && !earth && seg > 0.05 {
                tiles.call(
                    w.pts[i][0],
                    w.pts[i][1],
                    LAYER_MASONRY,
                    crate::road_view::Call::Masonry(MasonryArgs { seed, a, b, u0: u, u1: u + seg, foot: [y0a, y0b], top: [y1a, y1b], out: mid, rail: w.kind == wall::RAIL }),
                );
                let k = s * (h - 0.02).max(0.0) / h.max(1e-9);
                (side(i, k), side(i + 1, k))
            } else {
                (a, b)
            };
            let bld = tiles.at(w.pts[i][0], w.pts[i][1], LAYER_WALLS);
            bld.colour = shade(face, 0.94 + 0.1 * jit);
            bld.quad(
                v3(a[0], y0a, a[1]),
                v3(b[0], y0b, b[1]),
                v3(b[0], y1b, b[1]),
                v3(a[0], y1a, a[1]),
                Some(mid),
            );
        }
        u += seg;
        let bld = tiles.at(w.pts[i][0], w.pts[i][1], LAYER_WALLS);
        bld.colour = cap;
        if crate::road_view::low_geometry() {
            // (`low`: a flat top instead of the coping.)
            let (la, lb, ra, rb) = (
                side(i, -1.0),
                side(i + 1, -1.0),
                side(i, 1.0),
                side(i + 1, 1.0),
            );
            bld.quad(
                v3(la[0], y1a, la[1]),
                v3(lb[0], y1b, lb[1]),
                v3(rb[0], y1b, rb[1]),
                v3(ra[0], y1a, ra[1]),
                Some(mid),
            );
        } else {
            // Cap: a coping slightly wider than the wall.
            let (la, lb, ra, rb) = (
                side(i, -1.25),
                side(i + 1, -1.25),
                side(i, 1.25),
                side(i + 1, 1.25),
            );
            let c = 0.08;
            bld.quad(
                v3(la[0], y1a + c, la[1]),
                v3(lb[0], y1b + c, lb[1]),
                v3(rb[0], y1b + c, rb[1]),
                v3(ra[0], y1a + c, ra[1]),
                Some(mid),
            );
            for (a, b) in [(la, lb), (ra, rb)] {
                bld.quad(
                    v3(a[0], y1a, a[1]),
                    v3(b[0], y1b, b[1]),
                    v3(b[0], y1b + c, b[1]),
                    v3(a[0], y1a + c, a[1]),
                    Some(mid),
                );
            }
            // (the coping's underside past both faces: from under the top, e.g. a camera
            // on the road below a tall wall, the cap showed its back through the slot)
            for s in [-1.0, 1.0] {
                let (a, b, e, f) = (
                    side(i, s),
                    side(i + 1, s),
                    side(i + 1, 1.25 * s),
                    side(i, 1.25 * s),
                );
                let above = v3(
                    0.5 * (a[0] + e[0]),
                    0.5 * (y1a + y1b) + 1.0,
                    0.5 * (a[1] + e[1]),
                );
                bld.quad(
                    v3(a[0], y1a, a[1]),
                    v3(b[0], y1b, b[1]),
                    v3(e[0], y1b, e[1]),
                    v3(f[0], y1a, f[1]),
                    Some(above),
                );
            }
        }
        if w.kind == wall::HEADWALL && i == (n - 1) / 2 {
            // Dark pipe mouth on both faces.
            bld.colour = [0.08, 0.08, 0.08, 1.0];
            let p = w.pts[i];
            let d = [w.pts[i + 1][0] - p[0], w.pts[i + 1][1] - p[1]];
            let l = d[0].hypot(d[1]).max(1e-9);
            let u = Vec3::new((d[0] / l) as f32, 0.0, (d[1] / l) as f32);
            for s in [-1.0, 1.0] {
                let o = side(i, s * 1.06);
                let centre = v3(o[0], w.foot[i] + 0.55, o[1]);
                let ring: Vec<Vec3> = (0..8)
                    .map(|k| {
                        centre
                            + (u * (k as f32 * 0.785).cos() + Vec3::Y * (k as f32 * 0.785).sin())
                                * 0.45
                    })
                    .collect();
                for k in 0..8 {
                    bld.tri(centre, ring[k], ring[(k + 1) % 8], Some(mid));
                }
            }
        }
    }
    // End faces.
    for i in [0, n - 1] {
        let bld = tiles.at(w.pts[i][0], w.pts[i][1], LAYER_WALLS);
        bld.colour = shade(face, 0.9);
        let (a, b) = (side(i, -1.0), side(i, 1.0));
        let j = if i == 0 { 1 } else { n - 2 };
        let inner = v3(w.pts[j][0], 0.5 * (w.foot[i] + w.top[i]), w.pts[j][1]);
        let y0 = if i == 0 {
            wall_bottom(t, w, 0).0
        } else {
            wall_bottom(t, w, n - 2).1
        };
        // (and 0.3 m under the ground just past the end on either side: a wall ending at a
        // drop, e.g. under a guard rail's start, left a slot of sky under its end face)
        // (with the town work's look, lowered as the faces it closes: `deepest_at` of its
        // segment)
        let y0 = y0.min(end_ground(t, w, i) - 0.3).max(w.foot[i] - WALL_SINK);
        let y0 = if town {
            y0 - deepest_at(if i == 0 { 0 } else { n - 2 })
        } else {
            y0
        };
        bld.quad(
            v3(a[0], y0, a[1]),
            v3(b[0], y0, b[1]),
            v3(b[0], w.top[i], b[1]),
            v3(a[0], w.top[i], a[1]),
            Some(inner),
        );
        // (the coping's end, 1.25 times as wide as the wall and 8 cm deep, as drawn along it:
        // seen past the end face, its inside showed at the end of the abutment wall at Via
        // Nazario Sauro, x 10098.4 z 1354.9)
        if !crate::road_view::low_geometry() {
            let (la, ra) = (side(i, -1.25), side(i, 1.25));
            bld.colour = cap;
            bld.quad(
                v3(la[0], w.top[i], la[1]),
                v3(ra[0], w.top[i], ra[1]),
                v3(ra[0], w.top[i] + 0.08, ra[1]),
                v3(la[0], w.top[i] + 0.08, la[1]),
                Some(inner),
            );
        }
    }
}

/// A kerbed pavement: paving slab between kerbstone strips along both long edges, its
/// faces down to the foot, end faces.
/// A metal railing (`wall::RAILING`): square posts about every 2 m and two flat rails,
/// the top one at `top`, the other halfway down to `foot`; open between them.
fn railing_mesh(tiles: &mut Tiles, w: &Wall) {
    const METAL: [f32; 4] = [0.20, 0.22, 0.21, 1.0];
    let n = w.pts.len();
    for i in 0..n.saturating_sub(1) {
        let (a, b) = (w.pts[i], w.pts[i + 1]);
        let l = dist(a, b);
        if l < 1e-6 {
            continue;
        }
        let bld = tiles.at(a[0], a[1], LAYER_WALLS);
        bld.colour = METAL;
        let rot = Quat::from_rotation_y(-((b[1] - a[1]).atan2(b[0] - a[0])) as f32);
        let y = |f: f64, v: &[f64]| v[i] + f * (v[i + 1] - v[i]);
        let posts = (l / 2.0).ceil().max(1.0) as usize;
        for k in 0..=posts {
            if k == posts && i + 2 < n {
                continue;
            }
            let f = k as f64 / posts as f64;
            let p = lerp2(a, b, f);
            let (y0, y1) = (y(f, &w.foot), y(f, &w.top));
            bld.cuboid(v3(p[0], 0.5 * (y0 + y1), p[1]), Vec3::new(0.03, (0.5 * (y1 - y0)) as f32, 0.03), rot);
        }
        for r in [0.0, 0.5] {
            let m = lerp2(a, b, 0.5);
            let (y0, y1) = (y(0.5, &w.foot), y(0.5, &w.top));
            let yr = y1 - r * (y1 - y0) - 0.03;
            let slope = Quat::from_rotation_z(((y(1.0, &w.top) - y(0.0, &w.top)) / l).atan() as f32);
            bld.cuboid(v3(m[0], yr, m[1]), Vec3::new((0.5 * l) as f32 + 0.02, 0.03, 0.02), rot * slope);
        }
    }
}

/// The colour of a kerbed pavement's triangle (`wall::KERB`, drawn from the ground set's
/// chunk by `road_view::ground_set`: the very triangles the wheels feel): kerbstones along
/// its edges (and along a cut at a road's asphalt), paving between them shaded per segment
/// `seg` of kerb `w` (`GroundChunk::kerb_source`) by the key the kerb's own mesh used
/// before the set drew it, and its sides' and ends' ramps. The paving's shade is seeded by
/// `key`, the kerb's `wall_key` (its first point's place on the earth).
pub(crate) fn kerb_colour(f: m7_scene::ground::SlabFace, key: i64, seg: usize) -> [f32; 4] {
    use m7_scene::ground::SlabFace;
    const KERBSTONE: [f32; 4] = [0.80, 0.79, 0.76, 1.0];
    const PAVING: [f32; 4] = [0.60, 0.57, 0.54, 1.0];
    const FACE: [f32; 4] = [0.70, 0.69, 0.66, 1.0];
    match f {
        SlabFace::Stone => KERBSTONE,
        SlabFace::Paving => {
            let jit = hash(seg as i64, key);
            shade(PAVING, 0.96 + 0.08 * jit)
        }
        SlabFace::Side => FACE,
        SlabFace::End => shade(FACE, 0.9),
    }
}

// ---------------------------------------------------------------------------------------
// Sign lettering: a 5 x 7 pixel font (capitals, digits, ' - . %), runs of pixels as quads
// ---------------------------------------------------------------------------------------

/// Rows top to bottom, bit 4 = leftmost pixel.
pub(crate) fn glyph(c: char) -> Option<[u8; 7]> {
    let c = match c {
        'à' | 'á' | 'À' => 'A',
        'è' | 'é' | 'È' | 'É' => 'E',
        'ì' | 'í' => 'I',
        'ò' | 'ó' => 'O',
        'ù' | 'ú' | 'Ù' => 'U',
        c => c.to_ascii_uppercase(),
    };
    Some(match c {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '\'' | '’' => [0x04, 0x04, 0x08, 0, 0, 0, 0],
        '-' => [0, 0, 0, 0x1F, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 0x0C, 0x0C],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        _ => return None,
    })
}

/// Width of `s` in font pixels (6 per character, less the last gap).
pub(crate) fn text_cols(s: &str) -> usize {
    (s.chars().count() * 6).saturating_sub(1)
}

/// `s` centred at (`x`, `y`) of the sign plane, pixels `px` m, as quads `ahead` in front.
/// (`plate`'s x runs to the left of someone facing the sign: the text runs along -x.)
fn text(b: &mut MeshBuilder, centre: Vec3, f: Vec3, s: &str, x: f32, y: f32, px: f32, ahead: f32) {
    let x0 = -x - 0.5 * px * text_cols(s) as f32;
    let y0 = y + 3.5 * px;
    for (ci, ch) in s.chars().enumerate() {
        let Some(g) = glyph(ch) else { continue };
        let cx = x0 + (ci * 6) as f32 * px;
        for (row, bits) in g.iter().enumerate() {
            let mut col = 0;
            while col < 5 {
                if bits & (0x10 >> col) == 0 {
                    col += 1;
                    continue;
                }
                let start = col;
                while col < 5 && bits & (0x10 >> col) != 0 {
                    col += 1;
                }
                let (ya, yb) = (y0 - (row + 1) as f32 * px, y0 - row as f32 * px);
                plate(
                    b,
                    centre,
                    f,
                    &rect(-(cx + col as f32 * px), ya, -(cx + start as f32 * px), yb),
                    ahead,
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// Props (Italian road signs, milestones)
// ---------------------------------------------------------------------------------------

const POLE: [f32; 4] = [0.55, 0.57, 0.60, 1.0];
const BACK: [f32; 4] = [0.50, 0.52, 0.55, 1.0];
const RED: [f32; 4] = [0.80, 0.10, 0.10, 1.0];
const WHITE: [f32; 4] = [0.96, 0.96, 0.94, 1.0];
const BLUE: [f32; 4] = [0.10, 0.30, 0.68, 1.0];
const DARK: [f32; 4] = [0.08, 0.08, 0.09, 1.0];

/// Flat plate in the sign's plane: 2-D outline (right, up) around `centre`, `ahead` metres
/// in front of the plane, facing `f`; filled as a fan from its centre.
fn plate(b: &mut MeshBuilder, centre: Vec3, f: Vec3, outline: &[(f32, f32)], ahead: f32) {
    let right = Vec3::new(-f.z, 0.0, f.x);
    let c = centre + f * ahead;
    let pts: Vec<Vec3> = outline
        .iter()
        .map(|(x, y)| c + right * *x + Vec3::Y * *y)
        .collect();
    let mid = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;
    for k in 0..pts.len() {
        b.tri(mid, pts[k], pts[(k + 1) % pts.len()], Some(c - f));
    }
}

fn ngon(n: usize, r: f32, rot: f32) -> Vec<(f32, f32)> {
    (0..n)
        .map(|k| {
            let a = rot + k as f32 / n as f32 * std::f32::consts::TAU;
            (r * a.cos(), r * a.sin())
        })
        .collect()
}

fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<(f32, f32)> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

fn prop_mesh(b: &mut MeshBuilder, p: &Prop, name: Option<&str>) {
    let d = dir_of(p.yaw);
    let f = Vec3::new(d[0] as f32, 0.0, d[1] as f32);
    let base = v3(p.p[0], p.p[1], p.p[2]);
    if p.kind == prop::MILESTONE {
        // Low white stone with a red top and a dark number plate on its face.
        let rot = Quat::from_rotation_y(p.yaw as f32 + std::f32::consts::FRAC_PI_2);
        b.colour = WHITE;
        b.cuboid(base + Vec3::Y * 0.30, Vec3::new(0.16, 0.42, 0.09), rot);
        b.colour = RED;
        b.cuboid(base + Vec3::Y * 0.80, Vec3::new(0.165, 0.08, 0.095), rot);
        b.colour = DARK;
        plate(
            b,
            base + Vec3::Y * 0.48,
            f,
            &rect(-0.09, -0.06, 0.09, 0.06),
            0.095,
        );
        return;
    }
    if matches!(p.kind, prop::TOWN_IN | prop::TOWN_OUT) {
        town_sign(b, base, f, p.kind == prop::TOWN_OUT, name.unwrap_or(""));
        return;
    }
    if p.kind == prop::NAME_SIGN {
        name_sign(b, base, f, name.unwrap_or(""));
        return;
    }
    if p.kind == prop::BOAT {
        boat(b, base, f, p.value);
        return;
    }
    if p.kind == prop::TABLE {
        // Terrace table for four (sizes estimated: a cafe table's): a square white top
        // 0.8 m across at 0.75 m on a dark pedestal, four white stools round it 0.45 m high.
        let rot = Quat::from_rotation_y(p.yaw as f32);
        b.colour = [0.22, 0.22, 0.23, 1.0];
        cylinder(b, base, Vec3::Y, 0.72, 0.04, 4);
        b.colour = [0.90, 0.89, 0.86, 1.0];
        b.cuboid(base + Vec3::Y * 0.735, Vec3::new(0.4, 0.015, 0.4), rot);
        for k in 0..4 {
            let off = rot * (Quat::from_rotation_y(k as f32 * std::f32::consts::FRAC_PI_2) * Vec3::X * 0.62);
            b.cuboid(base + off + Vec3::Y * 0.225, Vec3::new(0.17, 0.225, 0.17), rot);
        }
        return;
    }
    if p.kind == prop::PARASOL {
        // Cafe parasol: a slim pole, a round cream canopy (an eight-sided shallow cone) 2.3 m up.
        b.colour = [0.85, 0.84, 0.80, 1.0];
        cylinder(b, base, Vec3::Y, 2.5, 0.035, 4);
        let (r, y0, y1) = (1.5f32, 2.15f32, 2.6f32);
        let top = base + Vec3::Y * y1;
        let ring: Vec<Vec3> = (0..8).map(|k| {
            let a = k as f32 / 8.0 * std::f32::consts::TAU;
            base + Vec3::new(r * a.cos(), y0, r * a.sin())
        }).collect();
        b.colour = [0.93, 0.89, 0.78, 1.0];
        for k in 0..8 {
            let (q0, q1) = (ring[k], ring[(k + 1) % 8]);
            b.tri(top, q0, q1, Some(base));
            b.tri(top, q1, q0, Some(top + Vec3::Y * 5.0));
        }
        return;
    }
    if p.kind == prop::LAMP {
        // Street lamp: a slim grey pole 8 m, the arm curving out 1.6 m over the road, a flat
        // lamp head under its end.
        let grey = [0.50, 0.51, 0.52, 1.0];
        b.colour = grey;
        cylinder(b, base - Vec3::Y * 0.2, Vec3::Y, 7.9, 0.08, 4);
        let top = base + Vec3::Y * 7.7;
        let elbow = top + f * 0.7 + Vec3::Y * 0.45;
        let end = top + f * 1.7 + Vec3::Y * 0.35;
        cylinder(b, top, (elbow - top).normalize(), (elbow - top).length(), 0.05, 3);
        cylinder(b, elbow, (end - elbow).normalize(), (end - elbow).length(), 0.05, 3);
        let rot = Quat::from_rotation_y(p.yaw as f32);
        b.colour = [0.30, 0.31, 0.32, 1.0];
        b.cuboid(end - Vec3::Y * 0.12, Vec3::new(0.35, 0.08, 0.18), rot);
        b.colour = [0.95, 0.93, 0.85, 1.0];
        b.cuboid(end - Vec3::Y * 0.21, Vec3::new(0.28, 0.02, 0.13), rot);
        return;
    }
    // (a kind this build does not know, from a later bake: nothing, not a bare pole)
    if !matches!(
        p.kind,
        prop::STOP | prop::GIVE_WAY | prop::SPEED_LIMIT | prop::NO_EXIT | prop::CROSSING
    ) {
        return;
    }
    // Pole, then the panel 1.9 m up (centre), back plate in grey.
    let h = 1.9;
    let pole_off = -f * 0.04;
    b.colour = POLE;
    cylinder(
        b,
        base + pole_off - Vec3::Y * 0.2,
        Vec3::Y,
        h + 0.6,
        0.035,
        5,
    );
    let c = base + Vec3::Y * h;
    let back = |b: &mut MeshBuilder, outline: &[(f32, f32)]| {
        b.colour = BACK;
        plate(
            b,
            c,
            -f,
            &outline.iter().map(|(x, y)| (-x, *y)).collect::<Vec<_>>(),
            0.0,
        );
    };
    match p.kind {
        prop::STOP => {
            let o = ngon(8, 0.45, std::f32::consts::PI / 8.0);
            back(b, &o);
            b.colour = WHITE;
            plate(b, c, f, &o, 0.004);
            b.colour = RED;
            plate(b, c, f, &ngon(8, 0.41, std::f32::consts::PI / 8.0), 0.008);
            b.colour = WHITE;
            plate(b, c, f, &rect(-0.27, -0.07, 0.27, 0.07), 0.012);
        }
        prop::GIVE_WAY => {
            // Inverted triangle, red rim, white middle.
            let o = ngon(3, 0.52, -std::f32::consts::FRAC_PI_2);
            back(b, &o);
            b.colour = RED;
            plate(b, c, f, &o, 0.004);
            b.colour = WHITE;
            plate(b, c, f, &ngon(3, 0.30, -std::f32::consts::FRAC_PI_2), 0.008);
        }
        prop::SPEED_LIMIT => {
            let o = ngon(14, 0.32, 0.0);
            back(b, &o);
            b.colour = RED;
            plate(b, c, f, &o, 0.004);
            b.colour = WHITE;
            plate(b, c, f, &ngon(14, 0.24, 0.0), 0.008);
            // The number.
            b.colour = DARK;
            let num = format!("{:.0}", p.value.max(0.0));
            let px = (0.19 / 7.0f32).min(0.36 / text_cols(&num).max(1) as f32);
            text(b, c, f, &num, 0.0, 0.0, px, 0.012);
        }
        prop::NO_EXIT => {
            // No exit: blue square, a white upright with a red bar across its top.
            let o = rect(-0.30, -0.30, 0.30, 0.30);
            back(b, &o);
            b.colour = BLUE;
            plate(b, c, f, &o, 0.004);
            b.colour = WHITE;
            plate(b, c, f, &rect(-0.06, -0.22, 0.06, 0.10), 0.008);
            b.colour = RED;
            plate(b, c, f, &rect(-0.17, 0.10, 0.17, 0.20), 0.008);
        }
        prop::CROSSING => {
            // Pedestrian crossing: blue square, white triangle, dark figure.
            let o = rect(-0.30, -0.30, 0.30, 0.30);
            back(b, &o);
            b.colour = BLUE;
            plate(b, c, f, &o, 0.004);
            b.colour = WHITE;
            plate(b, c, f, &ngon(3, 0.24, std::f32::consts::FRAC_PI_2), 0.008);
            b.colour = DARK;
            plate(b, c, f, &rect(-0.025, -0.13, 0.025, 0.04), 0.012);
        }
        // (none: the kinds above only)
        _ => {}
    }
}

/// Italian town-name sign: a white board with a black rim and the name in black, on two
/// posts; the end sign has the name struck through with a red bar.
fn town_sign(b: &mut MeshBuilder, base: Vec3, f: Vec3, end: bool, name: &str) {
    let cols = text_cols(name).max(1) as f32;
    let px = (0.20 / 7.0f32).min(1.7 / cols);
    let hw = (0.5 * px * cols + 0.14).max(0.55);
    let hh = 0.30;
    let h = 1.9;
    let right = Vec3::new(-f.z, 0.0, f.x);
    b.colour = POLE;
    for sx in [-0.6 * hw, 0.6 * hw] {
        cylinder(
            b,
            base - f * 0.04 + right * sx - Vec3::Y * 0.2,
            Vec3::Y,
            h + hh + 0.2,
            0.035,
            5,
        );
    }
    let c = base + Vec3::Y * h;
    let o = rect(-hw, -hh, hw, hh);
    b.colour = BACK;
    plate(b, c, -f, &rect(-hw, -hh, hw, hh), 0.0);
    b.colour = DARK;
    plate(b, c, f, &o, 0.004);
    b.colour = WHITE;
    plate(
        b,
        c,
        f,
        &rect(-hw + 0.035, -hh + 0.035, hw - 0.035, hh - 0.035),
        0.008,
    );
    b.colour = DARK;
    text(b, c, f, name, 0.0, 0.0, px, 0.012);
    if end {
        // Red bar from bottom left to top right, over the name.
        b.colour = RED;
        let (dx, dy) = (hw - 0.08, hh - 0.08);
        let l = (dx * dx + dy * dy).sqrt();
        let (nx, ny) = (-dy / l * 0.035, dx / l * 0.035);
        // (Mirrored x: see `text`.)
        plate(
            b,
            c,
            f,
            &[
                (dx - nx, -dy + ny),
                (dx + nx, -dy - ny),
                (-dx + nx, dy - ny),
                (-dx - nx, dy + ny),
            ],
            0.016,
        );
    }
}

/// A coastal watchtower: the lower third battered (sloped out to 0.7 m at the foot), plain
/// weathered walls, a door on the longest side and one small dark opening high on two
/// sides, a parapet projecting 0.35 m on a row of corbels with merlons on it, a flat roof.
fn watchtower(bld: &mut MeshBuilder, b: &Building) {
    let wall_c = rgb(b.wall_rgb);
    let eave = b.floor + b.height;
    let n = b.pts.len();
    let c2 = centroid(&b.pts);
    let inside = v3(c2[0], b.floor + 0.5 * b.height, c2[1]);
    let batter = offset(&b.pts, 0.7);
    let y_bat = b.floor + b.height / 3.0;
    let par = offset(&b.pts, 0.35);
    let y_par = eave - 1.1;
    let longest = (0..n)
        .max_by(|&i, &j| {
            dist(b.pts[i], b.pts[(i + 1) % n]).total_cmp(&dist(b.pts[j], b.pts[(j + 1) % n]))
        })
        .unwrap_or(0);
    // (the landward face: the one facing furthest south, +z)
    let land = (0..n)
        .max_by(|&i, &j| {
            out_normal(b.pts[i], b.pts[(i + 1) % n])[1]
                .total_cmp(&out_normal(b.pts[j], b.pts[(j + 1) % n])[1])
        })
        .unwrap_or(0);
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, c) = (b.pts[i], b.pts[j]);
        let (ba, bc) = (batter[i], batter[j]);
        let (pa, pc) = (par[i], par[j]);
        // Battered base (from below the ground) and the plain shaft.
        bld.colour = shade(wall_c, 0.9);
        bld.quad(
            v3(ba[0], b.foot - SKIRT_DEPTH, ba[1]),
            v3(bc[0], b.foot - SKIRT_DEPTH, bc[1]),
            v3(bc[0], b.floor, bc[1]),
            v3(ba[0], b.floor, ba[1]),
            Some(inside),
        );
        bld.quad(
            v3(ba[0], b.floor, ba[1]),
            v3(bc[0], b.floor, bc[1]),
            v3(c[0], y_bat, c[1]),
            v3(a[0], y_bat, a[1]),
            Some(inside),
        );
        bld.colour = shade(wall_c, 0.97 + 0.04 * (i % 2) as f32);
        bld.quad(
            v3(a[0], y_bat, a[1]),
            v3(c[0], y_bat, c[1]),
            v3(c[0], y_par, c[1]),
            v3(a[0], y_par, a[1]),
            Some(inside),
        );
        if i == land {
            // One small round-arched window high on the landward face (dark).
            let len = dist(a, c);
            let (dir, o) = ([(c[0] - a[0]) / len, (c[1] - a[1]) / len], out_normal(a, c));
            let m = [
                a[0] + 0.5 * (c[0] - a[0]) + 0.03 * o[0],
                a[1] + 0.5 * (c[1] - a[1]) + 0.03 * o[1],
            ];
            let (hw, y0, spring) = (0.32, y_par - 2.7, y_par - 1.95);
            let pt = |u: f64, y: f64| v3(m[0] + u * dir[0], y, m[1] + u * dir[1]);
            bld.colour = [0.12, 0.10, 0.09, 1.0];
            bld.quad(
                pt(-hw, y0),
                pt(hw, y0),
                pt(hw, spring),
                pt(-hw, spring),
                Some(inside),
            );
            for q in 0..4 {
                let (t0, t1) = (
                    std::f64::consts::PI * q as f64 / 4.0,
                    std::f64::consts::PI * (q + 1) as f64 / 4.0,
                );
                bld.tri(
                    pt(0.0, spring),
                    pt(hw * t0.cos(), spring + hw * t0.sin()),
                    pt(hw * t1.cos(), spring + hw * t1.sin()),
                    Some(inside),
                );
            }
        }
        // Corbel row under the parapet: small blocks along the edge.
        let len = dist(a, c);
        let dir = [(c[0] - a[0]) / len, (c[1] - a[1]) / len];
        let o = out_normal(a, c);
        let nb = (len / 1.1).floor().max(1.0) as usize;
        bld.colour = shade(wall_c, 0.78);
        for q in 0..nb {
            let u = len * (q as f64 + 0.5) / nb as f64;
            let m = [a[0] + u * dir[0], a[1] + u * dir[1]];
            let (p0, p1) = (
                [m[0] - 0.22 * dir[0], m[1] - 0.22 * dir[1]],
                [m[0] + 0.22 * dir[0], m[1] + 0.22 * dir[1]],
            );
            let (q0, q1) = (
                [p0[0] + 0.35 * o[0], p0[1] + 0.35 * o[1]],
                [p1[0] + 0.35 * o[0], p1[1] + 0.35 * o[1]],
            );
            bld.quad(
                v3(q0[0], y_par - 0.6, q0[1]),
                v3(q1[0], y_par - 0.6, q1[1]),
                v3(q1[0], y_par, q1[1]),
                v3(q0[0], y_par, q0[1]),
                Some(inside),
            );
            bld.quad(
                v3(p0[0], y_par - 0.6, p0[1]),
                v3(p1[0], y_par - 0.6, p1[1]),
                v3(q1[0], y_par - 0.6, q1[1]),
                v3(q0[0], y_par - 0.6, q0[1]),
                Some(v3(m[0], y_par + 5.0, m[1])),
            );
        }
        // Parapet: projecting band, its underside, and merlons on top.
        bld.colour = shade(wall_c, 0.93);
        bld.quad(
            v3(pa[0], y_par, pa[1]),
            v3(pc[0], y_par, pc[1]),
            v3(pc[0], eave, pc[1]),
            v3(pa[0], eave, pa[1]),
            Some(inside),
        );
        bld.quad(
            v3(a[0], y_par, a[1]),
            v3(c[0], y_par, c[1]),
            v3(pc[0], y_par, pc[1]),
            v3(pa[0], y_par, pa[1]),
            Some(v3(c2[0], eave + 10.0, c2[1])),
        );
        let plen = dist(pa, pc);
        let pdir = [(pc[0] - pa[0]) / plen, (pc[1] - pa[1]) / plen];
        let nm = (plen / 1.6).round().max(2.0) as usize;
        for q in 0..nm {
            let u0 = plen * q as f64 / nm as f64;
            let u1 = u0 + 0.55 * plen / nm as f64;
            let m0 = [pa[0] + u0 * pdir[0], pa[1] + u0 * pdir[1]];
            let m1 = [pa[0] + u1 * pdir[0], pa[1] + u1 * pdir[1]];
            let (i0, i1) = (
                [m0[0] - 0.4 * o[0], m0[1] - 0.4 * o[1]],
                [m1[0] - 0.4 * o[0], m1[1] - 0.4 * o[1]],
            );
            let yt = eave + 0.7;
            bld.colour = shade(wall_c, 0.95);
            bld.quad(
                v3(m0[0], eave, m0[1]),
                v3(m1[0], eave, m1[1]),
                v3(m1[0], yt, m1[1]),
                v3(m0[0], yt, m0[1]),
                Some(inside),
            );
            bld.quad(
                v3(i0[0], eave, i0[1]),
                v3(i1[0], eave, i1[1]),
                v3(i1[0], yt, i1[1]),
                v3(i0[0], yt, i0[1]),
                Some(v3(c2[0] + 100.0 * o[0], yt, c2[1] + 100.0 * o[1])),
            );
            bld.quad(
                v3(m0[0], yt, m0[1]),
                v3(m1[0], yt, m1[1]),
                v3(i1[0], yt, i1[1]),
                v3(i0[0], yt, i0[1]),
                Some(v3(c2[0], eave, c2[1])),
            );
            for (e, ie) in [(m0, i0), (m1, i1)] {
                bld.quad(
                    v3(e[0], eave, e[1]),
                    v3(ie[0], eave, ie[1]),
                    v3(ie[0], yt, ie[1]),
                    v3(e[0], yt, e[1]),
                    Some(v3(0.5 * (m0[0] + m1[0]), yt, 0.5 * (m0[1] + m1[1]))),
                );
            }
        }
        // Door (longest side) and one small high opening on alternate sides.
        let face = |u: f64, y0: f64, y1: f64, hw: f64, bld: &mut MeshBuilder| {
            let m = [
                a[0] + u * dir[0] + 0.03 * o[0],
                a[1] + u * dir[1] + 0.03 * o[1],
            ];
            let (p, q) = (
                [m[0] - hw * dir[0], m[1] - hw * dir[1]],
                [m[0] + hw * dir[0], m[1] + hw * dir[1]],
            );
            bld.quad(
                v3(p[0], y0, p[1]),
                v3(q[0], y0, q[1]),
                v3(q[0], y1, q[1]),
                v3(p[0], y1, p[1]),
                Some(inside),
            );
        };
        if i == longest {
            bld.colour = DOOR;
            face(0.5 * len, y_bat + 0.2, y_bat + 2.1, 0.5, bld);
        }
        if i % 2 == 0 {
            bld.colour = WINDOW;
            face(0.5 * len + 0.8, y_par - 2.6, y_par - 1.6, 0.3, bld);
        }
    }
    // Flat roof inside the parapet.
    bld.colour = shade(wall_c, 0.8);
    for tri in triangulate(&par) {
        let p = tri.map(|j| v3(par[j][0], eave, par[j][1]));
        bld.tri(p[0], p[1], p[2], Some(v3(c2[0], eave - 1.0, c2[1])));
    }
}

/// A keep this tall or taller is a church's bell tower (`belfry`): Cefalù's cathedral
/// towers, 37 m; Castel di Tusa's keep, 14 m, stays a keep.
const BELFRY_MIN: f64 = 25.0;

/// A church's bell tower (`roof::KEEP`, `BELFRY_MIN` or taller): plain stone faces, two
/// arched openings side by side on each face at three storeys under the top, merlons round
/// the rim, and a small square lantern with a pyramid spire in the middle of the top.
/// Sizes are estimates from public photos of Cefalù's towers (look references): the
/// openings 2.4 m tall, the storeys 6 m apart, merlons 0.9 m tall every 1.5 m, the lantern
/// 0.4 of the tower's side and 3 m tall, its spire 4 m.
fn belfry(bld: &mut MeshBuilder, b: &Building) {
    let wall_c = rgb(b.wall_rgb);
    let top = b.floor + b.height;
    let n = b.pts.len();
    let c2 = centroid(&b.pts);
    let inside = v3(c2[0], b.floor + 0.5 * b.height, c2[1]);
    for i in 0..n {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        bld.colour = shade(wall_c, 0.94 + 0.05 * (i % 2) as f32);
        bld.quad(v3(a[0], b.foot - SKIRT_DEPTH, a[1]), v3(c[0], b.foot - SKIRT_DEPTH, c[1]), v3(c[0], top, c[1]), v3(a[0], top, a[1]), Some(inside));
        bld.colour = WINDOW;
        let len = dist(a, c);
        for storey in 0..3 {
            let y1 = top - 2.0 - 6.0 * storey as f64;
            for f in [0.36, 0.64] {
                opening(bld, a, c, f * len, y1 - 2.4, y1, 0.3, inside);
            }
        }
        // Merlons on the rim, flush with the face.
        bld.colour = shade(wall_c, 0.88);
        let d = [(c[0] - a[0]) / len, (c[1] - a[1]) / len];
        let o = out_normal(a, c);
        let rot = Quat::from_rotation_y(-(d[1].atan2(d[0])) as f32);
        let m = (len / 1.5).floor().max(1.0) as usize;
        for j in 0..m {
            let u = len * (j as f64 + 0.5) / m as f64;
            let p = [a[0] + u * d[0] - 0.25 * o[0], a[1] + u * d[1] - 0.25 * o[1]];
            bld.cuboid(v3(p[0], top + 0.45, p[1]), Vec3::new(0.3, 0.45, 0.25), rot);
        }
    }
    bld.colour = shade(wall_c, 0.9);
    for tri in triangulate(&b.pts) {
        let p = tri.map(|j| v3(b.pts[j][0], top, b.pts[j][1]));
        bld.tri(p[0], p[1], p[2], Some(v3(c2[0], top - 1.0, c2[1])));
    }
    // The lantern and its spire, square to the tower.
    let lantern: Vec<P2> = b.pts.iter().map(|p| [c2[0] + 0.4 * (p[0] - c2[0]), c2[1] + 0.4 * (p[1] - c2[1])]).collect();
    let (l0, l1, apex) = (top, top + 3.0, v3(c2[0], top + 7.0, c2[1]));
    let mid = v3(c2[0], top + 1.5, c2[1]);
    for i in 0..n {
        let (a, c) = (lantern[i], lantern[(i + 1) % n]);
        bld.colour = shade(wall_c, 0.92 + 0.05 * (i % 2) as f32);
        bld.quad(v3(a[0], l0, a[1]), v3(c[0], l0, c[1]), v3(c[0], l1, c[1]), v3(a[0], l1, a[1]), Some(mid));
        bld.colour = shade(wall_c, 0.8 + 0.08 * (i % 2) as f32);
        bld.tri(v3(a[0], l1, a[1]), v3(c[0], l1, c[1]), apex, Some(mid));
    }
}

/// A small dark opening on the wall a -> c (outward normal `o`) at `u` along it.
fn opening(bld: &mut MeshBuilder, a: P2, c: P2, u: f64, y0: f64, y1: f64, hw: f64, inside: Vec3) {
    let len = dist(a, c);
    let (d, o) = ([(c[0] - a[0]) / len, (c[1] - a[1]) / len], out_normal(a, c));
    let m = [a[0] + u * d[0] + 0.03 * o[0], a[1] + u * d[1] + 0.03 * o[1]];
    let (p, q) = (
        [m[0] - hw * d[0], m[1] - hw * d[1]],
        [m[0] + hw * d[0], m[1] + hw * d[1]],
    );
    bld.quad(
        v3(p[0], y0, p[1]),
        v3(q[0], y0, q[1]),
        v3(q[0], y1, q[1]),
        v3(p[0], y1, p[1]),
        Some(inside),
    );
}

/// A plain tall stone keep: straight closed walls from under the ground to the top, a few
/// small dark openings high up, a slightly darker coping band and a flat top.
fn keep(bld: &mut MeshBuilder, b: &Building) {
    if b.height >= BELFRY_MIN {
        return belfry(bld, b);
    }
    let wall_c = rgb(b.wall_rgb);
    let top = b.floor + b.height;
    let n = b.pts.len();
    let c2 = centroid(&b.pts);
    let inside = v3(c2[0], b.floor + 0.5 * b.height, c2[1]);
    let y_cop = top - 0.5;
    for i in 0..n {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        bld.colour = shade(wall_c, 0.94 + 0.05 * (i % 2) as f32);
        bld.quad(
            v3(a[0], b.foot - SKIRT_DEPTH, a[1]),
            v3(c[0], b.foot - SKIRT_DEPTH, c[1]),
            v3(c[0], y_cop, c[1]),
            v3(a[0], y_cop, a[1]),
            Some(inside),
        );
        bld.colour = shade(wall_c, 0.82);
        bld.quad(
            v3(a[0], y_cop, a[1]),
            v3(c[0], y_cop, c[1]),
            v3(c[0], top, c[1]),
            v3(a[0], top, a[1]),
            Some(inside),
        );
        // One or two small openings high up on alternate faces.
        bld.colour = WINDOW;
        let len = dist(a, c);
        opening(bld, a, c, 0.5 * len, top - 3.6, top - 2.6, 0.32, inside);
        if i % 2 == 1 {
            opening(bld, a, c, 0.3 * len, top - 7.6, top - 6.8, 0.25, inside);
        }
    }
    bld.colour = shade(rgb(b.roof_rgb), 0.9);
    for tri in triangulate(&b.pts) {
        let p = tri.map(|j| v3(b.pts[j][0], top, b.pts[j][1]));
        bld.tri(p[0], p[1], p[2], Some(v3(c2[0], top - 1.0, c2[1])));
    }
    // A slightly uneven top: a few low stumps of the old parapet on the rim, flush with the
    // faces (closed boxes, the notches between them the plain top).
    bld.colour = shade(wall_c, 0.86);
    for (i, h) in [(0usize, 0.9f32), (1, 0.5), (2, 0.75)] {
        if i >= n {
            break;
        }
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        let len = dist(a, c);
        let (d, o) = ([(c[0] - a[0]) / len, (c[1] - a[1]) / len], out_normal(a, c));
        let (u, w) = (0.18 * len + 0.15 * len * i as f64, 0.22 * len);
        let m = [a[0] + (u + 0.5 * w) * d[0] - 0.4 * o[0], a[1] + (u + 0.5 * w) * d[1] - 0.4 * o[1]];
        let rot = Quat::from_rotation_y(-(d[1].atan2(d[0])) as f32);
        bld.cuboid(v3(m[0], top + 0.5 * h as f64, m[1]), Vec3::new(0.5 * w as f32, 0.5 * h, 0.4), rot);
    }
}

/// A tall brick tower on a polygonal footprint (`roof::OCTAGON`): a sandstone base
/// storey from the foot up to 4.2 m above it, brick above to the eaves (`floor + height`),
/// a row of shuttered windows on every face for each 3 m storey above the base, and a
/// hipped tile roof (`roof_h`) from eaves overhanging 0.5 m to a point over the centroid.
fn octagon_tower(bld: &mut MeshBuilder, b: &Building) {
    const SANDSTONE: [f32; 4] = [0.80, 0.70, 0.53, 1.0];
    const SHUTTER: [f32; 4] = [0.22, 0.40, 0.28, 1.0];
    let brick = rgb(b.wall_rgb);
    let top = b.floor + b.height;
    let base = (b.foot + 0.3 + 4.2).min(top - 3.0);
    let n = b.pts.len();
    let c2 = centroid(&b.pts);
    let inside = v3(c2[0], 0.5 * (b.floor + top), c2[1]);
    for i in 0..n {
        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
        bld.colour = shade(SANDSTONE, 0.93 + 0.05 * (i % 2) as f32);
        bld.quad(v3(a[0], b.foot - SKIRT_DEPTH, a[1]), v3(c[0], b.foot - SKIRT_DEPTH, c[1]), v3(c[0], base, c[1]), v3(a[0], base, a[1]), Some(inside));
        bld.colour = shade(brick, 0.92 + 0.07 * (i % 2) as f32);
        bld.quad(v3(a[0], base, a[1]), v3(c[0], base, c[1]), v3(c[0], top, c[1]), v3(a[0], top, a[1]), Some(inside));
        let len = dist(a, c);
        let mut y = base + 0.9;
        while y + 1.6 < top {
            bld.colour = SHUTTER;
            opening(bld, a, c, 0.5 * len, y, y + 1.4, (0.22 * len).min(0.55), inside);
            y += 3.0;
        }
    }
    // Roof: eaves 0.5 m out (outward from the centroid), up to the apex.
    let apex = v3(c2[0], top + b.roof_h.max(0.5), c2[1]);
    let eave = |p: P2| {
        let (dx, dz) = (p[0] - c2[0], p[1] - c2[1]);
        let r = dx.hypot(dz).max(1e-6);
        [p[0] + 0.5 * dx / r, p[1] + 0.5 * dz / r]
    };
    let under = v3(c2[0], top - 3.0, c2[1]);
    for i in 0..n {
        let (a, c) = (eave(b.pts[i]), eave(b.pts[(i + 1) % n]));
        bld.colour = shade(rgb(b.roof_rgb), 0.88 + 0.08 * (i % 2) as f32);
        bld.tri(v3(a[0], top - 0.15, a[1]), v3(c[0], top - 0.15, c[1]), apex, Some(under));
        bld.colour = shade(brick, 0.7);
        let (pa, pc) = (b.pts[i], b.pts[(i + 1) % n]);
        bld.quad(v3(pa[0], top, pa[1]), v3(pc[0], top, pc[1]), v3(c[0], top - 0.15, c[1]), v3(a[0], top - 0.15, a[1]), Some(apex + Vec3::Y * 2.0));
    }
}

/// A squat crenellated stone bastion: straight walls from under the ground to the
/// crenels' sills (`floor + height`), square merlons `roof_h` higher (none where it is 0) on a parapet 0.55 m
/// thick, and inside it a flat terrace 0.9 m below the sills (pale, a little grass).
fn bastion(bld: &mut MeshBuilder, b: &Building) {
    let wall_c = rgb(b.wall_rgb);
    let sill = b.floor + b.height;
    let mtop = sill + b.roof_h;
    let terrace = sill - 0.9;
    let n = b.pts.len();
    let c2 = centroid(&b.pts);
    let thick = 0.55;
    let inner = offset(&b.pts, -thick);
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, c) = (b.pts[i], b.pts[j]);
        let (ia, ic) = (inner[i], inner[j]);
        // (a side's own reference: the outline's middle may lie outside an inner corner)
        let (o, m) = (out_normal(a, c), lerp2(a, c, 0.5));
        let off = |d: f64| v3(m[0] + d * o[0], b.floor + 0.5 * b.height, m[1] + d * o[1]);
        // Outer wall to the sills.
        bld.colour = shade(wall_c, 0.93 + 0.06 * (i % 2) as f32);
        bld.quad(
            v3(a[0], b.foot - SKIRT_DEPTH, a[1]),
            v3(c[0], b.foot - SKIRT_DEPTH, c[1]),
            v3(c[0], sill, c[1]),
            v3(a[0], sill, a[1]),
            Some(off(-1.0)),
        );
        // Parapet: its inner face from the terrace to the sills, the sills' top.
        bld.colour = shade(wall_c, 0.86);
        bld.quad(
            v3(ia[0], terrace, ia[1]),
            v3(ic[0], terrace, ic[1]),
            v3(ic[0], sill, ic[1]),
            v3(ia[0], sill, ia[1]),
            Some(off(1.0)),
        );
        bld.colour = shade(wall_c, 1.05);
        bld.quad(
            v3(a[0], sill, a[1]),
            v3(c[0], sill, c[1]),
            v3(ic[0], sill, ic[1]),
            v3(ia[0], sill, ia[1]),
            Some(v3(c2[0], sill - 5.0, c2[1])),
        );
        // Merlons: four per side, the corner ones shared in place (each side draws its
        // own; the overlap at the corners is hidden inside both).
        let len = dist(a, c);
        let d = [(c[0] - a[0]) / len, (c[1] - a[1]) / len];
        let nm = if b.roof_h > 0.0 { ((len + 1.0) / 2.3).round().max(3.0) as usize } else { 0 };
        let mw = 1.2f64.min(0.5 * len / nm.max(1) as f64 + 0.2);
        for q in 0..nm {
            let u0 = if nm > 1 { (len - mw) * q as f64 / (nm - 1) as f64 } else { 0.5 * (len - mw) };
            let u1 = u0 + mw;
            let m0 = [a[0] + u0 * d[0], a[1] + u0 * d[1]];
            let m1 = [a[0] + u1 * d[0], a[1] + u1 * d[1]];
            let (i0, i1) = (
                [m0[0] - thick * o[0], m0[1] - thick * o[1]],
                [m1[0] - thick * o[0], m1[1] - thick * o[1]],
            );
            let mc = [0.25 * (m0[0] + m1[0] + i0[0] + i1[0]), 0.25 * (m0[1] + m1[1] + i0[1] + i1[1])];
            let mid = v3(mc[0], 0.5 * (sill + mtop), mc[1]);
            bld.colour = shade(wall_c, 0.95 + 0.05 * (i % 2) as f32);
            bld.quad(v3(m0[0], sill, m0[1]), v3(m1[0], sill, m1[1]), v3(m1[0], mtop, m1[1]), v3(m0[0], mtop, m0[1]), Some(mid));
            bld.colour = shade(wall_c, 0.86);
            bld.quad(v3(i0[0], sill, i0[1]), v3(i1[0], sill, i1[1]), v3(i1[0], mtop, i1[1]), v3(i0[0], mtop, i0[1]), Some(mid));
            bld.colour = shade(wall_c, 0.9);
            bld.quad(v3(m0[0], sill, m0[1]), v3(i0[0], sill, i0[1]), v3(i0[0], mtop, i0[1]), v3(m0[0], mtop, m0[1]), Some(mid));
            bld.quad(v3(m1[0], sill, m1[1]), v3(i1[0], sill, i1[1]), v3(i1[0], mtop, i1[1]), v3(m1[0], mtop, m1[1]), Some(mid));
            bld.colour = shade(wall_c, 1.06);
            bld.quad(v3(m0[0], mtop, m0[1]), v3(m1[0], mtop, m1[1]), v3(i1[0], mtop, i1[1]), v3(i0[0], mtop, i0[1]), Some(v3(mc[0], sill, mc[1])));
        }
    }
    // The terrace inside the parapet.
    bld.colour = rgb(b.roof_rgb);
    for tri in triangulate(&inner) {
        let p = tri.map(|j| v3(inner[j][0], terrace, inner[j][1]));
        bld.tri(p[0], p[1], p[2], Some(v3(c2[0], terrace - 1.0, c2[1])));
    }
}

/// A rock: from below the ground (`foot`) up to an irregular shoulder ring (each corner
/// 55-100 % of `height` above `floor`) and on to a peak `roof_h` higher, off centre.
fn rock(bld: &mut MeshBuilder, b: &Building, k: usize) {
    let n = b.pts.len();
    let c2 = centroid(&b.pts);
    // (darkened toward the dark grey of the rocks at the points and the breakwaters)
    let base = mix(rgb(b.wall_rgb), [0.32, 0.32, 0.31, 1.0], 0.45);
    let h = |i: usize| b.floor + b.height * (0.55 + 0.45 * hash(k as i64, i as i64 + 7) as f64);
    let off = [
        0.3 * (hash(k as i64, 3) as f64 - 0.5),
        0.3 * (hash(k as i64, 5) as f64 - 0.5),
    ];
    let peak_p = [
        c2[0] + off[0] * (b.pts[0][0] - c2[0]).abs().max(1.0),
        c2[1] + off[1] * (b.pts[0][1] - c2[1]).abs().max(1.0),
    ];
    let peak = v3(
        peak_p[0],
        b.floor + b.height + b.roof_h * (0.6 + 0.4 * hash(k as i64, 11) as f64),
        peak_p[1],
    );
    let inside = v3(c2[0], b.floor, c2[1]);
    // Shoulder ring pulled in a little from the foot outline.
    let ring: Vec<P2> = b
        .pts
        .iter()
        .map(|p| [c2[0] + 0.8 * (p[0] - c2[0]), c2[1] + 0.8 * (p[1] - c2[1])])
        .collect();
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, c) = (b.pts[i], b.pts[j]);
        let (ra, rc) = (ring[i], ring[j]);
        bld.colour = shade(base, 0.82 + 0.12 * hash(k as i64, i as i64) as f32);
        bld.quad(
            v3(a[0], b.foot, a[1]),
            v3(c[0], b.foot, c[1]),
            v3(rc[0], h(j), rc[1]),
            v3(ra[0], h(i), ra[1]),
            Some(inside),
        );
        bld.colour = shade(base, 0.95 + 0.12 * hash(k as i64, i as i64 + 40) as f32);
        bld.tri(
            v3(ra[0], h(i), ra[1]),
            v3(rc[0], h(j), rc[1]),
            peak,
            Some(inside),
        );
    }
}

/// Brown tourist sign (white border and name) on two posts.
fn name_sign(b: &mut MeshBuilder, base: Vec3, f: Vec3, name: &str) {
    // About 3 m wide, the same face on both sides (it stands across the road, read from
    // either direction).
    let cols = text_cols(name).max(1) as f32;
    let px = (0.05f32).min(3.0 / cols);
    let hw = (0.5 * px * cols + 0.18).max(0.6);
    let hh = (3.5 * px + 0.14).max(0.32);
    let h = 2.1;
    let right = Vec3::new(-f.z, 0.0, f.x);
    b.colour = POLE;
    for sx in [-0.7 * hw, 0.7 * hw] {
        cylinder(
            b,
            base + right * sx - Vec3::Y * 0.2,
            Vec3::Y,
            h + hh + 0.2,
            0.05,
            6,
        );
    }
    let c = base + Vec3::Y * h;
    for (g, o) in [(f, 0.03f32), (-f, 0.03)] {
        let cc = c + g * o;
        b.colour = WHITE;
        plate(b, cc, g, &rect(-hw, -hh, hw, hh), 0.0);
        b.colour = [0.42, 0.24, 0.12, 1.0];
        plate(
            b,
            cc,
            g,
            &rect(-hw + 0.05, -hh + 0.05, hw - 0.05, hh - 0.05),
            0.004,
        );
        b.colour = WHITE;
        text(b, cc, g, name, 0.0, 0.0, px, 0.008);
    }
}

/// A small wooden fishing boat (about 5.5 m): a tapered hull, its gunwale stripe, a
/// thwart. `value` 0-3: on the sand (listing a little); 4-7: afloat. Painted as the
/// photos of the beach at Castel di Tusa show: mostly white hulls with a blue or red band
/// and gunwale, a few light blue; one in four beached boats under a tarpaulin.
fn boat(b: &mut MeshBuilder, base: Vec3, f: Vec3, value: f32) {
    let k = (value.max(0.0) as usize) % 4;
    let hull = [
        [0.93, 0.93, 0.91, 1.0],
        [0.93, 0.93, 0.91, 1.0],
        [0.92, 0.92, 0.90, 1.0],
        [0.55, 0.72, 0.84, 1.0],
    ][k];
    let stripe = [
        [0.16, 0.34, 0.66, 1.0],
        [0.72, 0.14, 0.12, 1.0],
        [0.16, 0.34, 0.66, 1.0],
        [0.93, 0.93, 0.91, 1.0],
    ][k];
    let tarp = value < 4.0 && k == 2;
    let r = Vec3::new(-f.z, 0.0, f.x);
    let up = Vec3::Y;
    // (beached: on the sand, a little heeled; afloat: the waterline at the sea level)
    let lift = if value >= 4.0 { -0.25 } else { 0.05 };
    let heel = if value >= 4.0 { 0.0 } else { 0.12 };
    let o = base + up * lift;
    // Stations along the hull: (along, half beam at the gunwale, half beam at the keel, gunwale height)
    let st: [(f32, f32, f32, f32); 5] = [
        (-2.7, 0.55, 0.10, 0.85),
        (-1.5, 0.95, 0.25, 0.80),
        (0.0, 1.05, 0.30, 0.78),
        (1.6, 0.85, 0.18, 0.85),
        (2.8, 0.05, 0.02, 1.05),
    ];
    let p = |a: f32, s: f32, h: f32| o + f * a + r * s + up * (h + heel * s);
    let inside = o + up * 0.6;
    for w in st.windows(2) {
        let (a, bb) = (w[0], w[1]);
        for s in [-1.0f32, 1.0] {
            b.colour = hull;
            b.quad(
                p(a.0, s * a.2, 0.0),
                p(bb.0, s * bb.2, 0.0),
                p(bb.0, s * bb.1, bb.3 - 0.15),
                p(a.0, s * a.1, a.3 - 0.15),
                Some(inside),
            );
            b.colour = stripe;
            b.quad(
                p(a.0, s * a.1, a.3 - 0.15),
                p(bb.0, s * bb.1, bb.3 - 0.15),
                p(bb.0, s * bb.1, bb.3),
                p(a.0, s * a.1, a.3),
                Some(inside),
            );
        }
        b.colour = hull;
        b.quad(
            p(a.0, -a.2, 0.0),
            p(bb.0, -bb.2, 0.0),
            p(bb.0, bb.2, 0.0),
            p(a.0, a.2, 0.0),
            Some(o + up),
        );
        if tarp {
            // Tarpaulin over the gunwales.
            b.colour = [0.80, 0.81, 0.80, 1.0];
            b.quad(
                p(a.0, -a.1, a.3 + 0.05),
                p(bb.0, -bb.1, bb.3 + 0.05),
                p(bb.0, bb.1, bb.3 + 0.05),
                p(a.0, a.1, a.3 + 0.05),
                Some(o),
            );
            continue;
        }
        // Inside floor (seen from above).
        b.colour = [0.52, 0.42, 0.30, 1.0];
        b.quad(
            p(a.0, -a.1 * 0.8, 0.35),
            p(bb.0, -bb.1 * 0.8, 0.35),
            p(bb.0, bb.1 * 0.8, 0.35),
            p(a.0, a.1 * 0.8, 0.35),
            Some(o),
        );
    }
    // Transom.
    b.colour = hull;
    let t0 = st[0];
    b.quad(
        p(t0.0, -t0.2, 0.0),
        p(t0.0, t0.2, 0.0),
        p(t0.0, t0.1, t0.3),
        p(t0.0, -t0.1, t0.3),
        Some(o + f),
    );
    // Thwart.
    b.colour = [0.60, 0.48, 0.32, 1.0];
    b.quad(
        p(-0.2, -0.95, 0.62),
        p(0.2, -0.95, 0.62),
        p(0.2, 0.95, 0.62),
        p(-0.2, 0.95, 0.62),
        Some(o),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat stone block between two tall towers is a church porch; the same block with
    /// one tower, or the towers too low (a castle's keep), is not.
    #[test]
    fn church_porch_needs_two_bell_towers() {
        let sq = |x0: f64, z0: f64, x1: f64, z1: f64, roof: u8, h: f64| Building {
            pts: vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]],
            foot: 0.0,
            floor: 0.0,
            height: h,
            roof,
            roof_h: 0.0,
            ridge: 0.0,
            wall_rgb: STONE_WALLS[0],
            roof_rgb: STONE_WALLS[0],
            marks: Marks::default(),
        };
        let porch = sq(0.0, 0.0, 9.0, 20.0, roof::FLAT, 14.0);
        let (n, s) = (sq(0.0, -10.0, 10.0, 0.0, roof::KEEP, 37.0), sq(0.0, 20.0, 10.0, 30.0, roof::KEEP, 37.0));
        assert_eq!(church_porches(&[porch.clone(), n.clone(), s.clone()]), vec![0]);
        assert!(church_porches(&[porch.clone(), n.clone()]).is_empty());
        let low = |b: &Building| Building { height: 14.0, ..b.clone() };
        assert!(church_porches(&[porch, low(&n), low(&s)]).is_empty());
    }

    /// A castle's walls are level at the crenels, their merlons all of one height, and every wall of an
    /// outline with an inner corner faces outward. A gate's walls are the same without merlons. A ruin's top is broken, a tall one's no deeper than a low one's.
    #[test]
    fn a_castles_top_is_level_and_a_ruins_broken() {
        let l = vec![[0.0, 0.0], [0.0, 30.0], [10.0, 30.0], [10.0, 10.0], [30.0, 10.0], [30.0, 0.0]];
        let of = |roof: u8, height: f64, roof_h: f64| Building { pts: l.clone(), foot: 0.0, floor: 0.0, height, roof, roof_h, ridge: 0.0, wall_rgb: STONE_WALLS[0], roof_rgb: STONE_WALLS[0], marks: Marks::default() };
        let tops = |merlons: f64| {
            let mut bld = MeshBuilder::new();
            bastion(&mut bld, &of(roof::BASTION, 13.0, merlons));
            let tris = tris_of(&bld);
            let at: std::collections::BTreeSet<i64> = tris.iter().flatten().filter(|p| p[1] > 12.5).map(|p| (p[1] * 100.0).round() as i64).collect();
            (tris, at.into_iter().collect::<Vec<_>>())
        };
        assert_eq!(tops(0.0).1, [1300]);
        let (tris, at) = tops(0.6);
        assert_eq!(at, [1300, 1360]);
        for i in 0..l.len() {
            let (a, c) = (l[i], l[(i + 1) % l.len()]);
            let o = out_normal(a, c);
            let p = lerp2(a, c, 0.47);
            let (at, face) = ray_first(&tris, [p[0] + 3.0 * o[0], 5.0, p[1] + 3.0 * o[1]], [-o[0], 0.0, -o[1]]).unwrap();
            assert!((at - 3.0).abs() < 0.01 && face < -0.9, "side {i}: {at} {face}");
        }
        for height in [2.0, 3.2, 6.5, 15.0] {
            let mut bld = MeshBuilder::new();
            ruin(&mut bld, &of(roof::NONE, height, 0.0), 7);
            let tops = tris_of(&bld).iter().flatten().map(|p| p[1]).filter(|y| *y > 0.0).fold((f64::MAX, f64::MIN), |a, y| (a.0.min(y), a.1.max(y)));
            assert!(tops.0 >= height - 3.2 && tops.1 <= height && tops.1 - tops.0 > 0.5, "{height}: {tops:?}");
        }
    }

    /// Each mark on a house does its own thing to it, and a house without marks is drawn plain, whatever
    /// stands near it.
    #[test]
    fn a_house_is_drawn_by_its_marks() {
        let geo = Georef::Utm(m7_scene::geo::LocalFrame::utm([430_000.0, 4_207_000.0], 33));
        let ground = Wall { pts: vec![[0.0, 0.0], [1100.0, 20.0]], foot: vec![0.0; 2], top: vec![0.0; 2], thick: 0.3, kind: wall::RETAINING };
        let t = flat_terrain(&[ground]);
        let at = |x: f64, marks: Marks| Building {
            pts: vec![[x, 0.0], [x, 10.0], [x + 14.0, 10.0], [x + 14.0, 0.0]],
            foot: 0.0,
            floor: 0.0,
            height: 6.0,
            roof: roof::FLAT,
            roof_h: 0.0,
            ridge: 0.0,
            wall_rgb: [236, 226, 208],
            roof_rgb: [150, 146, 140],
            marks,
        };
        // (a place whose house the seed gives a storey or two)
        let x = (0..50).map(|i| 20.0 * i as f64).find(|&x| core_lift(look_key(&at(x, Marks::default()).pts, &geo)) > 0.0).unwrap();
        let body = |m: Marks| {
            let mut b = MeshBuilder::new();
            building_mesh(&mut b, &at(x, m), None, &geo, &t, &|_, _| 0.0, Monuments::Off);
            b
        };
        let top = |b: &MeshBuilder| b.pos.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        let plain = body(Marks::default());
        assert!(top(&body(Marks { raised: true, ..Marks::default() })) > top(&plain) + 2.5);
        let rows = body(Marks { in_rows: true, ..Marks::default() });
        assert!(rows.pos.len() > plain.pos.len() && top(&rows) == top(&plain));
        let ochre = body(Marks { ochre: true, ..Marks::default() });
        assert!(ochre.pos == plain.pos && ochre.col != plain.col);
        // Balconies: on the wall that faces their way alone.
        let details = |m: Marks| {
            let mut b = MeshBuilder::new();
            building_details(&mut b, &at(x, m), None, &t, &|_, _| 0.0);
            b.pos
        };
        assert!(details(Marks::default()).is_empty());
        let south = details(Marks { balconies: Some([0.0, 1.0]), ..Marks::default() });
        assert!(!south.is_empty() && south.iter().all(|p| p[2] > 9.9), "{south:?}");
        let north = details(Marks { balconies: Some([0.0, -1.0]), ..Marks::default() });
        assert!(!north.is_empty() && north.iter().all(|p| p[2] < 0.1));
    }

    /// A building's drawn look (its core house's extra storeys, facade colours, shading)
    /// is its own: drawn from the scene's list in its order and from the list reversed with
    /// a building added at its head (a bake that adds a house before it), every building of
    /// Castel di Tusa's core and the blocks around it gets the same mesh. The look key
    /// follows the outline, not the heights, and tells the houses apart. Needs the baked
    /// tusa-cefalu scene (skipped without it).
    #[test]
    fn a_building_looks_the_same_wherever_it_stands_in_the_list() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("no tusa-cefalu scene: skipped");
            return;
        };
        let (scene, t) = (&road.scene, &road.terrain);
        let Some(core) = Core::of(scene) else { panic!("no village core in tusa-cefalu") };
        let geo = m7_scene::world::georef(scene);
        let near: Vec<&Building> = scene
            .buildings
            .iter()
            .filter(|b| b.pts.len() >= 3 && dist(centroid(&b.pts), core.at) < 400.0)
            .collect();
        assert!(near.len() > 200, "{} buildings near the core", near.len());
        let looks = |list: &[&Building]| -> Vec<(Vec<[f32; 3]>, Vec<[f32; 4]>)> {
            list.iter()
                .map(|b| {
                    let mut bld = MeshBuilder::new();
                    building_mesh(&mut bld, b, Some(&core), &geo, t, &|_, _| 0.0, Monuments::On);
                    (bld.pos, bld.col)
                })
                .collect()
        };
        let a = looks(&near);
        let extra = Building { pts: near[0].pts.iter().map(|p| [p[0] + 50.0, p[1] + 50.0]).collect(), ..near[0].clone() };
        let moved: Vec<&Building> = std::iter::once(&extra).chain(near.iter().rev().copied()).collect();
        let mut b = looks(&moved);
        b.remove(0);
        b.reverse();
        let differ = a.iter().zip(&b).filter(|(x, y)| x != y).count();
        assert_eq!(differ, 0, "{differ} of {} buildings drawn differently in another order", a.len());
        // (the key: the outline's, not the heights'; distinct for nearly every house)
        let raised = Building { height: near[0].height + 2.5, foot: near[0].foot - 1.0, ..near[0].clone() };
        assert_eq!(look_key(&raised.pts, &geo), look_key(&near[0].pts, &geo));
        // (nor the corner the outline starts at: a rebake may start the ring elsewhere)
        for b in &near {
            let mut turned = b.pts.clone();
            turned.rotate_left(1);
            assert_eq!(look_key(&turned, &geo), look_key(&b.pts, &geo), "{:?}", b.pts);
        }
        let mut keys: Vec<usize> = near.iter().map(|b| look_key(&b.pts, &geo)).collect();
        keys.sort_unstable();
        keys.dedup();
        assert!(keys.len() * 100 >= near.len() * 99, "{} keys for {} buildings", keys.len(), near.len());
        // (and the variety stays: the core lift takes all three heights)
        let lifts: std::collections::BTreeSet<u64> = near.iter().map(|b| (core_lift(look_key(&b.pts, &geo)) * 10.0) as u64).collect();
        assert_eq!(lifts.len(), 3, "{lifts:?}");
    }

    /// A scene bricks' frame (format v11) for a place: the world frame touching the earth at
    /// the centre of the level-5 S2 cell holding it (as `geo::Tangent::cells` on the bricks'
    /// branch takes it).
    fn bricks_frame(lat: f64, lon: f64) -> m7_scene::geo::Tangent {
        use m7_scene::s2cell::{latlon_of_xyz, st_to_uv, uv_xyz, Cell};
        let c = Cell::of_latlon(lat, lon, 5);
        let b = c.st_bounds();
        let ll = latlon_of_xyz(uv_xyz(c.face, st_to_uv(0.5 * (b[0] + b[1])), st_to_uv(0.5 * (b[2] + b[3]))));
        m7_scene::geo::Tangent::new(ll[0], ll[1])
    }

    /// Outlines by Castel di Tusa in UTM 33N [m]: 400 made-up houses, 6-20 m wide, turned
    /// every way, with 4 to 7 corners, over 2 km by 2 km.
    fn houses_utm() -> Vec<Vec<P2>> {
        (0..400)
            .map(|k| {
                let r = |s: i64| hash(k, s) as f64;
                let (e, n) = (431_000.0 + 2000.0 * r(1), 4_207_000.0 + 2000.0 * r(2));
                let (w, d, a) = (6.0 + 14.0 * r(3), 6.0 + 10.0 * r(4), std::f64::consts::TAU * r(5));
                let corners = 4 + (k % 4) as usize;
                (0..corners)
                    .map(|j| {
                        let t = std::f64::consts::TAU * j as f64 / corners as f64;
                        let (x, z) = (0.5 * w * t.cos(), 0.5 * d * t.sin());
                        [e + x * a.cos() - z * a.sin(), n + x * a.sin() + z * a.cos()]
                    })
                    .collect()
            })
            .collect()
    }

    /// A house keeps its look whichever frame its scene is kept in: the same outlines in a
    /// scene pack's frame (UTM grid metres about the pack's origin) and in scene bricks'
    /// frame (true metres on the plane touching the earth at their level-5 cell's centre)
    /// get the same look key and the same core lift.
    #[test]
    fn a_house_looks_the_same_in_a_pack_and_in_bricks() {
        use m7_scene::geo::{utm_to_latlon, Georef, LocalFrame};
        use m7_scene::s2frame::S2Frame;
        let pack = LocalFrame::utm([424_250.79, 4_208_385.46], 33);
        let t = bricks_frame(38.02, 14.137);
        let bricks = S2Frame::of(&t);
        let (gp, gb) = (Georef::Utm(pack), Georef::World(bricks));
        for h in houses_utm() {
            let a: Vec<P2> = h.iter().map(|&u| pack.to_local(u)).collect();
            let b: Vec<P2> = h
                .iter()
                .map(|&u| {
                    let ll = utm_to_latlon(u[0], u[1], 33);
                    t.latlon_to_local(ll[0], ll[1])
                })
                .collect();
            // (the frames are far apart: the bricks' origin is tens of km away)
            assert!(dist(a[0], b[0]) > 1000.0, "{:?} {:?}", a[0], b[0]);
            let (ka, kb) = (look_key(&a, &gp), look_key(&b, &gb));
            assert_eq!(ka, kb, "{h:?}");
            assert_eq!(core_lift(ka), core_lift(kb));
        }
    }

    /// A house keeps its look when the scene pack is rebaked about another origin, 7 km east
    /// and 4 km south of the first.
    #[test]
    fn a_house_looks_the_same_about_another_origin() {
        use m7_scene::geo::{Georef, LocalFrame};
        let a = LocalFrame::utm([424_250.79, 4_208_385.46], 33);
        let b = LocalFrame::utm([431_250.79, 4_204_385.46], 33);
        let (ga, gb) = (Georef::Utm(a), Georef::Utm(b));
        let mut lifts = std::collections::BTreeSet::new();
        for h in houses_utm() {
            let pa: Vec<P2> = h.iter().map(|&u| a.to_local(u)).collect();
            let pb: Vec<P2> = h.iter().map(|&u| b.to_local(u)).collect();
            let (ka, kb) = (look_key(&pa, &ga), look_key(&pb, &gb));
            assert_eq!(ka, kb, "{h:?}");
            assert_eq!(core_lift(ka), core_lift(kb));
            lifts.insert((core_lift(ka) * 10.0) as u64);
        }
        assert_eq!(lifts.len(), 3, "{lifts:?}");
    }

    /// Every house of the baked tusa-cefalu scene re-expressed in another frame (UTM grid
    /// metres about the scene's origin; a frame touching the earth at the scene) keeps its look key; and how
    /// many keys a shift of every corner by 1 cm, or a rounding of every corner to 1 cm,
    /// moves to another cell (printed; the cell-edge case). Skipped without the scene.
    #[test]
    fn every_house_of_the_scene_keeps_its_look_in_another_frame() {
        use m7_scene::geo::{Georef, LocalFrame};
        use m7_scene::s2frame::S2Frame;
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("no tusa-cefalu scene: skipped");
            return;
        };
        let scene = &road.scene;
        let geo = m7_scene::world::georef(scene);
        // (a pack's metres up to pack 5, and a frame touching the earth at the scene's own
        // point)
        let pack = LocalFrame::utm(scene.origin_utm, scene.zone);
        let t = m7_scene::geo::Tangent::new(scene.origin_latlon[0], scene.origin_latlon[1]);
        let others = [("grid metres", Georef::Utm(pack)), ("a frame of its own", Georef::World(S2Frame::of(&t)))];
        let to_other = |o: &Georef, p: P2| -> P2 {
            let ll = geo.latlon(p);
            match o {
                Georef::Utm(f) => f.latlon_to_local(ll[0], ll[1]),
                Georef::World(_) => t.latlon_to_local(ll[0], ll[1]),
            }
        };
        let houses: Vec<&Building> = scene.buildings.iter().filter(|b| b.pts.len() >= 3).collect();
        let n = houses.len();
        let t0 = std::time::Instant::now();
        let keys: Vec<usize> = houses.iter().map(|b| look_key(&b.pts, &geo)).collect();
        let took = t0.elapsed();
        for (name, o) in &others {
            let (mut same, mut lift) = (0, 0);
            for (b, &k) in houses.iter().zip(&keys) {
                let p: Vec<P2> = b.pts.iter().map(|&p| to_other(o, p)).collect();
                let ko = look_key(&p, o);
                same += (ko == k) as usize;
                lift += (core_lift(ko) == core_lift(k)) as usize;
            }
            eprintln!("{name}: {same} of {n} houses keep their key, {lift} their core lift");
            assert_eq!(same, n, "{name}");
        }
        let shifted = |f: &dyn Fn(P2) -> P2| houses.iter().zip(&keys).filter(|(b, &k)| look_key(&b.pts.iter().map(|&p| f(p)).collect::<Vec<_>>(), &geo) != k).count();
        let east = shifted(&|p| [p[0] + 0.01, p[1]]);
        let south = shifted(&|p| [p[0], p[1] + 0.01]);
        let round = shifted(&|p| [(p[0] * 100.0).round() / 100.0, (p[1] * 100.0).round() / 100.0]);
        eprintln!(
            "cell edge: {east} of {n} keys change with every corner 1 cm east, {south} 1 cm south, {round} with every corner rounded to 1 cm; {n} keys in {:.2} ms",
            took.as_secs_f64() * 1e3
        );
        assert!(round * 100 <= n, "{round} of {n}");
    }

    /// The frames a test re-expresses a place in: a scene pack's (UTM grid metres about its
    /// origin), the same pack rebaked about an origin 7 km east and 4 km south, and scene
    /// bricks' (true metres on the plane touching the earth at their level-5 cell's centre);
    /// each with its georeference and the map from UTM 33N into its metres.
    #[allow(clippy::type_complexity)]
    fn frames() -> Vec<(&'static str, Georef, Box<dyn Fn(P2) -> P2>)> {
        use m7_scene::geo::{utm_to_latlon, LocalFrame};
        use m7_scene::s2frame::S2Frame;
        let pack = LocalFrame::utm([424_250.79, 4_208_385.46], 33);
        let moved = LocalFrame::utm([431_250.79, 4_204_385.46], 33);
        let t = bricks_frame(38.02, 14.137);
        vec![
            ("pack", Georef::Utm(pack), Box::new(move |u| pack.to_local(u))),
            ("origin moved", Georef::Utm(moved), Box::new(move |u| moved.to_local(u))),
            (
                "bricks",
                Georef::World(S2Frame::of(&t)),
                Box::new(move |u: P2| {
                    let ll = utm_to_latlon(u[0], u[1], 33);
                    t.latlon_to_local(ll[0], ll[1])
                }),
            ),
        ]
    }

    /// Made-up walls by Castel di Tusa in UTM 33N [m]: the made-up houses' outlines
    /// (`houses_utm`), open, as free-standing walls 0.5 m thick and 2 m tall.
    fn walls_utm() -> Vec<Vec<P2>> {
        houses_utm().into_iter().take(80).collect()
    }

    fn free_wall(pts: Vec<P2>) -> Wall {
        let n = pts.len();
        Wall { pts, foot: vec![0.0; n], top: vec![2.0; n], thick: 0.5, kind: wall::FREE }
    }

    /// A scene of flat ground at 0 m under `walls`' box (and 50 m about it), for drawing them.
    fn flat_terrain(walls: &[Wall]) -> SceneTerrain {
        terrain_of(walls, 10.0, |_| 0.0)
    }

    /// The same with a ground of nodes `cell` apart and heights `h`.
    fn terrain_of(walls: &[Wall], cell: f64, h: impl Fn(P2) -> f64) -> SceneTerrain {
        use m7_scene::format::{CoverGrid, Grid, RoughSpec};
        let bb = crate::road_view::bbox2(walls.iter().flat_map(|w| w.pts.iter().copied()));
        let (x0, z0) = (((bb[0] - 50.0) / cell).floor() * cell, ((bb[2] - 50.0) / cell).floor() * cell);
        let nx = ((bb[1] - x0 + 50.0) / cell).ceil() as usize + 1;
        let nz = ((bb[3] - z0 + 50.0) / cell).ceil() as usize + 1;
        let (cx, cz) = (nx.div_ceil(2), nz.div_ceil(2));
        SceneTerrain::new(&Scene {
            name: "t".into(),
            title: "t".into(),
            attribution: vec![],
            notes: vec![],
            zone: 33,
            origin_utm: [0.0, 0.0],
            origin_latlon: [0.0, 0.0],
            start: [0.0, 0.0, 0.0],
            sea_level: -100.0,
            drawing: 0,
            waters: Vec::new(),
            water: Default::default(),
            grid: Grid::dense(x0, z0, cell, nx, nz, (0..nx * nz).map(|n| h([x0 + (n % nx) as f64 * cell, z0 + (n / nx) as f64 * cell]) as f32).collect()),
            cover: CoverGrid::dense(x0, z0, 2.0 * cell, cx, cz, vec![3; cx * cz]),
            roads: vec![],
            rails: vec![],
            barriers: vec![],
            railway: vec![],
            minor: vec![],
            trees: vec![],
            structures: vec![],
            patches: vec![],
            islands: vec![],
            paint: vec![],
            buildings: vec![],
            walls: walls.to_vec(),
            props: vec![],
            scenery: vec![],
            bridge_groups: vec![],
            places: vec![],
            panorama: Default::default(),
            rough: RoughSpec::default(),
            world: Default::default(),
        })
    }

    /// The earth behind a retaining wall is closed at the wall's two ends down to the wall's foot: the
    /// ground behind is drawn pulled down to it there (`road_view::terrain_y`), whatever its height.
    #[test]
    fn the_earth_behind_a_wall_is_closed_at_its_ends() {
        let w = Wall { pts: vec![[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]], foot: vec![0.0; 3], top: vec![3.0; 3], thick: 0.4, kind: wall::RETAINING };
        // (2 m up at the wall's line, 3 m behind it, level in front of it)
        let t = terrain_of(std::slice::from_ref(&w), 2.0, |p| if p[1] > 1.0 { 3.0 } else if p[1] > -1.0 { 2.0 } else { 0.0 });
        let mut tiles = crate::road_view::Tiles::chunk([-1e9, 1e9, -1e9, 1e9]);
        wall_backfill(&mut tiles, &t, 0, &w);
        let b = tiles.at(0.0, 0.0, LAYER_WALLS);
        for end in [0.0f32, 20.0] {
            let at: Vec<_> = b.pos.iter().filter(|p| (crate::meshes::wx(p[0]) as f32 - end).abs() < 0.01).collect();
            let low = at.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
            assert!(!at.is_empty() && low < 0.0, "at {end} m: {} points, down to {low}", at.len());
        }
    }

    /// One course of a wall's masonry as drawn on one face of one segment: its blocks'
    /// colours (each block a quad of 6 vertices, its vertices' colours), in the order of
    /// their block index j along the wall.
    type Course = Vec<[[u32; 4]; 6]>;

    /// Wall `w`'s drawn colours (`wall_mesh` on flat ground): its faces' and coping's in
    /// order, and its masonry's, course by course (`Course`: a run of blocks with the same
    /// foot; the cap stones' band is one too), segment by segment and face by face.
    fn wall_colours(t: &SceneTerrain, w: &Wall, geo: &Georef) -> (Vec<[u32; 4]>, Vec<Course>) {
        crate::road_view::LOW_HERE.with(|c| c.set(false));
        let mut tiles = crate::road_view::Tiles::chunk([-1e9, 1e9, -1e9, 1e9]);
        wall_mesh(&mut tiles, t, w, geo, &|_, _| 0.0, true);
        let (mut faces, mut courses) = (Vec::new(), Vec::<Course>::new());
        for ((_, _, layer), b) in tiles.into_layers() {
            match layer {
                LAYER_WALLS => faces.extend(b.col.iter().map(|c| c.map(f32::to_bits))),
                LAYER_MASONRY => {
                    assert_eq!(b.pos.len() % 6, 0, "masonry is quads");
                    let mut foot = None;
                    for (q, cols) in b.pos.chunks(6).zip(b.col.chunks(6)) {
                        let y = (q.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min) * 1000.0).round() as i64;
                        let block: [[u32; 4]; 6] = std::array::from_fn(|k| cols[k].map(f32::to_bits));
                        if foot != Some(y) {
                            courses.push(Vec::new());
                            foot = Some(y);
                        }
                        courses.last_mut().unwrap().push(block);
                    }
                }
                _ => {}
            }
        }
        (faces, courses)
    }

    /// Whether course `b` is course `a` block by block (the same colours for the same block
    /// index j): all but the first and last block of each, which the wall's ends clip, and
    /// a block's end may move by a joint at either end where the other frame's metres
    /// stretch the wall (`b`'s blocks then start one index earlier or later).
    fn same_course(a: &Course, b: &Course) -> bool {
        let inner = |c: &Course| c.get(1..c.len().saturating_sub(1)).unwrap_or(&[]).to_vec();
        let (ia, ib) = (inner(a), inner(b));
        if ia.is_empty() && ib.is_empty() {
            return true;
        }
        [0i64, 1, -1].iter().any(|&o| {
            let pairs: Vec<(usize, usize)> = (0..ia.len())
                .filter_map(|i| {
                    let k = i as i64 + o;
                    (k >= 0 && (k as usize) < ib.len()).then_some((i, k as usize))
                })
                .collect();
            pairs.len() + 1 >= ia.len().min(ib.len()) && !pairs.is_empty() && pairs.iter().all(|&(i, k)| ia[i] == ib[k])
        })
    }

    /// A stone wall keeps its look whichever frame its scene is kept in and about whichever
    /// origin: the same walls drawn in a scene pack's frame, about an origin 7 km east and
    /// 4 km south, and in scene bricks' frame get the same faces' shades and the same
    /// masonry, block by block (`same_course`: the bricks' true metres stretch a wall by
    /// about 0.3 mm a metre here against the pack's grid metres, so a joint may move by as
    /// much, never a block's colour);
    /// the earth behind it and a kerb's paving along it the same shades. And the variety
    /// stays: the walls' first faces take nearly as many shades as there are walls.
    #[test]
    fn a_wall_looks_the_same_in_a_pack_in_bricks_and_about_another_origin() {
        use m7_scene::ground::SlabFace;
        let fr = frames();
        let drawn: Vec<(Vec<Wall>, SceneTerrain)> = fr
            .iter()
            .map(|(_, _, to)| {
                let ws: Vec<Wall> = walls_utm().into_iter().map(|h| free_wall(h.iter().map(|&u| to(u)).collect())).collect();
                let t = flat_terrain(&ws);
                (ws, t)
            })
            .collect();
        let (ws0, t0) = &drawn[0];
        let g0 = &fr[0].1;
        let mut first = std::collections::BTreeSet::new();
        for (wi, w0) in ws0.iter().enumerate() {
            let (f0, s0) = wall_colours(t0, w0, g0);
            assert!(!s0.is_empty(), "wall {wi}: no masonry");
            first.insert(f0[0]);
            for ((name, g, _), (ws, t)) in fr.iter().zip(&drawn).skip(1) {
                let w = &ws[wi];
                assert!(dist(w.pts[0], w0.pts[0]) > 1000.0, "{name}: the frames are far apart");
                let (f, s) = wall_colours(t, w, g);
                assert_eq!(f, f0, "{name}, wall {wi}: its faces' shades");
                assert_eq!(s.len(), s0.len(), "{name}, wall {wi}: its masonry's courses");
                if *name == "origin moved" {
                    assert_eq!(s, s0, "{name}, wall {wi}: its masonry");
                }
                for (c, (a, b)) in s0.iter().zip(&s).enumerate() {
                    assert!(same_course(a, b), "{name}, wall {wi}, course run {c}: its blocks ({} and {})", a.len(), b.len());
                }
                let (k, k0) = (wall_key(w, g), wall_key(w0, g0));
                for i in 0..w.pts.len() - 1 {
                    assert_eq!(earth_colour(k, i), earth_colour(k0, i), "{name}, wall {wi}: its earth");
                    assert_eq!(kerb_colour(SlabFace::Paving, k, i), kerb_colour(SlabFace::Paving, k0, i), "{name}, wall {wi}: a kerb's paving");
                }
            }
        }
        assert!(first.len() * 10 >= ws0.len() * 9, "{} shades for {} walls", first.len(), ws0.len());
    }

    /// A tree keeps its look (`road_view::tree`, seeded by its foot's `point_key` through
    /// `road_view::tree_calls`, as `road_view::chunk_tiles` draws the scene's trees)
    /// whichever frame its scene is kept in, about whichever origin, and wherever it stands
    /// in the scene's list (a rebake that adds or drops trees): made-up trees of every kind,
    /// standing on the look grid's cells' centres (a tree's foot is kept in f32: a foot
    /// within a few mm of a cell's edge may take the other side in another frame, see
    /// `every_tree_of_the_scene_keeps_its_look_in_another_frame`), drawn in each frame from the
    /// list in its order, reversed, and with every seventh tree dropped.
    #[test]
    fn a_tree_looks_the_same_in_a_pack_in_bricks_and_about_another_origin() {
        use m7_scene::format::Tree;
        use m7_scene::geo::utm_to_latlon;
        let fr = frames();
        let feet: Vec<[f64; 2]> = houses_utm()
            .iter()
            .map(|h| {
                let ll = utm_to_latlon(h[0][0], h[0][1], 33);
                ll.map(|v| (v * LOOK_STEPS_PER_DEG).round() / LOOK_STEPS_PER_DEG)
            })
            .collect();
        // (each tree's colours by its number, as drawn from the list `order` makes of them)
        let drawn = |geo: &Georef, to: &dyn Fn(P2) -> P2, order: &dyn Fn(Vec<usize>) -> Vec<usize>| -> Vec<Option<Vec<[u32; 4]>>> {
            // (the feet in this frame: through UTM, as a bake would place them)
            let tree = |k: usize| {
                let ll = feet[k];
                let p = to(m7_scene::geo::latlon_to_utm(ll[0], ll[1], 33));
                Tree { p: [p[0] as f32, 3.0, p[1] as f32], height: 4.0 + (k % 5) as f32, kind: (k % 10) as u8 }
            };
            let ks = order((0..feet.len()).collect());
            let trees: Vec<Tree> = ks.iter().map(|&k| tree(k)).collect();
            let calls = crate::road_view::tree_calls(&trees, geo, |tr| Some(*tr));
            assert_eq!(calls.len(), ks.len());
            let mut out = vec![None; feet.len()];
            for (&k, (_, c)) in ks.iter().zip(calls) {
                let mut b = MeshBuilder::new();
                c.draw(&mut b);
                out[k] = Some(b.col.iter().map(|c| c.map(f32::to_bits)).collect());
            }
            out
        };
        crate::road_view::LOW_HERE.with(|c| c.set(false));
        let same = |ks: Vec<usize>| ks;
        let reversed = |mut ks: Vec<usize>| {
            ks.reverse();
            ks
        };
        let thinned = |ks: Vec<usize>| ks.into_iter().filter(|k| k % 7 != 3).collect();
        let orders: [(&str, &dyn Fn(Vec<usize>) -> Vec<usize>); 3] = [("in order", &same), ("reversed", &reversed), ("thinned", &thinned)];
        let first = drawn(&fr[0].1, &*fr[0].2, &same);
        for (name, g, to) in &fr {
            for (oname, order) in &orders {
                let other = drawn(g, &**to, *order);
                for (k, (a, b)) in first.iter().zip(&other).enumerate() {
                    if b.is_some() {
                        assert_eq!(a, b, "{name}, {oname}: tree {k}");
                    }
                }
            }
        }
        let shades: std::collections::BTreeSet<_> = first.iter().map(|c| c.as_ref().and_then(|c| c.last().copied())).collect();
        assert!(shades.len() * 10 >= first.len() * 8, "{} crown shades for {} trees", shades.len(), first.len());
    }

    /// Every tree of the baked tusa-cefalu scene, its foot re-expressed in another frame
    /// (UTM grid metres about the scene's origin; a frame touching the earth at the scene) and kept in f32 as a
    /// scene keeps it: how many trees take another look key (printed; the cell-edge case:
    /// the f32 foot moves by up to a few mm). Skipped without the scene.
    #[test]
    fn every_tree_of_the_scene_keeps_its_look_in_another_frame() {
        use m7_scene::geo::LocalFrame;
        use m7_scene::s2frame::S2Frame;
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("no tusa-cefalu scene: skipped");
            return;
        };
        let scene = &road.scene;
        let geo = m7_scene::world::georef(scene);
        // (a pack's metres up to pack 5, and a frame touching the earth at the scene's own
        // point)
        let pack = LocalFrame::utm(scene.origin_utm, scene.zone);
        let t = m7_scene::geo::Tangent::new(scene.origin_latlon[0], scene.origin_latlon[1]);
        let others: [(&str, Georef, Box<dyn Fn(f64, f64) -> P2>); 2] = [
            ("a frame of its own", Georef::World(S2Frame::of(&t)), Box::new(|la, lo| t.latlon_to_local(la, lo))),
            ("grid metres", Georef::Utm(pack), Box::new(move |la, lo| pack.latlon_to_local(la, lo))),
        ];
        let n = scene.trees.len();
        assert!(n > 1000, "{n} trees");
        for (name, o, to) in &others {
            let (mut moved_keys, mut far) = (0, 0.0f64);
            for tr in &scene.trees {
                let p = [tr.p[0] as f64, tr.p[2] as f64];
                let ll = geo.latlon(p);
                let q = to(ll[0], ll[1]);
                far = far.max(q[0].abs().max(q[1].abs()));
                let q = [q[0] as f32 as f64, q[1] as f32 as f64];
                moved_keys += (point_key(q, o) != point_key(p, &geo)) as usize;
            }
            eprintln!("{name}: {moved_keys} of {n} trees take another look key (feet up to {:.1} km off the frame's origin)", far / 1000.0);
            assert!(moved_keys * 50 <= n, "{name}: {moved_keys} of {n}");
        }
    }

    #[test]
    fn font_covers_town_names() {
        for n in [
            "Cefalù",
            "Castel di Tusa",
            "Sant'Ambrogio",
            "Finale",
            "Pollina",
            "Milianni",
            "110",
            "Camping Lo Scoglio",
            "Torre Selichente",
        ] {
            assert!(n.chars().all(|c| c == ' ' || glyph(c).is_some()), "{n}");
        }
        assert_eq!(text_cols("50"), 11);
    }

    /// Whether the ray from `o` along `d` hits any of the triangles (any side).
    pub(crate) fn ray_hits(tris: &[[[f64; 3]; 3]], o: [f64; 3], d: [f64; 3]) -> bool {
        let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let cross = |a: [f64; 3], b: [f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        tris.iter().any(|t| {
            let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
            let p = cross(d, e2);
            let det = dot(e1, p);
            if det.abs() < 1e-12 {
                return false;
            }
            let s = sub(o, t[0]);
            let u = dot(s, p) / det;
            let q = cross(s, e1);
            let v = dot(d, q) / det;
            // (a hair of tolerance: rays through a shared edge count as hitting)
            u >= -1e-6 && v >= -1e-6 && u + v <= 1.0 + 1e-6 && dot(e2, q) / det > 1e-6
        })
    }

    /// The nearest triangle a ray meets: (distance, its normal's dot product with the ray).
    pub(crate) fn ray_first(
        tris: &[[[f64; 3]; 3]],
        o: [f64; 3],
        d: [f64; 3],
    ) -> Option<(f64, f64)> {
        ray_first_i(tris, o, d).map(|h| (h.0, h.1))
    }

    pub(crate) fn ray_first_i(
        tris: &[[[f64; 3]; 3]],
        o: [f64; 3],
        d: [f64; 3],
    ) -> Option<(f64, f64, usize)> {
        let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let cross = |a: [f64; 3], b: [f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let mut best: Option<(f64, f64, usize)> = None;
        for (ti, t) in tris.iter().enumerate() {
            let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
            let p = cross(d, e2);
            let det = dot(e1, p);
            if det.abs() < 1e-12 {
                continue;
            }
            let s = sub(o, t[0]);
            let u = dot(s, p) / det;
            let q = cross(s, e1);
            let v = dot(d, q) / det;
            let r = dot(e2, q) / det;
            if u >= 1e-4 && v >= 1e-4 && u + v <= 1.0 - 1e-4 && r > 1e-6 {
                let n = cross(e1, e2);
                let l = dot(n, n).sqrt().max(1e-12);
                let nd = dot(n, d) / l;
                // (of faces within 1 cm, the outward one: two slices of a long block share a
                // party wall, each slice's turned away from it)
                best = match best {
                    None => Some((r, nd, ti)),
                    Some(b) if r < b.0 - 0.01 => Some((r, nd, ti)),
                    Some(b) if r < b.0 + 0.01 && nd > b.1 => Some((r.min(b.0), nd, ti)),
                    Some(b) => Some(b),
                };
            }
        }
        best
    }

    pub(crate) fn tris_of(b: &MeshBuilder) -> Vec<[[f64; 3]; 3]> {
        b.pos
            .chunks(3)
            .map(|c| [0, 1, 2].map(|j| [crate::meshes::wx(c[j][0]), c[j][1] as f64, crate::meshes::wz(c[j][2])]))
            .collect()
    }

    /// The triangles of a closed solid whose back side is open to a look from outside: a ray
    /// from just behind the face, straight back, meets nothing of the solid (nor the cap
    /// `cap_y` under it, the solid's open bottom in the ground) from three origins 1-2 cm
    /// apart. Returns (centroid, unit normal, area) of each, faces under `min_area` left out.
    pub(crate) fn exposed_backs(
        tris: &[[[f64; 3]; 3]],
        cap_y: Option<f64>,
        min_area: f64,
    ) -> Vec<([f64; 3], [f64; 3], f64)> {
        let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let cross = |a: [f64; 3], b: [f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let mut all = tris.to_vec();
        if let Some(y) = cap_y {
            let (mut x0, mut z0, mut x1, mut z1) = (
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            );
            for v in tris.iter().flatten() {
                (x0, z0, x1, z1) = (x0.min(v[0]), z0.min(v[2]), x1.max(v[0]), z1.max(v[2]));
            }
            let (a, b, c, d) = (
                [x0 - 1.0, y, z0 - 1.0],
                [x1 + 1.0, y, z0 - 1.0],
                [x1 + 1.0, y, z1 + 1.0],
                [x0 - 1.0, y, z1 + 1.0],
            );
            all.push([a, b, c]);
            all.push([a, c, d]);
        }
        let mut out = Vec::new();
        for t in tris {
            let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if l * 0.5 < min_area {
                continue;
            }
            let n = [n[0] / l, n[1] / l, n[2] / l];
            let c = [
                (t[0][0] + t[1][0] + t[2][0]) / 3.0,
                (t[0][1] + t[1][1] + t[2][1]) / 3.0,
                (t[0][2] + t[1][2] + t[2][2]) / 3.0,
            ];
            let o = [
                c[0] - n[0] * 0.003,
                c[1] - n[1] * 0.003,
                c[2] - n[2] * 0.003,
            ];
            let d = [-n[0], -n[1], -n[2]];
            let jit = [
                o,
                [o[0] + 0.013, o[1] + 0.004, o[2] + 0.007],
                [o[0] - 0.011, o[1] - 0.003, o[2] + 0.017],
            ];
            if jit.iter().all(|&o| !ray_hits(&all, o, d)) {
                out.push((c, n, l * 0.5));
            }
        }
        out
    }

    /// Probe: the back faces of the walls near `M7_PROBE` (x, z, r) open to a look from
    /// outside (`exposed_backs`, no ground cap), over 0.3 m2.
    #[test]
    #[ignore]
    fn probe_wall_backs() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else { return };
        let (scene, t) = (&road.scene, &road.terrain);
        let at: Vec<f64> = std::env::var("M7_PROBE").unwrap_or("-68607,-36439,12".into()).split(',').filter_map(|v| v.trim().parse().ok()).collect();
        for (wi, w) in scene.walls.iter().enumerate() {
            if w.pts.len() < 2 || !w.pts.iter().any(|p| dist(*p, [at[0], at[1]]) < at[2]) {
                continue;
            }
            let mut tiles = crate::road_view::Tiles::chunk([-1e9, 1e9, -1e9, 1e9]);
            wall_mesh(
                &mut tiles,
                t,
                w,
                &m7_scene::world::georef(scene),
                &|_, _| 0.0,
                crate::scene::town_look(scene),
            );
            let mut tris = Vec::new();
            for (_, b) in tiles.into_layers() {
                tris.extend(tris_of(&b));
            }
            for (c, n, a) in exposed_backs(&tris, None, 0.3) {
                eprintln!("wall {wi} kind {} face ({:.2}, {:.2}, {:.2}) n ({:.2}, {:.2}, {:.2}) area {a:.2} ground {:.2}", w.kind, c[0], c[1], c[2], n[0], n[1], n[2], t.ground_at(c[0] + 0.3 * n[0], c[2] + 0.3 * n[2]));
            }
        }
    }

    #[test]
    #[ignore]
    fn probe_walls_near() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            return;
        };
        let (scene, t) = (&road.scene, &road.terrain);
        let at: Vec<f64> = std::env::var("M7_PROBE")
            .unwrap_or("-80522,-37239".into())
            .split(',')
            .filter_map(|v| v.trim().parse().ok())
            .collect();
        let r = at.get(2).copied().unwrap_or(40.0);
        for (wi, w) in scene.walls.iter().enumerate() {
            if !w.pts.iter().any(|p| dist(*p, [at[0], at[1]]) < r) {
                continue;
            }
            eprintln!(
                "wall {wi} kind {} thick {:.2} n {}",
                w.kind,
                w.thick,
                w.pts.len()
            );
            for (i, p) in w.pts.iter().enumerate() {
                let n = w.pts.len();
                let (a, b) = (w.pts[i.saturating_sub(1)], w.pts[(i + 1).min(n - 1)]);
                let l = dist(a, b).max(1e-9);
                let nr = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
                let g = |d: f64| t.ground_at(p[0] + d * nr[0], p[1] + d * nr[1]);
                eprintln!("   ({:.1}, {:.1}) foot {:.2} top {:.2} ground -2 {:.2} -1 {:.2} 0 {:.2} +1 {:.2} +2 {:.2}", p[0], p[1], w.foot[i], w.top[i], g(-2.0), g(-1.0), g(0.0), g(1.0), g(2.0));
            }
        }
        for sc in &scene.scenery {
            if sc
                .pts
                .iter()
                .any(|p| dist([p[0], p[2]], [at[0], at[1]]) < r)
            {
                eprintln!(
                    "scenery kind {} half {:.2} height {:.2} pts {:?}",
                    sc.kind, sc.half, sc.height, sc.pts
                );
            }
        }
    }

    /// Roofed buildings show (almost) no back of a face to a look from outside
    /// (`exposed_backs`: an open shell, or a face turned inside out). The eaves fascia of a
    /// sloped gable end once rose to the ridge's height on its high side, a triangle over
    /// 1,755 roofs (10,000 m2) seen from behind as a sliver. Not counted: a back seen only
    /// from under the ground (the face's middle is under the ground outside it, or the ray
    /// leaves the footprint under the ground: the three 9 m2 foundation-skirt faces of long
    /// block 521, near x -10330, seen through the space under its floor and out under the
    /// higher skirt on its uphill end - from nowhere a viewer can be). Left (48 m2 on 64
    /// buildings, none over 2.5 m2): eave undersides of about 1-2 m2 that the probe's rays
    /// slip past. Needs the baked tusa-cefalu scene (skipped without it).
    #[test]
    fn buildings_show_no_backs() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("no tusa-cefalu scene: skipped");
            return;
        };
        let (scene, t) = (&road.scene, &road.terrain);
        let core = Core::of(scene);
        let geo = m7_scene::world::georef(scene);
        // (as the game draws them, `spawn_scenery`, a church porch as a plain monument)
        let monuments = if crate::scene::town_look(scene) {
            Monuments::On
        } else {
            Monuments::Off
        };
        let (mut n, mut area, mut worst) = (0, 0.0, (0.0, 0usize));
        for (k, b) in scene.buildings.iter().enumerate() {
            if b.pts.len() < 3 {
                continue;
            }
            let mut bld = MeshBuilder::new();
            building_mesh(&mut bld, b, core.as_ref(), &geo, t, &|_, _| 0.0, monuments);
            let tris = tris_of(&bld);
            if tris.is_empty() {
                continue;
            }
            let ymin = tris
                .iter()
                .flatten()
                .map(|v| v[1])
                .fold(f64::INFINITY, f64::min);
            // (a face whose middle lies under the ground just outside it is buried; nor is a
            // back seen along a ray that leaves the footprint under the ground: the
            // foundation skirt's, seen from under the floor - the skirt on the far side of a
            // long block on a slope stops higher, block 521)
            let buried = |c: &[f64; 3], n: &[f64; 3]| {
                c[1] <= t.ground_at(c[0] + 0.3 * n[0], c[2] + 0.3 * n[2])
                    || (1..400).map(|j| j as f64 * 0.25).any(|r| {
                        let p = [c[0] - r * n[0], c[2] - r * n[2]];
                        let y = c[1] - r * n[1];
                        !inside_ring(&b.pts, p) && y < t.ground_at(p[0], p[1])
                    })
            };
            let ex: Vec<_> = exposed_backs(&tris, Some(ymin + 0.05), 0.002)
                .into_iter()
                .filter(|(c, n, _)| !buried(c, n))
                .collect();
            if std::env::var("M7_BACKS_DEBUG").is_ok() {
                for e in ex.iter().filter(|e| e.2 > 3.0) {
                    eprintln!("  building {k} roof {} h {:.1} n {} face at ({:.2}, {:.2}, {:.2}) n ({:.2}, {:.2}, {:.2}) area {:.2}", b.roof, b.height, b.pts.len(), e.0[0], e.0[1], e.0[2], e.1[0], e.1[1], e.1[2], e.2);
                }
            }
            if !ex.is_empty() {
                n += 1;
                let a: f64 = ex.iter().map(|e| e.2).sum();
                area += a;
                if a > worst.0 {
                    worst = (a, k);
                }
            }
        }
        eprintln!("{n} of {} buildings with exposed back faces, {area:.1} m2; most {:.2} m2 (building {})", scene.buildings.len(), worst.0, worst.1);
        assert!(
            n < 80 && area < 60.0 && worst.0 < 4.0,
            "buildings show the backs of their faces: {area:.1} m2, building {} {:.2} m2",
            worst.1,
            worst.0
        );
    }

    /// A building in the mid detail is the near one without its shutters: every other triangle
    /// the same, in place and colour. Needs the baked scenes (skipped without them).
    #[test]
    fn a_building_looks_the_same_near_and_mid() {
        for id in [crate::scene::SceneId::TusaCefalu, crate::scene::SceneId::Busa] {
            let Ok(road) = crate::scene::road(id) else {
                eprintln!("no {id:?} scene: skipped");
                continue;
            };
            let _from = crate::meshes::origin_from(crate::road_view::scene_origin(&road));
            let core = Core::of(&road.scene);
            let geo = m7_scene::world::georef(&road.scene);
            let shutter = SHUTTER.map(f32::to_bits);
            let drawn = |b: &Building, low: bool| {
                crate::road_view::with_low(low, || {
                    let mut m = MeshBuilder::new();
                    building_mesh(&mut m, b, core.as_ref(), &geo, &road.terrain, &|_, _| 0.0, Monuments::On);
                    let mut t: Vec<[[u32; 7]; 3]> = m
                        .pos
                        .chunks_exact(3)
                        .zip(m.col.chunks_exact(3))
                        .map(|(p, c)| {
                            [0, 1, 2].map(|j| {
                                [p[j][0], p[j][1], p[j][2], c[j][0], c[j][1], c[j][2], c[j][3]].map(f32::to_bits)
                            })
                        })
                        .filter(|t| t[0][3..] != shutter)
                        .collect();
                    t.sort_unstable();
                    t
                })
            };
            let differ: Vec<usize> = (0..road.scene.buildings.len())
                .filter(|&k| {
                    let b = &road.scene.buildings[k];
                    b.pts.len() >= 3 && drawn(b, false) != drawn(b, true)
                })
                .collect();
            assert!(differ.is_empty(), "{id:?}: {} of {} buildings differ: {:?}", differ.len(), road.scene.buildings.len(), &differ[..differ.len().min(12)]);
        }
    }

    /// Every roofed building as drawn (houses, long blocks cut into fronts of different
    /// height, the raised village core, stations, towers; full and `low` geometry) is closed
    /// to a look from outside: from points inside it, rays in 41 directions (level, 30 and 60
    /// degrees up, straight up) all meet the mesh (a ray that leaves is a line of sight from
    /// outside into the house: see-through), and its foundation skirt reaches at least 0.5 m
    /// under the lowest ground along its walls (a house on a slope shows no gap under its
    /// downhill wall). Needs the baked tusa-cefalu scene (skipped without it).
    #[test]
    fn buildings_are_closed() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("no tusa-cefalu scene: skipped");
            return;
        };
        let _from = crate::meshes::origin_from(crate::road_view::scene_origin(&road));
        let (scene, t) = (&road.scene, &road.terrain);
        let core = Core::of(scene);
        let geo = m7_scene::world::georef(scene);
        // (as the game draws them, `spawn_scenery`, a church porch as a plain monument)
        let monuments = if crate::scene::town_look(scene) {
            Monuments::On
        } else {
            Monuments::Off
        };
        let mut dirs: Vec<[f64; 3]> = Vec::new();
        for (el, n) in [(0.0f64, 16), (30.0, 16), (60.0, 8)] {
            for k in 0..n {
                let a = (k as f64 + 0.37) / n as f64 * std::f64::consts::TAU;
                let (ce, se) = (el.to_radians().cos(), el.to_radians().sin());
                dirs.push([ce * a.cos(), se, ce * a.sin()]);
            }
        }
        dirs.push([0.0, 1.0, 0.0]);
        let (mut checked, mut open, mut shallow, mut inverted) =
            (0usize, Vec::new(), Vec::new(), Vec::new());
        for low in [false, true] {
            crate::road_view::LOW_HERE.with(|c| c.set(low));
            for (k, b) in scene.buildings.iter().enumerate() {
                if b.pts.len() < 3
                    || !matches!(
                        b.roof,
                        roof::FLAT
                            | roof::GABLE
                            | roof::HIP
                            | roof::TOWER
                            | roof::ROCK
                            | roof::KEEP
                            | roof::BASTION
                    )
                {
                    continue;
                }
                let mut bld = MeshBuilder::new();
                building_mesh(&mut bld, b, core.as_ref(), &geo, t, &|_, _| 0.0, monuments);
                let tris = tris_of(&bld);
                if tris.is_empty() {
                    continue;
                }
                checked += 1;
                let ring = if matches!(b.roof, roof::TOWER | roof::ROCK | roof::KEEP | roof::BASTION) {
                    vec![centroid(&b.pts)]
                } else {
                    triangulate(&b.pts)
                        .into_iter()
                        .take(6)
                        .map(|tr| {
                            let p = tr.map(|j| b.pts[j]);
                            [
                                (p[0][0] + p[1][0] + p[2][0]) / 3.0,
                                (p[0][1] + p[1][1] + p[2][1]) / 3.0,
                            ]
                        })
                        .collect()
                };
                // (a ray that leaves, or meets a face turned inward first, counts only if it
                // does so from two origins 1-2 cm away too: a ray from inside grazing a
                // corner or the line where a roof meets a taller neighbour's party wall
                // slips between the two faces numerically)
                let leaves = |o: [f64; 3], d: [f64; 3]| !ray_hits(&tris, o, d);
                // (the face a ray from inside meets first faces outward: else it is culled
                // from outside and the house is see-through there)
                let inward = |o: [f64; 3], d: [f64; 3]| {
                    ray_first(&tris, o, d).is_some_and(|(_, nd)| nd < -0.05)
                };
                let jit = |o: [f64; 3]| {
                    [
                        o,
                        [o[0] + 0.013, o[1] + 0.004, o[2] + 0.007],
                        [o[0] - 0.011, o[1] - 0.003, o[2] + 0.017],
                    ]
                };
                'pts: for c in ring {
                    for y in [b.floor + 0.2, b.floor + 0.5 * b.height] {
                        for d in &dirs {
                            let o = [c[0], y, c[1]];
                            if jit(o).iter().all(|&o| leaves(o, *d)) {
                                open.push((k, low, [c[0], c[1]], *d));
                                break 'pts;
                            }
                            if jit(o).iter().all(|&o| inward(o, *d)) {
                                inverted.push((k, low, [c[0], c[1]], *d));
                                break 'pts;
                            }
                        }
                    }
                }
                if !matches!(b.roof, roof::TOWER | roof::ROCK | roof::KEEP | roof::BASTION) {
                    let ymin = tris
                        .iter()
                        .flatten()
                        .map(|v| v[1])
                        .fold(f64::INFINITY, f64::min);
                    let n = b.pts.len();
                    let mut g = f64::INFINITY;
                    for i in 0..n {
                        let (a, c) = (b.pts[i], b.pts[(i + 1) % n]);
                        let m = (dist(a, c) / 1.0).ceil().max(1.0) as usize;
                        for j in 0..=m {
                            let p = lerp2(a, c, j as f64 / m as f64);
                            g = g.min(t.ground_at(p[0], p[1]));
                        }
                    }
                    if ymin > g - 0.5 {
                        shallow.push((k, low, ymin - g));
                    }
                }
            }
        }
        crate::road_view::LOW_HERE.with(|c| c.set(false));
        eprintln!("{checked} building meshes checked; see-through {}: {:?}; skirt short of 0.5 m under the ground {}: {:?}", open.len(), &open[..open.len().min(8)], shallow.len(), &shallow[..shallow.len().min(8)]);
        assert!(checked > 100, "too few buildings checked");
        eprintln!(
            "faces turned inward first met from inside {}: {:?}",
            inverted.len(),
            &inverted[..inverted.len().min(8)]
        );
        assert!(open.is_empty(), "{} buildings see-through", open.len());
        // (none: concave blocks are cut into separate pieces, `clip_parts`, and a party wall
        // is drawn only above the neighbour across it. Was 2132 before the walls took their
        // sense from the ring and the eaves left the party walls, 59 before the pieces.)
        assert!(
            inverted.is_empty(),
            "{} buildings with a face turned inward",
            inverted.len()
        );
        assert!(
            shallow.is_empty(),
            "{} buildings with a short skirt",
            shallow.len()
        );
    }

    /// Every wall as drawn (retaining, route-face and portal walls, parapets, free walls)
    /// stands in the ground: its faces go down 0.3 m under its foot, and the foot lies at
    /// or under the ground beside either face along its whole length (sampled every metre,
    /// 0.15 m off each face: no slot of sky under a wall), and wherever a wall holds ground
    /// (retaining, railway abutment and terrace walls, the earth 2 m behind 0.5 m or more
    /// over its open side) the drawn earth meets the back of its top within 5 cm and runs
    /// down (or up) to the ground `BACKFILL` m behind without standing over it (no open
    /// slot between the wall's back and the earth, seen from the road over the wall).
    /// Free walls, parapets and headwalls hold no ground. Needs the baked tusa-cefalu scene
    /// (skipped without it).
    #[test]
    fn walls_stand_in_the_ground() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("no tusa-cefalu scene: skipped");
            return;
        };
        let _from = crate::meshes::origin_from(crate::road_view::scene_origin(&road));
        let (scene, t) = (&road.scene, &road.terrain);
        let (mut n, mut gap_under, mut slot, mut lifted, mut held) =
            (0usize, Vec::new(), Vec::new(), Vec::new(), 0usize);
        let (mut paved_behind, mut strip_vertices, mut on_paving) = (0usize, 0usize, Vec::new());
        let pav = Paving::new(scene, &|_| true);
        for (wi, w) in scene.walls.iter().enumerate() {
            if matches!(w.kind, wall::KERB | wall::BORE) || w.pts.len() < 2 {
                continue;
            }
            let h = 0.5 * w.thick;
            // (free-standing kinds - free walls, parapets, headwalls - hold no ground: closed
            // solids, both faces, coping and end faces, `wall_mesh`)
            let bf = t.backfill(wi);
            if let Some(bf) = bf {
                // (no strip vertex over paving: each nudged 5 cm into the strip)
                for i in 0..w.pts.len() - 1 {
                    for &qd in bf.quads(i) {
                        let c = [
                            0.25 * (qd[0].0[0] + qd[1].0[0] + qd[2].0[0] + qd[3].0[0]),
                            0.25 * (qd[0].0[1] + qd[1].0[1] + qd[2].0[1] + qd[3].0[1]),
                        ];
                        for (v, y) in qd {
                            let l = dist(v, c);
                            let e = if l > 1e-9 {
                                [
                                    v[0] + 0.05 * (c[0] - v[0]) / l,
                                    v[1] + 0.05 * (c[1] - v[1]) / l,
                                ]
                            } else {
                                v
                            };
                            strip_vertices += 1;
                            // (a deck counts as paving within 3 m of the wall's top, as
                            // `backfill` finds the room: the strip's far edge on steep
                            // ground under a deck stands higher than the top)
                            let (a, b) = (w.pts[i], w.pts[i + 1]);
                            let d = [b[0] - a[0], b[1] - a[1]];
                            let f = (((e[0] - a[0]) * d[0] + (e[1] - a[1]) * d[1])
                                / (d[0] * d[0] + d[1] * d[1]).max(1e-12))
                            .clamp(0.0, 1.0);
                            let top = w.top[i] + f * (w.top[i + 1] - w.top[i]);
                            if pav.at(t, e[0], e[1], top, ROUGHNESS) {
                                on_paving.push((wi, w.kind, v, y));
                            }
                        }
                    }
                }
            }
            for i in 0..w.pts.len() - 1 {
                let (a, b) = (w.pts[i], w.pts[i + 1]);
                let l = dist(a, b);
                if l < 1e-6 {
                    continue;
                }
                let nrm = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
                let m = l.ceil().max(1.0) as usize;
                for j in 0..=m {
                    let f = j as f64 / m as f64;
                    let p = lerp2(a, b, f);
                    let (foot, top) = (
                        w.foot[i] + f * (w.foot[i + 1] - w.foot[i]),
                        w.top[i] + f * (w.top[i + 1] - w.top[i]),
                    );
                    if top - foot < 0.05 {
                        continue;
                    }
                    n += 1;
                    // (the level each face stands on: the ground, a road's formation or a deck)
                    let g = [-1.0, 1.0].map(|sd: f64| {
                        use m7_physics::Terrain;
                        let q = [
                            p[0] + sd * (h + 0.15) * nrm[0],
                            p[1] + sd * (h + 0.15) * nrm[1],
                        ];
                        t.height_near(q[0], q[1], foot + 0.3)
                    });
                    let low = g[0].min(g[1]);
                    let (ba, bb) = wall_bottom(t, w, i);
                    let bottom = ba + f * (bb - ba);
                    // (the faces 0.3 m into the ground beside them; ground more than
                    // `WALL_SINK` under the foot is a drop the wall stands at, e.g. a deck's edge)
                    if bottom > low - 0.3 + 0.02 && low > foot - WALL_SINK {
                        gap_under.push((wi, w.kind, [p[0], p[1]], bottom - (low - 0.3)));
                    }
                    if let Some(bf) = bf {
                        // (a point where the wall holds ground: the earth 2 m behind on its
                        // high side stands 0.5 m or more over the level at its open face)
                        let sd = bf.segs[i].0;
                        if holds_at(t, w, i, f, sd, ROUGHNESS) {
                            held += 1;
                            // (paving within `MIN_ROOM` behind the back face: no strip, the
                            // wall's back face stands against the paving)
                            if bf.room_at(i, f) < MIN_ROOM {
                                paved_behind += 1;
                                continue;
                            }
                            // The drawn earth at the back face: the strip's inner edge (the
                            // wall's top), if the segment has its strip there.
                            let outer = if bf.segs[i].1 {
                                bf.outer_at(t, w, i, f, ROUGHNESS)
                            } else {
                                None
                            };
                            let inner = if outer.is_some() {
                                w.top[i] + f * (w.top[i + 1] - w.top[i])
                            } else {
                                f64::NEG_INFINITY
                            };
                            if (inner - top).abs() > 0.05 {
                                slot.push((wi, w.kind, [p[0], p[1]], top - inner));
                            }
                            // The strip's outer edge on the ground (not over it: a slot under it).
                            if let Some((q, y)) = outer {
                                let gq = t.ground_at(q[0], q[1]);
                                if y > gq + 0.15 {
                                    lifted.push((wi, w.kind, [p[0], p[1]], y - gq));
                                }
                            }
                        }
                    }
                }
            }
        }
        let worst = |v: &mut Vec<(usize, u8, [f64; 2], f64)>| {
            v.sort_by(|x, y| y.3.total_cmp(&x.3));
            v.iter()
                .take(8)
                .map(|e| {
                    format!(
                        "wall {} kind {} ({:.1},{:.1}) {:.2} m",
                        e.0, e.1, e.2[0], e.2[1], e.3
                    )
                })
                .collect::<Vec<_>>()
        };
        for k in 0..8u8 {
            eprintln!(
                "kind {k}: under {} slot {} lifted {}",
                gap_under.iter().filter(|e| e.1 == k).count(),
                slot.iter().filter(|e| e.1 == k).count(),
                lifted.iter().filter(|e| e.1 == k).count()
            );
        }
        eprintln!(
            "{n} wall points, {held} holding ground; foot over the ground beside it at {}: {:?}; earth short of the top at {}: {:?}; earth strip over the ground behind at {}: {:?}",
            gap_under.len(),
            worst(&mut gap_under),
            slot.len(),
            worst(&mut slot),
            lifted.len(),
            worst(&mut lifted)
        );
        on_paving.sort_by(|x, y| x.0.cmp(&y.0));
        eprintln!(
            "{paved_behind} held points with paving within {MIN_ROOM} m behind (no strip); {strip_vertices} strip vertices, {} over paving: {:?}",
            on_paving.len(),
            on_paving.iter().take(8).map(|e| format!("wall {} kind {} ({:.1},{:.1}) y {:.2}", e.0, e.1, e.2[0], e.2[1], e.3)).collect::<Vec<_>>()
        );
        assert!(n > 1000 && held > 1000, "too few wall points");
        // (the strip ends at the edge of paving behind the wall: road79_00005_chase's strip
        // floated over the street behind its wall)
        assert!(
            on_paving.is_empty(),
            "{} earth strip vertices over paving",
            on_paving.len()
        );
        assert!(
            gap_under.is_empty(),
            "{} wall points stand over the ground",
            gap_under.len()
        );
        // (the retained ground meets the back of the wall's top within 5 cm: was about 10 k
        // points of 369 walls more than 0.6 m under it, 2 m behind)
        assert!(
            slot.is_empty(),
            "{} wall points with the earth short of the top",
            slot.len()
        );
        // (one point known: in Cefalù at (-85619.9, -37626.5), where the strip's edge runs
        // 0.29 m over a step in the ground between two of its nodes)
        assert!(
            lifted.len() <= 1 && lifted.iter().all(|e| e.3 < 0.3 && (e.2[0] + 85619.9).hypot(e.2[1] + 37626.5) < 1.0),
            "{} wall points with the earth strip over the ground behind",
            lifted.len()
        );
    }

    #[test]
    fn triangulates_concave_rings() {
        // An L-shaped footprint (counter-clockwise from above: +X towards -Z).
        let l = vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, -4.0],
            [4.0, -4.0],
            [4.0, -10.0],
            [0.0, -10.0],
        ];
        assert!(area2(&l) > 0.0);
        let tris = triangulate(&l);
        assert_eq!(tris.len(), 4);
        let a: f64 = tris
            .iter()
            .map(|t| 0.5 * orient(l[t[0]], l[t[1]], l[t[2]]))
            .sum();
        assert!((a - 64.0).abs() < 1e-9, "area {a}");
        // Clip at x <= 5 and grow by 1 m.
        let c = clip(&l, [1.0, 0.0, -5.0]);
        assert!((0.5 * area2(&c) - 44.0).abs() < 1e-9, "{}", 0.5 * area2(&c));
        let sq = vec![[0.0, 0.0], [2.0, 0.0], [2.0, -2.0], [0.0, -2.0]];
        let o = offset(&sq, 1.0);
        assert!((0.5 * area2(&o) - 16.0).abs() < 1e-9);
    }

    /// The core keeps only the stretch of the railway near it, and every house within its
    /// reach is on the same side of that stretch as of the whole line.
    #[test]
    fn the_cores_stretch_of_railway_decides_as_the_whole_line() {
        let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
            eprintln!("tusa-cefalu not baked: skipped");
            return;
        };
        let near = Core::of(&road.scene).expect("the coast road has its core");
        let whole = road.scene.railway.iter().map(|l| l.pts.iter().map(|p| [p[0], p[2]]).collect::<Vec<P2>>()).find(|l| near.rail.iter().all(|q| l.contains(q))).expect("the line the core's stretch is of");
        assert!(near.rail.len() >= 2 && near.rail.len() < whole.len(), "{} of {} points", near.rail.len(), whole.len());
        let all = Core { at: near.at, keep: near.keep, rail: whole };
        let (mut n, mut on) = (0, 0);
        for b in road.scene.buildings.iter().filter(|b| b.pts.len() >= 3) {
            let c = centroid(&b.pts);
            if dist(c, near.at) <= CORE_REACH {
                assert_eq!(near.headland(c), all.headland(c), "house at {c:?}");
                n += 1;
                on += all.headland(c) as usize;
            }
        }
        assert!(n > 200 && on > 10, "{n} houses, {on} on the headland");
    }
}

// The earth behind walls that hold ground (`Paving`, `Backfill`, `backfill`, `holds_at`):
// one definition in `m7_scene::backfill`, drawn here and felt by the physics.
#[cfg(test)]
pub(crate) use m7_scene::backfill::{holds_at, Paving, MIN_ROOM, ROUGHNESS};

/// The earth's colour.
const EARTH: [f32; 4] = [0.55, 0.50, 0.41, 1.0];

/// The shade of the earth behind segment `i` of a wall (drawn from the ground set,
/// `road_view::ground_set`), seeded by `key`, the wall's `wall_key` (its first point's
/// place on the earth).
pub(crate) fn earth_colour(key: i64, i: usize) -> [f32; 4] {
    shade(EARTH, 0.95 + 0.08 * hash(i as i64, key))
}

/// The earth behind a wall that holds ground, on its high side (see `backfill`): a strip
/// from the wall's top at its back face down (or up) to the drawn ground `BACKFILL` m
/// behind (or at the edge of paving closer behind), over the terrain mesh (pulled down to
/// the foot within `road_view::WALL_REACH` where `wall_pulls_terrain`), so no slot opens
/// between the wall's top and the earth (seen over the wall from the road: its back face
/// or nothing) and the earth reads as filled up to the coping. Two triangles per wall
/// segment over 0.3 m tall (more where the ground bends or paving lies behind). The strip
/// is the scene's (`SceneTerrain::backfill`, wall `wi`): the ground set's `Part::Fill`
/// triangles, the ground the physics feels there, drawn from the set's chunk
/// (`road_view::ground_set`) the same on every geometry setting; here only the faces that
/// close its ends (the picture's own).
pub(crate) fn wall_backfill(tiles: &mut Tiles, t: &SceneTerrain, wi: usize, w: &Wall) {
    let Some(bf) = t.backfill(wi) else {
        return;
    };
    // (the strip's ends, where it does not run on into the next piece, are closed by a face
    // down from its edge into the ground: where the earth falls away behind a tall wall,
    // e.g. a railway abutment, the strip's underside showed past the wall's end, survey
    // shot deck93_undera)
    let all: Vec<(usize, [(P2, f64); 4])> = (0..w.pts.len() - 1)
        .flat_map(|i| bf.quads(i).iter().map(move |&q| (i, q)))
        .collect();
    let same = |a: (P2, f64), b: (P2, f64)| dist(a.0, b.0) < 1e-6 && (a.1 - b.1).abs() < 1e-6;
    for (j, (i, q)) in all.iter().enumerate() {
        let start = j == 0 || !(same(all[j - 1].1[1], q[0]) && same(all[j - 1].1[2], q[3]));
        let end = j + 1 == all.len() || !(same(all[j + 1].1[0], q[1]) && same(all[j + 1].1[3], q[2]));
        for (on, (a, b), other) in [(start, (q[0], q[3]), (q[1], q[2])), (end, (q[1], q[2]), (q[0], q[3]))] {
            let g = |p: P2| t.ground_at(p[0], p[1]) - 0.3;
            // (at the wall the ground is drawn pulled down to its foot, `road_view::terrain_y`)
            let along = (dist(a.0, w.pts[*i]) / dist(w.pts[*i], w.pts[*i + 1]).max(1e-9)).min(1.0);
            let foot = w.foot[*i] + along * (w.foot[*i + 1] - w.foot[*i]) - 0.3;
            let at_wall = g(a.0).min(foot);
            // (none for a low step)
            if !on || dist(a.0, b.0) < 1e-6 || a.1 < at_wall + 0.8 {
                continue;
            }
            let (ga, gb) = (at_wall, g(b.0).min(b.1 - 0.3));
            let inside = v3(
                0.5 * (other.0 .0[0] + other.1 .0[0]),
                0.5 * (a.1 + b.1) - 0.5,
                0.5 * (other.0 .0[1] + other.1 .0[1]),
            );
            let bld = tiles.at(w.pts[*i][0], w.pts[*i][1], LAYER_WALLS);
            bld.colour = shade(EARTH, 0.9);
            bld.quad(
                v3(a.0[0], a.1, a.0[1]),
                v3(b.0[0], b.1, b.0[1]),
                v3(b.0[0], gb, b.0[1]),
                v3(a.0[0], ga, a.0[1]),
                Some(inside),
            );
        }
    }
}
