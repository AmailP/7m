//! The room a railway's bridges and portals leave to the roads under them (`tests/tusa.rs`,
//! `tests/paving.rs`).

use super::solids::{bridge_solids, portal_solids, wall_solids, Solid};
use m7_scene::format::flags;
use m7_scene::{Scene, SceneTerrain};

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

/// The rail-over-road crossings of a scene, and what stands in a road's clear zone there or by a
/// portal. `known`: crossings left low, by their places, the least headroom there [m], and why.
/// `shoulder`: how much of a road's verge its own walls leave free, and its pavement [m] (0: they leave
/// its paving free).
pub fn under_rails(scene: &Scene, t: &SceneTerrain, known: &[([f64; 2], f64, &str)], shoulder: f64) -> (usize, Vec<String>) {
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
        if walls && shoulder == 0.0 {
            return q.hw;
        }
        let sh = if walls { q.verge.min(shoulder) } else { 0.5 };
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
        let low = known.iter().find(|(q, _, _)| (q[0] - c[0]).hypot(q[1] - c[1]) < 30.0);
        let z = zone(ri, s);
        eprintln!(
            "  road {ri} ({}) s {s:.0} at ({:.0}, {:.0}): kind {} {:.0} m, skew {skew:.0} deg, clear zone {:.1} m, clear width {width:.1} m, least headroom over the zone {:.2} m (s {:.0}, d {:+.1}){}",
            scene.roads[ri].name, c[0], c[1], sc.kind, sc.pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2])).sum::<f64>(), z[0] + z[1], worst.0, worst.1, worst.2,
            low.map_or(String::new(), |l| format!(" [exception: {}]", l.2))
        );
        // (an exception still keeps every solid above the surface: no wall on the road)
        let need = low.map_or(MIN_HEADROOM, |l| l.1);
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
    (crossings.len(), bad)
}
