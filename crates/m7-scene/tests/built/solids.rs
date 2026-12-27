//! What a railway bridge, a tunnel portal and a wall take up as the game draws them, for the
//! clearance check of the roads under and beside them (`tests/join.rs`, `tests/paving.rs`).

use m7_scene::format::{scenery, Scenery};
use m7_scene::shapes::{dist, DeckFrame};

type P2 = [f64; 2];

/// A solid of a drawn structure, for clearance checks: a vertical prism over a convex
/// quadrilateral footprint (x, z), from `lo` to `hi` (world Y).
#[derive(Clone, Copy, Debug)]
pub struct Solid {
    pub quad: [P2; 4],
    pub lo: f64,
    pub hi: f64,
}

impl Solid {
    /// Whether (x, z) is inside the footprint grown by `grow` m.
    pub fn contains(&self, p: P2, grow: f64) -> bool {
        let q = &self.quad;
        let area: f64 = (0..4).map(|i| q[i][0] * q[(i + 1) % 4][1] - q[(i + 1) % 4][0] * q[i][1]).sum();
        if area.abs() < 1e-9 {
            return false;
        }
        let sg = area.signum();
        (0..4).all(|i| {
            let (a, b) = (q[i], q[(i + 1) % 4]);
            let l = dist(a, b);
            if l < 1e-9 {
                return true;
            }
            sg * ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / l >= -grow
        })
    }
}

/// The solids of a wall as `format::Wall` stores it (each segment `thick` wide, from its
/// drawn foot 0.3 m under `foot` to `top`); none for the drawn-only kinds (pavement
/// kerbs, terrace walls).
pub fn wall_solids(w: &m7_scene::format::Wall) -> Vec<Solid> {
    if w.kind == m7_scene::format::wall::KERB || w.kind == m7_scene::format::wall::TERRACE {
        return Vec::new();
    }
    let h = 0.5 * w.thick;
    (0..w.pts.len().saturating_sub(1))
        .filter_map(|i| {
            let (a, b) = (w.pts[i], w.pts[i + 1]);
            let l = dist(a, b);
            if l < 1e-6 {
                return None;
            }
            let n = [-(b[1] - a[1]) / l * h, (b[0] - a[0]) / l * h];
            Some(Solid {
                quad: [[a[0] + n[0], a[1] + n[1]], [b[0] + n[0], b[1] + n[1]], [b[0] - n[0], b[1] - n[1]], [a[0] - n[0], a[1] - n[1]]],
                lo: w.foot[i].min(w.foot[i + 1]) - 0.3,
                hi: w.top[i].max(w.top[i + 1]),
            })
        })
        .collect()
}

/// The solids of a railway bridge as the game draws it (`structures_view::rail_bridge`
/// for `RAIL_GIRDER` / `RAIL_ARCH` / `RAIL_DECK`, `viaduct` for a concrete viaduct): the deck
/// with its parapets (down to the girders' feet on a plate girder deck), the abutment
/// blocks the game puts at the deck's ends where the ground there is 0.3 m or more under
/// the deck, an arch bridge's spandrel walls, piers and vault. `ground(p)`: the terrain
/// the game shows (`SceneTerrain::ground_at`).
pub fn bridge_solids(sc: &Scenery, ground: &dyn Fn(P2) -> f64) -> Vec<Solid> {
    let mut out = Vec::new();
    let Some(df) = DeckFrame::new(sc) else { return out };
    let pts = &sc.pts;
    let n = pts.len();
    let (half, arch, girder) = (sc.half, sc.kind == scenery::RAIL_ARCH, sc.kind == scenery::RAIL_GIRDER);
    let depth = if sc.kind == scenery::VIADUCT { sc.height.max(1.0) } else { sc.height };
    let total = df.total;
    let along = |u: f64| df.along(u);
    let parapet = if sc.kind == scenery::VIADUCT { 0.9 } else { 0.8 };
    for i in 0..n - 1 {
        let lo = pts[i][1].min(pts[i + 1][1]) - depth - if girder { 1.2 } else { 0.0 };
        let (la, lb) = (df.lam(i), df.lam(i + 1));
        out.push(Solid { quad: [df.edge(-half, la).0, df.edge(-half, lb).0, df.edge(half, lb).0, df.edge(half, la).0], lo, hi: pts[i][1].max(pts[i + 1][1]) + parapet });
    }
    if sc.kind == scenery::VIADUCT || sc.kind == scenery::RAIL_DECK {
        // (a viaduct: piers 30 m apart, none within 5 m of the ends; a deck over a street
        // bears on the abutment walls along it)
        return out;
    }
    // Abutment blocks (`DeckFrame::abutment`), where the ground at the deck's end is 0.3 m
    // or more under its underside: from 1 m under the lowest ground at its corners.
    for end in [0, 1] {
        let (quad, y) = df.abutment(end, half);
        let (p, _, _) = along(if end == 0 { 0.0 } else { total });
        let g = ground(p);
        if !(y - depth - g >= 0.3) {
            continue;
        }
        let lo = quad.iter().map(|q| ground(*q)).filter(|v| v.is_finite()).fold(g, f64::min) - 1.0;
        out.push(Solid { quad, lo, hi: y - depth });
    }
    if !arch {
        return out;
    }
    let strip = |u0: f64, u1: f64, lo: f64, hi: f64| {
        let (pa, _, na) = along(u0);
        let (pb, _, nb) = along(u1);
        Solid { quad: [[pa[0] - half * na[0], pa[1] - half * na[1]], [pb[0] - half * nb[0], pb[1] - half * nb[1]], [pb[0] + half * nb[0], pb[1] + half * nb[1]], [pa[0] + half * na[0], pa[1] + half * na[1]]], lo, hi }
    };
    for (u0, u1, solid) in arch_spans(total, &|u| ground(along(u).0)) {
        let (pm, ym, _) = along(0.5 * (u0 + u1));
        let soffit = ym - depth;
        let r = if solid { 0.0 } else { (0.5 * (u1 - u0) - 0.9).min(soffit - ground(pm) - 0.8) };
        let g_lo = |a: f64, b: f64| ground(along(a).0).min(ground(along(b).0)) - 0.5;
        let hi_of = |a: f64, b: f64| along(a).1.max(along(b).1) - depth;
        if r < 1.0 {
            out.push(strip(u0, u1, g_lo(u0, u1), hi_of(u0, u1)));
            continue;
        }
        let c = 0.5 * (u0 + u1);
        let spring = soffit - 0.5 - r;
        for (a, b) in [(u0, c - r), (c + r, u1)] {
            if b - a > 0.05 {
                out.push(strip(a, b, g_lo(a, b), hi_of(a, b)));
            }
        }
        // The vault: slices 0.5 m along the track, each from its lowest intrados point up.
        let k = ((2.0 * r / 0.5).ceil() as usize).max(1);
        for j in 0..k {
            let (a, b) = (c - r + 2.0 * r * j as f64 / k as f64, c - r + 2.0 * r * (j + 1) as f64 / k as f64);
            let x = (a - c).abs().max((b - c).abs()).min(r);
            out.push(strip(a, b, spring + (r * r - x * x).max(0.0).sqrt(), hi_of(a, b)));
        }
    }
    out
}

/// The spans of an arch bridge `total` m long as the game draws them: (start, end, solid
/// spandrel wall) along the deck. Under 24 m one arch up to 12 m wide over the lowest
/// ground (`ground(u)`), solid walls either side; longer, arches of about 10 m.
fn arch_spans(total: f64, ground: &dyn Fn(f64) -> f64) -> Vec<(f64, f64, bool)> {
    if total < 24.0 {
        let w = (total - 2.0).min(12.0).max(1.0);
        let low = (0..=((total - w) / 0.5).floor().max(0.0) as usize)
            .map(|i| 0.5 * w + 0.5 * i as f64)
            .map(|c| (c, ground(c)))
            .fold((0.5 * total, f64::INFINITY), |a, b| if b.1 < a.1 { b } else { a })
            .0;
        let (a, b) = (low - 0.5 * w, low + 0.5 * w);
        [(0.0, a, true), (a, b, false), (b, total, true)].into_iter().filter(|s| s.1 - s.0 > 0.05).collect()
    } else {
        let n = ((total / 10.0).round() as usize).max(1);
        (0..n).map(|k| (k as f64 * total / n as f64, (k + 1) as f64 * total / n as f64, false)).collect()
    }
}

/// The solids of a railway tunnel portal as the game draws it (`portal_scenery`): the
/// headwall, `half + 3` m either side of the centre, 0.5 m in front of the foot to 3 m
/// behind, from 1.5 m under the formation to 2.5 m over the bore's crown, less the bore.
pub fn portal_solids(sc: &Scenery) -> Vec<Solid> {
    if sc.pts.len() < 2 {
        return Vec::new();
    }
    let (f, q) = (sc.pts[0], sc.pts[1]);
    let l = (q[0] - f[0]).hypot(q[2] - f[2]).max(1e-9);
    let u = [(q[0] - f[0]) / l, (q[2] - f[2]) / l];
    let n = [-u[1], u[0]];
    let p = |d: f64, a: f64| [f[0] + d * n[0] + a * u[0], f[2] + d * n[1] + a * u[1]];
    let (h, top) = (sc.half, f[1] + sc.height + 2.5);
    vec![
        Solid { quad: [p(-h - 3.0, -0.5), p(-h, -0.5), p(-h, 3.0), p(-h - 3.0, 3.0)], lo: f[1] - 1.5, hi: top },
        Solid { quad: [p(h, -0.5), p(h + 3.0, -0.5), p(h + 3.0, 3.0), p(h, 3.0)], lo: f[1] - 1.5, hi: top },
        Solid { quad: [p(-h, -0.5), p(h, -0.5), p(h, 3.0), p(-h, 3.0)], lo: f[1] + 0.45 * sc.height, hi: top },
    ]
}
