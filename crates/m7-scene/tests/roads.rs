//! The roads of a made-up town (`made::town`): its junctions' surfaces, the search for the nearest
//! road, and the paint in junctions.

mod made;

use m7_scene::format::flags;
use m7_scene::{Scene, SceneTerrain};
use std::sync::OnceLock;
use std::time::Instant;

fn scene() -> &'static (Scene, SceneTerrain) {
    static S: OnceLock<(Scene, SceneTerrain)> = OnceLock::new();
    S.get_or_init(|| {
        // (a terrain of these tests' own: one turns its roughness off)
        let scene = made::town().0.clone();
        let t = SceneTerrain::new(&scene);
        (scene, t)
    })
}

struct Lcg(u64);
impl Lcg {
    fn f(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Along every link through its junction patch: no height step.
#[test]
fn junction_patches_are_continuous() {
    let (scene, t) = scene();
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
    for ri in 0..t.road_count() {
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
    assert!(t.patches().count() >= 5);
    assert!(max_dh < 0.011, "{max_dh}");
    assert!(n > 1_000 && bad * 1000 < n, "{bad} of {n}");
}

/// The indexed nearest-sample search agrees exactly with brute force (same sample, lowest
/// index among equally near ones) and is much faster; `nearest_section` agrees with its
/// definition.
#[test]
fn nearest_matches_brute_force() {
    let (_, t) = scene();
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

/// The tyres feel paint only where it is drawn: in a junction section (a ribbon's
/// carriageway overlapping another's asphalt) the ribbon's centre and lane markings are not
/// painted (`SceneTerrain::paint_hidden`, which the renderer uses too), so the surface
/// there is asphalt, while the same markings outside junction sections are paint.
#[test]
fn hidden_markings_are_not_felt() {
    let (_, t) = scene();
    let (mut hidden, mut shown, mut bad) = (0usize, 0usize, Vec::new());
    for ri in 0..t.road_count() {
        if t.is_street(ri) {
            continue;
        }
        let jn = t.junction_sections(ri).to_vec();
        let ss = t.samples(ri);
        for (i, q) in ss.iter().enumerate() {
            if q.flags & flags::CLOSED != 0 || q.median > 0.05 || q.flags & flags::NO_CENTRE != 0 || i + 1 >= ss.len() {
                continue;
            }
            // (the middle of a centre dash, if one falls in this section; of a solid line the section's own)
            let solid = q.flags & flags::SOLID_CENTRE != 0;
            let s = if solid { 0.5 * (q.s + ss[i + 1].s) } else { q.s.div_euclid(m7_scene::terrain::DASH_PERIOD) * m7_scene::terrain::DASH_PERIOD + 0.5 * m7_scene::terrain::DASH };
            if s < q.s || s >= ss[i + 1].s {
                continue;
            }
            let (p, _, y) = t.road_point(ri, s, 0.0);
            let (sf, h) = t.surface_near(p[0], p[1], y + 0.3);
            // (a junction's paving is no one road's)
            if !jn[i] && h.is_none_or(|h| h.road != ri) {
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
    println!("centre lines: {hidden} in junction sections, {shown} painted elsewhere; felt where hidden: {:?}", &bad[..bad.len().min(10)]);
    assert!(hidden > 0 && shown > 10, "the check found too few markings");
    assert!(bad.is_empty(), "{} hidden centre lines still felt as paint", bad.len());
}
