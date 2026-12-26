//! Stone setts on the `tusa-cefalu` scene: a point's place on the paving
//! (`SceneTerrain::sett_place`) and the height the tyres meet there, which is the fans' own
//! (`m7_scene::setts`). Reads the baked `tusa-cefalu.m7scene` in `$M7_SCENES` or
//! `assets/scenes`; without it the checks print a note and pass.

use m7_scene::format::surf;
use m7_scene::terrain::STONE_GD0;
use m7_scene::{setts, world, Scene, SceneTerrain, Surface};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

fn scene() -> Option<&'static (Scene, SceneTerrain)> {
    static S: OnceLock<Option<(Scene, SceneTerrain)>> = OnceLock::new();
    S.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let path = std::env::var_os("M7_SCENES").filter(|v| !v.is_empty()).map_or_else(|| root.join("assets/scenes"), PathBuf::from).join("tusa-cefalu.m7scene");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("{} not found: the setts' checks on the scene are skipped", path.display());
            return None;
        };
        let scene = Scene::from_bytes(&bytes).expect("read scene");
        let t = SceneTerrain::new(&scene);
        Some((scene, t))
    })
    .as_ref()
}

/// The roughness scale is the terrain's own switch: the checks that turn it take turns.
static ROUGHNESS: Mutex<()> = Mutex::new(());

struct Lcg(u64);
impl Lcg {
    fn f(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Runs of stone along the scene's roads: (road, first sample, last sample).
fn stone_runs(t: &SceneTerrain) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::new();
    for r in 0..t.road_count() {
        let ss = t.samples(r);
        let mut i = 0;
        while i < ss.len() {
            if ss[i].surf != surf::STONE {
                i += 1;
                continue;
            }
            let a = i;
            while i + 1 < ss.len() && ss[i + 1].surf == surf::STONE {
                i += 1;
            }
            out.push((r, a, i));
            i += 1;
        }
    }
    out
}

/// Points felt as stone: on streets, in junctions and on squares paved in setts, with what
/// each is (0 a street's own formation, 1 a junction piece of a street, 2 a square).
fn stone_points(scene: &Scene, t: &SceneTerrain, n: usize) -> Vec<([f64; 2], u8)> {
    let mut rng = Lcg(0x5E77_5);
    let runs = stone_runs(t);
    let squares: Vec<&m7_scene::format::Paint> = scene.paint.iter().filter(|q| q.kind == m7_scene::format::paint::SETTS && q.pts.len() >= 3).collect();
    let mut out = Vec::new();
    let mut tries = 0;
    while out.len() < n && tries < n * 400 {
        tries += 1;
        let p = if tries % 3 == 2 && !squares.is_empty() {
            let q = squares[(rng.f() * squares.len() as f64) as usize];
            let (a, b) = (q.pts[(rng.f() * q.pts.len() as f64) as usize], q.pts[(rng.f() * q.pts.len() as f64) as usize]);
            let c = q.pts[0];
            let (u, v) = (rng.f() * 0.5, rng.f() * 0.5);
            [c[0] + u * (a[0] - c[0]) + v * (b[0] - c[0]), c[1] + u * (a[1] - c[1]) + v * (b[1] - c[1])]
        } else {
            let (r, a, b) = runs[(rng.f() * runs.len() as f64) as usize];
            let s = &t.samples(r)[a + (rng.f() * (b - a + 1) as f64) as usize];
            let d = (rng.f() * 2.0 - 1.0) * (s.hw[0].min(s.hw[1]) + 3.0);
            let along = rng.f() - 0.5;
            [s.p[0] + d * s.n[0] + along * s.n[1], s.p[1] + d * s.n[1] - along * s.n[0]]
        };
        let (sf, hit) = t.surface(p[0], p[1]);
        if sf != Surface::Stone {
            continue;
        }
        let kind = match hit {
            Some(h) if h.lat.surf == surf::STONE && h.d.abs() <= h.lat.asphalt(h.d) && t.owner_road(p[0], p[1]) == Some(h.road) && t.patch_sdf(p[0], p[1]).is_none() => 0,
            Some(h) if h.lat.surf == surf::STONE => 1,
            _ => 2,
        };
        out.push((p, kind));
    }
    out
}

#[test]
fn sett_place_is_the_streets_own_or_the_squares() {
    let Some((scene, t)) = scene() else { return };
    let pts = stone_points(scene, t, 3000);
    let mut count = [0usize; 3];
    for &(p, kind) in &pts {
        count[kind as usize] += 1;
        let place = t.sett_place(p[0], p[1], f64::INFINITY).expect("stone has a place on the setts");
        let (street, same) = t.sett_lay(p[0], p[1], f64::INFINITY).unwrap();
        assert_eq!(place, same);
        match kind {
            2 => {
                assert_eq!(street, None);
                assert_eq!(place, [p[0], -p[1]], "a square's fans run north, in the scene's metres");
            }
            _ => {
                let h = t.surface(p[0], p[1]).1.unwrap();
                assert_eq!(street, Some(h.road));
                assert_eq!(place, [h.d, h.s], "a street's setts lie by its centre line and its stations");
                assert_eq!(t.sett_place_on(h.road, p[0], p[1], h.s), place);
            }
        }
    }
    println!("stone points: {} on streets, {} in junctions, {} on squares", count[0], count[1], count[2]);
    assert!(count[0] > 100 && count[1] > 500 && count[2] > 500, "{count:?}");
    // Off the stone: none.
    let mut off = 0;
    for r in 0..t.road_count() {
        for s in t.samples(r).iter().step_by(97) {
            if t.surface(s.p[0], s.p[1]).0 != Surface::Stone {
                assert_eq!(t.sett_place(s.p[0], s.p[1], f64::INFINITY), None);
                off += 1;
            }
        }
    }
    assert!(off > 100);
}

/// A stone's place is the same in a piece of the scene (a scene brick's content) as in the
/// whole: the same stations along the same road.
#[test]
fn sett_place_same_on_the_piece_and_the_whole() {
    let Some((scene, t)) = scene() else { return };
    let bytes_sum = 0u64;
    let keys = world::road_keys(scene);
    let pts = stone_points(scene, t, 3000);
    let _turn = ROUGHNESS.lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = 0;
    let mut pieces = 0;
    let (mut worst, mut cores) = (0.0f64, 0usize);
    for cell in world::tile_cells(scene) {
        let mut part = world::cut(scene, cell, "tusa-cefalu", bytes_sum);
        if !part.roads.iter().any(|r| r.samples.iter().any(|s| s.surf == surf::STONE)) {
            continue;
        }
        world::keyed_pieces(&mut part, &keys);
        let back = Scene::from_bytes(&part.to_bytes()).unwrap();
        let tt = SceneTerrain::new(&back);
        let frame = world::s2frame(&back).expect("a piece of the world");
        pieces += 1;
        for &(p, kind) in &pts {
            if frame.cell(p[0], p[1], cell.level) != cell {
                continue;
            }
            let (a, b) = (t.sett_place(p[0], p[1], f64::INFINITY).unwrap(), tt.sett_place(p[0], p[1], f64::INFINITY).expect("stone in the piece too"));
            assert!((a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9, "at {p:?}: {a:?} in the whole, {b:?} in the piece");
            seen += 1;
            // The relief a tyre's contact ray reads there (its height with the roughness
            // less the height without): the same in the piece, to 0.1 mm.
            let relief = |t: &SceneTerrain| {
                let y = t.height_at_bare(p[0], p[1]) + 0.3;
                t.set_roughness(1.0);
                let rough = t.level_height_bare(p[0], p[1], y);
                t.set_roughness(0.0);
                let smooth = t.level_height_bare(p[0], p[1], y);
                t.set_roughness(1.0);
                rough - smooth
            };
            let (ra, rb) = (relief(t), relief(&tt));
            assert!((ra - rb).abs() < 1e-4, "at {p:?} (kind {kind}): relief {:.3} mm in the whole, {:.3} mm in the piece", ra * 1e3, rb * 1e3);
            worst = worst.max((ra - rb).abs());
            // (a junction's core, in the whole and in the piece: where the tyres read the
            // raster cell's own place)
            let core = |t: &SceneTerrain| {
                t.patch_sdf(p[0], p[1]).is_some_and(|(pi, _)| {
                    let q = t.patches().nth(pi).unwrap();
                    q.inset(p[0], p[1]) >= q.blend
                })
            };
            cores += (kind == 1 && core(t) && core(&tt)) as usize;
        }
        if seen >= 400 && pieces >= 3 {
            break;
        }
    }
    println!("{seen} stone points compared in {pieces} pieces ({cores} in junctions' cores): the relief within {:.4} mm", worst * 1e3);
    assert!(seen >= 200 && cores >= 50, "{seen} points, {cores} in junctions' cores");
}

/// Review focus 1: past a street's end its fans go straight on, with stones of the stated
/// size (a metre of ground is a metre of paving, along and across).
#[test]
fn past_a_streets_end_goes_straight_on() {
    let Some((_, t)) = scene() else { return };
    let mut ends = 0;
    for (r, a, b) in stone_runs(t) {
        let ss = t.samples(r);
        for (i, sign) in [(0usize, -1.0), (ss.len() - 1, 1.0)] {
            if i < a || i > b || b - a < 12 {
                continue;
            }
            let e = &ss[i];
            let tng = [e.n[1], -e.n[0]];
            let at = |k: f64, d: f64| [e.p[0] + sign * k * tng[0] + d * e.n[0], e.p[1] + sign * k * tng[1] + d * e.n[1]];
            for d in [-1.0, 0.0, 1.0] {
                let mut last = None::<[f64; 2]>;
                for k in 0..=10 {
                    let p = at(k as f64 * 0.5, d);
                    let place = t.sett_place_on(r, p[0], p[1], e.s);
                    assert!((place[0] - d).abs() < 0.02, "road {r} end {i}: across {} for {d}", place[0]);
                    assert!((place[1] - (e.s + sign * k as f64 * 0.5)).abs() < 0.02, "road {r} end {i}: along {} at {k}", place[1]);
                    if let Some(l) = last {
                        assert!(((place[1] - l[1]).abs() - 0.5).abs() < 0.002, "road {r}: {} m of paving in 0.5 m", (place[1] - l[1]).abs());
                    }
                    last = Some(place);
                }
            }
            // (and it joins the street's own: a metre before the end, on the street)
            let p = at(-1.0, 0.3);
            let on = t.sett_place_on(r, p[0], p[1], e.s);
            assert!((on[1] - (e.s - sign)).abs() < 0.05 && (on[0] - 0.3).abs() < 0.05, "road {r} end {i}: {on:?}");
            ends += 1;
        }
    }
    println!("{ends} stone streets' ends");
    assert!(ends >= 10, "{ends}");
}

/// Review focus 2: a street that comes near itself (or passes a junction twice): a point
/// asked for near one station takes that pass, the section there carried straight on, not
/// the other pass the terrain would find first.
#[test]
fn a_street_near_itself() {
    let Some((_, t)) = scene() else { return };
    let mut seen = 0;
    for (r, a, b) in stone_runs(t) {
        if b - a < 60 {
            continue;
        }
        let ss = t.samples(r);
        let (i, j) = (a + 10, a + 40);
        let (p, far) = (&ss[i], &ss[j]);
        let q = [p.p[0] + 0.4 * p.n[0], p.p[1] + 0.4 * p.n[1]];
        // Near its own station: the street's own place.
        let own = t.sett_place_on(r, q[0], q[1], p.s);
        assert!((own[0] - 0.4).abs() < 0.02 && (own[1] - p.s).abs() < 0.02, "{own:?}");
        // Asked for near another station of the same street: that section's straight frame.
        let tng = [far.n[1], -far.n[0]];
        let rel = [q[0] - far.p[0], q[1] - far.p[1]];
        let want = [rel[0] * far.n[0] + rel[1] * far.n[1], far.s + rel[0] * tng[0] + rel[1] * tng[1]];
        let got = t.sett_place_on(r, q[0], q[1], far.s);
        assert!((got[0] - want[0]).abs() < 0.05 && (got[1] - want[1]).abs() < 0.05, "road {r}: {got:?}, the section's frame {want:?}");
        seen += 1;
    }
    assert!(seen >= 5, "{seen}");
}

/// The height the tyres meet on stone is the fans': the terrain's height with its roughness
/// less the height without is the street's waves (class C) plus `setts::felt` at the
/// point's place, on streets, in junctions and on squares.
#[test]
fn stone_height_is_the_fans() {
    let Some((scene, t)) = scene() else { return };
    let _turn = ROUGHNESS.lock().unwrap_or_else(|e| e.into_inner());
    let pts = stone_points(scene, t, 3000);
    let k = (STONE_GD0 / scene.rough.gd0).sqrt();
    let (mut seen, mut worst) = ([0usize; 3], 0.0f64);
    let mut spread = [0.0f64; 2];
    for &(p, kind) in &pts {
        // (the middle of a street, a junction's core, a square's inside: where the surface
        // is one thing, not the eased edge between two)
        let h = t.surface(p[0], p[1]).1;
        let inside = match kind {
            0 => h.is_some_and(|h| h.d.abs() < h.lat.asphalt(h.d) - 0.5),
            _ => t.patch_sdf(p[0], p[1]).is_some_and(|(pi, _)| {
                let q = t.patches().nth(pi).unwrap();
                q.inset(p[0], p[1]) >= q.blend
            }),
        };
        // (nor where the setts are eased into other paving)
        if !inside || t.sett_share(p[0], p[1]) < 1.0 {
            continue;
        }
        t.set_roughness(1.0);
        let rough = t.height_at_bare(p[0], p[1]);
        t.set_roughness(0.0);
        let smooth = t.height_at_bare(p[0], p[1]);
        t.set_roughness(1.0);
        let place = t.sett_place(p[0], p[1], f64::INFINITY).unwrap();
        let waves = match kind {
            0 => {
                let h = h.unwrap();
                t.roughness().waves(h.road, h.s, h.d, p[0], p[1])
            }
            _ => t.roughness().texture(p[0], p[1]),
        };
        let felt = setts::felt(place[0], place[1]);
        let err = (rough - smooth) - (k * waves + felt);
        assert!(err.abs() < 1e-4, "at {p:?} (kind {kind}): the height's roughness {:.2} mm, waves {:.2} mm and setts {:.2} mm", (rough - smooth) * 1e3, k * waves * 1e3, felt * 1e3);
        worst = worst.max(err.abs());
        spread = [spread[0].min(felt), spread[1].max(felt)];
        seen[kind as usize] += 1;
    }
    println!("{seen:?} points (street, junction, square): within {:.4} mm; setts from {:.2} to {:.2} mm", worst * 1e3, spread[0] * 1e3, spread[1] * 1e3);
    assert!(seen[0] > 50 && seen[1] > 500 && seen[2] > 500, "{seen:?}");
    assert!(spread[1] - spread[0] > 0.004);
    // (in a junction's core the place is the raster cell's own; `terrain::place_cell_tests`
    // holds every such cell of the scene to the street's place and counts them)
}

/// A stone street's long waves are ISO 8608 class C (`STONE_GD0`), and the rows of stones
/// show as a line at one over the pitch. The long waves are a street's own, between its
/// junctions (a junction's surface is the baked one with the short waves alone): the
/// stretches of 20 m and more outside every junction are measured.
#[test]
fn stone_spectrum_class_c() {
    let Some((_, t)) = scene() else { return };
    let _turn = ROUGHNESS.lock().unwrap_or_else(|e| e.into_inner());
    let dx = 0.01;
    let (mut ratio_sum, mut ratio_n) = (0.0, 0usize);
    let (mut line, mut beside) = (0.0, 0.0);
    let (mut used, mut metres) = (0, 0.0);
    for (r, a, b) in stone_runs(t) {
        let ss = t.samples(r);
        // The run's stretches outside junctions.
        let mut i = a;
        while i <= b {
            if t.patch_sdf(ss[i].p[0], ss[i].p[1]).is_some() {
                i += 1;
                continue;
            }
            let i0 = i;
            while i < b && t.patch_sdf(ss[i + 1].p[0], ss[i + 1].p[1]).is_none() {
                i += 1;
            }
            let (s0, s1) = (ss[i0].s + 0.5, ss[i].s - 0.5);
            i += 1;
            let n = ((s1 - s0) / dx).max(0.0) as usize;
            if n < 2000 {
                continue;
            }
            used += 1;
            metres += n as f64 * dx;
            let prof: Vec<f64> = (0..n)
                .map(|k| {
                    let (p, _, _) = t.road_point(r, s0 + k as f64 * dx, 0.9);
                    t.set_roughness(1.0);
                    let rough = t.height_at_bare(p[0], p[1]);
                    t.set_roughness(0.0);
                    let smooth = t.height_at_bare(p[0], p[1]);
                    rough - smooth
                })
                .collect();
            t.set_roughness(1.0);
            let mean = prof.iter().sum::<f64>() / n as f64;
            // One-sided displacement PSD at spatial frequency f [cycles/m], Hann-windowed.
            let psd = |f: f64| {
                let (mut re, mut im, mut w2) = (0.0, 0.0, 0.0);
                for (k, h) in prof.iter().enumerate() {
                    let w = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n as f64).cos();
                    let ph = std::f64::consts::TAU * f * k as f64 * dx;
                    re += w * (h - mean) * ph.cos();
                    im -= w * (h - mean) * ph.sin();
                    w2 += w * w;
                }
                2.0 * dx * (re * re + im * im) / w2
            };
            let len = n as f64 * dx;
            let mut f = 2.0 / len;
            while f <= 0.2 {
                ratio_sum += psd(f) * (f / 0.1) * (f / 0.1) / STONE_GD0;
                ratio_n += 1;
                f += 1.0 / len;
            }
            // (d is not constant along a bend: the line is looked for within 2 % of 10 /m)
            let peak = |c: f64| (0..41).map(|i| psd(c * (0.98 + 0.001 * i as f64))).fold(0.0, f64::max);
            line += peak(1.0 / setts::PITCH);
            beside += peak(7.0).max(peak(13.0));
        }
    }
    let gd = ratio_sum / ratio_n.max(1) as f64 * STONE_GD0;
    println!("{used} stretches, {metres:.0} m, {ratio_n} frequencies: Gd(n0) {:.0}e-6 m^3; the rows' line {:.1} times its neighbours", gd * 1e6, line / beside);
    assert!(used >= 3 && ratio_n >= 30);
    assert!(gd > 128e-6 && gd < 512e-6, "Gd(n0) {gd}: not class C");
    assert!(line > 10.0 * beside, "no line at 10 cycles/m: {line} against {beside}");
}

/// Where a road turns from stone to asphalt, between junctions or in one, the tyres meet
/// no lip: along the wheel track
/// the roughness (the waves and the setts) changes by no more than the setts' own steps
/// from one centimetre to the next.
#[test]
fn stone_meets_asphalt_without_a_lip() {
    let Some((_, t)) = scene() else { return };
    let _turn = ROUGHNESS.lock().unwrap_or_else(|e| e.into_inner());
    let (mut seen, mut worst) = ([0usize; 2], (0.0f64, 0usize, 0.0f64));
    for (r, a, b) in stone_runs(t) {
        let ss = t.samples(r);
        for (i, j) in [(a.wrapping_sub(1), a), (b, b + 1)] {
            if i >= ss.len() || j >= ss.len() || ss[if i == b { j } else { i }].surf != surf::ASPHALT {
                continue;
            }
            let (s0, s1) = (ss[i].s - 1.0, ss[j].s + 1.0);
            let n = ((s1 - s0) / 0.01) as usize;
            let rough = |k: usize| {
                let (p, _, _) = t.road_point(r, s0 + 0.01 * k as f64, 0.9);
                t.set_roughness(1.0);
                let h = t.height_at_bare(p[0], p[1]);
                t.set_roughness(0.0);
                let h0 = t.height_at_bare(p[0], p[1]);
                (h - h0, t.patch_sdf(p[0], p[1]).is_some())
            };
            let prof: Vec<(f64, bool)> = (0..=n).map(rough).collect();
            t.set_roughness(1.0);
            seen[prof.iter().any(|q| q.1) as usize] += 1;
            for k in 0..n {
                let step = (prof[k + 1].0 - prof[k].0).abs();
                if step > worst.0 {
                    worst = (step, r, s0 + 0.01 * k as f64);
                }
            }
        }
    }
    println!("{} changes between stone and asphalt outside junctions and {} in them; the largest step in 1 cm: {:.2} mm (road {} at s {:.2})", seen[0], seen[1], worst.0 * 1e3, worst.1, worst.2);
    assert!(seen[0] >= 1 && seen[1] >= 5, "{seen:?}");
    // In the junctions, off the streets' own lines: from points on their setts 3 m east,
    // west, north and south, every centimetre where one side at least is asphalt.
    let Some((scene, _)) = scene() else { return };
    let (mut crossed, mut lip) = (0, (0.0f64, [0.0f64; 2]));
    for &(p, _) in stone_points(scene, t, 3000).iter().filter(|q| q.1 == 1).step_by(5) {
        for dir in [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
            let at = |k: usize| [p[0] + 0.01 * k as f64 * dir[0], p[1] + 0.01 * k as f64 * dir[1]];
            let line: Vec<(f64, u8)> = (0..=300)
                .map(|k| {
                    let q = at(k);
                    t.set_roughness(1.0);
                    let h = t.height_at_bare(q[0], q[1]);
                    t.set_roughness(0.0);
                    let h0 = t.height_at_bare(q[0], q[1]);
                    use m7_scene::terrain::Surface;
                    (h - h0, match t.surface(q[0], q[1]).0 {
                        Surface::Stone => 1,
                        Surface::Asphalt | Surface::Paint => 2,
                        _ => 0,
                    })
                })
                .collect();
            // (asphalt at least a raster cell of the junction wide, 0.5 m: a pocket
            // smaller than a cell between the setts keeps its edge)
            let mut wide = vec![false; 301];
            let mut k = 0;
            while k <= 300 {
                let a = k;
                while k <= 300 && line[k].1 == 2 {
                    k += 1;
                }
                if k - a >= 50 {
                    wide[a..k].fill(true);
                }
                k += 1;
            }
            for k in 0..300 {
                if line[k].1 != line[k + 1].1 && (wide[k] || wide[k + 1]) {
                    crossed += 1;
                }
                if (wide[k] || wide[k + 1]) && (line[k + 1].0 - line[k].0).abs() > lip.0 {
                    lip = ((line[k + 1].0 - line[k].0).abs(), at(k));
                }
            }
        }
    }
    t.set_roughness(1.0);
    println!("{crossed} crossings of the setts' edge in junctions; the largest step in 1 cm there: {:.2} mm at {:?}", lip.0 * 1e3, lip.1);
    assert!(crossed >= 50, "{crossed}");
    assert!(lip.0 < 0.0025, "a lip of {:.1} mm at {:?}", lip.0 * 1e3, lip.1);
    assert!(worst.0 < 0.0025, "a lip of {:.1} mm on road {} at s {:.2}", worst.0 * 1e3, worst.1, worst.2);
}

/// What a tyre's contact ray costs in a junction's core, on setts and on asphalt, with and
/// without the roughness (a measurement, printed; run alone on a quiet machine).
#[test]
#[ignore]
fn a_tyre_reading_on_setts_costs() {
    let Some((scene, t)) = scene() else { return };
    let _turn = ROUGHNESS.lock().unwrap_or_else(|e| e.into_inner());
    let core = |p: [f64; 2]| {
        t.patch_sdf(p[0], p[1]).is_some_and(|(pi, sdf)| {
            let q = t.patches().nth(pi).unwrap();
            sdf < -0.5 && q.inset(p[0], p[1]) >= q.blend
        })
    };
    let stone: Vec<[f64; 2]> = stone_points(scene, t, 6000).into_iter().filter(|&(p, kind)| kind == 1 && core(p) && t.sett_share(p[0], p[1]) >= 1.0).map(|(p, _)| p).collect();
    let mut rng = Lcg(0xA5F);
    let mut asphalt = Vec::new();
    for q in t.patches() {
        for _ in 0..40 {
            let p = [q.x0 + rng.f() * q.cell * (q.nx - 1) as f64, q.z0 + rng.f() * q.cell * (q.nz - 1) as f64];
            if asphalt.len() < stone.len() && core(p) && t.surface(p[0], p[1]).0 == Surface::Asphalt && t.sett_share(p[0], p[1]) == 0.0 {
                asphalt.push(p);
            }
        }
    }
    assert!(stone.len() > 500 && asphalt.len() > 300, "{} stone, {} asphalt", stone.len(), asphalt.len());
    // (a wheel rolling 1 m east from each of 150 points in steps of 1 cm: 16 rays on its
    // contact patch, 0.2 m by 0.15 m, at each step)
    let rays = |pts: &[[f64; 2]]| -> Vec<[f64; 2]> {
        let roll = pts.iter().take(150).flat_map(|p| (0..100).map(move |k| [p[0] + k as f64 * 0.01, p[1]]));
        roll.flat_map(|p| (0..16).map(move |i| [p[0] + (i % 4) as f64 * 0.066 - 0.1, p[1] + (i / 4) as f64 * 0.05 - 0.075])).filter(|&q| core(q)).collect()
    };
    let (stone, asphalt) = (rays(&stone), rays(&asphalt));
    // (the least of nine rounds: the machine's other work only ever adds)
    let cost = |pts: &[[f64; 2]], rough: f64| {
        t.set_roughness(rough);
        let ys: Vec<f64> = pts.iter().map(|p| t.height_at_bare(p[0], p[1]) + 0.3).collect();
        let mut best = f64::MAX;
        let mut sum = 0.0;
        for _ in 0..9 {
            let t0 = std::time::Instant::now();
            for _ in 0..2 {
                for (p, y) in pts.iter().zip(&ys) {
                    sum += t.level_height_bare(p[0], p[1], *y);
                }
            }
            best = best.min(t0.elapsed().as_secs_f64() / (2 * pts.len()) as f64);
        }
        std::hint::black_box(sum);
        best * 1e9
    };
    let (s1, s0, a1, a0) = (cost(&stone, 1.0), cost(&stone, 0.0), cost(&asphalt, 1.0), cost(&asphalt, 0.0));
    t.set_roughness(1.0);
    println!("a reading in a junction's core [ns]: setts {s1:.1} (smooth {s0:.1}), asphalt {a1:.1} (smooth {a0:.1}); the fans cost {:.1}", (s1 - s0) - (a1 - a0));
    println!("cells (placed by their own places or section, located): {:?}", t.sett_cells());
}
