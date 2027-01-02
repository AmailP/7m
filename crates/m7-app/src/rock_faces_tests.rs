//! Rock drawn in beds (`rock_faces`) on a made-up cliff: the pictures of a brick. It lies under `brick_pictures`, whose
//! pictures it reads.

use super::*;
use crate::made::{cell, middle};
use crate::near::EXACT_HERE;
use crate::place::LEVELS;
use crate::rock_faces::Nodes;
use bevy::math::Vec3;
use m7_osm_format::{barrier, key, way, Line, Stretch};
use std::collections::HashMap as Map;
use std::path::PathBuf;

/// A made-up brick with a cliff along its middle, 81 m high at 75 degrees, that falls to the north; its foot 200 m south of the
/// middle. Level ground before it and over it, a street 6 m from its foot, and for 200 m
/// 3 m of ground held by a wall right before the foot. A places' file has all of its rock lie in beds.
fn cliff(name: &str) -> PathBuf {
    cliff_of(name, Shape::default())
}

/// The rise of the cliff's face over its run: 75 degrees.
const STEEP: f64 = 3.7;

/// A cliff of another shape.
#[derive(Clone, Copy)]
struct Shape {
    /// From its foot to its edge seen from above [m].
    wide: f64,
    /// How far its nodes stand off the plane of its face [m].
    rough: f64,
    steep: f64,
    /// How much the ground over it falls behind its edge: a share.
    falls: f64,
    /// How far south of the middle the street runs [m].
    street: f64,
}

impl Default for Shape {
    fn default() -> Shape {
        Shape { wide: 22.0, rough: 1.0, steep: STEEP, falls: 0.0, street: 194.0 }
    }
}

/// The cliff in this shape, all of its rock in beds.
fn cliff_of(name: &str, shape: Shape) -> PathBuf {
    let root = bare_cliff(name, shape);
    super::area_look_tests::put(&root, "all.ron", &all_of_it("rock: Layered()"));
    root
}

/// A places' file that gives the whole cliff this rock.
fn all_of_it(rock: &str) -> String {
    use crate::area_look::tests::{entry, square, text};
    // (the cliff runs across the whole brick: only an outline outside it crosses none of it)
    text(&[entry("all of it", "", 0.0, &square([0.0; 2], 6000.0)).replace("colours: {  }", rock)])
}

/// The same cliff, of whose rock no file says anything.
fn bare_cliff(name: &str, Shape { wide, rough, steep, falls, street: at }: Shape) -> PathBuf {
    let m = middle(cell());
    let mut street = crate::made::through(7, &(0..=30).map(|i| [m[0] - 300.0 + 20.0 * i as f64, m[1] + at]).collect::<Vec<_>>());
    street.ways = vec![Stretch { from: 0, id: 7, kind: way::RESIDENTIAL, tags: crate::made::tags(&[(key::WIDTH, 500)]) }];
    let wall = [-100.0, 100.0].map(|x| [m[0] + x, m[1] + 198.9].map(|v| (v * 100.0).round() as i32));
    let map = m7_osm_format::Brick {
        roads: vec![street],
        barriers: vec![Line { id: 1, kind: barrier::RETAINING, pts: wall.to_vec(), ..Default::default() }],
        ..Default::default()
    };
    let height = |p: [f64; 2]| {
        let (x, z) = (p[0] - m[0], p[1] - m[1]);
        let held = if x.abs() < 100.0 && z > 199.0 { 3.0 } else { 0.0 };
        // (rough, as a surveyed face is: up to a metre from node to node)
        let rough = rough * crate::blend::hash(p[0] as i64, p[1] as i64) as f64;
        let face = (z - 200.0).clamp(0.0, wide);
        Some(30.0 + held + steep * face - falls * (z - 200.0 - wide).max(0.0) + if face > 0.0 && face < wide { rough } else { 0.0 })
    };
    crate::world_folders::set_of(name, map, crate::made::ground(cell(), height, |_| 0.0, |_| None))
}

/// The felt tile that holds the middle of the cliff.
fn tile(b: &Pictures) -> Cell {
    let m = middle(cell());
    b.frame.cell(m[0], m[1] + 211.0, TILE_LEVEL)
}

/// The tile's pictures cut at `level`, their records drawn, as the game draws them.
fn drawn(b: &Pictures, low: bool, level: u8) -> Vec<MeshObject> {
    let origin = world_bake::build_origin(&b.frame, tile(b));
    let mut all: Vec<MeshObject> = b.cells(tile(b), low, level).unwrap().values().cloned().collect();
    all.iter_mut().for_each(|o| assert_eq!(world_bake::expand(o, origin), 0));
    all
}

/// Every number of the ground of these pictures, folded, and how many triangles it has.
fn sum(all: &[MeshObject]) -> (u64, usize) {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut n = 0;
    let mut eat = |v: u64| h = (h ^ v).wrapping_mul(0x0000_0100_0000_01b3);
    for p in all.iter().flat_map(|o| o.parts.iter().filter(|p| p.group == 0)) {
        n += p.triangles();
        p.pos.iter().flatten().for_each(|v| eat(u64::from(v.to_bits())));
        p.col.iter().flatten().for_each(|v| eat(u64::from(*v)));
        p.nor.iter().flatten().for_each(|v| eat(*v as u64));
    }
    (h, n)
}

/// The cliff's ground on `low`, whole and in the bricks round a car: recorded on a11b48e3 (31 December 2026), before any rock was
/// drawn in beds, on this system alone (`near::EXACT_HERE`).
const LOW: [(u64, usize); 2] = [(0xf10c_7fd0_4cde_dd01, 0xaffd), (0x0e44_3275_a951_1cdf, 0x2_88c3)];

/// `low` has no beds, round the car neither, where it draws the ground as `high` does.
#[test]
fn low_has_no_rows() {
    let root = cliff("rock-low");
    let b = Pictures::open_uncached(&root).unwrap();
    let now = [sum(&drawn(&b, true, CHUNK_LEVEL)), sum(&drawn(&b, false, CHUNK_LEVEL + LEVELS))];
    assert!(now.iter().all(|n| n.1 > 1000), "{now:?}");
    assert!(!EXACT_HERE || now == LOW, "{now:#x?}");
    // (and on every system: its steep ground has no more corners off the nodes than the cells' sides cut)
    let few = [drawn(&b, true, CHUNK_LEVEL), drawn(&b, false, CHUNK_LEVEL + LEVELS)].map(|all| off_the_nodes(&all));
    let rows = off_the_nodes(&drawn(&b, false, CHUNK_LEVEL));
    assert!(few.iter().all(|n| 5 * n < rows), "{few:?} corners off the nodes on low, {rows} with rows");
    std::fs::remove_dir_all(root).unwrap();
}

/// A cliff that no file names is plain: it has no rows, and is drawn to the bit as before any rock was drawn in beds (recorded on
/// 5ce8ac52, on this system alone).
#[test]
fn rock_that_no_file_names_is_plain() {
    let (bare, named) = (bare_cliff("rock-bare", Shape::default()), cliff("rock-named"));
    let [now, rows] = [&bare, &named].map(|r| drawn(&Pictures::open_uncached(r).unwrap(), false, CHUNK_LEVEL));
    // (on every system: its steep ground has no more corners off the nodes than the cells' sides cut)
    let (few, rows) = (off_the_nodes(&now), off_the_nodes(&rows));
    assert!(5 * few < rows, "{few} corners off the nodes on rock that no file names, {rows} on rock in beds");
    let now = sum(&now);
    assert!(now.1 > 1000);
    assert!(!EXACT_HERE || now == BARE, "{now:#x?}");
    for root in [bare, named] {
        std::fs::remove_dir_all(root).unwrap();
    }
}
const BARE: (u64, usize) = (0xea7b_39d3_775b_b4a7, 0x1_e1f1);

/// What the pictures of a brick cost: printed, on a quiet machine, for the brick that holds `M7_AT` (latitude, longitude) of the
/// set of `M7_WORLD`, with the overrides that lie in it: built one after the other on one thread, the mean of three rounds.
#[test]
#[ignore = "a timing: reads a set of bricks: M7_WORLD, M7_AT"]
fn what_a_bricks_pictures_cost() {
    const ROUNDS: usize = 3;
    let root = crate::world_fetch::home().expect("M7_WORLD: a set of bricks");
    let at: Vec<f64> = std::env::var("M7_AT").expect("M7_AT").split(',').map(|v| v.parse().unwrap()).collect();
    let brick = Cell::of_latlon(at[0], at[1], BRICK_LEVEL);
    let b = of(&crate::world_bricks::of(&root, brick).unwrap());
    let (d, look) = (b.drawn(brick).unwrap(), b.look());
    let tiles: Vec<Cell> = brick.children(TILE_LEVEL - BRICK_LEVEL).collect();
    for low in [false, true] {
        let (mut took, mut kept, mut ground, mut all) = (0.0, 0, 0, 0);
        // (the first round is not counted)
        for round in 0..=ROUNDS {
            d.squares.lock().unwrap().clear();
            let t = std::time::Instant::now();
            let made: Vec<_> = tiles.iter().map(|c| (c, b.build_cells(*c, low, CHUNK_LEVEL, &look).unwrap())).collect();
            took += if round > 0 { t.elapsed().as_secs_f64() } else { 0.0 };
            if round < ROUNDS {
                continue;
            }
            for (c, cells) in made {
                for mut o in cells.into_values() {
                    kept += o.parts.iter().map(|p| std::mem::size_of_val(&p.pos[..]) + std::mem::size_of_val(&p.col[..]) + std::mem::size_of_val(&p.nor[..])).sum::<usize>();
                    kept += o.grids.iter().map(|g| std::mem::size_of_val(&g.hs[..]) + std::mem::size_of_val(&g.tris[..]) + std::mem::size_of_val(&g.skirts[..])).sum::<usize>();
                    world_bake::expand(&mut o, world_bake::build_origin(&b.frame, *c));
                    ground += o.parts.iter().filter(|p| p.group == 0).map(|p| p.triangles()).sum::<usize>();
                    all += o.triangles();
                }
            }
        }
        println!("{} geometry: {all} triangles, {ground} of them the ground's; built in {:.2} s; {:.0} MB kept as built", if low { "mid" } else { "full" }, took / ROUNDS as f64, kept as f64 / 1e6);
    }
}

/// How many corners of the steep triangles of these pictures stand on no node of the ground. (Some do where a cell's side cuts the
/// ground, with rows and without.)
fn off_the_nodes(all: &[MeshObject]) -> usize {
    let skirt = m7_scene::picture::quantise_colour(road_view::SKIRT);
    let all = all.iter().flat_map(|o| o.parts.iter().filter(|p| p.group == 0)).flat_map(|p| p.nor.iter().zip(p.col.chunks(3)).zip(p.pos.chunks(3)));
    let steep = all.filter(|((n, c), _)| (n[1] as f32 / 32767.0).abs() < 0.45 && c[0] != skirt);
    steep.flat_map(|(_, t)| t).filter(|p| (p[0] / 2.0).fract().abs() > 0.01 && (p[2] / 2.0).fract().abs() > 0.01).count()
}

/// The square chunks that the middle 200 m of the cliff crosses.
fn squares() -> Vec<(i32, i32)> {
    let m = middle(cell());
    Drawn::squares_in([m[0] - 100.0, m[0] + 100.0, m[1] + 200.0, m[1] + 290.0]).collect()
}

/// Runs `f` as the brick is drawn with this look, with each of `squares`.
fn each(b: &Pictures, mut f: impl FnMut(&Drawn, (i32, i32))) {
    let d = b.drawn(cell()).unwrap();
    b.drawing(&d, tile(b), &b.look(), |_| squares().into_iter().for_each(|k| f(&d, k)));
}

#[test]
fn a_cliff_is_drawn_in_rows() {
    let root = cliff("rock-rows");
    let b = Pictures::open_uncached(&root).unwrap();
    // The same ground with the rows and without: the near bricks have none.
    let [with, without] = [0, LEVELS].map(|l| drawn(&b, false, CHUNK_LEVEL + l));
    let [with, without] = [off_the_nodes(&with), off_the_nodes(&without)];
    assert!(with > 20_000 && with > 5 * without, "{with} corners off the nodes with rows, {without} without");
    std::fs::remove_dir_all(root).unwrap();
}

/// How far east of the brick's middle the seam runs up the face [m]: in the middle of what the tests look at, since the brick's own is a corner
/// of its tiles.
const SEAM: f64 = 51.0;

/// A places' file that gives the cliff west of the seam beds of its own.
fn seam() -> String {
    use crate::area_look::tests::{entry, text};
    let ring = [[-900.0, 0.0], [SEAM, 0.0], [SEAM, 900.0], [-900.0, 900.0]].map(crate::landmarks::tests::latlon);
    text(&[entry("the west", "", 0.0, &ring).replace("colours: {  }", "rock: Layered(thick_m: 0.0, slant_deg: 33.0, falls_to_deg: 270.0)")])
}

/// An area whose outline runs up the face is named once, with a place on it; one whose outline keeps to level ground is not.
#[test]
fn an_outline_over_steep_rock_is_said_once() {
    let round = all_of_it("rock: Layered(slant_deg: 9.0)");
    // (against the beds of another area, against plain rock, and nowhere)
    for (name, file, beside, crosses) in [("rock-said", seam(), true, true), ("rock-said-plain", seam(), false, true), ("rock-not-said", round, true, false)] {
        let root = if beside { cliff(name) } else { bare_cliff(name, Shape::default()) };
        super::area_look_tests::put(&root, "west.ron", &file);
        let b = Pictures::open_uncached(&root).unwrap();
        drawn(&b, false, CHUNK_LEVEL);
        let look = b.look().unwrap();
        // (what is said the first time alone: asked here, it is said already where the drawing met the seam)
        let n = beside as usize;
        let now = look.seam(n, middle(cell()));
        assert_eq!(now.is_none(), crosses, "{name}: {now:?}");
        assert_eq!(look.seam(n, middle(cell())), None);
        if let Some(says) = now {
            assert!(says.starts_with("overrides/ours/west.ron: all of it: its outline crosses steep rock"), "{says}");
            let at: Vec<f64> = says.split([' ', ',']).filter_map(|w| w.parse().ok()).collect();
            let want = crate::landmarks::tests::latlon([0.0; 2]);
            assert!(at.len() == 2 && (0..2).all(|k| (at[k] - want[k]).abs() < 1e-4), "{says}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}

/// Nothing is pushed where other meshes end on the ground's own edges, or where two pieces of ground would part.
#[test]
fn nothing_is_pushed_where_it_would_tear() {
    // (smooth and wide enough to have coarse pieces beside fine ones on the face itself)
    let root = cliff_of("rock-nodes", Shape { wide: 90.0, rough: 0.0, ..Shape::default() });
    let b = Pictures::open_uncached(&root).unwrap();
    let (mut pushed, mut road, mut meets) = (0, 0, 0);
    each(&b, |d, k| {
        let (t, sh) = (d.road.terrain.as_ref(), &d.sh);
        let ground = road_view::ChunkGround::new(t, sh, k);
        let nodes = Nodes::new(t, sh, &ground).unwrap();
        let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
        for (i, j) in (0..=125).flat_map(|j| (0..=125).map(move |i| (i, j))) {
            let (x, z) = (x0 + 2.0 * i as f64, z0 + 2.0 * j as f64);
            let c = nodes.corner(road_view::v3(x, t.ground_at(x, z), z));
            assert!((0.0..=1.0).contains(&c.push) && c.push <= c.share);
            // (steep as it may be, a triangle with a corner that has no height is no rock, and is not searched for ever)
            let on = |dx: f64, dz: f64| road_view::v3(x + dx, t.ground_at(x + dx, z + dz), z + dz);
            if c.share > 0.0 {
                let tri = [on(0.0, 0.0), on(2.0, 2.0).with_y(f32::INFINITY), on(2.0, 0.0)];
                assert!(!nodes.rows(tri, 9.0, [0.5; 4], &mut Vec::new()));
            }
            let res: Vec<f64> = road_view::pieces_at(x, z).map(|(a, b)| road_view::piece_res(t, sh, a, b)).collect();
            let apart = res.iter().any(|r| *r != res[0]);
            let beside = t.formation_gap(x, z) < 2.0;
            assert!(c.push == 0.0 || !(apart || beside), "pushed at {x}, {z}");
            pushed += (c.push > 0.0) as usize;
            road += beside as usize;
            meets += (apart && c.share > 0.0) as usize;
        }
    });
    assert!(pushed > 1000 && road > 100 && meets > 100, "{pushed} nodes pushed, {road} by the road, {meets} on rock where resolutions meet");
    std::fs::remove_dir_all(root).unwrap();
}

/// No sky shows through a cliff, nor in single pixels along its edge: each edge of the ground's triangles is another's too, point for
/// point, but by a wall's cut, on a border between resolutions, on the seam between two areas, on the square's side and round a triangle
/// too small for the mesh (`meshes::SLIVER`), which leaves it out.
#[test]
fn the_cliff_has_no_hole() {
    let rock = |settings: &str| Some(all_of_it(&format!("rock: Layered({settings})")));
    // (the cliff over Linfano's own settings, and finer teeth: each has one such small triangle)
    let linfano = rock("slant_deg: 3.0, falls_to_deg: 261.0, lift_m: -152.4");
    for (name, wide, rough, file) in [("rock-holes", 22.0, 1.0, None), ("rock-seam", 22.0, 1.0, Some(seam())), ("rock-edge", 22.0, 1.0, Some(seam())), ("rock-coarse", 90.0, 0.0, None), ("rock-as-linfano", 22.0, 1.0, linfano), ("rock-fine-teeth", 22.0, 1.0, rock("jagged_m: 0.5"))] {
        let root = cliff_of(name, Shape { wide, rough, ..Shape::default() });
        if let Some(text) = &file {
            super::area_look_tests::put(&root, "west.ron", text);
        }
        // (beside the seam rock that no file names)
        if name == "rock-edge" {
            std::fs::remove_file(root.join("overrides/ours/all.ron")).unwrap();
        }
        let b = Pictures::open_uncached(&root).unwrap();
        let (mut cuts, mut rows) = (0, 0);
        each(&b, |d, k| {
            let (t, sh) = (d.road.terrain.as_ref(), &d.sh);
            let ground = road_view::ChunkGround::new(t, sh, k);
            let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
            let mut tiles = road_view::Tiles::chunk([x0, x0 + CHUNK, z0, z0 + CHUNK]);
            road_view::terrain_mesh(&mut tiles, t, &d.road.scene, sh, k);
            let mut open: Map<[[u32; 3]; 2], i32> = Map::new();
            for (_, m) in tiles.into_layers().filter(|l| l.0 .2 == 0) {
                for (p, _) in m.pos.chunks(3).zip(m.col.chunks(3)).filter(|(_, c)| c[0] != road_view::SKIRT) {
                    rows += 1;
                    let p: [[u32; 3]; 3] = std::array::from_fn(|e| p[e].map(|v| (v + 0.0).to_bits()));
                    for e in 0..3 {
                        let (a, c) = (p[e], p[(e + 1) % 3]);
                        *open.entry([a, c]).or_default() += 1;
                        *open.entry([c, a]).or_default() -= 1;
                    }
                }
            }
            for i in 0..125 {
                let at = |i: i32, z: f64| road_view::v3(x0 + 2.0 * i as f64, t.ground_at(x0 + 2.0 * i as f64, z), z);
                let z = middle(cell())[1] + 198.0;
                cuts += road_view::wall_cut_tri(t, sh, [at(i, z), at(i + 1, z), at(i + 1, z + 2.0)]).is_some() as usize;
            }
            open.retain(|_, v| *v != 0);
            // Whether the edge is one of three open ones round a triangle that the mesh leaves out.
            let at = |p: [u32; 3]| Vec3::from(p.map(f32::from_bits));
            let sliver = |[a, c]: [[u32; 3]; 2]| {
                let third = |q: [u32; 3]| open.contains_key(&[c, q]) && open.contains_key(&[q, a]);
                open.keys().any(|[q, _]| third(*q) && (at(c) - at(a)).cross(at(*q) - at(a)).length_squared() < 2.0 * crate::meshes::SLIVER)
            };
            for e in open.keys() {
                let p = e.map(|p| Vec3::from(p.map(f32::from_bits)));
                let w = p.map(|p| [crate::meshes::wx(p.x), crate::meshes::wz(p.z)]);
                let side = [0, 1].iter().any(|a| [[x0, z0][*a], [x0, z0][*a] + CHUNK].iter().any(|s| w.iter().all(|q| (q[*a] - s).abs() < 1.0)));
                let on = (0..2).all(|n| (ground.surface(t, sh, w[n][0], w[n][1]).0 - p[n].y as f64).abs() < 0.05);
                // (on its line a wall's cut has two levels, neither the ground's)
                let by_wall = w.iter().all(|q| (q[1] - middle(cell())[1] - 198.9).abs() < 0.02);
                // On the ground as it was, but only where the two sides cannot agree: a skirt hangs under a border between resolutions, and two
                // areas' beds break off along their seam.
                let res: Vec<f64> = w.iter().flat_map(|q| road_view::pieces_at(q[0], q[1])).map(|(a, b)| road_view::piece_res(t, sh, a, b)).collect();
                let seam = file.is_some() && w.iter().all(|q| (q[0] - middle(cell())[0] - SEAM).abs() < 3.0);
                let on = on && (seam || res.iter().any(|r| *r != res[0]));
                // (the triangle that a wall ends in is cut and the one beside it is not, with rock and without)
                let ends = w.iter().all(|q| ((q[0] - middle(cell())[0]).abs() - 100.0).abs() < 2.1 && (q[1] - middle(cell())[1] - 198.9).abs() < 2.1);
                assert!(side || on || by_wall || ends || sliver(*e), "{name}: open from {:?} to {:?}", p[0], p[1]);
            }
        });
        assert!(rows > 10_000 && cuts > 20, "{name}: {rows} triangles, {cuts} cut along the wall");
        std::fs::remove_dir_all(root).unwrap();
    }
}

/// An area's beds are drawn in it and nowhere else: beside it the cliff is plain.
#[test]
fn an_areas_beds_are_drawn() {
    let [plain, root] = ["rock-plain", "rock-area"].map(|n| bare_cliff(n, Shape::default()));
    super::area_look_tests::put(&root, "west.ron", &seam());
    let m = middle(cell());
    let sides = [&plain, &root].map(|r| {
        let b = Pictures::open_uncached(r).unwrap();
        let all = drawn(&b, false, CHUNK_LEVEL);
        // (the ground's triangles by the side of the seam they lie on, 4 m off it and more)
        let mut by = [Vec::new(), Vec::new()];
        for o in &all {
            for p in o.parts.iter().filter(|p| p.group == 0) {
                for t in p.pos.chunks(3) {
                    let x = t.iter().map(|v| v[0] as f64).sum::<f64>() / 3.0 + o.reference[0] - m[0] - SEAM;
                    if x.abs() > 4.0 {
                        by[(x > 0.0) as usize].push(t.iter().flatten().map(|v| v.to_bits()).collect::<Vec<u32>>());
                    }
                }
            }
        }
        by.iter_mut().for_each(|v| v.sort());
        assert!(by.iter().all(|v| v.len() > 1000), "{} and {} triangles", by[0].len(), by[1].len());
        by
    });
    assert!(sides[0][0] != sides[1][0], "the west has no beds");
    assert!(sides[0][1] == sides[1][1], "the east changed");
    [plain, root].iter().for_each(|d| std::fs::remove_dir_all(d).unwrap());
}

/// Looked at from before it, the cliff shows rock everywhere: no skirt stands before a face, and nothing is missing. Level rays
/// 20 cm apart from west to east and half a metre and more from foot to edge, straight at the face and from 45 degrees to either side, over 300 m of it in the pictures as they are cut into
/// cells. (From straight ahead a skirt that runs into the rock is seen on its edge.)
#[test]
fn no_skirt_stands_before_a_face() {
    // (83 degrees: beds that lean out overhang there, and hardly do at 75)
    let steep = 8.0;
    for (name, wide, rough) in [("rock-skirts", 22.0, 1.0), ("rock-skirts-coarse", 66.0, 0.0)] {
        let root = cliff_of(name, Shape { wide, rough, steep, ..Shape::default() });
        let b = Pictures::open_uncached(&root).unwrap();
        let all = drawn(&b, false, CHUNK_LEVEL);
        let wrong: Vec<String> = [-1.0, 0.0, 1.0].into_iter().filter_map(|aside| looked_at(&all, aside, steep, wide)).collect();
        assert!(wrong.is_empty(), "{name}: {}", wrong.join("; "));
        std::fs::remove_dir_all(root).unwrap();
    }
}

/// What is wrong with a cliff `wide` metres from foot to edge, whose face rises by `steep`, looked at along rays that go `aside`
/// metres east for each to the south.
fn looked_at(all: &[MeshObject], aside: f64, steep: f64, wide: f64) -> Option<String> {
    let m = middle(cell());
    let skirt = m7_scene::picture::quantise_colour(road_view::SKIRT);
    // The triangles by the metre east of the middle that their rays cross the cliff's foot at, in metres from it.
    let mut by: Vec<Vec<([[f64; 3]; 3], bool)>> = vec![Vec::new(); 301];
    // (skirts that run into the rock, where the rays are)
    let (mut across, mut cells) = (0, 0);
    for o in all {
        let mut here = false;
        for p in o.parts.iter().filter(|p| p.group == 0) {
            for (t, c) in p.pos.chunks(3).zip(p.col.chunks(3)) {
                let t: [[f64; 3]; 3] = std::array::from_fn(|e| {
                    let z = t[e][2] as f64 + o.reference[2] - m[1];
                    [t[e][0] as f64 + o.reference[0] - m[0] - aside * (z - 200.0), t[e][1] as f64, z]
                });
                let x = |f: fn(f64, f64) -> f64, from: f64| t.iter().map(|p| p[0]).fold(from, f);
                let (x0, x1) = (x(f64::min, f64::INFINITY), x(f64::max, f64::NEG_INFINITY));
                if x1 < 0.0 || x0 > 300.0 || t.iter().all(|p| p[2] < 195.0) || t.iter().all(|p| p[2] > 208.0 + wide) {
                    continue;
                }
                here = true;
                let deep = t.iter().map(|p| p[2]).fold((f64::INFINITY, 0.0f64), |w, v| (w.0.min(v), w.1.max(v)));
                across += (c[0] == skirt && x0 > 40.0 && x1 < 250.0 && deep.1 - deep.0 > 1.0 && deep.0 > 201.0 && deep.1 < 199.0 + wide) as usize;
                (x0.max(0.0) as usize..=x1.min(300.0) as usize).for_each(|k| by[k].push((t, c[0] == skirt)));
            }
        }
        cells += here as usize;
    }
    assert!(cells > 1 && across > 10, "{cells} cells, {across} triangles of skirts across the face");
    let first = |x: f64, y: f64| {
        let side = |a: [f64; 3], b: [f64; 3]| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
        let hit = |t: &[[f64; 3]; 3]| {
            let d = [side(t[1], t[2]), side(t[2], t[0]), side(t[0], t[1])];
            let all = d[0] + d[1] + d[2];
            (all.abs() > 1e-9 && d.iter().all(|v| v * all >= 0.0)).then(|| (0..3).map(|e| d[e] / all * t[e][2]).sum::<f64>())
        };
        by[x as usize].iter().filter_map(|(t, s)| Some((hit(t)?, *s))).min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let (mut rays, mut wrong) = (0, Vec::new());
    for i in 150..1320 {
        for j in 0..146 {
            let (x, y) = (2.13 + 0.2 * i as f64, 36.07 + steep * (wide - 2.0) / 146.0 * j as f64);
            // (where the plane of the face is; the wall's 3 m are held for the first 100 m, and the nodes stand up to 1 m over it)
            let face = 200.0 + (y - 30.0) / steep;
            let face = if x + aside * (face - 200.0) < 100.0 { face - 3.0 / steep } else { face };
            // (the pictures are one tile's: it begins at the brick's middle)
            if !(10.0..290.0).contains(&(x + aside * (face - 200.0))) {
                continue;
            }
            rays += 1;
            match first(x, y) {
                Some((z, false)) if (z - face).abs() < 2.0 => {}
                hit => wrong.push((x, y, face, hit)),
            }
        }
    }
    let shown = wrong.iter().filter(|w| w.3.is_some_and(|h| h.1)).count();
    assert!(rays > 100_000, "{rays} rays");
    (!wrong.is_empty()).then(|| format!("{aside} aside: of {rays} rays {} are wrong, {shown} meet a skirt: {:?}", wrong.len(), &wrong[..wrong.len().min(3)]))
}

/// Where a cell's full ground ends against the ground seen from far, no slot opens behind its edge: the skirt under it begins at the
/// edge itself, though it hangs inside the rock.
#[test]
fn a_skirt_begins_at_the_edge_it_is_under() {
    let root = cliff("rock-lid");
    let b = Pictures::open_uncached(&root).unwrap();
    let skirt = m7_scene::picture::quantise_colour(road_view::SKIRT);
    let mut edges = 0;
    for (cell, o) in b.cells(tile(&b), false, CHUNK_LEVEL).unwrap().iter() {
        let c = b.frame.corners(Cell { face: b.face, level: CHUNK_LEVEL, i: cell.0, j: cell.1 });
        let near = |p: &[f32; 3], e: usize| {
            let (a, d) = (c[e], c[(e + 1) % 4]);
            let q = [p[0] as f64 + o.reference[0] - a[0], p[2] as f64 + o.reference[2] - a[1]];
            let d = [d[0] - a[0], d[1] - a[1]];
            (d[0] * q[1] - d[1] * q[0]).abs() / d[0].hypot(d[1]) < 1e-3
        };
        let of = |is: bool| o.parts.iter().filter(|p| p.group == 0).flat_map(|p| p.pos.chunks(3).zip(p.col.chunks(3))).filter(move |t| (t.1[0] == skirt) == is).map(|t| t.0);
        let side = |t: &[[f32; 3]], k: usize| [t[k], t[(k + 1) % 3]].map(|p| p.map(f32::to_bits));
        let hung: std::collections::HashSet<[[u32; 3]; 2]> = of(true).flat_map(|t| (0..3).map(move |k| side(t, k))).flat_map(|[a, c]| [[a, c], [c, a]]).collect();
        for t in of(false) {
            for k in 0..3 {
                let (a, d) = (t[k], t[(k + 1) % 3]);
                if (0..4).any(|e| near(&a, e) && near(&d, e)) && (a[0] - d[0]).hypot(a[2] - d[2]) > 1e-3 {
                    edges += 1;
                    assert!(hung.contains(&side(t, k)), "no skirt begins at {a:?} to {d:?}");
                }
            }
        }
    }
    assert!(edges > 200, "{edges} edges");
    std::fs::remove_dir_all(root).unwrap();
}

/// The highest that a skirt stands over the ground drawn at its place [m], and where (metres of the region): a skirt under the edge of
/// a cell is there to close cracks, and seen anywhere else it is a brown sheet on a cliff's top.
fn skirt_over_the_ground(all: &[MeshObject]) -> (f64, [f64; 3]) {
    type Tri = [[f64; 3]; 3];
    let skirt = m7_scene::picture::quantise_colour(road_view::SKIRT);
    let square = |x: f64, z: f64| ((x / 2.0).floor() as i64, (z / 2.0).floor() as i64);
    let (mut ground, mut hung): (Map<(i64, i64), Vec<Tri>>, Vec<Tri>) = Default::default();
    for o in all {
        for p in o.parts.iter().filter(|p| p.group == 0) {
            for (t, c) in p.pos.chunks(3).zip(p.col.chunks(3)) {
                let t: Tri = std::array::from_fn(|e| std::array::from_fn(|k| t[e][k] as f64 + o.reference[k]));
                if c[0] == skirt {
                    hung.push(t);
                    continue;
                }
                let ends = |k: usize| t.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |w, p| (w.0.min(p[k]), w.1.max(p[k])));
                let (from, to) = (square(ends(0).0, ends(2).0), square(ends(0).1, ends(2).1));
                (from.0..=to.0).for_each(|i| (from.1..=to.1).for_each(|k| ground.entry((i, k)).or_default().push(t)));
            }
        }
    }
    let top = |[x, _, z]: [f64; 3]| {
        let over = |t: &Tri| {
            let side = |a: [f64; 3], b: [f64; 3]| (b[0] - a[0]) * (z - a[2]) - (b[2] - a[2]) * (x - a[0]);
            let d = [side(t[1], t[2]), side(t[2], t[0]), side(t[0], t[1])];
            let all = d[0] + d[1] + d[2];
            (all.abs() > 1e-6 && d.iter().all(|v| v / all > -1e-3)).then(|| (0..3).map(|e| d[e] / all * t[e][1]).sum::<f64>())
        };
        ground.get(&square(x, z)).and_then(|l| l.iter().filter_map(over).max_by(f64::total_cmp))
    };
    let mut worst = (f64::NEG_INFINITY, [0.0; 3]);
    for t in &hung {
        for (a, b) in (0..=4).flat_map(|a| (0..=4 - a).map(move |b| (a as f64 / 4.0, b as f64 / 4.0))) {
            let p = std::array::from_fn(|k| a * t[0][k] + b * t[1][k] + (1.0 - a - b) * t[2][k]);
            // (the highest ground within a hand's breadth or two: on a wall a hair aside is metres of height)
            let round = [[0.0, 0.0], [0.25, 0.0], [-0.25, 0.0], [0.0, 0.25], [0.0, -0.25]];
            let y = top(p).and_then(|_| round.iter().filter_map(|d| top([p[0] + d[0], p[1], p[2] + d[1]])).max_by(f64::total_cmp));
            if let Some(y) = y.filter(|y| p[1] - y > worst.0) {
                worst = (p[1] - y, p);
            }
        }
    }
    worst
}

/// On a cliff whose top falls away behind its edge no skirt stands over the ground: looked at from above it would be a brown sheet.
#[test]
fn no_skirt_stands_over_a_top_that_falls_away() {
    for (name, steep, falls) in [("rock-top-level", 8.0, 0.0), ("rock-top-tenth", 8.0, 0.1), ("rock-top-fifth", 8.0, 0.2), ("rock-ridge", 8.0, 1.0), ("rock-top-75", STEEP, 0.2)] {
        let root = cliff_of(name, Shape { steep, falls, ..Shape::default() });
        let b = Pictures::open_uncached(&root).unwrap();
        let (by, at) = skirt_over_the_ground(&drawn(&b, false, CHUNK_LEVEL));
        assert!(by.is_finite() && by < 0.05, "{name}: a skirt stands {by:.2} m over the ground at {at:?}");
        std::fs::remove_dir_all(root).unwrap();
    }
}

/// The same on real ground: printed for the brick that holds `M7_AT` (latitude, longitude) of the set of `M7_WORLD`.
#[test]
#[ignore = "reads a set of bricks: M7_WORLD, M7_AT"]
fn how_far_a_skirt_stands_over_real_ground() {
    let root = crate::world_fetch::home().expect("M7_WORLD: a set of bricks");
    let at: Vec<f64> = std::env::var("M7_AT").expect("M7_AT").split(',').map(|v| v.parse().unwrap()).collect();
    let brick = Cell::of_latlon(at[0], at[1], BRICK_LEVEL);
    let b = of(&crate::world_bricks::of(&root, brick).unwrap());
    for c in brick.children(TILE_LEVEL - BRICK_LEVEL) {
        let mut all: Vec<MeshObject> = b.cells(c, false, CHUNK_LEVEL).unwrap().values().cloned().collect();
        all.iter_mut().for_each(|o| assert_eq!(world_bake::expand(o, world_bake::build_origin(&b.frame, c)), 0));
        let (by, [x, y, z]) = skirt_over_the_ground(&all);
        let p = m7_scene::s2cell::latlon_of_xyz(b.frame.xyz(x, z));
        println!("tile {}: {by:.2} m over the ground at {:.5}, {:.5}, {y:.0} m up", c.token(), p[0], p[1]);
    }
}
