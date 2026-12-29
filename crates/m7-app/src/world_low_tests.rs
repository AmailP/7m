//! What `low` draws of the world in a frame, counted without a window as `--bench` counts it, against the
//! budget's limit (`bench::BUDGET_TRIS_LIMIT`): in the made-up town and country, and, asked for by name, round
//! four places of a real set. With the landmarks, which a view of their own draws (`landmarks_view`).
//!
//! The camera is the chase camera (the longest of the cars) of a car on a road, each way, every `STEP` metres
//! of every road within reach of a place. A mesh counts when its box meets the camera's view from side to side
//! (62 degrees high at 16:9, `camera.rs`) and its middle is within its group's visibility range
//! (`stream::style_chunk_entity`), both on the ground. Counted too much: no top or
//! bottom of the view, no hill in the way, a sea all round. Counted too little: what stays shown behind a car
//! that has just turned round, a ghost car, and a run's flag, board and cones.

use super::*;
use crate::place::{Area, Chosen};
use crate::quality::Preset;
use crate::world_bake::{CHUNK_LEVEL, FAR_LEVEL, LAKE_GROUP, MID_LEVEL};
use crate::world_bricks::Bricks;
use m7_scene::world::TILE_LEVEL;

const STEP: f64 = 10.0;
/// What is drawn beside the world [triangles]: the driven car (9,000, the most a car's file may hold,
/// `model_files`' tests), who drives it (340, the figure's file), and `low`'s 800 skid marks and 40 puffs of
/// smoke, two triangles each; rounded up.
const OTHER: usize = 12_000;

/// A mesh as the renderer culls it: its draw group, its triangles, its box on the ground.
type Drawn = (u8, usize, Area);
/// A chunk: drawn whole, and in bricks if it is ever near.
type Chunk = (Vec<Drawn>, Vec<(Place, Drawn)>);
/// A distant object: its patches (the cell each lies in) and its lakes.
type Distant = (Vec<(u64, usize, Area)>, Option<(usize, Area)>);

fn around(at: [f64; 3], pts: &[[f32; 3]]) -> Area {
    let none = [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    pts.iter().fold(none, |b, v| {
        let (x, z) = (at[0] + v[0] as f64, at[2] + v[2] as f64);
        [b[0].min(x), b[1].max(x), b[2].min(z), b[3].max(z)]
    })
}

fn both(a: Area, b: Area) -> Area {
    [
        a[0].min(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].max(b[3]),
    ]
}

/// Whether the box `r` meets the view: the wedge of half-angle `half` from `cam` along `dir` (unit).
fn seen(cam: [f64; 2], dir: [f64; 2], half: f64, r: Area) -> bool {
    if (r[0]..=r[1]).contains(&cam[0]) && (r[2]..=r[3]).contains(&cam[1]) {
        return true;
    }
    let corners = [[r[0], r[2]], [r[1], r[2]], [r[1], r[3]], [r[0], r[3]]];
    let inside = |q: &[f64; 2]| {
        let (dx, dz) = (q[0] - cam[0], q[1] - cam[1]);
        dx * dir[0] + dz * dir[1] >= half.cos() * dx.hypot(dz)
    };
    // (or one of the wedge's two edges goes through it)
    let crosses = |a: f64| {
        let d = [
            dir[0] * a.cos() - dir[1] * a.sin(),
            dir[0] * a.sin() + dir[1] * a.cos(),
        ];
        let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
        for j in 0..2 {
            let (p, q) = ((r[2 * j] - cam[j]) / d[j], (r[2 * j + 1] - cam[j]) / d[j]);
            t0 = t0.max(p.min(q));
            t1 = t1.min(p.max(q));
        }
        t0 <= t1
    };
    corners.iter().any(inside) || crosses(half) || crosses(-half)
}

/// `of` each of `list` on all cores.
fn each<K: Copy + Sync, V: Send>(list: &[K], of: impl Fn(K) -> V + Sync) -> Vec<(K, V)>
where
    K: Send,
{
    let (next, out) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(|| {
                while let Some(&k) = list.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let v = of(k);
                    out.lock().unwrap().push((k, v));
                }
            });
        }
    });
    out.into_inner().unwrap()
}

fn chunk_of(b: &Bricks, c: Cell, cut: bool) -> Chunk {
    let origin = crate::world_bake::build_origin(&b.frame, c);
    let (at, whole) = whole_read(b, b.chunk(c, Kind::ChunkLow).unwrap(), origin, &c.token());
    let flat = |bb: Aabb| {
        let (lo, hi) = (bb.min(), bb.max());
        [
            at[0] + lo.x as f64,
            at[0] + hi.x as f64,
            at[2] + lo.z as f64,
            at[2] + hi.z as f64,
        ]
    };
    let whole = whole
        .into_iter()
        .map(|(g, _, n, bb)| (g, n, flat(bb)))
        .collect();
    if !cut {
        return (whole, Vec::new());
    }
    let (_, _, at, parts) = cut_read(b, c, origin, (Preset::Low, 0));
    let of = |m: &Mesh| match m.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) => around(at, p),
        _ => panic!("a brick without corners"),
    };
    (
        whole,
        parts
            .unwrap()
            .into_iter()
            .map(|(p, g, m, n)| (p, (g, n, of(&m))))
            .collect(),
    )
}

fn distant_of(b: &Bricks, c: Cell) -> Distant {
    let o = b.distant(c).unwrap();
    let patches = o.parts.first().map_or(Vec::new(), |p| {
        let of = |&(from, n, id): &(u32, u32, u64)| {
            (
                id,
                n as usize,
                around(
                    o.reference,
                    &p.pos[3 * from as usize..3 * (from + n) as usize],
                ),
            )
        };
        p.ranges.iter().map(of).collect()
    });
    let lakes = o
        .parts
        .iter()
        .find(|p| p.group == LAKE_GROUP)
        .map(|p| (p.triangles(), around(o.reference, &p.pos)));
    (patches, lakes)
}

/// The most triangles `low` draws from a car on the roads within `reach` of `middle`, and from where.
fn most(b: &Bricks, middle: [f64; 2], reach: f64) -> (usize, String) {
    let off = |a: [f64; 2], c: [f64; 2]| (a[0] - c[0]).hypot(a[1] - c[1]);
    let about = |p: [f64; 2], r: f64| [p[0] - r, p[0] + r, p[1] - r, p[1] + r];
    // The cars: each way along every road, `STEP` apart (a road two bricks hold, once).
    let mut cars: BTreeMap<[i64; 4], ([f64; 2], [f64; 2])> = BTreeMap::new();
    for brick in b.frame.cells_in(
        about(middle, reach),
        crate::world_bricks::BRICK_LEVEL,
        1000.0,
    ) {
        if b.identity(brick) == 0 {
            continue;
        }
        for q in b
            .full(brick)
            .unwrap()
            .scene
            .roads
            .iter()
            .flat_map(|r| &r.samples)
        {
            if off(q.p, middle) > reach {
                continue;
            }
            for d in [[q.n[1], -q.n[0]], [-q.n[1], q.n[0]]] {
                let key = [q.p[0] / STEP, q.p[1] / STEP, 2.0 * d[0], 2.0 * d[1]]
                    .map(|v| v.round() as i64);
                cars.entry(key).or_insert((q.p, d));
            }
        }
    }
    let cars: Vec<_> = cars.into_values().collect();
    assert!(cars.len() > 20, "{} places on a road", cars.len());

    let level = Preset::Low.level();
    let near = level.near.expect("near detail with a reach");
    let (load, unload) = Preset::Low.radii();
    let dist = |c: Cell, p: [f64; 2]| crate::world_store::dist_to(&b.frame, c, p);
    // (as near as a brick is ever drawn on its own, and kept so)
    let open = crate::place::OPEN.max(near as f64 + crate::choice::HYSTERESIS);
    let there = |level: u8, r: f64, step: f64| -> Vec<Cell> {
        b.frame.cells_in(about(middle, reach + r), level, step)
    };
    let mut chunks = there(CHUNK_LEVEL, unload, 100.0);
    chunks.retain(|c| b.identity(c.parent(TILE_LEVEL)) != 0 && dist(*c, middle) <= reach + unload);
    // (tile by tile, as the pictures are built)
    chunks.sort_by_key(|c| (c.parent(TILE_LEVEL), c.id()));
    let chunks: Vec<(Cell, Chunk)> = each(&chunks, |c| {
        chunk_of(b, c, cars.iter().any(|q| dist(c, q.0) <= open))
    });
    // The landmarks: each part's triangles and its box, and the chunk under its foot.
    let mut landmarks: Vec<(u64, usize, Area)> = Vec::new();
    for brick in there(crate::world_bricks::BRICK_LEVEL, unload, 1000.0) {
        if b.identity(brick) == 0 {
            continue;
        }
        for s in &b.full(brick).unwrap().landmarks {
            let c = b.frame.cell(s.at.foot[0], s.at.foot[2], CHUNK_LEVEL);
            let drawn = crate::placed::triangles(s.part(), &s.at, false).corners;
            let near = |p: &[f64; 3]| [p[0] - s.at.foot[0], 0.0, p[2] - s.at.foot[2]].map(|v| v as f32);
            let pts: Vec<[f32; 3]> = drawn.iter().map(near).collect();
            landmarks.push((c.id(), drawn.len() / 3, around(s.at.foot, &pts)));
        }
    }
    let mut mids = there(MID_LEVEL, MID_SHOW, 1000.0);
    mids.retain(|c| b.identity(*c) != 0);
    let mids = each(&mids, |c| distant_of(b, c));
    let fars: Vec<Cell> = b.far_cells().into_iter().map(|c| c.0).collect();
    assert!(fars.iter().all(|c| c.level == FAR_LEVEL));
    let fars = each(&fars, |c| distant_of(b, c));

    let back = crate::cars::CarKind::ALL
        .iter()
        .map(|c| c.camera().chase_back as f64)
        .fold(0.0, f64::max);
    let half = (31f64.to_radians().tan() * 16.0 / 9.0).atan();
    let sea = (2.0 * SEA_REACH / SEA_CELL).powi(2) as usize * 2;
    let views = each(&cars, |(p, d)| {
        let cam = [p[0] - d[0] * back, p[1] - d[1] * back];
        // (one it has just come into reach of, or came from: a chunk is kept as far as `unload`)
        let before = [p[0] - d[0] * (unload - load), p[1] - d[1] * (unload - load)];
        let (mut ground, mut far) = (0, 0);
        let mut shown = BTreeSet::new();
        for (c, (whole, bricks)) in &chunks {
            if dist(*c, p) > load && (dist(*c, p) > unload || dist(*c, before) > load) {
                continue;
            }
            shown.insert(c.id());
            let chosen = Chosen::default().next(
                bricks.iter().map(|b| &b.0),
                |a, _| {
                    crate::choice::near(a, p, Some(near + crate::choice::HYSTERESIS as f32), false)
                },
                |a| crate::choice::distance(a, p) <= crate::place::OPEN,
            );
            let one = chosen.shows(&Place::whole(b.frame.bbox(*c)));
            // (the rails stand beside the bricks, once a chunk)
            let whole = whole
                .iter()
                .filter(|g| one || g.0 == crate::road_view::LAYER_RAILS);
            for &(g, n, r) in
                whole.chain(bricks.iter().filter(|b| chosen.shows(&b.0)).map(|b| &b.1))
            {
                let mid = [0.5 * (r[0] + r[1]), 0.5 * (r[2] + r[3])];
                if Preset::Low
                    .range(g)
                    .is_none_or(|k| off(mid, cam) <= k as f64 + 240.0)
                    && seen(cam, d, half, r)
                {
                    ground += n;
                }
            }
        }
        let here = landmarks.iter().filter(|l| shown.contains(&l.0) && seen(cam, d, half, l.2));
        let stand: usize = here.map(|l| l.1).sum();
        ground += stand;
        // Distant ground: each object one mesh, of the patches with nothing nearer over them.
        let mut add = |o: &Distant, over: &BTreeSet<u64>| {
            let kept = o.0.iter().filter(|q| !over.contains(&q.0));
            let all = kept.fold(None, |a: Option<(usize, Area)>, q| {
                Some(a.map_or((q.1, q.2), |a| (a.0 + q.1, both(a.1, q.2))))
            });
            far += [all, o.1]
                .into_iter()
                .flatten()
                .filter(|m| seen(cam, d, half, m.1))
                .map(|m| m.0)
                .sum::<usize>();
        };
        let mut over = BTreeSet::new();
        for (c, o) in mids.iter().filter(|m| dist(m.0, p) <= MID_SHOW) {
            over.insert(c.id());
            add(o, &shown);
        }
        for (_, o) in &fars {
            add(o, &over);
        }
        (ground, far, stand)
    });
    let ((p, d), (ground, far, stand)) = *views.iter().max_by_key(|v| v.1.0 + v.1.1).unwrap();
    let all = ground + far + sea + OTHER;
    (
        all,
        format!(
            "{all} triangles of {} at ({:.0}, {:.0}) going ({:.2}, {:.2}): {ground} near ground ({stand} of landmarks), {far} distant, {sea} sea, {OTHER} car and marks; {} views",
            crate::bench::BUDGET_TRIS_LIMIT,
            p[0],
            p[1],
            d[0],
            d[1],
            views.len()
        ),
    )
}

/// The made-up town and country, all of their roads.
#[test]
fn low_keeps_its_budget_in_the_made_up_places() {
    let middle = crate::made::middle(crate::made::cell());
    for (name, root) in [
        ("town", crate::world_folders::town()),
        ("country", crate::world_folders::country()),
    ] {
        let regions = Bricks::regions_uncached(root).unwrap();
        let (n, words) = most(&regions[0], middle, 1500.0);
        println!("low, the made-up {name}: {words}");
        assert!(
            n <= crate::bench::BUDGET_TRIS_LIMIT as usize,
            "{name}: {words}"
        );
    }
}

/// What a landmark's own view draws is counted: the mill's 12 triangles, from where it is seen.
#[test]
fn low_counts_the_landmarks() {
    use crate::landmarks::tests::country_with_mill;
    let middle = crate::made::middle(crate::made::cell());
    let count = |name: &str, mill: bool| {
        // (60 m from the middle, among the roads that are looked at)
        let root = country_with_mill(name, [0.0, 60.0], "Ground", &[]);
        if !mill {
            std::fs::remove_dir_all(root.join("overrides")).unwrap();
        }
        let (n, words) = most(&Bricks::open_uncached(&root).unwrap(), middle, 300.0);
        std::fs::remove_dir_all(root).unwrap();
        println!("{words}");
        (n, words)
    };
    let ((with, says), (without, _)) = (count("low-mill", true), count("low-none", false));
    assert!(says.contains("(12 of landmarks)"), "{says}");
    // (its shapes keep a tree or two off as well: no more than it adds)
    assert!(with <= without + 12, "{with} and {without}");
}

/// The set of `M7_WORLD` within 500 m of each place named in `LOW_NEAR` (split at `;`). Slow.
#[test]
#[ignore]
fn low_keeps_its_budget_round_real_places() {
    let near = std::env::var("LOW_NEAR").expect("LOW_NEAR: names of places in the bricks of M7_WORLD");
    let regions =
        Bricks::regions_uncached(&crate::world_fetch::home().expect("a set of bricks")).unwrap();
    let mut over = Vec::new();
    for name in near.split(';') {
        let at = regions
            .iter()
            .find_map(|b| Some((b, b.directory().places.iter().find(|p| p.name == name)?.p)));
        let (b, p) = at.unwrap_or_else(|| panic!("no place called {name}"));
        let (n, words) = most(b, p, 500.0);
        println!("low, {name}: {words}");
        if n > crate::bench::BUDGET_TRIS_LIMIT as usize {
            over.push(format!("{name}: {words}"));
        }
    }
    assert!(over.is_empty(), "over the limit: {over:#?}");
}
