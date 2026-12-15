//! Roads under railway decks: the abutments and wing walls along the road's edges (their
//! faces parallel to the road, a skewed bridge a parallelogram in plan), the ground held
//! behind them, the deck run on over both abutments, and the clear zone kept free (the
//! asphalt and a 0.5 m shoulder each side, or the kerbed pavement).

use super::line::{self, P2};
use super::railway::{self, On, Sample};
use crate::format::{flags, scenery, Scene, Wall};
use crate::terrain::SceneTerrain;

/// Least shoulder beside the asphalt kept clear under a deck [m].
pub const SHOULDER: f64 = 0.5;
/// Headroom wanted over a road's clear zone under a railway deck [m].
pub const HEADROOM: f64 = 4.2;
/// The abutment wall's centre stands this far past the formation edge (its face 0.05 m
/// past it) [m]; its thickness.
const WALL_OFF: f64 = 0.35;
const WALL_THICK: f64 = 0.6;

/// Abutment and wing walls of one deck along the roads under it, the direction away from
/// the road per wall point (its bank), and the road samples whose cut faces they hold.
#[derive(Default)]
pub struct Abutments {
    pub walls: Vec<Wall>,
    pub banks: Vec<Vec<P2>>,
    pub flags: Vec<(usize, usize, u8)>,
}

/// The walls on each side of the roads `roads` (where `keep(road, sample)`) under a deck:
/// `deck_at(p)` is the plan distance from the deck's centre line and its top (formation)
/// level there; the deck is `half` wide either side and its underside `depth` under the
/// top. Under the deck (the wall's own point within the deck's width) the wall rises from
/// the road's edge level to the underside; on along the road, as wing walls, while the
/// ground beside the road stands 1 m or more above its edge (up to 12 m), its top falling
/// at most 1:1 from the underside.
pub fn abutment_walls(scene: &Scene, t: &SceneTerrain, roads: &[usize], keep: &dyn Fn(usize, usize) -> bool, deck_at: &dyn Fn(P2) -> (f64, f64), half: f64, depth: f64) -> Abutments {
    let mut out = Abutments::default();
    for &ri in roads {
        let ss = &scene.roads[ri].samples;
        let n = ss.len();
        for (k, side) in [(0usize, -1.0f64), (1, 1.0)] {
            let frame = |i: usize| {
                let q = &ss[i];
                let e = q.hw[k] + q.verge.max(q.kerb[k]);
                let edge_y = t.design_y(ri, q.s, side * e);
                let at = [q.p[0] + side * (e + WALL_OFF) * q.n[0], q.p[1] + side * (e + WALL_OFF) * q.n[1]];
                // (The ground just behind the wall: its top there, no fin standing proud of
                // the bank, which rises on behind it.)
                let g = scene.grid.sample(q.p[0] + side * (e + 1.0) * q.n[0], q.p[1] + side * (e + 1.0) * q.n[1]);
                (at, edge_y, g)
            };
            let mut top: Vec<Option<f64>> = (0..n)
                .map(|i| {
                    if ss[i].flags & flags::CLOSED != 0 || !keep(ri, i) {
                        return None;
                    }
                    let (at, edge_y, _) = frame(i);
                    let (d, y) = deck_at(at);
                    (d <= half + 0.3).then_some(y - depth).filter(|&y| y > edge_y + 1.0)
                })
                .collect();
            let under: Vec<usize> = (0..n).filter(|&i| top[i].is_some()).collect();
            for &i in &under {
                let cap = top[i].unwrap_or(0.0);
                for dir in [-1i64, 1] {
                    for step in 1..=12i64 {
                        let q = i as i64 + dir * step;
                        if q < 0 || q >= n as i64 || top[q as usize].is_some() {
                            break;
                        }
                        let q = q as usize;
                        let (_, edge_y, g) = frame(q);
                        if ss[q].flags & flags::CLOSED != 0 || g - edge_y < 1.0 {
                            break;
                        }
                        top[q] = Some((g + 0.3).min(cap));
                    }
                }
            }
            // (The top falls at most 1:1 along the wall: no sudden drop from the deck's
            // underside to a wing wall's, which read as an arch seen end on.)
            for pass in 0..2 {
                let order: Vec<usize> = if pass == 0 { (1..n).collect() } else { (0..n - 1).rev().collect() };
                for i in order {
                    let j = if pass == 0 { i - 1 } else { i + 1 };
                    if let (Some(a), Some(b)) = (top[i], top[j]) {
                        let ds = (ss[i].s - ss[j].s).abs();
                        if a < b - ds {
                            top[i] = Some(b - ds);
                        }
                    }
                }
            }
            let mut run: (Vec<P2>, Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new(), Vec::new());
            let mut bank: Vec<P2> = Vec::new();
            for i in 0..=n {
                if let Some(y) = top.get(i).copied().flatten() {
                    let (at, edge_y, _) = frame(i);
                    bank.push([side * ss[i].n[0], side * ss[i].n[1]]);
                    run.0.push(at);
                    run.1.push(edge_y - 0.3);
                    run.2.push(y);
                    out.flags.push((ri, i, if k == 0 { flags::WALL_LEFT } else { flags::WALL_RIGHT }));
                } else if !run.0.is_empty() {
                    let r = std::mem::take(&mut run);
                    let bk = std::mem::take(&mut bank);
                    if r.0.len() >= 2 {
                        out.walls.push(Wall { pts: r.0, foot: r.1, top: r.2, thick: WALL_THICK, kind: crate::format::wall::RAIL });
                        out.banks.push(bk);
                    }
                }
            }
        }
    }
    out
}

/// Behind abutments and wing walls (`banks`: per wall point the direction away from the
/// road) the bank rises from the wall's top at 1:1 (no cliff of lidar ground standing over
/// a low wing wall); in front of that it is held flush with the wall's top (no wall
/// standing free, its back face seen over its low end) and falls 1:1 away from it.
/// Only nodes where `keep` holds. Returns the nodes cut (count, most) and raised.
pub fn bank_behind(grid: &mut crate::format::Grid, walls: &[Wall], banks: &[Vec<P2>], keep: &dyn Fn(P2) -> bool) -> ((usize, f64), (usize, f64)) {
    let mut cut = (0usize, 0.0f64);
    let mut fill = (0usize, 0.0f64);
    for (w, bk) in walls.iter().zip(banks) {
        let bb = wall_box(w);
        let g = &mut *grid;
        let (i0, i1) = (((bb[0] - 6.0 - g.x0) / g.cell).floor().max(0.0) as usize, (((bb[1] + 6.0 - g.x0) / g.cell).ceil().max(0.0) as usize).min(g.nx - 1));
        let (k0, k1) = (((bb[2] - 6.0 - g.z0) / g.cell).floor().max(0.0) as usize, (((bb[3] + 6.0 - g.z0) / g.cell).ceil().max(0.0) as usize).min(g.nz - 1));
        for k in k0..=k1 {
            for i in i0..=i1 {
                if !keep(g.pos(i, k)) {
                    continue;
                }
                let old = g.node(i, k);
                if let Some(y) = banked(w, bk, g.pos(i, k), old, &mut cut, &mut fill) {
                    g.fine.set(i, k, y as f32);
                }
            }
        }
    }
    (cut, fill)
}

/// `bank_behind` on the junction patches' surfaces off their paving (a patch's own
/// surface, not the grid, is the ground drawn within it: a street junction beside a
/// railway bridge kept the trench behind a wing wall its baked surface had there).
pub fn bank_patches(patches: &mut [crate::format::Patch], grid: &crate::format::Grid, walls: &[Wall], banks: &[Vec<P2>], keep: &dyn Fn(P2) -> bool) -> ((usize, f64), (usize, f64)) {
    let mut cut = (0usize, 0.0f64);
    let mut fill = (0usize, 0.0f64);
    for (w, bk) in walls.iter().zip(banks) {
        let bb = wall_box(w);
        for pt in patches.iter_mut() {
            let (x1, z1) = (pt.x0 + pt.cell * (pt.nx - 1) as f64, pt.z0 + pt.cell * (pt.nz - 1) as f64);
            if pt.x0 > bb[1] + 6.0 || x1 < bb[0] - 6.0 || pt.z0 > bb[3] + 6.0 || z1 < bb[2] - 6.0 {
                continue;
            }
            for k in 0..pt.nz {
                for i in 0..pt.nx {
                    let j = k * pt.nx + i;
                    // (off the paving only: the street's own surface stays)
                    if pt.sdf[j] < 0.3 {
                        continue;
                    }
                    let p = [pt.x0 + pt.cell * i as f64, pt.z0 + pt.cell * k as f64];
                    if !keep(p) {
                        continue;
                    }
                    // (abreast of the wall only, not off past its ends: there the street's
                    // own verge and bank go on)
                    let Some(top) = behind(w, bk, p) else {
                        continue;
                    };
                    if let Some(y) = banked(w, bk, p, pt.h[j] as f64, &mut cut, &mut fill) {
                        pt.h[j] = y as f32;
                    }
                    // (behind the wall, no lower than the banked ground beside the patch:
                    // the bank falling away from the wall's top only to the ground's level)
                    // (never over the wall's top less 0.3 m: under a deck, its underside)
                    let g = grid.sample(p[0], p[1]).min(top - 0.3);
                    if g > pt.h[j] as f64 + 0.01 {
                        fill = (fill.0 + 1, fill.1.max(g - pt.h[j] as f64));
                        pt.h[j] = g as f32;
                    }
                }
            }
        }
    }
    (cut, fill)
}

/// The wall's top abreast of `p` if `p` lies behind wall `w` (`bk` its bank directions),
/// within 6 m of it and abreast of it (its nearest point not one of the wall's ends).
fn behind(w: &Wall, bk: &[P2], p: P2) -> Option<f64> {
    let (mut best, mut off, mut end, mut top) = (f64::INFINITY, 0.0, false, 0.0);
    let last = w.pts.len() - 2;
    for j in 0..w.pts.len() - 1 {
        let (a, b) = (w.pts[j], w.pts[j + 1]);
        let dd = [b[0] - a[0], b[1] - a[1]];
        let l2 = (dd[0] * dd[0] + dd[1] * dd[1]).max(1e-12);
        let u = (((p[0] - a[0]) * dd[0] + (p[1] - a[1]) * dd[1]) / l2).clamp(0.0, 1.0);
        let dist = (p[0] - a[0] - u * dd[0]).hypot(p[1] - a[1] - u * dd[1]);
        if dist < best {
            best = dist;
            end = (j == 0 && u <= 0.0) || (j == last && u >= 1.0);
            top = w.top[j] + u * (w.top[j + 1] - w.top[j]);
            let bn = [bk[j][0] + u * (bk[j + 1][0] - bk[j][0]), bk[j][1] + u * (bk[j + 1][1] - bk[j][1])];
            off = (p[0] - a[0] - u * dd[0]) * bn[0] + (p[1] - a[1] - u * dd[1]) * bn[1];
        }
    }
    (best <= 6.0 && off > 0.3 && !end).then_some(top)
}

fn wall_box(w: &Wall) -> [f64; 4] {
    w.pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])])
}

/// The ground at `p` (now `old`) banked against wall `w` (`bk` its bank directions), if
/// it changes: cut to 1:1 from the wall's top, or raised behind it to the top (counted).
fn banked(w: &Wall, bk: &[P2], p: P2, old: f64, cut: &mut (usize, f64), fill: &mut (usize, f64)) -> Option<f64> {
    let mut best = (f64::INFINITY, 0.0);
    let mut off = 0.0;
    for j in 0..w.pts.len() - 1 {
        let (a, b) = (w.pts[j], w.pts[j + 1]);
        let dd = [b[0] - a[0], b[1] - a[1]];
        let l2 = (dd[0] * dd[0] + dd[1] * dd[1]).max(1e-12);
        let u = (((p[0] - a[0]) * dd[0] + (p[1] - a[1]) * dd[1]) / l2).clamp(0.0, 1.0);
        let dist = (p[0] - a[0] - u * dd[0]).hypot(p[1] - a[1] - u * dd[1]);
        if dist < best.0 {
            best = (dist, w.top[j] + u * (w.top[j + 1] - w.top[j]));
            let bn = [bk[j][0] + u * (bk[j + 1][0] - bk[j][0]), bk[j][1] + u * (bk[j + 1][1] - bk[j][1])];
            off = (p[0] - a[0] - u * dd[0]) * bn[0] + (p[1] - a[1] - u * dd[1]) * bn[1];
        }
    }
    if best.0 > 6.0 {
        return None;
    }
    let lim = best.1 + (best.0 - 0.3).max(0.0);
    if old > lim + 0.01 {
        *cut = (cut.0 + 1, cut.1.max(old - lim));
        return Some(lim);
    }
    if off > 0.3 {
        let held = best.1 - 0.3 - (off - 1.0).max(0.0);
        if old < held - 0.01 {
            *fill = (fill.0 + 1, fill.1.max(held - old));
            return Some(held);
        }
    }
    None
}

/// The verge of road `ri` widened to `SHOULDER` from station `s0` to `s1` (eased back
/// over 5 m beyond): the abutments stand at the formation's edge, so the shoulder in front
/// of them is the verge. Returns how many samples changed.
pub fn widen_verge(scene: &mut Scene, ri: usize, s0: f64, s1: f64) -> usize {
    let mut n = 0;
    for q in scene.roads[ri].samples.iter_mut() {
        let out = (s0 - q.s).max(q.s - s1).max(0.0);
        if out >= 5.0 {
            continue;
        }
        let v = q.verge + (SHOULDER - q.verge).max(0.0) * (1.0 - out / 5.0);
        if v > q.verge + 1e-6 {
            q.verge = v;
            n += 1;
        }
    }
    n
}

/// A crossing of a road under a railway line: road, station, skew [deg].
struct Crossing {
    road: usize,
    s: f64,
    skew: f64,
}

/// Where road `ri`'s centre line crosses the track samples `l[a..=b]` with the track 2 m
/// or more above it.
fn crossings_of(scene: &Scene, l: &[Sample], a: usize, b: usize) -> Vec<Crossing> {
    let mut out: Vec<Crossing> = Vec::new();
    for (ri, r) in scene.roads.iter().enumerate() {
        let ss = &r.samples;
        for i in 0..ss.len().saturating_sub(1) {
            if ss[i].flags & flags::CLOSED != 0 {
                continue;
            }
            let (p, q) = (ss[i].p, ss[i + 1].p);
            for j in a..b {
                let (c, d) = (l[j].p, l[j + 1].p);
                let r1 = [q[0] - p[0], q[1] - p[1]];
                let r2 = [d[0] - c[0], d[1] - c[1]];
                let den = r1[0] * r2[1] - r1[1] * r2[0];
                if den.abs() < 1e-12 {
                    continue;
                }
                let t = ((c[0] - p[0]) * r2[1] - (c[1] - p[1]) * r2[0]) / den;
                let u = ((c[0] - p[0]) * r1[1] - (c[1] - p[1]) * r1[0]) / den;
                if !(0.0..=1.0).contains(&t) || !(0.0..=1.0).contains(&u) || l[j].y + u * (l[j + 1].y - l[j].y) < ss[i].y + 2.0 {
                    continue;
                }
                let s = ss[i].s + t * (ss[i + 1].s - ss[i].s);
                let cosang = (r1[0] * r2[0] + r1[1] * r2[1]) / (r1[0].hypot(r1[1]) * r2[0].hypot(r2[1])).max(1e-12);
                let skew = 90.0 - cosang.abs().clamp(0.0, 1.0).acos().to_degrees();
                if !out.iter().any(|o| o.road == ri && (o.s - s).abs() < 20.0) {
                    out.push(Crossing { road: ri, s, skew });
                }
            }
        }
    }
    out
}

/// Least headroom over road `ri`'s clear zone (asphalt and `SHOULDER`, or the pavement)
/// from station `s0` to `s1` under `solids` (those over the surface there).
pub fn headroom(scene: &Scene, t: &SceneTerrain, ri: usize, s0: f64, s1: f64, solids: &[railway::Solid]) -> (f64, f64, f64) {
    let ss = &scene.roads[ri].samples;
    let mut worst = (f64::INFINITY, 0.0, 0.0);
    let mut s = s0;
    while s <= s1 {
        let k = ss.partition_point(|q| q.s < s).min(ss.len() - 1);
        let q = &ss[k];
        let z = [q.hw[0] + q.kerb[0].max(SHOULDER), q.hw[1] + q.kerb[1].max(SHOULDER)];
        let mut d = -z[0];
        while d <= z[1] + 1e-9 {
            let (p, _, _) = t.road_point(ri, s, d);
            let y = t.design_y(ri, s, d);
            for so in solids {
                if so.hi > y + 0.05 && so.contains(p, 0.0) && so.lo - y < worst.0 {
                    worst = (so.lo - y, s, d);
                }
            }
            d += 0.25;
        }
        s += 0.5;
    }
    worst
}

/// The railway bridges (scenery from `first` on) over the roads: each made a deck over
/// abutments along the road's edges. Per crossing the verge is widened to the shoulder,
/// the abutment and wing walls built (`abutment_walls`; added to `walls`, flags on the road
/// samples), the deck run on along the track over both abutments (`lines`: the track),
/// a plate girder deck where the arch the game draws would not clear the road, its depth
/// cut (down to 0.6 m) where the headroom is short, and the ground behind the abutments
/// under the deck held at its underside (the game draws no abutment block of its own
/// there), the banks beside it held to the walls.
pub fn rail_over_roads(scene: &mut Scene, walls: &mut Vec<Wall>, lines: &[Vec<Sample>], first: usize) -> Vec<String> {
    let mut rep = Vec::new();
    for bi in first..scene.scenery.len() {
        let sc = scene.scenery[bi].clone();
        if sc.kind != scenery::RAIL_GIRDER && sc.kind != scenery::RAIL_ARCH {
            continue;
        }
        let hit = lines.iter().enumerate().find_map(|(li, l)| {
            let i0 = l.iter().position(|s| s.p[0] == sc.pts[0][0] && s.p[1] == sc.pts[0][2])?;
            Some((li, i0, i0 + sc.pts.len() - 1))
        });
        let Some((li, i0, i1)) = hit else { continue };
        let l = &lines[li];
        if i1 >= l.len() {
            continue;
        }
        // (a road just past the deck's mapped ends, under the embankment, is under it too)
        let (wa, wb) = (i0.saturating_sub(6), (i1 + 6).min(l.len() - 1));
        let xs = crossings_of(scene, l, wa, wb);
        if xs.is_empty() {
            continue;
        }
        let (ca, cb) = (i0.saturating_sub(20), (i1 + 20).min(l.len() - 1));
        let deck_at = |p: P2| {
            let mut best = (f64::INFINITY, 0.0, 0usize);
            for j in ca..cb {
                let (a, b) = (l[j].p, l[j + 1].p);
                let dd = [b[0] - a[0], b[1] - a[1]];
                let l2 = (dd[0] * dd[0] + dd[1] * dd[1]).max(1e-12);
                let u = (((p[0] - a[0]) * dd[0] + (p[1] - a[1]) * dd[1]) / l2).clamp(0.0, 1.0);
                let d = (p[0] - a[0] - u * dd[0]).hypot(p[1] - a[1] - u * dd[1]);
                if d < best.0 {
                    best = (d, l[j].y + u * (l[j + 1].y - l[j].y), if u < 0.5 { j } else { j + 1 });
                }
            }
            best
        };
        let half = sc.half;
        let before = {
            let t = SceneTerrain::new(scene);
            let g = |p: P2| t.ground_at(p[0], p[1]);
            let solids = railway::bridge_solids(&sc, &g);
            xs.iter().map(|x| headroom(scene, &t, x.road, x.s - 25.0, x.s + 25.0, &solids).0).collect::<Vec<f64>>()
        };
        for x in &xs {
            let reach = half / x.skew.to_radians().cos().max(0.2) + 22.0;
            widen_verge(scene, x.road, x.s - reach, x.s + reach);
        }
        let roads: Vec<usize> = xs.iter().map(|x| x.road).collect();
        let near = |ri: usize, i: usize| xs.iter().any(|x| x.road == ri && (scene.roads[ri].samples[i].s - x.s).abs() < 40.0);
        let t = SceneTerrain::new(scene);
        // The deck's depth: a plate girder deck's girders hang 1.2 m under it.
        let road_top = xs.iter().map(|x| {
            let mut m = f64::NEG_INFINITY;
            let mut s = x.s - 25.0;
            while s <= x.s + 25.0 {
                let (p, _, _) = t.road_point(x.road, s, 0.0);
                if deck_at(p).0 <= half + 0.5 {
                    for d in [-6.0, -3.0, 0.0, 3.0, 6.0] {
                        let (q, _, _) = t.road_point(x.road, s, d);
                        let (dd, y, _) = deck_at(q);
                        if dd <= half {
                            m = m.max(t.design_y(x.road, s, d) - y);
                        }
                    }
                }
                s += 0.5;
            }
            m
        });
        // (highest road surface relative to the formation over it; formation minus that is the room)
        let room = -road_top.fold(f64::NEG_INFINITY, f64::max);
        let girder_depth = (1.3 - (HEADROOM - (room - 1.3 - 1.2)).max(0.0)).clamp(0.6, 1.3);
        let ab = abutment_walls(scene, &t, &roads, &near, &|p| { let b = deck_at(p); (b.0, b.1) }, half, girder_depth);
        // The deck over both abutments: the track samples nearest the wall points under
        // it, one more either side (the deck bears on the wall and the fill behind it).
        let (mut ja, mut jb) = (i0, i1);
        for w in &ab.walls {
            for (k, p) in w.pts.iter().enumerate() {
                let (d, y, j) = deck_at(*p);
                if d <= half + 0.3 && (w.top[k] - (y - girder_depth)).abs() < 0.01 {
                    ja = ja.min(j.saturating_sub(1));
                    jb = jb.max((j + 1).min(l.len() - 1));
                }
            }
        }
        if (ja..=jb).any(|j| l[j].on == On::Tunnel) {
            rep.push(format!("railway bridge at ({:.0}, {:.0}) over roads {:?}: the deck would reach a tunnel; left as it was", l[i0].p[0], l[i0].p[1], roads));
            continue;
        }
        let pts: Vec<[f64; 3]> = l[ja..=jb].iter().map(|s| [s.p[0], s.y, s.p[1]]).collect();
        // A single arch where the game's arch clears the road, else plate girders.
        let mut nsc = crate::format::Scenery { kind: sc.kind, pts, half, height: sc.height, ends: None };
        // The deck's ends along the abutments (the road under the nearest crossing; a skewed
        // deck a parallelogram, nothing overhanging the fill beside the road).
        nsc.ends = Some(end_faces(&nsc.pts, &|p| {
            let x = xs.iter().min_by(|a, b| {
                let da = line::dist(t.road_point(a.road, a.s, 0.0).0, p);
                let db = line::dist(t.road_point(b.road, b.s, 0.0).0, p);
                da.total_cmp(&db)
            })?;
            let (_, yaw, _) = t.road_point(x.road, x.s, 0.0);
            Some([yaw.cos(), -yaw.sin()])
        }));
        let g = |p: P2| t.ground_at(p[0], p[1]);
        let mut arch_room = f64::NAN;
        if nsc.kind == scenery::RAIL_ARCH {
            let solids = railway::bridge_solids(&nsc, &g);
            arch_room = xs.iter().map(|x| headroom(scene, &t, x.road, x.s - 25.0, x.s + 25.0, &solids).0).fold(f64::INFINITY, f64::min);
            if arch_room < HEADROOM {
                nsc.kind = scenery::RAIL_GIRDER;
            }
        }
        // (the abutments' tops are at this depth under the formation, either kind)
        nsc.height = girder_depth;
        let depth = nsc.height;
        drop(t);
        for &(ri, i, f) in &ab.flags {
            scene.roads[ri].samples[i].flags |= f;
        }
        let (cut, fill) = bank_behind(&mut scene.grid, &ab.walls, &ab.banks, &|_| true);
        // The ground under the deck behind the abutments: at its underside (0.1 m under).
        let t = SceneTerrain::new(scene);
        let between = |p: P2| {
            roads.iter().any(|&ri| {
                t.nearest_on(ri, p[0], p[1]).is_some_and(|(s, d, _)| {
                    let ss = &scene.roads[ri].samples;
                    let k = ss.partition_point(|q| q.s < s).min(ss.len() - 1);
                    let q = &ss[k];
                    let side = (d > 0.0) as usize;
                    d.abs() < q.hw[side] + q.verge.max(q.kerb[side]) + WALL_OFF + 0.5 * WALL_THICK + 0.2
                })
            })
        };
        let gr = &scene.grid;
        let bb = nsc.pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[2]), b[3].max(p[2])]);
        let (x0, x1) = (((bb[0] - 8.0 - gr.x0) / gr.cell).floor().max(0.0) as usize, (((bb[1] + 8.0 - gr.x0) / gr.cell).ceil().max(0.0) as usize).min(gr.nx - 1));
        let (z0, z1) = (((bb[2] - 8.0 - gr.z0) / gr.cell).floor().max(0.0) as usize, (((bb[3] + 8.0 - gr.z0) / gr.cell).ceil().max(0.0) as usize).min(gr.nz - 1));
        let mut held = Vec::new();
        for k in z0..=z1 {
            for i in x0..=x1 {
                if !gr.fine.present(i, k) {
                    continue;
                }
                let p = gr.pos(i, k);
                let (d, y, j) = deck_at(p);
                if d > half + 0.6 || j < ja || j > jb || between(p) {
                    continue;
                }
                held.push((i, k, (y - depth - 0.1) as f32));
            }
        }
        drop(t);
        for &(i, k, v) in &held {
            scene.grid.fine.set(i, k, v);
        }
        let n_walls = ab.walls.len();
        let wall_len: f64 = ab.walls.iter().map(|w| line::length(&w.pts)).sum();
        walls.extend(ab.walls);
        let t = SceneTerrain::new(scene);
        let solids = railway::bridge_solids(&nsc, &|p| t.ground_at(p[0], p[1]));
        let mut all = solids.clone();
        all.extend(walls.iter().filter(|w| w.pts.iter().any(|p| deck_at(*p).0 < 40.0)).flat_map(railway::wall_solids));
        for (x, b) in xs.iter().zip(&before) {
            let after = headroom(scene, &t, x.road, x.s - 25.0, x.s + 25.0, &all).0;
            rep.push(format!(
                "railway bridge over road {} ({}) at s {:.0}, skew {:.0} deg: {} deck {:.0} m -> {} {:.0} m ({:.1} m deep{}), {} abutment / wing walls ({:.0} m) along the road's edges, ground under the deck behind them at its underside ({} nodes; banks cut at {} nodes, raised at {}); least headroom over the clear zone {:.2} m -> {:.2} m (room from the road to the formation {:.2} m{})",
                x.road,
                scene.roads[x.road].name,
                x.s,
                x.skew,
                railway_kind(sc.kind),
                (sc.pts.len() - 1) as f64 * 2.0,
                railway_kind(nsc.kind),
                (nsc.pts.len() - 1) as f64 * 2.0,
                depth,
                if arch_room.is_finite() { format!(", the arch would leave {arch_room:.2} m") } else { String::new() },
                n_walls,
                wall_len,
                held.len(),
                cut.0,
                fill.0,
                b,
                after,
                room,
                if after < HEADROOM { format!(": the rail level is {:.2} m too low for {HEADROOM} m", HEADROOM - after) } else { String::new() }
            ));
        }
        drop(t);
        scene.scenery[bi] = nsc;
    }
    rep
}

/// The end faces of a deck along `pts` (x, y, z): at each end the direction `along(p)`
/// gives there (a unit vector in plan, e.g. the road under it), turned to point to the
/// deck's left; square to the line where none is given or it is within 3 degrees of it.
pub fn end_faces(pts: &[[f64; 3]], along: &dyn Fn(P2) -> Option<P2>) -> [[f64; 2]; 2] {
    let n = pts.len();
    [0usize, 1].map(|k| {
        let (i, j) = if k == 0 { (0, 1.min(n - 1)) } else { (n - 1, n.saturating_sub(2)) };
        let (a, b) = if k == 0 { (pts[i], pts[j]) } else { (pts[j], pts[i]) };
        let l = (b[0] - a[0]).hypot(b[2] - a[2]).max(1e-9);
        let nm = [-(b[2] - a[2]) / l, (b[0] - a[0]) / l];
        match along([pts[i][0], pts[i][2]]) {
            Some(c) => {
                let c = if c[0] * nm[0] + c[1] * nm[1] < 0.0 { [-c[0], -c[1]] } else { c };
                // (within 3 degrees of square: square)
                if c[0] * nm[0] + c[1] * nm[1] > (3.0f64).to_radians().cos() {
                    nm
                } else {
                    c
                }
            }
            None => nm,
        }
    })
}

fn railway_kind(k: u8) -> &'static str {
    match k {
        scenery::RAIL_GIRDER => "plate girder",
        scenery::RAIL_ARCH => "masonry arch",
        _ => "deck",
    }
}
