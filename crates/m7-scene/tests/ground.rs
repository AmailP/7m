//! The ground set (`m7_scene::ground`) on the baked `tusa-cefalu` scene: the railway's bed
//! built per chunk, the same however it is asked for. Without the baked file (`M7_SCENES`
//! or `assets/scenes`) they print a note and pass.
//!
//!     cargo test --release -p m7-scene --test ground -- --nocapture

use m7_scene::ground::{key_of, Key, CHUNK, RAIL_OFF};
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
