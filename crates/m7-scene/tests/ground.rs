//! The ground set (`m7_scene::ground`) on the baked `tusa-cefalu` scene: the railway's bed
//! built per chunk, the same however it is asked for, and felt by the wheels where it is
//! the ground. Without the baked file (`M7_SCENES` or `assets/scenes`) they print a note
//! and pass.
//!
//!     cargo test --release -p m7-scene --test ground -- --nocapture

use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarParams, Controls, Terrain};
use m7_scene::bake::{lane_offset, lane_offset_left};
use m7_scene::ground::{
    key_of, Key, Part, BALLAST_TOP, CHUNK, RAIL_OFF, RAIL_TOP, SLEEPER_TOP, XING_HOLD, XING_PIECE,
    XING_PROUD,
};
use m7_scene::{Scene, SceneTerrain};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scene() -> Option<&'static (Scene, Arc<SceneTerrain>)> {
    static S: OnceLock<Option<(Scene, Arc<SceneTerrain>)>> = OnceLock::new();
    S.get_or_init(|| {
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
    .as_ref()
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
/// threads at once (each asking for every chunk, so that both race for each one).
#[test]
fn chunks_are_the_same_however_built() {
    let Some((scene, t)) = scene() else { return };
    let keys = t.ground_sets().keys();
    assert!(keys.len() > 50, "{} chunks hold track", keys.len());
    // (every 7th, to keep it short; reversed and interleaved in the other)
    let pick: Vec<Key> = keys.iter().copied().step_by(7).collect();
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
        let own = c.tris().iter().filter(|g| g.own).count();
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
                    // (within 3 m of the segment)
                    let d = [b[0] - a[0], b[2] - a[2]];
                    let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
                    let u = (((q[0] - a[0]) * d[0] + (q[2] - a[2]) * d[1]) / l2).clamp(0.0, 1.0);
                    let e = (q[0] - a[0] - u * d[0]).hypot(q[2] - a[2] - u * d[1]);
                    assert!(
                        e <= 3.0,
                        "line {li} segment {si}: a corner {e:.2} m from it"
                    );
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
    for l in &scene.railway {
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
                    let (Some(y0), Some(y1)) = (y0, y1) else {
                        panic!("no bed at the border at {p:?}: {y0:?} {y1:?}")
                    };
                    assert!(
                        (y0.0 - y1.0).abs() < 0.001,
                        "border at {p:?}: {:.4} and {:.4} from either side",
                        y0.0,
                        y1.0
                    );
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
/// counted and printed. In a level crossing's road the felt height is the road's or the
/// rails' standing at most `XING_PROUD` over it (1 mm more: the road is curved under the
/// bed's flat triangles); within `XING_HOLD + XING_PIECE` of its asphalt's edge the bed rises from
/// the road to its own height.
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
                            y >= r && y <= r + XING_PROUD + 0.001,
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
                            y >= r - 0.001 && y <= (c[1] + hi).max(r + XING_PROUD) + 0.001,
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
    // (regression bands: on the scene as baked, 92.7 % checked, 1.0 % under the model's
    // ground, 6.2 % beside another line in the station yards and turnouts)
    assert!(checked as f64 > 0.9 * n as f64, "{checked} of {n}");
    assert!((over as f64) < 0.02 * n as f64, "{over} of {n}");
}

/// Along every road's lanes (every 5 m, at a car's height over the road), the felt
/// height is the model's except near a level crossing, where the rails may stand up to
/// 2 cm proud of the road; under the rail bridges over roads the road is felt, not the bed
/// over it.
#[test]
fn roads_feel_as_before() {
    let Some((scene, t)) = scene() else { return };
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
                    if !(-1e-12..=XING_PROUD + 0.001).contains(&e) {
                        bad.push((ri, smp.s, d, e));
                    }
                    worst = worst.max(e);
                } else if e != 0.0 {
                    bad.push((ri, smp.s, d, e));
                }
            }
        }
    }
    println!("{n} lane points on {} roads: {at_xing} within 3 m of a level crossing (rails up to {worst:.3} m proud), {under} under a rail bridge's bed", t.road_count());
    assert!(
        bad.is_empty(),
        "{} lane points felt differently: {:?}",
        bad.len(),
        &bad[..bad.len().min(20)]
    );
    assert!(under > 0, "no lane point under a rail bridge checked");
    assert!(at_xing > 0, "no lane point at a level crossing checked");
    let _ = scene;
}

/// A roadster put on the track (the bed by the level crossing at the west end of the
/// route) settles on its four wheels, on the bed, with nothing touching its underbody,
/// and drives 30 m along the track without a fault.
#[test]
fn roadster_rides_on_the_track() {
    let Some((scene, t)) = scene() else { return };
    // (the nearest track point to the place, and the line's direction there, westwards)
    let at = [-2991.19, 487.48];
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
    let mut car = Car::new(CarParams::roadster());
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
    // the rails' 0.16 m over the ballast, so the body rides on a rail - reported, not held)
    println!("settled with the wheels' ground {settled:.3?} over the formation; 30 m in {:.1} s, underbody force at most {under:.0} N on the way, wheels on {parts:?}", car.time());
    assert!(
        parts.iter().all(|p| p.is_some()),
        "a wheel left the bed: {parts:?}"
    );
}
