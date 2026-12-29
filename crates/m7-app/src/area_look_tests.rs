//! The look of the ground by area (`area_look`) on a made-up set of bricks: the pictures of a brick and the distant
//! ground. It lies under `world_bricks`, whose pictures it reads.

use super::*;
use crate::made::{cell, middle};
use crate::near::EXACT_HERE;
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
fn tile(b: &Bricks) -> Cell {
    let m = middle(cell());
    b.frame.cell(m[0] + 300.0, m[1] + 300.0, TILE_LEVEL)
}

/// The colours of the ground of these pictures, folded.
fn colours<'a>(all: impl Iterator<Item = &'a MeshObject>) -> (u64, usize) {
    let of = all.flat_map(|o| o.parts.iter().filter(|p| p.group == 0)).flat_map(|p| &p.col).flatten();
    of.fold((0xcbf2_9ce4_8422_2325, 0), |(h, n), v| ((h ^ u64::from(*v)).wrapping_mul(0x0000_0100_0000_01b3), n + 1))
}

/// A tile's pictures with their records drawn, as the game draws them.
fn drawn_tile(b: &Bricks, low: bool) -> Vec<MeshObject> {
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
    let b = Bricks::open_uncached(&root).unwrap();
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
    let b = Bricks::open_uncached(&root).unwrap();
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
    let b = Bricks::open_uncached(&root).unwrap();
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
    let b = Bricks::open_uncached(&root).unwrap();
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
    let b = Bricks::open_uncached(&root).unwrap();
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
    let b = Bricks::open_uncached(&root).unwrap();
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
