//! The ground set (`m7_scene::ground`) on a made-up town (`made::town`): the railway's bed, its
//! bridge's deck, the station's platform and the earth behind walls, built per chunk, the same however
//! they are asked for, and felt by the wheels where they are the ground.
//!
//!     cargo test --release -p m7-scene --test ground -- --nocapture

mod made;

use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarParams, Controls, Terrain};
use m7_scene::shapes::DeckFrame;
use m7_scene::shapes::{lane_offset, lane_offset_left};
use m7_scene::ground::{
    deck_fill_quad, kerb_on_asphalt, key_of, GroundChunk, Key,
    Part, BALLAST_TOP, CHUNK, FACE, PARAPET, PLATFORM_BACK, PLATFORM_EDGE, PLATFORM_TOP,
    RAIL_OFF, RAIL_TOP, REACH, SHOULDER_HALF, SLEEPER_TOP, XING_HOLD, XING_PIECE,
};
use m7_scene::{Scene, SceneTerrain};
use std::collections::HashSet;
use std::sync::Arc;

fn scene() -> &'static (Scene, Arc<SceneTerrain>) {
    made::town()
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
/// chunks compared, one holding each part of the set (platform, deck, earth, wall top).
#[test]
fn chunks_are_the_same_however_built() {
    let (scene, t) = scene();
    let keys = t.ground_sets().keys();
    assert!(keys.len() > 3, "{} chunks hold something", keys.len());
    // (every other one, and the first holding each part of the set; reversed
    // and interleaved in the other)
    let mut pick: Vec<Key> = keys.iter().copied().step_by(2).collect();
    let holds = |k: Key, f: &dyn Fn(Part) -> bool| {
        t.ground_chunk(k)
            .is_some_and(|c| c.tris().iter().any(|g| f(g.part)))
    };
    let kinds: [(&str, &dyn Fn(Part) -> bool); 4] = [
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
    let (scene, _) = scene();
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
    let (scene, t) = scene();
    let sets = t.ground_sets();
    let mut per: std::collections::HashMap<Key, (HashSet<[u64; 9]>, usize)> = Default::default();
    for k in sets.keys() {
        let c = t.ground_chunk(k).expect("chunk");
        let set: HashSet<[u64; 9]> = c.tris().iter().map(|g| bits(&g.p)).collect();
        // (the bed's: the platforms' and decks' are counted by their own tests)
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
    let (scene, t) = scene();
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
    assert!(n > 10, "{n} border points");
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
    let (scene, t) = scene();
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
    assert!(checked as f64 > 0.9 * n as f64, "{checked} of {n}");
    assert!((over as f64) < 0.02 * n as f64, "{over} of {n}");
}

/// Along every road's lanes (every 5 m, at a car's height over the road), the felt
/// height is the model's, at the level crossings too (the rails flush with the road);
/// under the rail bridges over roads the road is felt, not the bed over it.
#[test]
fn roads_feel_as_before() {
    let (_, t) = scene();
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
    let (scene, t) = scene();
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
    assert!(under > 10, "{under} road points under a rail bridge");
    assert!(bad.is_empty(), "{:?}", &bad[..bad.len().min(10)]);
}

/// Across every level crossing the felt height is continuous for a car on the road:
/// along each lane and 1.5 m either side of it (every 0.5 m across), 15 m before to 15 m
/// past the track, every 5 cm, no step over 1 cm. Printed, not
/// held: the steps a wheel meets beside the asphalt (from its edge to 1.5 m out, every
/// 0.1 m) up onto the bed or down off it, where the bed rises from the road to its own
/// height.
#[test]
fn level_crossings_are_continuous() {
    let (_, t) = scene();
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

/// `top` with the coarse map's check (`GroundSets::marked`) and without it (the chunks'
/// own index only) give the same bits on a dense raster over every chunk the track
/// reaches (every 0.25 m, off the cell lines, plus the blocks' and chunks' border lines,
/// on them and 1e-9 m either side), under four heights. (The map holds every corner of
/// every triangle: `every_segment_in_every_chunk_it_reaches`.)
#[test]
fn the_coarse_map_changes_nothing() {
    let (_, t) = scene();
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

/// A roadster put on the track settles on its four wheels, on the bed, with nothing touching its underbody,
/// and drives 30 m along the track without a fault.
#[test]
fn scheggia_rides_on_the_track() {
    let (scene, t) = scene();
    // (the nearest track point to a place on the open line)
    let m = made::middle(made::cell());
    let at = [m[0] + made::TRACK, m[1] - 600.0];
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
    // (towards the longer end of the line)
    let step: i64 = if 2 * si < pts.len() { 1 } else { -1 };
    let back = si;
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
/// not another.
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
/// platform's level, and the platform's ramp there, `FACE` more), are left out, and where they lie
/// more than 1 cm inside another track's bed no platform is felt at all: the town's siding runs in
/// beside its platform.
#[test]
fn a_platforms_top_is_felt() {
    let (scene, t) = scene();
    let ps = t.ground_sets().platforms();
    assert!(!ps.is_empty(), "no platform");
    let (mut n, mut over, mut worst, mut cut) = (0usize, 0usize, 0.0f64, 0usize);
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
    println!(
        "{} platforms: {n} points on their tops within {worst:.5} m of the top; {over} where the model's ground stands over it; {cut} left out where a platform is cut over another track's bed",
        ps.len()
    );
    assert!(n > 1_000, "{n}");
    assert!(cut > 0, "no point of a platform beside another track");
}

/// The bed beside a platform is the bed as it was: along every platform's track every
/// 0.25 m, across from 3 m on the far side to just short of the platform's edge (1 mm), at
/// three heights, the set's answer is the one its other parts give (the chunk without the
/// platform's triangles), the same bits.
#[test]
fn the_bed_beside_a_platform_is_unchanged() {
    let (_, t) = scene();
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
    assert!(n > 500, "{n}");
}

/// No platform lies over another track's bed: every corner of every platform triangle is
/// at least the bed's half width (`SHOULDER_HALF`, the shoulders' foot; 1 mm for rounding)
/// off every other line's centre line. Printed: the nearest, and where the rule cuts a
/// platform (its slab's plan area left out). Each triangle is also in the set of its
/// segment's chunk, inside the outline that marks the coarse map, on marked cells; and no
/// quad's kept part switches sides.
#[test]
fn no_platform_over_another_track() {
    let (scene, t) = scene();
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
/// tall where the ground falls away behind a platform; the bound keeps one that reached a valley
/// floor from passing).
#[test]
fn no_platform_stands_on_a_structure() {
    let (_, t) = scene();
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
    let (_, t) = scene();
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

/// Where the bed's shoulder comes down to the formation (`BALLAST_TOP` at `BALLAST_HALF`
/// to `SHOULDER_FOOT` at `SHOULDER_HALF`, linear) [m]: past it a deck's top is over the
/// shoulder.
const SHOULDER_AT_FORMATION: f64 = 1.5 + (2.6 - 1.5) * 0.45 / 0.75;

/// How far the drawn top of a deck may stand off its line's level over the shoulder [m]: a curved
/// deck's two flat triangles leave it by a few millimetres along their diagonal.
const DECK_LEVEL_OVER_SHOULDER: f64 = 0.006;

/// Every railway bridge deck's top beyond the bed's shoulders is felt, at the formation,
/// paved: along each deck every 0.25 m (its ends 1 mm in), across from 5 mm past where the
/// shoulder comes down to the formation (`SHOULDER_AT_FORMATION`, 2.16 m: from there the
/// deck stands over the shoulder, its foot and its ramp) to 1 cm short of the parapets
/// (`PARAPET`), the set's top under 0.3 m over the formation is the segment's drawn top (1
/// mm; that within 5 mm of the line's formation, over the shoulder within
/// `DECK_LEVEL_OVER_SHOULDER`, where the drawn quad's diagonal leaves a curved deck's level
/// most), a `Part::Deck`, the level felt is not
/// under it, and the surface is the paved cover's where the deck is what is felt. Five points
/// across beyond the shoulders' foot and its ramp (`SHOULDER_HALF` + `FACE` + 1 cm), five
/// over the shoulder. Printed: where the model's own level stands over the deck's top. The deck
/// carries one track, on its own line: no bed lies on the strip.
#[test]
fn a_decks_top_is_felt() {
    let (_, t) = scene();
    let decks = t.ground_sets().deck_records();
    assert!(!decks.is_empty(), "no rail deck");
    let (mut n, mut over, mut worst, mut bed) = (0usize, 0usize, 0.0f64, 0usize);
    let mut off = 0usize;
    let lo = SHOULDER_AT_FORMATION + 0.005;
    let (mut strip, mut level_off) = (0usize, 0.0f64);
    for sc in decks.iter().enumerate() {
        let hi = sc.half - PARAPET - 0.01;
        assert!(
            hi > lo,
            "a deck {:.2} m wide with no top past the shoulders",
            2.0 * sc.half
        );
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
                            DECK_LEVEL_OVER_SHOULDER
                        } else {
                            0.005
                        };
                        assert!((y - yc).abs() < tol, "{y} {yc} at {q:?}");
                        level_off = level_off.max((y - yc).abs() * inner as u8 as f64);
                        // (a bed on the deck's strip: counted)
                        if t.set_top(q[0], q[1], y + 0.05 + 0.6)
                            .is_some_and(|g| !matches!(g.1, Part::Deck { .. }))
                        {
                            bed += 1;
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
    println!(
        "{} rail decks: {n} points on their tops within {worst:.5} m ({strip} over the shoulder, the drawn top there within {level_off:.5} m of the line's level); {over} where the model's level stands over it; {bed} under a bed; {off} off the deck's top (its ends' corners)",
        decks.len()
    );
    assert!(n > 300 && strip > 100, "{n} points, {strip} over the shoulder");
    assert_eq!((off, bed), (0, 0), "points off the deck's top, points under a bed");
    assert!(level_off <= DECK_LEVEL_OVER_SHOULDER, "{level_off:.5} m off the line's level");
}

/// A deck's top is never felt from below: over each deck's plan (every 0.5 m along, every
/// 0.5 m across between the parapets), from the model's level there (the road or ground
/// under the bridge) where the deck's top stands more than `LEVEL_MARGIN` (0.6 m) over it,
/// the level felt is the one the set gave without the decks (the chunk's other parts), the
/// same bits; at least one such point is on a road. Left out: the points where the deck's top is within the margin of the level
/// under it (where the deck lies on the ground, or the ground rises to it at its ends).
#[test]
fn a_deck_is_never_felt_from_below() {
    let (_, t) = scene();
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
    assert!(n > 100, "{n}");
    assert!(roads > 0, "no point under a deck on a road");
    assert!(near < n, "{near} left out of {}", n + near);
}

/// Every rail deck segment's top is in the set of every chunk it reaches, drawn from one
/// (`own`: the chunk its first corner is in), and every corner of it is in a cell the coarse
/// map marks. (Where its corners lie is checked by what is felt there:
/// `a_decks_top_is_felt`.)
#[test]
fn every_deck_in_every_chunk_it_reaches() {
    let (_, t) = scene();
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
/// comes down onto the shoulder without a step (`DECK_END_STEP`); beyond the shoulders' foot it
/// leaves the embankment over the fill's back edge or side, as it would leave the embankment's side
/// anywhere (an open limit, docs/design.md): printed, not held.
#[test]
fn the_step_off_a_decks_end() {
    let (scene, t) = scene();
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
    assert!(n > 20, "{n}");
    for kind in 0..2 {
        for band in 0..2 {
            let r = roll[kind][band];
            assert!(worst[kind][band].0 <= DECK_END_STEP, "{kind} {band}: {:?}", worst[kind][band]);
            assert!(r[0].0 <= DECK_END_STEP, "rolled on {kind} {band}: {:?}", r[0]);
            assert!(band == 1 || r[1].0 <= DECK_END_STEP, "past the fill {kind}: {:?}", r[1]);
        }
    }
    assert!(gap.0 <= DECK_END_GAP, "{gap:?}");
}

/// The largest step off a deck's end, and the largest fall within 2 cm rolling on over the fill and
/// down onto the shoulder [m] (`the_step_off_a_decks_end`).
const DECK_END_STEP: f64 = 0.01;
/// The longest gap at a skewed deck's acute corner, just outside the shoulders' foot, before the
/// set's ground starts [m]: the fill starts at the end.
const DECK_END_GAP: f64 = 0.02;

/// How far from a tunnel portal's face every fill behind a deck's end stays [m] (stated
/// here: a fill nearer would run into the headwall's foot,
/// 0.5 m in front of it and `half + 3` m either side, and would need a cut of its own).
const FILL_PORTAL_CLEAR: f64 = 30.0;

/// No fill behind a deck's end (`deck_fill_quad`, its outline grown by its sides' `FACE`)
/// lies on anything it would have to be cut at, so none is: sampled every 0.1 m, no point
/// on a road's asphalt (`kerb_on_asphalt`, the kerbs' rule, at the fill's level), in a
/// level crossing's box or on its road within the level margin, on another deck's plan
/// (`on_rail_deck`, its 1 m margin), in a platform's outline (`slab_hull`); no tunnel portal's face within `FILL_PORTAL_CLEAR`. Printed: the nearest
/// of each.
#[test]
fn no_deck_fill_on_a_road_or_a_structure() {
    let (scene, t) = scene();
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
    // (every platform's segment outline, with its plan box)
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
                        what.push("platform");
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
    assert!(n > 500, "{n}");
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
    let (_, t) = scene();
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
    assert!(n > 500, "{n}");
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
    let (scene, t) = scene();
    let old = OldFill::new(t);
    let g = t.ground_sets();
    assert!(!g.fills().is_empty(), "no wall holds ground");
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
        n > 1_000 && on > 200 && over > 100,
        "{n} points, {on} on the earth, {over} felt over the bare ground"
    );
    println!("{n} points by {} walls: the earth the same bits as main's index at all, {on} on it; {over} levels felt over the bare ground, the same through the set and the model alone", g.fills().len());
}

/// The earth that a level crossing's bed asks for while its chunk is built
/// (`GroundSets::fill_direct`, read from the walls) is the set's and main's: every 0.25 m
/// over every crossing's box.
#[test]
fn the_earth_at_a_level_crossing_is_the_sets() {
    let (_, t) = scene();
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
    assert!(n > 100, "{n} points in {} crossings", t.crossings().len());
    println!("{n} points in {} crossings' boxes, {on} on the earth behind a wall ({} wall segments read there)", t.crossings().len(), g.xing_fill_count());
}

/// Every wall segment's earth is in the set of every chunk it reaches (each triangle in the
/// chunk of each of its corners, the cells under its corners and its centroid marked on
/// the coarse map) and drawn from one chunk (`own`): the chunk its segment starts in.
#[test]
fn every_fill_triangle_in_every_chunk_it_reaches() {
    let (_, t) = scene();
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
        n > 100 && tops > 10,
        "{n} fill triangles, {tops} of walls' tops"
    );
    assert_eq!(own, n, "fill triangles drawn from some chunk against made");
    println!(
        "{n} fill triangles ({tops} of walls' tops) of {} walls",
        sets.fills().len()
    );
}

/// The longest plan edge of an earth triangle [m]: `fill_eps` grows a triangle's cells by 5e-9 of it,
/// the 44 nm of `docs/design.md`.
const FILL_LONGEST_EDGE: f64 = 8.80;

/// The earth's triangles are the walls' own: every wall of the scene in order through
/// `backfill::backfill` against a `Paving` of the whole scene, each segment's `Backfill::surface`
/// then its `Backfill::top`, those standing on edge in plan left out, are the set's (`fill_tris`),
/// the same bits, the same part, the same order. It shares the earth's builder with the set, so it
/// sees what the set does with the triangles, not a change inside the builder. No plan edge is
/// longer than `FILL_LONGEST_EDGE`.
#[test]
fn the_earths_triangles_are_the_walls_own() {
    let (scene, t) = scene();
    // (the walls' own triangles, walked here)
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
    let (mut n, mut tops, mut longest) = (0usize, 0usize, 0.0f64);
    for (w, bf) in t.ground_sets().fills() {
        for i in 0..w.pts.len() - 1 {
            for (p, part) in m7_scene::ground::fill_tris(w, bf, i) {
                let (wp, wpart) = walked
                    .get(set_tris)
                    .expect("the set has more earth than the walls");
                assert!(
                    bits(&p) == bits(wp) && part == *wpart,
                    "earth triangle {set_tris}: the set's {p:?} {part:?}, the walls' own {wp:?} {wpart:?}"
                );
                set_tris += 1;
                let tag = (part == Part::WallTop) as u8;
                for k in 0..3 {
                    let (a, b) = (p[k], p[(k + 1) % 3]);
                    longest = longest.max((b[0] - a[0]).hypot(b[2] - a[2]));
                }
                n += 1;
                tops += tag as usize;
            }
        }
    }
    assert_eq!(
        set_tris,
        walked.len(),
        "the set's earth triangles against the walls' own"
    );
    println!("{n} fill triangles, {tops} of walls' tops; longest plan edge {longest:.4} m; the same bits, parts and order as the walls' own");
    assert!(n > 100 && longest <= FILL_LONGEST_EDGE, "{n} triangles, the longest plan edge {longest:.4} m");
}

/// The set's `top` never gives the earth behind walls (`Part::Fill`, `Part::WallTop`): it
/// is felt by its own rule (`GroundSets::fill_at`), and `Part::surface` has no answer of its
/// own for it. On every chunk of the scene, at every earth triangle's centre (where `top`
/// would find it if it could) and on a 1 m grid over the chunk, the chunk's `top` and the
/// set's (through the coarse map) give some other part or nothing.
#[test]
fn top_never_gives_the_earth() {
    let (_, t) = scene();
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
        chunks > 3 && centres > 100,
        "{chunks} chunks, {centres} centres"
    );
}

/// A narrow village street between walls: the coarse map still turns away the points on
/// every street's carriageway (every sample, every 0.25 m across its asphalt) but where a part of
/// the set may lie in their 1 m cell, and none of them feels the earth behind a wall (the
/// strip stops short of a road's formation, as `backfill::Paving::at` reads it: earth more
/// than 3 m under a bridge deck the street crosses on is under the bridge, not on its
/// asphalt). At most one in ten passes the map.
#[test]
fn a_street_between_walls_passes_the_map_rarely() {
    let (_, t) = scene();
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
    assert!(n > 1_000, "{n}");
    assert!(
        10 * pass <= n,
        "{pass} of {n} pass the coarse map"
    );
    assert!(
        earth.is_empty(),
        "the earth behind a wall on a street's asphalt: {:?}",
        &earth[..earth.len().min(10)]
    );
}
