//! Height-lookup and physics-step timing on a baked scene (debug aid):
//! `cargo run --release -p m7-scene --example bench -- FILE [time | dump OUT | check IN]`.
//!
//! `time` (default): physics steps/s at route stations (the driving loop of the tusa
//! test), ns per height / mu query near them, µs per nearest-sample lookup.
//! `dump OUT` / `check IN`: write / compare (exactly) heights, surfaces and nearest
//! lookups at many random points, to check that a lookup change does not change results.
use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarParams, Controls, Terrain};
use m7_scene::format::flags;
use m7_scene::SceneTerrain;
use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Instant;

struct Lcg(u64);
impl Lcg {
    fn f(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).cloned().unwrap_or("assets/scenes/tusa-cefalu.m7scene".into());
    let scene = m7_scene::Scene::load(std::path::Path::new(&path)).expect("load");
    let t = Arc::new(SceneTerrain::new(&scene));
    match args.get(2).map(String::as_str).unwrap_or("time") {
        "dump" => std::fs::write(&args[3], dump(&t)).expect("write"),
        "check" => {
            let want = std::fs::read_to_string(&args[3]).expect("read");
            let got = dump(&t);
            let (mut n, mut bad) = (0, 0);
            for (a, b) in want.lines().zip(got.lines()) {
                n += 1;
                if a != b {
                    bad += 1;
                    if bad <= 10 {
                        println!("differs:\n  old {a}\n  new {b}");
                    }
                }
            }
            assert_eq!(want.lines().count(), got.lines().count(), "line count");
            println!("{n} lines compared, {bad} differ");
            assert!(bad == 0);
        }
        // Step at one station for a while (for a sampling profiler).
        "prof" => {
            let s: f64 = args[3].parse().unwrap();
            let t0 = Instant::now();
            while t0.elapsed().as_secs_f64() < 8.0 {
                steps_per_s(&t, s);
            }
        }
        _ => time(&t),
    }
}

fn dump(t: &SceneTerrain) -> String {
    let mut out = String::new();
    let patches: Vec<_> = t.patches().cloned().collect();
    let g = t.grid();
    for k in [1.0, 0.0] {
        t.set_roughness(k);
        let mut rng = Lcg(7);
        for n in 0..400_000 {
            let r = rng.f();
            let (x, z) = if r < 0.25 {
                // Along the route (bridges, tunnels, walls), up to 30 m off it.
                let ss = t.samples(0);
                let s = &ss[(rng.f() * (ss.len() - 1) as f64) as usize];
                let d = (rng.f() - 0.5) * 60.0;
                (s.p[0] + d * s.n[0] + rng.f() - 0.5, s.p[1] + d * s.n[1] + rng.f() - 0.5)
            } else if r < 0.45 {
                let ri = (rng.f() * t.road_count() as f64) as usize % t.road_count();
                let ss = t.samples(ri);
                let s = &ss[(rng.f() * (ss.len() - 1) as f64) as usize];
                (s.p[0] + (rng.f() - 0.5) * 50.0, s.p[1] + (rng.f() - 0.5) * 50.0)
            } else if r < 0.9 && !patches.is_empty() {
                let p = &patches[(rng.f() * patches.len() as f64) as usize % patches.len()];
                let (w, h) = (p.cell * (p.nx - 1) as f64, p.cell * (p.nz - 1) as f64);
                (p.x0 - 5.0 + rng.f() * (w + 10.0), p.z0 - 5.0 + rng.f() * (h + 10.0))
            } else {
                (g.x0 + rng.f() * (g.x_max() - g.x0), g.z0 + rng.f() * (g.z_max() - g.z0))
            };
            let top = t.height_at(x, z);
            let y = match n % 4 {
                0 => f64::INFINITY,
                1 => top + 0.3,
                2 => t.ground_at(x, z) + 0.3,
                _ => top - 3.0 - 10.0 * rng.f(),
            };
            let (sf, hit) = t.surface_near(x, z, y);
            let _ = writeln!(
                out,
                "{x:?} {z:?} {y:?} h {:?} g {:?} mu {:?} sf {sf:?} hit {:?} lvl {:?} gap {:?} sdf {:?}",
                t.height_near(x, z, y),
                t.ground_at(x, z),
                t.mu_near(x, z, y),
                hit.map(|h| (h.road, h.seg, h.t, h.s, h.d, h.beyond, h.gap)),
                t.level_at(x, z),
                t.formation_gap(x, z),
                t.patch_sdf(x, z),
            );
            if n % 8 == 0 {
                let ri = (rng.f() * t.road_count() as f64) as usize % t.road_count();
                let _ = writeln!(out, "  near {:?} brute {:?} sec {:?}", t.nearest_on(ri, x, z), t.nearest_on_brute(ri, x, z), t.nearest_section(x, z));
            }
        }
    }
    t.set_roughness(1.0);
    out
}

/// The driving loop of `physics_throughput_along_the_route` (tests/tusa.rs).
fn steps_per_s(t: &Arc<SceneTerrain>, s: f64) -> f64 {
    let ss = t.samples(0);
    let o = &ss[s as usize];
    let (p, yaw, _) = t.road_point(0, o.s, m7_scene::shapes::lane_offset(o));
    let mut car = Car::new(CarParams::scheggia());
    let dt: Arc<dyn Terrain> = t.clone();
    car.set_terrain(dt);
    car.reset(Vector3::new(p[0], 0.05, p[1]), yaw);
    let t0 = Instant::now();
    for i in 0..10_000 {
        let thr = if car.telemetry().speed < 8.0 { 0.4 } else { 0.1 };
        car.step(0.001, &Controls { throttle: thr, steer: 0.02 * (i as f64 * 1e-3).sin(), ..Default::default() });
    }
    10_000.0 / t0.elapsed().as_secs_f64()
}

fn time(t: &Arc<SceneTerrain>) {
    let reps: usize = std::env::var("REPS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    for s in [1472.0, 3700.0, 14541.0, 17260.0, 26543.0] {
        let best = (0..reps).map(|_| steps_per_s(t, s)).fold(0.0, f64::max);
        // Queries along 20 m of the lane (wiggling across it).
        let o = &t.samples(0)[s as usize];
        let (p, yaw, _) = t.road_point(0, o.s, m7_scene::shapes::lane_offset(o));
        let n = 200_000;
        let pts: Vec<[f64; 2]> = (0..n)
            .map(|i| {
                let f = i as f64 / n as f64;
                [p[0] + 20.0 * f * yaw.cos(), p[1] - 20.0 * f * yaw.sin() + 0.8 * (f * 300.0).sin()]
            })
            .collect();
        let on_patch = pts.iter().filter(|q| t.patch_sdf(q[0], q[1]).is_some()).count() as f64 / n as f64;
        let y = t.height_at(p[0], p[1]) + 0.3;
        let mut acc = 0.0;
        let t0 = Instant::now();
        for q in &pts {
            acc += t.height_near(q[0], q[1], y);
        }
        let h_ns = t0.elapsed().as_secs_f64() / n as f64 * 1e9;
        let t0 = Instant::now();
        for q in &pts {
            acc += t.mu_near(q[0], q[1], y);
        }
        let mu_ns = t0.elapsed().as_secs_f64() / n as f64 * 1e9;
        // The same points split by whether a junction patch holds them (in order: local).
        let mut split = String::new();
        for (name, want) in [("on", true), ("off", false)] {
            let v: Vec<&[f64; 2]> = pts.iter().filter(|q| t.patch_sdf(q[0], q[1]).is_some() == want).collect();
            if v.len() < 1000 {
                continue;
            }
            let ns = (0..5)
                .map(|_| {
                    let t0 = Instant::now();
                    for q in &v {
                        acc += t.height_near(q[0], q[1], y);
                    }
                    t0.elapsed().as_secs_f64() / v.len() as f64 * 1e9
                })
                .fold(f64::INFINITY, f64::min);
            let _ = write!(split, " {name} patches {ns:.0} ns;");
        }
        println!("s {s:6.0}: {best:6.0} steps/s; height_near {h_ns:5.0} ns ({:.0} % of the points on a patch:{split}), mu_near {mu_ns:5.0} ns ({acc:.0})", 100.0 * on_patch);
    }
    // Nearest-sample lookups: the query mix of tests/tusa.rs `nearest_matches_brute_force`.
    let mut rng = Lcg(11);
    let g = t.grid();
    let q: Vec<(usize, f64, f64)> = (0..20_000)
        .map(|_| {
            let ri = (rng.f() * t.road_count() as f64) as usize % t.road_count();
            let ss = t.samples(ri);
            if rng.f() < 0.8 {
                let s = &ss[(rng.f() * (ss.len() - 1) as f64) as usize];
                (ri, s.p[0] + (rng.f() - 0.5) * 80.0, s.p[1] + (rng.f() - 0.5) * 80.0)
            } else {
                (ri, g.x0 + rng.f() * (g.x_max() - g.x0), g.z0 + rng.f() * (g.z_max() - g.z0))
            }
        })
        .collect();
    let mut acc = 0.0;
    let t0 = Instant::now();
    for &(ri, x, z) in &q {
        acc += t.nearest_on(ri, x, z).map_or(0.0, |o| o.0);
    }
    let a = t0.elapsed().as_secs_f64() / q.len() as f64 * 1e6;
    let t0 = Instant::now();
    for &(ri, x, z) in &q {
        acc += t.nearest_on_brute(ri, x, z).map_or(0.0, |o| o.0);
    }
    let b = t0.elapsed().as_secs_f64() / q.len() as f64 * 1e6;
    let t0 = Instant::now();
    for &(_, x, z) in &q {
        acc += t.nearest_section(x, z).map_or(0.0, |o| o.1);
    }
    let c = t0.elapsed().as_secs_f64() / q.len() as f64 * 1e6;
    let open = (0..t.road_count()).map(|r| t.samples(r).iter().filter(|s| s.flags & flags::CLOSED == 0).count()).sum::<usize>();
    println!("nearest_on {a:.2} us, brute {b:.2} us, nearest_section {c:.2} us per lookup ({} roads, {open} open samples) ({acc:.0})", t.road_count());
}
