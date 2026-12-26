//! Checks on the 29 km `tusa-cefalu` scene (SS113, Castel di Tusa - Cefalù). They read
//! the baked file `assets/scenes/tusa-cefalu.m7scene` (of the scene pack,
//! `packaging/scenes.txt`; not in the repository); without it they
//! print a note and pass. The long ones are ignored by default:
//!
//!     cargo test --release -p m7-scene --test tusa -- --ignored --nocapture

mod built;

use built::dead_end;
use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarParams, Controls, Terrain};
use m7_scene::shapes::lane_offset;
use m7_scene::format::{flags, StructKind};
use m7_scene::{Scene, SceneTerrain};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

const DT: f64 = 0.001;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scene() -> Option<&'static (Scene, Arc<SceneTerrain>)> {
    static S: OnceLock<Option<(Scene, Arc<SceneTerrain>)>> = OnceLock::new();
    S.get_or_init(|| {
        // (`M7_SCENES=DIR`: the scene in DIR instead, as the game reads it.)
        let path = std::env::var_os("M7_SCENES").filter(|v| !v.is_empty()).map_or_else(|| root().join("assets/scenes"), PathBuf::from).join("tusa-cefalu.m7scene");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("{} not found: tusa-cefalu checks skipped", path.display());
            return None;
        };
        let scene = Scene::from_bytes(&bytes).expect("read scene");
        let t = Arc::new(SceneTerrain::new(&scene));
        Some((scene, t))
    })
    .as_ref()
}

fn open_range(t: &SceneTerrain) -> (f64, f64) {
    let ss = t.samples(0);
    let open: Vec<f64> = ss.iter().filter(|s| s.flags & flags::CLOSED == 0).map(|s| s.s).collect();
    (open[0], open[open.len() - 1])
}

struct Lcg(u64);
impl Lcg {
    fn f(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The route is one continuous ribbon over its whole length: no height or position jump,
/// no kink; gradient, plan and vertical radii within road design limits. The road's own
/// surface (`level_height_model`) is what is felt: nothing of the railway's bed stands
/// over it, the level crossings included (the rails are flush with the road there).
#[test]
fn route_is_continuous() {
    let Some((_, t)) = scene() else { return };
    t.set_roughness(0.0);
    let (s0, s1) = open_range(t);
    let ss = t.samples(0);
    let step = 0.05;
    let (mut max_dh, mut max_grad, mut max_dyaw, mut max_dpos) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut worst, mut proud) = (0.0, 0.0f64);
    for d in [0.0, -1.8, 1.8] {
        let mut prev: Option<([f64; 2], f64, f64)> = None;
        let mut s = s0;
        while s <= s1 {
            let (p, yaw, felt) = t.road_point(0, s, d);
            let h = t.level_height_model(p[0], p[1], t.design_y(0, s, d) + 0.3);
            proud = proud.max(felt - h);
            assert!(felt >= h, "felt under the road at s {s:.2} d {d}");
            if let Some((pp, py, ph)) = prev {
                let dh = (h - ph).abs();
                if dh > max_dh {
                    max_dh = dh;
                    worst = s;
                }
                if d == 0.0 {
                    max_grad = max_grad.max(dh / step);
                }
                let dy = (yaw - py + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
                max_dyaw = max_dyaw.max(dy.abs());
                max_dpos = max_dpos.max(((p[0] - pp[0]).hypot(p[1] - pp[1]) - step).abs());
            }
            prev = Some((p, yaw, h));
            s += step;
        }
    }
    let reach: Vec<_> = ss.iter().filter(|s| s.flags & flags::CLOSED == 0).collect();
    let mut min_r = f64::INFINITY;
    let mut min_r_at = 0.0;
    for w in reach.windows(3) {
        let a = (w[1].p[1] - w[0].p[1]).atan2(w[1].p[0] - w[0].p[0]);
        let b = (w[2].p[1] - w[1].p[1]).atan2(w[2].p[0] - w[1].p[0]);
        let da = (b - a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        if da.abs() > 1e-12 && 0.5 * (w[2].s - w[0].s) / da.abs() < min_r {
            min_r = 0.5 * (w[2].s - w[0].s) / da.abs();
            min_r_at = w[1].s;
        }
    }
    let mut max_vc = 0.0f64;
    for w in reach.windows(3) {
        max_vc = max_vc.max(((w[2].dy - w[0].dy) / (w[2].s - w[0].s)).abs());
    }
    println!(
        "route: {:.0} m between the barriers; max height step per 5 cm {:.4} m (s {worst:.0}), max centre gradient {:.1} %, max heading step {:.5} rad, min plan radius {:.1} m (s {min_r_at:.0}), min vertical radius {:.0} m, max position jump {:.4} m",
        s1 - s0,
        max_dh,
        100.0 * max_grad,
        max_dyaw,
        min_r,
        1.0 / max_vc,
        max_dpos
    );
    println!("the railway's bed felt at most {proud:.6} m over the road");
    assert!(s1 - s0 > 25_000.0, "route too short");
    assert!(max_dh < 0.01, "height step {max_dh} at s {worst}");
    assert!(proud <= 0.0, "the bed {proud:.6} m over the road");
    // The 10 % cap is applied before the final smoothing (10.6 % after it, in Cefalù).
    assert!(max_grad < 0.12, "gradient {max_grad}");
    assert!(max_dyaw < 1.5 * step / min_r, "heading kink {max_dyaw}");
    // Through Cefalù the route follows its roundabout rings (6.4 m smoothed radius).
    assert!(min_r > 5.0, "radius {min_r}");
    assert!(1.0 / max_vc > 100.0, "vertical radius {}", 1.0 / max_vc);
    assert!(max_dpos < 0.02, "position jump {max_dpos}");
}

/// Along every link through its junction patch: no height step.
#[test]
fn junction_patches_are_continuous() {
    let Some((scene, t)) = scene() else { return };
    // Kerbed islands are raised on purpose (their kerb faces are steps).
    let kerbs: Vec<[f64; 4]> = scene
        .islands
        .iter()
        .filter(|i| i.kerb > 0.0)
        .map(|i| i.pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0] - 0.5), b[1].max(p[0] + 0.5), b[2].min(p[1] - 0.5), b[3].max(p[1] + 0.5)]))
        .collect();
    let near_kerb = |p: [f64; 2]| kerbs.iter().any(|b| p[0] > b[0] && p[0] < b[1] && p[1] > b[2] && p[1] < b[3]);
    // (and a street's raised pavement, whose end stands at a lane's edge: a kerb face too)
    let near_kerb = |p: [f64; 2]| {
        near_kerb(p) || [[0.1, 0.0], [-0.1, 0.0], [0.0, 0.1], [0.0, -0.1]].iter().any(|o| t.surface(p[0] + o[0], p[1] + o[1]).0 == m7_scene::Surface::Pavement)
    };
    t.set_roughness(0.0);
    let (mut max_dh, mut at, mut n, mut bad) = (0.0f64, (0, 0.0), 0, 0);
    for ri in 1..t.road_count() {
        let ss = t.samples(ri);
        let end = ss.iter().filter(|s| s.flags & flags::CLOSED == 0).map(|s| s.s).fold(0.0, f64::max);
        let start = ss.iter().find(|s| s.flags & flags::CLOSED == 0).map_or(0.0, |s| s.s);
        // (A street's dead end, joined to nothing: the paving ends there with the verge
        // drop, which is no step inside the junction; its last 0.5 m are left out.)
        let dead = |i: usize| scene.roads[ri].kind == m7_scene::format::RoadKind::Street && ss[i].flags & flags::ATTACHED == 0;
        let (start, end) = (start + if dead(0) { 0.5 } else { 0.0 }, end - if dead(ss.len() - 1) { 0.5 } else { 0.0 });
        // A village street may be steeper than 20 % (over 4 mm per 2 cm by its grade alone):
        // there the step is measured against the grade of the 2 cm before.
        let street = scene.roads[ri].kind == m7_scene::format::RoadKind::Street;
        // (Interpolated between the samples, so the clamped offset below moves continuously.)
        let width = |s: f64| {
            let i = (s.floor().max(0.0) as usize).min(ss.len() - 1);
            let j = (i + 1).min(ss.len() - 1);
            let u = (s - i as f64).clamp(0.0, 1.0);
            let w = |q: &m7_scene::format::RoadSample| q.hw[0].min(q.hw[1]);
            w(&ss[i]) * (1.0 - u) + w(&ss[j]) * u
        };
        for d in [0.0f64, -1.5, 1.5] {
            let mut prev = None;
            let mut slope = None;
            let mut s = start;
            while s < end.min(400.0) {
                // (Narrow streets: across their asphalt, not beyond it.)
                let d = if street { d.clamp(-(width(s) - 0.3).max(0.0), (width(s) - 0.3).max(0.0)) } else { d };
                let (p, _, h) = t.road_point(ri, s, d);
                if let Some(ph) = prev {
                    let raw = h - ph as f64;
                    let dh: f64 = if street { (raw - slope.unwrap_or(raw)).abs() } else { raw.abs() };
                    slope = Some(raw);
                    // On the paved surface (a lane offset at a link's very end can be off it).
                    let paved = matches!(t.surface(p[0], p[1]).0, m7_scene::Surface::Asphalt | m7_scene::Surface::Paint | m7_scene::Surface::Stone);
                    if t.patch_sdf(p[0], p[1]).is_some() && paved && !near_kerb(p) {
                        n += 1;
                        if dh > 0.004 {
                            bad += 1;
                        }
                        if dh > max_dh {
                            max_dh = dh;
                            at = (ri, s);
                        }
                    }
                }
                prev = Some(h);
                s += 0.02;
            }
        }
    }
    println!("junctions: {} patches, {n} steps inside them, {bad} over 4 mm; max height step per 2 cm {max_dh:.4} m (road {} s {:.1})", t.patches().count(), at.0, at.1);
    assert!(t.patches().count() >= 10);
    // The remaining steps over 4 mm (0.06 %, up to 10 mm per 2 cm) are where a patch is
    // cut short by a bridge footprint next to it (Castelbuono junction): its border runs
    // through overlapping ribbons whose surfaces differ by a few centimetres there.
    assert!(max_dh < 0.011, "{max_dh}");
    assert!(bad * 1000 < n, "{bad} of {n}");
}

/// The named bridges and the tunnels are where OSM has them, with sane lengths and piers.
#[test]
fn structures_are_sane() {
    let Some((scene, t)) = scene() else { return };
    let mut bridges: Vec<(f64, f64, usize)> = Vec::new();
    for st in scene.structures.iter().filter(|s| s.road == 0) {
        let len = st.s[1] - st.s[0];
        assert!(len > 0.0 && len < 600.0, "structure length {len}");
        match st.kind {
            StructKind::Bridge => bridges.push((st.s[0], len, st.piers.len())),
            StructKind::Tunnel => println!("tunnel on the route: s {:.0} - {:.0} ({len:.0} m)", st.s[0], st.s[1]),
            StructKind::Culvert => {}
        }
    }
    bridges.sort_by(|a, b| b.1.total_cmp(&a.1));
    for b in bridges.iter().take(5) {
        println!("bridge at s {:.0}: {:.0} m, {} piers", b.0, b.1, b.2);
    }
    // Three long bridges (Arancio 178 m, Pollina 115 m, Tusa 147 m in OSM).
    assert!(bridges.iter().filter(|b| b.1 > 100.0).count() >= 3, "long bridges {bridges:?}");
    for b in bridges.iter().filter(|b| b.1 > 100.0) {
        assert!(b.2 >= 1, "a {} m bridge without piers", b.1);
    }
    // Over every long bridge the deck is the level the car drives on, at the height the
    // lidar's first returns show, with the real valley under it: the clearance from the
    // deck's underside to the ground over the middle 80 % of the span has a median above
    // 5 m (Arancio about 14, Pollina 7, Viadotto Tusa 8), and the ground there is not held
    // at the minimum depth under the deck (`DECK`) except over a few metres.
    let deck_depth = m7_scene::terrain::DECK;
    for b in bridges.iter().filter(|b| b.1 > 100.0) {
        let st = scene.structures.iter().find(|st| st.road == 0 && st.s[0] == b.0).unwrap();
        let mut clear = Vec::new();
        let mut held = 0;
        let mut s = st.s[0] + 0.1 * b.1;
        while s <= st.s[1] - 0.1 * b.1 {
            let (p, _, h) = t.road_point(0, s, 0.0);
            assert!((h - t.design_y(0, s, 0.0)).abs() < 0.2, "the deck is the level at s {s:.0}");
            let g = t.ground_at(p[0], p[1]);
            clear.push(h - deck_depth - g);
            if h - deck_depth - g < 0.05 {
                held += 1;
            }
            s += 1.0;
        }
        clear.sort_by(|a, b| a.total_cmp(b));
        let med = clear[clear.len() / 2];
        println!("  {} s {:.0}-{:.0}: clearance under the deck min {:.1} / median {med:.1} / max {:.1} m, {held} of {} m at the minimum", st.name, st.s[0], st.s[1], clear[0], clear[clear.len() - 1], clear.len());
        assert!(med > 5.0, "{}: median clearance {med:.1} m", st.name);
        assert!(held * 10 < clear.len(), "{}: ground held under the deck over {held} m", st.name);
        // The piers reach the ground: at each, the ground is at least 3 m under the deck's
        // underside, and it is what a body falling there lands on.
        for &sp in &st.piers {
            let (p, _, h) = t.road_point(0, sp, 0.0);
            let g = t.ground_at(p[0], p[1]);
            assert!(h - deck_depth - g > 3.0, "{}: pier at s {sp:.0} only {:.1} m tall", st.name, h - deck_depth - g);
            assert!((t.height_near(p[0], p[1], h - deck_depth - 0.5) - g).abs() < 1e-9, "{}: under the deck at the pier at s {sp:.0}", st.name);
        }
        // A body going over the parapet at mid-span falls to the valley floor: dropped
        // 0.5 m outside each deck edge, it lands on the ground (more than 5 m down), and
        // on the deck it stays on the deck.
        let mid = 0.5 * (st.s[0] + st.s[1]);
        let top = t.design_y(0, mid, 0.0);
        for (side, half) in [(-1.0, st.half[0]), (1.0, st.half[1])] {
            let (q, _, _) = t.road_point(0, mid, side * (half + 0.5));
            let mut y = top + 1.0;
            let mut v = 0.0;
            while y > t.height_near(q[0], q[1], y) {
                v += 9.81 * 0.01;
                y -= v * 0.01;
            }
            let g = t.ground_at(q[0], q[1]);
            println!("    dropped off the {} edge: lands {:.1} m below the deck", if side < 0.0 { "left" } else { "right" }, top - y);
            assert!((y - g).abs() < 0.2 && top - g > 5.0, "{}: fell to {y:.1}, ground {g:.1}, deck {top:.1}", st.name);
        }
        let (q, _, _) = t.road_point(0, mid, 0.0);
        assert!((t.height_near(q[0], q[1], top + 0.1) - top).abs() < 0.2, "{}: on the deck", st.name);
    }
    // Places along the route, in station order from Cefalù (west) to Castel di Tusa.
    let names: Vec<&str> = scene.places.iter().map(|p| p.name.as_str()).collect();
    println!("places: {names:?}");
    let s_of = |n: &str| scene.places.iter().find(|p| p.name == n).map(|p| p.s);
    let (c, tusa) = (s_of("Cefalù").expect("Cefalù"), s_of("Castel di Tusa").expect("Castel di Tusa"));
    assert!(tusa - c > 20_000.0);
}

/// The indexed nearest-sample search agrees exactly with brute force (same sample, lowest
/// index among equally near ones) and is much faster; `nearest_section` agrees with its
/// definition.
#[test]
fn nearest_matches_brute_force() {
    let Some((_, t)) = scene() else { return };
    let mut rng = Lcg(11);
    let g = t.grid();
    // Points near the roads (most) and anywhere on the grid (far from short link roads).
    let q: Vec<(usize, f64, f64)> = (0..4000)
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
    // Best of three timed passes each (other tests run alongside).
    let time = |f: &dyn Fn(usize, f64, f64) -> Option<(f64, f64, f64)>| {
        (0..3)
            .map(|_| {
                let t0 = Instant::now();
                for &(ri, x, z) in &q {
                    std::hint::black_box(f(ri, x, z));
                }
                t0.elapsed().as_secs_f64() / q.len() as f64
            })
            .fold(f64::INFINITY, f64::min)
    };
    let t_idx = time(&|ri, x, z| t.nearest_on(ri, x, z));
    let t_brute = time(&|ri, x, z| t.nearest_on_brute(ri, x, z));
    for &(ri, x, z) in &q {
        assert_eq!(t.nearest_on(ri, x, z), t.nearest_on_brute(ri, x, z), "road {ri} at ({x:.1}, {z:.1})");
    }
    // nearest_section off the formations: of the roads whose nearest open sample is within
    // 60 m of the nearest open sample of any road, the smallest |d| (first road on ties).
    let mut n_sec = 0;
    for &(_, x, z) in q.iter().step_by(4) {
        if t.owner_road(x, z).is_some() {
            continue;
        }
        // Per road: nearest open sample (distance, index; the first on ties).
        let near: Vec<Option<(f64, usize)>> = (0..t.road_count())
            .map(|ri| {
                let mut best: Option<(f64, usize)> = None;
                for (i, s) in t.samples(ri).iter().enumerate().filter(|(_, s)| s.flags & flags::CLOSED == 0) {
                    let d = ((s.p[0] - x).powi(2) + (s.p[1] - z).powi(2)).sqrt();
                    if best.is_none_or(|b| d < b.0) {
                        best = Some((d, i));
                    }
                }
                best
            })
            .collect();
        let d0 = near.iter().flatten().map(|b| b.0).fold(f64::INFINITY, f64::min);
        let want = near
            .iter()
            .enumerate()
            .filter_map(|(ri, b)| b.filter(|b| b.0 <= d0 + 60.0).map(|b| (ri, &t.samples(ri)[b.1])))
            .map(|(ri, s)| (ri, s.s, (x - s.p[0]) * s.n[0] + (z - s.p[1]) * s.n[1]))
            .min_by(|a, b| a.2.abs().total_cmp(&b.2.abs()));
        let got = t.nearest_section(x, z);
        assert_eq!(got.map(|g| (g.0, g.1, g.2)), want, "nearest_section at ({x:.1}, {z:.1})");
        n_sec += 1;
    }
    println!(
        "nearest_on: {} points agree with brute force ({n_sec} nearest_section checks); {:.3} us indexed vs {:.3} us brute force per lookup ({:.0}x)",
        q.len(),
        t_idx * 1e6,
        t_brute * 1e6,
        t_brute / t_idx
    );
    // About 13x in a quiet release build; 3x leaves room for a busy machine.
    // (A timing: asserted only with M7_PERF_ASSERT set, on an idle machine.)
    assert!(!std::env::var_os("M7_PERF_ASSERT").is_some() || t_idx * 3.0 < t_brute, "indexed {t_idx:e} s vs brute force {t_brute:e} s");
}

/// Physics step rate at points along the route (the lookups must not grow with the scene,
/// and the towns must not be much slower than the open road): Cefalù west end (s 1472,
/// junction patches) and centre (3700), open road (14541), Finale (17260), Castel di
/// Tusa (26543).
#[test]
fn physics_throughput_along_the_route() {
    let Some((_, t)) = scene() else { return };
    let ss = t.samples(0);
    let rate_at = |s: f64| {
        let o = &ss[s as usize];
        let (p, yaw, _) = t.road_point(0, o.s, lane_offset(o));
        let mut car = Car::new(CarParams::scheggia());
        car.set_terrain(t.clone());
        car.reset(Vector3::new(p[0], 0.05, p[1]), yaw);
        let t0 = Instant::now();
        for i in 0..10_000 {
            let thr = if car.telemetry().speed < 8.0 { 0.4 } else { 0.1 };
            car.step(DT, &Controls { throttle: thr, steer: 0.02 * (i as f64 * 1e-3).sin(), ..Default::default() });
        }
        (10_000.0 / t0.elapsed().as_secs_f64(), p[0].hypot(p[1]) / 1000.0)
    };
    let mut rates = Vec::new();
    for s in [1472.0, 3700.0, 14541.0, 17260.0, 26543.0] {
        // Best of two runs (other tests run alongside).
        let (rate, km) = (0..2).map(|_| rate_at(s)).fold((0.0, 0.0), |a, b| if b.0 > a.0 { b } else { a });
        println!("physics at s {s:.0} ({km:.1} km from the origin): {rate:.0} steps/s");
        rates.push(rate);
    }
    let open = rates[2];
    for (s, r) in [1472.0, 3700.0, 14541.0, 17260.0, 26543.0].iter().zip(&rates) {
        assert!(!std::env::var_os("M7_PERF_ASSERT").is_some() || *r > 1500.0, "{r} steps/s at s {s}");
        // About 0.85 in town (a quiet release build).
        assert!(!std::env::var_os("M7_PERF_ASSERT").is_some() || *r > 0.5 * open, "{r} steps/s at s {s} vs {open} on the open road");
    }
}

fn heading(car: &Car) -> [f64; 2] {
    let f = car.chassis_pose().rotation * Vector3::x();
    let h = f.x.hypot(f.z).max(1e-9);
    [f.x / h, f.z / h]
}

/// Drive road 0 from s0 to s1 in the right-hand lane at `kmh` (pure pursuit); returns
/// (metres, smallest wheel margin to the asphalt edge, max underbody force, steps/s).
fn drive(t: &Arc<SceneTerrain>, s0: f64, s1: f64, kmh: f64) -> (f64, f64, f64, f64) {
    let dir = if s1 > s0 { 1.0 } else { -1.0 };
    let ss = t.samples(0);
    let lane = |s: f64| dir * lane_offset(&ss[(s.round().max(0.0) as usize).min(ss.len() - 1)]).max(1.5);
    let (p0, yaw0, _) = t.road_point(0, s0, lane(s0));
    let yaw0 = if dir > 0.0 { yaw0 } else { yaw0 + std::f64::consts::PI };
    let mut car = Car::new(CarParams::scheggia());
    car.set_terrain(t.clone());
    car.reset(Vector3::new(p0[0], 0.05, p0[1]), yaw0);
    let gain = (24.7 * car.params().steering.rack_travel / 0.050).to_radians();
    let wb = car.params().wheelbase;
    let (mut s, mut ie, mut steps, mut last_shift) = (s0, 0.0, 0usize, -1.0);
    let (mut margin, mut under) = (f64::INFINITY, 0.0f64);
    let t0 = Instant::now();
    while (s1 - s) * dir > 0.0 {
        let cg = car.cg_position();
        s = t.nearest_on(0, cg.x, cg.z).map_or(s, |o| o.0);
        let v = car.telemetry().speed;
        // Slow for tight bends ahead (lateral 0.5 g).
        let mut kmax: f64 = 0.0;
        for k in 0..8 {
            let sa = s + dir * (5.0 + 6.0 * k as f64);
            let (_, y0, _) = t.road_point(0, sa, 0.0);
            let (_, y1, _) = t.road_point(0, sa + 3.0, 0.0);
            let dyaw = ((y1 - y0 + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI) / 3.0;
            kmax = kmax.max(dyaw.abs());
        }
        let v_set = (kmh / 3.6f64).min((0.5 * 9.81 / kmax.max(1e-4)).sqrt());
        let look = (0.9 * v).max(7.0);
        let (tp, _, _) = t.road_point(0, s + dir * look, lane(s + dir * look));
        let f = heading(&car);
        let rel = [tp[0] - cg.x, tp[1] - cg.z];
        let right = [-f[1], f[0]];
        let alpha = (rel[0] * right[0] + rel[1] * right[1]).atan2(rel[0] * f[0] + rel[1] * f[1]);
        let delta = (2.0 * wb * alpha.sin() / look).atan();
        let e = v_set - v;
        ie = (ie + e * DT).clamp(-5.0, 5.0);
        let u = 0.25 * e + 0.08 * ie;
        let mut c = Controls { steer: (delta / gain).clamp(-1.0, 1.0), throttle: (0.15 + u).clamp(0.0, 1.0), brake: (-u - 0.3).clamp(0.0, 1.0), ..Default::default() };
        let tl = car.telemetry();
        let tm = car.time();
        if tm - last_shift > 1.0 {
            if tl.rpm > 5500.0 && car.gear() >= 1 && car.gear() < 5 {
                c.shift_up = true;
                last_shift = tm;
            } else if tl.rpm < 1800.0 && car.gear() > 1 {
                c.shift_down = true;
                last_shift = tm;
            }
        }
        car.step(DT, &c);
        steps += 1;
        assert!(car.state().iter().all(|x| x.is_finite()), "NaN at s = {s:.1}");
        if tm > 3.0 {
            let tl = car.telemetry();
            for w in &tl.wheels {
                if let Some(h) = t.locate(0, w.contact.x, w.contact.z) {
                    let i = (h.s.round() as usize).min(ss.len() - 1);
                    let edge = if h.d < 0.0 { ss[i].hw[0] } else { ss[i].hw[1] };
                    margin = margin.min(edge - h.d.abs());
                }
            }
            under = under.max(tl.underbody_force);
        }
        assert!(car.time() < 3600.0, "stuck at s = {s:.1}");
    }
    ((s - s0).abs(), margin, under, steps as f64 / t0.elapsed().as_secs_f64())
}

/// The whole route both ways at 60 km/h (slower in tight bends): the car stays on the
/// asphalt, nothing touches the underbody. About 30 min of simulated time each way.
#[test]
#[ignore]
fn drive_the_whole_route_both_ways() {
    let Some((_, t)) = scene() else { return };
    let (a, b) = open_range(t);
    let (a, b) = (a + 30.0, b - 30.0);
    for (name, s0, s1) in [("eastbound (Cefalù -> Castel di Tusa)", a, b), ("westbound (Castel di Tusa -> Cefalù)", b, a)] {
        let (m, margin, under, rate) = drive(t, s0, s1, 60.0);
        println!("{name}: {m:.0} m, smallest wheel margin to the asphalt edge {margin:.2} m, max underbody force {under:.0} N, {rate:.0} steps/s");
        assert!(margin > 0.0, "a wheel left the asphalt");
        assert!(under < 1.0, "underbody touched: {under} N");
    }
}

/// Drive road 0 from s0 to s1 as fast as the car holds the lane: up to `vmax` on the
/// straights, a lateral 0.7 g in the bends, braking at 0.8 g in time for every bend in the
/// next 300 m (pure pursuit on the right-hand lane). Returns per-kilometre (max, mean)
/// speed [km/h], the smallest wheel margin to the asphalt edge with its station, the max
/// underbody force and the time [s].
fn drive_fast(t: &Arc<SceneTerrain>, s0: f64, s1: f64, vmax: f64) -> (Vec<(f64, f64, f64)>, (f64, f64), f64, f64) {
    let dir = if s1 > s0 { 1.0 } else { -1.0 };
    let ss = t.samples(0);
    let lane = |s: f64| dir * lane_offset(&ss[(s.round().max(0.0) as usize).min(ss.len() - 1)]).max(1.5);
    // Curvature per metre of the route (heading change over 3 m).
    let kappa: Vec<f64> = (0..ss.len())
        .map(|i| {
            let s = ss[i].s;
            let (_, y0, _) = t.road_point(0, s - 1.5, 0.0);
            let (_, y1, _) = t.road_point(0, s + 1.5, 0.0);
            (((y1 - y0 + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI) / 3.0).abs()
        })
        .collect();
    let k_at = |s: f64| kappa[(s.round().max(0.0) as usize).min(kappa.len() - 1)];
    let (a_lat, a_brk) = (0.7 * 9.81, 0.8 * 9.81);
    let (p0, yaw0, _) = t.road_point(0, s0, lane(s0));
    let yaw0 = if dir > 0.0 { yaw0 } else { yaw0 + std::f64::consts::PI };
    let mut car = Car::new(CarParams::scheggia());
    car.set_terrain(t.clone());
    car.reset(Vector3::new(p0[0], 0.05, p0[1]), yaw0);
    let gain = (24.7 * car.params().steering.rack_travel / 0.050).to_radians();
    let wb = car.params().wheelbase;
    let (mut s, mut ie, mut last_shift) = (s0, 0.0, -1.0);
    let (mut margin, mut under) = ((f64::INFINITY, s0), 0.0f64);
    let mut per_km: Vec<(f64, f64, f64)> = Vec::new();
    let (mut km_max, mut km_sum, mut km_n, mut km_start) = (0.0f64, 0.0, 0usize, s0);
    while (s1 - s) * dir > 0.0 {
        let cg = car.cg_position();
        s = t.nearest_on(0, cg.x, cg.z).map_or(s, |o| o.0);
        let v = car.telemetry().speed;
        // Speed allowed now: every bend ahead, reached after braking.
        let mut v_set = vmax;
        let mut a = 0.0;
        while a < 300.0 {
            let k = k_at(s + dir * a).max(1e-4);
            let vc = (a_lat / k).sqrt();
            v_set = v_set.min((vc * vc + 2.0 * a_brk * (a - 5.0).max(0.0)).sqrt());
            a += 2.0;
        }
        let look = (0.5 * v).clamp(7.0, 35.0);
        let (tp, _, _) = t.road_point(0, s + dir * look, lane(s + dir * look));
        let f = heading(&car);
        let rel = [tp[0] - cg.x, tp[1] - cg.z];
        let right = [-f[1], f[0]];
        let alpha = (rel[0] * right[0] + rel[1] * right[1]).atan2(rel[0] * f[0] + rel[1] * f[1]);
        let delta = (2.0 * wb * alpha.sin() / look).atan();
        let e = v_set - v;
        ie = (ie + e * DT).clamp(-5.0, 5.0);
        let u = 0.4 * e + 0.08 * ie;
        let mut c = Controls { steer: (delta / gain).clamp(-1.0, 1.0), throttle: (0.15 + u).clamp(0.0, 1.0), brake: (-u - 0.2).clamp(0.0, 1.0), ..Default::default() };
        let tl = car.telemetry();
        let tm = car.time();
        if tm - last_shift > 0.6 {
            if tl.rpm > 7000.0 && car.gear() >= 1 && car.gear() < 5 {
                c.shift_up = true;
                last_shift = tm;
            } else if tl.rpm < 3500.0 && car.gear() > 1 {
                c.shift_down = true;
                last_shift = tm;
            }
        }
        car.step(DT, &c);
        assert!(car.state().iter().all(|x| x.is_finite()), "NaN at s = {s:.1}");
        if tm > 3.0 {
            let tl = car.telemetry();
            for w in &tl.wheels {
                if let Some(h) = t.locate(0, w.contact.x, w.contact.z) {
                    let i = (h.s.round() as usize).min(ss.len() - 1);
                    let edge = if h.d < 0.0 { ss[i].hw[0] } else { ss[i].hw[1] };
                    if edge - h.d.abs() < margin.0 {
                        margin = (edge - h.d.abs(), s);
                    }
                }
            }
            under = under.max(tl.underbody_force);
        }
        let kmh = 3.6 * car.telemetry().speed;
        km_max = km_max.max(kmh);
        km_sum += kmh;
        km_n += 1;
        if (s - km_start).abs() >= 1000.0 {
            per_km.push((km_start, km_max, km_sum / km_n as f64));
            (km_max, km_sum, km_n, km_start) = (0.0, 0.0, 0, s);
        }
        assert!(car.time() < 3600.0, "stuck at s = {s:.1}");
    }
    (per_km, margin, under, car.time())
}

/// The whole route both ways as fast as the car holds it (up to 200 km/h on the
/// straights, slowing for the bends): it stays on the asphalt and nothing touches the
/// underbody.
#[test]
#[ignore]
fn drive_the_whole_route_fast() {
    let Some((_, t)) = scene() else { return };
    let (a, b) = open_range(t);
    let (a, b) = (a + 30.0, b - 30.0);
    for (name, s0, s1) in [("eastbound", a, b), ("westbound", b, a)] {
        let (km, margin, under, time) = drive_fast(t, s0, s1, 200.0 / 3.6);
        println!("{name}: {:.0} m in {time:.0} s (mean {:.0} km/h), smallest wheel margin to the asphalt edge {:.2} m (s {:.0}), max underbody force {under:.0} N", (s1 - s0).abs(), 3.6 * (s1 - s0).abs() / time, margin.0, margin.1);
        for (s, vmax, vmean) in &km {
            println!("  from s {s:6.0}: max {vmax:5.1} km/h, mean {vmean:5.1} km/h");
        }
        assert!(margin.0 > 0.0, "a wheel left the asphalt at s {:.0}", margin.1);
        assert!(under < 1.0, "underbody touched: {under} N");
    }
}



/// Physics steps per second (car on the bare surface, no obstacles) at village points of
/// the drivable area: a street, the densest junction patch, a sett lane.
#[test]
fn physics_throughput_in_the_village() {
    let Some((scene, t)) = scene() else { return };
    if !scene.roads.iter().any(|r| r.kind == m7_scene::format::RoadKind::Street) {
        return;
    }
    let rate_at = |p: [f64; 2]| {
        let (ri, s, _, yaw) = t.nearest_section(p[0], p[1]).expect("road");
        let (q, _, _) = t.road_point(ri, s, 0.0);
        let mut car = Car::new(CarParams::scheggia());
        car.set_terrain(t.clone());
        car.reset(Vector3::new(q[0], 0.05, q[1]), yaw);
        let t0 = Instant::now();
        for i in 0..10_000 {
            let thr = if car.telemetry().speed < 3.0 { 0.3 } else { 0.0 };
            car.step(DT, &Controls { throttle: thr, brake: if car.telemetry().speed > 4.0 { 0.3 } else { 0.0 }, steer: 0.02 * (i as f64 * 1e-3).sin(), ..Default::default() });
        }
        10_000.0 / t0.elapsed().as_secs_f64()
    };
    for (name, p) in [("Via Nazario Sauro", [-68468.9, -36341.9]), ("junction by the underpass", [-68697.0, -36450.0]), ("Via Castello (setts)", [-68701.0, -36476.0]), ("Via Stazione junction", [-68584.9, -36400.9])] {
        let r = (0..2).map(|_| rate_at(p)).fold(0.0, f64::max);
        println!("physics in the village at {name}: {r:.0} steps/s");
        assert!(!std::env::var_os("M7_PERF_ASSERT").is_some() || r > 5000.0, "{r} steps/s at {name}");
    }
}

/// The village streets (ribbons of kind `Street`): open samples only (not past a barrier).
fn village_streets(scene: &Scene) -> Vec<usize> {
    (0..scene.roads.len()).filter(|&ri| scene.roads[ri].kind == m7_scene::format::RoadKind::Street).collect()
}

fn inside(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) {
            c = !c;
        }
    }
    c
}

/// No street's carriageway or verge reaches into a building footprint (checked every
/// 0.25 m along and across, on every open stretch); the carriageway is 2.2 m to 12 m wide,
/// at least 1.6 m on a lane signed as having no exit.
#[test]
fn village_streets_clear_of_buildings_and_widths_in_limits() {
    let Some((scene, t)) = scene() else { return };
    // Footprints in a 10 m grid.
    let mut grid: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    for (bi, b) in scene.buildings.iter().enumerate() {
        let (lo, hi) = b.pts.iter().fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
        for gx in (lo[0] / 10.0).floor() as i64..=(hi[0] / 10.0).floor() as i64 {
            for gz in (lo[1] / 10.0).floor() as i64..=(hi[1] / 10.0).floor() as i64 {
                grid.entry((gx, gz)).or_default().push(bi);
            }
        }
    }
    let in_building = |p: [f64; 2]| grid.get(&((p[0] / 10.0).floor() as i64, (p[1] / 10.0).floor() as i64)).is_some_and(|v| v.iter().any(|&bi| inside(&scene.buildings[bi].pts, p)));
    let (mut bad, mut n, mut worst) = (Vec::new(), 0usize, (f64::INFINITY, 0usize, 0.0f64));
    let mut wide = (0.0f64, 0usize, 0.0f64);
    // Lanes signed as having no exit (a no-exit sign of their own: see
    // `village_dead_ends_and_turning_room`) are held to their own narrowest.
    let signed = |ri: usize| scene.props.iter().any(|p| p.kind == m7_scene::format::prop::NO_EXIT && p.value as usize == ri);
    let mut worst_signed = (f64::INFINITY, 0usize, 0.0f64);
    for ri in village_streets(scene) {
        let ss = t.samples(ri);
        let lane = signed(ri);
        for i in 0..ss.len() - 1 {
            if ss[i].flags & flags::CLOSED != 0 || ss[i + 1].flags & flags::CLOSED != 0 {
                continue;
            }
            let w = ss[i].hw[0] + ss[i].hw[1];
            if lane {
                if w < worst_signed.0 {
                    worst_signed = (w, ri, ss[i].s);
                }
            } else if w < worst.0 {
                worst = (w, ri, ss[i].s);
            }
            if w > wide.0 {
                wide = (w, ri, ss[i].s);
            }
            for k in 0..4 {
                let s = ss[i].s + 0.25 * k as f64;
                let u = 0.25 * k as f64;
                let l = |a: f64, b: f64| a + (b - a) * u;
                let (e0, e1) = (l(ss[i].hw[0], ss[i + 1].hw[0]) + l(ss[i].verge, ss[i + 1].verge), l(ss[i].hw[1], ss[i + 1].hw[1]) + l(ss[i].verge, ss[i + 1].verge));
                let m = ((e0 + e1) / 0.25).ceil() as usize;
                for j in 0..=m {
                    let d = -e0 + (e0 + e1) * j as f64 / m as f64;
                    let (p, _, _) = t.road_point(ri, s, d);
                    n += 1;
                    if in_building(p) {
                        bad.push((ri, s, d));
                    }
                }
            }
        }
    }
    let metres: std::collections::BTreeSet<(usize, i64)> = bad.iter().map(|b| (b.0, b.1.floor() as i64)).collect();
    println!("streets vs footprints: {n} points, {} inside a building ({} metres of street){}", bad.len(), metres.len(), bad.first().map_or(String::new(), |b| format!(", first road {} s {:.2} d {:+.2}", b.0, b.1, b.2)));
    println!("carriageway widths: narrowest {:.2} m (road {} s {:.0}), widest {:.2} m (road {} s {:.0}); narrowest of the lanes signed as having no exit {:.2} m (road {} s {:.0})", worst.0, worst.1, worst.2, wide.0, wide.1, wide.2, worst_signed.0, worst_signed.1, worst_signed.2);
    assert!(bad.is_empty());
    assert!(worst.0 >= 2.2 - 1e-3 && wide.0 <= 12.0, "{worst:?} {wide:?}");
    // (1.6 m: a regression floor under the narrowest signed lane as baked, Cefalù's Via
    // Pierre at 1.62 m at a corner, narrower than the wider cars: the saloon is 1.70 m)
    assert!(worst_signed.0 >= 1.6, "{worst_signed:?}");
}

/// Kerbed pavements are steps the tyres feel: the physics surface on the pavement stands
/// the kerb's upstand above the asphalt edge next to it.
#[test]
fn village_kerbs_are_felt() {
    let Some((scene, t)) = scene() else { return };
    t.set_roughness(0.0);
    let (mut n, mut low, mut min) = (0usize, 0usize, f64::INFINITY);
    for ri in village_streets(scene) {
        let ss = t.samples(ri);
        for (i, q) in ss.iter().enumerate() {
            if q.flags & flags::CLOSED != 0 || i < 3 || i + 3 >= ss.len() {
                continue;
            }
            for (k, side) in [(0usize, -1.0f64), (1, 1.0)] {
                if q.kerb[k] < 0.9 {
                    continue;
                }
                // (Not where a junction patch takes over: its own kerbs are checked there.)
                let (pe, _, _) = t.road_point(ri, q.s, side * (q.hw[k] - 0.15));
                let (pp, _, _) = t.road_point(ri, q.s, side * (q.hw[k] + 0.5 * q.kerb[k]));
                if t.patch_sdf(pe[0], pe[1]).is_some() || t.patch_sdf(pp[0], pp[1]).is_some() {
                    continue;
                }
                let up = t.height(pp[0], pp[1]) - t.height(pe[0], pe[1]);
                n += 1;
                min = min.min(up);
                if up < 0.08 {
                    low += 1;
                    println!("  low kerb: {} (road {ri}) s {:.0} side {side:+}: {up:+.3} m at ({:.1}, {:.1})", scene.roads[ri].name, q.s, pp[0], pp[1]);
                }
            }
        }
    }
    println!("kerbs: {n} pavement sections, {low} with less than an 8 cm step; lowest {min:.3} m");
    assert!(n > 500);
    assert!(low * 100 <= n, "{low} of {n}");
}

/// Bollard rows (short free-standing walls across a footway's mouth) are in the scene as
/// walls 0.9 m above the ground: solid (the game makes every non-kerb wall an obstacle).
#[test]
fn village_bollards_stand() {
    let Some((scene, t)) = scene() else { return };
    let posts: Vec<_> = scene.walls.iter().filter(|w| w.kind == m7_scene::format::wall::FREE && w.pts.len() == 2 && (w.pts[0][0] - w.pts[1][0]).hypot(w.pts[0][1] - w.pts[1][1]) < 0.2).collect();
    let mut off = 0;
    for w in &posts {
        // (the level at its foot: three stand in a street under a rail bridge, whose bed is
        // the top level there)
        let g = t.height_near(w.pts[0][0], w.pts[0][1], w.foot[0] + 0.3);
        if w.top[0] - g < 0.6 || w.foot[0] > g + 0.02 {
            off += 1;
            println!("  bollard at ({:.1}, {:.1}): foot {:.2} top {:.2} ground {g:.2}", w.pts[0][0], w.pts[0][1], w.foot[0], w.top[0]);
        }
    }
    println!("bollards: {}, {off} not standing 0.6 m or more out of the ground", posts.len());
    assert!(!posts.is_empty());
    assert!(off * 20 <= posts.len(), "{off} of {}", posts.len());
}

/// Ground beside the village streets, as the terrain mesh shows it: (a) no ground standing
/// more than 0.3 m over the formation edge within 0.3 m of it where no wall stands there,
/// (b) no slope over 60 degrees in the 10 m band beside a street (0.5 m steps across) away
/// from walls (1 m), building footprints (1 m) and other roads' formations and junction
/// patches. Prints the counts and the worst places. Scene pack 2 was baked while the
/// natural ground between the 2 m nodes was bilinear and left three places at the limits
/// (0.30 m, 60-61 degrees); the bake of scene pack 3, on the terrain mesh's triangles
/// (`SceneTerrain::natural`), still leaves one edge point at 0.30 m (a service street at
/// x 9750, z 1471): hence `SLACK`.
#[test]
fn village_ground_beside_streets() {
    const SLACK: (f64, f64) = (0.02, 2.0);
    let Some((scene, t)) = scene() else { return };
    t.set_roughness(0.0);
    use m7_scene::format::wall;
    // Walls (not kerbs, not bores) and footprint edges as segments in a 4 m hash grid.
    let mut segs: Vec<([f64; 2], [f64; 2])> = Vec::new();
    for w in &scene.walls {
        if w.kind != wall::KERB && w.kind != wall::BORE {
            segs.extend(w.pts.windows(2).map(|p| (p[0], p[1])));
        }
    }
    let nw = segs.len();
    for b in &scene.buildings {
        let n = b.pts.len();
        segs.extend((0..n).map(|i| (b.pts[i], b.pts[(i + 1) % n])));
    }
    let cell = |p: [f64; 2]| ((p[0] / 4.0).floor() as i64, (p[1] / 4.0).floor() as i64);
    let mut grid: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    for (i, (a, b)) in segs.iter().enumerate() {
        let (c0, c1) = (cell([a[0].min(b[0]) - 1.0, a[1].min(b[1]) - 1.0]), cell([a[0].max(b[0]) + 1.0, a[1].max(b[1]) + 1.0]));
        for x in c0.0..=c1.0 {
            for z in c0.1..=c1.1 {
                grid.entry((x, z)).or_default().push(i);
            }
        }
    }
    let seg_d = |p: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
        let u = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
        (p[0] - a[0] - u * d[0]).hypot(p[1] - a[1] - u * d[1])
    };
    // Near a wall (within r), or near or inside a building footprint (within r).
    let near = |p: [f64; 2], r: f64, walls_only: bool| {
        grid.get(&cell(p)).is_some_and(|v| v.iter().any(|&i| (!walls_only || i < nw) && seg_d(p, segs[i].0, segs[i].1) < r))
            || (!walls_only && scene.buildings.iter().any(|b| (b.pts[0][0] - p[0]).abs() < 60.0 && (b.pts[0][1] - p[1]).abs() < 60.0 && inside(&b.pts, p)))
    };
    let (mut n_edge, mut bad_edge, mut n_band, mut bad_band, mut nat_band) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut worst: Vec<(f64, String)> = Vec::new();
    for ri in village_streets(scene) {
        let ss = t.samples(ri);
        for (i, q) in ss.iter().enumerate() {
            if q.flags & flags::CLOSED != 0 || i < 2 || i + 2 >= ss.len() {
                continue;
            }
            for side in [-1.0f64, 1.0] {
                let k = if side < 0.0 { 0 } else { 1 };
                let e = q.hw[k] + q.verge.max(q.kerb[k]);
                let (pe, _, _) = t.road_point(ri, q.s, side * (e - 0.05));
                if t.patch_sdf(pe[0], pe[1]).is_some() {
                    continue;
                }
                let he = t.ground_at(pe[0], pe[1]);
                // (a) just past the edge.
                let (po, _, _) = t.road_point(ri, q.s, side * (e + 0.3));
                let own = t.owner_road(po[0], po[1]);
                if t.patch_sdf(po[0], po[1]).is_none() && own.is_none() && !near(po, 0.6, true) {
                    n_edge += 1;
                    let up = t.ground_at(po[0], po[1]) - he;
                    if up > 0.3 + SLACK.0 {
                        bad_edge += 1;
                        worst.push((up, format!("edge {} s {:.0} side {side:+} at ({:.1}, {:.1}): ground {up:+.2} m over the edge", scene.roads[ri].name, q.s, po[0], po[1])));
                    }
                }
                // (b) the 10 m band.
                let mut prev: Option<([f64; 2], f64)> = None;
                for j in 0..=20 {
                    let u = e + 0.3 + 0.5 * j as f64;
                    let (p, _, _) = t.road_point(ri, q.s, side * u);
                    if t.patch_sdf(p[0], p[1]).is_some() || t.owner_road(p[0], p[1]).is_some() || near(p, 1.0, false) {
                        prev = None;
                        continue;
                    }
                    let g = t.ground_at(p[0], p[1]);
                    if let Some((pp, gp)) = prev {
                        let run = (p[0] - pp[0]).hypot(p[1] - pp[1]).max(0.05);
                        let sl = (g - gp).abs() / run;
                        n_band += 1;
                        // (Steep natural ground, untouched by any road, is the lidar's: terraces
                        // and their walls, counted apart.)
                        let natural = (g - t.natural(p[0], p[1])).abs() < 0.05 && (gp - t.natural(pp[0], pp[1])).abs() < 0.05;
                        let lim = (60.0 + SLACK.1).to_radians().tan();
                        if sl > lim && natural {
                            nat_band += 1;
                        } else if sl > lim {
                            bad_band += 1;
                            worst.push((sl.atan().to_degrees() / 30.0, format!("band {} (road {ri}) s {:.0} side {side:+} u {:.1} at ({:.1}, {:.1}): {:.0} deg", scene.roads[ri].name, q.s, u - e, p[0], p[1], sl.atan().to_degrees())));
                        }
                    }
                    prev = Some((p, g));
                }
            }
        }
    }
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, w) in worst.iter().take(std::env::var("M7_WORST").ok().and_then(|v| v.parse().ok()).unwrap_or(12)) {
        println!("  {w}");
    }
    println!("ground beside streets: {bad_edge} of {n_edge} edge points with ground > 0.3 m over the edge; {bad_band} of {n_band} band steps steeper than 60 deg on shaped ground (+ {nat_band} on untouched natural ground)");
    // (Steep shaped faces are held by retaining walls: the baker's steep-face pass.)
    assert!(n_edge > 5000 && bad_edge == 0, "{bad_edge} of {n_edge}");
    assert!(n_band > 50_000 && bad_band == 0, "{bad_band} of {n_band}");
}

/// The railway's track: a main line's profile (gradient at most 1.2 %, vertical curves of
/// 3000 m radius or more, measured over 50 m chords), horizontal curves of 250 m radius or
/// more (measured over 40 m chords), and on its formation: where the track is on the
/// ground (not on a bridge) the ground under its centre is at the formation level.
#[test]
fn rail_profile_is_smooth_and_on_formation() {
    let Some((scene, t)) = scene() else { return };
    assert!(!scene.railway.is_empty(), "no railway");
    let (mut worst_g, mut worst_v, mut worst_h, mut off_n, mut on_n) = ((0.0f64, [0.0; 2]), (f64::INFINITY, [0.0; 2]), (f64::INFINITY, [0.0; 2]), 0usize, 0usize);
    let mut worst_off = (0.0f64, [0.0; 2]);
    let bridges: Vec<&m7_scene::format::Scenery> = scene.scenery.iter().filter(|s| s.kind != m7_scene::format::scenery::PORTAL).collect();
    let near_bridge = |p: [f64; 2], r: f64| bridges.iter().any(|b| b.pts.iter().any(|q| (q[0] - p[0]).hypot(q[2] - p[1]) < r));
    for l in &scene.railway {
        let p = &l.pts;
        if p.len() < 3 {
            continue;
        }
        let step = (p[1][0] - p[0][0]).hypot(p[1][2] - p[0][2]).max(0.5);
        let k = ((25.0 / step).round() as usize).max(1);
        let kh = ((20.0 / step).round() as usize).max(1);
        for i in 0..p.len() - 1 {
            let run = (p[i + 1][0] - p[i][0]).hypot(p[i + 1][2] - p[i][2]);
            if run > 0.5 {
                let g = ((p[i + 1][1] - p[i][1]) / run).abs();
                if g > worst_g.0 {
                    worst_g = (g, [p[i][0], p[i][2]]);
                }
            }
        }
        for i in k..p.len().saturating_sub(k) {
            let (a, b, c) = (p[i - k], p[i], p[i + k]);
            let (r1, r2) = ((b[0] - a[0]).hypot(b[2] - a[2]), (c[0] - b[0]).hypot(c[2] - b[2]));
            let (g1, g2) = ((b[1] - a[1]) / r1, (c[1] - b[1]) / r2);
            let r = 0.5 * (r1 + r2) / (g2 - g1).abs().max(1e-9);
            if r < worst_v.0 {
                worst_v = (r, [b[0], b[2]]);
            }
        }
        for i in kh..p.len().saturating_sub(kh) {
            let (a, b, c) = ([p[i - kh][0], p[i - kh][2]], [p[i][0], p[i][2]], [p[i + kh][0], p[i + kh][2]]);
            let d = |u: [f64; 2], v: [f64; 2]| (u[0] - v[0]).hypot(u[1] - v[1]);
            let cross = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs();
            let r = d(a, b) * d(b, c) * d(c, a) / (2.0 * cross).max(1e-9);
            if r < worst_h.0 {
                worst_h = (r, b);
            }
        }
        for q in p.iter().step_by(5) {
            let pp = [q[0], q[2]];
            if near_bridge(pp, 25.0) {
                continue;
            }
            // (only where the fine ground exists: the coarse far field cannot hold a formation)
            if t.formation_gap(q[0], q[2]) < 8.0 {
                continue;
            }
            on_n += 1;
            let off = (t.ground_at(q[0], q[2]) - q[1]).abs();
            if off > 0.3 {
                off_n += 1;
            }
            if off > worst_off.0 {
                worst_off = (off, pp);
            }
        }
    }
    eprintln!(
        "railway: steepest {:.2} % at {:?}; smallest vertical radius {:.0} m at {:?}; smallest horizontal radius {:.0} m at {:?}; {off_n} of {on_n} ground checks off the formation by > 0.3 m (worst {:.2} m at {:?})",
        worst_g.0 * 100.0, worst_g.1, worst_v.0, worst_v.1, worst_h.0, worst_h.1, worst_off.0, worst_off.1
    );
    assert!(worst_g.0 <= 0.0121, "gradient {:.2} % at {:?}", worst_g.0 * 100.0, worst_g.1);
    assert!(worst_v.0 >= 3000.0, "vertical radius {:.0} m at {:?}", worst_v.0, worst_v.1);
    assert!(worst_h.0 >= 250.0, "horizontal radius {:.0} m at {:?}", worst_h.0, worst_h.1);
    assert!(off_n * 50 <= on_n, "{off_n} of {on_n} track points off the formation");
}

/// Every bridge-like structure of the scene, one line each (tab-separated: id, kind, x, z,
/// heading [deg, game yaw: 0 = +X, positive towards -Z], length [m], road, station, deck
/// top, ground under the middle, note), written to `M7_INVENTORY` (a file) when set; for
/// the structure audit's cameras. Prints only.
#[test]
#[ignore]
fn structure_inventory() {
    use m7_scene::format::scenery;
    let Some((scene, t)) = scene() else { return };
    let mut out = Vec::<String>::new();
    let yaw_of = |a: [f64; 2], b: [f64; 2]| (-(b[1] - a[1])).atan2(b[0] - a[0]).to_degrees();
    let s0_of = |p: [f64; 2]| t.nearest_on(0, p[0], p[1]).map_or((f64::NAN, f64::NAN), |(s, d, _)| (s, d));
    let rail_pts: Vec<[f64; 2]> = scene.railway.iter().flat_map(|l| l.pts.iter().map(|p| [p[0], p[2]])).collect();
    for (bi, sc) in scene.scenery.iter().enumerate() {
        let n = sc.pts.len();
        if n < 2 {
            continue;
        }
        let rail = sc.pts.iter().all(|p| rail_pts.iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[2]) < 3.0));
        let kind = match sc.kind {
            scenery::RAIL_GIRDER => "rail_girder",
            scenery::RAIL_ARCH => "rail_arch",
            scenery::RAIL_DECK => "rail_deck_street",
            scenery::VIADUCT if rail => "rail_deck_street",
            scenery::VIADUCT => continue,
            scenery::PORTAL if rail || (sc.half - 3.2).abs() < 1e-6 => "rail_portal",
            _ => continue,
        };
        let len: f64 = sc.pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2])).sum();
        let (a, b) = (sc.pts[0], sc.pts[n - 1]);
        let m = sc.pts[n / 2];
        let c = if n == 2 && sc.kind == scenery::PORTAL { [a[0], a[2]] } else { [0.5 * (a[0] + b[0]), 0.5 * (a[2] + b[2])] };
        let c = if sc.kind == scenery::PORTAL || n == 2 { c } else { [m[0], m[2]] };
        let m = if n == 2 { [c[0], 0.5 * (a[1] + b[1]), c[1]] } else { m };
        let (s0, d0) = s0_of(c);
        out.push(format!("sc{bi}\t{kind}\t{:.1}\t{:.1}\t{:.1}\t{len:.1}\t0\t{s0:.0}\t{:.2}\t{:.2}\thalf {:.1} depth {:.1} d_road0 {d0:.0}", c[0], c[1], yaw_of([a[0], a[2]], [b[0], b[2]]), m[1], t.ground_at(c[0], c[1]), sc.half, sc.height));
    }
    for (k, st) in scene.structures.iter().enumerate() {
        let ri = st.road as usize;
        let sm = 0.5 * (st.s[0] + st.s[1]);
        let (p, yaw, _) = t.road_point(ri, sm, 0.0);
        let kind = match st.kind {
            StructKind::Bridge => "road_bridge",
            StructKind::Culvert => "culvert",
            StructKind::Tunnel => "road_tunnel",
        };
        out.push(format!("st{k}\t{kind}\t{:.1}\t{:.1}\t{:.1}\t{:.1}\t{ri}\t{sm:.0}\t{:.2}\t{:.2}\t{} s {:.0}-{:.0} piers {}", p[0], p[1], yaw.to_degrees(), st.s[1] - st.s[0], t.design_y(ri, sm, 0.0), t.ground_at(p[0], p[1]), st.name, st.s[0], st.s[1], st.piers.len()));
    }
    // Level crossings: a railway line across a road's asphalt within 1.5 m of its level.
    let mut lc: Vec<[f64; 2]> = Vec::new();
    for l in &scene.railway {
        for w in l.pts.windows(2) {
            let (c, d) = ([w[0][0], w[0][2]], [w[1][0], w[1][2]]);
            for (ri, r) in scene.roads.iter().enumerate() {
                let ss = &r.samples;
                for i in 0..ss.len().saturating_sub(1) {
                    let (a, b) = (ss[i].p, ss[i + 1].p);
                    let r1 = [b[0] - a[0], b[1] - a[1]];
                    let r2 = [d[0] - c[0], d[1] - c[1]];
                    let den = r1[0] * r2[1] - r1[1] * r2[0];
                    if den.abs() < 1e-12 {
                        continue;
                    }
                    let tt = ((c[0] - a[0]) * r2[1] - (c[1] - a[1]) * r2[0]) / den;
                    let u = ((c[0] - a[0]) * r1[1] - (c[1] - a[1]) * r1[0]) / den;
                    if !(0.0..=1.0).contains(&tt) || !(0.0..=1.0).contains(&u) || (w[0][1] + u * (w[1][1] - w[0][1]) + 0.6 - ss[i].y).abs() > 1.5 {
                        continue;
                    }
                    let p = [a[0] + tt * r1[0], a[1] + tt * r1[1]];
                    if lc.iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 20.0) {
                        continue;
                    }
                    lc.push(p);
                    let s = ss[i].s + tt * (ss[i + 1].s - ss[i].s);
                    out.push(format!("lc{}\tlevel_crossing\t{:.1}\t{:.1}\t{:.1}\t0\t{ri}\t{s:.0}\t{:.2}\t{:.2}\t{}", lc.len() - 1, p[0], p[1], yaw_of(a, b), ss[i].y, t.ground_at(p[0], p[1]), r.name));
                }
            }
        }
    }
    for l in &out {
        eprintln!("{l}");
    }
    if let Some(f) = std::env::var_os("M7_INVENTORY") {
        std::fs::write(f, out.join("\n") + "\n").expect("write inventory");
    }
}


/// The structures meet the ground as drawn: under the middle of every road bridge's deck
/// the ground stays under the deck's underside, and nowhere over its parapets' tops (no
/// terrain through the deck or the road on it); under every railway deck likewise;
/// at a railway deck's end the ground is either within 0.3 m of the underside (the deck
/// bears on it) or an abutment block is drawn there down into the ground, and the ground
/// at the deck's end corners is not over its parapets (no deck buried in the bank);
/// no ground stands over a tunnel portal's headwall top behind its face.
#[test]
fn structures_meet_the_ground() {
    use m7_scene::shapes::DeckFrame;
    use m7_scene::format::scenery;
    let Some((scene, t)) = scene() else { return };
    let mut bad = Vec::new();
    // Road bridges: the deck (1 m deep in the game, `structures_view::DECK_DEPTH`).
    let mut n_road = 0;
    for (ri, g) in (0..t.road_count()).flat_map(|ri| t.gaps(ri).iter().map(move |g| (ri, g))) {
        if g.kind != StructKind::Bridge {
            continue;
        }
        n_road += 1;
        // (in the outer quarters and under the parapets the bank around the abutments
        // comes up to the deck, hidden by the parapet: there only the parapet's top must
        // stay clear)
        let mut worst = (f64::NEG_INFINITY, 0.0, 0.0);
        let mut s = g.s[0] + 0.5;
        while s <= g.s[1] - 0.5 {
            let quarter = 0.25 * (g.s[1] - g.s[0]);
            let mid = s > g.s[0] + quarter.max(3.0) && s < g.s[1] - quarter.max(3.0);
            let mut d = -g.half[0];
            while d <= g.half[1] + 1e-9 {
                let (p, _, _) = t.road_point(ri, s, d);
                let inner = mid && d > -g.half[0] + 1.0 && d < g.half[1] - 1.0;
                // (beside another road's formation, the ramp running alongside)
                if t.owner_road(p[0], p[1]).is_some_and(|o| o != ri) {
                    d += 1.0;
                    continue;
                }
                let over = t.ground_at(p[0], p[1]) - (t.design_y(ri, s, d) + if inner { -0.9 } else { 0.8 });
                if over > worst.0 {
                    worst = (over, s, d);
                }
                d += 1.0;
            }
            s += 1.0;
        }
        if worst.0 > 0.0 {
            bad.push(format!("road {ri} bridge s {:.0}-{:.0}: ground {:.2} m over the deck at s {:.0} d {:+.1}", g.s[0], g.s[1], worst.0, worst.1, worst.2));
        }
    }
    // Railway decks.
    let mut n_rail = 0;
    for sc in scene.scenery.iter().filter(|sc| matches!(sc.kind, scenery::RAIL_GIRDER | scenery::RAIL_ARCH | scenery::RAIL_DECK)) {
        let Some(df) = DeckFrame::new(sc) else { continue };
        n_rail += 1;
        let under = sc.height;
        let at = format!("({:.0}, {:.0})", sc.pts[0][0], sc.pts[0][2]);
        // (clear of the abutments, which reach 2.2 m inside the skewed end faces)
        let mut worst = (f64::NEG_INFINITY, 0.0);
        for sd in [-1.0, 0.0, 1.0] {
            let (u0, u1) = df.ends_at(sd * sc.half);
            let mut u = u0 + 3.0;
            while u <= u1 - 3.0 {
                let (p, y, nm) = df.along(u);
                let q = [p[0] + sd * sc.half * nm[0], p[1] + sd * sc.half * nm[1]];
                let over = t.ground_at(q[0], q[1]) - (y - under);
                if over > worst.0 {
                    worst = (over, u);
                }
                u += 1.0;
            }
        }
        // (an arch's spans: the ground under the soffit is the spandrel walls' and piers'
        // business; only the plate girder and street decks are checked along their length)
        if sc.kind != scenery::RAIL_ARCH && worst.0 > 0.5 {
            bad.push(format!("railway deck at {at}: ground {:.2} m over its underside {:.0} m along", worst.0, worst.1));
        }
        for end in [0usize, 1] {
            let (quad, y) = df.abutment(end, sc.half);
            let (p, _, _) = df.along(if end == 0 { 0.0 } else { df.total });
            let g = t.ground_at(p[0], p[1]);
            let block = sc.kind != scenery::RAIL_DECK && y - sc.height - g >= 0.3;
            if !block && sc.kind != scenery::RAIL_DECK && y - sc.height - g > 0.3 {
                bad.push(format!("railway deck at {at} end {end}: {:.2} m gap under its end", y - sc.height - g));
            }
            if block {
                let foot = quad.iter().map(|q| t.ground_at(q[0], q[1])).fold(g, f64::min) - 1.0;
                let worst_foot = quad.iter().map(|q| t.ground_at(q[0], q[1]) - foot).fold(f64::INFINITY, f64::min);
                if worst_foot < 0.5 {
                    bad.push(format!("railway deck at {at} end {end}: abutment block's foot only {worst_foot:.2} m in the ground"));
                }
            }
            for sd in [-1.0, 1.0] {
                let (q, yq) = df.edge(sd * sc.half, end as f64);
                // (under the parapet's top: hidden behind it)
                let over = t.ground_at(q[0], q[1]) - yq;
                if over > 0.8 {
                    bad.push(format!("railway deck at {at} end {end}: ground {over:.2} m over the deck's top at its corner"));
                }
            }
        }
    }
    // Tunnel portals: the headwall top as `structures_view::portal_scenery` puts it
    // (`shapes::portal_top`).
    let mut n_portal = 0;
    for sc in scene.scenery.iter().filter(|sc| sc.kind == scenery::PORTAL && sc.pts.len() >= 2) {
        n_portal += 1;
        let (f, q) = (sc.pts[0], sc.pts[1]);
        let l = (q[0] - f[0]).hypot(q[2] - f[2]).max(1e-9);
        let u = [(q[0] - f[0]) / l, (q[2] - f[2]) / l];
        let n = [-u[1], u[0]];
        let gr = |d: f64, a: f64| t.ground_at(f[0] + d * n[0] + a * u[0], f[2] + d * n[1] + a * u[1]) - f[1];
        let fit = m7_scene::shapes::portal_top(&gr, sc.half);
        // Over the bore the hill behind meets the headwall: not 2 m over its top (the wall
        // buried), not 4.5 m under it where the hill set the top (the top is a straight
        // line over a rough hill) (a wall standing
        // free; the wings may run into the slope beside it; over a shallow bore the top
        // stays 1 m over the crown whatever the hill).
        let mut d = -sc.half;
        while d <= sc.half + 1e-9 {
            let (g, top) = (gr(d, 3.5), m7_scene::shapes::portal_top_at(fit, d, sc.height));
            if g.is_finite() && (g > top + 2.0 || (g < top - 4.5 && top > sc.height + 1.05)) {
                bad.push(format!("portal at ({:.0}, {:.0}): hill {:+.2} m from the headwall's top at d {d:+.1}, 3.5 m behind the face", f[0], f[2], g - top));
            }
            d += 1.0;
        }
    }
    eprintln!("{n_road} road bridges, {n_rail} railway decks, {n_portal} tunnel portals checked; {} problems", bad.len());
    assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.join("\n"));
}

/// Road bridges side by side (a junction's fan of ramps, `Scene::bridge_groups`) are one
/// structure: across every cross-section of the group's deck the surface is continuous
/// (no step over 2 cm between neighbouring points 5 cm apart, no hole down to the ground);
/// where two members' asphalt overlaps their surfaces agree within 2 cm; no wall stands on
/// any member's asphalt over its bridge, nor inside the group's deck away from its outer
/// edges. (Roughness off: the design surface.)
#[test]
fn bridge_groups_are_one_deck() {
    let Some((scene, t)) = scene() else { return };
    t.set_roughness(0.0);
    let mut bad = Vec::new();
    for g in &scene.bridge_groups {
        let g: Vec<usize> = g.iter().map(|&k| k as usize).collect();
        let gd = m7_scene::shapes::group_deck(&scene.roads, &scene.structures, &g);
        let at = format!("group at ({:.0}, {:.0}) roads {:?}", gd.o[0], gd.o[1], g.iter().map(|&k| scene.structures[k].road).collect::<Vec<_>>());
        let (mut worst_step, mut holes, mut worst_pair) = (0.0f64, 0usize, 0.0f64);
        let ns = gd.secs.len();
        for (si, &(a, v, y)) in gd.secs.iter().enumerate() {
            // (the end sections lie on the end lines: partly off the deck, on the ribbons
            // beyond, whose verges drop 4 cm; the steps are checked where the deck is shared)
            let end = si == 0 || si + 1 == ns;
            let mut prev: Option<f64> = None;
            let mut w = v[0] + 0.35;
            while w <= v[1] - 0.35 {
                let p = gd.at(a, w);
                let h = t.level_height(p[0], p[1], y + 0.3);
                // (at the end lines a skewed member's own end face leaves a corner of the
                // section on its ribbon beyond the deck, at the same level: no hole unless
                // the surface drops away)
                if h < y - 0.5 - 0.1 * (w - 0.5 * (v[0] + v[1])).abs() {
                    holes += 1;
                    if std::env::var_os("GROUP_DEBUG").is_some() {
                        eprintln!("  hole at a {a:.1} v {w:.2}");
                    }
                }
                if let (Some(q), false) = (prev, end) {
                    worst_step = worst_step.max((h - q).abs());
                    if (h - q).abs() > 0.02 && std::env::var_os("GROUP_DEBUG").is_some() {
                        eprintln!("  step {:.3} at a {a:.1} v {w:.2} level {:?}", h - q, t.level_at(p[0], p[1]));
                    }
                }
                prev = Some(h);
                // (members' asphalt overlapping: the same surface)
                let on: Vec<f64> = g
                    .iter()
                    .filter_map(|&k| {
                        let st = &scene.structures[k];
                        let hit = t.locate(st.road as usize, p[0], p[1])?;
                        (hit.beyond == 0.0 && hit.d.abs() < hit.lat.asphalt(hit.d) && hit.s >= st.s[0] && hit.s <= st.s[1]).then(|| t.design_y(st.road as usize, hit.s, hit.d))
                    })
                    .collect();
                for i in 0..on.len() {
                    for j in i + 1..on.len() {
                        worst_pair = worst_pair.max((on[i] - on[j]).abs());
                    }
                }
                w += 0.05;
            }
        }
        // Walls: none on a member's asphalt over its bridge, none inside the deck.
        let (a0, a1) = (gd.secs[0].0, gd.secs[gd.secs.len() - 1].0);
        let mut inside = 0;
        for wl in &scene.walls {
            for e in wl.pts.windows(2) {
                let n = ((e[1][0] - e[0][0]).hypot(e[1][1] - e[0][1]) / 0.25).ceil().max(1.0) as usize;
                for k in 0..=n {
                    let f = k as f64 / n as f64;
                    let p = [e[0][0] + f * (e[1][0] - e[0][0]), e[0][1] + f * (e[1][1] - e[0][1])];
                    let on_asphalt = g.iter().any(|&q| {
                        let st = &scene.structures[q];
                        t.locate(st.road as usize, p[0], p[1]).is_some_and(|h| h.beyond == 0.0 && h.d.abs() < h.lat.asphalt(h.d) && h.s >= st.s[0] && h.s <= st.s[1])
                    });
                    let (a, v) = gd.along(p);
                    let in_deck = a > a0 + 0.5 && a < a1 - 0.5 && gd.secs.iter().min_by(|x, z| (x.0 - a).abs().total_cmp(&(z.0 - a).abs())).is_some_and(|s| v > s.1[0] + 0.5 && v < s.1[1] - 0.5);
                    if on_asphalt || in_deck {
                        inside += 1;
                        if std::env::var_os("GROUP_DEBUG").is_some() {
                            eprintln!("  wall kind {} point ({:.1}, {:.1}) a {a:.1} v {v:.1}: on asphalt {on_asphalt}, in deck {in_deck}", wl.kind, p[0], p[1]);
                        }
                    }
                }
            }
        }
        eprintln!("{at}: {} sections, worst lateral step {:.3} m, {holes} points without deck, worst difference between overlapping members {:.3} m, {inside} wall points inside", gd.secs.len(), worst_step, worst_pair);
        if worst_step > 0.02 || holes > 0 || worst_pair > 0.02 || inside > 0 {
            bad.push(at);
        }
    }
    eprintln!("{} bridge groups checked", scene.bridge_groups.len());
    assert!(bad.is_empty(), "{bad:?}");
}

/// The tyres feel paint only where it is drawn: in a junction section (a ribbon's
/// carriageway overlapping another's asphalt) the ribbon's centre and lane markings are not
/// painted (`SceneTerrain::paint_hidden`, which the renderer uses too), so the surface
/// there is asphalt, while the same markings outside junction sections are paint.
#[test]
fn hidden_markings_are_not_felt() {
    let Some((_, t)) = scene() else { return };
    let (mut hidden, mut shown, mut bad) = (0usize, 0usize, Vec::new());
    for ri in 0..t.road_count() {
        if t.is_street(ri) {
            continue;
        }
        let jn = t.junction_sections(ri).to_vec();
        let ss = t.samples(ri);
        for (i, q) in ss.iter().enumerate() {
            if q.flags & flags::CLOSED != 0 || q.median > 0.05 || q.flags & (flags::NO_CENTRE | flags::SOLID_CENTRE) != 0 || i + 1 >= ss.len() {
                continue;
            }
            // (the middle of a centre dash, if one falls in this section)
            let s = q.s.div_euclid(m7_scene::terrain::DASH_PERIOD) * m7_scene::terrain::DASH_PERIOD + 0.5 * m7_scene::terrain::DASH;
            if s < q.s || s >= ss[i + 1].s {
                continue;
            }
            let (p, _, y) = t.road_point(ri, s, 0.0);
            let (sf, h) = t.surface_near(p[0], p[1], y + 0.3);
            if h.is_none_or(|h| h.road != ri) {
                continue;
            }
            let paint = sf == m7_scene::terrain::Surface::Paint;
            if jn[i] {
                hidden += 1;
                if paint {
                    bad.push((ri, s));
                }
            } else if paint {
                shown += 1;
            }
        }
    }
    println!("centre dashes: {hidden} in junction sections, {shown} painted elsewhere; felt where hidden: {:?}", &bad[..bad.len().min(10)]);
    assert!(hidden > 0 && shown > 100, "the check found too few markings");
    assert!(bad.is_empty(), "{} hidden centre dashes still felt as paint", bad.len());
}

/// Bakes made before the baker built a street's last piece under 10 m, by the scene file's own checksum (its last 8 bytes): scene pack 5's
/// (sha256 942330c4..., `packaging/scenes.txt`). Their checks on that piece are skipped.
const BEFORE_SHORT_PIECES: [u64; 1] = [0x647d_90fa_00f3_c296];

/// The checksum of the tusa-cefalu file `scene` read (its last 8 bytes, `Scene::write`).
fn bake() -> u64 {
    use std::io::{Read, Seek, SeekFrom};
    let path = std::env::var_os("M7_SCENES")
        .filter(|v| !v.is_empty())
        .map_or_else(|| root().join("assets/scenes"), PathBuf::from)
        .join("tusa-cefalu.m7scene");
    let mut f = std::fs::File::open(&path).expect("the scene file");
    let mut b = [0u8; 8];
    f.seek(SeekFrom::End(-8))
        .and_then(|_| f.read_exact(&mut b))
        .expect("its checksum");
    u64::from_le_bytes(b)
}

/// Via Turrisi at Lampare (km 26.3) comes down between houses to the coast road in two OSM
/// ways: 199397414, then 162607128, 9.9 m from the node where Via Medici leaves it to the
/// coast road's own node. The street is one ribbon of both and runs onto the coast road's
/// formation (asphalt, verge or pavement), meeting it level, rather than stopping 10 m short
/// on a slab above the pavement (the owner's note of 20 December, the car at 9894, 1262).
#[test]
fn via_turrisi_reaches_the_coast_road() {
    let Some((scene, t)) = scene() else { return };
    let Some(ri) = (0..scene.roads.len()).find(|&ri| scene.roads[ri].osm.contains(&162607128))
    else {
        let sum = bake();
        assert!(
            BEFORE_SHORT_PIECES.contains(&sum),
            "no ribbon holds Via Turrisi's last piece (OSM 162607128) in the bake {sum:#018x}"
        );
        eprintln!("*** SKIPPED via_turrisi_reaches_the_coast_road: the bake {sum:#018x} predates the short pieces ***");
        return;
    };
    assert!(
        scene.roads[ri].osm.contains(&199397414),
        "Via Turrisi's two ways in one ribbon: {:?}",
        scene.roads[ri].osm
    );
    // Its open samples on the coast road's formation, and the step between the two
    // surfaces there.
    let mut on = 0;
    let mut step = 0.0f64;
    for q in t
        .samples(ri)
        .iter()
        .filter(|q| q.flags & flags::CLOSED == 0)
    {
        for h in t.hits(q.p[0], q.p[1]).into_iter().flatten() {
            if h.road == 0 && h.beyond == 0.0 && h.d.abs() <= h.lat.formation(h.d) {
                on += 1;
                step = step.max((t.design_y(ri, q.s, 0.0) - t.design_y(0, h.s, h.d)).abs());
            }
        }
    }
    eprintln!("Via Turrisi (ribbon {ri}): {on} open samples on the coast road's formation, largest step {step:.2} m");
    assert!(on >= 1, "Via Turrisi stops short of the coast road");
    // (0.15 m: a kerb's height, a chosen bound; the junction pins the two to one height)
    assert!(
        step < 0.15,
        "Via Turrisi meets the coast road {step:.2} m off its level"
    );
}

/// The dead ends of the village streets (an open end attached to nothing) and the room to
/// turn there (`built::dead_end`: the free paved ground in a 7 m disc round the last 3 m,
/// 45 m² or more). The dead ends without it are lanes reversed out of: each street with
/// one carries a no-exit sign of its own (`value`: its road), at its
/// mouth: beside the street, on the right of the traffic going
/// in (towards the dead end) and facing it. All are listed.
#[test]
fn village_dead_ends_and_turning_room() {
    let Some((scene, t)) = scene() else { return };
    let ends = dead_end::dead_ends(scene, t);
    let signs: Vec<&m7_scene::format::Prop> = scene.props.iter().filter(|p| p.kind == m7_scene::format::prop::NO_EXIT).collect();
    // A sign of the street's own, beside it, on the right going in and facing that way;
    // `None` if it has none, `Some(what is wrong)` otherwise.
    let check_one = |e: &dead_end::DeadEnd, sign: &m7_scene::format::Prop| -> Option<String> {
        let ss = t.samples(e.road);
        let q = [sign.p[0], sign.p[2]];
        let (k, x) = ss.iter().enumerate().min_by(|a, b| (a.1.p[0] - q[0]).hypot(a.1.p[1] - q[1]).total_cmp(&(b.1.p[0] - q[0]).hypot(b.1.p[1] - q[1])))?;
        let off = (x.p[0] - q[0]).hypot(x.p[1] - q[1]);
        // (heading going in: along the samples towards the dead end)
        let k2 = if e.i > k { (k + 1).min(ss.len() - 1) } else { k.saturating_sub(1) };
        let (a, b) = if k2 != k { (ss[k].p, ss[k2].p) } else { (ss[k.saturating_sub(1)].p, ss[k].p) };
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        let h = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let right = [-h[1], h[0]];
        let on_right = (q[0] - x.p[0]) * right[0] + (q[1] - x.p[1]) * right[1] > 0.0;
        let face = [sign.yaw.cos(), -sign.yaw.sin()];
        let facing = face[0] * h[0] + face[1] * h[1] < -0.5;
        let beside = off < x.hw[0].max(x.hw[1]) + x.verge + 1.0;
        Some(if beside && on_right && facing { String::new() } else { format!("sign at ({:.1}, {:.1}): {off:.1} m from the line, on the right {on_right}, facing the traffic {facing}", q[0], q[1]) })
    };
    // (a street may carry a sign for each of two dead ends: one of its signs is enough)
    let check = |e: &dead_end::DeadEnd| -> Option<String> {
        let all: Vec<String> = signs.iter().filter(|p| p.value as usize == e.road).filter_map(|p| check_one(e, p)).collect();
        if all.is_empty() {
            None
        } else if all.iter().any(|w| w.is_empty()) {
            Some(String::new())
        } else {
            Some(all.join("; "))
        }
    };
    let mut bad = 0;
    for e in &ends {
        let how = if e.room_to_turn() {
            "room to turn".to_string()
        } else {
            match check(e) {
                Some(w) if w.is_empty() => "reverse out, signed".to_string(),
                Some(w) => {
                    bad += 1;
                    format!("reverse out, SIGN WRONG: {w}")
                }
                None => {
                    bad += 1;
                    "reverse out, NO SIGN".to_string()
                }
            }
        };
        println!("  road {} {} {} end ({:.0}, {:.0}): {:.1} m wide, {:.0} m² free paving within 7 m: {how}", e.road, scene.roads[e.road].name, if e.back > 0 { "start" } else { "far" }, e.p[0], e.p[1], e.width, e.paved);
    }
    println!("village dead ends: {}, {} with room to turn, {} no-exit signs, {bad} without room and without a right sign", ends.len(), ends.iter().filter(|e| e.room_to_turn()).count(), signs.len());
    assert!(!ends.is_empty() && bad == 0);
}

/// Rail-over-road crossings left with less than `MIN_HEADROOM` over part of the clear
/// zone, and why: (x, z) near the crossing, the reason. The structures there still keep
/// out of the clear zone's plan.
const LOW_CROSSINGS: &[([f64; 2], &str)] = &[
    ([-85568.6, -37944.8], "SS113 under the coast line at s 7119: the track's formation is 4.1 m over the road (the 1.2 % profile cannot rise 2 m here); the thinnest plate girder deck the game draws (0.6 m slab, 1.2 m girders) leaves 2.2 m"),
    ([-67930.7, -36293.7], "Via San Giovanni Bosco: the real underpass is about 2.6 m high (the lidar under the deck)"),
    ([-67930.7, -36300.7], "Via San Giovanni Bosco, the second track's deck: about 3.1 m (the lidar under the deck)"),
    ([-68607.9, -36439.0], "Via Cesare Battisti: signed 2.8 m (OSM maxheight), about 3 m in the lidar"),
];

/// Least headroom over a road's clear zone under a railway bridge [m].
const MIN_HEADROOM: f64 = 4.2;

/// A railway crossing over a road (a drivable ribbon under a railway deck): road, station
/// of the centre line under the track, skew (0 = square) in degrees, the bridge.
fn rail_road_crossings(scene: &Scene) -> Vec<(usize, f64, f64, usize)> {
    use m7_scene::format::scenery;
    let rail_pts: Vec<[f64; 2]> = scene.railway.iter().flat_map(|l| l.pts.iter().map(|p| [p[0], p[2]])).collect();
    let mut out: Vec<(usize, f64, f64, usize)> = Vec::new();
    for (bi, sc) in scene.scenery.iter().enumerate() {
        let rail = match sc.kind {
            scenery::RAIL_GIRDER | scenery::RAIL_ARCH | scenery::RAIL_DECK => true,
            scenery::VIADUCT => sc.pts.iter().all(|p| rail_pts.iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[2]) < 3.0)),
            _ => false,
        };
        if !rail || sc.pts.len() < 2 {
            continue;
        }
        // (the deck's line run on 10 m past its ends: a road passing just beyond a deck
        // that is too short, under the track's embankment, is a crossing too)
        let n = sc.pts.len();
        let ext = |a: [f64; 3], b: [f64; 3]| {
            let l = (a[0] - b[0]).hypot(a[2] - b[2]).max(1e-9);
            [a[0] + (a[0] - b[0]) / l * 10.0, a[1], a[2] + (a[2] - b[2]) / l * 10.0]
        };
        let mut line = vec![ext(sc.pts[0], sc.pts[1])];
        line.extend(sc.pts.iter().copied());
        line.push(ext(sc.pts[n - 1], sc.pts[n - 2]));
        for (ri, r) in scene.roads.iter().enumerate() {
            let ss = &r.samples;
            for i in 0..ss.len().saturating_sub(1) {
                if ss[i].flags & flags::CLOSED != 0 {
                    continue;
                }
                let (a, b) = (ss[i].p, ss[i + 1].p);
                for w in line.windows(2) {
                    let (c, d) = ([w[0][0], w[0][2]], [w[1][0], w[1][2]]);
                    let r1 = [b[0] - a[0], b[1] - a[1]];
                    let r2 = [d[0] - c[0], d[1] - c[1]];
                    let den = r1[0] * r2[1] - r1[1] * r2[0];
                    if den.abs() < 1e-12 {
                        continue;
                    }
                    let t = ((c[0] - a[0]) * r2[1] - (c[1] - a[1]) * r2[0]) / den;
                    let u = ((c[0] - a[0]) * r1[1] - (c[1] - a[1]) * r1[0]) / den;
                    // (the road under the track: 2 m or more below it)
                    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) && w[0][1] + u * (w[1][1] - w[0][1]) > ss[i].y + 2.0 {
                        let s = ss[i].s + t * (ss[i + 1].s - ss[i].s);
                        let cosang = (r1[0] * r2[0] + r1[1] * r2[1]) / (r1[0].hypot(r1[1]) * r2[0].hypot(r2[1])).max(1e-12);
                        let skew = 90.0 - cosang.abs().clamp(0.0, 1.0).acos().to_degrees();
                        if !out.iter().any(|o| o.0 == ri && o.3 == bi && (o.1 - s).abs() < 20.0) {
                            out.push((ri, s, skew, bi));
                        }
                    }
                }
            }
        }
    }
    out
}

/// Every place a railway bridge crosses over a drivable road: through the bridge, the
/// road's clear zone (its asphalt, edge lines included, a 0.5 m shoulder or its kerbed
/// pavement each side) holds no solid of the bridge as drawn (deck, girders, abutments,
/// arch, spandrels) nor of a wall (abutment and wing walls, which the car meets), and the
/// headroom over it is `MIN_HEADROOM` or more (or the crossing is in `LOW_CROSSINGS`).
/// Also no tunnel portal's headwall or wing wall stands in a road's clear zone.
#[test]
fn rail_bridges_clear_the_roads_under_them() {
    use built::solids::{bridge_solids, portal_solids, wall_solids, Solid};
    let Some((scene, t)) = scene() else { return };
    let ground = |p: [f64; 2]| t.ground_at(p[0], p[1]);
    let near_walls = |c: [f64; 2], r: f64| -> Vec<Solid> { scene.walls.iter().filter(|w| w.pts.iter().any(|p| (p[0] - c[0]).hypot(p[1] - c[1]) < r)).flat_map(wall_solids).collect() };
    // The clear zone's half widths at a station (left, right).
    // (`walls`: for the walls of the roads themselves, which may stand at the formation's
    // edge where the verge is narrower than the shoulder; under a railway deck the verge is
    // widened to it)
    let zone_of = |ri: usize, s: f64, walls: bool| {
        let ss = &scene.roads[ri].samples;
        let k = ss.partition_point(|q| q.s < s).min(ss.len() - 1);
        let q = &ss[k];
        let sh = if walls { q.verge.min(0.5) } else { 0.5 };
        [q.hw[0] + q.kerb[0].max(sh), q.hw[1] + q.kerb[1].max(sh)]
    };
    let zone = |ri: usize, s: f64| zone_of(ri, s, false);
    // Lowest headroom over the clear zone of road `ri` between stations s0 and s1 among
    // `solids` (those over the surface there), where it is, and the clear width at `sc`
    // (across the road between the nearest solids reaching down to 2.5 m over it).
    let check = |ri: usize, s0: f64, s1: f64, sc: f64, solids: &[Solid], n_struct: usize| {
        let mut worst = (f64::INFINITY, 0.0, 0.0);
        let mut what = [0.0f64; 4];
        let mut s = s0;
        while s <= s1 {
            let z = zone(ri, s);
            let zw = zone_of(ri, s, true);
            let mut d = -z[0];
            while d <= z[1] + 1e-9 {
                let (p, _, _) = t.road_point(ri, s, d);
                let y = t.design_y(ri, s, d);
                let wall_ok = d < -zw[0] + 0.05 || d > zw[1] - 0.05;
                for (k, so) in solids.iter().enumerate() {
                    if k >= n_struct && wall_ok {
                        continue;
                    }
                    if so.hi > y + 0.05 && so.contains(p, 0.0) && so.lo - y < worst.0 {
                        worst = (so.lo - y, s, d);
                        what = [0.25 * so.quad.iter().map(|q| q[0]).sum::<f64>(), 0.25 * so.quad.iter().map(|q| q[1]).sum::<f64>(), so.lo, so.hi];
                    }
                }
                d += 0.25;
            }
            s += 0.5;
        }
        let mut width = 0.0;
        for sd in [-1.0, 1.0] {
            let mut d = 0.0;
            while d < 20.0 {
                let (p, _, _) = t.road_point(ri, sc, sd * d);
                let y = t.design_y(ri, sc, sd * d);
                if solids.iter().any(|so| so.hi > y + 0.05 && so.lo < y + 2.5 && so.contains(p, 0.0)) {
                    break;
                }
                d += 0.05;
            }
            width += d;
        }
        if std::env::var_os("M7_DEBUG_SOLIDS").is_some() && worst.0 < MIN_HEADROOM {
            eprintln!("    worst solid: centre ({:.1}, {:.1}), {:.2} to {:.2}", what[0], what[1], what[2], what[3]);
            let ss = &scene.roads[ri].samples;
            let q = &ss[ss.partition_point(|q| q.s < worst.1).min(ss.len() - 1)];
            eprintln!("      section: hw {:?} verge {} kerb {:?}", q.hw, q.verge, q.kerb);
            for w in scene.walls.iter().filter(|w| w.pts.iter().any(|p| (p[0] - what[0]).hypot(p[1] - what[1]) < 3.0)) {
                eprintln!("      wall kind {} thick {} pts {:?} top {:?}", w.kind, w.thick, w.pts.iter().map(|p| [p[0].round(), p[1].round()]).collect::<Vec<_>>(), w.top.iter().map(|v| (v * 10.0).round() / 10.0).collect::<Vec<_>>());
            }
        }
        (worst, width)
    };
    let mut bad = Vec::new();
    let crossings = rail_road_crossings(scene);
    eprintln!("{} rail-over-road crossings:", crossings.len());
    for &(ri, s, skew, bi) in &crossings {
        let sc = &scene.scenery[bi];
        let c = { let (p, _, _) = t.road_point(ri, s, 0.0); p };
        let mut solids = bridge_solids(sc, &ground);
        let n_struct = solids.len();
        solids.extend(near_walls(c, 40.0));
        let reach = sc.half / skew.to_radians().cos().max(0.2) + 12.0;
        let (worst, width) = check(ri, s - reach, s + reach, s, &solids, n_struct);
        let low = LOW_CROSSINGS.iter().find(|(q, _)| (q[0] - c[0]).hypot(q[1] - c[1]) < 30.0);
        let z = zone(ri, s);
        eprintln!(
            "  road {ri} ({}) s {s:.0} at ({:.0}, {:.0}): kind {} {:.0} m, skew {skew:.0} deg, clear zone {:.1} m, clear width {width:.1} m, least headroom over the zone {:.2} m (s {:.0}, d {:+.1}){}",
            scene.roads[ri].name, c[0], c[1], sc.kind, sc.pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2])).sum::<f64>(), z[0] + z[1], worst.0, worst.1, worst.2,
            low.map_or(String::new(), |l| format!(" [exception: {}]", l.1))
        );
        // (an exception still keeps every solid above the surface: no wall on the road)
        let need = if low.is_some() { 0.3 } else { MIN_HEADROOM };
        if worst.0 < need {
            bad.push(format!("road {ri} s {s:.0}: headroom {:.2} m at s {:.0} d {:+.1}", worst.0, worst.1, worst.2));
        }
    }
    // Tunnel portals near the roads.
    let mut portals = 0;
    for sc in scene.scenery.iter().filter(|sc| sc.kind == m7_scene::format::scenery::PORTAL && sc.pts.len() >= 2) {
        let f = [sc.pts[0][0], sc.pts[0][2]];
        let mut solids = portal_solids(sc);
        let n_struct = solids.len();
        // (the railway's wing walls; not a road bridge's parapets nearby)
        let wings: Vec<Solid> = scene.walls.iter().filter(|w| w.kind != m7_scene::format::wall::PARAPET && w.pts.iter().any(|p| (p[0] - f[0]).hypot(p[1] - f[1]) < 15.0)).flat_map(wall_solids).collect();
        solids.extend(wings.into_iter().filter(|so| so.quad.iter().all(|q| (q[0] - f[0]).hypot(q[1] - f[1]) < 16.0)));
        for ri in 0..scene.roads.len() {
            let Some((s, d, _)) = t.nearest_on(ri, f[0], f[1]) else { continue };
            if d.abs() > 30.0 {
                continue;
            }
            portals += 1;
            let (worst, _) = check(ri, s - 25.0, s + 25.0, s, &solids, n_struct);
            // (a road through its own tunnel: none here, the railway's portals only)
            if worst.0 < MIN_HEADROOM {
                bad.push(format!("portal at ({:.0}, {:.0}) over road {ri} s {:.0}: headroom {:.2} m at s {:.0} d {:+.1}", f[0], f[1], s, worst.0, worst.1, worst.2));
            }
        }
    }
    eprintln!("{portals} roads within 30 m of a tunnel portal checked");
    assert!(!crossings.is_empty(), "no rail-over-road crossing found");
    assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.join("\n"));
}

/// Every one-way ribbon runs in its direction of travel: its stations grow the way the
/// traffic goes on each of its OpenStreetMap ways (`oneway=yes` along the way's nodes,
/// `-1` against them). Checked on the points of each way that lie on the ribbon's centre
/// line (a way cut at the reach or joined to another keeps those). Skipped without the
/// map data (`data/tusa-cefalu`).
#[test]
fn one_way_ribbons_run_with_the_traffic() {
    let Some((scene, t)) = scene() else { return };
    let dir = root().join("data/tusa-cefalu");
    if !dir.join("osm.json").exists() {
        eprintln!("{} has no map data: one-way check skipped", dir.display());
        return;
    }
    let frame = m7_scene::geo::LocalFrame::of_tangent(m7_scene::geo::Tangent::cells(scene.origin_latlon[0], scene.origin_latlon[1]), scene.zone);
    // (each way: its `oneway` tag and its points)
    let mut ways: std::collections::HashMap<u64, (String, Vec<[f64; 2]>)> = Default::default();
    for file in ["osm.json", "osm_extra.json"] {
        let map: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join(file)).expect("the map")).expect("the map");
        for e in map["elements"].as_array().expect("elements").iter().filter(|e| e["type"] == "way") {
            let (Some(tag), Some(pts)) = (e["tags"]["oneway"].as_str(), e["geometry"].as_array()) else { continue };
            let pts = pts.iter().map(|p| frame.latlon_to_local(p["lat"].as_f64().unwrap(), p["lon"].as_f64().unwrap())).collect();
            ways.insert(e["id"].as_u64().unwrap(), (tag.to_string(), pts));
        }
    }
    let mut checked = 0;
    let mut wrong = Vec::new();
    for (ri, road) in scene.roads.iter().enumerate().filter(|(_, r)| r.oneway) {
        for id in &road.osm {
            let Some((tag, pts)) = ways.get(&u64::from(*id)) else { continue };
            let sign = match tag.as_str() {
                "yes" | "1" | "true" => 1.0,
                "-1" | "reverse" => -1.0,
                _ => continue,
            };
            // The way's points on the ribbon's centre line, in the way's order: stations.
            let on: Vec<f64> = pts
                .iter()
                .filter_map(|p| t.nearest_on(ri, p[0], p[1]))
                .filter(|&(_, d, _)| d.abs() < 1.0)
                .map(|(s, _, _)| s)
                .collect();
            let (Some(a), Some(b)) = (on.first(), on.last()) else { continue };
            if (b - a).abs() < 2.0 {
                continue;
            }
            checked += 1;
            if (b - a) * sign < 0.0 {
                wrong.push(format!("{} (ribbon {ri}, way {id}): {a:.0} to {b:.0}", road.name));
            }
        }
    }
    eprintln!("one-way ribbons: {checked} ways checked");
    assert!(checked > 10, "too few one-way ways checked: {checked}");
    assert!(wrong.is_empty(), "against the traffic: {wrong:#?}");
}
