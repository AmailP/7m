//! The ground set (`m7_scene::ground`) on the baked `tusa-cefalu` scene: the railway's bed
//! built per chunk, the same however it is asked for, and felt by the wheels where it is
//! the ground. Without the baked file (`M7_SCENES` or `assets/scenes`) they print a note
//! and pass.
//!
//! Every recorded scene figure here (counts, places, bands, hashes) is of tusa-cefalu of
//! scene pack 3 (sha256 3ce18890..., `packaging/scenes.txt`); where pack 2 gave another, the
//! text says so. Pack 3's tusa-cefalu is a rebake of the same map with the ground read from
//! the terrain mesh's triangles (pack 2's from the grid bilinearly): its railway, roads and
//! scenery are pack 2's to the bit, its walls' feet and the ground-made walls (retaining,
//! kerbs) follow the new ground.
//!
//!     cargo test --release -p m7-scene --test ground -- --nocapture

use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarParams, Controls, Terrain};
use m7_scene::shapes::DeckFrame;
use m7_scene::shapes::{lane_offset, lane_offset_left};
use m7_scene::ground::{
    deck_fill_quad, kerb_folds, kerb_hull, kerb_on_asphalt, key_of, GroundChunk, GroundTri, Key,
    Part, BALLAST_TOP, CHUNK, FACE, KERB_SEAT, PARAPET, PLATFORM_BACK, PLATFORM_EDGE, PLATFORM_TOP,
    RAIL_OFF, RAIL_TOP, REACH, SHOULDER_HALF, SLEEPER_TOP, XING_HOLD, XING_PIECE,
};
use m7_scene::{Scene, SceneTerrain};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The bakes whose figures these tests record, by the scene file's own checksum (its last
/// 8 bytes, `Scene::write`): the coast road in the metres of its level-5 cell (scene pack
/// 6's), and tusa-cefalu of scene pack 3 (sha256 3ce18890..., `packaging/scenes.txt`), on
/// which main's own ground walls were counted (`FILL_ON_MAIN`).
const PACK6: u64 = 0xbda7_f4f5_bec7_7804;
const PACK3: u64 = 0xa0f2_581f_338b_8b35;

/// The checksum of the tusa-cefalu file `scene` read.
fn bake() -> u64 {
    use std::io::{Read, Seek, SeekFrom};
    let path = std::env::var_os("M7_SCENES")
        .filter(|v| !v.is_empty())
        .map_or_else(|| root().join("assets/scenes"), PathBuf::from)
        .join("tusa-cefalu.m7scene");
    let mut f = std::fs::File::open(&path).expect("the scene file");
    let mut b = [0u8; 8];
    f.seek(SeekFrom::End(-8)).and_then(|_| f.read_exact(&mut b)).expect("its checksum");
    u64::from_le_bytes(b)
}

/// A figure recorded for the bake read (`PACK6`); a bake without one fails,
/// naming its checksum, for its figures to be measured and recorded.
fn recorded<T: Copy>(table: &[(u64, T)]) -> T {
    let b = bake();
    table
        .iter()
        .find(|r| r.0 == b)
        .unwrap_or_else(|| panic!("no figure recorded for the bake {b:#018x}: measure and record it"))
        .1
}

fn scene() -> Option<&'static (Scene, Arc<SceneTerrain>)> {
    static S: OnceLock<Option<(Scene, Arc<SceneTerrain>)>> = OnceLock::new();
    let s = S
        .get_or_init(|| {
            let path = std::env::var_os("M7_SCENES")
                .filter(|v| !v.is_empty())
                .map_or_else(|| root().join("assets/scenes"), PathBuf::from)
                .join("tusa-cefalu.m7scene");
            let Ok(bytes) = std::fs::read(&path) else {
                eprintln!("{} not found: ground set checks skipped", path.display());
                return None;
            };
            let scene = Scene::from_bytes(&bytes).expect("read scene");
            let t = Arc::new(SceneTerrain::new(&scene));
            Some((scene, t))
        })
        .as_ref();
    if s.is_none() {
        // (every test that needs the scene says so, not only the first)
        eprintln!(
            "*** SKIPPED {}: tusa-cefalu.m7scene not found, nothing checked ***",
            std::thread::current()
                .name()
                .unwrap_or("a ground set check")
        );
    }
    s
}

/// A triangle's bits (for exact comparisons).
fn bits(p: &[[f64; 3]; 3]) -> [u64; 9] {
    let mut out = [0u64; 9];
    for (k, q) in p.iter().flatten().enumerate() {
        out[k] = q.to_bits();
    }
    out
}

/// The chunks' sets are the same bits whatever order they are built in and on whichever
/// thread: two terrains, one built in order on this thread, the other in reverse from two
/// threads at once (each asking for every chunk, so that both race for each one); among the
/// chunks compared, one holding each part of the set (kerb, platform, deck, earth, wall top).
#[test]
fn chunks_are_the_same_however_built() {
    let Some((scene, t)) = scene() else { return };
    let keys = t.ground_sets().keys();
    assert!(keys.len() > 50, "{} chunks hold track", keys.len());
    // (every 7th, to keep it short, and the first holding each part of the set; reversed
    // and interleaved in the other)
    let mut pick: Vec<Key> = keys.iter().copied().step_by(7).collect();
    let holds = |k: Key, f: &dyn Fn(Part) -> bool| {
        t.ground_chunk(k)
            .is_some_and(|c| c.tris().iter().any(|g| f(g.part)))
    };
    let kinds: [(&str, &dyn Fn(Part) -> bool); 5] = [
        ("a kerb", &|p| matches!(p, Part::Kerb(_))),
        ("a platform", &|p| matches!(p, Part::Platform(_))),
        ("a deck", &|p| matches!(p, Part::Deck { .. })),
        ("the earth behind a wall", &|p| p == Part::Fill),
        ("a wall's top", &|p| p == Part::WallTop),
    ];
    for (_, f) in &kinds {
        if !pick.iter().any(|&k| holds(k, *f)) {
            if let Some(&k) = keys.iter().find(|&&k| holds(k, *f)) {
                pick.push(k);
            }
        }
    }
    let t2 = SceneTerrain::new(scene);
    std::thread::scope(|s| {
        for _ in 0..2 {
            s.spawn(|| {
                for &k in pick.iter().rev() {
                    // (half the time through a lookup, half through the chunk itself)
                    if k.0 % 2 == 0 {
                        let _ = t2.set_top(
                            k.0 as f64 * CHUNK + 1.0,
                            k.1 as f64 * CHUNK + 1.0,
                            f64::INFINITY,
                        );
                    }
                    let _ = t2.ground_chunk(k);
                }
            });
        }
    });
    // (every part of the set is among them)
    for (name, f) in &kinds {
        assert!(
            pick.iter().any(|&k| holds(k, *f)),
            "no chunk picked holds {name}"
        );
    }
    for &k in &pick {
        let (a, b) = (
            t.ground_chunk(k).expect("chunk"),
            t2.ground_chunk(k).expect("chunk"),
        );
        assert_eq!(a.tris().len(), b.tris().len(), "{k:?}");
        for (p, q) in a.tris().iter().zip(b.tris()) {
            assert_eq!(bits(&p.p), bits(&q.p), "{k:?}");
            assert_eq!((p.part, p.own), (q.part, q.own), "{k:?}");
        }
    }
}

/// The chunks' sets are a function of the scene alone: the same bits on a terrain whose
/// road roughness is off (0) as on one with it as baked (1), so that no setting at the
/// moment a chunk is first asked for (and no test that sets the roughness of a terrain
/// shared with others) changes what is built.
#[test]
fn chunks_do_not_depend_on_the_roughness() {
    let Some((scene, _)) = scene() else { return };
    let (smooth, rough) = (SceneTerrain::new(scene), SceneTerrain::new(scene));
    smooth.set_roughness(0.0);
    rough.set_roughness(1.0);
    let (mut n, mut differ) = (0usize, Vec::new());
    for k in smooth.ground_sets().keys() {
        let (a, b) = (
            smooth.ground_chunk(k).expect("chunk"),
            rough.ground_chunk(k).expect("chunk"),
        );
        n += a.tris().len();
        if a.tris().len() != b.tris().len()
            || a.tris()
                .iter()
                .zip(b.tris())
                .any(|(p, q)| bits(&p.p) != bits(&q.p) || (p.part, p.own) != (q.part, q.own))
        {
            differ.push(k);
        }
    }
    println!("{n} triangles: the same bits with the roughness off and on");
    assert!(differ.is_empty(), "chunks built differently: {differ:?}");
}

/// Every track segment's bed is in the set of every chunk it reaches (every triangle lies
/// within the reach the chunks are listed by, and is in the set of the chunk of each of its
/// corners), and is drawn from exactly one chunk (`own`): the chunk its segment starts in.
#[test]
fn every_segment_in_every_chunk_it_reaches() {
    let Some((scene, t)) = scene() else { return };
    let sets = t.ground_sets();
    let mut per: std::collections::HashMap<Key, (HashSet<[u64; 9]>, usize)> = Default::default();
    for k in sets.keys() {
        let c = t.ground_chunk(k).expect("chunk");
        let set: HashSet<[u64; 9]> = c.tris().iter().map(|g| bits(&g.p)).collect();
        // (the bed's: the kerbs', platforms' and decks' are counted by their own tests)
        let own = c
            .tris()
            .iter()
            .filter(|g| {
                g.own
                    && matches!(
                        g.part,
                        Part::Ballast | Part::Bank | Part::Sleeper | Part::Rail
                    )
            })
            .count();
        per.insert(k, (set, own));
    }
    let (mut n, mut owned) = (0usize, 0usize);
    let mut buf = Vec::new();
    let lines: Vec<_> = scene.railway.iter().filter(|l| l.pts.len() >= 2).collect();
    for (li, l) in lines.iter().enumerate() {
        for si in 0..l.pts.len() - 1 {
            buf.clear();
            sets.segment_tris(t, li, si, &mut buf);
            let (a, b) = (l.pts[si], l.pts[si + 1]);
            let start = key_of(a[0], a[2]);
            for (p, _) in &buf {
                n += 1;
                for q in p {
                    // (within REACH of the segment, and in a cell the coarse map marks:
                    // the triangle, convex, lies within REACH of it too)
                    let d = [b[0] - a[0], b[2] - a[2]];
                    let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
                    let u = (((q[0] - a[0]) * d[0] + (q[2] - a[2]) * d[1]) / l2).clamp(0.0, 1.0);
                    let e = (q[0] - a[0] - u * d[0]).hypot(q[2] - a[2] - u * d[1]);
                    assert!(
                        e <= REACH,
                        "line {li} segment {si}: a corner {e:.2} m from it"
                    );
                    assert!(sets.marked(q[0], q[2]), "line {li} segment {si}: unmarked");
                    let k = key_of(q[0], q[2]);
                    assert!(
                        per.get(&k).is_some_and(|c| c.0.contains(&bits(p))),
                        "line {li} segment {si}: not in chunk {k:?}"
                    );
                }
                assert!(per[&start].0.contains(&bits(p)));
            }
            owned += buf.len();
        }
    }
    let own: usize = per.values().map(|c| c.1).sum();
    assert_eq!(own, owned, "triangles drawn from some chunk against made");
    let (built, bytes) = sets.built();
    println!(
        "{n} triangles of {} lines in {built} chunks, {:.1} MB ({:.2} MB per chunk)",
        lines.len(),
        bytes as f64 / 1e6,
        bytes as f64 / 1e6 / built as f64
    );
}

/// On a chunk's border: the bed at a point on the border is the same from the chunks on
/// both sides, and 1 mm either side of it agrees within 1 mm (on a rail's head and on the
/// shoulders, where it is flat or slopes gently; the points where each such line along
/// the track crosses a border).
#[test]
fn chunk_borders_agree() {
    let Some((scene, t)) = scene() else { return };
    let mut n = 0;
    for (li, l) in scene.railway.iter().enumerate() {
        let m = m7_scene::ground::miters(&l.pts);
        for (i, w) in l.pts.windows(2).enumerate() {
            for d in [RAIL_OFF, -RAIL_OFF, 2.0, -2.2] {
                let a = [w[0][0] + m[i][0] * d, w[0][1], w[0][2] + m[i][1] * d];
                let b = [
                    w[1][0] + m[i + 1][0] * d,
                    w[1][1],
                    w[1][2] + m[i + 1][1] * d,
                ];
                for axis in [0usize, 2] {
                    let (ka, kb) = ((a[axis] / CHUNK).floor(), (b[axis] / CHUNK).floor());
                    if ka == kb {
                        continue;
                    }
                    let edge = ka.max(kb) * CHUNK;
                    let f = (edge - a[axis]) / (b[axis] - a[axis]);
                    let mut p = [
                        a[0] + f * (b[0] - a[0]),
                        a[1] + f * (b[1] - a[1]),
                        a[2] + f * (b[2] - a[2]),
                    ];
                    p[axis] = edge;
                    let ymax = p[1] + 2.0;
                    // (from both chunks)
                    let mut lo = p;
                    lo[axis] = edge - CHUNK * 0.5;
                    let (k0, k1) = (key_of(lo[0], lo[2]), key_of(p[0], p[2]));
                    let (c0, c1) = (
                        t.ground_chunk(k0).expect("chunk"),
                        t.ground_chunk(k1).expect("chunk"),
                    );
                    let (y0, y1) = (c0.top(p[0], p[2], ymax), c1.top(p[0], p[2], ymax));
                    // (on a level crossing the rails are flush with the road: no bed there)
                    if y0.is_none() && y1.is_none() && t.surface(p[0], p[2]).0 == m7_scene::Surface::Asphalt {
                        continue;
                    }
                    let (Some(y0), Some(y1)) = (y0, y1) else {
                        panic!("no bed at the border at {p:?}: {y0:?} {y1:?}")
                    };
                    assert!(
                        (y0.0 - y1.0).abs() < 0.001,
                        "border at {p:?}: {:.4} and {:.4} from either side",
                        y0.0,
                        y1.0
                    );
                    // (where another line's rails and bed run through this one's, a turnout,
                    // the border crosses their steep sides: the same from both chunks, above)
                    if other_track(scene, li, p[0], p[2], p[1]) < SHOULDER_HALF + 1.0 {
                        continue;
                    }
                    let h = |o: f64| {
                        let mut q = p;
                        q[axis] += o;
                        t.set_top(q[0], q[2], ymax).map(|g| g.0)
                    };
                    let (h0, hm, hp) = (h(0.0), h(-0.001), h(0.001));
                    let (Some(h0), Some(hm), Some(hp)) = (h0, hm, hp) else {
                        panic!("no bed by the border at {p:?}: {h0:?} {hm:?} {hp:?}")
                    };
                    assert!(
                        (h0 - hm).abs() < 0.001 && (h0 - hp).abs() < 0.001,
                        "border at {p:?}: {hm:.4} {h0:.4} {hp:.4}"
                    );
                    n += 1;
                }
            }
        }
    }
    assert!(n > 100, "{n} border points");
    println!("{n} points on chunks' borders agree");
}

/// The wheels feel the bed: along every line (every 0.25 m), the felt height at the centre
/// line is the ballast's or a sleeper's top and on each rail the rail's top (within 1 mm),
/// wherever the model's own ground does not stand over the bed there (a cutting, a road,
/// a platform beside it) and no other line's bed reaches (sidings, turnouts): both
/// counted and printed. On a level crossing's asphalt the felt height is the road's: the
/// rails are flush with it, nothing of the bed stands over it; within `XING_HOLD +
/// XING_PIECE` of its asphalt's edge the bed rises from the road to its own height.
#[test]
fn the_bed_is_felt_along_the_track() {
    let Some((scene, t)) = scene() else { return };
    // (each line's segments in 16 m cells, to find another line's bed within its reach)
    let mut cells: std::collections::HashMap<(i32, i32), Vec<(usize, [f64; 2], [f64; 2])>> =
        Default::default();
    for (li, l) in scene.railway.iter().enumerate() {
        for w in l.pts.windows(2) {
            let (a, b) = ([w[0][0], w[0][2]], [w[1][0], w[1][2]]);
            let c = |v: f64| (v / 16.0).floor() as i32;
            for i in c(a[0].min(b[0]) - 3.0)..=c(a[0].max(b[0]) + 3.0) {
                for k in c(a[1].min(b[1]) - 3.0)..=c(a[1].max(b[1]) + 3.0) {
                    cells.entry((i, k)).or_default().push((li, a, b));
                }
            }
        }
    }
    let other = |li: usize, x: f64, z: f64| {
        cells
            .get(&((x / 16.0).floor() as i32, (z / 16.0).floor() as i32))
            .is_some_and(|v| {
                v.iter().any(|&(lj, a, b)| {
                    let d = [b[0] - a[0], b[1] - a[1]];
                    let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
                    let u = (((x - a[0]) * d[0] + (z - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
                    lj != li && (x - a[0] - u * d[0]).hypot(z - a[1] - u * d[1]) < 2.8
                })
            })
    };
    let (mut n, mut checked, mut over, mut shared, mut xing) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    let (mut worst_xing, mut edge) = (0.0f64, 0usize);
    for (li, l) in scene.railway.iter().enumerate() {
        let m = m7_scene::ground::miters(&l.pts);
        for (i, w) in l.pts.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            for k in 0..8 {
                let f = (k as f64 + 0.5) / 8.0;
                let mm = [
                    m[i][0] + f * (m[i + 1][0] - m[i][0]),
                    m[i][1] + f * (m[i + 1][1] - m[i][1]),
                ];
                let c = [
                    a[0] + f * (b[0] - a[0]),
                    a[1] + f * (b[1] - a[1]),
                    a[2] + f * (b[2] - a[2]),
                ];
                for (d, lo, hi) in [
                    (0.0, BALLAST_TOP, SLEEPER_TOP),
                    (RAIL_OFF, RAIL_TOP, RAIL_TOP),
                    (-RAIL_OFF, RAIL_TOP, RAIL_TOP),
                ] {
                    let (x, z) = (c[0] + mm[0] * d, c[2] + mm[1] * d);
                    n += 1;
                    if other(li, x, z) {
                        shared += 1;
                        continue;
                    }
                    let y = t.height_near(x, z, c[1] + 0.3);
                    if let Some(r) = t.crossing_road(x, z, c[1] + 0.3, 0.0) {
                        // (a level crossing: the bed held in the road)
                        xing += 1;
                        worst_xing = worst_xing.max(y - r);
                        assert!(
                            y == r,
                            "at a level crossing ({x:.2}, {z:.2}) d {d}: felt {:.4} over the road",
                            y - r
                        );
                        continue;
                    }
                    if let Some(r) = t.crossing_road(x, z, c[1] + 0.3, XING_HOLD + XING_PIECE) {
                        // (just off the crossing's asphalt: the bed rises from the road to
                        // its own height, or the road stands over it)
                        edge += 1;
                        assert!(
                            y >= r - 0.001 && y <= (c[1] + hi).max(r) + 0.001,
                            "beside a level crossing ({x:.2}, {z:.2}) d {d}: felt {:.4} over the road, {:.4} over the formation",
                            y - r,
                            y - c[1]
                        );
                        continue;
                    }
                    if t.level_height_model(x, z, c[1] + 0.3) > c[1] + lo - 0.001 {
                        over += 1;
                        continue;
                    }
                    checked += 1;
                    let e = y - c[1];
                    assert!(
                        e > lo - 0.001 && e < hi + 0.001,
                        "at ({x:.2}, {:.2}, {z:.2}) d {d}: felt {e:.4} over the formation",
                        c[1]
                    );
                }
            }
        }
    }
    println!("{n} points on the track: {checked} felt on the bed, {over} where the model's own ground stands over it, {shared} where another line's bed reaches, {xing} in a level crossing's road (felt at most {worst_xing:.4} m over it), {edge} rising from it at its edge");
    // (regression bands: on tusa-cefalu of scene pack 3, 240 002 of 259 080 (92.6 %)
    // checked, 2 449 (0.9 %) under the model's ground, 16 139 (6.2 %) beside another line
    // in the station yards and turnouts; pack 2 gave 240 009 and 2 442)
    assert!(checked as f64 > 0.9 * n as f64, "{checked} of {n}");
    assert!((over as f64) < 0.02 * n as f64, "{over} of {n}");
}

/// Along every road's lanes (every 5 m, at a car's height over the road), the felt
/// height is the model's, at the level crossings too (the rails flush with the road);
/// under the rail bridges over roads the road is felt, not the bed over it.
#[test]
fn roads_feel_as_before() {
    let Some((_, t)) = scene() else { return };
    let near_xing = |x: f64, z: f64| {
        t.crossings().iter().any(|c| {
            c.pts.windows(2).any(|w| {
                let d = [w[1][0] - w[0][0], w[1][2] - w[0][2]];
                let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
                let u = (((x - w[0][0]) * d[0] + (z - w[0][2]) * d[1]) / l2).clamp(0.0, 1.0);
                (x - w[0][0] - u * d[0]).hypot(z - w[0][2] - u * d[1]) <= 3.0
            })
        })
    };
    let decks = t.ground_sets().decks();
    let (mut n, mut at_xing, mut under, mut worst) = (0usize, 0usize, 0usize, 0.0f64);
    let mut bad = Vec::new();
    for ri in 0..t.road_count() {
        let ss = t.samples(ri);
        let mut next = 0.0;
        for smp in ss {
            if smp.s < next {
                continue;
            }
            next = smp.s + 5.0;
            for d in [lane_offset(smp), -lane_offset_left(smp)] {
                let (p, _, _) = t.road_point(ri, smp.s, d);
                let y = t.design_y(ri, smp.s, d) + 0.3;
                let (felt, model) = (
                    t.height_near(p[0], p[1], y),
                    t.level_height_model(p[0], p[1], y),
                );
                n += 1;
                if m7_scene::ground::on_rail_deck(decks, p[0], p[1])
                    && t.set_top(p[0], p[1], f64::INFINITY)
                        .is_some_and(|g| g.0 > y + 2.0)
                {
                    under += 1;
                }
                let e = felt - model;
                if near_xing(p[0], p[1]) {
                    at_xing += 1;
                    worst = worst.max(e);
                }
                if e != 0.0 {
                    bad.push((ri, smp.s, d, e));
                }
            }
        }
    }
    println!("{n} lane points on {} roads: {at_xing} within 3 m of a level crossing (the bed felt at most {worst:.6} m over the road there), {under} under a rail bridge's bed", t.road_count());
    assert!(
        bad.is_empty(),
        "{} lane points felt differently: {:?}",
        bad.len(),
        &bad[..bad.len().min(20)]
    );
    assert!(under > 0, "no lane point under a rail bridge checked");
    assert!(at_xing > 0, "no lane point at a level crossing checked");
}

/// Seen from above the ground is the model's, as before the bed was felt: `height_at`,
/// `surface` and the trait's `height` and `mu_scale` (what roads, junctions, parking and
/// scenery are drawn and placed by) are the same bits as on the terrain without the ground
/// set, on a 2 m raster over every chunk the track reaches; and under every rail bridge
/// over a road (every 0.5 m across the road, every 2 m along) the surface is the road's,
/// with its hit, not the ballast of the bed over it.
#[test]
fn plan_view_is_the_models() {
    let Some((scene, t)) = scene() else { return };
    let bare = SceneTerrain::new(scene).without_ground_set();
    let (mut n, mut differ) = (0usize, Vec::new());
    for k in t.ground_sets().keys() {
        for i in 0..128 {
            for j in 0..128 {
                let (x, z) = (
                    k.0 as f64 * CHUNK + 2.0 * i as f64 + 0.37,
                    k.1 as f64 * CHUNK + 2.0 * j as f64 + 0.61,
                );
                n += 1;
                let (a, b) = (t.surface(x, z), bare.surface(x, z));
                if t.height_at(x, z).to_bits() != bare.height_at(x, z).to_bits()
                    || a.0 != b.0
                    || a.1.map(|h| h.road) != b.1.map(|h| h.road)
                    || t.height(x, z).to_bits() != bare.height(x, z).to_bits()
                    || t.mu_scale(x, z).to_bits() != bare.mu_scale(x, z).to_bits()
                {
                    differ.push((x, z));
                }
            }
        }
    }
    let decks = t.ground_sets().decks();
    let (mut under, mut bad) = (0usize, Vec::new());
    for ri in 0..t.road_count() {
        for smp in t.samples(ri).iter().step_by(2) {
            let mut d = -smp.hw[0];
            while d <= smp.hw[1] {
                let (p, _, _) = t.road_point(ri, smp.s, d);
                let y = t.design_y(ri, smp.s, d);
                if m7_scene::ground::on_rail_deck(decks, p[0], p[1])
                    && t.set_top(p[0], p[1], f64::INFINITY)
                        .is_some_and(|g| g.0 > y + 2.0)
                {
                    under += 1;
                    let (a, b) = (t.surface(p[0], p[1]), bare.surface(p[0], p[1]));
                    if a.0 == m7_scene::Surface::Ground(m7_scene::format::Cover::Ballast)
                        || a.0 != b.0
                        || a.1.map(|h| h.road) != b.1.map(|h| h.road)
                    {
                        bad.push((ri, smp.s, d, a.0));
                    }
                }
                d += 0.5;
            }
        }
    }
    println!(
        "{n} points seen from above: {} differ from the model's; {under} road points under a rail bridge's bed, {} not the road's surface",
        differ.len(),
        bad.len()
    );
    assert!(differ.is_empty(), "{:?}", &differ[..differ.len().min(10)]);
    assert!(under > 100, "{under} road points under a rail bridge");
    assert!(bad.is_empty(), "{:?}", &bad[..bad.len().min(10)]);
}

/// Across every level crossing the felt height is continuous for a car on the road:
/// along each lane and 1.5 m either side of it (every 0.5 m across), 15 m before to 15 m
/// past the track, every 5 cm, no step over 1 cm (the route's own bound,
/// `tusa::route_is_continuous`; the road's grade alone takes up to 6 mm). Printed, not
/// held: the steps a wheel meets beside the asphalt (from its edge to 1.5 m out, every
/// 0.1 m) up onto the bed or down off it, where the bed rises from the road to its own
/// height.
#[test]
fn level_crossings_are_continuous() {
    let Some((_, t)) = scene() else { return };
    assert!(!t.crossings().is_empty());
    let (mut n, mut worst, mut at) = (0usize, 0.0f64, [0.0; 3]);
    let (mut beside, mut beside_at) = (0.0f64, [0.0; 3]);
    for c in t.crossings() {
        let ss = t.samples(c.road);
        let k = (0..ss.len())
            .min_by(|&i, &j| {
                let d = |q: &m7_scene::format::RoadSample| {
                    (q.p[0] - c.centre[0]).hypot(q.p[1] - c.centre[1])
                };
                d(&ss[i]).total_cmp(&d(&ss[j]))
            })
            .unwrap();
        let smp = &ss[k];
        let mut offs = Vec::new();
        for lane in [lane_offset(smp), -lane_offset_left(smp)] {
            for j in -3..=3 {
                offs.push(lane + 0.5 * j as f64);
            }
        }
        // (a line along the road at offset d: the felt height every 5 cm, its largest
        // step and where; with `bed`, only steps up onto the bed or down off it, where the
        // higher of the two points is the bed's)
        let run = |d: f64, bed: bool| {
            let (mut prev, mut big, mut big_at) = (None::<(f64, bool)>, 0.0f64, [0.0; 3]);
            let mut s = smp.s - 15.0;
            while s <= smp.s + 15.0 {
                let (p, _, _) = t.road_point(c.road, s, d);
                let y0 = t.design_y(c.road, s, d) + 0.3;
                let y = t.height_near(p[0], p[1], y0);
                let on = t
                    .set_top(p[0], p[1], y0 + m7_scene::terrain::LEVEL_MARGIN)
                    .is_some_and(|g| g.0 == y);
                if let Some((q, qon)) = prev {
                    let counts = !bed || if y > q { on } else { qon };
                    if counts && (y - q).abs() > big {
                        (big, big_at) = ((y - q).abs(), [p[0], y, p[1]]);
                    }
                }
                prev = Some((y, on));
                s += 0.05;
            }
            (big, big_at)
        };
        for d in offs {
            let (big, p) = run(d, false);
            n += 1;
            if big > worst {
                (worst, at) = (big, p);
            }
        }
        for side in [-1.0, 1.0] {
            let edge = if side > 0.0 { smp.hw[1] } else { smp.hw[0] };
            for j in 0..=15 {
                let (big, p) = run(side * (edge + 0.1 * j as f64), true);
                if big > beside {
                    (beside, beside_at) = (big, p);
                }
            }
        }
    }
    println!(
        "{} level crossings, {n} lines along their lanes: largest step per 5 cm {worst:.4} m at ({:.2}, {:.2}, {:.2}); beside the asphalt (edge to 1.5 m out), onto or off the bed, {beside:.4} m at ({:.2}, {:.2}, {:.2})",
        t.crossings().len(),
        at[0],
        at[1],
        at[2],
        beside_at[0],
        beside_at[1],
        beside_at[2]
    );
    assert!(worst < 0.01, "a step of {worst:.4} m at {at:?}");
}

/// How tall the bank's sides stand over the ground beside them, along every line (every
/// 1 m, both sides, where the set has a bank side there): the shoulders' foot over the
/// model's ground 5 cm beyond the side's 1 cm ramp. A wheel feels the set up to
/// `LEVEL_MARGIN` (0.6 m) over the height it asks at, so from the ground beside a side
/// taller than that it does not climb it: the car runs into the drawn embankment.
/// Printed (a distribution), not held.
#[test]
fn bank_sides_over_the_ground() {
    use m7_scene::ground::{FACE, SHOULDER_FOOT, SHOULDER_HALF};
    let Some((scene, t)) = scene() else { return };
    let edges = [0.0, 0.1, 0.3, 0.6, 1.0, 2.0, 5.0, f64::INFINITY];
    let mut bins = [0usize; 8];
    let (mut n, mut tall, mut worst, mut worst_at) = (0usize, 0usize, 0.0f64, [0.0; 2]);
    for l in &scene.railway {
        let m = m7_scene::ground::miters(&l.pts);
        for (i, w) in l.pts.windows(2).enumerate() {
            let len = (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2]);
            let k = len.ceil().max(1.0) as usize;
            for j in 0..k {
                let f = (j as f64 + 0.5) / k as f64;
                let c = [
                    w[0][0] + f * (w[1][0] - w[0][0]),
                    w[0][1] + f * (w[1][1] - w[0][1]),
                    w[0][2] + f * (w[1][2] - w[0][2]),
                ];
                let mm = [
                    m[i][0] + f * (m[i + 1][0] - m[i][0]),
                    m[i][1] + f * (m[i + 1][1] - m[i][1]),
                ];
                let foot = c[1] + SHOULDER_FOOT;
                for sd in [-1.0, 1.0] {
                    let on = |d: f64| [c[0] + mm[0] * d * sd, c[2] + mm[1] * d * sd];
                    let r = on(SHOULDER_HALF + 0.5 * FACE);
                    if !t
                        .set_top(r[0], r[1], foot + 0.001)
                        .is_some_and(|g| g.1 == Part::Bank)
                    {
                        continue;
                    }
                    let q = on(SHOULDER_HALF + FACE + 0.05);
                    let h = (foot - t.level_height_model(q[0], q[1], foot)).max(0.0);
                    n += 1;
                    let b = edges.iter().position(|&e| h <= e).unwrap();
                    bins[b] += 1;
                    if h > 0.6 {
                        tall += 1;
                    }
                    if h > worst {
                        (worst, worst_at) = (h, q);
                    }
                }
            }
        }
    }
    println!(
        "{n} points of bank side: height over the ground beside it 0 (buried) {}, to 0.1 m {}, 0.1-0.3 {}, 0.3-0.6 {}, 0.6-1 {}, 1-2 {}, 2-5 {}, over 5 m {}; over 0.6 m (not climbed from beside it): {tall} ({:.1} %), the tallest {worst:.2} m at ({:.1}, {:.1})",
        bins[0], bins[1], bins[2], bins[3], bins[4], bins[5], bins[6], bins[7],
        100.0 * tall as f64 / n.max(1) as f64,
        worst_at[0],
        worst_at[1]
    );
    assert!(n > 10_000, "{n} bank points");
}

/// Where the bed lies on a road outside the level crossings: the points (0.25 m apart
/// along every line, 0.25 m across it out to 3 m) where a wheel at the model's ground
/// feels the bed's ballast (`surface_near`) and the model has a road there: its asphalt
/// (or paint, setts, pavement) or its verge (on a road's formation off the asphalt).
/// The grip there is the ballast's, not the road's. Printed by place (road and 50 m of
/// it), not held.
#[test]
fn bed_on_the_roads() {
    use m7_scene::Surface;
    let Some((scene, t)) = scene() else { return };
    let ballast = Surface::Ground(m7_scene::format::Cover::Ballast);
    let mut places: std::collections::BTreeMap<(usize, i64), (usize, usize)> = Default::default();
    let mut seen: HashSet<(i64, i64)> = HashSet::new();
    let (mut paved, mut verge) = (0usize, 0usize);
    for l in &scene.railway {
        let m = m7_scene::ground::miters(&l.pts);
        for (i, w) in l.pts.windows(2).enumerate() {
            let len = (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2]);
            let k = (len / 0.25).ceil().max(1.0) as usize;
            for j in 0..k {
                let f = j as f64 / k as f64;
                let mm = [
                    m[i][0] + f * (m[i + 1][0] - m[i][0]),
                    m[i][1] + f * (m[i + 1][1] - m[i][1]),
                ];
                for a in -12..=12 {
                    let d = 0.25 * a as f64;
                    let (x, z) = (
                        w[0][0] + f * (w[1][0] - w[0][0]) + mm[0] * d,
                        w[0][2] + f * (w[1][2] - w[0][2]) + mm[1] * d,
                    );
                    // (each 0.25 m cell once)
                    if !seen.insert(((x * 4.0).floor() as i64, (z * 4.0).floor() as i64)) {
                        continue;
                    }
                    let y = t.height_at(x, z) + 0.3;
                    if t.surface_near(x, z, y).0 != ballast {
                        continue;
                    }
                    let (sf, hit) = t.surface_near_model(x, z, y);
                    let road_surface = matches!(
                        sf,
                        Surface::Asphalt
                            | Surface::Paint
                            | Surface::Stone
                            | Surface::Pavement
                            | Surface::Island
                    );
                    // (on a road's formation, or its paving where no formation is hit:
                    // a junction's)
                    let at = match hit {
                        Some(h) => Some((h.road, h.s)),
                        None if road_surface => t.nearest_section(x, z).map(|q| (q.0, q.1)),
                        None => None,
                    };
                    let Some((ri, sr)) = at else { continue };
                    let e = places.entry((ri, (sr / 50.0).floor() as i64)).or_default();
                    if road_surface {
                        paved += 1;
                        e.0 += 1;
                    } else {
                        verge += 1;
                        e.1 += 1;
                    }
                }
            }
        }
    }
    let a = 0.0625;
    println!(
        "the bed felt on a road outside the level crossings: {:.0} m2 on its paving, {:.0} m2 on its verge, at {} places:",
        paved as f64 * a,
        verge as f64 * a,
        places.len()
    );
    for ((ri, k), (p, v)) in &places {
        println!(
            "  road {ri} {:?} s {}-{} m: paving {:.1} m2, verge {:.1} m2",
            scene.roads[*ri].name,
            k * 50,
            k * 50 + 50,
            *p as f64 * a,
            *v as f64 * a
        );
    }
}

/// Railway lines meeting end to end (an end of one within 0.5 m of an end of another):
/// how many, the angle between them, and the felt height across the joint along the
/// centre line and the rails (every 1 cm, 1 m either side): the lowest point under the
/// lower of the two lines' own tops there (a slot left between their end ramps).
/// Printed, not held.
#[test]
fn lines_meeting_end_to_end() {
    let Some((scene, t)) = scene() else { return };
    let lines: Vec<&Vec<[f64; 3]>> = scene
        .railway
        .iter()
        .map(|l| &l.pts)
        .filter(|p| p.len() >= 2)
        .collect();
    let ends = |p: &Vec<[f64; 3]>| {
        let n = p.len();
        [(p[0], p[1]), (p[n - 1], p[n - 2])]
    };
    let (mut n, mut nearest) = (0, f64::INFINITY);
    for (i, a) in lines.iter().enumerate() {
        for b in lines.iter().skip(i + 1) {
            for (pa, qa) in ends(a) {
                for (pb, qb) in ends(b) {
                    nearest = nearest.min((pa[0] - pb[0]).hypot(pa[2] - pb[2]));
                    if (pa[0] - pb[0]).hypot(pa[2] - pb[2]) > 0.5 {
                        continue;
                    }
                    n += 1;
                    // (directions away from the joint along each line)
                    let da = [qa[0] - pa[0], qa[2] - pa[2]];
                    let db = [qb[0] - pb[0], qb[2] - pb[2]];
                    let ang = (da[0] * db[1] - da[1] * db[0])
                        .atan2(-(da[0] * db[0] + da[1] * db[1]))
                        .to_degrees();
                    let la = da[0].hypot(da[1]);
                    let u = [da[0] / la, da[1] / la];
                    let nrm = [-u[1], u[0]];
                    let mut low = f64::INFINITY;
                    for (dd, top) in [
                        (0.0, BALLAST_TOP),
                        (RAIL_OFF, RAIL_TOP),
                        (-RAIL_OFF, RAIL_TOP),
                    ] {
                        for k in -100..=100 {
                            let s = 0.01 * k as f64;
                            let (x, z) = (
                                pa[0] + u[0] * s + nrm[0] * dd,
                                pa[2] + u[1] * s + nrm[1] * dd,
                            );
                            let y = t.height_near(x, z, pa[1] + top + 0.05);
                            low = low.min(y - (pa[1].min(pb[1]) + top));
                        }
                    }
                    println!(
                        "lines meet at ({:.1}, {:.1}): {:.2} m apart, turning {:.2} degrees; across the joint the felt height at most {:.3} m under the lower line's own top",
                        pa[0],
                        pa[2],
                        (pa[0] - pb[0]).hypot(pa[2] - pb[2]),
                        ang,
                        -low
                    );
                }
            }
        }
    }
    println!(
        "{n} joints between {} lines; the nearest two ends of different lines {nearest:.1} m apart",
        lines.len()
    );
}

/// `top` with the coarse map's check (`GroundSets::marked`) and without it (the chunks'
/// own index only) give the same bits on a dense raster over every chunk the track
/// reaches (every 0.25 m, off the cell lines, plus the blocks' and chunks' border lines,
/// on them and 1e-9 m either side), under four heights. (The map holds every corner of
/// every triangle: `every_segment_in_every_chunk_it_reaches`.)
#[test]
fn the_coarse_map_changes_nothing() {
    let Some((_, t)) = scene() else { return };
    let g = t.ground_sets();
    let (mut n, mut hits) = (0usize, 0usize);
    let mut check = |x: f64, z: f64| {
        for ymax in [f64::INFINITY, 0.0, 20.0, 60.0] {
            let (a, b) = (
                g.top_with(t, x, z, ymax, true),
                g.top_with(t, x, z, ymax, false),
            );
            let key = |v: Option<(f64, Part)>| v.map(|(y, p)| (y.to_bits(), p));
            assert_eq!(key(a), key(b), "({x}, {z}) under {ymax}");
            n += 1;
            hits += a.is_some() as usize;
        }
    };
    for k in g.keys() {
        let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
        let m = (CHUNK / 0.25) as usize;
        for j in 0..m {
            for i in 0..m {
                check(x0 + 0.25 * i as f64 + 0.0713, z0 + 0.25 * j as f64 + 0.1291);
            }
        }
        // (the borders of the 8 m blocks and the chunk, on them and just short of them)
        for b in 0..=32 {
            let e = 8.0 * b as f64;
            for u in 0..(CHUNK as usize * 2) {
                let v = 0.5 * u as f64 + 0.17;
                for d in [0.0, -1e-9, 1e-9] {
                    check(x0 + e + d, z0 + v);
                    check(x0 + v, z0 + e + d);
                }
            }
        }
    }
    // (a run in which nothing lands on the bed would prove nothing)
    assert!(hits > 0, "no lookup landed on the bed");
    let (cells, blocks) = g.marked_counts();
    println!(
        "{n} lookups agree, {hits} on the bed; the map marks {cells} cells in {blocks} blocks ({:.1} % of the {} chunks' area)",
        100.0 * cells as f64 / (g.keys().len() as f64 * CHUNK * CHUNK),
        g.keys().len()
    );
}

/// A roadster put on the track (the bed by the level crossing at the west end of the
/// route) settles on its four wheels, on the bed, with nothing touching its underbody,
/// and drives 30 m along the track without a fault.
#[test]
fn scheggia_rides_on_the_track() {
    let Some((scene, t)) = scene() else { return };
    // (the nearest track point to the place, and the line's direction there, westwards)
    let at = [-81616.0, -37210.8];
    let (mut best, mut li, mut si) = (f64::INFINITY, 0, 0);
    for (k, l) in scene.railway.iter().enumerate() {
        for (i, p) in l.pts.iter().enumerate() {
            let d = (p[0] - at[0]).hypot(p[2] - at[1]);
            if d < best {
                (best, li, si) = (d, k, i);
            }
        }
    }
    assert!(best < 3.0, "no track near the place ({best:.1} m)");
    let pts = &scene.railway[li].pts;
    // (the line runs westwards here: towards smaller indices or larger, whichever is -x)
    let step: i64 = if pts[(si + 1).min(pts.len() - 1)][0] < pts[si][0] {
        1
    } else {
        -1
    };
    let back = (si as i64 - step * 20).clamp(0, pts.len() as i64 - 1) as usize;
    let p0 = pts[back];
    let p1 = pts[(back as i64 + step) as usize];
    let yaw = (-(p1[2] - p0[2])).atan2(p1[0] - p0[0]);
    let mut car = Car::new(CarParams::scheggia());
    car.set_terrain(t.clone());
    car.reset(Vector3::new(p0[0], 0.05, p0[2]), yaw);
    for _ in 0..2000 {
        car.step(
            0.001,
            &Controls {
                brake: 0.3,
                ..Default::default()
            },
        );
    }
    assert!(car.fault().is_none(), "{:?}", car.fault());
    let tl = car.telemetry();
    for (i, w) in tl.wheels.iter().enumerate() {
        assert!(w.fz > 500.0, "wheel {i} carries {:.0} N", w.fz);
        let bed = t.set_top(w.contact.x, w.contact.z, w.contact.y + 0.6);
        let felt = t.height_near(w.contact.x, w.contact.z, w.contact.y);
        assert!(
            bed.is_some_and(|g| g.0 == felt),
            "wheel {i} not on the bed: {bed:?}, felt {felt:.3}"
        );
    }
    assert_eq!(tl.underbody_force, 0.0, "underbody touches");
    let settled = tl.wheels.map(|w| w.terrain_height - p0[1]);
    // Along the track: steer towards the line 8 m ahead.
    let start = car.cg_position();
    let (mut under, mut i) = (0.0f64, back as i64);
    let gain = (24.7 * car.params().steering.rack_travel / 0.050).to_radians();
    let wb = car.params().wheelbase;
    while (car.cg_position().x - start.x).hypot(car.cg_position().z - start.z) < 30.0 {
        let cg = car.cg_position();
        while i + step >= 0
            && ((i + step) as usize) < pts.len()
            && (pts[i as usize][0] - cg.x).hypot(pts[i as usize][2] - cg.z) < 8.0
        {
            i += step;
        }
        let tp = pts[i as usize];
        let f = car.chassis_pose().rotation * Vector3::x();
        let rel = [tp[0] - cg.x, tp[2] - cg.z];
        let h = f.x.hypot(f.z).max(1e-9);
        let f = [f.x / h, f.z / h];
        let right = [-f[1], f[0]];
        let alpha = (rel[0] * right[0] + rel[1] * right[1]).atan2(rel[0] * f[0] + rel[1] * f[1]);
        let look = (rel[0]).hypot(rel[1]).max(4.0);
        let v = car.telemetry().speed;
        let steer = ((2.0 * wb * alpha.sin() / look).atan() / gain).clamp(-1.0, 1.0);
        let c = Controls {
            steer,
            throttle: if v < 3.0 { 0.25 } else { 0.0 },
            ..Default::default()
        };
        car.step(0.001, &c);
        assert!(car.fault().is_none(), "{:?}", car.fault());
        under = under.max(car.telemetry().underbody_force);
        assert!(car.time() < 60.0, "did not get 30 m along the track");
    }
    let parts: Vec<Option<Part>> = car
        .telemetry()
        .wheels
        .iter()
        .map(|w| {
            t.set_top(w.contact.x, w.contact.z, w.contact.y + 0.6)
                .map(|g| g.1)
        })
        .collect();
    // (along the track a rail runs under the body: the roadster's wheels, about 1.4 m
    // apart, cannot straddle both rails 1.435 m apart, and its ground clearance is under
    // the rails' 0.15 m over the ballast, so the body rides on a rail - reported, not held)
    println!("settled with the wheels' ground {settled:.3?} over the formation; 30 m in {:.1} s, underbody force at most {under:.0} N on the way, wheels on {parts:?}", car.time());
    assert!(
        parts.iter().all(|p| p.is_some()),
        "a wheel left the bed: {parts:?}"
    );
}

/// Kerbed pavements (`wall::KERB`): the slab's point at segment `i`, fraction `f` along it,
/// `o` across from its line (along the quad's edges, as `ground::kerb_segment` lays them).
fn kerb_at(w: &m7_scene::format::Wall, i: usize, f: f64, o: f64) -> [f64; 2] {
    let n = w.pts.len();
    let nrm = |k: usize| {
        let (a, b) = (w.pts[k.saturating_sub(1)], w.pts[(k + 1).min(n - 1)]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
    };
    let (na, nb) = (nrm(i), nrm(i + 1));
    let p = [w.pts[i][0] + o * na[0], w.pts[i][1] + o * na[1]];
    let q = [w.pts[i + 1][0] + o * nb[0], w.pts[i + 1][1] + o * nb[1]];
    [p[0] + f * (q[0] - p[0]), p[1] + f * (q[1] - p[1])]
}

/// The side of a kerb's line its road is on (-1 or 1, along `kerb_at`'s offsets), the
/// road and the stations its first and last points are beside.
fn kerb_road(t: &SceneTerrain, w: &m7_scene::format::Wall) -> (f64, usize, f64, f64) {
    let h = 0.5 * w.thick;
    let n = w.pts.len();
    let d = |o: f64| {
        let p = kerb_at(w, n / 2 - 1, 0.5, o);
        t.nearest_section(p[0], p[1])
            .map_or(f64::INFINITY, |q| q.2.abs())
    };
    let side = if d(-h) < d(h) { -1.0 } else { 1.0 };
    let a = t.nearest_section(w.pts[0][0], w.pts[0][1]).unwrap();
    let b = t.nearest_section(w.pts[n - 1][0], w.pts[n - 1][1]).unwrap();
    assert_eq!(a.0, b.0, "a kerb beside two roads");
    (side, a.0, a.1.min(b.1), a.1.max(b.1))
}

/// Every kerb segment's slab is in the set of every chunk it reaches, drawn from one
/// (`own`: the chunk its first point is in), and every corner of it is in a cell the coarse
/// map marks and inside the segment's outline that marks them (`kerb_hull`, convex: the
/// whole triangle is then inside it, and in marked cells).
#[test]
fn every_kerb_in_every_chunk_it_reaches() {
    let Some((_, t)) = scene() else { return };
    let sets = t.ground_sets();
    assert!(sets.kerbs().len() > 20, "{} kerbs", sets.kerbs().len());
    let mut per: std::collections::HashMap<Key, HashSet<[u64; 9]>> = Default::default();
    let mut own = 0usize;
    for k in sets.keys() {
        let c = t.ground_chunk(k).expect("chunk");
        per.insert(k, c.tris().iter().map(|g| bits(&g.p)).collect());
        own += c
            .tris()
            .iter()
            .filter(|g| g.own && matches!(g.part, Part::Kerb(_)))
            .count();
    }
    let (mut n, mut buf) = (0usize, Vec::new());
    for w in sets.kerbs() {
        for i in 0..w.pts.len() - 1 {
            buf.clear();
            m7_scene::ground::kerb_tris(t, w, i, &mut buf);
            let start = key_of(w.pts[i][0], w.pts[i][1]);
            let hull = kerb_hull(w, i);
            // (inside or on the counter-clockwise hull, to rounding)
            let inside = |q: [f64; 3]| {
                (0..hull.len()).all(|k| {
                    let (a, b) = (hull[k], hull[(k + 1) % hull.len()]);
                    (b[0] - a[0]) * (q[2] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]) >= -1e-9
                })
            };
            for (p, _) in &buf {
                n += 1;
                assert!(per[&start].contains(&bits(p)));
                for q in p {
                    assert!(inside(*q), "a kerb's corner outside its outline at {q:?}");
                    assert!(sets.marked(q[0], q[2]), "a kerb's corner unmarked at {q:?}");
                    assert!(per[&key_of(q[0], q[2])].contains(&bits(p)));
                }
            }
        }
    }
    assert_eq!(own, n, "kerb triangles drawn from some chunk against made");
    println!("{n} kerb triangles of {} kerbs", sets.kerbs().len());
}

/// A kerb's top is felt: along every kerb every 0.25 m, at 5 cm inside its two edges and on
/// its line, the set's top is the slab's top (linear along each segment) within 1 mm, and
/// it is what is felt there but where the model's own ground stands over it (counted).
/// Points where the slab is cut at a road's asphalt (on the asphalt by more than
/// `KERB_SEAT` less `FACE`: the cut part and its ramp), the segments that fold over
/// themselves (`kerb_folds`, left out of the set) and the end ramps of their neighbours
/// are left out, counted: each only on a segment the rule does cut (less slab than uncut)
/// or beside a folded one, and at most 64 (64 measured). Four of them, all at the inner corner of the hairpin
/// of Via Dante Alighieri (38.018457, 14.161506; 38.018455, 14.161504; 38.018453, 14.161501; 38.018458,
/// 14.161498), are cut since a place in a bend tighter than its road is wide is measured from the leg of
/// the road nearer to it: they lie 3.94, 4.12, 4.31 and 4.66 m from its middle and the asphalt reaches
/// 4.71 m, so the slab's corner that stood in the lane there, across its edge line, is gone. Where
/// another piece of the set stands over the slab (the kerb's own line looping back over it) the set is
/// felt there, at least the slab's top: counted.
#[test]
fn a_kerbs_top_is_felt() {
    let Some((_, t)) = scene() else { return };
    let (mut n, mut over, mut worst, mut cut, mut folded, mut under) =
        (0usize, 0usize, 0.0f64, 0usize, 0usize, 0usize);
    let mut corner = 0usize;
    let mut buf = Vec::new();
    for w in t.ground_sets().kerbs() {
        let h = 0.5 * w.thick;
        for i in 0..w.pts.len() - 1 {
            if kerb_folds(w, i) {
                folded += 1;
                continue;
            }
            // (the segment's own triangles, in the chunks its samples are in)
            buf.clear();
            m7_scene::ground::kerb_tris(t, w, i, &mut buf);
            // (whether the rule cuts it: its slab's plan area less than uncut)
            let mut whole = Vec::new();
            m7_scene::ground::kerb_segment(
                w,
                i,
                &|x, z| t.ground_at(x, z),
                &|_, _, _| false,
                &mut whole,
            );
            let area = |v: &[([[f64; 3]; 3], m7_scene::ground::SlabFace)]| {
                v.iter()
                    .filter(|q| {
                        matches!(
                            q.1,
                            m7_scene::ground::SlabFace::Stone | m7_scene::ground::SlabFace::Paving
                        )
                    })
                    .map(|(p, _)| {
                        0.5 * ((p[1][0] - p[0][0]) * (p[2][2] - p[0][2])
                            - (p[2][0] - p[0][0]) * (p[1][2] - p[0][2]))
                            .abs()
                    })
                    .sum::<f64>()
            };
            let is_cut = area(&buf) < area(&whole) - 1e-6;
            let mut own: std::collections::HashMap<Key, GroundChunk> = Default::default();
            let len = (w.pts[i + 1][0] - w.pts[i][0]).hypot(w.pts[i + 1][1] - w.pts[i][1]);
            let k = (len / 0.25).ceil().max(1.0) as usize;
            for j in 0..=k {
                // (0.1 mm inside the segment at its ends: on its own triangles, not on the
                // border it shares with the next)
                let f = (j as f64 / k as f64).clamp(1e-4 / len, 1.0 - 1e-4 / len);
                let y = w.top[i] + f * (w.top[i + 1] - w.top[i]);
                for o in [-h + 0.05, 0.0, h - 0.05] {
                    let p = kerb_at(w, i, f, o);
                    // (on the end's ramp beside a folded segment, or on the cut)
                    let by_fold = (i > 0 && kerb_folds(w, i - 1) && f * len < FACE + 0.001)
                        || (i + 2 < w.pts.len()
                            && kerb_folds(w, i + 1)
                            && (1.0 - f) * len < FACE + 0.001);
                    if by_fold || kerb_on_asphalt(t, p[0], p[1], y, KERB_SEAT - FACE - 0.001) {
                        assert!(by_fold || is_cut, "left out at {p:?} on a segment not cut");
                        cut += 1;
                        continue;
                    }
                    let mine = own
                        .entry(key_of(p[0], p[1]))
                        .or_insert_with_key(|k| {
                            let tris = buf.iter().map(|&(p, f)| GroundTri { p, part: Part::Kerb(f), own: true }).collect();
                            GroundChunk::new(k.0 as f64 * CHUNK, k.1 as f64 * CHUNK, tris)
                        })
                        .top(p[0], p[1], y + 0.3)
                        .unwrap_or_else(|| panic!("no slab under its top at {p:?} (segment {i} of {}, {f:.3} along, {o:.3} across)", w.pts.len()));
                    // (at the hairpin's inner corner the slab's outer edge crosses itself:
                    // counted with the cut points)
                    if mine.0 < y - 0.001 && (p[0] + 76470.3).hypot(p[1] + 37506.8) < 6.0 {
                        corner += 1;
                        continue;
                    }
                    worst = worst.max((mine.0 - y).abs());
                    assert!(
                        (mine.0 - y).abs() < 0.001,
                        "kerb top at {p:?} (segment {i}, {f:.3} along, {o:.3} across): {:.5} want {y:.5}",
                        mine.0
                    );
                    let g = t
                        .set_top(p[0], p[1], y + 0.3)
                        .expect("no kerb under its top");
                    assert!(g.0 >= mine.0, "the set under the slab's top at {p:?}");
                    under += (g.0 > mine.0) as usize;
                    let felt = t.level_height(p[0], p[1], y + 0.05);
                    n += 1;
                    if felt != g.0 {
                        assert!(felt > g.0, "felt under the kerb's top at {p:?}");
                        over += 1;
                    }
                }
            }
        }
    }
    println!("{n} points on kerbs' tops: within {worst:.5} m of the slab's top; {under} under another piece of the set (a kerb's slab where its line loops back over it, the bed); {over} where the model's ground stands over it; {cut} left out where the slab is cut at the asphalt or ends beside a folded segment, and the {folded} segments that fold over themselves");
    assert!(n > 30_000, "{n}");
    println!("{corner} points at the hairpin's inner corner, where the slab crosses itself");
    assert!(cut <= 64, "{cut} points left out");
    assert!(corner <= 10, "{corner} points at the hairpin's corner");
}

/// The asphalt beside a kerb feels as on main: along each kerb's road (every 0.25 m over
/// the stations it runs beside), 5 cm inside the asphalt's edge on its side, the felt level
/// and surface are the same bits with and without the ground set. Printed: the same at the
/// edge itself and 2 cm inside it.
///
/// A point the model itself puts beside another stretch of the road (its section there
/// more than 1 m along from the station asked: on the inside of the hairpin of Via Dante
/// Alighieri the road's inner edge line folds back over itself, and the model's own
/// sections put those points on the pavement, outside the asphalt) is left out of the
/// check, counted: at most 45 (45 measured; 25
/// on pack 5, whose samples lay otherwise round the same corner), all within 12 m of the hairpin's inner corner
/// (-76470, -37507).
#[test]
fn the_asphalt_beside_a_kerb_is_mains() {
    let Some((scene, t)) = scene() else { return };
    let bare = SceneTerrain::new(scene).without_ground_set();
    let (mut n, mut bad, mut off) = (0usize, Vec::new(), Vec::new());
    let mut differ = [0usize; 3];
    for w in t.ground_sets().kerbs() {
        let (side, ri, s0, s1) = kerb_road(t, w);
        let ss = t.samples(ri);
        let mut s = s0;
        while s <= s1 {
            let i = ss.iter().position(|q| q.s >= s).unwrap_or(ss.len() - 1);
            let hw = if side < 0.0 { ss[i].hw[0] } else { ss[i].hw[1] };
            for (m, inside) in [0.05, 0.02, 0.0].iter().enumerate() {
                let d = side * (hw - inside);
                let (p, _, _) = t.road_point(ri, s, d);
                let y = t.design_y(ri, s, d) + 0.3;
                let same = t.level_height(p[0], p[1], y).to_bits()
                    == bare.level_height(p[0], p[1], y).to_bits()
                    && t.surface_near(p[0], p[1], y).0 == bare.surface_near(p[0], p[1], y).0;
                if m == 0
                    && !t
                        .hits(p[0], p[1])
                        .iter()
                        .flatten()
                        .any(|h| h.road == ri && h.beyond == 0.0 && (h.s - s).abs() < 1.0)
                {
                    off.push((ri, s, same, p));
                    continue;
                }
                if !same {
                    differ[m] += 1;
                    if m == 0 {
                        bad.push((ri, s, p));
                    }
                }
            }
            n += 1;
            s += 0.25;
        }
    }
    println!(
        "{n} points along the kerbs' roads: felt differently from the model 5 cm inside the asphalt's edge {}, 2 cm inside {}, at the edge {}; {} beside another stretch of their road ({} felt differently), on road {:?} from station {:.1} to {:.1}",
        differ[0], differ[1], differ[2],
        off.len(),
        off.iter().filter(|q| !q.2).count(),
        off.iter().map(|q| q.0).collect::<HashSet<_>>(),
        off.iter().map(|q| q.1).fold(f64::INFINITY, f64::min),
        off.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max),
    );
    assert!(n > 5_000, "{n}");
    assert!(bad.is_empty(), "{:?}", &bad[..bad.len().min(10)]);
    let far = off
        .iter()
        .map(|q| (q.3[0] + 76470.3).hypot(q.3[1] + 37506.8))
        .fold(0.0, f64::max);
    println!("those beside another stretch: within {far:.1} m of the hairpin's inner corner");
    assert!(
        off.len() <= 45 && far < 12.0,
        "{} left out, up to {far:.1} m from the hairpin",
        off.len()
    );
}

/// No step onto a kerb: across every kerb (at each of its points and each segment's
/// middle), from 0.5 m inside the asphalt to 0.5 m beyond the slab's outer edge, the felt
/// height every 1 mm (asked at the height felt before) has no jump: where it changes by
/// more than 1 cm in a millimetre (on a face's 1 cm ramp) it is checked again every 10 um,
/// and each of those steps is under 1 cm.
///
/// The bound: the felt height is continuous, so over 10 um it changes by at most the
/// steepest ramp's slope times 10 um. A side's ramp falls from the top to its foot (by the
/// bank's rule, at most the tallest side here, under 3 m) over `FACE`, 1 cm: at most 3 mm
/// in 10 um. A jump (two levels meeting with nothing between) changes by its whole height
/// within 10 um; the kerb's own 0.14 m face would. The 1 cm per millimetre the plan first
/// asked cannot hold on a 1 cm ramp: across one the rise per millimetre is a tenth of the
/// face's height. Printed: the largest change per millimetre, and the outer sides standing
/// more than `LEVEL_MARGIN` (0.6 m) over the ground beyond them (from there a wheel does not
/// climb them; it meets the drawn slab, as at the bank's sides). The model's own steps (where
/// the model alone steps too) are left out of the check: at most 5 (5 measured), all
/// within 12 m of the hairpin's inner corner (-76470, -37507), where the road's inner edge folds.
#[test]
fn no_step_onto_a_kerb() {
    let Some((scene, t)) = scene() else { return };
    let bare = SceneTerrain::new(scene).without_ground_set();
    let (mut n, mut big, mut big_at, mut tall, mut tallest) =
        (0usize, 0.0f64, [0.0; 2], 0usize, 0.0f64);
    let (mut jumps, mut models) = (Vec::new(), Vec::new());
    for w in t.ground_sets().kerbs() {
        let (side, _, _, _) = kerb_road(t, w);
        let h = 0.5 * w.thick;
        for i in 0..w.pts.len() - 1 {
            for f in [0.0, 0.5] {
                // (from the road across the slab: offsets side * (h + 0.5) to -side * (h + 0.5))
                let p = |u: f64| kerb_at(w, i, f, side * (h + 0.5 - u));
                let a = p(0.0);
                let mut y = t.level_height(a[0], a[1], t.height_at(a[0], a[1]) + 0.3);
                let felt = |u: f64, y: f64| {
                    let q = p(u);
                    t.level_height(q[0], q[1], y)
                };
                let m = (2.0 * h + 1.0) / 0.001;
                for k in 1..=m.round() as usize {
                    let u = k as f64 * 0.001;
                    let next = felt(u, y);
                    if (next - y).abs() > big {
                        (big, big_at) = ((next - y).abs(), p(u));
                    }
                    if (next - y).abs() > 0.01 {
                        let mut q = y;
                        for j in 1..=100 {
                            let v = felt(u - 0.001 + j as f64 * 0.00001, q);
                            if (v - q).abs() > 0.01 {
                                // (the model's own step, where the model alone steps too:
                                // not the kerb's)
                                let (r0, r1) = (
                                    p(u - 0.001 + (j - 1) as f64 * 0.00001),
                                    p(u - 0.001 + j as f64 * 0.00001),
                                );
                                if (bare.level_height(r1[0], r1[1], q)
                                    - bare.level_height(r0[0], r0[1], q))
                                .abs()
                                    > 0.01
                                {
                                    models.push((r1, v - q));
                                } else {
                                    jumps.push((r1, v - q, i, f, u));
                                }
                                break;
                            }
                            q = v;
                        }
                    }
                    y = next;
                }
                n += 1;
                let top = w.top[i] + f * (w.top[i + 1] - w.top[i]);
                let b = p(2.0 * h + 0.5 + 0.05);
                let ground = t.level_height(b[0], b[1], top);
                if top - ground > 0.6 {
                    tall += 1;
                }
                tallest = tallest.max(top - ground);
            }
        }
    }
    println!(
        "{n} lines across kerbs: the largest change in 1 mm {big:.4} m at ({:.2}, {:.2}); {} jumps ({} more where the model alone steps too, the model's own: {:.3?}); the outer face over 0.6 m above the ground beyond it at {tall} ({:.1} %), the tallest {tallest:.2} m",
        big_at[0],
        big_at[1],
        jumps.len(),
        models.len(),
        models,
        100.0 * tall as f64 / n.max(1) as f64
    );
    assert!(
        jumps.is_empty(),
        "{} jumps: {:?}",
        jumps.len(),
        &jumps[..jumps.len().min(10)]
    );
    let far = models
        .iter()
        .map(|q| (q.0[0] + 76470.3).hypot(q.0[1] + 37506.8))
        .fold(0.0, f64::max);
    assert!(
        models.len() <= 5 && far < 12.0,
        "{} of the model's own steps, up to {far:.1} m from the hairpin",
        models.len()
    );
}

/// Where the kerbs are cut at a road's asphalt: every run of segments the rule cuts, with
/// where it is, how much of the pavement's length is cut at all and wholly, and the slab's
/// plan area left out (besides the segments that fold over themselves, counted). The fold on the hairpin of Via Dante Alighieri (around (-76470, -37502))
/// is among them.
#[test]
fn where_kerbs_are_cut() {
    let Some((_, t)) = scene() else { return };
    let area = |v: &[([[f64; 3]; 3], m7_scene::ground::SlabFace)]| {
        v.iter()
            .map(|(p, _)| {
                0.5 * ((p[1][0] - p[0][0]) * (p[2][2] - p[0][2])
                    - (p[2][0] - p[0][0]) * (p[1][2] - p[0][2]))
                    .abs()
            })
            .sum::<f64>()
    };
    let (mut runs, mut buf, mut whole) = (Vec::new(), Vec::new(), Vec::new());
    let mut switched = 0usize;
    for (wi, w) in t.ground_sets().kerbs().iter().enumerate() {
        let h = 0.5 * w.thick;
        let mut run: Option<(usize, usize, f64, f64, f64, usize)> = None;
        for i in 0..w.pts.len() - 1 {
            buf.clear();
            whole.clear();
            switched += m7_scene::ground::kerb_tris(t, w, i, &mut buf);
            m7_scene::ground::kerb_segment(
                w,
                i,
                &|x, z| t.ground_at(x, z),
                &|_, _, _| false,
                &mut whole,
            );
            let gone = area(&whole) - area(&buf);
            let len = (w.pts[i + 1][0] - w.pts[i][0]).hypot(w.pts[i + 1][1] - w.pts[i][1]);
            let k = (len / 0.1).ceil() as usize;
            let (mut any, mut all) = (0usize, 0usize);
            for j in 0..k {
                let f = (j as f64 + 0.5) / k as f64;
                let y = w.top[i] + f * (w.top[i + 1] - w.top[i]);
                let on = (0..=40)
                    .filter(|q| {
                        let p = kerb_at(w, i, f, -h + 2.0 * h * *q as f64 / 40.0);
                        kerb_on_asphalt(t, p[0], p[1], y, KERB_SEAT)
                    })
                    .count();
                any += (on > 0) as usize;
                all += (on == 41) as usize;
            }
            let (a, b) = (any as f64 * len / k as f64, all as f64 * len / k as f64);
            let fold = kerb_folds(w, i) as usize;
            if any > 0 || gone > 1e-6 || fold > 0 {
                run = Some(match run {
                    Some((s0, _, a0, b0, g0, f0)) => (s0, i, a0 + a, b0 + b, g0 + gone, f0 + fold),
                    None => (i, i, a, b, gone, fold),
                });
            } else if let Some(r) = run.take() {
                runs.push((wi, r));
            }
        }
        if let Some(r) = run.take() {
            runs.push((wi, r));
        }
    }
    let mut hairpin = false;
    for (wi, (s0, s1, a, b, g, folds)) in &runs {
        let w = &t.ground_sets().kerbs()[*wi];
        let (p, q) = (w.pts[*s0], w.pts[*s1 + 1]);
        hairpin |=
            (0.5 * (p[0] + q[0]) + 76470.3).hypot(0.5 * (p[1] + q[1]) + 37501.8) < 15.0 && *g > 0.1;
        let folds = if *folds > 0 {
            format!("; {folds} segments folding over themselves left out whole")
        } else {
            String::new()
        };
        println!(
            "kerb {wi} segments {s0} to {s1}, ({:.1}, {:.1}) to ({:.1}, {:.1}): cut along {a:.1} m, wholly {b:.1} m, {g:.2} m2 of slab left out{folds}",
            p[0], p[1], q[0], q[1]
        );
    }
    println!(
        "{} runs of kerb cut at the asphalt; {switched} quads whose kept part switches sides",
        runs.len()
    );
    assert!(hairpin, "the hairpin's fold is not cut");
    // (`kerb_segment` assumes the kept parts of two cross lines in a row overlap)
    assert_eq!(switched, 0, "quads whose kept part switches sides across");
}

/// No kerb stands on a structure: at every kerb's points and every 0.25 m along its two
/// edges and its line, the level the slab's top stands on (the model's level just under
/// it, no ground set) is the model's ground within 0.6 m, not a deck over a valley or a
/// road (the feet are put by the ground, `ground_at`, which knows no decks: on a deck a
/// side would reach down to the valley floor). And the tallest side or end the set makes
/// (top less foot) stays under 3 m: by the bank's rule a side reaches `BANK_UNDER` under
/// the lowest ground within `BANK_OUT`, so it is tall where the ground falls away beside
/// the pavement (2.86 m measured, at (-88740.9, -39045.3)); the bound keeps one that
/// reached a valley floor from passing.
#[test]
fn no_kerb_stands_on_a_structure() {
    let Some((_, t)) = scene() else { return };
    let (mut n, mut on, mut worst) = (0usize, Vec::new(), 0.0f64);
    let mut tallest = (0.0f64, [0.0; 3]);
    let mut buf = Vec::new();
    for w in t.ground_sets().kerbs() {
        let h = 0.5 * w.thick;
        for i in 0..w.pts.len() - 1 {
            let len = (w.pts[i + 1][0] - w.pts[i][0]).hypot(w.pts[i + 1][1] - w.pts[i][1]);
            let k = (len / 0.25).ceil().max(1.0) as usize;
            for j in 0..=k {
                let f = j as f64 / k as f64;
                let y = w.top[i] + f * (w.top[i + 1] - w.top[i]);
                for o in [-h, 0.0, h] {
                    let p = kerb_at(w, i, f, o);
                    let level = t.level_height_bare(p[0], p[1], y - 0.05);
                    let d = level - t.ground_at(p[0], p[1]);
                    worst = worst.max(d.abs());
                    if d.abs() > 0.6 {
                        on.push((p, d));
                    }
                    n += 1;
                }
            }
            buf.clear();
            m7_scene::ground::kerb_tris(t, w, i, &mut buf);
            for (p, _) in &buf {
                let (lo, hi) = p.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, q| {
                    (a.0.min(q[1]), a.1.max(q[1]))
                });
                if hi - lo > tallest.0 {
                    tallest = (hi - lo, p[0]);
                }
            }
        }
    }
    println!(
        "{n} points on kerbs: the level under the slab is the ground's within {worst:.2} m but at {}; the tallest side {:.2} m at ({:.1}, {:.1})",
        on.len(),
        tallest.0,
        tallest.1[0],
        tallest.1[2]
    );
    assert!(
        on.is_empty(),
        "kerbs on a structure: {:?}",
        &on[..on.len().min(10)]
    );
    assert!(tallest.0 < 3.0, "a kerb's side {:.2} m tall", tallest.0);
}

/// A platform's point `o` across at `f` along its segment `k` (as `slab_segment` puts it).
fn platform_at(p: &m7_scene::ground::Platform, k: usize, f: f64, o: f64) -> [f64; 2] {
    let (pts, _) = p.points();
    let (na, nb) = (p.normal(k), p.normal(k + 1));
    let a = [pts[k][0] + o * na[0], pts[k][1] + o * na[1]];
    let b = [pts[k + 1][0] + o * nb[0], pts[k + 1][1] + o * nb[1]];
    [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])]
}

/// The offsets across a platform: its track-side edge and its back, signed.
fn platform_span(p: &m7_scene::ground::Platform) -> (f64, f64) {
    (p.side * PLATFORM_EDGE, p.side * PLATFORM_BACK)
}

/// How far (x, z) lies in plan from the centre line of a railway line other than `own` whose
/// formation there is within 2 m of `f` (the tracks at a station run at one level), from
/// the scene's lines themselves; infinite if none. A record that continues `own` end to end
/// (`ground::continues`) is `own`'s track in another record, as the set takes it, and is
/// not another: `a_platforms_top_is_felt` holds how many there are to the measured count,
/// so that the set's rule cannot hide a real second track from this judge.
fn other_track(scene: &Scene, own: usize, x: f64, z: f64, f: f64) -> f64 {
    let mut best = f64::INFINITY;
    for (li, l) in scene.railway.iter().enumerate() {
        // (a record continuing the platform's own track end to end is its track, as the set
        // takes it: `ground::continues`)
        if li == own || m7_scene::ground::continues(&scene.railway[own].pts, &l.pts) {
            continue;
        }
        for w in l.pts.windows(2) {
            let d = [w[1][0] - w[0][0], w[1][2] - w[0][2]];
            let dd = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
            let u = (((x - w[0][0]) * d[0] + (z - w[0][2]) * d[1]) / dd).clamp(0.0, 1.0);
            let e = (x - w[0][0] - u * d[0]).hypot(z - w[0][2] - u * d[1]);
            if e < best && (w[0][1] + u * (w[1][1] - w[0][1]) - f).abs() < 2.0 {
                best = e;
            }
        }
    }
    best
}

/// A platform's top is felt: along every platform every 0.25 m, 5 cm inside its edge and its
/// back and in its middle, the set's top is the formation + `PLATFORM_TOP` (linear along
/// each segment) within 1 mm, and what is felt there is at least that (the model's own
/// ground may stand over it: counted). Points over another track's bed, judged from the
/// scene's lines (`other_track`: within `SHOULDER_HALF` of another line's centre line at the
/// platform's level, and the platform's ramp there, `FACE` more), are left out: at most 150
/// (146 measured, a regression band), all at the one place measured (x 3347.6 to 3378.5, z
/// 255.3 to 255.7: where a second track runs in beside a platform at its western end, the
/// platform's track from (-75242.0, -37445.4)), and where they lie more than 1 cm inside another
/// track's bed no platform is felt at all. Records continuing a platform's own track end to
/// end (taken as that track by the set and by `other_track`): as many as measured,
/// `PLATFORM_TRACK_RECORDS`. Figures of tusa-cefalu of scene pack 3, as of pack 2.
/// How many railway records continue a platform's own track end to end (`ground::continues`)
/// over all platforms (tusa-cefalu of scene pack 3, as of pack 2: 0 measured; each
/// platform's track is one record through the station). A change means a record the set
/// takes as the platform's own track: look at it before changing this.
const PLATFORM_TRACK_RECORDS: usize = 0;

#[test]
fn a_platforms_top_is_felt() {
    let Some((scene, t)) = scene() else { return };
    let ps = t.ground_sets().platforms();
    assert!(!ps.is_empty(), "no platform");
    let (mut n, mut over, mut worst, mut cut) = (0usize, 0usize, 0.0f64, 0usize);
    let mut cut_box = [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in ps {
        let (e, b) = platform_span(p);
        let (pts, top) = p.points();
        let line = &scene.railway[p.line].pts;
        for k in 0..pts.len() - 1 {
            let len = (pts[k + 1][0] - pts[k][0]).hypot(pts[k + 1][1] - pts[k][1]);
            let m = (len / 0.25).ceil().max(1.0) as usize;
            for j in 0..=m {
                let f = (j as f64 / m as f64).clamp(1e-4 / len, 1.0 - 1e-4 / len);
                let y = top[k] + f * (top[k + 1] - top[k]);
                // (the formation + the platform's top, from the line itself)
                let yl = line[p.i0 + k][1] + f * (line[p.i0 + k + 1][1] - line[p.i0 + k][1]);
                assert!((y - yl - PLATFORM_TOP).abs() < 1e-9);
                for o in [e + p.side * 0.05, 0.5 * (e + b), b - p.side * 0.05] {
                    let q = platform_at(p, k, f, o);
                    let e = other_track(scene, p.line, q[0], q[1], y - PLATFORM_TOP);
                    if e < SHOULDER_HALF + FACE + 0.001 {
                        if e < SHOULDER_HALF - 0.01 {
                            let g = t.set_top(q[0], q[1], y + 0.3);
                            assert!(
                                !g.is_some_and(|g| matches!(g.1, Part::Platform(_))),
                                "a platform over another track's bed at {q:?}"
                            );
                        }
                        cut += 1;
                        cut_box = [
                            cut_box[0].min(q[0]),
                            cut_box[1].max(q[0]),
                            cut_box[2].min(q[1]),
                            cut_box[3].max(q[1]),
                        ];
                        continue;
                    }
                    let g = t
                        .set_top(q[0], q[1], y + 0.3)
                        .unwrap_or_else(|| panic!("no platform under its top at {q:?}"));
                    worst = worst.max((g.0 - y).abs());
                    assert!(
                        (g.0 - y).abs() < 0.001,
                        "platform top at {q:?}: {:.4} want {y:.4} ({:?})",
                        g.0,
                        g.1
                    );
                    assert!(matches!(g.1, Part::Platform(_)), "{:?} at {q:?}", g.1);
                    let felt = t.level_height(q[0], q[1], y + 0.05);
                    assert!(felt >= g.0, "felt under the platform at {q:?}");
                    over += (felt > g.0) as usize;
                    n += 1;
                }
            }
        }
    }
    // (records continuing a platform's own track, taken as that track by the set and here)
    let cont = ps
        .iter()
        .map(|p| {
            let own = &scene.railway[p.line].pts;
            (scene.railway.iter().enumerate())
                .filter(|(li, l)| *li != p.line && m7_scene::ground::continues(own, &l.pts))
                .count()
        })
        .sum::<usize>();
    println!(
        "{} platforms ({cont} records continuing their tracks): {n} points on their tops within {worst:.5} m of the top; {over} where the model's ground stands over it; {cut} left out where a platform is cut over another track's bed, x {:.1} to {:.1}, z {:.1} to {:.1}",
        ps.len(),
        cut_box[0],
        cut_box[1],
        cut_box[2],
        cut_box[3]
    );
    assert!(n > 1_000, "{n}");
    assert_eq!(
        cont, PLATFORM_TRACK_RECORDS,
        "records continuing a platform's own track"
    );
    assert!(cut > 0 && cut <= 150, "{cut} left out");
    assert!(
        cut_box[0] >= -75273.0 && cut_box[1] <= -75243.0 && cut_box[2] >= -37442.0 && cut_box[3] <= -37440.0,
        "points left out beyond the one place: {cut_box:?}"
    );
}

/// The bed beside a platform is the bed as it was: along every platform's track every
/// 0.25 m, across from 3 m on the far side to just short of the platform's edge (1 mm), at
/// three heights, the set's answer is the one its other parts give (the chunk without the
/// platform's triangles), the same bits.
#[test]
fn the_bed_beside_a_platform_is_unchanged() {
    let Some((_, t)) = scene() else { return };
    let mut n = 0usize;
    let mut bare: std::collections::HashMap<Key, GroundChunk> = Default::default();
    for p in t.ground_sets().platforms() {
        let (e, _) = platform_span(p);
        let (pts, top) = p.points();
        for k in 0..pts.len() - 1 {
            let len = (pts[k + 1][0] - pts[k][0]).hypot(pts[k + 1][1] - pts[k][1]);
            let m = (len / 0.25).ceil().max(1.0) as usize;
            for j in 0..m {
                let f = j as f64 / m as f64;
                let y = top[k] + f * (top[k + 1] - top[k]) - PLATFORM_TOP;
                for i in 0..=60 {
                    // (from 3 m on the far side to 1 mm short of the edge)
                    let o = p.side * (-3.0 + (e.abs() - 0.001 + 3.0) * i as f64 / 60.0);
                    let q = platform_at(p, k, f, o);
                    let key = key_of(q[0], q[1]);
                    let chunk = bare.entry(key).or_insert_with(|| {
                        let tris = t
                            .ground_chunk(key)
                            .expect("a chunk")
                            .tris()
                            .iter()
                            .copied()
                            // (the earth behind walls is not `top`'s: a chunk made by
                            // `GroundChunk::new` would list it as any other part)
                            .filter(|g| {
                                !matches!(g.part, Part::Platform(_) | Part::Fill | Part::WallTop)
                            })
                            .collect();
                        GroundChunk::new(key.0 as f64 * CHUNK, key.1 as f64 * CHUNK, tris)
                    });
                    for dy in [0.3, 1.0, 2.0] {
                        let a = t.set_top(q[0], q[1], y + dy).map(|g| g.0.to_bits());
                        let b = chunk.top(q[0], q[1], y + dy).map(|g| g.0.to_bits());
                        assert_eq!(a, b, "the bed changed at {q:?}, {o:.3} across");
                        n += 1;
                    }
                }
            }
        }
    }
    println!("{n} lookups beside the platforms: the bed's own");
    assert!(n > 10_000, "{n}");
}

/// No platform lies over another track's bed: every corner of every platform triangle is
/// at least the bed's half width (`SHOULDER_HALF`, the shoulders' foot; 1 mm for rounding)
/// off every other line's centre line. Printed: the nearest, and where the rule cuts a
/// platform (its slab's plan area left out). Each triangle is also in the set of its
/// segment's chunk, inside the outline that marks the coarse map, on marked cells; and no
/// quad's kept part switches sides.
#[test]
fn no_platform_over_another_track() {
    let Some((scene, t)) = scene() else { return };
    let sets = t.ground_sets();
    let (mut buf, mut whole) = (Vec::new(), Vec::new());
    let mut nearest = (f64::INFINITY, [0.0; 3], 0usize);
    let (mut n, mut switched) = (0usize, 0usize);
    let area = |v: &[([[f64; 3]; 3], m7_scene::ground::SlabFace)]| {
        v.iter()
            .filter(|q| {
                matches!(
                    q.1,
                    m7_scene::ground::SlabFace::Stone | m7_scene::ground::SlabFace::Paving
                )
            })
            .map(|(p, _)| {
                0.5 * ((p[1][0] - p[0][0]) * (p[2][2] - p[0][2])
                    - (p[2][0] - p[0][0]) * (p[1][2] - p[0][2]))
                    .abs()
            })
            .sum::<f64>()
    };
    for (pi, p) in sets.platforms().iter().enumerate() {
        let (pts, _) = p.points();
        let nrm = |k: usize| p.normal(k);
        let line = p.slab(&nrm);
        let mut cut = (0usize, 0.0f64, None::<[f64; 2]>);
        for k in 0..pts.len() - 1 {
            buf.clear();
            whole.clear();
            switched += m7_scene::ground::platform_tris(t, p, k, &mut buf);
            m7_scene::ground::slab_segment(
                &line,
                k,
                &|x, z| t.ground_at(x, z),
                &|_, _, _| false,
                &mut whole,
            );
            let gone = area(&whole) - area(&buf);
            if gone > 1e-6 {
                cut = (cut.0 + 1, cut.1 + gone, cut.2.or(Some(pts[k])));
            }
            let hull = m7_scene::ground::slab_hull(&line, k);
            let anchor = p.anchor(k);
            let own: HashSet<[u64; 9]> = t
                .ground_chunk(key_of(anchor[0], anchor[1]))
                .expect("chunk")
                .tris()
                .iter()
                .filter(|g| g.own && matches!(g.part, Part::Platform(_)))
                .map(|g| bits(&g.p))
                .collect();
            for (tri, _) in &buf {
                assert!(
                    own.contains(&bits(tri)),
                    "a platform triangle not drawn from its chunk"
                );
                for q in tri {
                    assert!(
                        (0..hull.len()).all(|h| {
                            let (a, b) = (hull[h], hull[(h + 1) % hull.len()]);
                            (b[0] - a[0]) * (q[2] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]) >= -1e-9
                        }),
                        "a platform corner outside its outline at {q:?}"
                    );
                    assert!(
                        sets.marked(q[0], q[2]),
                        "a platform corner unmarked at {q:?}"
                    );
                    n += 1;
                    for (li, l) in scene.railway.iter().enumerate() {
                        if li == p.line {
                            continue;
                        }
                        for w in l.pts.windows(2) {
                            let d = [w[1][0] - w[0][0], w[1][2] - w[0][2]];
                            let dd = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
                            let u = (((q[0] - w[0][0]) * d[0] + (q[2] - w[0][2]) * d[1]) / dd)
                                .clamp(0.0, 1.0);
                            let e = (q[0] - w[0][0] - u * d[0]).hypot(q[2] - w[0][2] - u * d[1]);
                            if e < nearest.0 {
                                nearest = (e, *q, li);
                            }
                        }
                    }
                }
            }
        }
        if let Some(at) = cut.2 {
            println!(
                "platform {pi} (line {}): cut over another track's bed along {} segments from ({:.1}, {:.1}), {:.1} m2 of slab left out",
                p.line, cut.0, at[0], at[1], cut.1
            );
        }
    }
    // (a line whose end meets an end of a platform's own (1 mm): the same track in another
    // record, which must not cut it, `a_track_continuing_end_to_end_is_the_platforms_own`)
    let ends = |v: &[[f64; 3]]| [v[0], v[v.len() - 1]];
    let meeting = sets
        .platforms()
        .iter()
        .map(|p| {
            let own = &scene.railway[p.line].pts;
            scene
                .railway
                .iter()
                .enumerate()
                .filter(|(li, o)| {
                    *li != p.line
                        && o.pts.len() >= 2
                        && ends(own).iter().any(|a| {
                            ends(&o.pts)
                                .iter()
                                .any(|b| (a[0] - b[0]).hypot(a[2] - b[2]) < 1e-3)
                        })
                })
                .count()
        })
        .sum::<usize>();
    println!(
        "{n} platform corners: the nearest to another track's centre line {:.4} m (line {} at ({:.1}, {:.1})); {meeting} lines meet a platform's own end to end",
        nearest.0, nearest.2, nearest.1[0], nearest.1[2]
    );
    assert!(
        nearest.0 > SHOULDER_HALF - 0.001,
        "a platform over another track's bed"
    );
    assert_eq!(switched, 0, "quads whose kept part switches sides");
}

/// No platform stands on a structure: under every platform's top (every 0.25 m, at its
/// edge, middle and back) the model's level is its ground within 0.6 m (the feet read the
/// ground, which knows no decks), and its tallest face (top less foot) is under 5 m (by
/// the bank's rule a face reaches `BANK_UNDER` under the lowest ground within `BANK_OUT`:
/// tall where the ground falls away behind a platform, 4.20 m measured at (10854.0,
/// 1392.3); the bound keeps one that reached a valley floor from passing).
#[test]
fn no_platform_stands_on_a_structure() {
    let Some((_, t)) = scene() else { return };
    let (mut n, mut on, mut worst) = (0usize, Vec::new(), 0.0f64);
    let mut tallest = (0.0f64, [0.0; 3]);
    let mut buf = Vec::new();
    for p in t.ground_sets().platforms() {
        let (e, b) = platform_span(p);
        let (pts, top) = p.points();
        for k in 0..pts.len() - 1 {
            for j in 0..8 {
                let f = j as f64 / 8.0;
                let y = top[k] + f * (top[k + 1] - top[k]);
                for o in [e, 0.5 * (e + b), b] {
                    let q = platform_at(p, k, f, o);
                    let d = t.level_height_bare(q[0], q[1], y - 0.05) - t.ground_at(q[0], q[1]);
                    worst = worst.max(d.abs());
                    if d.abs() > 0.6 {
                        on.push((q, d));
                    }
                    n += 1;
                }
            }
            buf.clear();
            m7_scene::ground::platform_tris(t, p, k, &mut buf);
            for (tri, _) in &buf {
                let (lo, hi) = tri.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, q| {
                    (a.0.min(q[1]), a.1.max(q[1]))
                });
                if hi - lo > tallest.0 {
                    tallest = (hi - lo, tri[0]);
                }
            }
        }
    }
    println!(
        "{n} points under platforms: the model's level is the ground's within {worst:.2} m but at {}; the tallest face {:.2} m at ({:.1}, {:.1})",
        on.len(),
        tallest.0,
        tallest.1[0],
        tallest.1[2]
    );
    assert!(
        on.is_empty(),
        "platforms on a structure: {:?}",
        &on[..on.len().min(10)]
    );
    assert!(tallest.0 < 5.0, "a platform's face {:.2} m tall", tallest.0);
}

/// A roadster set down on a platform's middle, along it, settles on four wheels on the
/// platform's top.
#[test]
fn a_scheggia_settles_on_a_platform() {
    let Some((_, t)) = scene() else { return };
    for p in t.ground_sets().platforms() {
        let (e, b) = platform_span(p);
        let (pts, top) = p.points();
        let k = pts.len() / 2;
        let q = platform_at(p, k, 0.0, 0.5 * (e + b));
        let r = platform_at(p, k, 1.0, 0.5 * (e + b));
        let yaw = (-(r[1] - q[1])).atan2(r[0] - q[0]);
        let mut car = Car::new(CarParams::scheggia());
        car.set_terrain(t.clone());
        car.reset(Vector3::new(q[0], 0.05, q[1]), yaw);
        for _ in 0..2000 {
            car.step(
                0.001,
                &Controls {
                    brake: 0.3,
                    ..Default::default()
                },
            );
        }
        assert!(car.fault().is_none(), "{:?}", car.fault());
        let tl = car.telemetry();
        for (i, w) in tl.wheels.iter().enumerate() {
            assert!(w.fz > 500.0, "wheel {i} carries {:.0} N", w.fz);
            let g = t.set_top(w.contact.x, w.contact.z, w.contact.y + 0.6);
            assert!(
                g.is_some_and(|g| matches!(g.1, Part::Platform(_)) && (g.0 - top[k]).abs() < 0.05),
                "wheel {i} not on the platform: {g:?}, its top {:.3}",
                top[k]
            );
        }
        assert_eq!(tl.underbody_force, 0.0, "underbody touches");
        println!(
            "on the platform at ({:.1}, {:.1}): the wheels' ground {:.3?} over its top",
            q[0],
            q[1],
            tl.wheels.map(|w| w.terrain_height - top[k])
        );
    }
}

/// The height at plan point q of the first of `tris` whose plan holds it (1e-9 for
/// rounding), interpolated on it.
fn in_tris(tris: &[([[f64; 3]; 3], Part)], q: [f64; 2]) -> Option<f64> {
    tris.iter().find_map(|(p, _)| {
        let [a, b, c] = *p;
        let det = (b[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (b[2] - a[2]);
        if det.abs() < 1e-12 {
            return None;
        }
        let u = ((q[0] - a[0]) * (c[2] - a[2]) - (c[0] - a[0]) * (q[1] - a[2])) / det;
        let v = ((b[0] - a[0]) * (q[1] - a[2]) - (q[0] - a[0]) * (b[2] - a[2])) / det;
        (u >= -1e-9 && v >= -1e-9 && u + v <= 1.0 + 1e-9)
            .then(|| a[1] + u * (b[1] - a[1]) + v * (c[1] - a[1]))
    })
}

/// The points `a_decks_top_is_felt` leaves out under another track's bed beyond the
/// shoulders on a deck that carries two (631 measured) and those decks' first points (the
/// 13 m street deck of two tracks, the 4.6 m arch); over the shoulder's strip, the points
/// under a bed (1 620 measured) and their decks' first points: the three street decks,
/// whose line lies up to 1.2 m off the track's so that the track's own ballast stands over
/// part of the strip, the arch of two tracks, and the curved arch at (-85558, -37938), where at
/// the strip's inner edge (2.165 m) the drawn top lies 4 to 5 mm under the line's level and
/// the shoulder up to 4 mm over it (13 points). Regression bands: the measured counts.
const BED_ON_DECKS: (usize, &[[i64; 2]], usize, &[[i64; 2]]) = (
    631,
    &[[-67938, -36296], [-89227, -39188]],
    1_620,
    &[
        [-89227, -39188],
        [-85557, -37938],
        [-68612, -36445],
        [-68520, -36344],
        [-67938, -36296],
    ],
);

/// Where the bed's shoulder comes down to the formation (`BALLAST_TOP` at `BALLAST_HALF`
/// to `SHOULDER_FOOT` at `SHOULDER_HALF`, linear) [m]: past it a deck's top is over the
/// shoulder.
const SHOULDER_AT_FORMATION: f64 = 1.5 + (2.6 - 1.5) * 0.45 / 0.75;

/// How far the drawn top of a deck stands off its line's level over the shoulder at most [m]
/// (tusa-cefalu of scene pack 3, as of pack 2: 5.21 mm measured, the diagonal of a curved
/// deck's two flat triangles): a floor of 1 mm, which only shows the test reaches a curved
/// deck (a straight one's top is its line's level to rounding), and the band the test holds
/// it to, the measured figure rounded up to the next millimetre (a regression band).
const DECK_LEVEL_OVER_SHOULDER: (f64, f64) = (0.001, 0.006);

/// Every railway bridge deck's top beyond the bed's shoulders is felt, at the formation,
/// paved: along each deck every 0.25 m (its ends 1 mm in), across from 5 mm past where the
/// shoulder comes down to the formation (`SHOULDER_AT_FORMATION`, 2.16 m: from there the
/// deck stands over the shoulder, its foot and its ramp) to 1 cm short of the parapets
/// (`PARAPET`), the set's top under 0.3 m over the formation is the segment's drawn top (1
/// mm; that within 5 mm of the line's formation, over the shoulder within
/// `DECK_LEVEL_OVER_SHOULDER`, where the drawn quad's diagonal leaves a curved deck's level
/// most), a `Part::Deck`, the level felt is not
/// under it, and the surface is the paved cover's where the deck is what is felt. The
/// twelve 6 m decks (half width 3.0 m) have only 2.16 to 2.64 m of it each side (a 0.49 m
/// strip). Five points
/// across beyond the shoulders' foot and its ramp (`SHOULDER_HALF` + `FACE` + 1 cm), five
/// over the shoulder. Printed: where the model's own level stands over the deck's top. Left
/// out, bounded by count and place: the points under a bed (`BED_ON_DECKS`).
#[test]
fn a_decks_top_is_felt() {
    let Some((_, t)) = scene() else { return };
    let decks = t.ground_sets().deck_records();
    assert!(!decks.is_empty(), "no rail deck");
    let (mut n, mut over, mut worst, mut bed) = (0usize, 0usize, 0.0f64, 0usize);
    let mut off = 0usize;
    let lo = SHOULDER_AT_FORMATION + 0.005;
    let (mut three, mut strip, mut level_off) = (0usize, 0usize, 0.0f64);
    let mut widths = std::collections::BTreeSet::new();
    let mut bed_on: std::collections::BTreeMap<usize, (usize, [f64; 3])> = Default::default();
    let (mut bed_in, mut bed_in_on) = (0usize, std::collections::BTreeSet::new());
    for (di, sc) in decks.iter().enumerate() {
        let hi = sc.half - PARAPET - 0.01;
        assert!(
            hi > lo,
            "a deck {:.2} m wide with no top past the shoulders",
            2.0 * sc.half
        );
        three += (sc.half == 3.0) as usize;
        widths.insert((2.0 * sc.half * 100.0).round() as i64);
        let df = DeckFrame::new(sc).expect("a deck's frame");
        for i in 0..sc.pts.len() - 1 {
            // (this segment's top and its neighbours': at an offset on a curved deck the
            // line's point can lie over the next segment's top)
            let mut tris = Vec::new();
            m7_scene::ground::deck_tris(sc, i, &mut tris);
            for k in [i.checked_sub(1), Some(i + 1)].into_iter().flatten() {
                if k + 1 < sc.pts.len() {
                    m7_scene::ground::deck_tris(sc, k, &mut tris);
                }
            }
            let (l0, l1) = (df.lam(i), df.lam(i + 1));
            let len = (l1 - l0) * df.total;
            let m = (len / 0.25).ceil().max(1.0) as usize;
            for j in 0..=m {
                let f = (j as f64 / m as f64).clamp(1e-3 / len, 1.0 - 1e-3 / len);
                // (beyond the shoulders' foot and its ramp as before, five across; over the
                // shoulder five more)
                let old = SHOULDER_HALF + FACE + 0.01;
                let inner_hi = old.min(hi) - 0.005;
                for k in 0..10 {
                    let across = if k < 5 {
                        if hi <= old {
                            continue;
                        }
                        old + (hi - old) * k as f64 / 4.0
                    } else {
                        lo + (inner_hi - lo) * (k - 5) as f64 / 4.0
                    };
                    for sd in [-1.0, 1.0] {
                        let s = sd * across;
                        let (q, yc) = df.edge(s, l0 + f * (l1 - l0));
                        // (the drawn top's height there: the segment's two flat triangles;
                        // on a curved or skewed deck the line's own level `yc` differs from
                        // it by up to a millimetre or two between the corners)
                        let Some(y) = in_tris(&tris, q) else {
                            off += 1;
                            continue;
                        };
                        // (the two triangles' diagonal cuts the curved quad: off the line's
                        // level most in the deck's middle; within 5 mm beyond the shoulders'
                        // foot, 1 cm over the shoulder; the felt top is checked against the
                        // drawn one, to 1 mm, below)
                        let inner = k >= 5;
                        let tol = if inner {
                            DECK_LEVEL_OVER_SHOULDER.1
                        } else {
                            0.005
                        };
                        assert!((y - yc).abs() < tol, "{y} {yc} at {q:?}");
                        level_off = level_off.max((y - yc).abs() * inner as u8 as f64);
                        // (another track's bed on a deck wide enough for two: counted)
                        if t.set_top(q[0], q[1], y + 0.05 + 0.6)
                            .is_some_and(|g| !matches!(g.1, Part::Deck { .. }))
                        {
                            if inner {
                                bed_in += 1;
                                bed_in_on.insert([
                                    sc.pts[0][0].round() as i64,
                                    sc.pts[0][2].round() as i64,
                                ]);
                            } else {
                                bed += 1;
                                let e = bed_on.entry(di).or_insert((0, sc.pts[0]));
                                e.0 += 1;
                            }
                            continue;
                        }
                        strip += inner as usize;
                        let g = t
                            .set_top(q[0], q[1], y + 0.3)
                            .unwrap_or_else(|| panic!("no deck under its top at {q:?}"));
                        worst = worst.max((g.0 - y).abs());
                        assert!(
                            (g.0 - y).abs() < 0.001,
                            "deck top at {q:?}: {:.4} want {y:.4} ({:?})",
                            g.0,
                            g.1
                        );
                        assert!(matches!(g.1, Part::Deck { .. }), "{:?} at {q:?}", g.1);
                        let felt = t.level_height(q[0], q[1], y + 0.05);
                        assert!(felt >= g.0 - 1e-9, "felt under the deck at {q:?}");
                        assert_eq!(
                            t.surface_near(q[0], q[1], y + 0.05).0,
                            if felt > g.0 {
                                t.surface_near_model(q[0], q[1], y + 0.05).0
                            } else {
                                m7_scene::Surface::Ground(m7_scene::format::Cover::Paved)
                            },
                            "surface at {q:?}"
                        );
                        over += (felt > g.0) as usize;
                        n += 1;
                    }
                }
            }
        }
    }
    let places: Vec<(usize, [i64; 2])> = bed_on
        .values()
        .map(|(c, p)| (*c, [p[0].round() as i64, p[2].round() as i64]))
        .collect();
    println!(
        "{} rail decks ({three} of them 6 m wide; widths in cm {widths:?}): {n} points on their tops within {worst:.5} m ({strip} over the shoulder, {SHOULDER_AT_FORMATION:.3} to {:.2} m out, the drawn top there within {level_off:.5} m of the line's level); {over} where the model's level stands over it; {bed} under another track's bed on the deck, on the decks starting at {places:?}; over the shoulder {bed_in} under a bed (the track's own on a street deck whose line lies off it, or another's), on the decks starting at {bed_in_on:?}; {off} off the deck's top (its ends' corners)",
        decks.len(),
        SHOULDER_HALF + FACE + 0.01
    );
    assert!(n > 1_000, "{n}");
    assert_eq!(off, 0, "points off the deck's top");
    assert_eq!(three, 12, "6 m decks (half width 3.0 m)");
    assert!(
        level_off <= DECK_LEVEL_OVER_SHOULDER.1 && level_off >= DECK_LEVEL_OVER_SHOULDER.0,
        "the drawn top over the shoulder {level_off:.5} m off the line's level (measured 0.00521)"
    );
    assert!(strip > 1_000, "{strip} points over the shoulder");
    assert!(
        bed <= BED_ON_DECKS.0,
        "{bed} points under another track's bed"
    );
    assert!(
        bed_in <= BED_ON_DECKS.2,
        "{bed_in} points over the shoulder under a bed"
    );
    assert_eq!(
        bed_in_on.into_iter().collect::<Vec<_>>(),
        BED_ON_DECKS.3,
        "the decks with a bed over the shoulder's strip"
    );
    assert_eq!(
        places.iter().map(|p| p.1).collect::<Vec<_>>(),
        BED_ON_DECKS.1,
        "the decks carrying another track's bed"
    );
}

/// The points under the decks `a_deck_is_never_felt_from_below` leaves out, where a deck's
/// top is within 0.6 m of the level under it, by bake. (511 on pack 5: its track stood about
/// 0.9 m higher over the ground, and so did the decks over what lies under them.)
const NEAR_UNDER_DECKS: [(u64, usize); 1] = [(PACK6, 714)];

/// A deck's top is never felt from below: over each deck's plan (every 0.5 m along, every
/// 0.5 m across between the parapets), from the model's level there (the road or ground
/// under the bridge) where the deck's top stands more than `LEVEL_MARGIN` (0.6 m) over it,
/// the level felt is the one the set gave without the decks (the chunk's other parts), the
/// same bits; at least one such point is on a road (1 071 measured). Left out, bounded
/// (`NEAR_UNDER_DECKS`): the points where the deck's top is within the margin of the level
/// under it (where the deck lies on the ground, or the ground rises to it at its ends).
#[test]
fn a_deck_is_never_felt_from_below() {
    let Some((_, t)) = scene() else { return };
    let mut bare: std::collections::HashMap<Key, GroundChunk> = Default::default();
    let (mut n, mut near, mut roads) = (0usize, 0usize, 0usize);
    for sc in t.ground_sets().deck_records() {
        let Some(df) = DeckFrame::new(sc) else {
            continue;
        };
        let inn = sc.half - PARAPET;
        let m = (df.total / 0.5).ceil().max(1.0) as usize;
        let w = (2.0 * inn / 0.5).ceil() as usize;
        for j in 0..=m {
            for k in 0..=w {
                let s = -inn + 2.0 * inn * k as f64 / w as f64;
                let (q, top) = df.edge(s, j as f64 / m as f64);
                let y = t.level_height_model(q[0], q[1], t.ground_at(q[0], q[1]));
                if top <= y + 0.6 {
                    near += 1;
                    continue;
                }
                let key = key_of(q[0], q[1]);
                let chunk = bare.entry(key).or_insert_with(|| {
                    let tris = t
                        .ground_chunk(key)
                        .map(|c| {
                            c.tris()
                                .iter()
                                .copied()
                                // (the earth behind walls is not `top`'s: a chunk made by
                                // `GroundChunk::new` would list it as any other part)
                                .filter(|g| {
                                    !matches!(
                                        g.part,
                                        Part::Deck { .. } | Part::Fill | Part::WallTop
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    GroundChunk::new(key.0 as f64 * CHUNK, key.1 as f64 * CHUNK, tris)
                });
                let model = t.level_height_model(q[0], q[1], y);
                let want = match chunk.top(q[0], q[1], y + 0.6) {
                    Some((g, _)) => model.max(g),
                    None => model,
                };
                let felt = t.level_height(q[0], q[1], y);
                assert_eq!(
                    felt.to_bits(),
                    want.to_bits(),
                    "felt {felt:.3} under the deck at {q:?}, want {want:.3} (deck top {top:.3})"
                );
                roads += t.surface_near(q[0], q[1], y).1.is_some() as usize;
                n += 1;
            }
        }
    }
    println!(
        "{n} points under the rail decks felt as without them ({roads} on a road); {near} where the deck's top is within 0.6 m of the level under it, left out"
    );
    assert!(n > 1_000, "{n}");
    assert!(roads > 0, "no point under a deck on a road");
    assert!(near <= recorded(&NEAR_UNDER_DECKS), "{near} left out");
}

/// Every rail deck segment's top is in the set of every chunk it reaches, drawn from one
/// (`own`: the chunk its first corner is in), and every corner of it is in a cell the coarse
/// map marks. (Where its corners lie is checked by what is felt there:
/// `a_decks_top_is_felt`.)
#[test]
fn every_deck_in_every_chunk_it_reaches() {
    let Some((_, t)) = scene() else { return };
    let sets = t.ground_sets();
    let mut per: std::collections::HashMap<Key, HashSet<[u64; 9]>> = Default::default();
    let mut own = 0usize;
    for k in sets.keys() {
        let c = t.ground_chunk(k).expect("chunk");
        per.insert(k, c.tris().iter().map(|g| bits(&g.p)).collect());
        own += c
            .tris()
            .iter()
            .filter(|g| g.own && matches!(g.part, Part::Deck { .. }))
            .count();
    }
    let (mut n, mut buf) = (0usize, Vec::new());
    for sc in sets.deck_records() {
        for i in 0..sc.pts.len() - 1 {
            buf.clear();
            m7_scene::ground::deck_tris(sc, i, &mut buf);
            assert_eq!(buf.len(), 2, "a deck segment's top");
            let start = key_of(buf[0].0[0][0], buf[0].0[0][2]);
            for (p, _) in &buf {
                n += 1;
                assert!(per[&start].contains(&bits(p)));
                for q in p {
                    assert!(sets.marked(q[0], q[2]), "a deck's corner unmarked at {q:?}");
                    assert!(per[&key_of(q[0], q[2])].contains(&bits(p)));
                }
            }
        }
    }
    assert_eq!(own, n, "deck triangles drawn from some chunk against made");
    println!("{n} deck triangles of {} decks", sets.deck_records().len());
    // (and the fills behind their ends: the top's two triangles and two for each side
    // that has one, drawn from the chunk of the top's first corner)
    let own_ends: usize = sets
        .keys()
        .iter()
        .map(|&k| {
            t.ground_chunk(k)
                .expect("chunk")
                .tris()
                .iter()
                .filter(|g| g.own && matches!(g.part, Part::DeckEnd { .. }))
                .count()
        })
        .sum();
    let (mut m, mut sides) = (0usize, 0usize);
    for di in 0..sets.deck_records().len() {
        for end in 0..2 {
            buf.clear();
            sets.deck_end_tris(t, di, end, &mut buf);
            assert!(buf.len() >= 2, "deck {di} end {end}: no fill");
            sides += (buf.len() - 2) / 2;
            let start = key_of(buf[0].0[0][0], buf[0].0[0][2]);
            for (p, part) in &buf {
                m += 1;
                assert!(matches!(part, Part::DeckEnd { .. }));
                assert!(per[&start].contains(&bits(p)));
                for q in p {
                    assert!(sets.marked(q[0], q[2]), "a fill's corner unmarked at {q:?}");
                    assert!(per[&key_of(q[0], q[2])].contains(&bits(p)));
                }
            }
        }
    }
    assert_eq!(
        own_ends, m,
        "fill triangles drawn from some chunk against made"
    );
    println!(
        "{m} triangles of the fills behind {} decks' ends ({sides} sides of the 3 per end)",
        2 * sets.deck_records().len()
    );
}

/// No track runs on a concrete viaduct (`scenery::VIADUCT`: the road viaducts, whose deck
/// is not in the set): no railway point within 10 m in plan of any viaduct's centre line, so
/// that a rebake putting track on one fails here.
#[test]
fn no_track_on_a_viaduct() {
    let Some((scene, _)) = scene() else { return };
    let (mut n, mut nearest) = (0usize, (f64::INFINITY, [0.0; 2]));
    for v in scene
        .scenery
        .iter()
        .filter(|s| s.kind == m7_scene::format::scenery::VIADUCT)
    {
        n += 1;
        for w in v.pts.windows(2) {
            let d = [w[1][0] - w[0][0], w[1][2] - w[0][2]];
            let dd = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
            for l in &scene.railway {
                for q in &l.pts {
                    let u =
                        (((q[0] - w[0][0]) * d[0] + (q[2] - w[0][2]) * d[1]) / dd).clamp(0.0, 1.0);
                    let e = (q[0] - w[0][0] - u * d[0]).hypot(q[2] - w[0][2] - u * d[1]);
                    if e < nearest.0 {
                        nearest = (e, [q[0], q[2]]);
                    }
                }
            }
        }
    }
    println!(
        "{n} viaducts: the nearest railway point {:.1} m from one's centre line, at ({:.1}, {:.1})",
        nearest.0, nearest.1[0], nearest.1[1]
    );
    assert!(n > 0, "no viaduct");
    assert!(nearest.0 > 10.0, "track on a viaduct at {:?}", nearest.1);
}

/// The step a wheel meets rolling off a rail deck's end beside the track: at each end of
/// every deck, across from where the deck stands over the shoulder (`SHOULDER_AT_FORMATION`)
/// to the shoulders' foot (`SHOULDER_HALF`) and from there to 1 cm short of the parapets,
/// every 5 cm each side of the deck's line, the deck's top at the end less the level felt
/// 1 cm and 5 cm past it (asked at the deck's top + 5 cm). The ends are as drawn: a skewed
/// deck's along its abutments. Recorded apart: the decks whose line is the track's (both
/// ends on a track point), and the street decks whose line lies off the track. Then the
/// same wheel rolled on, every 1 cm straight out to 1 m past the fill's back edge
/// (`deck_fill_quad`): the largest fall within 2 cm on the fill and at or past its back
/// edge (asked 5 cm over the level felt the centimetre before; a fall off a sleeper's or a
/// rail's side, the bed's own 4 cm, not counted). And on the skewed decks the gap
/// at the acute corner: how far along the track from the deck's drawn end, just outside the
/// shoulders' foot, the set's ground starts (the bank's side or the fill). Since the fills
/// (`deck_end_tris`) a wheel leaving a deck's end rolls onto the fill: over the shoulder it
/// comes down onto the shoulder without a step; beyond the shoulders' foot it leaves the
/// embankment over the fill's back edge or side, as it would leave the embankment's side
/// anywhere (an open limit, docs/design.md). Bands: the measured largest (`DECK_END_STEP`,
/// `DECK_END_ROLL`, `DECK_END_GAP`).
#[test]
fn the_step_off_a_decks_end() {
    let Some((scene, t)) = scene() else { return };
    let decks = t.ground_sets().deck_records();
    let on_track = |p: [f64; 3]| {
        scene.railway.iter().any(|l| {
            l.pts
                .iter()
                .any(|q| (q[0] - p[0]).hypot(q[2] - p[2]) < 0.01)
        })
    };
    // (per kind of deck (the track's line, off it) and band (over the shoulder, beyond
    // it): step, place, deck)
    let mut worst = [[(0.0f64, [0.0; 2], 0usize); 2]; 2];
    // (rolled on: per kind, band and where (on the fill, at or past its back edge): fall,
    // place, deck)
    let mut roll = [[[(0.0f64, [0.0; 2], 0usize); 2]; 2]; 2];
    let mut gap = (0.0f64, [0.0; 2], 0usize);
    let (mut n, mut skewed, mut off_axis) = (0usize, 0usize, 0usize);
    for (di, sc) in decks.iter().enumerate() {
        let df = DeckFrame::new(sc).expect("a deck's frame");
        let (e0, e1) = df.ends_at(1.0);
        let skew = e0.abs() > 1e-6 || (e1 - df.total).abs() > 1e-6;
        skewed += skew as usize;
        let axis = on_track(sc.pts[0]) && on_track(sc.pts[sc.pts.len() - 1]);
        off_axis += !axis as usize;
        let kind = !axis as usize;
        let inn = sc.half - PARAPET - 0.01;
        for end in [0usize, 1] {
            let lam = end as f64;
            let (fill, fo) = deck_fill_quad(sc, end).expect("a deck end's fill");
            // (outwards along the line at the end, at offset s)
            let out = |s: f64| {
                let (u0, u1) = df.ends_at(s);
                let u = if end == 0 { u0 } else { u1 };
                let (a, _, _) = df.along(u);
                let (b, _, _) = df.along(if end == 0 { u - 1.0 } else { u + 1.0 });
                let o = [b[0] - a[0], b[1] - a[1]];
                let ol = o[0].hypot(o[1]);
                [o[0] / ol, o[1] / ol]
            };
            let mut s = SHOULDER_AT_FORMATION + 0.005;
            while s <= inn + 1e-9 {
                let band = (s > SHOULDER_HALF) as usize;
                for sd in [-1.0, 1.0] {
                    let (q, y) = df.edge(sd * s, lam);
                    let o = out(sd * s);
                    let at = |d: f64| [q[0] + d * o[0], q[1] + d * o[1]];
                    let felt = |d: f64, y: f64| {
                        let p = at(d);
                        t.level_height(p[0], p[1], y + 0.05)
                    };
                    let step = (y - felt(0.01, y)).max(y - felt(0.05, y));
                    if step > worst[kind][band].0 {
                        worst[kind][band] = (step, q, di);
                    }
                    // (to the fill's back edge along o: it is square to the fill's own
                    // outward direction, through its back corners)
                    let back = ((fill[3][0] - q[0]) * fo[0] + (fill[3][2] - q[1]) * fo[1])
                        / (o[0] * fo[0] + o[1] * fo[1]);
                    // (the level felt the two centimetres before, and whether a wheel there
                    // was on a sleeper or a rail: its side's fall is the bed's, not counted)
                    let (mut hist, mut k) = ([(y, false); 2], 1usize);
                    while (k as f64) * 0.01 <= back + 1.0 {
                        let d = k as f64 * 0.01;
                        let h = felt(d, hist[1].0);
                        let p = at(d);
                        let on_bed = t.set_top(p[0], p[1], h + 1e-6).is_some_and(|g| {
                            g.0 >= h - 1e-9 && matches!(g.1, Part::Sleeper | Part::Rail)
                        });
                        // (over 2 cm: a face's ramp is 1 cm wide, and a sample may fall on it)
                        let w = (d > back - 0.005) as usize;
                        for (hp, bed) in hist {
                            if !bed && hp - h > roll[kind][band][w].0 {
                                roll[kind][band][w] = (hp - h, p, di);
                            }
                        }
                        hist = [hist[1], (h, on_bed)];
                        k += 1;
                    }
                    n += 1;
                }
                s += 0.05;
            }
            if skew && axis {
                for sd in [-1.0, 1.0] {
                    // (just outside the shoulders' foot: on the bank's side or the fill)
                    let (q, y) = df.edge(sd * (SHOULDER_HALF + 0.002), lam);
                    let o = out(sd * SHOULDER_HALF);
                    let from = (0..=1000)
                        .map(|k| k as f64 * 0.01)
                        .find(|&d| {
                            t.set_top(q[0] + d * o[0], q[1] + d * o[1], y)
                                .is_some_and(|g| matches!(g.1, Part::Bank | Part::DeckEnd { .. }))
                        })
                        .unwrap_or(f64::INFINITY);
                    if from > gap.0 {
                        gap = (from, q, di);
                    }
                }
            }
        }
    }
    let half = |d: usize| decks[d].half;
    for (kind, name) in [(0, "on the track's line"), (1, "off it (street decks)")] {
        println!(
            "decks {name}: the largest step off an end over the shoulder {:.3} m at ({:.1}, {:.1}) (a deck {:.1} m wide), beyond the shoulders {:.3} m at ({:.1}, {:.1}) (a deck {:.1} m wide)",
            worst[kind][0].0,
            worst[kind][0].1[0],
            worst[kind][0].1[1],
            2.0 * half(worst[kind][0].2),
            worst[kind][1].0,
            worst[kind][1].1[0],
            worst[kind][1].1[1],
            2.0 * half(worst[kind][1].2),
        );
        for (band, bname) in [(0, "over the shoulder"), (1, "beyond the shoulders")] {
            let r = &roll[kind][band];
            println!(
                "  rolled on {bname}: the largest fall within 2 cm on the fill {:.3} m at ({:.1}, {:.1}) (a deck {:.1} m wide), at or past its back edge {:.3} m at ({:.1}, {:.1}) (a deck {:.1} m wide)",
                r[0].0,
                r[0].1[0],
                r[0].1[1],
                2.0 * half(r[0].2),
                r[1].0,
                r[1].1[0],
                r[1].1[1],
                2.0 * half(r[1].2),
            );
        }
    }
    println!(
        "{n} points at {} decks' ends ({skewed} skewed, {off_axis} off the track's line); on a skewed deck the set's ground starts at most {:.2} m past the deck's drawn end just outside the shoulders' foot, at ({:.1}, {:.1})",
        decks.len(),
        gap.0,
        gap.1[0],
        gap.1[1]
    );
    assert!(n > 900, "{n}");
    for kind in 0..2 {
        for band in 0..2 {
            assert!(
                worst[kind][band].0 <= DECK_END_STEP[kind][band],
                "{kind} {band}: {:?}",
                worst[kind][band]
            );
            for w in 0..2 {
                assert!(
                    roll[kind][band][w].0 <= DECK_END_ROLL[kind][band][w],
                    "rolled on {kind} {band} {w}: {:?}",
                    roll[kind][band][w]
                );
            }
        }
    }
    assert!(gap.0 <= DECK_END_GAP, "{gap:?}");
}

/// The largest steps `the_step_off_a_decks_end` records off a deck's end [m] (regression
/// bands over the measured, tusa-cefalu of scene pack 3). With the fills behind the ends
/// (`deck_end_tris`): 0.008 m on the decks on the track's line, over the shoulder and
/// beyond it (at (-85556.1, -37934.4), the fill's own fall over 5 cm on the skewed deck's
/// acute side), 0.007 m on the street decks; band 1 cm. Before the fills (the old bands
/// 0.31, 4.65, 3.80 and 0.05 m): on the decks on the track's line 0.301 m over the shoulder
/// (its foot, 0.30 m under the formation, at (-85556.1, -37934.4)) and 4.627 m beyond it (the
/// ground beside the embankment at (-91257.1, -38946.4)); on the street decks off it 3.781 m
/// (3.830 m on pack 2, at the same point) over the shoulder's band of the deck's line (at
/// (-68509.1, -36328.5), 1.2 m off the track: beyond the track's own shoulders) and 0.030 m
/// beyond it (the 13 m deck of two tracks).
const DECK_END_STEP: [[f64; 2]; 2] = [[0.01, 0.01], [0.01, 0.01]];
/// The largest falls within 2 cm rolling on past the end (`the_step_off_a_decks_end`; per
/// kind of deck, band across, on the fill and at or past its back edge) [m], measured: on
/// the decks on the track's line 0.006 m on the fill and over the shoulder at its back edge
/// (a wheel comes down onto the shoulder: no step), and beyond the shoulders' foot 2.366 m
/// off the fill's back edge (at (-68592.5, -36418.2): the 4 cm of a 6 m deck beyond the
/// embankment's foot, where a wheel leaves the embankment); on the street decks 0.003 m on
/// the fill and 2.862 m off its back edge in the deck line's band over the shoulder (at
/// (-68506.4, -36325.6): the line lies off the track, so that band is beyond the track's own
/// shoulders), nothing beyond. Bands 1 cm over the small ones, 4 cm over the drops.
const DECK_END_ROLL: [[[f64; 2]; 2]; 2] =
    [[[0.01, 0.01], [0.01, 2.41]], [[0.01, 2.91], [0.01, 0.01]]];
/// The longest gap at a skewed deck's acute corner, just outside the shoulders' foot,
/// before the set's ground starts: 0.01 m measured (the first sample past the drawn end;
/// the fill starts at the end), band 2 cm. Before the fills 2.97 m at (-85580.3, -37948.2),
/// where the bank's side started (the old band 3.0 m).
const DECK_END_GAP: f64 = 0.02;

/// How far from a tunnel portal's face every fill behind a deck's end stays [m] (stated
/// here: a fill nearer would run into the headwall's foot,
/// 0.5 m in front of it and `half + 3` m either side, and would need a cut of its own;
/// measured on tusa-cefalu of scene pack 3: 64 m, from a street deck's end).
const FILL_PORTAL_CLEAR: f64 = 30.0;

/// No fill behind a deck's end (`deck_fill_quad`, its outline grown by its sides' `FACE`)
/// lies on anything it would have to be cut at, so none is: sampled every 0.1 m, no point
/// on a road's asphalt (`kerb_on_asphalt`, the kerbs' rule, at the fill's level), in a
/// level crossing's box or on its road within the level margin, on another deck's plan
/// (`on_rail_deck`, its 1 m margin), in a kerb's or a platform's outline (`kerb_hull`,
/// `slab_hull`); no tunnel portal's face within `FILL_PORTAL_CLEAR`. Printed: the nearest
/// of each.
#[test]
fn no_deck_fill_on_a_road_or_a_structure() {
    let Some((scene, t)) = scene() else { return };
    let sets = t.ground_sets();
    let decks = sets.deck_records();
    let plans = sets.decks();
    let inside = |h: &[[f64; 2]], q: [f64; 2]| {
        h.len() >= 3
            && (0..h.len()).all(|k| {
                let (a, b) = (h[k], h[(k + 1) % h.len()]);
                (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]) >= -1e-9
            })
    };
    // (every kerb's and platform's segment outline, with its plan box)
    let mut hulls: Vec<(Vec<[f64; 2]>, [f64; 4])> = Vec::new();
    let mut add = |h: Vec<[f64; 2]>| {
        let b = h.iter().fold(
            [
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ],
            |b, q| {
                [
                    b[0].min(q[0]),
                    b[1].max(q[0]),
                    b[2].min(q[1]),
                    b[3].max(q[1]),
                ]
            },
        );
        hulls.push((h, b));
    };
    for w in sets.kerbs() {
        for i in 0..w.pts.len() - 1 {
            add(kerb_hull(w, i));
        }
    }
    for p in sets.platforms() {
        let nrm = |k: usize| p.normal(k);
        let l = p.slab(&nrm);
        for i in 0..p.points().0.len() - 1 {
            add(m7_scene::ground::slab_hull(&l, i));
        }
    }
    let portals: Vec<[f64; 3]> = scene
        .scenery
        .iter()
        .filter(|s| s.kind == m7_scene::format::scenery::PORTAL && !s.pts.is_empty())
        .map(|s| s.pts[0])
        .collect();
    let (mut n, mut hit) = (0usize, Vec::new());
    let (mut near_portal, mut near_xing) = (f64::INFINITY, f64::INFINITY);
    for (di, sc) in decks.iter().enumerate() {
        let others: Vec<_> = plans
            .iter()
            .enumerate()
            .filter(|(k, _)| *k != di)
            .map(|(_, d)| d.clone())
            .collect();
        for end in 0..2 {
            let (q, o) = deck_fill_quad(sc, end).expect("a deck end's fill");
            // (grown by the sides' and the back's ramps: along the end edge outwards, and
            // `o` at the back)
            let c = [q[0][0] - q[1][0], q[0][2] - q[1][2]];
            let cl = c[0].hypot(c[1]);
            let g = 1.01 * FACE;
            let along = |v: [f64; 3], k: f64, b: f64| {
                [
                    v[0] + k * c[0] / cl * g + b * o[0] * g,
                    v[1],
                    v[2] + k * c[1] / cl * g + b * o[1] * g,
                ]
            };
            let corners = [
                along(q[0], 1.0, 0.0),
                along(q[1], -1.0, 0.0),
                along(q[2], -1.0, 1.0),
                along(q[3], 1.0, 1.0),
            ];
            let e = q[0];
            for p in &portals {
                near_portal = near_portal.min((p[0] - e[0]).hypot(p[2] - e[2]));
            }
            let len = (corners[0][0] - corners[3][0])
                .hypot(corners[0][2] - corners[3][2])
                .max((corners[1][0] - corners[2][0]).hypot(corners[1][2] - corners[2][2]));
            let (mu, mv) = ((len / 0.1).ceil() as usize, (cl / 0.1).ceil() as usize);
            for i in 0..=mu {
                for j in 0..=mv {
                    let (u, v) = (i as f64 / mu as f64, j as f64 / mv as f64);
                    let lerp = |a: [f64; 3], b: [f64; 3], f: f64| {
                        [0, 1, 2].map(|r| a[r] + f * (b[r] - a[r]))
                    };
                    let p = lerp(
                        lerp(corners[0], corners[1], v),
                        lerp(corners[3], corners[2], v),
                        u,
                    );
                    let xy = [p[0], p[2]];
                    n += 1;
                    let mut what = Vec::new();
                    if kerb_on_asphalt(t, p[0], p[2], p[1], 0.0) {
                        what.push("asphalt");
                    }
                    if t.crossing_road(p[0], p[2], p[1], 0.0)
                        .is_some_and(|r| (r - p[1]).abs() <= 0.6)
                    {
                        what.push("crossing road");
                    }
                    for x in t.crossings() {
                        near_xing = near_xing.min((p[0] - x.centre[0]).hypot(p[2] - x.centre[1]));
                        if p[0] >= x.bb[0] && p[0] <= x.bb[1] && p[2] >= x.bb[2] && p[2] <= x.bb[3]
                        {
                            what.push("crossing box");
                        }
                    }
                    if m7_scene::ground::on_rail_deck(&others, p[0], p[2]) {
                        what.push("another deck");
                    }
                    if hulls.iter().any(|(h, b)| {
                        xy[0] >= b[0]
                            && xy[0] <= b[1]
                            && xy[1] >= b[2]
                            && xy[1] <= b[3]
                            && inside(h, xy)
                    }) {
                        what.push("kerb or platform");
                    }
                    if !what.is_empty() {
                        hit.push((di, end, xy, what));
                    }
                }
            }
        }
    }
    println!(
        "{n} points on the fills behind {} decks' ends: {} on something; the nearest tunnel portal {near_portal:.1} m from a fill's corner, the nearest level crossing's centre {near_xing:.1} m",
        decks.len() * 2,
        hit.len()
    );
    assert!(n > 10_000, "{n}");
    assert!(
        hit.is_empty(),
        "fills on something: {:?}",
        &hit[..hit.len().min(10)]
    );
    assert!(
        near_portal > FILL_PORTAL_CLEAR,
        "a tunnel portal {near_portal:.1} m from a deck's end"
    );
}

/// No platform lies on a road: at every platform triangle of the set (its corners and its
/// points every 0.25 m or closer) no road's asphalt (`kerb_on_asphalt`, at the road
/// roughness 0) and no level crossing's road (`crossing_road`) has its surface within 0.6
/// m of the platform there, so a platform needs no cut at the asphalt or at a level
/// crossing (the bed's, `XING_HOLD`).
#[test]
fn no_platform_on_a_road_or_a_crossing() {
    let Some((_, t)) = scene() else { return };
    let sets = t.ground_sets();
    let (mut n, mut on) = (0usize, Vec::new());
    let mut nearest = (f64::INFINITY, [0.0; 2]);
    for k in sets.keys() {
        let c = t.ground_chunk(k).expect("chunk");
        for g in c
            .tris()
            .iter()
            .filter(|g| g.own && matches!(g.part, Part::Platform(_)))
        {
            let [a, b, cc] = g.p;
            let e = [(a, b), (b, cc), (cc, a)]
                .iter()
                .map(|(p, q)| (p[0] - q[0]).hypot(p[2] - q[2]))
                .fold(0.0f64, f64::max);
            let m = (e / 0.25).ceil().max(1.0) as usize;
            for i in 0..=m {
                for j in 0..=m - i {
                    let (u, v) = (i as f64 / m as f64, j as f64 / m as f64);
                    let q = [0, 1, 2].map(|r| a[r] + u * (b[r] - a[r]) + v * (cc[r] - a[r]));
                    n += 1;
                    let road = kerb_on_asphalt(t, q[0], q[2], q[1], 0.0);
                    let xing = t
                        .crossing_road(q[0], q[2], q[1], 0.0)
                        .is_some_and(|r| (r - q[1]).abs() <= 0.6);
                    if road || xing {
                        on.push((q, road, xing));
                    }
                    for x in t.crossings() {
                        let d = (q[0] - x.centre[0]).hypot(q[2] - x.centre[1]);
                        if d < nearest.0 {
                            nearest = (d, [q[0], q[2]]);
                        }
                    }
                }
            }
        }
    }
    println!(
        "{n} points on the platforms: {} on a road or a level crossing; the nearest to a crossing's centre {:.1} m, at ({:.1}, {:.1})",
        on.len(),
        nearest.0,
        nearest.1[0],
        nearest.1[1]
    );
    assert!(n > 10_000, "{n}");
    assert!(
        on.is_empty(),
        "platforms on a road: {:?}",
        &on[..on.len().min(10)]
    );
}

/// The earth behind walls as main felt it: main's own index of it (`backfill::FillIndex`,
/// removed when the earth joined the set), kept here as the reference the set must answer
/// the same bits as. It is a faithful copy restructured, not the text itself: the same
/// triangles, grid, cell listing, order and arithmetic, with the block-and-run storage
/// replaced by a map of cells: every wall's `Backfill::surface` and `Backfill::top`
/// triangles, those standing on edge in plan left out, on 8 m blocks of 2 m cells from the
/// corner of their extent, each listed in the cells its plan box overlaps; a point's
/// highest triangle by the barycentric test with 1e-9 tolerance.
struct OldFill {
    tris: Vec<([f64; 2], [f64; 2], [f64; 2], f64, [f64; 3])>,
    x0: f64,
    z0: f64,
    nx: usize,
    nz: usize,
    cells: std::collections::HashMap<(usize, usize), Vec<u32>>,
}

impl OldFill {
    fn new(t: &SceneTerrain) -> OldFill {
        let mut tris = Vec::new();
        for (w, bf) in t.ground_sets().fills() {
            for i in 0..w.pts.len() - 1 {
                for p in bf.surface(i).chain(bf.top(w, i).into_iter().flatten()) {
                    let e1 = [p[1][0] - p[0][0], p[1][2] - p[0][2]];
                    let e2 = [p[2][0] - p[0][0], p[2][2] - p[0][2]];
                    let det = e1[0] * e2[1] - e2[0] * e1[1];
                    if det.abs() < 1e-9 {
                        continue;
                    }
                    let y = [p[0][1], p[1][1] - p[0][1], p[2][1] - p[0][1]];
                    tris.push(([p[0][0], p[0][2]], e1, e2, 1.0 / det, y));
                }
            }
        }
        let bb = |t: &([f64; 2], [f64; 2], [f64; 2], f64, [f64; 3])| {
            let xs = [t.0[0], t.0[0] + t.1[0], t.0[0] + t.2[0]];
            let zs = [t.0[1], t.0[1] + t.1[1], t.0[1] + t.2[1]];
            [
                xs.iter().copied().fold(f64::INFINITY, f64::min),
                xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                zs.iter().copied().fold(f64::INFINITY, f64::min),
                zs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            ]
        };
        let ext = tris.iter().map(bb).fold(
            [
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ],
            |e, b| {
                [
                    e[0].min(b[0]),
                    e[1].max(b[1]),
                    e[2].min(b[2]),
                    e[3].max(b[3]),
                ]
            },
        );
        let (c, n) = (8.0, 4usize);
        let (x0, z0) = ((ext[0] / c).floor() * c, (ext[2] / c).floor() * c);
        let nx = ((ext[1] - x0) / c).floor() as usize + 1;
        let nz = ((ext[3] - z0) / c).floor() as usize + 1;
        let (fx, fz) = (nx * n, nz * n);
        let f = c / n as f64;
        let mut cells: std::collections::HashMap<(usize, usize), Vec<u32>> = Default::default();
        for (j, t) in tris.iter().enumerate() {
            let b = bb(t);
            let (i0, i1) = (
                ((b[0] - x0) / f).floor() as usize,
                (((b[1] - x0) / f).floor() as usize).min(fx - 1),
            );
            let (k0, k1) = (
                ((b[2] - z0) / f).floor() as usize,
                (((b[3] - z0) / f).floor() as usize).min(fz - 1),
            );
            for k in k0..=k1 {
                for i in i0..=i1 {
                    cells.entry((i, k)).or_default().push(j as u32);
                }
            }
        }
        OldFill {
            tris,
            x0,
            z0,
            nx,
            nz,
            cells,
        }
    }

    fn at(&self, x: f64, z: f64) -> Option<f64> {
        let n = 4usize;
        let (fx, fz) = (
            (x - self.x0) / 8.0 * n as f64,
            (z - self.z0) / 8.0 * n as f64,
        );
        if !(fx >= 0.0 && fz >= 0.0 && fx < (self.nx * n) as f64 && fz < (self.nz * n) as f64) {
            return None;
        }
        let mut best: Option<f64> = None;
        for &j in self.cells.get(&(fx as usize, fz as usize))? {
            let (a, e1, e2, inv, y) = self.tris[j as usize];
            let (dx, dz) = (x - a[0], z - a[1]);
            let u = (dx * e2[1] - e2[0] * dz) * inv;
            let v = (e1[0] * dz - dx * e1[1]) * inv;
            if u < -1e-9 || v < -1e-9 || u + v > 1.0 + 1e-9 {
                continue;
            }
            let h = y[0] + u * y[1] + v * y[2];
            best = Some(best.map_or(h, |b: f64| b.max(h)));
        }
        best
    }
}

/// Points about the walls that hold ground: along every segment with earth behind it, every
/// 0.25 m, at the wall's foot on its open side (5, 20 and 50 cm off the face), on its top
/// band, on the earth (every 0.3 m out to 2.7 m behind the back face) and 1 um either side
/// of the faces and the strip's outer edge; with the wall's segment and the scene wall.
fn wall_points(t: &SceneTerrain) -> Vec<([f64; 2], usize, usize)> {
    let mut out = Vec::new();
    for (wi, w) in t.ground_sets().fills().iter().map(|(w, _)| w).enumerate() {
        let bf = &t.ground_sets().fills()[wi].1;
        for i in 0..w.pts.len() - 1 {
            if bf.quads(i).is_empty() {
                continue;
            }
            let (a, b) = (w.pts[i], w.pts[i + 1]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if l < 1e-6 {
                continue;
            }
            let n = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
            let (sd, h) = (bf.segs[i].0, 0.5 * w.thick);
            let mut offs = vec![-h - 0.05, -h - 0.2, -h - 0.5, -h - 1e-6, -h + 1e-6, 0.0];
            offs.extend([h - 1e-6, h + 1e-6]);
            offs.extend((0..=9).map(|k| h + 0.3 * k as f64));
            offs.extend([h + 2.4 - 1e-6, h + 2.4 + 1e-6]);
            let m = (l / 0.25).ceil() as usize;
            for j in 0..=m {
                let f = j as f64 / m as f64;
                let p = [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])];
                for &o in &offs {
                    out.push(([p[0] + sd * o * n[0], p[1] + sd * o * n[1]], wi, i));
                }
            }
        }
    }
    out
}

/// A wall's foot feels what it felt on main, bit for bit (the plan's review focus): at every
/// point of `wall_points` the set's earth (`GroundSets::fill_at`, through the coarse map) is
/// main's index's (`OldFill`) to the bit, the chunk's own answer without the coarse map is
/// the same, and the model's felt level there (`level_height_model`, at the ground and
/// 0.3 m and 3 m over it) is the same through the set as through the model alone
/// (`without_ground_set`, the earth's own set). None is left out.
#[test]
fn a_walls_foot_feels_as_on_main() {
    let Some((scene, t)) = scene() else { return };
    let old = OldFill::new(t);
    let g = t.ground_sets();
    assert!(
        g.fills().len() > 100,
        "{} walls hold ground",
        g.fills().len()
    );
    let bare = SceneTerrain::new(scene).without_ground_set();
    let pts = wall_points(t);
    let (mut n, mut on, mut over) = (0usize, 0usize, 0usize);
    for &(p, _, _) in &pts {
        let (x, z) = (p[0], p[1]);
        let want = old.at(x, z);
        let got = g.fill_at(t, x, z);
        let direct = t.ground_chunk(key_of(x, z)).and_then(|c| c.fill_at(x, z));
        let b = |v: Option<f64>| v.map(f64::to_bits);
        assert_eq!(b(got), b(want), "the earth at ({x}, {z})");
        assert_eq!(b(direct), b(want), "the chunk's earth at ({x}, {z})");
        on += want.is_some() as usize;
        let ga = t.ground_at(x, z);
        for dy in [0.0, 0.3, 3.0] {
            let (a, c) = (
                t.level_height_model(x, z, ga + dy),
                bare.level_height(x, z, ga + dy),
            );
            assert_eq!(a.to_bits(), c.to_bits(), "felt at ({x}, {z}, {})", ga + dy);
            over += (a > t.level_height_bare(x, z, ga + dy)) as usize;
        }
        n += 1;
    }
    assert!(
        n > 100_000 && on > 50_000 && over > 10_000,
        "{n} points, {on} on the earth, {over} felt over the bare ground"
    );
    println!("{n} points by {} walls: the earth the same bits as main's index at all, {on} on it; {over} levels felt over the bare ground, the same through the set and the model alone", g.fills().len());
}

/// The earth that a level crossing's bed asks for while its chunk is built
/// (`GroundSets::fill_direct`, read from the walls) is the set's and main's: every 0.25 m
/// over every crossing's box.
#[test]
fn the_earth_at_a_level_crossing_is_the_sets() {
    let Some((_, t)) = scene() else { return };
    let old = OldFill::new(t);
    let g = t.ground_sets();
    let (mut n, mut on) = (0usize, 0usize);
    for c in t.crossings() {
        let (nx, nz) = (
            ((c.bb[1] - c.bb[0]) / 0.25).ceil() as usize,
            ((c.bb[3] - c.bb[2]) / 0.25).ceil() as usize,
        );
        for k in 0..=nz {
            for i in 0..=nx {
                let x = (c.bb[0] + 0.25 * i as f64).min(c.bb[1]);
                let z = (c.bb[2] + 0.25 * k as f64).min(c.bb[3]);
                let (a, b, d) = (g.fill_direct(x, z), g.fill_at(t, x, z), old.at(x, z));
                let bits = |v: Option<f64>| v.map(f64::to_bits);
                assert_eq!(bits(a), bits(d), "({x}, {z})");
                assert_eq!(bits(b), bits(d), "({x}, {z})");
                n += 1;
                on += d.is_some() as usize;
            }
        }
    }
    assert!(n > 1000, "{n} points in {} crossings", t.crossings().len());
    println!("{n} points in {} crossings' boxes, {on} on the earth behind a wall ({} wall segments read there)", t.crossings().len(), g.xing_fill_count());
    // (1 618 measured: the comparison reaches the earth, not only the points beside it)
    assert!(on > 0, "no point in a crossing's box on the earth");
}

/// Every wall segment's earth is in the set of every chunk it reaches (each triangle in the
/// chunk of each of its corners, the cells under its corners and its centroid marked on
/// the coarse map) and drawn from one chunk (`own`): the chunk its segment starts in.
#[test]
fn every_fill_triangle_in_every_chunk_it_reaches() {
    let Some((_, t)) = scene() else { return };
    let sets = t.ground_sets();
    let mut per: std::collections::HashMap<Key, HashSet<[u64; 9]>> = Default::default();
    let mut own = 0usize;
    for k in sets.keys() {
        let c = t.ground_chunk(k).expect("chunk");
        per.insert(k, c.tris().iter().map(|g| bits(&g.p)).collect());
        own += c
            .tris()
            .iter()
            .filter(|g| g.own && matches!(g.part, Part::Fill | Part::WallTop))
            .count();
    }
    let (mut n, mut tops) = (0usize, 0usize);
    for (w, bf) in sets.fills() {
        for i in 0..w.pts.len() - 1 {
            let start = key_of(w.pts[i][0], w.pts[i][1]);
            for (p, part) in m7_scene::ground::fill_tris(w, bf, i) {
                n += 1;
                tops += (part == Part::WallTop) as usize;
                assert!(per[&start].contains(&bits(&p)));
                let c = [
                    (p[0][0] + p[1][0] + p[2][0]) / 3.0,
                    (p[0][2] + p[1][2] + p[2][2]) / 3.0,
                ];
                assert!(
                    sets.marked(c[0], c[1]),
                    "a fill triangle's centroid unmarked at {c:?}"
                );
                for q in p {
                    assert!(sets.marked(q[0], q[2]), "a fill corner unmarked at {q:?}");
                    assert!(per[&key_of(q[0], q[2])].contains(&bits(&p)));
                }
            }
        }
    }
    assert!(
        n > 100_000 && tops > 1000,
        "{n} fill triangles, {tops} of walls' tops"
    );
    assert_eq!(own, n, "fill triangles drawn from some chunk against made");
    println!(
        "{n} fill triangles ({tops} of walls' tops) of {} walls",
        sets.fills().len()
    );
}

/// The earth's shape is main's: every fill triangle the set is made of (`fill_tris`: every
/// wall that holds ground in the scene's order, each segment's `Backfill::surface` then its
/// `Backfill::top`, those standing on edge in plan left out), its part and its nine
/// coordinates' bits, in that order. With `every_fill_triangle_in_every_chunk_it_reaches`
/// (each of these in every chunk it reaches, the same bits) it ties the earth felt and drawn
/// to the earth main felt. Three checks:
///
/// - On every platform, the set's earth against main's walk made again in the same run:
///   every wall of the scene in order through `backfill::backfill` at roughness scale 1.0
///   (main had no scale: 1 is the road as made) against a `Paving` of the whole scene,
///   then each segment's `surface` and `top`, those standing on edge in plan (det under
///   1e-9, main's rule) left out: triangle for triangle the same bits, the same part, the
///   same order. This shares the earth's builder with the set (`backfill`, `Paving::new`,
///   `Backfill::surface` and `top`), so it does not see a change inside them; it sees
///   everything the set does with them (which walls, the order, the roughness it passes,
///   the on-edge rule, the part given to each triangle, any copy or move of a coordinate).
/// - On every platform, the counts main's code gave (`FILL_ON_MAIN`'s first two), which
///   are integers and held on the Linux runners too: a change in the builder that adds or
///   drops a triangle.
/// - On a macOS arm64 build only, the recorded hash (FNV-1a 64 over a part byte, 0 earth or
///   1 top, and each coordinate's bits little-endian): the one tie of the coordinates to
///   main's own code. Its bits are of a macOS build, and Linux's maths library differs in
///   the last digits (seen on GitHub's Linux runners: the counts agreed, the hash did not),
///   as with the roadster's trace (`.github/workflows/ci.yml`); elsewhere the test prints
///   that the hash check is skipped (seen with `--nocapture`: a passing test's output is
///   not shown otherwise). The hash also rests on the macOS maths library (the roughness
///   calls sin, cos and exp): a system update could change it, as it could the roadster's
///   trace; it is then recorded again only after the earth's builder is shown unchanged.
///
/// `FILL_ON_MAIN` is tusa-cefalu of scene pack 3 (sha256 3ce18890..., `packaging/scenes.txt`):
/// recorded from main's own code at d330a8c, before the earth joined the set, not taken
/// from this code. It cannot be recomputed in this tree: main's index and its `Backfill`
/// without the roughness argument are gone, and the walk here reads this tree's `Backfill`,
/// so it would only check this code against itself. The way to recompute it (a throwaway
/// test run in a checkout of d330a8c) is in `docs/developing.md`, "The earth's hash". The
/// same walk there gives scene pack 3's busa 851 771 triangles, 386 616 of walls' tops,
/// hash 317116a313aabed5 (not asserted: these tests read tusa-cefalu). On any other bake
/// (the town bake: 716 640 triangles, 302 058 of walls' tops, hash 79727b49c12b83ee, a
/// longest edge of 8.779 m) only the first check is made: main's code at d330a8c reads
/// format v8 and cannot walk it, and a figure of this code would check it against itself.
const FILL_ON_MAIN: (usize, usize, u64) = (118_699, 49_748, 0xfdca_04c0_0b77_b267);

/// The longest plan edge of those triangles [m] (tusa-cefalu of scene pack 3: 8.78 m,
/// measured), and the band it is held to: `fill_eps` grows a triangle's cells by 5e-9 of
/// it, the 44 nm of `docs/design.md` (a regression band).
const FILL_LONGEST_EDGE: (f64, f64) = (8.78, 8.80);

#[test]
fn the_earths_triangles_are_mains() {
    let Some((scene, t)) = scene() else { return };
    // (main's walk, made again here from the scene: the reference of the first check)
    let pav = m7_scene::backfill::Paving::new(scene, &|_| true);
    let mut walked: Vec<([[f64; 3]; 3], Part)> = Vec::new();
    for w in &scene.walls {
        let Some(bf) = m7_scene::backfill::backfill(t, w, &pav, 1.0) else {
            continue;
        };
        for i in 0..w.pts.len() - 1 {
            let s = bf.surface(i).map(|p| (p, Part::Fill));
            let top = bf
                .top(w, i)
                .into_iter()
                .flatten()
                .map(|p| (p, Part::WallTop));
            for (p, part) in s.chain(top) {
                let e1 = [p[1][0] - p[0][0], p[1][2] - p[0][2]];
                let e2 = [p[2][0] - p[0][0], p[2][2] - p[0][2]];
                if (e1[0] * e2[1] - e2[0] * e1[1]).abs() < 1e-9 {
                    continue;
                }
                walked.push((p, part));
            }
        }
    }
    let bits = |p: &[[f64; 3]; 3]| p.map(|q| q.map(f64::to_bits));
    let mut set_tris = 0usize;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |b: &[u8]| {
        for &x in b {
            h ^= x as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    let (mut n, mut tops, mut longest) = (0usize, 0usize, 0.0f64);
    for (w, bf) in t.ground_sets().fills() {
        for i in 0..w.pts.len() - 1 {
            for (p, part) in m7_scene::ground::fill_tris(w, bf, i) {
                let (wp, wpart) = walked
                    .get(set_tris)
                    .expect("the set has more earth than main's walk");
                assert!(
                    bits(&p) == bits(wp) && part == *wpart,
                    "earth triangle {set_tris}: the set's {p:?} {part:?}, main's walk {wp:?} {wpart:?}"
                );
                set_tris += 1;
                let tag = (part == Part::WallTop) as u8;
                for k in 0..3 {
                    let (a, b) = (p[k], p[(k + 1) % 3]);
                    longest = longest.max((b[0] - a[0]).hypot(b[2] - a[2]));
                }
                n += 1;
                tops += tag as usize;
                feed(&[tag]);
                for q in p.iter().flatten() {
                    feed(&q.to_bits().to_le_bytes());
                }
            }
        }
    }
    assert_eq!(
        set_tris,
        walked.len(),
        "the set's earth triangles against main's walk"
    );
    println!("{n} fill triangles, {tops} of walls' tops, hash {h:016x}; longest plan edge {longest:.4} m; the same bits, parts and order as main's walk made here");
    if bake() == PACK3 {
        assert_eq!(
            (n, tops),
            (FILL_ON_MAIN.0, FILL_ON_MAIN.1),
            "the earth's triangle counts against main's"
        );
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        assert_eq!(
            h, FILL_ON_MAIN.2,
            "the earth's hash against main's (a macOS arm64 build)"
        );
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        println!(
            "the hash check against main's ({:016x}) skipped: it is of a macOS arm64 build",
            FILL_ON_MAIN.2
        );
    } else {
        println!("not scene pack 3: the counts and hash of main's code are not checked");
    }
    assert!(
        longest >= FILL_LONGEST_EDGE.0 - 0.01 && longest <= FILL_LONGEST_EDGE.1,
        "the longest plan edge {longest:.4} m, measured {}",
        FILL_LONGEST_EDGE.0
    );
}

/// The set's `top` never gives the earth behind walls (`Part::Fill`, `Part::WallTop`): it
/// is felt by its own rule (`GroundSets::fill_at`), and `Part::surface` has no answer of its
/// own for it. On every chunk of the scene, at every earth triangle's centre (where `top`
/// would find it if it could) and on a 1 m grid over the chunk, the chunk's `top` and the
/// set's (through the coarse map) give some other part or nothing.
#[test]
fn top_never_gives_the_earth() {
    let Some((_, t)) = scene() else { return };
    let sets = t.ground_sets();
    let earth =
        |g: Option<(f64, Part)>| g.is_some_and(|g| matches!(g.1, Part::Fill | Part::WallTop));
    let (mut centres, mut grid, mut chunks) = (0usize, 0usize, 0usize);
    for k in sets.keys() {
        let c = t.ground_chunk(k).expect("chunk");
        chunks += 1;
        for g in c
            .tris()
            .iter()
            .filter(|g| matches!(g.part, Part::Fill | Part::WallTop))
        {
            let q = [
                (g.p[0][0] + g.p[1][0] + g.p[2][0]) / 3.0,
                (g.p[0][2] + g.p[1][2] + g.p[2][2]) / 3.0,
            ];
            if key_of(q[0], q[1]) != k {
                continue;
            }
            centres += 1;
            assert!(
                !earth(c.top(q[0], q[1], f64::INFINITY)),
                "the chunk's top gives the earth at {q:?}"
            );
            assert!(
                !earth(sets.top(t, q[0], q[1], f64::INFINITY)),
                "the set's top gives the earth at {q:?}"
            );
        }
        let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
        for i in 0..CHUNK as usize {
            for j in 0..CHUNK as usize {
                let (x, z) = (x0 + i as f64 + 0.5, z0 + j as f64 + 0.5);
                grid += 1;
                assert!(
                    !earth(c.top(x, z, f64::INFINITY)),
                    "the chunk's top gives the earth at ({x}, {z})"
                );
            }
        }
    }
    println!("{chunks} chunks: {centres} earth triangles' centres and {grid} grid points, never the earth from top");
    assert!(
        chunks > 100 && centres > 50_000,
        "{chunks} chunks, {centres} centres"
    );
}

/// A narrow village street between walls: the coarse map still turns away the points on
/// every street's carriageway (every sample, every 0.25 m across its asphalt) but where a part of
/// the set may lie in their 1 m cell, and none of them feels the earth behind a wall (the
/// strip stops short of a road's formation, as `backfill::Paving::at` reads it: earth more
/// than 3 m under a bridge deck the street crosses on is under the bridge, not on its
/// asphalt). 4 033 of 532 463 pass the map (0.76 %, a regression band of 4 050): the
/// streets lie many and between walls, but mostly clear of the set.
#[test]
fn a_street_between_walls_passes_the_map_rarely() {
    let Some((_, t)) = scene() else { return };
    let g = t.ground_sets();
    let (mut n, mut pass, mut earth) = (0usize, 0usize, Vec::new());
    for ri in (0..t.road_count()).filter(|&r| t.is_street(r)) {
        for s in t.samples(ri) {
            let mut d = -s.hw[0];
            while d <= s.hw[1] {
                let (p, _, _) = t.road_point(ri, s.s, d);
                n += 1;
                if g.marked(p[0], p[1]) {
                    pass += 1;
                    // (`Paving::at`'s rule: a deck counts within 3 m of the earth)
                    if g
                        .fill_at(t, p[0], p[1])
                        .is_some_and(|f| t.level_at(p[0], p[1]).is_none_or(|l| f > l - 3.0))
                    {
                        earth.push((ri, p));
                    }
                }
                d += 0.25;
            }
        }
    }
    println!(
        "{n} street carriageway points, {pass} pass the coarse map, {} on the earth",
        earth.len()
    );
    assert!(n > 100_000, "{n}");
    assert!(
        pass <= recorded(&[(PACK6, 4050)]),
        "{pass} of {n} pass the coarse map"
    );
    assert!(
        earth.is_empty(),
        "the earth behind a wall on a street's asphalt: {:?}",
        &earth[..earth.len().min(10)]
    );
}
