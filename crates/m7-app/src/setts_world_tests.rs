//! Stone setts in the world scene, from the bricks' own records (`M7_WORLD`, a folder or a
//! zip of them; skipped without one): what a record has in stone is felt as stone and drawn
//! with the setts' pattern, at the same place of the same paving.

use crate::controls::shaping::RawInput;
use crate::feel::Feel;
use crate::place::Detail;
use crate::quality::Preset;
use crate::road_view::LAYER_SETTS;
use crate::world_bake::CHUNK_LEVEL;
use crate::world_bricks::{Bricks, BRICK_LEVEL};
use bevy::mesh::{Mesh, VertexAttributeValues};
use m7_scene::format::surf;
use m7_scene::s2cell::Cell;
use m7_scene::setts::TILE;

use m7_scene::SceneTerrain;
use std::collections::{BTreeMap, HashMap};

/// The regions of the tests' folder of bricks, if there is one.
fn regions() -> Option<(std::path::PathBuf, Vec<Bricks>)> {
    let Some(at) = std::env::var_os("M7_WORLD") else {
        eprintln!("*** SKIPPED: no bricks (M7_WORLD) ***");
        return None;
    };
    // (`M7_WORLD` holds the format's folder)
    let at = std::path::PathBuf::from(at);
    let v11 = at.join("v11");
    let root = if v11.is_dir() { v11 } else { at };
    let all = Bricks::regions_uncached(&root).unwrap();
    Some((root, all))
}

/// How far apart two places of the setts' pattern are [m], the pattern's whole tiles off.
fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    (0..2).map(|i| ((a[i] - b[i] + 0.5 * TILE[i]).rem_euclid(TILE[i]) - 0.5 * TILE[i]).abs()).fold(0.0, f64::max)
}

/// Triangles as drawn, those laid in setts or all: corners (world) and their places on the paving [m],
/// found by the 4 m squares they touch.
#[derive(Default)]
pub(crate) struct Drawn(HashMap<(i32, i32), Vec<[([f64; 3], [f64; 2]); 3]>>);

impl Drawn {
    fn square(v: f64) -> i32 {
        (v / 4.0).floor() as i32
    }

    /// Takes a mesh of the setts' group, standing at `at`. It must carry the pattern.
    fn add(&mut self, m: &Mesh, at: [f64; 3]) {
        let Some(VertexAttributeValues::Float32x2(uv)) = m.attribute(Mesh::ATTRIBUTE_UV_0) else {
            panic!("a mesh of setts without the pattern's coordinates, at {at:?}");
        };
        self.take(m, at, uv);
    }

    /// Takes any mesh, standing at `at`.
    pub(crate) fn add_plain(&mut self, m: &Mesh, at: [f64; 3]) {
        self.take(m, at, &vec![[0.0; 2]; m.count_vertices()]);
    }

    fn take(&mut self, m: &Mesh, at: [f64; 3], uv: &[[f32; 2]]) {
        let pos = m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
        assert_eq!(uv.len(), pos.len());
        for k in 0..pos.len() / 3 {
            let t: [([f64; 3], [f64; 2]); 3] = std::array::from_fn(|c| {
                let (p, u) = (pos[3 * k + c], uv[3 * k + c]);
                ([p[0] as f64 + at[0], p[1] as f64, p[2] as f64 + at[2]], [u[0] as f64 * TILE[0], u[1] as f64 * TILE[1]])
            });
            let span = |i: usize| {
                let v = t.map(|c| c.0[i]);
                Self::square(v[0].min(v[1]).min(v[2]))..=Self::square(v[0].max(v[1]).max(v[2]))
            };
            for i in span(0) {
                for j in span(2) {
                    self.0.entry((i, j)).or_default().push(t);
                }
            }
        }
    }

    /// The places on the paving of the setts drawn at (x, z), within `m` of height `y`, each with the middle
    /// of its triangle.
    pub(crate) fn at(&self, x: f64, z: f64, y: f64, m: f64) -> Vec<([f64; 2], [f64; 3])> {
        let near = self.0.get(&(Self::square(x), Self::square(z))).map_or(&[][..], |v| v);
        let hit = |t: &[([f64; 3], [f64; 2]); 3]| {
            let [a, b, c] = t.map(|c| c.0);
            let det = (b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2]);
            if det.abs() < 1e-9 {
                return None;
            }
            let u = ((x - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (z - a[2])) / det;
            let v = ((b[0] - a[0]) * (z - a[2]) - (x - a[0]) * (b[2] - a[2])) / det;
            // (a millimetre or so past an edge: the corners are rounded)
            if u < -2e-3 || v < -2e-3 || u + v > 1.002 {
                return None;
            }
            let mix = |a: f64, b: f64, c: f64| a + u * (b - a) + v * (c - a);
            ((mix(a[1], b[1], c[1]) - y).abs() < m).then(|| (std::array::from_fn(|i| mix(t[0].1[i], t[1].1[i], t[2].1[i])), std::array::from_fn(|i| (a[i] + b[i] + c[i]) / 3.0)))
        };
        near.iter().filter_map(hit).collect()
    }
}

/// No place has rules of its own: with every name in the map another one, each brick is joined and looks as before,
/// but for the names themselves.
#[cfg(unix)]
#[test]
fn a_brick_is_the_same_whatever_its_places_are_called() {
    use m7_osm_format::{Brick, Kind, Object};
    let Some((root, regions)) = regions() else { return };
    if !crate::world_folders::are_at(&root) {
        eprintln!("*** SKIPPED: no bricks of two folders in M7_WORLD ***");
        return;
    }
    let files = [11, 9].into_iter().flat_map(|l| std::fs::read_dir(root.join(format!("{}/{l}", m7_osm_format::FOLDER))).unwrap());
    let mut objects: Vec<Object> = files.map(|f| Object::from_bytes(&std::fs::read(f.unwrap().path()).unwrap()).unwrap()).collect();
    let mut maps: Vec<Option<Brick>> = objects.iter().map(|o| (o.kind == Kind::Map).then(|| Brick::read(o).unwrap())).collect();
    // (another name that sorts as the old one does: the signs' numbers follow the names' order)
    let known = maps.iter().flatten().flat_map(|m| m.texts.iter().chain(m.places.iter().map(|p| &p.name))).cloned();
    let known: Vec<String> = known.collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    let other = |n: &mut String| *n = if n.is_empty() { String::new() } else { format!("{:05}", known.binary_search(n).unwrap()) };
    for (o, m) in objects.iter_mut().zip(&mut maps) {
        if let Some(mut m) = m.take() {
            m.texts.iter_mut().chain(m.places.iter_mut().map(|p| &mut p.name)).for_each(other);
            *o = m.object(Kind::Map, o.cell);
        }
    }
    let to = crate::world_bricks::tests::scratch("other-names");
    std::fs::create_dir_all(&to).unwrap();
    m7_osm_format::write(objects, &to).unwrap();
    std::os::unix::fs::symlink(std::fs::canonicalize(root.join(m7_open_format::FOLDER)).unwrap(), to.join(m7_open_format::FOLDER)).unwrap();
    let renamed = Bricks::regions_uncached(&to).unwrap();
    assert_eq!(regions.len(), renamed.len());
    // What a brick is made of, its names left out, and the names on its signs.
    let made = |b: &Bricks, c: Cell| {
        let full = b.full(c).unwrap();
        let (s, look) = (&full.scene, &full.look);
        let (mut roads, mut structures) = (s.roads.clone(), s.structures.clone());
        roads.iter_mut().for_each(|r| r.name.clear());
        structures.iter_mut().for_each(|g| g.name.clear());
        let things = (s.buildings.clone(), s.walls.clone(), s.trees.clone(), s.props.clone());
        let look_of = (look.buildings.clone(), look.trees.clone(), look.porches.clone(), look.core.clone());
        ((roads, structures), things, look_of, format!("{:?}", full.parked), look.places.clone())
    };
    let (mut bricks, mut signs, mut wrong) = (0, 0, Vec::new());
    for (b, r) in regions.iter().zip(&renamed) {
        for c in b.brick_cells().into_iter().filter_map(Cell::from_id) {
            let (x, y) = (made(b, c), made(r, c));
            let same = [x.0 == y.0, x.1 == y.1, x.2 == y.2, x.3 == y.3];
            for (what, _) in ["roads", "houses and what stands about", "look", "parked cars"].iter().zip(same).filter(|w| !w.1) {
                wrong.push(format!("{}: other {what}", c.token()));
            }
            assert_eq!(x.4.len(), y.4.len());
            signs += x.4.iter().zip(&y.4).filter(|(p, q)| p.1 != q.1).count();
            bricks += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&to);
    println!("{bricks} bricks, {signs} names on signs changed");
    assert!(bricks > 0 && signs > 0 && wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The roads that pass over the place `p` on the floor of road `ri`'s tunnel (a metre and more up: less is one surface,
/// at a mouth) and are drawn, or carry a car, more than 5 cm off their own line (`OVERLAP_DY` where they meet
/// another road): each with its height over the floor and how far under that it is.
fn sunk(t: &SceneTerrain, roads: &[m7_scene::format::Road], ri: usize, p: [f64; 3]) -> Vec<(usize, f64, f64)> {
    let own = |k: usize| {
        let (s, d, _) = t.nearest_on(k, p[0], p[2])?;
        let q = t.road_point(k, s, d).0;
        let at = roads[k].samples.iter().find(|x| x.s >= s)?;
        let hw = at.hw[usize::from(d > 0.0)];
        // (at the place itself, between two of the road's points)
        let s = s + (p[0] - q[0]) * at.n[1] - (p[2] - q[1]) * at.n[0];
        let y = t.design_y(k, s, d);
        let here = (q[0] - p[0]).hypot(q[1] - p[2]) < 0.6 && d.abs() <= hw && y > p[1] + 1.0;
        let drawn = crate::road_view::road_y(t, k, s, d, p[0], p[2]);
        // (where it meets another road the ground is the junction's, one surface with both up to `OVERLAP_DY`)
        let alone = t.patch_level(p[0], p[2]).is_none() && t.owner_road(p[0], p[2]) == Some(k);
        let most = if alone { 0.05 } else { m7_scene::terrain::OVERLAP_DY };
        (here && (drawn - y).abs() > most).then_some((k, y - p[1], y - drawn))
    };
    (0..roads.len()).filter(|k| *k != ri).filter_map(own).collect()
}

/// The floors of one brick's tunnels: how many there are, how many places on them were asked, those with no floor,
/// by tunnel, and those where a road over the tunnel is off its own surface.
#[derive(Default)]
struct Floors {
    bores: usize,
    asked: usize,
    open: BTreeMap<String, Vec<String>>,
    off: BTreeMap<String, Vec<String>>,
    /// Each tunnel by its middle [m], and how high it is.
    high: Vec<([i64; 2], f64)>,
}

fn floors(b: &Bricks, brick: Cell) -> Floors {
    let f = &b.frame;
    let mut out = Floors::default();
    let full = b.full(brick).unwrap();
    let t = SceneTerrain::new(&full.scene);
    // (a place on a floor, its tunnel, and how far it is from the mouths and the middle)
    type Ask = ([f64; 3], String, [f64; 3]);
    let mut ask: BTreeMap<Cell, Vec<Ask>> = BTreeMap::new();
    for g in full.scene.structures.iter().filter(|g| g.kind == m7_scene::format::StructKind::Tunnel) {
        let r = &full.scene.roads[g.road as usize];
        let of = format!("{} {} ({:?}, ways {:?})", brick.token(), r.name, r.kind, r.osm);
        let before = out.asked;
        let middle = r.samples.iter().min_by(|a, b| (a.s - 0.5 * (g.s[0] + g.s[1])).abs().total_cmp(&(b.s - 0.5 * (g.s[0] + g.s[1])).abs())).unwrap();
        out.high.push((middle.p.map(|v| v.round() as i64), g.height));
        for q in r.samples.iter().filter(|q| q.s > g.s[0] + 0.5 && q.s < g.s[1] - 0.5).step_by(4) {
            for d in [0.1 - g.half[0], -q.hw[0], 0.0, q.hw[1], g.half[1] - 0.1] {
                let p = [q.p[0] + d * q.n[0], q.p[1] + d * q.n[1]];
                if f.cell(p[0], p[1], BRICK_LEVEL) == brick {
                    let at = [p[0], t.design_y(g.road as usize, q.s, d), p[1]];
                    for (k, over, under) in sunk(&t, &full.scene.roads, g.road as usize, at) {
                        let o = &full.scene.roads[k];
                        let ll = m7_scene::s2cell::latlon_of_xyz(f.xyz(p[0], p[1]));
                        out.off.entry(format!("{of} under {} {:?} {:?}", o.name, o.kind, o.osm)).or_default().push(format!("{:.6}, {:.6} ({:.1}, {:.1}, {:.1}): {over:.2} m over the floor, a car {under:.2} m under its surface", ll[0], ll[1], p[0], at[1], p[1]));
                    }
                    ask.entry(f.cell(p[0], p[1], CHUNK_LEVEL)).or_default().push((at, of.clone(), [q.s - g.s[0], g.s[1] - q.s, d]));
                    out.asked += 1;
                }
            }
        }
        out.bores += usize::from(out.asked > before);
    }
    let mut drawn: BTreeMap<Cell, Drawn> = BTreeMap::new();
    for (c, points) in ask {
        let round: Vec<Cell> = std::iter::once(c).chain(c.neighbours().into_iter().flatten()).filter(|c| b.brick_cells().contains(&c.parent(BRICK_LEVEL).id())).collect();
        for c in &round {
            drawn.entry(*c).or_insert_with(|| {
                let (_, _, at, cut) = crate::world_view::cut_read(b, *c, crate::world_bake::build_origin(f, *c), true, (Preset::High, 0));
                let mut seen = Drawn::default();
                cut.unwrap().iter().filter(|m| m.0.detail == Detail::Near).for_each(|m| seen.add_plain(&m.2, at));
                seen
            });
        }
        let seen = |p: [f64; 3], m: f64| round.iter().flat_map(|c| drawn[c].at(p[0], p[2], p[1], m)).collect::<Vec<_>>();
        for (p, of, [from, to, d]) in points {
            if seen(p, 0.25).is_empty() {
                // (what is drawn there, and what a car stands on, over the floor)
                let there: Vec<String> = seen(p, 60.0).iter().map(|h| format!("{:.2}", h.1[1] - p[1])).collect();
                let stands = t.level_height_bare(p[0], p[2], p[1] + 0.3) - p[1];
                let place = format!("({:.1}, {:.1}) {from:.0} and {to:.0} m from its mouths, {d:.1} m across: drawn {there:?}, a car stands at {stands:.2}", p[0], p[2]);
                out.open.entry(of).or_default().push(place);
            }
        }
    }
    out
}

/// The floor of every tunnel is drawn from wall to wall: every 4 m, in the middle, on the paving's edge
/// and a hand's breadth from the lining, the near pictures have a triangle at the floor's height. A road over a
/// tunnel keeps its own surface there, for the eye and the wheels, and a tunnel is as high in every brick.
#[test]
fn every_tunnels_floor_reaches_its_lining() {
    let Some((root, regions)) = regions() else { return };
    if !crate::world_folders::are_at(&root) {
        // (bricks of format v11 hold their floors as they were made: 7 of their 18 tunnels have one that stops short)
        eprintln!("*** SKIPPED: no bricks of two folders in M7_WORLD ***");
        return;
    }
    // (a few bricks at a time: each draws its own chunks, once)
    let bricks: Vec<(&Bricks, Cell)> = regions.iter().flat_map(|b| b.brick_cells().into_iter().filter_map(Cell::from_id).map(move |c| (b, c))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let all: Vec<Floors> = std::thread::scope(|sc| {
        let work = || std::iter::from_fn(|| bricks.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).map(|(b, c)| floors(b, *c)).collect::<Vec<_>>();
        let hands: Vec<_> = (0..4).map(|_| sc.spawn(work)).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let (bores, asked) = all.iter().fold((0, 0), |n, f| (n.0 + f.bores, n.1 + f.asked));
    let mut high = BTreeMap::<[i64; 2], Vec<f64>>::new();
    all.iter().flat_map(|f| &f.high).for_each(|(at, h)| high.entry(*at).or_default().push(*h));
    let steps: Vec<_> = high.iter().filter(|(_, h)| h.iter().any(|v| (v - h[0]).abs() > 0.01)).collect();
    println!("{} tunnels known to more than one brick", high.values().filter(|h| h.len() > 1).count());
    let (open, off): (Vec<_>, Vec<_>) = all.into_iter().map(|f| (f.open, f.off)).unzip();
    let [open, off] = [open, off].map(|all| all.into_iter().flatten().collect::<BTreeMap<String, Vec<String>>>());
    println!("{bores} tunnels, {asked} places on their floors, {} tunnels with an open floor:", open.len());
    open.iter().for_each(|(of, at)| println!("  {of}: {} places, {}", at.len(), at[..at.len().min(6)].join("\n    ")));
    off.iter().for_each(|(of, at)| println!("  OFF {of}: {} places, {}", at.len(), at[..at.len().min(3)].join("\n    ")));
    assert!(steps.is_empty(), "tunnels with another height in the next brick: {steps:?}");
    assert!(bores > 0 && open.is_empty() && off.is_empty(), "{} tunnels with an open floor, {} roads over one off their own surface", open.len(), off.len());
}

/// A main road's verge that lies on the paving of a stone street beside it is drawn as that street: its setts, at their
/// place on it.
#[test]
fn a_verge_on_a_stone_street_is_drawn_in_its_setts() {
    use crate::road_view::{self, Tiles};
    let t = m7_scene::geo::Tangent::new(38.0, 14.2);
    let (area, _, _) = crate::world_bricks::tests::made_up_area(t, [0.0, 0.0], 600.0, false, ([0.0, 0.0], [1.0, 0.0], 200.0));
    let mut s = m7_scene::Scene::clone(&area.scene);
    s.roads[0].samples.iter_mut().for_each(|q| (q.hw, q.kerb, q.verge) = ([2.3; 2], [0.0; 2], 0.9));
    // (its paving begins 0.2 m past the main road's edge)
    let mut street = s.roads[0].clone();
    street.kind = m7_scene::format::RoadKind::Street;
    street.samples.iter_mut().for_each(|q| (q.p[1], q.hw, q.surf, q.flags) = (q.p[1] + 4.1, [1.6; 2], surf::STONE, m7_scene::format::flags::NO_CENTRE | m7_scene::format::flags::NO_EDGE));
    s.roads.push(street);
    let terrain = std::sync::Arc::new(SceneTerrain::new(&s));
    let road = crate::scene::RoadScene { scene: s.into(), terrain, path: Default::default(), file: Default::default() };
    let sh = road_view::shared(&road.terrain, &road.scene);
    let mut drawn = Drawn::default();
    for (_, m) in road_view::chunk_tiles(&road, &sh, (0, 0), Tiles::chunk([0.0, 100.0, 0.0, 100.0])).into_layers().filter(|((_, _, l), _)| *l == LAYER_SETTS) {
        drawn.add(&m.build(), [0.0; 3]);
    }
    let t = &road.terrain;
    for k in 0..30 {
        let (x, z) = (10.3 + 2.1 * k as f64, 2.9);
        assert_eq!(t.owner_road(x, z), Some(0));
        let y = t.height_at(x, z);
        let place = t.sett_place(x, z, y + 0.3).expect("the tyres feel the street");
        let here = drawn.at(x, z, y, 0.1);
        assert!(here.iter().any(|q| apart(q.0, place) < 0.03), "({x:.1}, {z}): {place:.2?}, drawn {here:.2?}");
    }
}

/// Every stone street of the bricks is drawn with the setts' pattern. From the records:
/// each sample of a road laid in stone, over the length of road it stands for, at its middle
/// and half way to either edge. Where the brick's terrain has stone at such a point, the
/// pictures the game draws there, near and mid (`world_view::cut_read`) and the whole chunk
/// (`world_view::whole_read`), have a triangle of setts (inside a junction, whose paving
/// is drawn in cells, but for a few points where the stone ends), and its pattern is at the
/// place on the paving that the terrain gives the tyres. The mid pictures come in two sizes,
/// quarters of a chunk and its bricks: each has them all. $M7_TILES: these bricks alone (tokens, a comma between them).
#[test]
#[ignore = "every stone street of the bricks in $M7_WORLD, or of $M7_TILES among them; minutes"]
fn every_stone_street_is_drawn_with_the_pattern() {
    let Some((_, regions)) = regions() else { return };
    let only = std::env::var("M7_TILES").ok();
    /// The mid pictures among the four kinds.
    const MID: [usize; 2] = [1, 2];
    let mut wrong: Vec<String> = Vec::new();
    let (mut stone, mut stone_felt) = (0.0f64, 0.0f64);
    for b in &regions {
        let f = &b.frame;
        let mut bricks: Vec<Cell> = b.brick_cells().into_iter().filter_map(Cell::from_id).collect();
        bricks.sort();
        bricks.retain(|c| only.as_ref().is_none_or(|o| o.split(',').any(|t| t == c.token())));
        if bricks.is_empty() {
            continue;
        }
        // Metres of stone street: in the records; felt as stone at the middle; drawn so there.
        let (mut metres, mut felt, mut drawn) = (0.0f64, 0.0f64, 0.0f64);
        let (mut edges, mut other) = ([0usize; 4], [0usize; 4]);
        let mut off_at: Vec<String> = Vec::new();
        let (mut points, mut off_place, mut worst) = ([0usize; 4], [0usize; 4], [0.0f64; 4]);
        for brick in bricks {
            let full = b.full(brick).unwrap();
            // (by chunk: the point, its share of the road's length if it is the middle)
            let mut ask: BTreeMap<Cell, Vec<([f64; 3], f64, usize)>> = BTreeMap::new();
            for (ri, r) in full.scene.roads.iter().enumerate() {
                for (k, q) in r.samples.iter().enumerate().filter(|(_, q)| q.surf == surf::STONE) {
                    if f.cell(q.p[0], q.p[1], BRICK_LEVEL) != brick {
                        continue;
                    }
                    let half = |j: Option<usize>| j.and_then(|j| r.samples.get(j)).map_or(0.0, |o| 0.5 * (o.s - q.s).abs());
                    let len = half(k.checked_sub(1)) + half(Some(k + 1));
                    for (d, len) in [(0.0, len), (-0.5 * q.hw[0], 0.0), (0.5 * q.hw[1], 0.0)] {
                        let p = [q.p[0] + d * q.n[0], q.p[1] + d * q.n[1]];
                        if f.cell(p[0], p[1], BRICK_LEVEL) == brick {
                            ask.entry(f.cell(p[0], p[1], CHUNK_LEVEL)).or_default().push(([p[0], q.y, p[1]], len, ri));
                        }
                    }
                }
            }
            if ask.is_empty() {
                continue;
            }
            let t = SceneTerrain::new(&full.scene);
            for (c, asked) in ask {
                // (a piece is drawn with the thing it belongs to, which may be filed in the
                // chunk beside: the chunks round this one too)
                let mut seen: [Drawn; 4] = Default::default();
                for c in std::iter::once(c).chain(c.neighbours().into_iter().flatten()) {
                    if !b.brick_cells().contains(&c.parent(BRICK_LEVEL).id()) {
                        continue;
                    }
                    let origin = crate::world_bake::build_origin(f, c);
                    let (_, _, at, cut) = crate::world_view::cut_read(b, c, origin, true, (Preset::Low, 0));
                    for (place, g, m, _) in cut.unwrap() {
                        if g == LAYER_SETTS {
                            let kind = match place.detail {
                                Detail::Near => 0,
                                Detail::Mid if place.within.len() > 1 => 1,
                                Detail::Mid => 2,
                            };
                            seen[kind].add(&m, at);
                        }
                    }
                    let (at, whole) = crate::world_view::whole_read(b.chunk(c, m7_scene::meshfile::Kind::ChunkFull).unwrap(), origin, "");
                    for (g, m, _, _) in whole {
                        if g == LAYER_SETTS {
                            seen[3].add(&m, at);
                        }
                    }
                }
                for (p, len, ri) in asked {
                    metres += len;
                    let y = m7_physics::Terrain::height_near(&t, p[0], p[2], p[1] + 0.3);
                    let Some((street, place)) = t.sett_lay(p[0], p[2], y + 0.3) else { continue };
                    // (a junction's paving is drawn in cells, stone or not each, 0.5 m
                    // near and up to 3 m mid: where stone ends in it, the drawn edge is not
                    // quite the felt one)
                    let in_junction = t.patch_sdf(p[0], p[2]).is_some();
                    felt += len;
                    let mut all = true;
                    for (k, what) in ["near", "mid brick", "mid quarter", "whole"].into_iter().enumerate() {
                        points[k] += 1;
                        // (`mid`'s triangles are up to 3 m long: `setts_triangles_carry_their_place`)
                        let tol = if MID.contains(&k) { 0.25 } else { 0.03 };
                        // (a triangle is laid whole, as the paving under its middle is (`setts_view::place`): where two
                        // streets' setts meet inside it, this point has the other street's, at its place on that)
                        let here = seen[k].at(p[0], p[2], y, 0.5);
                        let others = |(q, mid): &([f64; 2], [f64; 3])| match t.sett_lay(mid[0], mid[2], mid[1] + 0.3) {
                            Some((s, at)) if s != street => apart(*q, s.map_or([p[0], -p[2]], |s| t.sett_place_on(s, p[0], p[2], at[1]))) <= tol,
                            _ => false,
                        };
                        let e = here.iter().map(|q| apart(q.0, place)).fold(f64::INFINITY, f64::min);
                        if e.is_finite() && e > tol && here.iter().all(others) {
                            other[k] += 1;
                            continue;
                        }
                        if e.is_infinite() {
                            all = false;
                            if in_junction {
                                edges[k] += 1;
                                continue;
                            }
                            wrong.push(format!("{} {what}: {} at ({:.1}, {:.1})", brick.token(), full.scene.roads[ri].name, p[0], p[2]));
                        } else {
                            worst[k] = worst[k].max(e);
                            off_place[k] += (e > tol) as usize;
                            if e > tol && k == 0 {
                                off_at.push(format!("{} {} ({:.1}, {:.1}) {e:.2} m{}", brick.token(), full.scene.roads[ri].name, p[0], p[2], if in_junction { ", in a junction" } else { "" }));
                            }
                        }
                    }
                    if all {
                        drawn += len;
                    }
                }
            }
        }
        println!(
            "{}: {metres:.0} m of stone street in the records, {felt:.0} m felt as stone, {drawn:.0} m drawn with the pattern; places off by more than 30 mm (mid 0.25 m), of {points:?} points near, mid brick, mid quarter and whole: {off_place:?}, worst {worst:.3?} m; of them missed inside junctions, where stone ends: {edges:?}; where the drawn triangle is another street's: {other:?}",
            b.face
        );
        off_at.iter().for_each(|o| println!("  off its paving: {o}"));
        (stone, stone_felt) = (stone + metres, stone_felt + felt);
        for k in 0..4 {
            // (as `stream::tests::setts_triangles_carry_their_place`: 1 % near, 3 % mid)
            let few = |n: usize| n * 100 <= points[k] * if MID.contains(&k) { 3 } else { 1 };
            // (those with the other street's setts count with the ones off their paving: one limit for both)
            if !few(off_place[k] + other[k]) || !few(edges[k]) {
                wrong.push(format!("{} of {} places off their paving, {} with another street's setts, {} missed inside junctions (geometry {k})", off_place[k], points[k], other[k], edges[k]));
            }
        }
    }
    // (the lot's deck, a region of its own, has no stone street. Felt as stone is all of it but
    // where another road's asphalt crosses: 98.8 % of the first set of format v11)
    assert!(stone > 0.0 && stone_felt > 0.97 * stone, "{stone_felt:.0} of {stone:.0} m of stone street felt as stone");
    println!("{} points of stone drawn without setts:", wrong.len());
    for w in wrong.iter().take(60) {
        println!("  {w}");
    }
    assert!(wrong.is_empty(), "{} points of stone street drawn without setts", wrong.len());
}

/// A stone lane of the world scene is felt as it is drawn: the roadster driven along Via
/// Sant'Anna in Arco and along an asphalt street by the same way, with the game's own
/// simulation on the bricks as it reads them. On the lane every wheel meets setts, at the
/// place on the paving that the brick's record gives; its wheel load varies more than on
/// asphalt.
#[test]
fn a_stone_lane_is_felt_from_the_same_record() {
    let Some((root, regions)) = regions() else { return };
    let xyz = m7_scene::s2cell::xyz_of_latlon(45.9190, 10.8878);
    let Some((b, p)) = regions.iter().find_map(|b| {
        let p = b.frame.local_of(xyz);
        let c = b.frame.cell(p[0], p[1], BRICK_LEVEL);
        (c == Cell::of_latlon(45.9190, 10.8878, BRICK_LEVEL) && b.brick_cells().contains(&c.id())).then_some((b, p))
    }) else {
        eprintln!("*** SKIPPED: no brick of Arco in M7_WORLD ***");
        return;
    };
    let full = b.full(b.frame.cell(p[0], p[1], BRICK_LEVEL)).unwrap();
    let t = SceneTerrain::new(&full.scene);
    // The longest run of one surface of a road, off bridges and other roads' junctions
    // counted in: its samples.
    let run = |stone: bool, named: Option<&str>| {
        let fits = |q: &m7_scene::format::RoadSample| (q.surf == surf::STONE) == stone && (stone || q.surf == surf::ASPHALT);
        let roads = full.scene.roads.iter().filter(|r| named.is_none_or(|n| r.name == n) && r.kind == m7_scene::RoadKind::Street);
        let best = roads.flat_map(|r| r.samples.chunk_by(move |a, b| fits(a) && fits(b)).filter(move |c| fits(&c[0]))).max_by(|a, b| a.len().cmp(&b.len()));
        best.expect("a street of that surface").to_vec()
    };
    let mut sds = Vec::new();
    for (stone, way) in [(true, run(true, Some("Via Sant'Anna"))), (false, run(false, None))] {
        let mut sim = crate::sim::Sim::new();
        sim.cars[0].car = m7_physics::Car::new(crate::road_eval::road_setup());
        let i0 = 5;
        let ll = m7_scene::s2cell::latlon_of_xyz(b.frame.xyz(way[i0].p[0], way[i0].p[1]));
        crate::globe_jump::start(&mut sim, &root, ll).unwrap();
        let w = sim.world.clone().unwrap();
        let t0 = std::time::Instant::now();
        while !w.ready_near(way[i0].p) {
            w.pump(way[i0].p, &mut sim.layout);
            assert!(t0.elapsed().as_secs() < 30, "the ground was not read");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let (a, n) = (way[i0].p, way[i0 + 3].p);
        sim.teleport_level(0, a, -(n[1] - a[1]).atan2(n[0] - a[0]), way[i0].y);
        let hold = RawInput { brake: 1.0, direct_pedals: true, direct_steer: true, ..Default::default() };
        for _ in 0..60 {
            sim.advance(1.0 / 60.0, &hold);
        }
        let (mut at, mut load) = (i0, Vec::new());
        let (mut on, mut setts, mut compared, mut far, mut worst, mut shifted) = (0usize, 0usize, 0usize, 0usize, 0.0f64, false);
        for _ in 0..60 * 40 {
            let cg = sim.cars[0].car.cg_position();
            let d = |q: &m7_scene::format::RoadSample| (q.p[0] - cg.x).hypot(q.p[1] - cg.z);
            while at + 1 < way.len() && d(&way[at + 1]) <= d(&way[at]) {
                at += 1;
            }
            let Some(aim) = way[at..].iter().find(|q| d(q) > 5.0) else { break };
            let tl = *sim.cars[0].car.telemetry();
            if tl.gear <= 0 && !shifted {
                sim.cars[0].queue_shift(true);
                shifted = true;
            }
            let fwd = sim.cars[0].car.chassis_pose().rotation * m7_physics::nalgebra::Vector3::x();
            let rel = [aim.p[0] - cg.x, aim.p[1] - cg.z];
            let alpha = (rel[0] * fwd.z * -1.0 + rel[1] * fwd.x).atan2(rel[0] * fwd.x + rel[1] * fwd.z);
            let info = sim.cars[0].car.info().full_lock_deg.abs().to_radians();
            let delta = (2.0 * sim.cars[0].car.params().wheelbase * alpha.sin() / rel[0].hypot(rel[1])).atan();
            let e = 15.0 / 3.6 - tl.speed;
            let raw = RawInput { steer: (delta / info).clamp(-1.0, 1.0), throttle: (0.15 + 0.25 * e).clamp(0.0, 1.0), brake: (-0.25 * e - 0.2).clamp(0.0, 1.0), direct_pedals: true, direct_steer: true, ..Default::default() };
            sim.advance(1.0 / 60.0, &raw);
            if tl.speed < 3.0 {
                continue;
            }
            load.push(tl.wheels[0].fz);
            for wh in &tl.wheels {
                let c = wh.contact;
                on += 1;
                if crate::feel::at(&sim, c.x, c.z, c.y) == Feel::Setts {
                    setts += 1;
                    // (the ground the wheels meet is a tile of its own: the same paving)
                    let own = w.terrain.tile_at(c.x, c.z).and_then(|t| t.terrain.sett_place(c.x, c.z, c.y + 0.3));
                    if let (Some(a), Some(b)) = (own, t.sett_place(c.x, c.z, c.y + 0.3)) {
                        compared += 1;
                        worst = worst.max(apart(a, b));
                        far += (apart(a, b) > 0.001) as usize;
                    }
                }
            }
        }
        assert!(sim.cars[0].fault.is_none(), "{:?}", sim.cars[0].fault);
        let mean = load.iter().sum::<f64>() / load.len() as f64;
        let sd = (load.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / load.len() as f64).sqrt();
        println!(
            "stone {stone}: {:.0} m of road, {} frames, {setts} of {on} wheel contacts on setts, front left load sd {sd:.0} N; the tile's place against the record's: worst {:.2} mm, {far} over 1 mm",
            way[at].s - way[i0].s,
            load.len(),
            worst * 1e3
        );
        assert!(load.len() > 120, "driven for {} frames", load.len());
        if stone {
            assert!(setts * 100 >= on * 98 && compared == setts && far == 0, "{setts} of {on} on setts, {compared} compared, {far} off their place");
        } else {
            assert!(setts * 100 <= on * 5, "{setts} of {on} on setts");
        }
        sds.push(sd);
    }
    assert!(sds[0] > sds[1], "{sds:?}");
}
