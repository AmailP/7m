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
