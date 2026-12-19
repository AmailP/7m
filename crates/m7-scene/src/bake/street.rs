//! Streets of a drivable area (`spec::Area`): ribbons like the links, made by the village
//! rules. Widths: OSM `width` (or `lanes`) where tagged, else the orthophoto asphalt, else a
//! default per class; never into a building: each side stops short of the OSM footprints
//! (the street narrowed to the façade gap where they stand closer). Where houses line the
//! street with room between the asphalt and the façade, a kerbed pavement fills it (part of
//! the physics surface). Profiles follow the terrain model with little smoothing and steep
//! gradients allowed; no superelevation; no lines unless the street is a marked road.

use super::input::{Dem, Ortho, Way};
use super::line::{self, P2};
use super::network::{is_link_class, LinkLine};
use super::road;
use crate::format::{flags, surf, wall, Road, RoadKind, RoadSample, Wall};
use crate::terrain::VERGE_DROP;
use crate::terrain::SceneTerrain;
use std::collections::HashMap;

/// Verge of a street beyond its asphalt where it has no pavement [m].
pub const VERGE: f64 = 0.25;
/// The formation stops this far short of a façade [m].
pub const FACADE_GAP: f64 = 0.1;
/// Narrowest asphalt half width a façade may leave [m].
pub const MIN_HALF: f64 = 1.1;
/// Tightest vertical curve of a street [m].
pub const MIN_VR: f64 = 25.0;
/// Shortest street bridge built as a deck [m].
pub const CULVERT: f64 = 15.0;
/// Narrowest carriageway built where the facades leave room [m].
pub const MIN_WIDTH: f64 = 3.0;
/// A pavement needs at least this much room between the asphalt and a façade, and is at
/// most `PAVE_MAX` wide [m]; façades farther than `PAVE_REACH` past the asphalt edge leave
/// the street open (no pavement).
pub const PAVE_MIN: f64 = 0.9;
pub const PAVE_MAX: f64 = 1.8;
pub const PAVE_REACH: f64 = 4.0;
/// Steepest gradient a street profile keeps (the ground's own up to this).
pub const MAX_GRADE: f64 = 0.35;
/// How much steeper than its own limit a lane kept drivable may get where it is pinned to
/// the road it leaves (`network::LinkLine::max_grade`).
const LANE_PIN_SLACK: f64 = 0.02;
/// Crown crossfall of a street.
pub const CROWN: f64 = 0.02;
/// How far rays look for a façade [m].
const RAY: f64 = 12.0;
/// Façades closer than this leave no way through for a car [m]: the narrowest
/// carriageway (2 x `MIN_HALF`) with the façade gap and the 5 cm verge it keeps there each
/// side.
const PINCH: f64 = 2.0 * (MIN_HALF + FACADE_GAP + 0.05);
/// How far ahead of a dead end's last point no house may stand [m]: the clearance a side
/// keeps (`MIN_HALF` + `VERGE` + `FACADE_GAP`), taken the same ahead.
const END_CLEAR: f64 = MIN_HALF + VERGE + FACADE_GAP;
/// An outline point this near the mapped line is on it [m]: counted on the side its
/// footprint lies (a chosen margin, above the few centimetres between a way and the
/// outline it was drawn along).
const ON_OUTLINE: f64 = 0.2;

/// OSM building footprints for ray casts (a 16 m cell hash of polygons).
pub struct Facades {
    polys: Vec<(Vec<P2>, [f64; 4])>,
    cells: HashMap<(i32, i32), Vec<u32>>,
}

const FCELL: f64 = 16.0;

impl Facades {
    pub fn new(ways: &[Way]) -> Facades {
        let mut polys = Vec::new();
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for w in ways {
            if w.tag("building").is_none() || w.pts.len() < 4 || line::dist(w.pts[0], w.pts[w.pts.len() - 1]) > 0.01 {
                continue;
            }
            let ring = w.pts[..w.pts.len() - 1].to_vec();
            let bb = ring.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
            let k = polys.len() as u32;
            for i in (bb[0] / FCELL).floor() as i32..=(bb[1] / FCELL).floor() as i32 {
                for j in (bb[2] / FCELL).floor() as i32..=(bb[3] / FCELL).floor() as i32 {
                    cells.entry((i, j)).or_default().push(k);
                }
            }
            polys.push((ring, bb));
        }
        Facades { polys, cells }
    }

    pub fn inside(&self, p: P2) -> bool {
        let Some(v) = self.cells.get(&((p[0] / FCELL).floor() as i32, (p[1] / FCELL).floor() as i32)) else { return false };
        v.iter().any(|&k| {
            let (r, bb) = &self.polys[k as usize];
            p[0] >= bb[0] && p[0] <= bb[1] && p[1] >= bb[2] && p[1] <= bb[3] && super::features::inside(r, p)
        })
    }

    /// Footprint vertices and edge points (every 0.5 m) within `r` of `p`.
    pub fn points_near(&self, p: P2, r: f64) -> Vec<P2> {
        let mut seen = std::collections::BTreeSet::new();
        let mut out = Vec::new();
        for i in ((p[0] - r) / FCELL).floor() as i32..=((p[0] + r) / FCELL).floor() as i32 {
            for j in ((p[1] - r) / FCELL).floor() as i32..=((p[1] + r) / FCELL).floor() as i32 {
                for &k in self.cells.get(&(i, j)).map(|v| v.as_slice()).unwrap_or(&[]) {
                    if !seen.insert(k) {
                        continue;
                    }
                    let (ring, bb) = &self.polys[k as usize];
                    if p[0] < bb[0] - r || p[0] > bb[1] + r || p[1] < bb[2] - r || p[1] > bb[3] + r {
                        continue;
                    }
                    for e in 0..ring.len() {
                        let (a, b) = (ring[e], ring[(e + 1) % ring.len()]);
                        let m = (line::dist(a, b) / 0.5).ceil().max(1.0) as usize;
                        for q in 0..m {
                            let t = q as f64 / m as f64;
                            let c = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
                            if line::dist(c, p) <= r {
                                out.push(c);
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// Distance from `p` along unit `dir` to the first footprint (within `RAY`), 5 cm.
    pub fn ray(&self, p: P2, dir: P2) -> f64 {
        let mut d = 0.0;
        while d <= RAY {
            if self.inside([p[0] + d * dir[0], p[1] + d * dir[1]]) {
                // Refine between d - 0.2 and d.
                let (mut lo, mut hi) = ((d - 0.2f64).max(0.0), d);
                for _ in 0..3 {
                    let m = 0.5 * (lo + hi);
                    if self.inside([p[0] + m * dir[0], p[1] + m * dir[1]]) {
                        hi = m;
                    } else {
                        lo = m;
                    }
                }
                return lo;
            }
            d += 0.2;
        }
        f64::INFINITY
    }
}

/// What a street's widths came from (per metre of ribbon) and what the façades did.
#[derive(Default, Clone, Copy, Debug)]
pub struct WidthStats {
    pub tagged: usize,
    pub measured: usize,
    pub defaulted: usize,
    /// Metres where a façade narrowed a side.
    pub narrowed: usize,
    /// Metres where even the narrowest street reaches into a footprint.
    pub intrusion: usize,
    /// Metres where the width was raised to the 3 m minimum carriageway.
    pub raised: usize,
    /// Metres where the carriageway was shifted off the mapped centre line, away from a facade.
    pub shifted: usize,
    /// Metres of pavement (per side).
    pub pavement: f64,
    pub stone: usize,
}

/// Default, lowest and highest asphalt width [m] of a street.
fn width_rule(class: &str, oneway: bool) -> (f64, f64, f64) {
    if oneway {
        return (3.5, 2.5, 5.0);
    }
    match class {
        "service" | "pedestrian" => (3.5, 2.5, 6.0),
        c if is_link_class(c) => (6.0, 4.5, 8.5),
        _ => (5.0, 3.0, 7.0),
    }
}

fn parse_m(v: &str) -> Option<f64> {
    v.trim().trim_end_matches('m').trim().replace(',', ".").parse::<f64>().ok().filter(|x| x.is_finite() && *x > 0.0)
}

pub struct Street {
    pub road: Road,
    pub profile: road::Profile,
    pub tunnels: Vec<(f64, f64, String)>,
    pub bridges: Vec<(f64, f64, String)>,
    pub barrier: Option<f64>,
    pub pins: usize,
    pub stats: WidthStats,
    /// Steepest centre gradient and its station.
    pub grade: (f64, f64),
    /// Walls between the street and an earlier one it passes at another height without
    /// meeting it.
    pub walls: Vec<Wall>,
    /// Metres cut off its start and end (dead ends on a street it does not meet).
    pub trimmed: [f64; 2],
    /// Pins: node pins (common heights) / all pinned samples; the tightest vertical curve
    /// left after the pins [m].
    pub nodes: usize,
    pub min_vr: f64,
    /// Bends left tighter than `R_MIN` (point, radius).
    pub tight: Vec<(P2, f64)>,
    /// Where the façades stand closer than the narrowest street: (point, length, gap) [m].
    pub pinches: Vec<(P2, f64, f64)>,
}

/// Vertical curves no tighter than `MIN_VR` (crests and sags a car clears); samples with
/// `held[i]` keep their height (pins). `dy` recomputed.
pub fn limit_vr(prof: &mut road::Profile, held: &[bool]) -> f64 {
    let n = prof.y.len();
    let k = 1.0 / MIN_VR;
    let mut worst = 0.0f64;
    for _ in 0..600 {
        worst = 0.0;
        for i in 1..n - 1 {
            let c = prof.y[i - 1] - 2.0 * prof.y[i] + prof.y[i + 1];
            if c.abs() > k {
                let e = c - k * c.signum();
                worst = worst.max(e.abs());
                // Spread over the free ones of the three samples.
                let free = [i - 1, i, i + 1].map(|j| !held[j]);
                match free {
                    [_, true, _] => prof.y[i] += 0.5 * e,
                    [true, false, true] => {
                        prof.y[i - 1] -= 0.25 * e;
                        prof.y[i + 1] -= 0.25 * e;
                    }
                    [true, false, false] => prof.y[i - 1] -= 0.5 * e,
                    [false, false, true] => prof.y[i + 1] -= 0.5 * e,
                    _ => {}
                }
            }
        }
        if worst < 1e-4 {
            break;
        }
    }
    for i in 0..n {
        let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
        prof.dy[i] = (prof.y[b] - prof.y[a]) / (b - a).max(1) as f64;
    }
    worst
}

/// A street's line (1 m samples, normals) and its own profile before any pin: the
/// terrain's, steep grades allowed, vertical curves no tighter than `MIN_VR`; the station
/// ranges of its tunnels and tagged bridges.
pub struct Natural {
    pub p: Vec<P2>,
    pub nrm: Vec<P2>,
    pub prof: road::Profile,
    pub tunnels: Vec<(f64, f64, String)>,
    pub bridges: Vec<(f64, f64, String)>,
    /// Bends left tighter than `R_MIN` (point, radius).
    pub tight: Vec<(P2, f64)>,
}

/// Centre-line radius the car follows in one pass on a narrow street [m] (its turning
/// circle is about 12.3 m kerb to kerb: `village::car_turning_circle_and_clearance`).
pub const R_MIN: f64 = 7.0;

/// The street's centre line: the OSM line smoothed (σ 2 m), and where that leaves a bend
/// tighter than `R_MIN` (a corner of the mapped line), smoothed more there (σ up to 8 m:
/// the paved path cuts the mapped corner as the real one does), as far as the line stays
/// clear of the façades (the narrowest street still fits). Returns the line and the
/// bends left tighter than `R_MIN` (point, radius).
pub fn fit_line(raw: &[P2], fac: &Facades) -> (Vec<P2>, Vec<(P2, f64)>) {
    let mut out = line::smooth_pts(raw, 2.0, true);
    let n = out.len();
    let clear = |q: P2| !fac.inside(q) && fac.points_near(q, MIN_HALF + VERGE + FACADE_GAP).is_empty();
    let tight = |pts: &[P2]| -> Vec<usize> {
        let k = line::gauss(&line::curvature(pts, 1.0), 1.5);
        (0..pts.len()).filter(|&i| k[i].abs() * R_MIN > 1.0).collect()
    };
    if n < 10 {
        return (out, Vec::new());
    }
    for sigma in [3.0, 4.5, 6.0, 8.0] {
        let t = tight(&out);
        if t.is_empty() {
            break;
        }
        let alt = line::smooth_pts(raw, sigma, false);
        let w = (3.0 * sigma).ceil() as usize;
        // Windows around the tight points (merged).
        let mut wins: Vec<(usize, usize)> = Vec::new();
        for &i in &t {
            let (a, b) = (i.saturating_sub(w), (i + w).min(n - 1));
            match wins.last_mut() {
                Some(l) if a <= l.1 => l.1 = l.1.max(b),
                _ => wins.push((a, b)),
            }
        }
        for (a, b) in wins {
            let blend: Vec<(usize, P2)> = (a..=b)
                .map(|j| {
                    let u = 1.0 - ((j as f64 - 0.5 * (a + b) as f64).abs() / (0.5 * (b - a) as f64 + 1.0)).powi(4);
                    (j, [out[j][0] + u * (alt[j][0] - out[j][0]), out[j][1] + u * (alt[j][1] - out[j][1])])
                })
                .collect();
            if blend.iter().all(|&(j, q)| clear(q) || !clear(out[j])) {
                for (j, q) in blend {
                    out[j] = q;
                }
            }
        }
    }
    let k = line::gauss(&line::curvature(&out, 1.0), 1.5);
    let mut left = Vec::new();
    let mut i = 0;
    while i < n {
        if k[i].abs() * R_MIN > 1.0 {
            let j = (i..n).find(|&j| k[j].abs() * R_MIN <= 1.0).unwrap_or(n);
            let m = (i..j).max_by(|&x, &y| k[x].abs().total_cmp(&k[y].abs())).unwrap();
            left.push((out[m], 1.0 / k[m].abs()));
            i = j;
        } else {
            i += 1;
        }
    }
    (out, left)
}

pub fn natural(l: &LinkLine, dem: &Dem, runout: f64, fac: &Facades) -> Option<Natural> {
    let (mut pts, tight) = fit_line(&line::resample(&l.pts, 1.0), fac);
    // (The blended windows are not quite 1 m apart.)
    pts = line::resample(&pts, 1.0);
    if let Some(k) = l.cut.map(|c| c + runout) {
        pts.truncate((k as usize + 1).min(pts.len()));
    }
    if pts.len() < 10 {
        return None;
    }
    let (p, nrm) = road::frame(&pts);
    let n = p.len();
    let clip = |v: &[(f64, f64, String)]| -> Vec<(f64, f64, String)> { v.iter().filter(|r| r.0 < (n - 1) as f64).map(|r| (r.0, r.1.min((n - 1) as f64), r.2.clone())).collect() };
    let tunnels = clip(&l.tunnels);
    let bridges = clip(&l.bridges);
    let spans = spans_of(&tunnels, &bridges, n);
    let mut prof = road::profile_opts(dem, &p, &nrm, l.max_grade.unwrap_or(MAX_GRADE), &spans, if l.max_grade.is_some() { &road::PROFILE_LANE } else { &road::PROFILE_STREET });
    limit_vr(&mut prof, &vec![false; n]);
    Some(Natural { p, nrm, prof, tunnels, bridges, tight })
}

fn spans_of(tunnels: &[(f64, f64, String)], bridges: &[(f64, f64, String)], n: usize) -> Vec<(usize, usize)> {
    let span = |a: f64, b: f64| ((a.round() as usize).min(n - 1), (b.round() as usize).min(n - 1));
    tunnels.iter().chain(bridges).map(|r| span(r.0, r.1)).collect()
}

/// Index of the sample of `p` nearest `q`, if within `r`.
pub fn nearest_index(p: &[P2], q: P2, r: f64) -> Option<usize> {
    p.iter().enumerate().map(|(i, a)| (line::dist(*a, q), i)).filter(|x| x.0 <= r).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
}

/// What the streets around a new one are to it: `joined(road)` for the ribbons it shares
/// an OSM junction node with (or that are not streets: links and the route keep the old
/// rule, pinned wherever they overlap), and the heights of its junction nodes shared only
/// with other streets (`nodes`: point, common height).
pub struct Context<'a> {
    pub joined: &'a dyn Fn(usize) -> bool,
    pub nodes: Vec<(P2, f64)>,
}

/// Distance from `p` along unit `dir` to the first point on the formation of an earlier
/// ribbon the street is not joined to (within `RAY`), and that ribbon.
fn ray_other(prev: &SceneTerrain, joined: &dyn Fn(usize) -> bool, p: P2, dir: P2) -> (f64, Option<usize>) {
    let hit = |d: f64| -> Option<usize> {
        let q = [p[0] + d * dir[0], p[1] + d * dir[1]];
        prev.hits(q[0], q[1]).into_iter().flatten().find(|h| h.beyond == 0.0 && h.gap == u16::MAX && h.lat.flags & flags::CLOSED == 0 && h.d.abs() <= h.lat.formation(h.d) && !joined(h.road)).map(|h| h.road)
    };
    let mut d = 0.0;
    while d <= RAY {
        if let Some(r) = hit(d) {
            let (mut lo, mut hi) = ((d - 0.2f64).max(0.0), d);
            for _ in 0..3 {
                let m = 0.5 * (lo + hi);
                if hit(m).is_some() {
                    hi = m;
                } else {
                    lo = m;
                }
            }
            return (lo, Some(r));
        }
        d += 0.2;
    }
    (f64::INFINITY, None)
}

/// Build a street ribbon (see the module notes). `pin`: as `mod::find_pins` /
/// `apply_pins` for the links (only to the joined ribbons), with the hard pins given
/// (sample, height); returns the pinned samples.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn build(
    l: &LinkLine,
    ways: &[Way],
    dem: &Dem,
    ortho: &Ortho,
    prev: &SceneTerrain,
    runout: f64,
    fac: &Facades,
    pin: &dyn Fn(&SceneTerrain, &[P2], &mut road::Profile, bool, &[(usize, f64)], &dyn Fn(usize) -> bool) -> Vec<usize>,
    ctx: &Context,
) -> Option<Street> {
    let nat = natural(l, dem, runout, fac)?;
    let Natural { mut p, mut nrm, mut prof, mut tunnels, mut bridges, tight } = nat;
    // An end that is no junction of the earlier ribbon it lies on (a dead end next to a
    // street it does not meet: OSM has no node there) is cut back until even the narrowest
    // street clears that ribbon's formation.
    let joined = ctx.joined;
    let blocked = |i: usize| -> bool {
        [0.0, -(MIN_HALF + VERGE + FACADE_GAP), MIN_HALF + VERGE + FACADE_GAP].iter().any(|&d| {
            let q = [p[i][0] + d * nrm[i][0], p[i][1] + d * nrm[i][1]];
            prev.hits(q[0], q[1]).into_iter().flatten().any(|h| h.beyond == 0.0 && h.gap == u16::MAX && h.lat.flags & flags::CLOSED == 0 && h.d.abs() <= h.lat.formation(h.d) && !joined(h.road))
        })
    };
    let n0 = p.len();
    let mut a0 = 0;
    while a0 < n0 && blocked(a0) {
        a0 += 1;
    }
    let mut b0 = n0;
    while b0 > a0 && blocked(b0 - 1) {
        b0 -= 1;
    }
    // A dead end is cut back past the last place in the street's first half (each end its
    // own half, so the two cuts never cross; a chosen window) where the façades stand
    // closer than the narrowest street (`PINCH`: no car gets through, and nothing beyond is
    // within its reach: Cefalù's Vicolo Macello, between the church of San Giuseppe and a
    // house). One that stops at a house's wall (Via Pierre, whose passage through the house
    // is not built), or that a cut leaves facing the house of the pinch, is cut back until
    // the wall is `END_CLEAR` ahead of it. A dead end is an end with no other street's
    // junction node within 3 m (the radius the junction pins use below) on no earlier
    // road's formation (within 1 m past its end, or on its bridge or in its tunnel: a
    // street can continue a link from the link's last sample; 1 m a chosen margin).
    let dead = |i: usize| -> bool {
        !ctx.nodes.iter().any(|(q, _)| line::dist(*q, p[i]) < 3.0)
            && !prev.hits(p[i][0], p[i][1]).into_iter().flatten().any(|h| (h.beyond < 1.0 || h.gap != u16::MAX) && h.d.abs() <= h.lat.formation(h.d))
    };
    // (In a house: still inside `ON_OUTLINE` out either side, not a line drawn along its wall.)
    let in_house_at = |q: P2, n: P2| fac.inside(q) && [-1.0, 1.0].iter().all(|&sd| fac.inside([q[0] + sd * ON_OUTLINE * n[0], q[1] + sd * ON_OUTLINE * n[1]]));
    let in_house = |i: usize| in_house_at(p[i], nrm[i]);
    let shut = |i: usize| in_house(i) || fac.ray(p[i], nrm[i]) + fac.ray(p[i], [-nrm[i][0], -nrm[i][1]]) < PINCH;
    // (At an end, looking out of the street: from `i` away from `j`, its neighbour.)
    let walled = |i: usize, j: usize| {
        let (dx, dz) = (p[i][0] - p[j][0], p[i][1] - p[j][1]);
        let l = dx.hypot(dz).max(1e-9);
        in_house(i) || in_house_at([p[i][0] + END_CLEAR * dx / l, p[i][1] + END_CLEAR * dz / l], nrm[i])
    };
    if a0 == 0 && n0 > 1 && dead(0) {
        if let Some(j) = (0..(n0 / 2).min(b0)).filter(|&i| shut(i)).last() {
            a0 = j + 1;
        }
        while a0 + 1 < b0 && walled(a0, a0 + 1) {
            a0 += 1;
        }
    }
    if b0 == n0 && n0 > 1 && dead(n0 - 1) {
        if let Some(j) = ((n0 - n0 / 2).max(a0)..n0).find(|&i| shut(i)) {
            b0 = j.max(a0);
        }
        while b0 > a0 + 1 && walled(b0 - 1, b0 - 2) {
            b0 -= 1;
        }
    }
    let trimmed = [a0 as f64, (n0 - b0) as f64];
    if b0 - a0 < 10 {
        return None;
    }
    if a0 > 0 || b0 < n0 {
        p = p[a0..b0].to_vec();
        nrm = nrm[a0..b0].to_vec();
        prof.y = prof.y[a0..b0].to_vec();
        prof.dy = prof.dy[a0..b0].to_vec();
        prof.ground = prof.ground[a0..b0].to_vec();
        let shift = |v: &mut Vec<(f64, f64, String)>| {
            *v = v.iter().filter(|r| r.1 > a0 as f64 && r.0 < (b0 - 1) as f64).map(|r| ((r.0 - a0 as f64).max(0.0), (r.1 - a0 as f64).min((b0 - a0 - 1) as f64), r.2.clone())).collect();
        };
        shift(&mut tunnels);
        shift(&mut bridges);
    }
    let n = p.len();
    let spans = spans_of(&tunnels, &bridges, n);
    let ring = p.len() > 15 && line::dist(p[0], p[n - 1]) < 2.0;
    // Junction nodes shared with other streets: hard pins at their common height.
    let mut hard: Vec<(usize, f64)> = ctx.nodes.iter().filter_map(|(q, h)| nearest_index(&p, *q, 3.0).map(|i| (i, *h))).collect();
    hard.sort_by(|a, b| a.0.cmp(&b.0));
    hard.dedup_by_key(|x| x.0);
    let pinned = pin(prev, &p, &mut prof, ring, &hard, joined);
    let pins = pinned.len();
    let mut held = vec![false; n];
    for &i in &pinned {
        held[i] = true;
    }
    // A lane kept drivable: its grade limit held again after the pins (the route's level
    // where it leaves it): cut and filled from the pinned samples.
    if let (Some(g), false) = (l.max_grade, ring) {
        let g = g + LANE_PIN_SLACK;
        for i in 1..n {
            if !held[i] {
                prof.y[i] = prof.y[i].clamp(prof.y[i - 1] - g, prof.y[i - 1] + g);
            }
        }
        for i in (0..n - 1).rev() {
            if !held[i] {
                prof.y[i] = prof.y[i].clamp(prof.y[i + 1] - g, prof.y[i + 1] + g);
            }
        }
    }
    if !ring {
        limit_vr(&mut prof, &held);
    }
    let cut = l.cut.map(|c| c - a0 as f64);
    // The OSM way at each metre (stations of `l.pts` ~ of the smoothed line).
    let total_l = line::length(&l.pts).max(1e-9);
    let scale = total_l / (n0 - 1).max(1) as f64;
    let way_at = |i: usize| -> &Way {
        let s = (i + a0) as f64 * scale;
        let k = l.parts.iter().position(|q| s <= q.1 + 1e-6).unwrap_or(l.parts.len() - 1);
        &ways[l.parts[k].2]
    };
    let mut stats = WidthStats::default();
    // Asphalt width wanted per metre: tags, else the orthophoto (a running median), else
    // the class default.
    let raw = road::ortho_widths(ortho, &p, &nrm);
    let med = line::median(&raw, 12);
    let mut want = vec![0.0; n];
    for i in 0..n {
        let w = way_at(i);
        let class = w.tag("highway").unwrap_or("residential");
        let (def, lo, hi) = width_rule(class, l.oneway);
        let tag = w.tag("width").and_then(parse_m).or_else(|| w.tag("lanes").and_then(|v| v.parse::<f64>().ok()).filter(|_| w.tag("lanes").is_some() && class != "residential").map(|k| k * 2.75));
        want[i] = if let Some(t) = tag {
            stats.tagged += 1;
            t.clamp(2.2, 12.0)
        } else if med[i].is_finite() && spans.iter().all(|s| i < s.0 || i > s.1) {
            stats.measured += 1;
            med[i].clamp(lo, hi)
        } else {
            stats.defaulted += 1;
            def
        };
        if matches!(w.tag("surface"), Some("sett") | Some("paving_stones") | Some("cobblestone") | Some("unhewn_cobblestone") | Some("granite")) {
            stats.stone += 1;
        }
    }
    let mut want = line::gauss(&want, 3.0);
    // A carriageway under 3 m leaves a car no room to steer: 3 m where the facades allow
    // (they narrow it again below).
    for w in want.iter_mut() {
        if *w < MIN_WIDTH - 1e-9 {
            *w = MIN_WIDTH;
            stats.raised += 1;
        }
    }
    // Façades each side (the nearest within ±1 m along the street).
    let mut fac_d = vec![[f64::INFINITY; 2]; n];
    for i in 0..n {
        for (k, sd) in [(0usize, -1.0f64), (1, 1.0)] {
            let dir = [sd * nrm[i][0], sd * nrm[i][1]];
            fac_d[i][k] = fac.ray(p[i], dir);
        }
        // (A line drawn along a wall can lie a few centimetres inside it, where both rays
        // start in the house: the side it gets out of within `ON_OUTLINE` is looked along
        // from there, and the house stands on the line on the other side.)
        if fac.inside(p[i]) {
            let out = |sd: f64| [p[i][0] + sd * ON_OUTLINE * nrm[i][0], p[i][1] + sd * ON_OUTLINE * nrm[i][1]];
            match (fac.inside(out(-1.0)), fac.inside(out(1.0))) {
                (true, false) => fac_d[i] = [0.0, ON_OUTLINE + fac.ray(out(1.0), nrm[i])],
                (false, true) => fac_d[i] = [ON_OUTLINE + fac.ray(out(-1.0), [-nrm[i][0], -nrm[i][1]]), 0.0],
                _ => {}
            }
        }
    }
    // Footprint outlines between the rays: each outline point counts at the section it
    // projects onto (lateral distance), so corners poking out between rays are seen.
    for i in 0..n {
        let tng = [-nrm[i][1], nrm[i][0]];
        for q in fac.points_near(p[i], RAY) {
            let v = [q[0] - p[i][0], q[1] - p[i][1]];
            let along = v[0] * tng[0] + v[1] * tng[1];
            if along.abs() > 0.5 {
                continue;
            }
            let d = v[0] * nrm[i][0] + v[1] * nrm[i][1];
            // (An outline the mapped line runs along: its points fall either side of the
            // line by a few centimetres; they count on the side the footprint is on, so the
            // carriageway moves off it into the room the other side has: Via Giovanni XXIII
            // at Cefalù, drawn along a house's wall. The side is looked for 0.5 m either side
            // of the point itself, a chosen distance past `ON_OUTLINE`.)
            let k = if d.abs() < ON_OUTLINE {
                let probe = |sd: f64| fac.inside([q[0] + sd * 0.5 * nrm[i][0], q[1] + sd * 0.5 * nrm[i][1]]);
                match (probe(-1.0), probe(1.0)) {
                    (true, false) => 0,
                    (false, true) => 1,
                    _ => (d >= 0.0) as usize,
                }
            } else {
                (d >= 0.0) as usize
            };
            fac_d[i][k] = fac_d[i][k].min(d.abs());
        }
    }
    // Earlier ribbons the street is not joined to stand like façades (it is narrowed or
    // shifted off them: two streets that only pass close share no surface).
    let mut other = vec![[(f64::INFINITY, None::<usize>); 2]; n];
    for i in 0..n {
        for (k, sd) in [(0usize, -1.0f64), (1, 1.0)] {
            let o = ray_other(prev, joined, p[i], [sd * nrm[i][0], sd * nrm[i][1]]);
            other[i][k] = o;
            fac_d[i][k] = fac_d[i][k].min(o.0);
        }
    }
    let fac_min: Vec<[f64; 2]> = (0..n).map(|i| {
        let r = i.saturating_sub(2)..(i + 3).min(n);
        [fac_d[r.clone()].iter().map(|f| f[0]).fold(f64::INFINITY, f64::min), fac_d[r].iter().map(|f| f[1]).fold(f64::INFINITY, f64::min)]
    }).collect();
    let mut hw = vec![[0.0f64; 2]; n];
    let mut pave = vec![[0.0f64; 2]; n];
    // Where a facade crowds one side and the other has room, the carriageway moves over
    // (the mapped centre line is rarely in the middle of a lane between houses); the
    // shift eases in and out over a few metres.
    let mut tg = [vec![0.0; n], vec![0.0; n]];
    for i in 0..n {
        let room = [fac_min[i][0] - FACADE_GAP - VERGE, fac_min[i][1] - FACADE_GAP - VERGE];
        let half = 0.5 * want[i];
        let mut target = [half; 2];
        for k in 0..2 {
            let o = 1 - k;
            if room[k] < half && room[o] > half {
                let mine = room[k].max(MIN_HALF);
                target[k] = mine;
                target[o] = (want[i] - mine).min(room[o]).max(half);
                stats.shifted += 1;
            }
        }
        tg[0][i] = target[0];
        tg[1][i] = target[1];
    }
    let tg = [line::gauss(&tg[0], 3.0), line::gauss(&tg[1], 3.0)];
    for i in 0..n {
        let mut narrowed = false;
        for k in 0..2 {
            let half = tg[k][i];
            let f = fac_min[i][k];
            let lim = f - FACADE_GAP - VERGE;
            let h = if lim < half {
                narrowed = true;
                lim.max(MIN_HALF)
            } else {
                half
            };
            if f - FACADE_GAP < h + VERGE - 1e-9 {
                stats.intrusion += 1;
            }
            hw[i][k] = h;
            let room = f - FACADE_GAP - h;
            if room >= PAVE_MIN && f - h <= PAVE_REACH {
                pave[i][k] = room.min(PAVE_MAX);
            }
        }
        if narrowed {
            stats.narrowed += 1;
        }
    }
    // Smooth the edges where the facades step (a building corner): a running minimum over
    // +-3 m, eased (never wider than the facades allow, by more than a few centimetres).
    for k in 0..2 {
        let raw: Vec<f64> = hw.iter().map(|h| h[k]).collect();
        let lo: Vec<f64> = (0..n).map(|i| raw[i.saturating_sub(3)..(i + 4).min(n)].iter().copied().fold(f64::INFINITY, f64::min)).collect();
        let sm = line::gauss(&lo, 1.5);
        for i in 0..n {
            hw[i][k] = sm[i].min(raw[i]).max(MIN_HALF.min(raw[i]));
        }
    }
    // A ruled ribbon folds over itself on the inside of a bend tighter than its half-width:
    // there the inner side keeps within 0.7 of the bend radius (a hairpin between houses is
    // narrower on its inside; the junction patches cover the rest).
    let mut inner_lim = vec![[f64::INFINITY; 2]; n];
    for i in 2..n.saturating_sub(2) {
        let mid = [0.5 * (p[i - 2][0] + p[i + 2][0]) - p[i][0], 0.5 * (p[i - 2][1] + p[i + 2][1]) - p[i][1]];
        let sag = mid[0].hypot(mid[1]);
        if sag < 1e-6 {
            continue;
        }
        // Chord 4 m (two metres either side): sagitta = c^2 / (8 R).
        let chord = line::dist(p[i - 2], p[i + 2]);
        let r = chord * chord / (8.0 * sag);
        let k = if mid[0] * nrm[i][0] + mid[1] * nrm[i][1] > 0.0 { 1 } else { 0 };
        inner_lim[i][k] = 0.7 * r;
    }
    for k in 0..2 {
        let lim: Vec<f64> = (0..n).map(|i| inner_lim[i.saturating_sub(3)..(i + 4).min(n)].iter().map(|l| l[k]).fold(f64::INFINITY, f64::min)).collect();
        for i in 0..n {
            if hw[i][k] > lim[i] {
                hw[i][k] = lim[i].max(0.3);
                stats.narrowed += 1;
            }
            if hw[i][k] + pave[i][k] + VERGE > lim[i] {
                pave[i][k] = 0.0;
            }
        }
    }
    // Where a side still reaches into a footprint (a façade nearer the mapped centre line
    // than the narrowest half), the carriageway moves away from it, the other side widening
    // into the room it has, so the street keeps 2 x MIN_HALF between the houses; eased over
    // a few metres. Where the façades stand closer than that (a pinch), the street keeps
    // its narrowest width and the pinch is reported.
    let lim_at = |i: usize, k: usize| fac_min[i][k] - FACADE_GAP - VERGE;
    for k in 0..2 {
        let o = 1 - k;
        let need: Vec<f64> = (0..n).map(|i| (hw[i][k] - lim_at(i, k)).max(0.0)).collect();
        if need.iter().all(|&x| x == 0.0) {
            continue;
        }
        let mx: Vec<f64> = (0..n).map(|i| need[i.saturating_sub(3)..(i + 4).min(n)].iter().copied().fold(0.0, f64::max)).collect();
        let sm = line::gauss(&mx, 1.5);
        for i in 0..n {
            let sh = sm[i].max(need[i]);
            if sh <= 0.0 {
                continue;
            }
            let room_o = (lim_at(i, o) - hw[i][o]).max(0.0);
            let total = hw[i][k] + hw[i][o];
            let goal = total.min(2.0 * MIN_HALF).max(hw[i][k] + hw[i][o] - sh);
            let new_k = (hw[i][k] - sh).max(0.05);
            let new_o = (hw[i][o] + room_o.min(sh)).max(goal - new_k).min(hw[i][o] + room_o);
            hw[i][k] = new_k;
            hw[i][o] = new_o;
            pave[i][k] = 0.0;
            if pave[i][o] > 0.0 {
                let r = fac_min[i][o] - FACADE_GAP - new_o;
                pave[i][o] = if r >= PAVE_MIN { pave[i][o].min(r) } else { 0.0 };
            }
        }
    }
    let mut verge_v = vec![VERGE; n];
    // The carriageway keeps 2 x MIN_HALF where the façades leave room: a side narrowed on
    // the inside of a tight bend is made up on the outside (as far as the façades allow).
    for i in 0..n {
        let deficit = 2.0 * MIN_HALF - (hw[i][0] + hw[i][1]);
        if deficit <= 1e-9 {
            continue;
        }
        let k = if inner_lim[i][0].is_finite() && !inner_lim[i][1].is_finite() { 1 } else if inner_lim[i][1].is_finite() && !inner_lim[i][0].is_finite() { 0 } else if lim_at(i, 0) - hw[i][0] > lim_at(i, 1) - hw[i][1] { 0 } else { 1 };
        let add = deficit.min((lim_at(i, k) - hw[i][k]).max(0.0));
        hw[i][k] += add;
        // (Between façades: the verge strip gives way to the asphalt, down to 5 cm.)
        let extra = (deficit - add).min(VERGE - 0.05).max(0.0);
        hw[i][k] += extra;
        verge_v[i] = VERGE - extra;
        if pave[i][k] > 0.0 {
            let r = fac_min[i][k] - FACADE_GAP - hw[i][k];
            pave[i][k] = if r >= PAVE_MIN { pave[i][k].min(r) } else { 0.0 };
        }
    }
    let mut pinch: Vec<(usize, f64)> = Vec::new();
    stats.intrusion = 0;
    for i in 0..n {
        if (0..2).any(|k| hw[i][k] > lim_at(i, k) + (VERGE - verge_v[i]) + 1e-6) {
            stats.intrusion += 1;
            pinch.push((i, fac_min[i][0] + fac_min[i][1] - 2.0 * FACADE_GAP));
        }
    }
    // No pavement on structures, past the barrier or in runs under 6 m.
    for k in 0..2 {
        for (i, pv) in pave.iter_mut().enumerate() {
            if spans.iter().any(|s| i + 2 >= s.0 && i <= s.1 + 2) || cut.is_some_and(|c| i as f64 > c - 2.0) {
                pv[k] = 0.0;
            }
        }
        let mut i = 0;
        while i < n {
            if pave[i][k] == 0.0 {
                i += 1;
                continue;
            }
            let j = (i..n).find(|&j| pave[j][k] == 0.0).unwrap_or(n);
            if j - i < 6 {
                for q in &mut pave[i..j] {
                    q[k] = 0.0;
                }
            } else {
                // A pavement of one width per run (its narrowest), so the kerb line is
                // straight where the façades jog.
                let w = pave[i..j].iter().map(|q| q[k]).fold(f64::INFINITY, f64::min);
                for q in &mut pave[i..j] {
                    q[k] = w;
                }
                stats.pavement += (j - i - 1) as f64;
            }
            i = j;
        }
    }
    let crown = vec![CROWN; n];
    let slope = vec![0.0; n];
    let w0 = way_at(0);
    let marked = w0.tag("highway").is_some_and(is_link_class) && w0.tag("lane_markings") != Some("no") && want.iter().all(|&w| w >= 5.5);
    let mut flag = vec![0u8; n];
    for (i, f) in flag.iter_mut().enumerate() {
        if !marked {
            *f |= flags::NO_CENTRE | flags::NO_EDGE;
        }
        if l.oneway {
            *f |= flags::NO_CENTRE;
        }
        if cut.is_some_and(|b| i as f64 > b) {
            *f |= flags::CLOSED;
        }
    }
    let median = vec![0.0; n];
    let mut samples = road::samples(&p, &nrm, &prof.y, &prof.dy, &hw, &crown, &slope, &median, &flag);
    for (i, s) in samples.iter_mut().enumerate() {
        s.verge = verge_v[i];
        s.kerb = pave[i];
        let w = way_at(i);
        if matches!(w.tag("surface"), Some("sett") | Some("paving_stones") | Some("cobblestone") | Some("unhewn_cobblestone") | Some("granite")) {
            s.surf = surf::STONE;
        } else if w.tag("surface").is_none() && matches!(w.tag("highway"), Some("residential" | "pedestrian" | "living_street" | "service")) && old_core(p[i]) {
            // (the old village on the castle hill: its untagged lanes are cobbled like the
            // tagged ones round them)
            s.surf = surf::STONE;
        } else if matches!(w.tag("surface"), Some("gravel") | Some("fine_gravel") | Some("compacted") | Some("unpaved") | Some("dirt")) {
            s.surf = surf::GRAVEL;
        }
    }
    // A retaining wall (and a parapet over it) between the street and an earlier one it
    // passes without meeting, where their edges differ by more than 0.3 m and by more than
    // the gap between the formations (steeper than 45 degrees); the lower one's cut face is
    // near vertical.
    let mut walls = Vec::new();
    for (k, sd) in [(0usize, -1.0f64), (1, 1.0)] {
        let mut run: Vec<(P2, f64, f64)> = Vec::new();
        let flush = |run: &mut Vec<(P2, f64, f64)>, walls: &mut Vec<Wall>| {
            if run.len() >= 3 {
                walls.push(Wall { pts: run.iter().map(|r| r.0).collect(), foot: run.iter().map(|r| r.1).collect(), top: run.iter().map(|r| r.2).collect(), thick: 0.3, kind: wall::RETAINING });
            }
            run.clear();
        };
        for i in 0..n {
            let s = samples[i];
            let (od, oroad) = other[i][k];
            let e = s.hw[k] + VERGE.max(s.kerb[k]);
            let mut on = false;
            if let Some(r) = oroad {
                // (A gap too narrow for a 45 degree slope between the two edges: up to 6 m.)
                if s.flags & flags::CLOSED == 0 && od - e < 6.0 {
                    let q = [s.p[0] + sd * (od + 0.05) * s.n[0], s.p[1] + sd * (od + 0.05) * s.n[1]];
                    if let Some(h) = prev.hits(q[0], q[1]).into_iter().flatten().find(|h| h.road == r && h.beyond == 0.0) {
                        let theirs = prev.centre_y(h.road, h.seg, h.t) + h.lat.offset(h.d.signum() * h.lat.formation(h.d).min(h.d.abs()));
                        let ours = s.y - CROWN * s.hw[k] - VERGE_DROP;
                        let gap = (od - e).max(0.0);
                        if (theirs - ours).abs() > 0.3_f64.max(gap) {
                            on = true;
                            // In a gap under 1 m, its middle; else at the lower road's edge
                            // (just past its formation), holding up the higher one's ground.
                            let d = if gap < 1.0 {
                                (e + 0.5 * gap).min(od)
                            } else if ours < theirs {
                                e + 0.25
                            } else {
                                od - 0.25
                            };
                            let at = [s.p[0] + sd * d * s.n[0], s.p[1] + sd * d * s.n[1]];
                            run.push((at, ours.min(theirs) - 0.3, ours.max(theirs) + 0.75));
                            if ours < theirs {
                                samples[i].flags |= if k == 0 { flags::WALL_LEFT } else { flags::WALL_RIGHT };
                            }
                        }
                    }
                }
            }
            if !on {
                flush(&mut run, &mut walls);
            }
        }
        flush(&mut run, &mut walls);
    }
    let min_vr = super::min_vertical_radius(&prof.y);
    let grade = samples.iter().filter(|s| s.flags & flags::CLOSED == 0).map(|s| (s.dy.abs(), s.s)).fold((0.0, 0.0), |a, b| if b.0 > a.0 { b } else { a });
    let name = if l.name.is_empty() { format!("{} street", w0.tag("highway").unwrap_or("")) } else { l.name.clone() };
    Some(Street {
        road: Road { name, kind: RoadKind::Street, osm: l.ways.clone(), lanes: l.lanes, oneway: l.oneway, samples },
        profile: prof,
        tunnels,
        // A street bridge under `CULVERT` m (a lane over a stream or a ditch) is built as
        // solid ground: its profile still spans the dip, and the junction next to it gets
        // its patch (patches keep clear of bridge decks).
        bridges: bridges.into_iter().filter(|b| b.1 - b.0 >= CULVERT).collect(),
        barrier: cut,
        pins,
        stats,
        grade,
        walls,
        trimmed,
        nodes: hard.len(),
        min_vr,
        tight,
        pinches: pinch_runs(&pinch, &p),
    })
}

/// Runs of pinched samples (index, façade gap) as (first point, length [m], narrowest gap).
fn pinch_runs(pinch: &[(usize, f64)], p: &[P2]) -> Vec<(P2, f64, f64)> {
    let mut out: Vec<(P2, f64, f64)> = Vec::new();
    let mut last = usize::MAX - 1;
    for &(i, g) in pinch {
        match out.last_mut() {
            Some(r) if i <= last + 2 => {
                r.1 += (i - last) as f64;
                r.2 = r.2.min(g);
            }
            _ => out.push((p[i], 1.0, g)),
        }
        last = i;
    }
    out
}

/// The route where it runs through a drivable area between houses: its verge (1 m in open
/// country) narrows to the façades, down to a street's 0.25 m, and where that is not
/// enough its carriageway too (each side no narrower than 3 m), so no footprint stands on
/// its formation (the houses lining it are kept). Eased like a street's edges. Returns the
/// metres narrowed and the metres still reaching into a footprint.
pub fn fit_route(ss: &mut [RoadSample], fac: &Facades, in_area: &dyn Fn(P2) -> bool) -> (usize, usize) {
    let n = ss.len();
    let mut fd = vec![[f64::INFINITY; 2]; n];
    let mut any = false;
    for i in 0..n {
        let q = &ss[i];
        if q.flags & flags::CLOSED != 0 || !in_area(q.p) {
            continue;
        }
        let reach = q.hw[0].max(q.hw[1]) + q.verge + FACADE_GAP + 0.5;
        let tng = [-q.n[1], q.n[0]];
        for c in fac.points_near(q.p, reach) {
            let v = [c[0] - q.p[0], c[1] - q.p[1]];
            if (v[0] * tng[0] + v[1] * tng[1]).abs() > 0.6 {
                continue;
            }
            let d = v[0] * q.n[0] + v[1] * q.n[1];
            let k = if d < 0.0 { 0 } else { 1 };
            fd[i][k] = fd[i][k].min(d.abs());
            any = true;
        }
    }
    if !any {
        return (0, 0);
    }
    // Allowed formation per side (running minimum over +-3 m).
    let allow: Vec<[f64; 2]> = (0..n)
        .map(|i| {
            let r = i.saturating_sub(3)..(i + 4).min(n);
            [fd[r.clone()].iter().map(|f| f[0]).fold(f64::INFINITY, f64::min) - FACADE_GAP, fd[r].iter().map(|f| f[1]).fold(f64::INFINITY, f64::min) - FACADE_GAP]
        })
        .collect();
    let mut verge: Vec<f64> = ss.iter().map(|q| q.verge).collect();
    let mut hw: [Vec<f64>; 2] = [ss.iter().map(|q| q.hw[0]).collect(), ss.iter().map(|q| q.hw[1]).collect()];
    for i in 0..n {
        let room = (allow[i][0] - ss[i].hw[0]).min(allow[i][1] - ss[i].hw[1]);
        if room < ss[i].verge {
            verge[i] = room.clamp(VERGE, ss[i].verge);
        }
        for k in 0..2 {
            if allow[i][k] - verge[i] < ss[i].hw[k] {
                hw[k][i] = (allow[i][k] - verge[i]).max(3.0).min(ss[i].hw[k]);
            }
        }
    }
    // Eased: the cut (original minus narrowed) as a running maximum over +-4 m, smoothed;
    // never less than the façades want, nothing changed away from them.
    let ease = |raw: &[f64], orig: &dyn Fn(usize) -> f64| -> Vec<f64> {
        let cut: Vec<f64> = (0..n).map(|i| (orig(i) - raw[i]).max(0.0)).collect();
        if cut.iter().all(|&c| c == 0.0) {
            return (0..n).map(orig).collect();
        }
        let mx: Vec<f64> = (0..n).map(|i| cut[i.saturating_sub(4)..(i + 5).min(n)].iter().copied().fold(0.0, f64::max)).collect();
        let sm = line::gauss(&mx, 2.0);
        (0..n).map(|i| if mx[i] == 0.0 && cut[i] == 0.0 && sm[i] < 1e-6 { orig(i) } else { (orig(i) - sm[i].max(cut[i])).min(raw[i]) }).collect()
    };
    let verge = ease(&verge, &|i| ss[i].verge);
    let h0 = ease(&hw[0], &|i| ss[i].hw[0]);
    let h1 = ease(&hw[1], &|i| ss[i].hw[1]);
    let (mut narrowed, mut into) = (0, 0);
    for i in 0..n {
        let q = &mut ss[i];
        if verge[i] < q.verge - 1e-9 || h0[i] < q.hw[0] - 1e-9 || h1[i] < q.hw[1] - 1e-9 {
            narrowed += 1;
        }
        q.verge = verge[i];
        q.hw = [h0[i], h1[i]];
        if (0..2).any(|k| q.hw[k] + q.verge > allow[i][k] + 1e-6) {
            into += 1;
        }
    }
    (narrowed, into)
}

/// Whether `p` lies in the old village of Castel di Tusa on the castle hill (its streets
/// cobbled).
fn old_core(p: P2) -> bool {
    (9860.0..10060.0).contains(&p[0]) && (1170.0..1345.0).contains(&p[1])
}
