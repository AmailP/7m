//! The look of the ground by area (`area_look`) on a made-up set of bricks: the pictures of a brick and the distant
//! ground. It lies under `brick_pictures`, whose pictures it reads.

use super::*;
use std::path::{Path, PathBuf};
use crate::made::{cell, middle};
use crate::near::EXACT_HERE;
use crate::world_bake::FAR_LEVEL;
use m7_osm_format::land;

/// A made-up brick with ten kinds of land in strips 60 m wide from its middle to the east, over ground that is level
/// for 200 m, rises by a quarter for 200 m and by 1 in 1 for 100 m, and is level again; a road runs along z = 0.
pub(crate) fn striped(name: &str) -> PathBuf {
    let m = middle(cell());
    let kinds = [land::SAND, land::GRASS, land::SCRUB, land::TREES, land::ROCK, land::ORCHARD, land::WETLAND, land::GRAVEL, land::SQUARE, land::PITCH];
    let strip = |(n, kind): (usize, u8)| {
        let x = m[0] + 20.0 + 60.0 * n as f64;
        m7_osm_format::Land { kind, rings: vec![crate::made::ring([x, m[1] + 20.0], [x + 60.0, m[1] + 700.0])], ..Default::default() }
    };
    let map = m7_osm_format::Brick {
        roads: vec![crate::made::road([m[0] - 400.0, m[1]], 1200)],
        land: kinds.into_iter().enumerate().map(strip).collect(),
        ..Default::default()
    };
    let height = |p: [f64; 2]| {
        let z = p[1] - m[1];
        Some(30.0 + 0.25 * (z - 200.0).clamp(0.0, 200.0) + (z - 400.0).clamp(0.0, 100.0))
    };
    crate::world_folders::set_of(name, map, crate::made::ground(cell(), height, |_| 0.0, |_| None))
}

/// The felt tile of the strips.
fn tile(b: &Pictures) -> Cell {
    let m = middle(cell());
    b.frame.cell(m[0] + 300.0, m[1] + 300.0, TILE_LEVEL)
}

/// The colours of the ground of these pictures, folded.
fn colours<'a>(all: impl Iterator<Item = &'a MeshObject>) -> (u64, usize) {
    let of = all.flat_map(|o| o.parts.iter().filter(|p| p.group == 0)).flat_map(|p| &p.col).flatten();
    of.fold((0xcbf2_9ce4_8422_2325, 0), |(h, n), v| ((h ^ u64::from(*v)).wrapping_mul(0x0000_0100_0000_01b3), n + 1))
}

/// A tile's pictures with their records drawn, as the game draws them.
fn drawn_tile(b: &Pictures, low: bool) -> Vec<MeshObject> {
    let origin = world_bake::build_origin(&b.frame, tile(b));
    let mut all: Vec<MeshObject> = b.chunks(tile(b), low).unwrap().values().cloned().collect();
    all.iter_mut().for_each(|o| assert_eq!(world_bake::expand(o, origin), 0));
    all
}

/// The striped set's colours of the ground near (full, low), from the middle and from far, and how many bytes they are:
/// recorded on a708e32e (29 December 2026), before there was a look, on this system alone (`near::EXACT_HERE`).
const BEFORE: [(u64, usize); 4] = [(0xa4ac_3601_a4ea_f262, 0x17_e4dc), (0x61da_cdb7_a1b8_f0a3, 0x3_4554), (0xf8c4_1ffc_fefa_69b2, 0x6_f288), (0xd641_3f82_abd2_16ec, 0x2_c6dc)];

/// Without a look the ground has the colours it had before there was one.
#[test]
fn without_a_look_the_ground_is_as_it_was() {
    let root = striped("look-none");
    let b = Pictures::open_uncached(&root).unwrap();
    let near = [false, true].map(|low| colours(drawn_tile(&b, low).iter()));
    let far = [cell(), cell().parent(FAR_LEVEL)].map(|c| colours([b.distant(c).unwrap()].iter()));
    let now = [near[0], near[1], far[0], far[1]];
    assert!(now.iter().all(|n| n.1 > 1000), "{now:?}");
    assert!(!EXACT_HERE || now == BEFORE, "{now:#x?}");
    std::fs::remove_dir_all(root).unwrap();
}

/// A places' file of one area over the whole brick, with every kind of ground, the slopes' green and the steep earth in
/// this colour, whole.
pub(crate) fn all_of(rgb: &str) -> String {
    use crate::area_look::tests::{entry, square, text};
    let colours: Vec<String> = m7_scene::placed::Tone::ALL.iter().map(|t| format!("{:?}: {rgb:?}", t.name())).collect();
    text(&[entry("all", &colours.join(", "), 0.0, &square([0.0; 2], 6000.0))])
}

/// Puts a file of our own part into the set at `root`.
pub(crate) fn put(root: &Path, file: &str, text: &str) {
    let ours = root.join("overrides/ours");
    std::fs::create_dir_all(&ours).unwrap();
    std::fs::write(ours.join(file), text).unwrap();
}

/// How many level triangles of the ground these pictures have, and how many of them in a shade of the channel `k` alone.
/// (Under 150 m: over that the code dries every colour a little.)
fn level(all: &[MeshObject], k: usize) -> [usize; 2] {
    let ground = all.iter().flat_map(|o| o.parts.iter().filter(|p| p.group == 0));
    let all = ground.flat_map(|p| p.nor.iter().zip(p.col.chunks(3)).zip(p.pos.chunks(3)));
    let flat = all.filter(|((n, _), p)| n[1] as f32 > 0.9988 * 32767.0 && p[0][1] < 150.0);
    flat.fold([0; 2], |[n, m], ((_, c), _)| {
        let is = c.iter().all(|c| (0..3).all(|j| if j == k { c[j] >= 236 } else { c[j] == 0 }));
        [n + 1, m + is as usize]
    })
}

#[test]
fn a_bricks_ground_has_the_areas_colour() {
    let root = striped("look-red");
    put(&root, "all.ron", &all_of("FF0000"));
    let b = Pictures::open_uncached(&root).unwrap();
    for low in [false, true] {
        let [n, red] = level(&drawn_tile(&b, low), 0);
        assert!(n > 1000 && red == n, "low {low}: {red} of {n}");
    }
    std::fs::remove_dir_all(root).unwrap();
}

/// A colour that changes is drawn without a new start, from the brick as it is joined and made ready; a tree's model
/// that changes alone leaves the pictures as they are.
#[test]
fn a_changed_colour_is_drawn_without_a_new_start() {
    let root = striped("look-changed");
    put(&root, "all.ron", &all_of("FF0000"));
    let b = Pictures::open_uncached(&root).unwrap();
    let (first, ready) = (b.chunks(tile(&b), true).unwrap(), b.drawn(cell()).unwrap());
    crate::overrides::tests::round_model(&root, [0.8, 0.0, 0.8, 1.0]);
    assert_eq!(crate::overrides::look_again(&root), Ok(true));
    assert!(Arc::ptr_eq(&first, &b.chunks(tile(&b), true).unwrap()), "a tree's model alone changed");
    put(&root, "all.ron", &all_of("0000FF"));
    assert_eq!(crate::overrides::look_again(&root), Ok(true));
    let [n, blue] = level(&drawn_tile(&b, true), 2);
    assert!(n > 1000 && blue == n, "{blue} of {n}");
    assert!(Arc::ptr_eq(&ready, &b.drawn(cell()).unwrap()), "the brick was made ready again");
    // (the pictures of before are let go)
    assert!(b.chunks.lock().unwrap().iter().all(|h| !matches!(h.1.get(), Some(Ok(c)) if Arc::ptr_eq(c, &first))));
    // And without the file it has the code's colours again.
    std::fs::remove_file(root.join("overrides/ours/all.ron")).unwrap();
    assert_eq!(crate::overrides::look_again(&root), Ok(true));
    assert!(b.look().is_none());
    assert!(!EXACT_HERE || colours(drawn_tile(&b, true).iter()) == BEFORE[1]);
    std::fs::remove_dir_all(root).unwrap();
}

/// What a thread builds that began under the look before is in no picture of the new one.
#[test]
fn a_square_begun_under_the_look_before_is_not_read() {
    let root = striped("look-late-square");
    put(&root, "all.ron", &all_of("FF0000"));
    let b = Pictures::open_uncached(&root).unwrap();
    let (d, c, red) = (b.drawn(cell()).unwrap(), tile(&b), b.look());
    put(&root, "all.ron", &all_of("0000FF"));
    assert_eq!(crate::overrides::look_again(&root), Ok(true));
    b.drawing(&d, c, &red, |s| d.help(&b.frame, b.face, c, true, CHUNK_LEVEL, s, || false));
    assert!(!d.squares.lock().unwrap().is_empty());
    let [n, blue] = level(&drawn_tile(&b, true), 2);
    assert!(n > 1000 && blue == n, "{blue} of {n}");
    std::fs::remove_dir_all(root).unwrap();
}

/// A region none of the areas concerns has no look: nothing is asked as its ground is coloured.
#[test]
fn an_area_elsewhere_gives_a_region_no_look() {
    use crate::area_look::tests::{entry, text};
    let root = striped("look-elsewhere");
    let far = [[10.0, 10.0], [10.0, 10.1], [10.1, 10.1]];
    put(&root, "far.ron", &text(&[entry("far", "\"rock\": \"FF0000\"", 0.0, &far)]));
    let b = Pictures::open_uncached(&root).unwrap();
    assert!(b.look().is_none() && !b.overrides().look.is_empty());
    std::fs::remove_dir_all(root).unwrap();
}

/// Another colour changes nothing but the colour: the same triangles, and in each, on the slopes too, as much of the one as
/// there was of the other, the rest (the ochre of the hillsides, the terraces' walls) as it was. (Colours that no shade takes
/// over the brightest there is.)
#[test]
fn one_colour_for_another_changes_nothing_else() {
    let root = striped("look-exchanged");
    put(&root, "all.ron", &all_of("C00000"));
    let b = Pictures::open_uncached(&root).unwrap();
    for low in [false, true] {
        put(&root, "all.ron", &all_of("C00000"));
        let _ = crate::overrides::look_again(&root);
        let red = drawn_tile(&b, low);
        put(&root, "all.ron", &all_of("0000C0"));
        assert_eq!(crate::overrides::look_again(&root), Ok(true));
        let blue = drawn_tile(&b, low);
        let (mut mixed, mut all) = (0, 0);
        for (p, q) in red.iter().zip(&blue).flat_map(|(p, q)| p.parts.iter().zip(&q.parts)) {
            assert!(p.group == q.group && p.pos == q.pos && p.nor == q.nor);
            for (c, d) in p.col.iter().zip(&q.col) {
                let [r, g, b] = [0, 1, 2].map(|k| c[k] as i32 - d[k] as i32);
                assert!(g.abs() <= 1 && (r + b).abs() <= 2 && r >= 0, "group {}: {c:?} and {d:?}", p.group);
                all += (r > 0) as usize;
                mixed += (r > 0 && c[1] > 2) as usize;
            }
        }
        assert!(all > 10_000 && mixed > 1000 && mixed < all, "low {low}: {mixed} of {all}");
    }
    std::fs::remove_dir_all(root).unwrap();
}

/// The made-up area in the game (`tools/test-made-up-area.sh` bakes it): the grass of its meadow has the area's blue, all of
/// it from 40 m inside the outline and as much as the fade gives before that, near and from the middle; outside of it, and
/// where something else than grass lies, the ground has the colours of the same set without that file.
#[test]
#[ignore = "reads the made-up area's bricks: M7_MADE_UP and M7_MADE_UP_UNCOLOURED"]
fn the_made_up_meadow_is_blue() {
    let area = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/made-up-area/expected.json");
    let want: serde_json::Value = serde_json::from_slice(&std::fs::read(area).unwrap()).unwrap();
    let want = &want["meadow"];
    let at = |k: &str| [0, 1].map(|n| want[k][n].as_f64().unwrap());
    let (sw, ne, fade) = (at("south_west"), at("north_east"), want["fade"].as_f64().unwrap());
    let rgb = u32::from_str_radix(want["grass"].as_str().unwrap(), 16).unwrap().to_be_bytes();
    let blue = [1, 2, 3].map(|k| rgb[k] as f32 / 255.0);
    let grass = road_view::cover_rgb(m7_scene::Cover::Grass);
    let xyz = |p: [f64; 2]| m7_scene::s2cell::xyz_of_latlon(p[0], p[1]);
    let mid = [0.5 * (sw[0] + ne[0]), 0.5 * (sw[1] + ne[1])];
    let [with, without] = ["M7_MADE_UP", "M7_MADE_UP_UNCOLOURED"].map(|set| {
        let root = PathBuf::from(std::env::var(set).expect(set));
        let b = of(&crate::world_bricks::of(&root, Cell::of_latlon(mid[0], mid[1], BRICK_LEVEL)).unwrap());
        let p = b.frame.local_of(xyz(mid));
        let tile = b.frame.cell(p[0], p[1], TILE_LEVEL);
        let origin = world_bake::build_origin(&b.frame, tile);
        let mut near: Vec<MeshObject> = b.chunks(tile, false).unwrap().values().cloned().collect();
        near.iter_mut().for_each(|o| assert_eq!(world_bake::expand(o, origin), 0));
        (b.clone(), near, b.distant(tile.parent(MID_LEVEL)).unwrap())
    });
    let f = with.0.frame;
    // How far inside the meadow a place is [m] (its sides run along the compass's lines).
    let inside = |x: f64, z: f64| {
        let p = m7_scene::s2cell::latlon_of_xyz(f.xyz(x, z));
        let m = [111_170.0, 111_320.0 * p[0].to_radians().cos()];
        (0..2).map(|k| ((p[k] - sw[k]).min(ne[k] - p[k])) * m[k]).fold(f64::INFINITY, f64::min)
    };
    let pairs = |a: &[MeshObject], b: &[MeshObject]| -> [usize; 3] {
        let (mut whole, mut fading, mut same) = (0, 0, 0);
        for (o, (p, q)) in a.iter().zip(b).flat_map(|(o, u)| o.parts.iter().zip(&u.parts).map(move |s| (o, s))) {
            assert!(p.group == q.group && p.pos == q.pos);
            for ((pos, c), d) in p.pos.chunks(3).zip(p.col.chunks(3)).zip(q.col.chunks(3)) {
                let at = [0, 2].map(|k| o.reference[k] + pos.iter().map(|v| v[k] as f64).sum::<f64>() / 3.0);
                let d_in = inside(at[0], at[1]);
                // (level grass: a shade of the code's, which the hillsides' green has no part in)
                let by = d[0][0] as f32 / 255.0 / grass[0];
                let is_grass = (0..3).all(|k| (d[0][k] as f32 - 255.0 * by * grass[k]).abs() < 1.6) && (0.9..1.1).contains(&by);
                // (one cut on a cell's side has the colour of the whole one, whose middle is not known here)
                let node = |v: f64| (v / 2.0 - (v / 2.0).round()).abs() < 1e-3;
                let cut = pos.iter().any(|v| !node(o.reference[0] + v[0] as f64) || !node(o.reference[2] + v[2] as f64));
                if p.group != 0 || !is_grass || d_in < -0.5 || cut {
                    if d_in < -20.0 || d_in < -0.5 && !cut {
                        assert_eq!(c, d, "{d_in:.1} m outside");
                        same += 1;
                    }
                    continue;
                }
                let w = crate::blend::smooth01((d_in.max(0.0) / fade) as f32);
                let to = (0..3).map(|k| 255.0 * by * (grass[k] + (blue[k] - grass[k]) * w));
                assert!(to.zip(c[0]).all(|(t, c)| (t - c as f32).abs() < 4.0), "{d_in:.1} m inside: {c:?}, from {d:?}");
                (whole, fading) = (whole + (w == 1.0) as usize, fading + (w > 0.05 && w < 0.95) as usize);
            }
        }
        [whole, fading, same]
    };
    let near = pairs(&with.1, &without.1);
    println!("near: {near:?} triangles whole, fading and outside");
    assert!(near.iter().all(|n| *n > 100), "{near:?}");
    // (from the middle there is a node every 64 m: it changed inside, and nowhere away from it)
    let far = with.2.parts[0].col.iter().zip(&without.2.parts[0].col).zip(&with.2.parts[0].pos);
    let mut changed = 0;
    for ((c, d), pos) in far {
        let d_in = inside(with.2.reference[0] + pos[0] as f64, with.2.reference[2] + pos[2] as f64);
        assert!(d_in > -1.5 * MID_CELL || c == d, "{d_in:.1} m outside");
        changed += (c != d) as usize;
    }
    assert!(changed > 0);
}

/// What an area costs the building of pictures: printed, on a quiet machine, for the brick that holds `M7_AT` (latitude,
/// longitude) of the set of `M7_WORLD`. Without a look, with the repository's places' files, and under an area of as many
/// corners as an outline may have: one far round the brick, and one whose outline runs to and fro through it.
#[test]
#[ignore = "a timing: reads a set of bricks: M7_WORLD, M7_AT"]
fn what_an_area_costs() {
    use crate::area_look::tests::{entry, text};
    use crate::area_look::Areas;
    use std::time::Instant;
    let root = crate::world_fetch::home().expect("M7_WORLD: a set of bricks");
    let at: Vec<f64> = std::env::var("M7_AT").expect("M7_AT").split(',').map(|v| v.parse().unwrap()).collect();
    let brick = Cell::of_latlon(at[0], at[1], BRICK_LEVEL);
    let b = of(&crate::world_bricks::of(&root, brick).unwrap());
    let t = Instant::now();
    b.full(brick).unwrap();
    println!("the brick joined: {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
    let ours = crate::overrides::places_for(Some(&crate::overrides::tests::assets().join("overrides")), &root).0;
    // (degrees of latitude to each side; a jagged ring goes in and out at every corner)
    let ring = |r: &dyn Fn(usize) -> f64| {
        let ring: Vec<[f64; 2]> = (0..4096).map(|i| (r(i), (i as f64 / 4096.0 * std::f64::consts::TAU).sin_cos())).map(|(r, (s, c))| [at[0] + r * s, at[1] + 1.4 * r * c]).collect();
        m7_scene::placed::of(&text(&[entry("ring", "\"rock\": \"BEBCB4\", \"steep\": \"B9B5AA\", \"paved\": \"7C7875\"", 40.0, &ring)])).unwrap()
    };
    let (round, jagged) = (ring(&|_| 0.2), ring(&|i| if i % 2 == 0 { 0.017 } else { 0.006 }));
    let of = |a: Areas| {
        let t = Instant::now();
        let look = AreaLook::of(&a, &b.frame, b.cell);
        println!("a look made: {:.2} ms, its grids {:.0} kB", t.elapsed().as_secs_f64() * 1e3, look.grids() as f64 / 1e3);
        Some(Arc::new(look))
    };
    let looks = [
        ("no look", None),
        ("the repository's", of(Areas::of(ours.files.iter().map(|(n, f)| (n.as_str(), &f.1.look[..]))))),
        ("4,096 corners round it", of(Areas::of([("round", &round.look[..])]))),
        ("4,096 corners through it", of(Areas::of([("jagged", &jagged.look[..])]))),
    ];
    let d = b.drawn(brick).unwrap();
    let tiles: Vec<Cell> = brick.children(TILE_LEVEL - BRICK_LEVEL).collect();
    let mid = brick;
    let far = brick.parent(FAR_LEVEL);
    // (in turn, so that whatever else the machine does falls on all of them; the first round is not counted)
    let mut took = vec![[0.0; 4]; looks.len()];
    let mut tris = vec![[0usize; 2]; looks.len()];
    const ROUNDS: usize = 3;
    for round in 0..=ROUNDS {
        for (n, (_, look)) in looks.iter().enumerate() {
            for (k, low) in [true, false].into_iter().enumerate() {
                d.squares.lock().unwrap().clear();
                let t = Instant::now();
                let all: Vec<_> = tiles.iter().map(|c| b.build_cells(*c, low, CHUNK_LEVEL, look).unwrap()).collect();
                took[n][k] += if round > 0 { t.elapsed().as_secs_f64() } else { 0.0 };
                tris[n][k] = all.iter().flat_map(|a| a.values()).map(|o| o.triangles() + o.grids.iter().map(|g| g.tris.len()).sum::<usize>()).sum();
            }
            for (k, c) in [mid, far].into_iter().enumerate() {
                let t = Instant::now();
                b.distant_in(c, look, None).unwrap();
                took[n][2 + k] += if round > 0 { t.elapsed().as_secs_f64() } else { 0.0 };
            }
        }
    }
    for (n, (name, _)) in looks.iter().enumerate() {
        let [low, high, mid, far] = took[n].map(|t| t / ROUNDS as f64 * 1e3);
        let of = |k: usize| 100.0 * (took[n][k] / took[0][k] - 1.0);
        println!("{name}: the brick's pictures low {low:.0} ms ({:+.1} %), high {high:.0} ms ({:+.1} %); a mid {mid:.0} ms ({:+.1} %), a far {far:.0} ms ({:+.1} %); {} and {} triangles", of(0), of(1), of(2), of(3), tris[n][0], tris[n][1]);
        // (a colour adds no triangle; the repository's files give beds too, which `low` does not draw)
        assert_eq!(tris[n][0], tris[0][0]);
        assert!(tris[n][1] == tris[0][1] || *name == "the repository's");
    }
}
