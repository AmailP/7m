//! Times `SceneTerrain::height_near` on tyre-like points along every road and prints a
//! checksum of the heights (equal checksums: bit-identical results), with the ground set
//! (`ground`) and without it.
//!   cargo run --release -p m7-scene --example lookup_bench -- SCENE.m7scene [REPS] [ROAD]
use m7_scene::terrain::SceneTerrain;
use m7_physics::terrain::Terrain;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let scene = m7_scene::format::Scene::load(std::path::Path::new(&path)).unwrap();
    let t = SceneTerrain::new(&scene);
    t.warm();
    // Points like a tyre's: around the route's right lane and around village streets.
    let mut pts = Vec::new();
    let only: Option<usize> = std::env::args().nth(3).and_then(|s| s.parse().ok());
    for ri in 0..t.road_count() {
        if only.is_some_and(|o| o != ri) { continue; }
        let ss = t.samples(ri);
        for (i, s) in ss.iter().enumerate().step_by(if ri == 0 { 3 } else { 1 }) {
            for k in 0..6 {
                let d = -2.0 + 0.8 * k as f64 + 0.013 * (i % 7) as f64;
                let a = 0.11 * k as f64;
                pts.push([s.p[0] + d * s.n[0] + a * s.n[1], s.p[1] + d * s.n[1] - a * s.n[0], s.y]);
            }
        }
    }
    let reps: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(5);
    // (the ground set's chunks built first, untimed: in the game the picture's workers
    // build them ahead of the car)
    let t0 = std::time::Instant::now();
    for k in t.ground_sets().keys() {
        t.ground_chunk(k);
    }
    let (n, bytes) = t.ground_sets().built();
    println!("ground set: {n} chunks built in {:.0} ms, {:.1} MB", t0.elapsed().as_secs_f64() * 1e3, bytes as f64 / 1e6);
    let run = |t: &SceneTerrain, what: &str| {
        let mut sum = 0u64;
        let mut acc = 0.0;
        let t0 = std::time::Instant::now();
        for _ in 0..reps {
            for p in &pts {
                let h = t.height_near(p[0], p[1], p[2] + 0.3);
                sum = sum.rotate_left(5) ^ h.to_bits();
                acc += h;
            }
        }
        let dt = t0.elapsed().as_secs_f64();
        println!("{what}: {} points, {:.1} ns/query, checksum {:016x}, acc {:.6}", pts.len(), dt * 1e9 / (reps * pts.len()) as f64, sum, acc);
    };
    run(&t, "with the ground set");
    let with: Vec<f64> = pts.iter().map(|p| t.height_near(p[0], p[1], p[2] + 0.3)).collect();
    let bare = t.without_ground_set();
    run(&bare, "without it (the model alone)");
    let (mut n, mut worst, mut at) = (0usize, 0.0f64, [0.0; 2]);
    for (p, w) in pts.iter().zip(&with) {
        let d = w - bare.height_near(p[0], p[1], p[2] + 0.3);
        if d != 0.0 {
            n += 1;
            if d.abs() > worst.abs() {
                (worst, at) = (d, [p[0], p[1]]);
            }
        }
    }
    println!("points felt differently with the set: {n}, the largest by {worst:+.4} m at ({:.1}, {:.1})", at[0], at[1]);
}
