//! Checks on the real SS113 bake. They need the raw data in `data/ss113` (not in the
//! repository: its licence is unverified); without it they print a note and pass.

use m7_physics::Terrain;
use m7_scene::format::flags;
use m7_scene::{Scene, SceneTerrain};
use std::path::PathBuf;
use std::sync::OnceLock;

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/ss113")
}

fn baked() -> Option<&'static (Scene, Vec<u8>)> {
    static B: OnceLock<Option<(Scene, Vec<u8>)>> = OnceLock::new();
    B.get_or_init(|| {
        if !data_dir().join("window.json").exists() {
            eprintln!("data/ss113 not found: SS113 bake checks skipped");
            return None;
        }
        let b = m7_scene::bake::bake(&data_dir()).expect("bake");
        let bytes = b.scene.to_bytes();
        Some((b.scene, bytes))
    })
    .as_ref()
}

/// Small deterministic generator for test points.
struct Lcg(u64);
impl Lcg {
    fn f(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[test]
fn bake_is_deterministic() {
    let Some((_, bytes)) = baked() else { return };
    let again = m7_scene::bake::bake(&data_dir()).expect("bake").scene.to_bytes();
    assert_eq!(bytes.len(), again.len());
    assert!(bytes == &again, "two bakes differ");
    let h = m7_scene::format::fnv1a(bytes);
    println!("bake: {} bytes, fnv1a {h:016x}", bytes.len());
    // About 5 MB of road scene plus ~2.5 MB of panorama (91 x 69 km at 60 m, u16).
    assert!(bytes.len() < 10_000_000, "baked file too big: {} bytes", bytes.len());
    // And the file reads back to the same scene.
    let s = Scene::from_bytes(bytes).unwrap();
    assert_eq!(s.to_bytes(), *bytes);
}

#[test]
fn ribbons_are_continuous_and_sane() {
    let Some((scene, _)) = baked() else { return };
    let t = SceneTerrain::new(scene);
    // The design geometry (the roughness is checked on its own).
    t.set_roughness(0.0);
    for ri in 0..t.road_count() {
        let ss = t.samples(ri);
        let reach: Vec<_> = ss.iter().filter(|s| s.flags & flags::CLOSED == 0).collect();
        let (s0, s1) = (reach[0].s, reach[reach.len() - 1].s);
        let step = 0.05;
        let mut max_dh = 0.0f64;
        let mut worst_at = (0.0, 0.0);
        let mut max_dyaw = 0.0f64;
        let mut max_grad = 0.0f64;
        let mut max_dpos = 0.0f64;
        // Centre and two offsets well inside the asphalt.
        let w = reach.iter().map(|s| s.hw[0].min(s.hw[1])).fold(f64::INFINITY, f64::min);
        let o = (0.6 * w).min(3.2);
        for d in [0.0, 0.6 * o, -0.6 * o, o, -o] {
            let mut prev: Option<([f64; 2], f64, f64)> = None;
            let mut s = s0;
            while s <= s1 {
                let (p, yaw, h) = t.road_point(ri, s, d);
                if let Some((pp, py, ph)) = prev {
                    let dh = (h - ph).abs();
                    if dh > max_dh {
                        max_dh = dh;
                        worst_at = (s, d);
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
        // Curvature from the samples (centre line).
        let mut min_r = f64::INFINITY;
        for w in reach.windows(3) {
            let a = (w[1].p[1] - w[0].p[1]).atan2(w[1].p[0] - w[0].p[0]);
            let b = (w[2].p[1] - w[1].p[1]).atan2(w[2].p[0] - w[1].p[0]);
            let da = (b - a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
            let ds = 0.5 * (w[2].s - w[0].s);
            if da.abs() > 1e-12 {
                min_r = min_r.min(ds / da.abs());
            }
        }
        // Vertical curvature of the centre profile.
        let mut max_vc = 0.0f64;
        for w in reach.windows(3) {
            max_vc = max_vc.max(((w[2].dy - w[0].dy) / (w[2].s - w[0].s)).abs());
        }
        println!(
            "road {ri}: {:.0} m reachable; max height step per 5 cm {:.4} m, max centre gradient {:.1} %, max heading step per 5 cm {:.5} rad, min plan radius {:.1} m, min vertical radius {:.0} m",
            s1 - s0,
            max_dh,
            100.0 * max_grad,
            max_dyaw,
            min_r,
            1.0 / max_vc
        );
        assert!(max_dh < 0.01, "height step {max_dh} m in 5 cm at (s, d) = {worst_at:?}");
        // The route is profiled to at most 10 %; links to 10 % before they are pinned to
        // the ribbons they join (which can add a little).
        assert!(max_grad < if ri == 0 { 0.10 } else { 0.11 }, "gradient {max_grad}");
        // No kink: the heading turns no faster than the tightest bend (with margin).
        assert!(max_dyaw < 1.5 * step / min_r, "heading kink {max_dyaw}");
        // Slip roads have tighter bends than the route.
        assert!(min_r > if ri == 0 { 15.0 } else { 10.0 }, "radius {min_r}");
        assert!(1.0 / max_vc > 150.0, "vertical radius {}", 1.0 / max_vc);
        assert!(max_dpos < 0.02, "position jump {max_dpos}");
    }
    // Across the junctions: along every ribbon's centre and lane centres, through the
    // junction patches (their border blends included).
    let mut max_dh = 0.0f64;
    let mut at = (0, 0.0);
    for ri in 0..t.road_count() {
        let ss = t.samples(ri);
        let end = ss.iter().filter(|s| s.flags & flags::CLOSED == 0).map(|s| s.s).fold(0.0, f64::max);
        for d in [0.0, -1.5, 1.5] {
            let mut prev = None;
            let mut s = 0.0;
            while s < end.min(if ri == 0 { 0.0 } else { 400.0 }) {
                let (p, _, h) = t.road_point(ri, s, d);
                if let Some(ph) = prev {
                    let dh: f64 = (h - ph as f64).abs();
                    if dh > max_dh && t.patch_sdf(p[0], p[1]).is_some() {
                        max_dh = dh;
                        at = (ri, s);
                    }
                }
                prev = Some(h);
                s += 0.02;
            }
        }
    }
    println!("junctions: max height step per 2 cm along the links inside the patches: {max_dh:.4} m (road {} s {:.1})", at.0, at.1);
    assert!(max_dh < 0.004, "{max_dh}");
}

#[test]
fn ground_is_continuous_at_road_edges() {
    let Some((scene, _)) = baked() else { return };
    let t = SceneTerrain::new(scene);
    // Tunnel portals: the railway's cutting to the face between wing walls is vertical on
    // purpose (headwall and wing walls hold the hill).
    let portals: Vec<[f64; 2]> = scene.scenery.iter().filter(|sc| sc.kind == m7_scene::format::scenery::PORTAL && !sc.pts.is_empty()).map(|sc| [sc.pts[0][0], sc.pts[0][2]]).collect();
    let by_portal = |p: [f64; 2]| portals.iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 12.0);
    // Lateral walks out to the blend limit from every 7th section.
    let mut worst = (0.0f64, 0usize, 0.0f64, 0.0f64, 0usize);
    t.set_roughness(0.0);
    for ri in 0..t.road_count() {
        let ss = t.samples(ri);
        for (i, s) in ss.iter().enumerate().step_by(7) {
            // Bridge abutments and tunnel portals are vertical faces on purpose.
            if t.gaps(ri).iter().any(|g| s.s > g.s[0] - 40.0 && s.s < g.s[1] + 40.0) {
                continue;
            }
            for side in [-1.0, 1.0] {
                // Retaining walls: the cut face is vertical on purpose, and so it is for
                // `WALL_TAPER` m past their ends, where the wall goes on, stepping down
                // (`SceneTerrain::taper_walls`).
                let flag = if side < 0.0 { flags::WALL_LEFT } else { flags::WALL_RIGHT };
                if ss.iter().any(|q| q.flags & flag != 0 && (q.s - s.s).abs() <= m7_scene::terrain::WALL_TAPER) {
                    continue;
                }
                let mut prev = t.height_at(s.p[0], s.p[1]);
                let mut d = 0.0;
                while d < 45.0 {
                    d += 0.01;
                    let p = [s.p[0] + side * d * s.n[0], s.p[1] + side * d * s.n[1]];
                    let h = t.height_at(p[0], p[1]);
                    let dh = (h - prev).abs();
                    // Junction patches (island kerbs) are checked on their own.
                    if dh > worst.0 && t.patch_sdf(p[0], p[1]).is_none() && !by_portal(p) {
                        worst = (dh, i, side * d, s.s, ri);
                    }
                    prev = h;
                }
            }
        }
    }
    println!("edge blend: largest height change over 1 cm walking across the roads: {:.4} m (road {}, section {}, d {:.2})", worst.0, worst.4, worst.1, worst.2);
    // 5 cm over 1 cm is a 500 % slope: the lidar terrain shows rock faces that steep (the
    // railway cutting beside the road near s = 175 m is about 300 %); a step would be more.
    assert!(worst.0 < 0.05, "step at the edge: {worst:?}");
    // The largest change is steep ground, not a step: it shrinks with the step length.
    let s = &t.samples(worst.4)[worst.1];
    let fine = |d: f64| t.height_at(s.p[0] + d * s.n[0], s.p[1] + d * s.n[1]);
    let tiny = (fine(worst.2) - fine(worst.2 - 1e-4)).abs();
    println!("  same place over 0.1 mm: {tiny:.6} m (a slope of {:.0} %)", tiny / 1e-4 * 100.0);
    assert!(tiny < worst.0 / 20.0, "a real step: {tiny}");
    // Random 1 cm pairs near the roads (any direction), including the junction.
    let mut rng = Lcg(42);
    let (mut max, mut steep) = (0.0f64, 0.0f64);
    let ms = t.samples(0);
    for _ in 0..200_000 {
        let s = &ms[(rng.f() * (ms.len() - 1) as f64) as usize];
        let d = (rng.f() - 0.5) * 80.0;
        let a = rng.f() * std::f64::consts::TAU;
        let p = [s.p[0] + d * s.n[0], s.p[1] + d * s.n[1]];
        let q = [p[0] + 0.01 * a.cos(), p[1] + 0.01 * a.sin()];
        if designed_face(&t, p) || designed_face(&t, q) {
            continue;
        }
        let dd = (t.height_at(p[0], p[1]) - t.height_at(q[0], q[1])).abs();
        // Over 5 cm in 1 cm must be steep ground, not a step: it shrinks with the step.
        if dd > 0.05 {
            let tiny = (t.height_at(p[0], p[1]) - t.height_at(p[0] + 1e-4 * a.cos(), p[1] + 1e-4 * a.sin())).abs();
            println!("steep: {dd:.4} m over 1 cm at {p:?}, {tiny:.6} m over 0.1 mm");
            assert!(tiny < dd / 20.0, "a real step at {p:?}: {tiny}");
            steep = steep.max(dd);
            continue;
        }
        max = max.max(dd);
    }
    let ss = t.samples(1);
    for _ in 0..100_000 {
        let s = &ss[(rng.f() * (ss.len() - 1) as f64) as usize];
        let d = (rng.f() - 0.5) * 70.0;
        let a = rng.f() * std::f64::consts::TAU;
        let p = [s.p[0] + d * s.n[0], s.p[1] + d * s.n[1]];
        let q = [p[0] + 0.01 * a.cos(), p[1] + 0.01 * a.sin()];
        if designed_face(&t, p) || designed_face(&t, q) {
            continue;
        }
        max = max.max((t.height_at(p[0], p[1]) - t.height_at(q[0], q[1])).abs());
    }
    println!("random 1 cm pairs within 40 m of the roads: largest height difference {max:.4} m (steeper ground, checked to be no step: up to {steep:.4} m)");
    // As above: rock faces of up to ~400 % in the lidar terrain; steeper spots (up to about
    // 700 % since the lidar holes are filled from Copernicus) are checked to be slopes.
    assert!(max < 0.05, "{max}");
    assert!(steep < 0.10, "{steep}");
}

/// Near a vertical face by design: a bridge abutment or tunnel portal (any hit inside a
/// structure's range), a retaining wall (also one holding the road beside a tunnel
/// portal's approach), or an island kerb in a junction patch.
fn designed_face(t: &SceneTerrain, p: [f64; 2]) -> bool {
    t.hits(p[0], p[1]).into_iter().flatten().any(|h| h.gap != u16::MAX || ((h.lat.wall(h.d) || h.lat.held(h.d) > 0.0 || h.lat.wallw[(h.d >= 0.0) as usize] > 0.0) && h.d.abs() < h.lat.formation(h.d) + 3.0))
        || t.patch_sdf(p[0], p[1]).is_some_and(|(_, sdf)| sdf > 0.3)
}

#[test]
fn lookup_matches_brute_force() {
    let Some((scene, _)) = baked() else { return };
    let t = SceneTerrain::new(scene);
    let mut rng = Lcg(7);
    let mut checked = 0;
    for ri in 0..t.road_count() {
        let ss = t.samples(ri);
        for _ in 0..3000 {
            let i = (rng.f() * (ss.len() - 2) as f64) as usize;
            let s = &ss[i];
            let d = (rng.f() - 0.5) * 30.0;
            let p = [s.p[0] + d * s.n[0] + rng.f() - 0.5, s.p[1] + d * s.n[1] + rng.f() - 0.5];
            let Some(h) = t.locate(ri, p[0], p[1]) else { continue };
            if h.beyond > 0.0 {
                continue;
            }
            // Brute force: every quad whose parameterisation contains p (t in [0, 1]),
            // smallest |d|.
            let mut best: Option<(f64, f64)> = None;
            for k in 0..ss.len() - 1 {
                // Solve with a fine scan + Newton on t for this quad.
                let (a, b) = (&ss[k], &ss[k + 1]);
                let f = |tt: f64| {
                    let c = [a.p[0] + tt * (b.p[0] - a.p[0]), a.p[1] + tt * (b.p[1] - a.p[1])];
                    let n = [a.n[0] + tt * (b.n[0] - a.n[0]), a.n[1] + tt * (b.n[1] - a.n[1])];
                    let r = [p[0] - c[0], p[1] - c[1]];
                    // Residual: component of r along the tangent-ish direction (n rotated).
                    (r[0] * n[1] - r[1] * n[0], (r[0] * n[0] + r[1] * n[1]) / (n[0] * n[0] + n[1] * n[1]))
                };
                let (f0, _) = f(0.0);
                let (f1, _) = f(1.0);
                if f0 * f1 > 0.0 {
                    continue;
                }
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..60 {
                    let mid = 0.5 * (lo + hi);
                    if f(lo).0 * f(mid).0 <= 0.0 {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                let tt = 0.5 * (lo + hi);
                let dd = f(tt).1;
                let sv = a.s + tt * (b.s - a.s);
                if best.is_none_or(|bb| dd.abs() < bb.1.abs()) {
                    best = Some((sv, dd));
                }
            }
            let (bs, bd) = best.expect("brute force found no quad");
            assert!((bs - h.s).abs() < 1e-6 && (bd - h.d).abs() < 1e-6, "road {ri} at {p:?}: index ({}, {}) vs brute force ({bs}, {bd})", h.s, h.d);
            checked += 1;
        }
    }
    println!("lookup vs brute force: {checked} points agree to 1e-6 m");
    assert!(checked > 4000);
}

#[test]
fn precision_far_from_origin() {
    // f64 at 2 km: one ulp is ~4.5e-13 m; the height lookup is smooth to well under a
    // micrometre between points a micrometre apart.
    let Some((scene, _)) = baked() else { return };
    let t = SceneTerrain::new(scene);
    let ms = t.samples(0);
    let far = ms.iter().max_by(|a, b| a.p[0].hypot(a.p[1]).total_cmp(&b.p[0].hypot(b.p[1]))).unwrap();
    let r = far.p[0].hypot(far.p[1]);
    let h0 = t.height(far.p[0], far.p[1]);
    let h1 = t.height(far.p[0] + 1e-6, far.p[1]);
    println!("farthest centre-line point {r:.0} m from the origin; height change over 1 um: {:.2e} m", (h1 - h0).abs());
    assert!(r > 1300.0);
    assert!((h1 - h0).abs() < 1e-6);
}

#[test]
fn osm_extras_buildings_walls_cover_trees() {
    use m7_scene::format::{roof, wall};
    use m7_scene::Cover;
    let Some((scene, _)) = baked() else { return };
    let t = SceneTerrain::new(scene);
    // Buildings: on the ground, off the road formations, plausible heights and roofs.
    assert!(scene.buildings.len() >= 8, "{} buildings", scene.buildings.len());
    for b in &scene.buildings {
        assert!(m7_scene::bake::features::area_ccw(&b.pts) > 0.0, "footprint not counter-clockwise");
        assert!(b.foot <= b.floor && b.floor - b.foot < 8.0, "foot {} floor {}", b.foot, b.floor);
        assert!(b.height > 1.5 && b.height < 12.0, "height {}", b.height);
        assert!(b.roof <= roof::SHELTER);
        for p in &b.pts {
            assert!(t.formation_gap(p[0], p[1]) >= 0.5, "building corner {p:?} on a road formation");
            assert!(t.height(p[0], p[1]) >= b.foot - 0.05 && t.height(p[0], p[1]) <= b.floor + 0.05);
        }
    }
    assert!(scene.buildings.iter().any(|b| b.roof == roof::GABLE));
    assert!(scene.buildings.iter().any(|b| b.roof == roof::NONE), "the ruin");
    // The OSM wall: draped, points every 2 m or less, off the formations.
    let free: Vec<_> = scene.walls.iter().filter(|w| w.kind == wall::FREE).collect();
    assert!(!free.is_empty());
    for w in free {
        for (i, p) in w.pts.iter().enumerate() {
            assert!((w.foot[i] - t.height(p[0], p[1])).abs() < 0.01);
            assert!(w.top[i] > w.foot[i] + 1.0);
            assert!(t.formation_gap(p[0], p[1]) > 0.3);
        }
        assert!(w.pts.windows(2).all(|q| (q[0][0] - q[1][0]).hypot(q[0][1] - q[1][1]) <= 2.0 + 1e-9));
    }
    // Land cover from the OSM areas.
    let count = |c: Cover| (0..scene.cover.nz).flat_map(|k| (0..scene.cover.nx).map(move |i| (i, k))).filter(|&(i, k)| scene.cover.class(i, k) == Some(c)).count();
    assert!(count(Cover::Orchard) > 100 && count(Cover::Wetland) > 100, "orchard {} wetland {}", count(Cover::Orchard), count(Cover::Wetland));
    // Vegetation follows the cover and stays within budget: count, and triangles as the
    // game builds them (shrub / holm oak 32, umbrella pine 36, cypress 6, bush 10,
    // orchard 32, reeds 8).
    let n = scene.trees.len();
    let tris: usize = scene.trees.iter().map(|t| [32, 36, 6, 10, 32, 8][(t.kind as usize).min(5)]).sum();
    println!("trees: {n}, about {tris} triangles");
    assert!(n > 8000 && n < 20_000, "{n} trees");
    assert!(tris < 420_000, "{tris} tree triangles");
    for tr in &scene.trees {
        let c = scene.cover.at(tr.p[0] as f64, tr.p[2] as f64);
        match tr.kind {
            4 => assert_eq!(c, Cover::Orchard),
            5 => assert_eq!(c, Cover::Wetland),
            _ => assert!(c != Cover::Sand && c != Cover::Sea),
        }
        assert!(t.formation_gap(tr.p[0] as f64, tr.p[2] as f64) > 2.9);
    }
    assert!(scene.trees.iter().any(|t| t.kind == 4) && scene.trees.iter().any(|t| t.kind == 5));
}

#[test]
fn osm_extras_props_face_their_traffic() {
    use m7_scene::bake::features::{dir_of, faced_traffic};
    use m7_scene::format::prop;
    let Some((scene, _)) = baked() else { return };
    let t = SceneTerrain::new(scene);
    for p in &scene.props {
        assert!(t.formation_gap(p.p[0], p.p[2]) >= 0.2, "prop {p:?} on a formation");
        assert!((p.p[1] - t.height(p.p[0], p.p[2])).abs() < 0.01);
    }
    // Milestones 165 and 166 on the SS113, facing across it (towards its centre line).
    let ms: Vec<_> = scene.props.iter().filter(|p| p.kind == prop::MILESTONE).collect();
    assert!(ms.len() == 2 && ms.iter().any(|p| p.value == 165.0) && ms.iter().any(|p| p.value == 166.0), "{ms:?}");
    for p in &ms {
        let (_, d, _) = t.nearest_on(0, p.p[0], p.p[2]).unwrap();
        let f = dir_of(p.yaw);
        let q = [p.p[0] + 3.0 * f[0], p.p[2] + 3.0 * f[1]];
        let (_, d2, _) = t.nearest_on(0, q[0], q[1]).unwrap();
        assert!(d2.abs() < d.abs() - 2.0, "milestone at {:?} does not face the road", p.p);
    }
    // The stop sign at the junction: its traffic heads towards the main road, and it
    // stands on that traffic's right.
    let stop = scene.props.iter().find(|p| p.kind == prop::STOP && p.p[0].hypot(p.p[2]) < 80.0).expect("junction stop sign");
    let h = faced_traffic(stop);
    let gap0 = |x: f64, z: f64| t.nearest_on(0, x, z).unwrap().1.abs();
    let (x, z) = (stop.p[0], stop.p[2]);
    assert!(gap0(x + 10.0 * h[0], z + 10.0 * h[1]) < gap0(x - 10.0 * h[0], z - 10.0 * h[1]), "stop sign traffic not heading for the main road");
    // Right of the traffic: the junction road's centre is to the sign's left.
    let (s1, _, _) = t.nearest_on(1, x, z).unwrap();
    let (c, _, _) = t.road_point(1, s1, 0.0);
    let to_c = [c[0] - x, c[1] - z];
    let right = [-h[1], h[0]];
    assert!(to_c[0] * right[0] + to_c[1] * right[1] < 0.0, "stop sign not on its traffic's right");
}
