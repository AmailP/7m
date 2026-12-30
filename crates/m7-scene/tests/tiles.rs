//! A felt tile answers as the whole scene does (the design's "tile equals whole",
//! docs/superpowers/specs/2026-12-19-world-scene-design.md, 11.2): every tile of a made-up town
//! (`made::town`), cut out of its brick as the game cuts it (`world::recut` of `world::cut_in`),
//! against the whole scene, at points every `M7_CUT_STEP` m (default 7) over its cell and every
//! 0.5 m along its edges, bit for bit.

mod made;

use m7_scene::format::{prop, Prop};
use m7_scene::s2cell::Cell;
use m7_scene::world::{self, s2frame};
use m7_scene::{Scene, SceneTerrain};

/// How far beyond its cell a brick's content, and its ground, reach [m] (made up here).
const MARGINS: [f64; 2] = [32.0, 128.0];

#[test]
fn tiles_answer_as_the_whole() {
    let whole = &made::town().0;
    assert!(!whole.railway.is_empty() && !whole.walls.is_empty() && !whole.paint.is_empty());
    check(whole, 2);
}

/// A no-exit sign names its street by its place among the scene's roads: the same street in every cut, and none where the
/// cut has not that street.
#[test]
fn a_cut_scenes_signs_name_their_streets() {
    let mut whole = made::town().0.clone();
    whole.props = whole.roads.iter().enumerate().flat_map(|(i, r)| r.samples.iter().step_by(20).map(move |q| Prop { kind: prop::NO_EXIT, p: [q.p[0], q.y, q.p[1]], yaw: 0.0, value: i as f32 })).collect();
    let (mut moved, mut none) = (0, 0);
    for cell in world::tile_cells(&whole) {
        let part = world::cut_in(&whole, cell, world::MARGIN, world::GROUND_MARGIN);
        // (the same cut from a larger one, as the game makes it from a brick)
        let brick = world::cut_in(&whole, cell.parent(m7_scene::places::BRICK_LEVEL), world::MARGIN, world::GROUND_MARGIN);
        for part in [&part, &world::recut(&brick, cell, world::MARGIN)] {
            for p in &part.props {
                assert!(p.value >= 0.0, "{p:?} names no road");
                // (two roads that meet have a sign each at one place)
                let street = part.world.roads[p.value as usize].id;
                assert!(whole.props.iter().any(|w| w.p == p.p && w.value == street as f32), "{p:?} names road {street}");
                moved += usize::from(p.value != street as f32);
            }
        }
        // (a sign here of a street that is not)
        let Some(absent) = (0..whole.roads.len()).find(|i| part.world.roads.iter().all(|r| r.id != *i as u32)) else { continue };
        let Some(here) = part.props.first() else { continue };
        let alone = Scene { props: vec![Prop { value: absent as f32, ..here.clone() }], ..whole.clone() };
        let part = world::cut_in(&alone, cell, world::MARGIN, world::GROUND_MARGIN);
        assert_eq!([part.props[0].value, world::recut(&part, cell, world::MARGIN).props[0].value], [-1.0; 2]);
        none += 1;
    }
    assert!(moved > 0 && none > 0, "{moved} {none}");
}

fn check(whole: &Scene, at_least: usize) {
    let step: f64 = std::env::var("M7_CUT_STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(7.0);
    let t0 = std::time::Instant::now();
    let wt = SceneTerrain::new(whole);
    let cells = world::tile_cells(whole);
    assert!(cells.len() >= at_least, "{}", cells.len());
    let mut bricks: Vec<Cell> = cells.iter().map(|c| c.parent(m7_scene::places::BRICK_LEVEL)).collect();
    bricks.sort();
    bricks.dedup();
    // (the map's own numbers of its roads, as the join puts them down: a cut names a road by its place in the list)
    let keys: Vec<u32> = whole.world.roads.iter().map(|p| p.id).collect();
    assert_eq!(keys.len(), whole.roads.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(4);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&brick) = bricks.get(k) else { break };
                let mut part = world::cut_in(whole, brick, MARGINS[0], MARGINS[1]);
                // (its roads by their own numbers, as a scene brick's)
                world::keyed_pieces(&mut part, &keys);
                for &cell in cells.iter().filter(|c| brick.contains(**c)) {
                    let tile = world::recut(&part, cell, world::MARGIN);
                    let c = compare(&wt, &tile, &SceneTerrain::new(&tile), cell, step, 0.5);
                    results.lock().unwrap().push((cell, c));
                }
            });
        }
    });
    let mut r = results.into_inner().unwrap();
    r.sort_by_key(|x| x.0);
    assert_eq!(r.len(), cells.len());
    let (points, differ) = r.iter().fold((0, 0), |(p, d), x| (p + x.1.points, d + x.1.differ));
    eprintln!("{}: {} tiles of {} bricks, {points} points compared in {:.0} s, {differ} differ", whole.name, cells.len(), bricks.len(), t0.elapsed().as_secs_f64());
    for (cell, c) in r.iter().filter(|x| x.1.differ > 0) {
        eprintln!("tile {cell}: {} of {} points differ", c.differ, c.points);
        for l in &c.first {
            eprintln!("  {l}");
        }
    }
    assert!(points > 0);
    assert_eq!(differ, 0);
}

/// What differed between a tile's surface and the whole area's, at the points checked.
#[derive(Debug, Default)]
struct Comparison {
    points: usize,
    differ: usize,
    /// The first few differences, described.
    first: Vec<String>,
}

/// Compare a tile's surface with the whole area's at points of the tile's cell: a grid
/// every `step` m over the cell and points every `edge_step` m along its edges (each point
/// taken by the cell the partition gives it). At each: the top height, the level and the
/// ground (friction, soil) felt at four heights, the land cover, and the roads located
/// there (by the road's own number, `road_keys`, segment, parameter, station, offset and distance beyond).
/// Bit for bit.
fn compare(whole: &SceneTerrain, tile_scene: &Scene, tile: &SceneTerrain, cell: Cell, step: f64, edge_step: f64) -> Comparison {
    use m7_physics::Terrain;
    let f = s2frame(tile_scene).expect("a world tile");
    let pieces = &tile_scene.world.roads;
    let mut pts = Vec::new();
    let bb = f.bbox(cell);
    let nx = ((bb[1] - bb[0]) / step).ceil() as usize;
    let nz = ((bb[3] - bb[2]) / step).ceil() as usize;
    for k in 0..=nz {
        for i in 0..=nx {
            pts.push([bb[0] + i as f64 * step, bb[2] + k as f64 * step]);
        }
    }
    let c = f.corners(cell);
    for e in 0..4 {
        let (a, b) = (c[e], c[(e + 1) % 4]);
        let n = ((a[0] - b[0]).hypot(a[1] - b[1]) / edge_step).ceil() as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            pts.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    let mut out = Comparison::default();
    for p in pts {
        let [x, z] = p;
        if f.cell(x, z, cell.level) != cell {
            continue;
        }
        out.points += 1;
        let mut what = Vec::new();
        let (h0, h1) = (whole.height(x, z), tile.height(x, z));
        if h0.to_bits() != h1.to_bits() {
            what.push(format!("height {h0} / {h1}"));
        }
        for y in [h0 + 0.3, whole.natural(x, z) + 0.3, h0 - 3.0, -1.0e4] {
            let (a, b) = (whole.height_near(x, z, y), tile.height_near(x, z, y));
            if a.to_bits() != b.to_bits() {
                what.push(format!("height near {y:.2}: {a} / {b}"));
            }
            let (a, b) = (whole.ground_near(x, z, y), tile.ground_near(x, z, y));
            if format!("{a:?}") != format!("{b:?}") {
                what.push(format!("ground near {y:.2}: {a:?} / {b:?}"));
            }
        }
        let (a, b) = (whole.cover_at(x, z), tile.cover_at(x, z));
        if a != b {
            what.push(format!("cover {a:?} / {b:?}"));
        }
        let key = |h: &m7_scene::terrain::Hit, map: &dyn Fn(usize, usize) -> (usize, usize)| {
            let (r, s) = map(h.road, h.seg);
            (r, s, h.t.to_bits(), h.s.to_bits(), h.d.to_bits(), h.beyond.to_bits())
        };
        let mut ha: Vec<_> = whole.hits(x, z).iter().flatten().map(|h| key(h, &|r, s| (whole.piece(r).id as usize, s))).collect();
        let mut hb: Vec<_> = tile.hits(x, z).iter().flatten().map(|h| key(h, &|r, s| (pieces[r].id as usize, s + pieces[r].first as usize))).collect();
        ha.sort();
        hb.sort();
        if ha != hb {
            what.push(format!("hits {ha:?} / {hb:?}"));
        }
        if !what.is_empty() {
            out.differ += 1;
            if out.first.len() < 12 {
                out.first.push(format!("({x:.3}, {z:.3}): {}", what.join("; ")));
            }
        }
    }
    out
}
