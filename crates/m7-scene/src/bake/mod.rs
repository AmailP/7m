//! The baker: a raw data folder (see `data/tusa-cefalu/window.json`) -> one `Scene`.
//!
//! The scene specifics (which road the route follows, where the stretch ends, where the
//! car starts, the drivable areas) are in [`spec`]; everything else is generic.

pub mod cefalu;
pub mod chain;
pub mod compare;
pub mod dead_end;
pub mod debug;
pub mod digitised;
pub mod feature_file;
pub mod features;
pub mod ground;
pub mod index;
pub mod input;
pub mod junction;
pub mod landmarks;
pub mod line;
pub mod measure;
pub mod network;
pub mod ocache;
pub mod panorama;
pub mod railway;
pub mod region;
pub mod road;
pub mod spec;
pub mod street;
pub mod steep;
pub mod underpass;
pub mod water;
pub mod structures;
pub mod terraces;

use crate::format::{flags, Cover, Line3, Road, RoadKind, RoadSample, Scene, StructKind};
use crate::geo::LocalFrame;
use crate::terrain::{shoulder, SceneTerrain};
use line::P2;
use m7_physics::Terrain;
use spec::{Extent, Spec, Start};
use std::path::Path;

pub struct Baked {
    pub scene: Scene,
    pub report: Vec<String>,
}

fn smoothstep(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Lane centre offset to the right of the centre line for a cross-section.
pub fn lane_offset(s: &RoadSample) -> f64 {
    let edge = s.hw[1] - shoulder(s.hw[1]);
    0.5 * (s.median + edge)
}

/// Lane centre offset to the left of the centre line (the right-hand lane when driving
/// towards decreasing station), positive.
pub fn lane_offset_left(s: &RoadSample) -> f64 {
    let edge = s.hw[0] - shoulder(s.hw[0]);
    0.5 * (s.median + edge)
}

/// How far from its place a start on a side road may be [m].
const START_ON_REACH: f64 = 30.0;

/// The start of `spec::Start::On`: on the open road passing nearest `p`, in the lane to
/// the right of the centre line for the way along it nearest to the compass `bearing`
/// [deg], only a road built from the OSM way `way` if given: (x, z, yaw) and a report line.
fn start_on(roads: &[Road], p: P2, bearing: f64, way: Option<u64>) -> Result<([f64; 3], String), String> {
    let mut best: Option<(f64, usize, usize)> = None;
    for (ri, r) in roads.iter().enumerate().filter(|(_, r)| way.is_none_or(|w| r.osm.contains(&w))) {
        // (not within 10 m of a ribbon's ends: a junction, a barrier or a dead end)
        for (i, s) in r.samples.iter().enumerate() {
            let inner = s.s - r.samples[0].s > 10.0 && r.samples[r.samples.len() - 1].s - s.s > 10.0;
            if inner && s.flags & flags::CLOSED == 0 && best.is_none_or(|b| line::dist(s.p, p) < b.0) {
                best = Some((line::dist(s.p, p), ri, i));
            }
        }
    }
    let (d, ri, i) = best.filter(|b| b.0 <= START_ON_REACH).ok_or(format!("start: no drivable road within {START_ON_REACH} m of its place (nearest: {:.0} m)", best.map_or(f64::INFINITY, |b| b.0)))?;
    let s = &roads[ri].samples[i];
    let b = bearing.to_radians();
    // Forward along the ribbon is the right normal turned left; x east, z south.
    let fwd = [s.n[1], -s.n[0]];
    let along = fwd[0] * b.sin() - fwd[1] * b.cos() >= 0.0;
    let (off, tng) = if along { (lane_offset(s), fwd) } else { (-lane_offset_left(s), [-fwd[0], -fwd[1]]) };
    let start = [s.p[0] + off * s.n[0], s.p[1] + off * s.n[1], (-tng[1]).atan2(tng[0])];
    let line = format!("start: on {} ({:?}), {:.1} m from its place, at ({:.1}, {:.1}) facing {:.0} deg from north", roads[ri].name, roads[ri].kind, d, start[0], start[1], (tng[0].atan2(-tng[1]).to_degrees() + 360.0) % 360.0);
    Ok((start, line))
}

/// The route ribbon: centre line, profile, widths, crossfall, markings.
struct Main {
    samples: Vec<RoadSample>,
    profile: road::Profile,
    origin_s: f64,
    barrier: [f64; 2],
    kappa: Vec<f64>,
    widths_raw: Vec<f64>,
    /// A region bake: the whole stretch's centre line (as the full bake has it) near the
    /// region, all of it and its open part (between the full bake's barriers), for what is
    /// placed by its distance from the route; each a run of the whole line starting on the
    /// phase of the subsampling there (every 20th point; every 4th of the open part).
    near: Option<(Vec<P2>, Vec<P2>)>,
}

fn build_main(route: &network::Route, dem: &input::Dem, dsm: Option<&input::Dem>, ortho: &input::Ortho, spec: &Spec, frame: &LocalFrame, keep: Option<([f64; 4], [f64; 4])>) -> Result<Main, String> {
    let (raw, _) = network::route_centre(route);
    let smooth = line::smooth_pts(&line::resample(&raw, 1.0), road::PLAN_SIGMA, true);
    let run = spec.runout as usize;
    // Sample range [lo, hi] of `smooth` kept, and the barrier stations relative to lo.
    let (lo, hi) = match spec.extent {
        Extent::Ends(ends) => {
            let at = |ll: [f64; 2]| chain::nearest_index(&smooth, frame.latlon_to_local(ll[0], ll[1]));
            let (a, b) = (at(ends[0]), at(ends[1]));
            let (a, b) = (a.min(b), a.max(b));
            if a < run || b + run >= smooth.len() {
                return Err(format!("{} stretch runs off the OSM data", spec.route_ref));
            }
            (a - run, b + run)
        }
    };
    let (pts, nrm) = road::frame(&smooth[lo..=hi]);
    // (a region bake: the stretch within its box, end barriers at its cuts; its samples
    // those of the whole stretch)
    let mut near = None;
    let (pts, nrm) = match keep {
        Some((b, crop)) => {
            let (a, z) = region::route_range(&pts, 0, pts.len() - 1, b).ok_or(format!("{} does not run through the region", spec.route_ref))?;
            let last = pts.len() - 1;
            let open = match spec.extent {
                Extent::Ends(_) => (spec.runout.ceil() as usize, (last as f64 - spec.runout).floor() as usize),
            };
            near = Some((region::near_run(&pts, 0, last, 20, crop), region::near_run(&pts, open.0, open.1, 4, crop)));
            (pts[a..=z].to_vec(), nrm[a..=z].to_vec())
        }
        None => (pts, nrm),
    };
    let n = pts.len();
    let kappa = line::gauss(&line::curvature(&pts, 1.0), 2.0);
    // The OSM bridges are bridged by the profile (as on the links), from where the ground
    // leaves the deck (structures::deck_spans), not run down into their valleys.
    let tagged = network::route_tagged(route, &pts);
    let mut decks = structures::deck_spans(&tagged.1, &pts, &nrm, dem, dsm);
    // Tunnels likewise: the floor is a straight line between the portals, not the hill
    // above it.
    let last = pts.len() - 1;
    decks.extend(tagged.0.iter().map(|r| ((r.0.round().max(0.0) as usize).min(last), (r.1.round().max(0.0) as usize).min(last))).filter(|s| s.1 > s.0));
    let profile = road::profile_with(dem, &pts, &nrm, 0.10, &decks);
    let origin_i = chain::nearest_index(&pts, [0.0, 0.0]);
    let origin_s = origin_i as f64;
    let barrier = [spec.runout, (n - 1) as f64 - spec.runout];

    // Separation of the two directions (dual carriageway) -> hatched median.
    let (fwd_i, bwd_i) = (index::SegIndex::new(vec![route.fwd.clone()], 16.0), index::SegIndex::new(vec![route.bwd.clone()], 16.0));
    let sep: Vec<f64> = pts
        .iter()
        .map(|p| match (fwd_i.nearest(*p, 9.0), bwd_i.nearest(*p, 9.0)) {
            (Some(a), Some(b)) if a.d < 9.0 && b.d < 9.0 => line::dist(a.p, b.p),
            _ => 0.0,
        })
        .collect();
    let split: Vec<bool> = sep.iter().map(|&s| s > 0.5).collect();
    let mut median: Vec<f64> = line::gauss(&sep.iter().map(|&s| ((s - 3.75) / 2.0).clamp(0.0, 2.2)).collect::<Vec<_>>(), 6.0);
    for m in &mut median {
        if *m < 0.3 {
            *m = 0.0;
        }
    }

    // Widths from the orthophoto: up to 16 m in a split section, 7-11 m elsewhere.
    let widths_raw = road::ortho_widths(ortho, &pts, &nrm);
    let w_split = road::smooth_width(&widths_raw, 50, 9.0, 16.0, 14.0);
    let w_plain = road::smooth_width(&widths_raw, 50, 7.5, 11.0, 9.0);
    let near_split: Vec<f64> = line::gauss(&split.iter().map(|&b| if b { 1.0 } else { 0.0 }).collect::<Vec<_>>(), 15.0);
    let width: Vec<f64> = (0..n).map(|i| w_plain[i] + (w_split[i].max(w_plain[i]) - w_plain[i]) * near_split[i].min(1.0)).collect();
    // The asphalt must hold the median plus two lanes of at least 3.25 m.
    let mut hw: Vec<[f64; 2]> = (0..n)
        .map(|i| {
            let h = (0.5 * width[i]).max(median[i] + 3.25 + 0.25);
            [h, h]
        })
        .collect();
    // Turning areas: 2.5 m wider each side over the last 40 m before each barrier.
    for (i, h) in hw.iter_mut().enumerate() {
        let s = i as f64;
        let into = (s - (barrier[0])).min(barrier[1] - s);
        let extra = 2.5 * (1.0 - smoothstep((into - 10.0) / 30.0));
        h[0] += extra;
        h[1] += extra;
    }
    let (crown, slope) = road::crossfall(&kappa);
    let mut flag = vec![0u8; n];
    road::solid_in_curves(&kappa, &mut flag);
    for (i, f) in flag.iter_mut().enumerate() {
        let s = i as f64;
        if s < barrier[0] + 30.0 || s > barrier[1] - 30.0 {
            *f |= flags::NO_CENTRE | flags::NO_EDGE;
        }
        if s < barrier[0] || s > barrier[1] {
            *f |= flags::CLOSED;
        }
    }
    let samples = road::samples(&pts, &nrm, &profile.y, &profile.dy, &hw, &crown, &slope, &median, &flag);
    Ok(Main { samples, profile, origin_s, barrier, kappa, widths_raw, near })
}

/// Gaussian smoothing of a periodic sequence.
fn gauss_ring(v: &[f64], sigma: f64) -> Vec<f64> {
    let n = v.len();
    let r = (3.0 * sigma).ceil() as isize;
    let w: Vec<f64> = (-r..=r).map(|k| (-0.5 * (k as f64 / sigma).powi(2)).exp()).collect();
    let sw: f64 = w.iter().sum();
    (0..n as isize).map(|i| (-r..=r).zip(&w).map(|(k, wk)| wk * v[(i + k).rem_euclid(n as isize) as usize]).sum::<f64>() / sw).collect()
}

/// Whether a ribbon's line closes on itself (a roundabout ring drawn as one way).
fn is_ring(p: &[P2]) -> bool {
    p.len() > 15 && line::dist(p[0], p[p.len() - 1]) < 2.0
}

/// Pins of a ribbon (points `p`, heights `y`) to the earlier ribbons of `t`: (sample
/// index, height correction). Where it runs on an earlier ribbon's formation, it follows
/// that ribbon's surface. Where it continues an earlier ribbon end to end (OSM ways joined
/// at a node where three or more meet: a one-way pair splitting off, a fork), the points
/// just past that ribbon's end count too, at its end's surface: without them the two
/// profiles, each fitted to its own ground samples, could meet metres apart at the shared
/// node.
fn find_pins(t: &SceneTerrain, p: &[P2], y: &[f64], keep: &dyn Fn(usize) -> bool) -> Vec<(usize, f64)> {
    let mut pins = Vec::new();
    for (i, q) in p.iter().enumerate() {
        for h in t.hits(q[0], q[1]).into_iter().flatten() {
            if h.gap == u16::MAX && h.d.abs() <= h.lat.formation(h.d) && h.beyond <= END_PIN && keep(h.road) {
                // (On a kerbed side: the carriageway level carried across, not the kerb.)
                let d = if h.lat.pavement(h.d) > 0.0 { h.d.clamp(-h.lat.hw[0], h.lat.hw[1]) } else { h.d };
                let target = t.centre_y(h.road, h.seg, h.t) + h.lat.offset(d);
                pins.push((i, target - y[i]));
                break;
            }
        }
    }
    pins
}

/// Apply pin corrections to a profile: interpolated between pins, faded over 40 m beyond
/// the first / last pin (around a ring: interpolated across its ends), smoothed (σ 3 m);
/// `dy` recomputed.
fn apply_pins(y: &mut [f64], dy: &mut [f64], pins: &[(usize, f64)], ring: bool) {
    let n = y.len();
    let m = n - 1;
    if !pins.is_empty() {
        let mut corr = vec![0.0; n];
        let (f, last) = (pins[0], pins[pins.len() - 1]);
        for (i, c) in corr.iter_mut().enumerate() {
            *c = if ring && (i <= f.0 || i >= last.0) {
                let span = (f.0 + m - last.0).max(1) as f64;
                let u = if i >= last.0 { (i - last.0) as f64 } else { (i + m - last.0) as f64 };
                last.1 + (f.1 - last.1) * (u / span).min(1.0)
            } else if i <= f.0 {
                f.1 * (1.0 - smoothstep((f.0 - i) as f64 / 40.0))
            } else if i >= last.0 {
                last.1 * (1.0 - smoothstep((i - last.0) as f64 / 40.0))
            } else {
                let k = pins.partition_point(|x| x.0 <= i);
                let (a, b) = (pins[k - 1], pins[k.min(pins.len() - 1)]);
                if b.0 == a.0 { a.1 } else { a.1 + (b.1 - a.1) * (i - a.0) as f64 / (b.0 - a.0) as f64 }
            };
        }
        let corr = if ring {
            let mut c = gauss_ring(&corr[..m], 3.0);
            c.push(c[0]);
            c
        } else {
            line::gauss(&corr, 3.0)
        };
        for i in 0..n {
            y[i] += corr[i];
        }
    }
    if ring || !pins.is_empty() {
        for i in 0..n {
            let (a, b) = if ring { ((i + m - 1) % m, (i + 1) % m) } else { (i.saturating_sub(1), (i + 1).min(n - 1)) };
            let span = if ring { 2.0 } else { (b - a) as f64 };
            dy[i] = (y[b] - y[a]) / span;
        }
    }
}

/// How far past an earlier ribbon's end a link's points are still pinned to it [m].
const END_PIN: f64 = 3.0;

/// A link or side road ribbon.
struct Link {
    road: Road,
    profile: road::Profile,
    tunnels: Vec<(f64, f64, String)>,
    bridges: Vec<(f64, f64, String)>,
    barrier: Option<f64>,
    pins: usize,
}

/// A scene holding only these roads (to locate points on them while baking).
fn roads_scene(base: &Scene, roads: &[Road]) -> Scene {
    Scene { roads: roads.to_vec(), trees: Vec::new(), ..base.clone() }
}

fn build_link(l: &network::LinkLine, dem: &input::Dem, ortho: &input::Ortho, prev: &SceneTerrain, spec: &Spec) -> Option<Link> {
    let mut pts = line::smooth_pts(&line::resample(&l.pts, 1.0), 3.0, true);
    let keep = l.cut.map(|c| c + spec.runout);
    if let Some(k) = keep {
        pts.truncate((k as usize + 1).min(pts.len()));
    }
    if pts.len() < 10 {
        return None;
    }
    let (p, nrm) = road::frame(&pts);
    let n = p.len();
    let span = |a: f64, b: f64| ((a.round() as usize).min(n - 1), (b.round() as usize).min(n - 1));
    let clip = |v: &[(f64, f64, String)]| -> Vec<(f64, f64, String)> {
        v.iter().filter(|r| r.0 < (n - 1) as f64).map(|r| (r.0, r.1.min((n - 1) as f64), r.2.clone())).collect()
    };
    let tunnels = clip(&l.tunnels);
    let bridges = clip(&l.bridges);
    let spans: Vec<(usize, usize)> = tunnels.iter().chain(&bridges).map(|r| span(r.0, r.1)).collect();
    let mut prof = road::profile_with(dem, &p, &nrm, 0.10, &spans);
    // Pins to the earlier ribbons (see `find_pins`, `apply_pins`).
    let lanes = l.lanes.max(1) as f64;
    let pins = find_pins(prev, &p, &prof.y, &|_| true);
    // A closed ring (a roundabout drawn as its own way): the profile is periodic, so the
    // ring has no step where its two ends meet; pins are interpolated around the ring.
    let ring = is_ring(&p);
    if ring {
        let m = n - 1;
        let delta = prof.y[m] - prof.y[0];
        for (i, y) in prof.y.iter_mut().enumerate() {
            *y -= delta * i as f64 / m as f64;
        }
        let y = gauss_ring(&prof.y[..m], 4.0);
        prof.y[..m].copy_from_slice(&y);
        prof.y[m] = prof.y[0];
    }
    apply_pins(&mut prof.y, &mut prof.dy, &pins, ring);
    let (lo, hi, def) = if l.oneway { (lanes * 3.5 + 0.5, lanes * 3.75 + 2.5, lanes * 3.5 + 1.5) } else { (lanes * 3.0 + 1.0, lanes * 3.75 + 3.0, lanes * 3.5 + 1.0) };
    let mut raw_w = road::ortho_widths(ortho, &p, &nrm);
    for &(a, b) in &spans {
        for w in raw_w.iter_mut().take(b + 1).skip(a) {
            *w = f64::NAN;
        }
    }
    let width = road::smooth_width(&raw_w, 25, lo, hi, def);
    let hw: Vec<[f64; 2]> = width.iter().map(|w| [0.5 * w, 0.5 * w]).collect();
    let kappa = line::gauss(&line::curvature(&p, 1.0), 2.0);
    let (crown, slope) = road::crossfall(&kappa);
    let mut flag = vec![0u8; n];
    road::solid_in_curves(&kappa, &mut flag);
    let barrier = l.cut;
    for (i, f) in flag.iter_mut().enumerate() {
        if l.oneway {
            *f |= flags::NO_CENTRE;
        }
        if l.no_overtaking {
            *f |= flags::SOLID_CENTRE;
        }
        if barrier.is_some_and(|b| i as f64 > b) {
            *f |= flags::CLOSED;
        }
    }
    let median = vec![0.0; n];
    let samples = road::samples(&p, &nrm, &prof.y, &prof.dy, &hw, &crown, &slope, &median, &flag);
    let name = if l.name.is_empty() { if l.class.ends_with("_link") { "slip road".to_string() } else { format!("{} road", l.class) } } else { l.name.clone() };
    let kind = if l.class.ends_with("_link") { RoadKind::Link } else { RoadKind::Side };
    Some(Link {
        road: Road { name, kind, osm: l.ways.clone(), lanes: l.lanes, oneway: l.oneway, samples },
        profile: prof,
        tunnels,
        bridges,
        barrier,
        pins: pins.len(),
    })
}

/// Guard rails where the ground falls away more than 1.5 m within 4 m of the formation
/// edge, at 0.4 m outside the asphalt. `skip(s, side)` excludes junction mouths etc.
fn guard_rails(t: &SceneTerrain, road: usize, skip: &dyn Fn(f64, i32) -> bool) -> (Vec<Line3>, f64) {
    let ss = t.samples(road);
    let mut out = Vec::new();
    let mut total = 0.0;
    for side in [-1i32, 1] {
        let sd = side as f64;
        let k = if side < 0 { 0 } else { 1 };
        let cand: Vec<bool> = ss
            .iter()
            .map(|s| {
                if s.flags & flags::CLOSED != 0 || skip(s.s, side) {
                    return false;
                }
                let e = s.hw[k] + s.verge;
                let pe = [s.p[0] + sd * e * s.n[0], s.p[1] + sd * e * s.n[1]];
                let po = [s.p[0] + sd * (e + 4.0) * s.n[0], s.p[1] + sd * (e + 4.0) * s.n[1]];
                t.height(pe[0], pe[1]) - t.height(po[0], po[1]) > 1.5
            })
            .collect();
        // Close gaps up to 12 m, drop runs under 16 m, extend 4 m at each end.
        let n = cand.len();
        let mut on = cand.clone();
        let mut i = 0;
        while i < n {
            if !on[i] {
                let j = (i..n).find(|&j| on[j]).unwrap_or(n);
                if i > 0 && j < n && j - i <= 12 {
                    for v in on.iter_mut().take(j).skip(i) {
                        *v = true;
                    }
                }
                i = j;
            } else {
                i += 1;
            }
        }
        let mut runs = Vec::new();
        let mut i = 0;
        while i < n {
            if on[i] {
                let j = (i..n).find(|&j| !on[j]).unwrap_or(n);
                if j - i >= 16 {
                    runs.push((i.saturating_sub(4), (j + 4).min(n)));
                }
                i = j;
            } else {
                i += 1;
            }
        }
        for (a, b) in runs {
            let mut pts = Vec::new();
            for s in &ss[a..b] {
                if s.flags & flags::CLOSED != 0 || skip(s.s, side) {
                    continue;
                }
                let d = sd * (s.hw[k] + 0.4);
                let p = [s.p[0] + d * s.n[0], s.p[1] + d * s.n[1]];
                pts.push([p[0], t.height(p[0], p[1]), p[1]]);
            }
            if pts.len() >= 2 {
                total += pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2])).sum::<f64>();
                out.push(Line3 { pts });
            }
        }
    }
    (out, total)
}

/// A barrier across a road at distance `s` (points every metre across the formation).
fn barrier_line(t: &SceneTerrain, road: usize, s: f64) -> Line3 {
    let ss = t.samples(road);
    let i = (s.round() as usize).min(ss.len() - 1);
    let smp = &ss[i];
    let (a, b) = (-(smp.hw[0] + smp.verge + 0.5), smp.hw[1] + smp.verge + 0.5);
    let n = ((b - a) / 1.0).ceil() as usize;
    // Never onto another ribbon's asphalt (+0.5 m): where the road ends beside another
    // (a link running alongside the route) the barrier stops short of it. The run
    // through this road's centre is kept.
    let on_other = |p: [f64; 2]| {
        (0..t.road_count()).filter(|&r| r != road).any(|r| {
            t.locate(r, p[0], p[1]).is_some_and(|h| {
                let q = &t.samples(r)[(h.s.round().max(0.0) as usize).min(t.samples(r).len() - 1)];
                h.beyond <= 0.0 && q.flags & flags::CLOSED == 0 && h.d.abs() <= if h.d < 0.0 { q.hw[0] } else { q.hw[1] } + 0.5
            })
        })
    };
    let ds: Vec<f64> = (0..=n).map(|k| a + (b - a) * k as f64 / n as f64).collect();
    let free: Vec<bool> = ds.iter().map(|&d| !on_other([smp.p[0] + d * smp.n[0], smp.p[1] + d * smp.n[1]])).collect();
    let mid = ds.iter().enumerate().min_by(|x, y| x.1.abs().total_cmp(&y.1.abs())).map_or(0, |m| m.0);
    let (mut lo, mut hi) = (mid, mid);
    while lo > 0 && free[lo - 1] {
        lo -= 1;
    }
    while hi < n && free[hi + 1] {
        hi += 1;
    }
    let pts = ds[lo..=hi]
        .iter()
        .map(|&d| {
            let p = [smp.p[0] + d * smp.n[0], smp.p[1] + d * smp.n[1]];
            [p[0], t.height(p[0], p[1]), p[1]]
        })
        .collect();
    Line3 { pts }
}

pub fn bake_with(dir: &Path, spec: &Spec) -> Result<Baked, String> {
    bake_opts(dir, spec, None)
}

/// Bake with the lidar tiles taken from `lidar` (holding `dtm/` and `dsm_first/`) instead of
/// the folders the manifest names.
pub fn bake_opts(dir: &Path, spec: &Spec, lidar: Option<&Path>) -> Result<Baked, String> {
    bake_with_options(dir, spec, &Options { lidar, ..Default::default() })
}

/// What a bake takes besides the data folder and the scene's spec.
#[derive(Default)]
pub struct Options<'a> {
    /// The lidar tiles from this folder (holding `dtm/` and `dsm_first/`) instead of the
    /// folders the manifest names.
    pub lidar: Option<&'a Path>,
    /// Bake only this region (`region`), written under its own scene name.
    pub region: Option<region::Region>,
    /// A region bake: the full scene baked before, for what a region cannot make the same
    /// from its own data (the railway's level, a profile over the whole line).
    pub reference: Option<&'a Path>,
    /// The scene's feature file (`feature_file`) instead of `features/<scene>.ron`.
    pub features: Option<&'a Path>,
    /// Where the orthophoto measurements come from (the tiles, the cache: `ocache`).
    pub ortho: ocache::CacheOptions,
    /// The raw inputs read by an earlier bake of the same data (`m7-bake --watch`): each
    /// bake takes fresh copies, so it gives the same bytes as one reading them itself.
    pub inputs: Option<&'a InputCache>,
}

/// The OSM extracts and the lidar as read from the data folder, kept between the bakes of
/// a watch (`m7-bake --watch`), so a pass after an edit of the feature file skips reading
/// them. Each bake gets copies (it edits them: the made-up ways join the OSM ways, the
/// streets under short railway decks are dug into the terrain model). The lidar is kept
/// for the window it was read for (a region's cut); a change of the OSM files or the
/// window needs a new cache.
#[derive(Default)]
pub struct InputCache {
    osm: std::sync::Mutex<Option<(Vec<input::Way>, Vec<input::Node>)>>,
    lidar: std::sync::Mutex<Option<([f64; 4], String, String, input::Lidar)>>,
}

impl InputCache {
    /// Forget what was read (the data folder changed).
    pub fn clear(&self) {
        *self.osm.lock().unwrap() = None;
        *self.lidar.lock().unwrap() = None;
    }

    fn osm(&self, dir: &Path, frame: &LocalFrame) -> Result<(Vec<input::Way>, Vec<input::Node>), String> {
        let mut g = self.osm.lock().unwrap();
        if g.is_none() {
            *g = Some(input::read_osm_all(dir, frame)?);
        }
        Ok(g.clone().unwrap())
    }

    fn lidar(&self, dir: &Path, frame: &LocalFrame, m: &input::Manifest) -> Result<input::Lidar, String> {
        let mut g = self.lidar.lock().unwrap();
        let fits = |c: &([f64; 4], String, String, input::Lidar)| c.0 == m.bbox && c.1 == m.dtm_dir && c.2 == m.dsm_dir;
        if !g.as_ref().is_some_and(fits) {
            *g = Some((m.bbox, m.dtm_dir.clone(), m.dsm_dir.clone(), input::read_lidar(dir, frame, m)?));
        }
        Ok(g.as_ref().unwrap().3.clone())
    }
}

pub fn bake_with_options(dir: &Path, spec: &Spec, o: &Options) -> Result<Baked, String> {
    let t_start = std::time::Instant::now();
    let prog = |what: &str| eprintln!("m7-bake [{:7.1} s] {what}", t_start.elapsed().as_secs_f64());
    let mut m = input::read_manifest(dir)?;
    input::check_osm_content(dir, &m)?;
    if let Some(l) = o.lidar {
        m.dtm_dir = l.join("dtm").to_string_lossy().into_owned();
        m.dsm_dir = l.join("dsm_first").to_string_lossy().into_owned();
    }
    let frame = LocalFrame { origin: m.origin_utm, zone: m.zone };
    let (mut ways, mut nodes) = match o.inputs {
        Some(c) => c.osm(dir, &frame)?,
        None => input::read_osm_all(dir, &frame)?,
    };
    // The landmarks' made-up ways (Torre Selichente's drive), built as the spec's streets.
    let (feats, feats_from) = feature_file::for_bake(spec.name, o.features)?;
    eprintln!("m7-bake: hand-placed features from {feats_from}");
    let lm = feats.landmarks.as_ref();
    let made_up = match lm {
        Some(lm) => landmarks::ways(lm, &ways, spec.route_ref),
        None => Vec::new(),
    };
    let named: Vec<u64> = spec.streets.iter().copied().chain(made_up.iter().map(|w| w.id)).collect();
    ways.extend(made_up);
    // A region bake: the route made from every way (as in the full bake), then the inputs
    // cut to the region and its margin.
    let (early_route, grid_at) = match &o.region {
        Some(r) => {
            prog("region: the route, cutting the inputs");
            let rt = network::route(&ways, spec.route_ref, spec.route_skip)?;
            let b = r.grown(region::TERRAIN_MARGIN);
            let at = region::crop_manifest(&mut m, &frame, b)?;
            region::crop_osm(&mut ways, &mut nodes, b, &rt.0.ways);
            (Some(rt), at)
        }
        None => (None, (0, 0)),
    };
    prog("reading the lidar");
    let mut lidar = match o.inputs {
        Some(c) => c.lidar(dir, &frame, &m)?,
        None => input::read_lidar(dir, &frame, &m)?,
    };
    // (Before anything reads the ground model: the streets under short railway decks.)
    let underpasses = {
        // (within reach of a place without an outline; inside the outline of one with it)
        let centres: Vec<(P2, f64)> = spec.areas.iter().filter(|a| a.outline.drawn().is_empty()).map(|a| (frame.latlon_to_local(a.latlon[0], a.latlon[1]), a.radius + a.grow)).collect();
        let outlined: Vec<network::AreaShape> = spec.areas.iter().filter(|a| !a.outline.drawn().is_empty()).map(|a| area_shape(&ways, &frame, a)).collect();
        ground::rail_underpasses(&mut lidar.dtm, &ways, &|p| centres.iter().any(|(c, r)| line::dist(*c, p) < *r) || outlined.iter().any(|a| a.contains(p)))
    };
    let (dem, dsm, tiles) = (&lidar.dtm, lidar.dsm.as_ref(), &lidar.tiles);
    prog("reading the orthophotos");
    let (ortho, ortho_note) = input::Ortho::open(dir, &frame, &m, spec.name, o.region.as_ref().map(|r| r.bbox), &o.ortho)?;
    eprintln!("m7-bake: {ortho_note}");
    let mut report = Vec::new();
    if let Some(r) = &o.region {
        report.push(format!(
            "REGION BAKE of {} (not the full scene): x {:.0}..{:.0}, z {:.0}..{:.0}; inputs cut {:.0} m beyond it, roads {:.0} m beyond it",
            spec.name, r.bbox[0], r.bbox[2], r.bbox[1], r.bbox[3], region::TERRAIN_MARGIN, region::ROUTE_MARGIN
        ));
    }
    // (a region bake's reference: the full scene's railway, its level along the lines)
    let ref_rail: Vec<Vec<[f64; 3]>> = match (&o.region, o.reference) {
        (Some(_), Some(p)) => {
            let s = crate::format::Scene::load(p).map_err(|e| format!("reference {}: {e}", p.display()))?;
            report.push(format!("region: the railway's level from the reference {} ({} lines)", p.display(), s.railway.len()));
            s.railway.into_iter().map(|l| l.pts).collect()
        }
        (Some(_), None) => {
            eprintln!("m7-bake: no reference scene: the railway's profile is made over the region's stretch only (it differs from the full scene's)");
            report.push("region: no reference scene: the railway's profile made over the region's stretch only".into());
            Vec::new()
        }
        _ => Vec::new(),
    };
    report.push(format!(
        "lidar: {} terrain-model tiles ({}){}",
        tiles.iter().filter(|t| t.contains("DTM")).count(),
        m.dtm_dir,
        if dsm.is_some() { format!(", {} surface-model tiles ({})", tiles.iter().filter(|t| !t.contains("DTM")).count(), m.dsm_dir) } else { ", no surface model".into() }
    ));
    report.push(format!("  {}", lidar.note));
    report.extend(underpasses);

    prog("cleaning the terrain model");
    // Ground.
    let coast = ground::coastline(&ways);
    prog("reading the panorama model");
    let cop = {
        let r = panorama::PANO_REACH + 2000.0;
        let a = crate::geo::utm_to_latlon(m.bbox[0] - r, m.bbox[1] - r, m.zone);
        let b = crate::geo::utm_to_latlon(m.bbox[2] + r, m.bbox[3] + r, m.zone);
        let mut c = panorama::Copernicus::load(&dir.join(&m.pano_dir), &frame, [a[0].min(b[0]), a[0].max(b[0]), a[1].min(b[1]), a[1].max(b[1])])?;
        if let Some(c) = c.as_mut() {
            let (off, n) = panorama::offset(c, dem, 8);
            c.offset = off;
            report.push(format!("panorama: Copernicus GLO-30 tiles {:?}; lidar - Copernicus median difference {off:+.2} m over {n} land points (applied to the Copernicus heights)", c.files));
        } else {
            report.push(format!("panorama: no Copernicus tiles in {} (lidar holes filled by relaxation, no far field beyond the grid)", m.pano_dir));
        }
        c
    };
    prog("cleaning the terrain model");
    let (mut grid, mut sea, n_sea, n_holes) = ground::clean_dem(&dem, &coast, cop.as_ref());
    report.push(format!(
        "terrain grid {} x {} at {} m; no-data pixels: {} sea (seabed made), {} land holes filled",
        grid.nx, grid.nz, grid.cell, n_sea, n_holes
    ));
    // Lakes and reservoirs, each at its own level; their nodes join the water mask the
    // land cover is made from.
    let waters = water::make(&input::read_water(dir, &frame)?, &mut grid, cop.as_ref(), panorama::PANO_REACH, &mut sea);
    report.extend(waters.report.iter().cloned());
    grid.quantise();

    prog("the route");
    // The route.
    let (route, gaps) = match early_route {
        Some(r) => r,
        None => network::route(&ways, spec.route_ref, spec.route_skip)?,
    };
    for g in &gaps {
        let ll = |p: P2| {
            let u = frame.to_utm(p);
            crate::geo::utm_to_latlon(u[0], u[1], m.zone)
        };
        let (a, b) = (ll(g.from), ll(g.to));
        report.push(format!(
            "{} number gap: from {:.5},{:.5} to {:.5},{:.5}, bridged along {:.0} m of the same class ({} roundabout{}): {}",
            spec.route_ref, a[0], a[1], b[0], b[1], g.len, g.roundabouts, if g.roundabouts == 1 { "" } else { "s" }, g.names.join(" > ")
        ));
    }
    let main = build_main(&route, &dem, dsm, &ortho, spec, &frame, o.region.as_ref().map(|r| (r.grown(region::ROUTE_MARGIN), r.grown(region::TERRAIN_MARGIN))))?;
    prog("land cover");
    let mut cover = ground::cover(&grid, &sea, &ortho, 4.0);
    let rail_lines = ground::railway(&ways, &grid);
    let main_pts: Vec<P2> = main.samples.iter().map(|s| s.p).collect();
    let open_pts: Vec<P2> = main.samples.iter().filter(|s| s.flags & flags::CLOSED == 0).map(|s| s.p).collect();
    // (what is placed by its distance from the route: in a region bake from the whole
    // route's line, as in the full bake)
    let (near_pts, near_open): (&[P2], &[P2]) = match &main.near {
        Some((a, b)) => (a, b),
        None => (&main_pts, &open_pts),
    };
    let minor_lines = ground::minor_roads(&ways, &grid, near_pts, 350.0);
    for l in &rail_lines {
        ground::paint_cover(&mut cover, l, 2.5, Cover::Ballast);
    }
    for l in &minor_lines {
        ground::paint_cover(&mut cover, l, 2.0, Cover::Paved);
    }

    // (a start on a side road is set once the roads are built: until then the route point
    // nearest to it stands in)
    let (start_i, west) = match spec.start {
        Start::Near { latlon, west } => {
            let i = chain::nearest_index(&main_pts, frame.latlon_to_local(latlon[0], latlon[1]));
            (i.clamp(main.barrier[0] as usize + 60, main.barrier[1] as usize - 60), west)
        }
        Start::On { latlon, .. } => {
            let i = chain::nearest_index(&main_pts, frame.latlon_to_local(latlon[0], latlon[1]));
            (i.clamp(main.barrier[0] as usize + 60, main.barrier[1] as usize - 60), false)
        }
    };
    let origin = main.samples[start_i];
    let start_d = if west { -lane_offset_left(&origin) } else { lane_offset(&origin) };
    let start_p = [origin.p[0] + start_d * origin.n[0], origin.p[1] + start_d * origin.n[1]];
    let tng = if west { [-origin.n[1], origin.n[0]] } else { [origin.n[1], -origin.n[0]] };
    let start_yaw = (-tng[1]).atan2(tng[0]);

    let mut scene = Scene {
        name: o.region.as_ref().map_or(spec.name.into(), |r| r.name.clone()),
        title: o.region.as_ref().map_or(spec.title.into(), |r| r.title.clone()),
        attribution: spec.attribution.iter().map(|s| s.to_string()).collect(),
        notes: Vec::new(),
        zone: m.zone,
        origin_utm: m.origin_utm,
        origin_latlon: m.origin_latlon,
        start: [start_p[0], start_p[1], start_yaw],
        // (a scene with no coastline has no sea)
        sea_level: if coast.is_empty() { crate::format::NO_SEA } else { 0.0 },
        // (the drawing rules of this baker: every scene baked from now on, region bakes too)
        drawing: crate::format::DRAWING,
        waters: waters.list.clone(),
        water: Default::default(),
        grid,
        cover,
        roads: Vec::new(),
        rails: Vec::new(),
        barriers: Vec::new(),
        railway: Vec::new(),
        minor: Vec::new(),
        trees: Vec::new(),
        structures: Vec::new(),
        patches: Vec::new(),
        islands: Vec::new(),
        paint: Vec::new(),
        buildings: Vec::new(),
        walls: Vec::new(),
        props: Vec::new(),
        scenery: Vec::new(),
        bridge_groups: Vec::new(),
        places: Vec::new(),
        panorama: Default::default(),
        rough: crate::format::RoughSpec::default(),
    };

    prog("links and side roads");
    // Links and side roads: one ribbon each, in priority order, each pinned to the
    // ribbons before it where it runs on them.
    let mut roads = vec![Road { name: spec.route_ref.into(), kind: RoadKind::Main, osm: route.ways.clone(), lanes: 2, oneway: false, samples: main.samples.clone() }];
    let (profile_dips, profile_cut, profile_len) = (main.profile.dips, main.profile.cut, main.profile.y.len());
    let mut profiles = vec![main.profile];
    let mut tagged: Vec<(Vec<(f64, f64, String)>, Vec<(f64, f64, String)>)> = vec![network::route_tagged(&route, &main_pts)];
    let mut barriers: Vec<(usize, f64)> = vec![(0, main.barrier[0]), (0, main.barrier[1])];
    let areas: Vec<network::AreaShape> = spec
        .areas
        .iter()
        .map(|a| area_shape(&ways, &frame, a))
        .collect();
    for (a, sa) in areas.iter().zip(spec.areas) {
        let km2 = a.polys.iter().map(|(r, _)| features::area_ccw(r).abs()).sum::<f64>() / 1e6;
        report.push(match sa.outline {
            spec::Outline::Residential => format!("drivable area {}: {} landuse=residential polygons ({:.2} km2) grown by {:.0} m", a.name, a.polys.len(), km2, sa.grow),
            spec::Outline::Circle => format!("drivable area {}: a circle of {:.0} m round the place ({:.2} km2) grown by {:.0} m", a.name, sa.radius, km2, sa.grow),
            spec::Outline::Drawn(p) => format!("drivable area {}: its drawn outline ({} points, {km2:.2} km2) grown by {:.0} m", a.name, p.len(), sa.grow),
        });
    }
    let arms: Vec<network::ArmEnds> = spec
        .arms
        .iter()
        .map(|a| network::ArmEnds { name: a.name.into(), road_ref: a.road_ref.into(), ends: [frame.latlon_to_local(a.ends[0][0], a.ends[0][1]), frame.latlon_to_local(a.ends[1][0], a.ends[1][1])] })
        .collect();
    let mut lines = network::links(&ways, &route, near_open, 25.0, spec.reach, &areas, &named, &arms)?;
    if !arms.is_empty() {
        let on: Vec<&network::LinkLine> = lines.iter().filter(|l| l.arm > 0.0).collect();
        report.push(format!(
            "arms ({}): {} ribbons with {:.0} m on them",
            arms.iter().map(|a| format!("{} {}", a.road_ref, a.name)).collect::<Vec<_>>().join(", "),
            on.len(),
            on.iter().map(|l| l.arm).sum::<f64>()
        ));
    }
    if let Some(r) = &o.region {
        let n = region::clip_lines(&mut lines, r.grown(region::ROUTE_MARGIN), spec.runout);
        report.push(format!("region: {n} links and streets cut at the edge of the region's road margin"));
    }
    let facades = street::Facades::new(&ways);
    if !areas.is_empty() {
        let (nar, into) = street::fit_route(&mut roads[0].samples, &facades, &|p| areas.iter().any(|a| a.contains(p)));
        report.push(format!("{} through the drivable areas: {nar} m narrowed to the façades (verge, then carriageway down to 3 m a side), {into} m still reaching into a footprint", spec.route_ref));
    }
    // Street junction nodes: OSM points two or more street lines share (`network::key`).
    // A street is joined to the streets it shares a node with (and to the route if it
    // shares one with it); at a node only streets meet, all of them are pinned to one
    // height there (the mean of their own profiles), so they meet level.
    let line_keys: Vec<std::collections::BTreeSet<(i64, i64)>> = lines.iter().map(|l| l.pts.iter().map(|p| network::key(*p)).collect()).collect();
    let route_keys: std::collections::HashSet<(i64, i64)> = route.pieces.iter().flat_map(|w| w.pts.iter().map(|p| network::key(*p))).collect();
    let mut node_lines: std::collections::BTreeMap<(i64, i64), Vec<usize>> = std::collections::BTreeMap::new();
    for (li, ks) in line_keys.iter().enumerate() {
        for k in ks {
            node_lines.entry(*k).or_default().push(li);
        }
    }
    let on_route: Vec<bool> = line_keys.iter().map(|ks| ks.iter().any(|k| route_keys.contains(k))).collect();
    let lines_joined = |a: usize, b: usize| !lines[a].street || !lines[b].street || line_keys[a].iter().any(|k| line_keys[b].contains(k));
    let node_height: std::collections::BTreeMap<(i64, i64), (P2, f64)> = {
        let nats: Vec<Option<street::Natural>> = lines.iter().map(|l| if l.street { street::natural(l, &dem, spec.runout, &facades) } else { None }).collect();
        let mut out = std::collections::BTreeMap::new();
        for (k, ls) in &node_lines {
            if ls.len() < 2 || route_keys.contains(k) || ls.iter().any(|&li| !lines[li].street) {
                continue;
            }
            let q = lines[ls[0]].pts.iter().copied().find(|p| network::key(*p) == *k).unwrap();
            let hs: Vec<f64> = ls.iter().filter_map(|&li| nats[li].as_ref().and_then(|n| street::nearest_index(&n.p, q, 3.0).map(|i| n.prof.y[i]))).collect();
            if hs.len() >= 2 {
                out.insert(*k, (q, hs.iter().sum::<f64>() / hs.len() as f64));
            }
        }
        out
    };
    // The line each ribbon was built from (None: the route).
    let mut ribbon_line: Vec<Option<usize>> = vec![None];
    let pin_profile = |prev: &SceneTerrain, p: &[P2], prof: &mut road::Profile, ring: bool, hard: &[(usize, f64)], keep: &dyn Fn(usize) -> bool| -> Vec<usize> {
        let mut pins = find_pins(prev, p, &prof.y, keep);
        pins.retain(|x| !hard.iter().any(|h| h.0 == x.0));
        pins.extend(hard.iter().map(|&(i, h)| (i, h - prof.y[i])));
        pins.sort_by(|a, b| a.0.cmp(&b.0));
        if ring {
            let m = p.len() - 1;
            let delta = prof.y[m] - prof.y[0];
            for (i, y) in prof.y.iter_mut().enumerate() {
                *y -= delta * i as f64 / m as f64;
            }
            let y = gauss_ring(&prof.y[..m], 4.0);
            prof.y[..m].copy_from_slice(&y);
            prof.y[m] = prof.y[0];
        }
        apply_pins(&mut prof.y, &mut prof.dy, &pins, ring);
        pins.iter().map(|x| x.0).collect()
    };
    let mut street_stats = street::WidthStats::default();
    let mut street_walls: Vec<crate::format::Wall> = Vec::new();
    // (the ribbon each of `street_walls` stands beside)
    let mut wall_owner: Vec<usize> = Vec::new();
    // The railway bridges' abutment walls over the streets with their banks' normals,
    // banked again once the railway has shaped the ground (`underpass::bank_behind`).
    let mut abut_again: (Vec<crate::format::Wall>, Vec<Vec<P2>>) = (Vec::new(), Vec::new());
    let mut street_grades: Vec<(f64, String, f64)> = Vec::new();
    for l in &lines {
        let prev = SceneTerrain::new(&roads_scene(&scene, &roads));
        let link = if l.street {
            let li = lines.iter().position(|x| std::ptr::eq(x, l)).unwrap();
            let joined = |r: usize| match ribbon_line.get(r).copied().flatten() {
                None => r != 0 || on_route[li],
                Some(lj) => lines_joined(li, lj),
            };
            let nodes: Vec<(P2, f64)> = line_keys[li].iter().filter_map(|k| node_height.get(k).copied()).collect();
            let ctx = street::Context { joined: &joined, nodes };
            let Some(st) = street::build(l, &ways, &dem, &ortho, &prev, spec.runout, &facades, &pin_profile, &ctx) else { continue };
            let w = &st.stats;
            report.push(format!(
                "street ribbon {}: {} ({}), widths tagged / measured / default {} / {} / {} m, narrowed by facades {} m, {} m into footprints, pavement {:.0} m, stone {} m, max gradient {:.1} % at s {:.0}",
                roads.len(),
                st.road.name,
                if l.oneway { "one-way" } else { "two-way" },
                w.tagged,
                w.measured,
                w.defaulted,
                w.narrowed,
                w.intrusion,
                w.pavement,
                w.stone,
                100.0 * st.grade.0,
                st.grade.1
            ));
            street_stats.tagged += w.tagged;
            street_stats.measured += w.measured;
            street_stats.defaulted += w.defaulted;
            street_stats.narrowed += w.narrowed;
            street_stats.intrusion += w.intrusion;
            street_stats.raised += w.raised;
            street_stats.shifted += w.shifted;
            street_stats.pavement += w.pavement;
            street_stats.stone += w.stone;
            street_grades.push((st.grade.0, st.road.name.clone(), st.grade.1));
            if st.trimmed[0] + st.trimmed[1] > 0.0 || !st.walls.is_empty() || st.nodes > 0 {
                report.push(format!(
                    "  {}: {} junction node{} pinned to a common height, tightest vertical curve after the pins {:.0} m{}{}",
                    st.road.name,
                    st.nodes,
                    if st.nodes == 1 { "" } else { "s" },
                    st.min_vr,
                    if st.trimmed[0] + st.trimmed[1] > 0.0 { format!(", ends cut back {:.0} / {:.0} m (start / end) off a street they do not meet, or a dead end past a pinch or off a wall", st.trimmed[0], st.trimmed[1]) } else { String::new() },
                    if st.walls.is_empty() { String::new() } else { format!(", {} wall{} ({:.0} m) against a street it passes at another height", st.walls.len(), if st.walls.len() == 1 { "" } else { "s" }, st.walls.iter().map(|w| line::length(&w.pts)).sum::<f64>()) }
                ));
            }
            for (q, r) in &st.tight {
                report.push(format!("  {}: bend of radius {:.1} m at ({:.0}, {:.0}) left tighter than {:.0} m (the façades leave no room to ease it)", st.road.name, r, q[0], q[1], street::R_MIN));
            }
            for (q, len, gap) in &st.pinches {
                report.push(format!("  {}: façades {:.2} m apart at ({:.0}, {:.0}) for {:.0} m: the street keeps {:.1} m and reaches into them", st.road.name, gap, q[0], q[1], len, 2.0 * street::MIN_HALF));
            }
            wall_owner.extend(std::iter::repeat_n(roads.len(), st.walls.len()));
            street_walls.extend(st.walls);
            Link { road: st.road, profile: st.profile, tunnels: st.tunnels, bridges: st.bridges, barrier: st.barrier, pins: st.pins }
        } else {
            let Some(link) = build_link(l, &dem, &ortho, &prev, spec) else { continue };
            link
        };
        let ri = roads.len();
        report.push(format!(
            "ribbon {ri}: {} ({}, {} lane{}, {}), OSM ways {:?}, {:.0} m{}, {} m pinned to earlier ribbons{}",
            link.road.name,
            l.class,
            l.lanes,
            if l.lanes == 1 { "" } else { "s" },
            if l.oneway { "one-way" } else { "two-way" },
            l.ways,
            link.road.samples.len() as f64 - 1.0,
            link.barrier.map(|b| format!(", barrier at {b:.0} m (reach {:.0} m from the route)", spec.reach)).unwrap_or_default(),
            link.pins,
            if link.tunnels.is_empty() { String::new() } else { format!(", tunnel {:?}", link.tunnels.iter().map(|t| format!("{} {:.0}-{:.0} m", t.2, t.0, t.1)).collect::<Vec<_>>()) }
        ));
        if let Some(b) = link.barrier {
            barriers.push((ri, b));
        }
        ribbon_line.push(Some(lines.iter().position(|x| std::ptr::eq(x, l)).unwrap()));
        roads.push(link.road);
        profiles.push(link.profile);
        tagged.push((link.tunnels, link.bridges));
    }
    if !areas.is_empty() {
        let n = roads.iter().filter(|r| r.kind == RoadKind::Street).count();
        let len: f64 = roads.iter().filter(|r| r.kind == RoadKind::Street).map(|r| r.samples.iter().filter(|s| s.flags & flags::CLOSED == 0).count() as f64).sum();
        street_grades.sort_by(|a, b| b.0.total_cmp(&a.0));
        report.push(format!(
            "streets: {n} ribbons, {len:.0} m; asphalt widths per metre: {} tagged, {} measured (orthophoto), {} default; {} m raised to the 3 m minimum, {} m shifted off the mapped centre line away from a facade, {} m narrowed to the facades, {} m still into a footprint; {:.0} m of kerbed pavement; {} m of stone setts; steepest: {}",
            street_stats.tagged,
            street_stats.measured,
            street_stats.defaulted,
            street_stats.raised,
            street_stats.shifted,
            street_stats.narrowed,
            street_stats.intrusion,
            street_stats.pavement,
            street_stats.stone,
            street_grades.iter().take(5).map(|g| format!("{} {:.1} % (s {:.0})", g.1, 100.0 * g.0, g.2)).collect::<Vec<_>>().join(", ")
        ));
    }
    // The walls between streets stop where they would stand on a formation (a street
    // built later, or a junction of the two), not where they stand on their own street's
    // verge or just outside the other's: in a gap under 1 m between the two the wall
    // stands in its middle (before, they stopped within 0.1 m of any formation, and a
    // dead end against a higher street's bank lost its wall there).
    {
        let t = SceneTerrain::new(&roads_scene(&scene, &roads));
        let on = |p: P2, own: usize| t.hits(p[0], p[1]).into_iter().flatten().any(|h| h.road != own && h.beyond == 0.0 && h.gap == u16::MAX && h.d.abs() <= h.lat.formation(h.d));
        let mut kept = Vec::new();
        for (w, own) in street_walls.drain(..).zip(wall_owner.drain(..)) {
            let mut run = crate::format::Wall { pts: Vec::new(), foot: Vec::new(), top: Vec::new(), thick: w.thick, kind: w.kind };
            for i in 0..w.pts.len() {
                if on(w.pts[i], own) {
                    if run.pts.len() >= 3 {
                        kept.push(run.clone());
                    }
                    run.pts.clear();
                    run.foot.clear();
                    run.top.clear();
                } else {
                    run.pts.push(w.pts[i]);
                    run.foot.push(w.foot[i]);
                    run.top.push(w.top[i]);
                }
            }
            if run.pts.len() >= 3 {
                kept.push(run);
            }
        }
        street_walls = kept;
    }
    // Which ribbons may share a junction patch (see `ribbon_line`).
    let joined_r: Vec<Vec<bool>> = (0..roads.len())
        .map(|a| {
            (0..roads.len())
                .map(|b| match (ribbon_line[a], ribbon_line[b]) {
                    (None, None) => true,
                    (None, Some(l)) | (Some(l), None) => !lines[l].street || on_route[l],
                    (Some(x), Some(y)) => lines_joined(x, y),
                })
                .collect()
        })
        .collect();
    // Ends that lie on another ribbon: nothing of the ribbon beyond them.
    {
        let t = SceneTerrain::new(&roads_scene(&scene, &roads));
        let ends: Vec<(usize, usize)> = (1..roads.len()).flat_map(|r| [(r, 0), (r, roads[r].samples.len() - 1)]).collect();
        for (r, i) in ends {
            let p = roads[r].samples[i].p;
            let on = t.hits(p[0], p[1]).into_iter().flatten().any(|h| h.road != r && h.beyond == 0.0 && h.d.abs() <= h.lat.formation(h.d));
            let near_end = (0..roads.len()).any(|q| q != r && [roads[q].samples[0].p, roads[q].samples[roads[q].samples.len() - 1].p].iter().any(|e| line::dist(*e, p) < 3.0));
            if on || near_end {
                roads[r].samples[i].flags |= flags::ATTACHED;
            }
        }
        // Solid centre line on the route within 60 m of where a ribbon joins it.
        let joins: Vec<P2> = (1..roads.len()).flat_map(|r| [roads[r].samples[0].p, roads[r].samples[roads[r].samples.len() - 1].p]).collect();
        for s in roads[0].samples.iter_mut() {
            if joins.iter().any(|j| line::dist(*j, s.p) < 60.0) {
                s.flags |= flags::SOLID_CENTRE;
            }
        }
    }

    prog("structures");
    // Structures.
    let water = structures::waterways(&ways);
    let mut structs = Vec::new();
    for (ri, r) in roads.iter().enumerate() {
        let deck = dsm.map(|d| structures::deck_evidence(&r.samples, dem, d));
        structs.extend(structures::detect(ri as u32, &r.samples, &profiles[ri], &tagged[ri].0, &tagged[ri].1, &water, deck.as_deref()));
    }
    // Road bridges side by side (a junction's fan of ramps, each lane way tagged as a
    // bridge): one structure each group (`structures::road_bridge_groups`).
    {
        let groups = structures::road_bridge_groups(&roads, &structs);
        let mut lines = Vec::new();
        for g in &groups {
            let mut g = g.clone();
            lines.push(structures::merge_road_bridges(&mut roads, &mut structs, &mut g));
            if !g.iter().any(|&k| structs[k].road == 0) {
                scene.bridge_groups.push(g.iter().map(|&k| k as u32).collect());
            }
        }
        report.push(format!("road bridges side by side made one structure: {} groups{}{}", groups.len(), if lines.is_empty() { "" } else { ": " }, lines.join("; ")));
    }
    // Ribbons meeting next to a bridge, where no junction patch fits: one surface.
    report.push(format!("ribbons meeting next to a structure fitted to each other: {}", structures::match_nodes(&mut roads, &structs)));
    if let Start::On { latlon, bearing, way } = spec.start {
        let (start, line) = start_on(&roads, frame.latlon_to_local(latlon[0], latlon[1]), bearing, way)?;
        scene.start = start;
        report.push(line);
    }
    scene.roads = roads;
    scene.structures = structs;
    // The ground under the decks (the motorway's viaducts first: their deck heights come
    // from the ground at their ends, before it changes).
    let net_ids: Vec<u64> = scene.roads.iter().flat_map(|r| r.osm.clone()).collect();
    scene.scenery = structures::motorway_scenery(&ways, &scene.grid, &net_ids, dsm);
    let scenery_before = scene.scenery.len();
    let mut abutment_at: std::collections::HashSet<(usize, usize)> = std::collections::HashSet::new();
    // (the village decks side by side: `structures::deck_groups`)
    let mut deck_groups: Vec<Vec<usize>> = Vec::new();
    if !areas.is_empty() {
        let mut abutments = 0;
        let mut wall_flags: Vec<(usize, usize, u8)> = Vec::new();
        let (decks, clear) = {
            let t = SceneTerrain::new(&scene);
            let on_street = |p: P2| t.hits(p[0], p[1]).iter().flatten().any(|h| t.is_street(h.road) && h.beyond == 0.0 && h.gap == u16::MAX && h.d.abs() <= h.lat.formation(h.d));
            let street_y = |p: P2| on_street(p).then(|| t.height_at(p[0], p[1]));
            structures::rail_bridges(&ways, &scene.grid, dsm, &on_street, &street_y)
        };
        // The embankments beyond the decks' ends: clean banks (before the walls that
        // hold them are fitted to the ground).
        let (mut shaped, mut shaped_max) = (0usize, 0.0f64);
        for d in &decks {
            let (n, m) = ground::shape_embankment(&mut scene.grid, d.pts[0], d.pts[d.pts.len() - 1]);
            shaped += n;
            shaped_max = shaped_max.max(m);
        }
        report.push(format!("railway embankments beside the decks over streets shaped as clean banks: {shaped} ground nodes, changed by up to {shaped_max:.1} m"));
        // A double track's two decks side by side over a street: one deck under both (its
        // abutments along the street continuous, nothing open between the tracks).
        deck_groups = structures::deck_groups(&decks);
        let merged: Vec<crate::format::Scenery> = deck_groups.iter().map(|g| structures::merge_decks(&decks, g)).collect();
        report.push(format!("railway decks over streets side by side made one: {}", deck_groups.iter().filter(|g| g.len() > 1).map(|g| format!("{} decks at ({:.0}, {:.0})", g.len(), decks[g[0]].pts[0][0], decks[g[0]].pts[0][2])).collect::<Vec<_>>().join(", ")));
        // (the abutments stand at the formation's edge: the verge in front of them widened
        // to the shoulder)
        for d in &merged {
            let (a, b) = ([d.pts[0][0], d.pts[0][2]], [d.pts[d.pts.len() - 1][0], d.pts[d.pts.len() - 1][2]]);
            for ri in 0..scene.roads.len() {
                if scene.roads[ri].kind != RoadKind::Street {
                    continue;
                }
                let under: Vec<f64> = scene.roads[ri].samples.iter().filter(|q| features::seg_dist(a, b, q.p) < d.half + 8.0).map(|q| q.s).collect();
                if let (Some(s0), Some(s1)) = (under.first(), under.last()) {
                    // (only where the abutments stand: the wing walls on along the street
                    // stand behind its own verge, no wide tan shoulder there)
                    underpass::widen_verge(&mut scene, ri, *s0 - 1.0, *s1 + 1.0);
                }
            }
        }
        let t = SceneTerrain::new(&scene);
        // Abutments: a wall on each side of every street under a deck, from the street's
        // edge level up to the deck's underside, holding the railway's embankment (the
        // street's cut faces there vertical: wall flags on its samples).
        let first_abutment = street_walls.len();
        let mut abut_bank: Vec<Vec<P2>> = Vec::new();
        let streets: Vec<usize> = (0..scene.roads.len()).filter(|&ri| scene.roads[ri].kind == RoadKind::Street).collect();
        // (one set of walls for all the decks: two tracks' decks side by side over a street
        // share their abutments; per point the nearest deck, its distance less its half
        // width, its underside)
        let deck_at = |p: P2| {
            merged
                .iter()
                .map(|d| {
                    let (dd, y) = structures::deck_point(d, p);
                    (dd, y - d.height)
                })
                .fold((f64::INFINITY, 0.0), |m, x| if x.0 < m.0 { x } else { m })
        };
        let ab = underpass::abutment_walls(&scene, &t, &streets, &|_, _| true, &deck_at, 0.0, 0.0);
        abutments += ab.walls.len();
        street_walls.extend(ab.walls);
        abut_bank.extend(ab.banks);
        wall_flags.extend(ab.flags);
        // (a street's own wall along its edge under a deck, now inside the widened verge,
        // gives way to the abutment that stands behind it)
        let abut: Vec<crate::format::Wall> = street_walls[first_abutment..].to_vec();
        let near_abutment = |p: P2| abut.iter().any(|w| w.pts.windows(2).any(|s| features::seg_dist(s[0], s[1], p) < 1.0));
        let mut kept = Vec::new();
        let mut dropped = 0usize;
        for w in street_walls.drain(..first_abutment) {
            let mut run = crate::format::Wall { pts: Vec::new(), foot: Vec::new(), top: Vec::new(), thick: w.thick, kind: w.kind };
            for i in 0..w.pts.len() {
                if near_abutment(w.pts[i]) {
                    dropped += 1;
                    if run.pts.len() >= 2 {
                        kept.push(run.clone());
                    }
                    run.pts.clear();
                    run.foot.clear();
                    run.top.clear();
                } else {
                    run.pts.push(w.pts[i]);
                    run.foot.push(w.foot[i]);
                    run.top.push(w.top[i]);
                }
            }
            if run.pts.len() >= 2 {
                kept.push(run);
            }
        }
        let first_abutment = kept.len();
        kept.extend(street_walls.drain(..));
        street_walls = kept;
        report.push(format!("street walls under the railway decks giving way to their abutments: {dropped} points"));
        let (cut, fill) = underpass::bank_behind(&mut scene.grid, &street_walls[first_abutment..], &abut_bank, &|_| true);
        abut_again = (street_walls[first_abutment..].to_vec(), abut_bank.clone());
        report.push(format!("railway bridge abutments: ground behind them cut to a 1:1 bank from their tops at {} nodes (up to {:.1} m), raised to their tops at {} nodes (up to {:.1} m)", cut.0, cut.1, fill.0, fill.1));
        report.push(format!(
            "railway bridges over streets: {} ({})",
            decks.len(),
            clear.iter().map(|(id, c, l, li, mh, from, rail, st)| format!("way {id}: clearance from the ends' line {c:.1} m, lidar over the street {}, rail level {} over street {} (0.9 m deck: {}), OSM maxheight {}: {:.1} m ({from}, deck moved {l:+.1} m)", li.map_or("-".into(), |v| format!("{v:.1} m")), rail.map_or("-".into(), |v| format!("{v:.2} m")), st.map_or("-".into(), |v| format!("{v:.2} m")), rail.zip(*st).map_or("-".into(), |(r, s)| format!("{:.2} m", r - 0.9 - s)), mh.map_or("-".into(), |v| format!("{v:.1} m")), c + l)).collect::<Vec<_>>().join("; ")
        ));
        drop(t);
        for (ri, i, f) in wall_flags {
            scene.roads[ri].samples[i].flags |= f;
            abutment_at.insert((ri, i));
        }
        report.push(format!("railway bridge abutments beside the streets under them: {abutments}"));
        scene.scenery.extend(decks);
    }
    let water = ground::water_courses(&ways);
    // (Not under the railway decks over the streets: their abutments hold the embankment;
    // lowering the ground under the deck's ends left pits there.)
    report.extend(ground::under_decks(&mut scene.grid, &structures::deck_footprints(&scene.roads, &scene.structures, &scene.scenery[..scenery_before]), dsm, &water));
    prog("retaining walls");
    // Retaining walls (they change the cut faces: flags on the samples).
    // (the walls between two streets at different levels: in the junction patches each
    // side keeps its own level up to them)
    let mut walls = std::mem::take(&mut street_walls);
    // Building footprints in the drivable areas (a village wall runs on to a house's corner).
    let footprints: Vec<([f64; 4], Vec<P2>)> = ways
        .iter()
        .filter_map(features::building_shape)
        .filter(|b| b.pts.iter().any(|p| areas.iter().any(|a| a.contains(*p))))
        .map(|b| (b.pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |a, p| [a[0].min(p[0]), a[1].max(p[0]), a[2].min(p[1]), a[3].max(p[1])]), b.pts))
        .collect();
    {
        let t = SceneTerrain::new(&scene);
        for ri in 0..scene.roads.len() {
            let gaps: Vec<[f64; 2]> = scene.structures.iter().filter(|st| st.road as usize == ri && st.kind != StructKind::Culvert).map(|st| st.s).collect();
            let joins: Vec<P2> = (0..scene.roads.len()).filter(|&q| q != ri).flat_map(|q| {
                let ss = &scene.roads[q].samples;
                [ss[0].p, ss[ss.len() - 1].p]
            }).collect();
            let mut ss = scene.roads[ri].samples.clone();
            let design = |i: usize, d: f64| t.design_y(ri, ss_s(&t, ri, i), d);
            // (In a drivable area: walls closer to junctions and other roads, 10 m and 3 m:
            // cuts there are deep and the room narrow, and a cut face fading out in a few
            // metres would stand at 60-75 degrees, or bulge as a bank onto the pavement,
            // without one.)
            let village = |i: usize| {
                let p = scene.roads[ri].samples[i].p;
                areas.iter().any(|a| a.contains(p))
            };
            let skip = |i: usize| {
                let s = &scene.roads[ri].samples[i];
                let (near_join, near_road) = if village(i) { (10.0, 3.0) } else { (40.0, 25.0) };
                gaps.iter().any(|g| s.s > g[0] - 5.0 && s.s < g[1] + 5.0) || joins.iter().any(|j| line::dist(*j, s.p) < near_join)
                    || abutment_at.contains(&(ri, i))
                    || t.hits(s.p[0], s.p[1]).into_iter().flatten().any(|h| h.road != ri && h.beyond == 0.0 && h.d.abs() < h.lat.formation(h.d) + near_road)
            };
            let house = |i: usize, side: f64| {
                let q = &scene.roads[ri].samples[i];
                let k = (side > 0.0) as usize;
                let e = q.hw[k] + q.verge.max(q.kerb[k]);
                [0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0].iter().map(|u| [q.p[0] + side * (e + u) * q.n[0], q.p[1] + side * (e + u) * q.n[1]]).find(|p| {
                    footprints.iter().any(|(bb, pts)| p[0] >= bb[0] && p[0] <= bb[1] && p[1] >= bb[2] && p[1] <= bb[3] && features::inside(pts, *p))
                })
            };
            walls.extend(structures::retaining_walls(&mut ss, &scene.grid, &design, &skip, &village, &house));
            scene.roads[ri].samples = ss;
        }
        for (k, st) in scene.structures.iter().enumerate() {
            if t.bridge_group(k).is_some() {
                continue;
            }
            let ri = st.road as usize;
            walls.extend(structures::structure_walls(&scene.roads[ri].samples, st, &|s, d| t.design_y(ri, s, d)));
        }
        // (a group's parapets along its outer edges only)
        for g in &scene.bridge_groups {
            let g: Vec<usize> = g.iter().map(|&k| k as usize).collect();
            let gd = structures::group_deck(&scene.roads, &scene.structures, &g);
            walls.extend(structures::group_walls(&gd, &|p, y| t.level_height(p[0], p[1], y + 0.3)));
        }
    }
    // The digitised walls between a square and the higher ground beside it (they replace
    // the walls generated along them: one wall in one line), and streets over a lower
    // square: a wall at the step (as between two streets); in the junction patches each
    // side keeps its own level up to them (`junction::LevelWall`).
    let mut squares = digitised_squares(&feats, &frame, dem);
    // (a region bake: only the squares reaching into its terrain; one elsewhere on the route
    // would be paved over no lidar and change the order of the region's patches)
    if let Some(r) = &o.region {
        let b = r.grown(region::TERRAIN_MARGIN);
        squares.retain(|q| {
            let s = q.bbox();
            s[0] <= b[2] && s[1] >= b[0] && s[2] <= b[3] && s[3] >= b[1]
        });
    }
    let mut level_walls: Vec<junction::LevelWall> = Vec::new();
    {
        let t = SceneTerrain::new(&scene);
        let (w, lw, line) = junction::lot_walls(&feats.lot_walls, &frame, &t, &mut scene.roads, &mut scene.grid, &|p| dem.sample(p[0], p[1]), &squares);
        let along = |p: P2| w.iter().any(|d| d.pts.windows(2).any(|sg| features::seg_dist(sg[0], sg[1], p) < 3.0));
        let before = walls.len();
        walls.retain(|g| !(crate::format::wall::holds_ground(g.kind) && g.pts.iter().all(|&p| along(p))));
        report.push(format!("{line} (replacing {} generated walls along them)", before - walls.len()));
        walls.extend(w);
        level_walls.extend(lw);
        let have: Vec<Vec<P2>> = walls.iter().filter(|w| crate::format::wall::holds_ground(w.kind)).map(|w| w.pts.clone()).collect();
        let (w, lw, line) = junction::square_walls(&t, &mut scene.roads, &squares, &have);
        walls.extend(w);
        level_walls.extend(lw);
        report.push(line);
    }
    let n_retaining: f64 = walls.iter().filter(|w| crate::format::wall::holds_ground(w.kind)).map(|w| line::length(&w.pts)).sum();

    // (Before the junction patches: they bake the ground around them.)
    if !areas.is_empty() {
        let t0 = SceneTerrain::new(&scene);
        let line = features::seat_buildings(&mut scene.grid, &t0, &ways, &|p| areas.iter().any(|a| a.contains(p)));
        scene.grid.quantise();
        report.push(line);
    }
    prog("junctions");
    // Junctions.
    let oneway: Vec<bool> = scene.roads.iter().map(|r| r.oneway).collect();
    {
        let t = SceneTerrain::new(&scene);
        let fac = &facades;
        let cut_walls: Vec<Vec<P2>> = walls.iter().filter(|w| crate::format::wall::holds_ground(w.kind) && w.pts.len() >= 2).map(|w| w.pts.clone()).collect();
        let j = junction::build(&t, &ortho, &nodes, &oneway, &|p| fac.inside(p), &|p| areas.iter().any(|a| a.contains(p)), &|a, b| joined_r[a][b], &squares, &level_walls, &cut_walls, &|p| dem.sample(p[0], p[1]));
        report.extend(j.report);
        scene.patches = j.patches;
        scene.islands = j.islands;
        report.push(match lm {
            Some(lm) => landmarks::seafront_gardens(lm, &mut scene.islands),
            None => landmarks::NO_SEAFRONT_GARDENS.to_string(),
        });
        // (no hatching across a wall between two levels: the gore of a ramp leaving the
        // road above lies under its wall)
        let on_wall = |p: &P2| level_walls.iter().any(|w| w.pts.windows(2).any(|sg| features::seg_dist(sg[0], sg[1], *p) < 0.5 * junction::LOT_THICK + 0.5));
        scene.paint = j.paint.into_iter().filter(|p| p.kind != crate::format::paint::HATCH || !p.pts.iter().any(on_wall)).collect();
    }

    prog("rails, barriers, railway, minor roads");
    // The railway: design profile and formation (the fine ground shaped to it, away from
    // the roads' formations), bridges and portals.
    let rail = {
        let t0 = SceneTerrain::new(&scene);
        let rail_decks: Vec<Vec<[f64; 3]>> = scene.scenery[scenery_before..].iter().filter(|sc| sc.kind == crate::format::scenery::VIADUCT).map(|sc| sc.pts.clone()).collect();
        let deck_idx = index::SegIndex::new(rail_decks.iter().map(|d| d.iter().map(|p| [p[0], p[2]]).collect()).collect(), 16.0);
        let fixed = |p: P2| {
            let n = deck_idx.nearest(p, 2.5)?;
            let d = &rail_decks[n.line];
            let (a, b) = (d[n.seg], d[(n.seg + 1).min(d.len() - 1)]);
            Some(a[1] + n.t * (b[1] - a[1]))
        };
        let road_decks: Vec<Vec<P2>> = scene.scenery[..scenery_before]
            .iter()
            .filter(|sc| sc.kind == crate::format::scenery::VIADUCT)
            .map(|sc| sc.pts.iter().map(|p| [p[0], p[2]]).collect())
            .chain(scene.structures.iter().filter(|st| st.kind == StructKind::Bridge).map(|st| scene.roads[st.road as usize].samples.iter().filter(|q| q.s >= st.s[0] && q.s <= st.s[1]).map(|q| q.p).collect()))
            .collect();
        let road_idx = index::SegIndex::new(road_decks, 16.0);
        let g = &scene.grid;
        let (gx0, gz0, gx1, gz1) = (g.x0, g.z0, g.x_max(), g.z_max());
        let inside = |p: P2| p[0] > gx0 + 4.0 && p[0] < gx1 - 4.0 && p[1] > gz0 + 4.0 && p[1] < gz1 - 4.0;
        let road_gap = |p: P2| t0.formation_gap(p[0], p[1]);
        let no_ground = |p: P2| road_idx.within(p, 8.0);
        // (a track across a road at grade - in its asphalt off any structure, at more than
        // 35 degrees to it: a level crossing, the rails' tops flush with the road)
        let crossed = std::cell::RefCell::new(Vec::<P2>::new());
        let crossing = |p: P2, dir: P2| {
            let on = t0.hits(p[0], p[1]).into_iter().flatten().any(|h| {
                let n = t0.samples(h.road)[h.seg].n;
                h.beyond == 0.0 && h.gap == u16::MAX && h.d.abs() < h.lat.asphalt(h.d) && (n[1] * dir[0] - n[0] * dir[1]).abs() < 0.82
            });
            if on {
                crossed.borrow_mut().push(p);
            }
            on.then(|| t0.height_at(p[0], p[1]) - railway::RAIL_TOP)
        };
        let ref_idx = (!ref_rail.is_empty()).then(|| index::SegIndex::new(ref_rail.iter().map(|l| l.iter().map(|p| [p[0], p[2]]).collect()).collect(), 16.0));
        let level = |p: P2| {
            let n = ref_idx.as_ref()?.nearest(p, 1.5)?;
            let l = &ref_rail[n.line];
            let (a, b) = (l[n.seg], l[(n.seg + 1).min(l.len() - 1)]);
            Some(a[1] + n.t * (b[1] - a[1]))
        };
        let r = railway::build(&ways, &mut scene.grid, &inside, &road_gap, &no_ground, &fixed, &crossing, &level);
        // (a junction patch reaching over a portal's cutting: its surface off the paving
        // taken down to the formation there too)
        for (foot, u, y) in railway::portals(&r.lines) {
            for pt in scene.patches.iter_mut() {
                for k in 0..pt.nz {
                    for i in 0..pt.nx {
                        let q = [pt.x0 + pt.cell * i as f64 - foot[0], pt.z0 + pt.cell * k as f64 - foot[1]];
                        let (a, d) = (q[0] * u[0] + q[1] * u[1], (q[1] * u[0] - q[0] * u[1]).abs());
                        let j = k * pt.nx + i;
                        if a >= -railway::PORTAL_APRON && a <= 2.5 && d <= railway::PORTAL_WING + 0.5 && pt.sdf[j] > 1.0 && pt.h[j] as f64 > y {
                            pt.h[j] = y as f32;
                        }
                    }
                }
            }
        }
        let g = &scene.grid;
        let wings = railway::portal_wings(&r.lines, &|p| g.sample(p[0], p[1]), &road_gap);
        let mut at: Vec<P2> = Vec::new();
        for p in crossed.borrow().iter() {
            if at.iter().all(|q| line::dist(*p, *q) > 30.0) {
                at.push(*p);
            }
        }
        report.push(format!(
            "railway: level crossings with the roads (the track across a road's asphalt at grade, rails flush with it): {} at {}",
            at.len(),
            at.iter().map(|p| format!("({:.0}, {:.0})", p[0], p[1])).collect::<Vec<_>>().join(" ")
        ));
        (r, wings)
    };
    let (rail, rail_wings) = rail;
    // (the railway's formation shaping took the banks behind the wing walls down to its
    // embankment's foot along the street, the walls' backs standing bare over a trench:
    // banked again to their tops)
    // (not under the decks themselves: the railway's shaping holds the ground there under
    // their undersides)
    let rail_decks: Vec<(Vec<P2>, f64)> = scene.scenery[scenery_before..]
        .iter()
        .filter(|sc| sc.kind == crate::format::scenery::VIADUCT)
        .map(|sc| (sc.pts.iter().map(|p| [p[0], p[2]]).collect(), sc.half + 1.0))
        .collect();
    let off_decks = |p: P2| !rail_decks.iter().any(|(d, h)| d.windows(2).any(|s| features::seg_dist(s[0], s[1], p) < *h));
    let (cut, fill) = underpass::bank_behind(&mut scene.grid, &abut_again.0, &abut_again.1, &off_decks);
    let (pcut, pfill) = underpass::bank_patches(&mut scene.patches, &scene.grid, &abut_again.0, &abut_again.1, &off_decks);
    report.push(format!(
        "railway bridge abutments, after the railway's ground shaping: ground behind them cut at {} nodes (up to {:.1} m), raised to their tops at {} nodes (up to {:.1} m); junction patches' surfaces off their paving cut at {} nodes (up to {:.1} m), raised at {} (up to {:.1} m)",
        cut.0, cut.1, fill.0, fill.1, pcut.0, pcut.1, pfill.0, pfill.1
    ));
    report.push(format!("railway: wing walls at the tunnel portals: {} ({:.0} m)", rail_wings.len(), rail_wings.iter().map(|w| line::length(&w.pts)).sum::<f64>()));
    report.extend(rail.report.iter().cloned());
    // The decks over village streets re-levelled to the track's profile, and the tops of
    // the abutment walls under them moved with them; then each group of decks side by side
    // made one deck (`structures::merge_decks`), a railway deck over a street
    // (`scenery::RAIL_DECK`) with its ends along the street.
    {
        let lines: Vec<Vec<P2>> = rail.lines.iter().map(|l| l.iter().map(|s| s.p).collect()).collect();
        let ridx = index::SegIndex::new(lines, 16.0);
        let (mut moved, mut walls_moved) = (0.0f64, 0usize);
        let n_village: usize = deck_groups.iter().map(|g| g.len()).sum();
        let village = scenery_before..scenery_before + n_village;
        let old: Vec<crate::format::Scenery> = scene.scenery[village.clone()].to_vec();
        for sc in scene.scenery[village.clone()].iter_mut() {
            for p in sc.pts.iter_mut() {
                if let Some(n) = ridx.nearest([p[0], p[2]], 3.0) {
                    let l = &rail.lines[n.line];
                    let (a, b) = (l[n.seg], l[(n.seg + 1).min(l.len() - 1)]);
                    let y = a.y + n.t * (b.y - a.y);
                    moved = moved.max((y - p[1]).abs());
                    p[1] = y;
                }
            }
        }
        let new: Vec<crate::format::Scenery> = scene.scenery[village.clone()].to_vec();
        let m_old: Vec<crate::format::Scenery> = deck_groups.iter().map(|g| structures::merge_decks(&old, g)).collect();
        let mut m_new: Vec<crate::format::Scenery> = deck_groups.iter().map(|g| structures::merge_decks(&new, g)).collect();
        for w in walls.iter_mut() {
            for (k, q) in w.pts.iter().enumerate() {
                for (mo, mn) in m_old.iter().zip(&m_new) {
                    let (d, yo) = structures::deck_point(mo, *q);
                    if d <= 0.5 && (w.top[k] - (yo - mo.height)).abs() < 0.25 {
                        w.top[k] += structures::deck_point(mn, *q).1 - yo;
                        walls_moved += 1;
                        break;
                    }
                }
            }
        }
        report.push(format!("railway decks over village streets re-levelled to the track by up to {moved:.2} m ({walls_moved} abutment wall points moved with them)"));
        // (the end faces along the street under the deck: its nearest sample's direction)
        for m in m_new.iter_mut() {
            m.kind = crate::format::scenery::RAIL_DECK;
            let (a, b) = ([m.pts[0][0], m.pts[0][2]], [m.pts[1][0], m.pts[1][2]]);
            let street = scene.roads.iter().filter(|r| r.kind == RoadKind::Street).flat_map(|r| r.samples.iter()).filter(|q| features::seg_dist(a, b, q.p) < m.half + 2.0).min_by(|x, y| features::seg_dist(a, b, x.p).total_cmp(&features::seg_dist(a, b, y.p)));
            let dir = street.map(|q| [q.n[1], -q.n[0]]);
            m.ends = Some(underpass::end_faces(&m.pts, &|_| dir));
        }
        report.push(format!(
            "railway decks over village streets: {}",
            m_new.iter().map(|m| format!("({:.0}, {:.0}) {:.0} m long, {:.1} m wide", 0.5 * (m.pts[0][0] + m.pts[1][0]), 0.5 * (m.pts[0][2] + m.pts[1][2]), (m.pts[1][0] - m.pts[0][0]).hypot(m.pts[1][2] - m.pts[0][2]), 2.0 * m.half)).collect::<Vec<_>>().join(", ")
        ));
        scene.scenery.splice(village, m_new);
    }
    {
        let g = &scene.grid;
        let (sc, rep) = railway::structures(&rail, &|p| g.sample(p[0], p[1]));
        report.extend(rep);
        let first = scene.scenery.len();
        scene.scenery.extend(sc);
        // The railway's bridges over the roads: abutments along the roads' edges, the deck
        // over both, the roads' clear zones kept free.
        report.extend(underpass::rail_over_roads(&mut scene, &mut walls, &rail.lines, first));
    }
    // (The track on the ground and on bridges at its design level; none in the tunnels.)
    scene.railway = rail.lines.iter().flat_map(|l| railway::stretches(l, &|on| on != railway::On::Tunnel)).map(|(pts, _)| Line3 { pts }).collect();
    // Everything below samples the final surface (the model's: without the railway's bed
    // that the game feels on top of it, `ground`, so that what is placed from here on
    // lands as before the bed was felt).
    let t = SceneTerrain::new(&scene).without_ground_set();
    let portal_walls = t.portal_walls();
    let taper_walls = t.taper_walls();
    report.push(format!(
        "retaining walls carried on through short gaps and stepping down past wall ends: {} ({:.0} m)",
        taper_walls.len(),
        taper_walls.iter().map(|w| line::length(&w.pts)).sum::<f64>()
    ));
    // (now: the trees and props keep off them)
    walls.extend(taper_walls);
    let (face_walls, rep) = steep::route_faces(&t, &walls.iter().chain(&portal_walls).chain(&rail_wings).cloned().collect::<Vec<_>>());
    report.extend(rep);
    walls.extend(face_walls);
    report.push(format!(
        "retaining walls holding the road beside tunnel portals' approaches: {} ({:.0} m) at {}",
        portal_walls.len(),
        portal_walls.iter().map(|w| line::length(&w.pts)).sum::<f64>(),
        portal_walls.iter().map(|w| format!("({:.0}, {:.0})", w.pts[0][0], w.pts[0][1])).collect::<Vec<_>>().join(" ")
    ));
    let mut dig_walls = Vec::new();
    report.extend(digitised_walls(&feats, &frame, &t, &squares, &mut dig_walls));
    let mut rails = Vec::new();
    let mut rail_len = Vec::new();
    for ri in 0..scene.roads.len() {
        let gaps: Vec<[f64; 2]> = t.gaps(ri).iter().map(|g| g.s).collect();
        let bars: Vec<f64> = barriers.iter().filter(|b| b.0 == ri).map(|b| b.1).collect();
        let len = t.road_length(ri);
        let attached = [scene.roads[ri].samples[0].flags & flags::ATTACHED != 0, scene.roads[ri].samples[scene.roads[ri].samples.len() - 1].flags & flags::ATTACHED != 0];
        let skip = |s: f64, side: i32| {
            let (p, _, _) = t.road_point(ri, s, side as f64 * 6.0);
            gaps.iter().any(|g| s > g[0] - 1.0 && s < g[1] + 1.0)
                || bars.iter().any(|b| (s - b).abs() < 30.0)
                || (ri > 0 && ((attached[0] && s < 20.0) || (attached[1] && s > len - 20.0)))
                || t.patch_sdf(p[0], p[1]).is_some()
        };
        let (r, l) = guard_rails(&t, ri, &skip);
        rails.extend(r);
        rail_len.push(l);
    }
    scene.rails = rails;
    scene.barriers = barriers.iter().map(|&(r, s)| barrier_line(&t, r, s)).collect();
    // (Minor roads that became ribbons are not drawn again.)
    scene.minor = minor_lines.iter().filter(|l| l.iter().filter(|p| t.formation_gap(p[0], p[1]) < 0.5).count() * 2 < l.len()).map(|l| ground::drape(&t, l, 0.0)).collect();
    let mut avoid: Vec<Vec<P2>> = rail_lines.clone();
    avoid.extend(scene.rails.iter().map(|l| l.pts.iter().map(|p| [p[0], p[2]]).collect()));
    avoid.extend(minor_lines.iter().cloned());
    avoid.extend(scene.walls.iter().map(|w| w.pts.clone()));
    avoid.extend(dig_walls.iter().map(|w| w.pts.clone()));
    prog("land cover, buildings, walls, vegetation, props");
    // --- OSM extras (features.rs): land cover, buildings, walls, vegetation, props. ---
    // (`landcover` edits `scene.cover` after `t` was built: `t`'s own copy of the cover is
    // only used for friction, which nothing below reads.)
    report.extend(features::landcover(&ways, &mut scene.cover));
    report.push(ground::river_beds(&mut scene.cover, &scene.grid, &water, &ortho));
    let ndsm_fn = |x: f64, z: f64| match dsm {
        Some(d) => d.sample(x, z) - dem.sample(x, z),
        None => f64::NAN,
    };
    let ndsm: Option<&dyn Fn(f64, f64) -> f64> = if dsm.is_some() { Some(&ndsm_fn) } else { None };
    // (A cathedral's towers and porch from the lidar first: the nave ends where they start.)
    let (towers, tower_rep, cuts) = match ndsm {
        Some(f) => features::cathedral_towers(&ways, &t, f),
        None => (Vec::new(), Vec::new(), Vec::new()),
    };
    let (mut buildings, rep) = features::buildings(&ways, &t, ndsm, &|p| areas.iter().any(|a| a.contains(p)), &cuts);
    report.extend(rep);
    report.extend(tower_rep);
    buildings.extend(towers);
    if let Some(d) = dsm {
        let (more, rep) = features::lidar_buildings(&t, dem, d, near_pts, 150.0, &buildings, &avoid);
        report.extend(rep);
        buildings.extend(more);
        // (Only the areas drawn as an outline: a town whose blocks OSM leaves mostly empty.
        // The villages of residential polygons keep their buildings as they were.)
        for a in spec.areas.iter().filter(|a| !a.outline.drawn().is_empty()) {
            let outline: Vec<P2> = a
                .outline
                .drawn()
                .iter()
                .map(|ll| frame.latlon_to_local(ll[0], ll[1]))
                .collect();
            let (more, rep) = features::town_blocks(
                &t,
                dem,
                d,
                a.name,
                &outline,
                &scene.cover,
                &buildings,
                &avoid,
            );
            report.extend(rep);
            buildings.extend(more);
        }
    }
    let (mut osm_walls, rep) = features::osm_walls(&ways, &t, &feats.wall_heights);
    report.extend(rep);
    if let Some(lm) = lm {
        report.push(landmarks::castle_walls(&mut osm_walls));
        report.push(landmarks::seafront_parapet(lm, &mut osm_walls, &t));
        let (bw, rep) = landmarks::boardwalk(&t);
        osm_walls.extend(bw);
        report.push(rep);
    }
    walls.extend(osm_walls);
    let mut station_lamps = Vec::new();
    if lm.is_some() {
        let (rail, lamps, rep) = landmarks::station_terrace(&walls);
        let (stairs, rep_stairs) = landmarks::station_stairs(&walls);
        walls.extend(rail);
        walls.extend(stairs);
        station_lamps = lamps;
        report.push(rep);
        report.push(rep_stairs);
        let (bw, rep) = landmarks::station_wall(&t);
        walls.extend(bw);
        report.push(rep);
    }
    let chm = dsm.map(|d| features::Chm {
        dtm: dem,
        dsm: d,
        decks: scene
            .scenery
            .iter()
            .filter(|sc| sc.kind != crate::format::scenery::PORTAL)
            .map(|sc| (sc.pts.iter().map(|p| [p[0], p[2]]).collect(), sc.half))
            .chain(scene.structures.iter().filter(|st| st.kind == StructKind::Bridge).map(|st| {
                let ss = &scene.roads[st.road as usize].samples;
                (ss.iter().filter(|q| q.s >= st.s[0] && q.s <= st.s[1]).map(|q| q.p).collect(), st.half[0].max(st.half[1]))
            }))
            .collect(),
        at: grid_at,
    });
    // (The landmarks are digitised in the Tusa - Cefalu frame.)
    if let Some(lm) = lm {
        report.extend(landmarks::buildings(lm, &t, &mut buildings));
        report.extend(landmarks::cover(lm, &mut scene.cover, &t));
    }
    // The digitised squares are paved, whatever the orthophoto's colour of the moment
    // (cars parked, sand blown over, bare earth): their 4 m cover cells whose centres lie
    // inside them (no shrubs from the lidar on them; parking on them).
    {
        let cg = &mut scene.cover;
        let mut paved = 0;
        for sq in &squares {
            let b = sq.bbox();
            let (i0, i1) = (((b[0] - cg.x0) / cg.cell).floor().max(0.0) as usize, ((b[1] - cg.x0) / cg.cell).ceil().max(0.0) as usize);
            let (k0, k1) = (((b[2] - cg.z0) / cg.cell).floor().max(0.0) as usize, ((b[3] - cg.z0) / cg.cell).ceil().max(0.0) as usize);
            for k in k0..k1.min(cg.nz) {
                for i in i0..i1.min(cg.nx) {
                    let c = [cg.x0 + (i as f64 + 0.5) * cg.cell, cg.z0 + (k as f64 + 0.5) * cg.cell];
                    if sq.contains(c) && !matches!(cg.class(i, k), Some(Cover::Sea | Cover::Paved) | None) {
                        cg.set(i, k, Cover::Paved);
                        paved += 1;
                    }
                }
            }
        }
        report.push(format!("squares: {paved} cover cells paved"));
    }
    let (mut trees, rep) = features::trees(&t, &scene.cover, &ways, near_pts, 260.0, &avoid, &buildings, &walls, chm.as_ref());
    report.extend(rep);
    // Terraced groves on the hillside around the village (within 120 m of its streets).
    if !areas.is_empty() {
        let lines: Vec<Vec<P2>> = (0..t.road_count()).filter(|&r| t.is_street(r)).map(|r| t.samples(r).iter().map(|q| q.p).collect()).collect();
        let bb = lines.iter().flatten().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0] - 120.0), b[1].max(p[0] + 120.0), b[2].min(p[1] - 120.0), b[3].max(p[1] + 120.0)]);
        let sidx = index::SegIndex::new(lines, 16.0);
        let street_near = |p: P2, r: f64| sidx.nearest(p, r + 3.5).is_some();
        let ridx = index::SegIndex::new(rail_lines.clone(), 16.0);
        let on_rail_bank = |p: P2| ridx.nearest(p, 12.0).is_some();
        let terr = terraces::build(&t, dem, &ortho, bb, &buildings, &trees, &street_near, &on_rail_bank);
        report.extend(terr.report);
        walls.extend(terr.walls);
        for j in terr.orchard {
            trees[j].kind = 4;
        }
        trees.extend(terr.trees);
    }
    let (props, rep) = features::props(&nodes, &ways, &minor_lines, &t);
    report.extend(rep);
    // Kerbed pavements in town (after the trees: the trees keep off the formations anyway).
    let (kerbs, rep) = features::pavements(&t, &ways, &buildings, &scene.rails);
    report.extend(rep);
    walls.extend(kerbs);
    walls.extend(dig_walls);
    if !areas.is_empty() {
        let (posts, rep) = features::bollards(&ways, &t, &|p| areas.iter().any(|a| a.contains(p)));
        report.extend(rep);
        walls.extend(posts);
    }
    let (limits, rep) = features::city_limits(&nodes, &t, &buildings);
    report.extend(rep);
    if !areas.is_empty() {
        // (and beside the spec's named streets, outside the areas: the camping's lane and
        // Torre Selichente's drive cut into the hillside below the SS113)
        let named_pts: Vec<P2> = scene.roads.iter().filter(|r| r.osm.iter().any(|w| named.contains(w))).flat_map(|r| r.samples.iter().map(|s| s.p)).collect();
        let (more, rep) = steep::walls(&t, &walls, &buildings, &|p| areas.iter().any(|a| a.contains(p)) || named_pts.iter().any(|q| line::dist(*q, p) < 20.0));
        report.extend(rep);
        walls.extend(more);
    }
    if let Some(lm) = lm {
        report.extend(landmarks::conifers(lm, &t, &mut trees, &buildings, &scene.railway));
        report.push(landmarks::station_palm(&t, &mut trees));
    }
    {
        let (more, palms, line) = cefalu::duomo_terrace(&t);
        if !line.is_empty() {
            report.push(line);
        }
        walls.extend(more);
        trees.extend(palms);
        let (more, line) = cefalu::lungomare_trees(&t);
        if !line.is_empty() {
            report.push(line);
        }
        trees.extend(more);
    }
    scene.buildings = buildings;
    walls.extend(portal_walls);
    walls.extend(rail_wings);
    scene.walls = walls;
    scene.trees = trees;
    scene.props = props;
    // --- end of OSM extras ---

    prog("report");
    // Numbers for the report.
    let ms = &scene.roads[0].samples;
    let (b0, b1) = (main.barrier[0], main.barrier[1]);
    let reach: Vec<&RoadSample> = ms.iter().filter(|s| s.flags & flags::CLOSED == 0).collect();
    let max_grad = reach.iter().map(|s| s.dy.abs()).fold(0.0, f64::max);
    let widths: Vec<f64> = reach.iter().map(|s| s.hw[0] + s.hw[1]).collect();
    let mut sorted = widths.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let read = main.widths_raw.iter().filter(|w| w.is_finite()).count();
    let tried = main.widths_raw.len().div_ceil(2);
    let ys: Vec<f64> = reach.iter().map(|s| s.y).collect();
    report.push(format!("{}: {:.0} m between the end barriers (+{:.0} m drawn beyond each), origin at s = {:.0} m, OSM ways {:?}", spec.route_ref, b1 - b0, spec.runout, main.origin_s, route.ways));
    report.push(format!(
        "  asphalt width: min {:.1} / median {:.1} / max {:.1} m (orthophoto read at {} of {} cross-sections, median over 100 m, clamped 7.5-11 m, 9-16 m in the split section; +5 m in the turning areas)",
        sorted[0],
        sorted[sorted.len() / 2],
        sorted[sorted.len() - 1],
        read,
        tried
    ));
    report.push(format!(
        "  height {:.1} .. {:.1} m, max gradient {:.1} %, min vertical curve radius {:.0} m; profile: {} m of dips filled, {} m cut down (of {} m)",
        ys.iter().copied().fold(f64::INFINITY, f64::min),
        ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        100.0 * max_grad,
        min_vertical_radius(&ys),
        profile_dips,
        profile_cut,
        profile_len
    ));
    // Tightest bends and their crossfall.
    let mut bends: Vec<(usize, f64)> = Vec::new();
    for (i, k) in main.kappa.iter().enumerate() {
        if ms[i].flags & flags::CLOSED != 0 {
            continue;
        }
        let peak = (i.saturating_sub(15)..(i + 16).min(ms.len())).all(|j| main.kappa[j].abs() <= k.abs());
        if peak && k.abs() > 1.0 / 400.0 {
            bends.push((i, *k));
        }
    }
    bends.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    for (i, k) in bends.iter().take(4) {
        let s = &ms[*i];
        report.push(format!(
            "  bend at s = {:.0} m: R {:.0} m ({}), plane crossfall {:.1} % towards the inside, crown {:.1} %; outer edge {:+.2} m, inner edge {:+.2} m from the centre",
            s.s,
            1.0 / k.abs(),
            if *k > 0.0 { "right" } else { "left" },
            100.0 * s.slope.abs(),
            100.0 * s.crown,
            t.design_y(0, s.s, -k.signum() * s.hw[0]) - s.y,
            t.design_y(0, s.s, k.signum() * s.hw[1]) - s.y
        ));
    }
    let mut ns = [0usize; 3];
    let mut lens = [0.0f64; 3];
    for st in &scene.structures {
        let k = st.kind as usize;
        ns[k] += 1;
        lens[k] += st.s[1] - st.s[0];
    }
    report.push(format!(
        "structures: {} bridges ({:.0} m: {}), {} culverts, {} tunnels ({:.0} m)",
        ns[StructKind::Bridge as usize],
        lens[StructKind::Bridge as usize],
        scene.structures.iter().filter(|s| s.kind == StructKind::Bridge).map(|s| format!("road {} s {:.0}-{:.0} m, {} piers", s.road, s.s[0], s.s[1], s.piers.len())).collect::<Vec<_>>().join("; "),
        ns[StructKind::Culvert as usize],
        ns[StructKind::Tunnel as usize],
        lens[StructKind::Tunnel as usize]
    ));
    report.push(format!("retaining walls: {:.0} m; motorway scenery: {} viaducts, {} portals", n_retaining, scene.scenery.iter().filter(|s| s.kind == crate::format::scenery::VIADUCT).count(), scene.scenery.iter().filter(|s| s.kind == crate::format::scenery::PORTAL).count()));
    report.push(format!("guard rails: {} m per ribbon ({} runs)", rail_len.iter().map(|l| format!("{l:.0}")).collect::<Vec<_>>().join(" / "), scene.rails.len()));
    report.push(format!(
        "railway: {} lines, minor roads: {}, trees and shrubs: {}",
        scene.railway.len(),
        scene.minor.len(),
        scene.trees.len()
    ));
    scene.places = ground::places(&nodes, &scene.roads[0], 1500.0);
    if let Some(lm) = lm {
        scene.places.extend(landmarks::places(lm, &t));
    }
    // Town-name and speed-limit signs (the town signs name a place: after the places),
    // zebra crossings.
    {
        let (signs, rep) = features::town_signs(&limits, &t, &mut scene.places);
        report.extend(rep);
        scene.props.extend(signs);
        let (signs, rep) = features::speed_signs(&t, &scene.roads, &ways, &limits);
        report.extend(rep);
        scene.props.extend(signs);
        if let Some(lm) = lm {
            let camping = scene.places.iter().position(|p| p.name == "Camping Lo Scoglio");
            let (more, rep) = landmarks::props(lm, &t, camping);
            report.extend(rep);
            scene.props.extend(more);
            let (lamps, rep) = landmarks::seafront_lamps(lm, &t);
            report.push(rep);
            scene.props.extend(lamps);
            scene.props.extend(std::mem::take(&mut station_lamps));
        }
        if let Some(lm) = lm {
            let (hatch, rep) = landmarks::seafront_hatch(lm);
            report.push(rep);
            scene.paint.extend(hatch);
        }
        // The nose-in rows' bays are marked: a white line 5 m long across the row between
        // each two 2.5 m bays (the bays as the game parks them: from 1.25 m along).
        let mut bays = 0;
        for row in &feats.nose_in_rows {
            let mut carry = 0.0;
            for w in row.windows(2) {
                let (a, b) = (w[0], w[1]);
                let l = line::dist(a, b);
                let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
                let mut s = carry;
                while s <= l {
                    let c = [a[0] + s * u[0], a[1] + s * u[1]];
                    let ends = [[c[0] - 2.4 * u[1], c[1] + 2.4 * u[0]], [c[0] + 2.4 * u[1], c[1] - 2.4 * u[0]]];
                    // (not over a street's carriageway beside the row)
                    let on_street = [ends[0], c, ends[1]].iter().any(|p| t.hits(p[0], p[1]).into_iter().flatten().any(|h| h.d.abs() < h.lat.asphalt(h.d)));
                    if !on_street {
                        scene.paint.push(crate::format::Paint { pts: ends.to_vec(), width: 0.12, dash: [0.0, 0.0], kind: crate::format::paint::LINE });
                        bays += 1;
                    }
                    s += 2.5;
                }
                carry = s - l;
            }
        }
        if bays > 0 {
            report.push(format!("nose-in rows: {bays} bay lines"));
        }
        let (zebras, rep) = features::zebras(&nodes, &ways, &t);
        report.extend(rep);
        scene.paint.extend(zebras);
        // (on the scene as it now stands: its streets, squares, walls and buildings)
        let (signs, rep) = features::no_exit_signs(&scene, &SceneTerrain::new(&scene), o.region.as_ref().map(|r| r.bbox));
        report.extend(rep);
        scene.props.extend(signs);
    }
    for p in &scene.places {
        report.push(format!("place: {} ({}) at s = {:.0} m ({:.1} km from the west barrier)", p.name, p.kind, p.s, (p.s - b0) / 1000.0));
    }
    if let Some(r) = &o.region {
        report.push(region::drop_outside(&mut scene, r.grown(region::TERRAIN_MARGIN)));
    }
    prog("panorama");
    scene.panorama = panorama::build(&scene.grid, cop.as_ref());
    scene.water = waters.cells(&scene.panorama, &scene.grid);
    if !scene.water.is_empty() {
        let (n, up) = waters.bed_panorama(&mut scene.panorama, &scene.water, &scene.grid);
        report.push(format!(
            "waters in the panorama: {} cells of {} m under water, {n} of them outside the grid put 1 m under their level; {up} dry cells within 2 cells of them raised to 0.5 m over it",
            scene.water.h.iter().filter(|v| **v != 0.0).count(),
            scene.water.cell
        ));
    }
    if cop.is_some() {
        scene.attribution.push(panorama::ATTRIBUTION.into());
    }
    {
        let outer = structures::outer_viaducts(&ways, &scene.grid, &scene.panorama, 3000.0);
        report.push(format!("motorway viaducts beyond the terrain grid (far field only): {} ({:.0} m)", outer.len(), outer.iter().map(|v| v.pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2])).sum::<f64>()).sum::<f64>()));
        scene.scenery.extend(outer);
    }
    report.push(format!("panorama height field: {} x {} at {} m ({:.0} x {:.0} km)", scene.panorama.nx, scene.panorama.nz, scene.panorama.cell, scene.panorama.nx as f64 * scene.panorama.cell / 1000.0, scene.panorama.nz as f64 * scene.panorama.cell / 1000.0));
    let (kept, all) = ground::sparsify(&mut scene, 500.0);
    report.push(format!(
        "terrain stored at 2 m in {kept} of {all} tiles of 256 m (within 500 m of a road, building or minor road), elsewhere a 16 m far field; land cover likewise at 4 m / 32 m"
    ));
    scene.notes = report.clone();
    // (where the orthophoto measurements came from: not in the scene's notes, the same
    // scene either way)
    report.push(ortho_note);
    report.extend(ortho.finish()?);
    prog("round trip through the file format");
    // Normalise through the file format so the baker's checks see exactly what the game loads.
    let scene = Scene::from_bytes(&scene.to_bytes())?;
    Ok(Baked { scene, report })
}

/// Smallest vertical curve radius [m] of a 1 m profile (second difference over +-5 m).
pub fn min_vertical_radius(y: &[f64]) -> f64 {
    (5..y.len().saturating_sub(5)).map(|i| 25.0 / (y[i + 5] - 2.0 * y[i] + y[i - 5]).abs().max(1e-9)).fold(f64::INFINITY, f64::min)
}

fn ss_s(t: &SceneTerrain, road: usize, i: usize) -> f64 {
    t.samples(road)[i].s
}

/// Debug views of the orthophoto with the baked road edges, for checking alignment.
pub fn debug_views(dir: &Path, scene: &Scene, out: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    let m = input::read_manifest(dir)?;
    let frame = LocalFrame { origin: m.origin_utm, zone: m.zone };
    let ortho = input::Ortho::load(dir, &frame, &m)?;
    let mut lines: Vec<(Vec<P2>, [u8; 3])> = Vec::new();
    for r in &scene.roads {
        lines.push((r.samples.iter().map(|s| s.p).collect(), [255, 0, 0]));
        for (k, col) in [(0usize, [255u8, 255, 0]), (1, [0, 255, 255])] {
            let sd = if k == 0 { -1.0 } else { 1.0 };
            lines.push((r.samples.iter().map(|s| [s.p[0] + sd * s.hw[k] * s.n[0], s.p[1] + sd * s.hw[k] * s.n[1]]).collect(), col));
        }
    }
    for l in &scene.rails {
        lines.push((l.pts.iter().map(|p| [p[0], p[2]]).collect(), [255, 0, 255]));
    }
    for l in &scene.railway {
        lines.push((l.pts.iter().map(|p| [p[0], p[2]]).collect(), [255, 128, 0]));
    }
    // Street pavements (green), building footprints (blue), patches (white).
    for r in scene.roads.iter().filter(|r| r.kind == RoadKind::Street) {
        for (k, sd) in [(0usize, -1.0), (1, 1.0)] {
            let mut run: Vec<P2> = Vec::new();
            for s in &r.samples {
                if s.kerb[k] > 0.0 {
                    let d = sd * (s.hw[k] + s.kerb[k]);
                    run.push([s.p[0] + d * s.n[0], s.p[1] + d * s.n[1]]);
                } else if !run.is_empty() {
                    lines.push((std::mem::take(&mut run), [0, 255, 0]));
                }
            }
            if !run.is_empty() {
                lines.push((run, [0, 255, 0]));
            }
        }
    }
    for b in &scene.buildings {
        let mut r = b.pts.clone();
        r.push(b.pts[0]);
        lines.push((r, [60, 60, 255]));
    }
    for p in &scene.patches {
        let (x1, z1) = (p.x0 + p.cell * (p.nx - 1) as f64, p.z0 + p.cell * (p.nz - 1) as f64);
        lines.push((vec![[p.x0, p.z0], [x1, p.z0], [x1, z1], [p.x0, z1], [p.x0, p.z0]], [255, 255, 255]));
    }
    for w in scene.walls.iter().filter(|w| w.kind == crate::format::wall::FREE && w.thick < 0.2) {
        lines.push((w.pts.clone(), [255, 0, 255]));
    }
    let refs: Vec<(&[P2], [u8; 3])> = lines.iter().map(|(l, c)| (l.as_slice(), *c)).collect();
    let mut written = Vec::new();
    // The streets of the drivable areas: 200 x 150 m tiles over their extent.
    let st: Vec<P2> = scene.roads.iter().filter(|r| r.kind == RoadKind::Street).flat_map(|r| r.samples.iter().map(|s| s.p)).collect();
    if !st.is_empty() {
        let bb = st.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
        let mut z = bb[2] - 10.0;
        let mut k = 0;
        while z < bb[3] + 10.0 {
            let mut x = bb[0] - 10.0;
            while x < bb[1] + 10.0 {
                if st.iter().any(|p| p[0] >= x && p[0] < x + 200.0 && p[1] >= z && p[1] < z + 150.0) {
                    let path = out.join(format!("street_{k:02}_{:.0}_{:.0}.jpg", x, z));
                    debug::view(&path, &ortho, [x, x + 200.0, z, z + 150.0], 0.25, &refs)?;
                    written.push(path);
                    k += 1;
                }
                x += 200.0;
            }
            z += 150.0;
        }
    }
    let ms = &scene.roads[0].samples;
    for (k, s) in [100usize, 500, 900, 1300, 1520, 1750, 2150, 2550, 2940].iter().enumerate() {
        let p = ms[(*s).min(ms.len() - 1)].p;
        let path = out.join(format!("view_{k}_s{s}.jpg"));
        debug::view(&path, &ortho, [p[0] - 200.0, p[0] + 200.0, p[1] - 125.0, p[1] + 125.0], 0.4, &refs)?;
        written.push(path);
    }
    Ok(written)
}

/// The scene's hand-digitised squares (`digitised`), each with its level: the lidar ground
/// on a 1 m raster over it (3 m beyond), a 5 x 5 median (walls and kerbs out) and a
/// Gaussian of 2 m (a paved surface, not the lidar's bumps).
fn digitised_squares(feats: &feature_file::Features, frame: &crate::geo::LocalFrame, dem: &input::Dem) -> Vec<junction::Square> {
    feats
        .squares
        .iter()
        .map(|sq| {
            let pts: Vec<line::P2> = sq.utm.iter().map(|&u| frame.to_local(u)).collect();
            let mut q = junction::Square { name: sq.name.to_string(), pts, level: Vec::new(), x0: 0.0, z0: 0.0, nx: 0, parapet: sq.parapet.to_vec(), asphalt: sq.asphalt, pavement: sq.pavement, setts: sq.setts };
            let bb = q.bbox();
            let (x0, z0) = ((bb[0] - 3.0).floor(), (bb[2] - 3.0).floor());
            let nx = (bb[1] + 3.0 - x0).ceil() as usize + 1;
            let nz = (bb[3] + 3.0 - z0).ceil() as usize + 1;
            let raw: Vec<f64> = (0..nx * nz).map(|c| dem.sample(x0 + (c % nx) as f64, z0 + (c / nx) as f64)).collect();
            let fin: Vec<f64> = raw.iter().copied().filter(|h| h.is_finite()).collect();
            let mean = fin.iter().sum::<f64>() / fin.len().max(1) as f64;
            let med: Vec<f64> = (0..nx * nz)
                .map(|c| {
                    let (i, k) = ((c % nx) as isize, (c / nx) as isize);
                    let mut v: Vec<f64> = (-2..=2).flat_map(|dk| (-2..=2).map(move |di| (i + di, k + dk))).filter(|&(a, b)| a >= 0 && b >= 0 && (a as usize) < nx && (b as usize) < nz).map(|(a, b)| raw[b as usize * nx + a as usize]).filter(|h| h.is_finite()).collect();
                    v.sort_by(|a, b| a.total_cmp(b));
                    if v.is_empty() { mean } else { v[v.len() / 2] }
                })
                .collect();
            q.level = junction::blur_field(&med, nx, nz, 2.0);
            q.x0 = x0;
            q.z0 = z0;
            q.nx = nx;
            q
        })
        .collect()
}

/// Parapets along the squares' beach edges and the digitised jetties (solid walls).
fn digitised_walls(feats: &feature_file::Features, frame: &crate::geo::LocalFrame, t: &SceneTerrain, squares: &[junction::Square], walls: &mut Vec<crate::format::Wall>) -> Vec<String> {
    use crate::format::{wall, Wall};
    const PARAPET_H: f64 = 0.6;
    const PARAPET_T: f64 = 0.3;
    let mut rep = Vec::new();
    for sq in squares.iter().filter(|q| q.parapet.len() >= 2) {
        // 0.3 m inside the outline, every metre (on the paving: its top follows it).
        let ring: Vec<P2> = sq.parapet.iter().map(|&i| sq.pts[i]).collect();
        let mut pts = Vec::new();
        for w in ring.windows(2) {
            let (a, b) = (w[0], w[1]);
            let l = line::dist(a, b);
            let n = (l.ceil() as usize).max(1);
            for k in 0..n {
                let u = k as f64 / n as f64;
                pts.push([a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u]);
            }
        }
        pts.push(*ring.last().unwrap());
        let c = sq.pts.iter().fold([0.0, 0.0], |c, p| [c[0] + p[0], c[1] + p[1]]);
        let c = [c[0] / sq.pts.len() as f64, c[1] / sq.pts.len() as f64];
        let pts: Vec<P2> = pts
            .iter()
            .map(|p| {
                let (dx, dz) = (c[0] - p[0], c[1] - p[1]);
                let l = dx.hypot(dz).max(1e-6);
                [p[0] + 0.3 * dx / l, p[1] + 0.3 * dz / l]
            })
            .collect();
        let top: Vec<f64> = pts.iter().map(|p| t.height_at(p[0], p[1]) + PARAPET_H).collect();
        let foot: Vec<f64> = pts.iter().map(|p| t.height_at(p[0], p[1]) - 0.3).collect();
        let len: f64 = pts.windows(2).map(|w| line::dist(w[0], w[1])).sum();
        rep.push(format!("square: {}: parapet {:.0} m along the beach edge", sq.name, len));
        walls.push(Wall { pts, foot, top, thick: PARAPET_T, kind: wall::PARAPET });
    }
    for j in &feats.jetties {
        let pts: Vec<P2> = j.utm.iter().map(|&u| frame.to_local(u)).collect();
        let foot: Vec<f64> = pts.iter().map(|p| t.height_at(p[0], p[1]).min(0.0) - 1.5).collect();
        let len: f64 = pts.windows(2).map(|w| line::dist(w[0], w[1])).sum();
        rep.push(format!("jetty: {} ({len:.0} m, {} m wide, top {:.1}-{:.1} m)", j.name, j.width, j.top.iter().cloned().fold(f64::INFINITY, f64::min), j.top.iter().cloned().fold(0.0, f64::max)));
        walls.push(Wall { pts, foot, top: j.top.to_vec(), thick: j.width, kind: wall::PARAPET });
    }
    rep
}

/// The shape of a drivable area of the spec (`spec::Area`) in the local frame.
fn area_shape(
    ways: &[input::Way],
    frame: &crate::geo::LocalFrame,
    a: &spec::Area,
) -> network::AreaShape {
    let c = frame.latlon_to_local(a.latlon[0], a.latlon[1]);
    if let spec::Outline::Circle = a.outline {
        return network::AreaShape::circle(a.name, c, a.radius, a.grow);
    }
    let outline: Vec<P2> = a
        .outline
        .drawn()
        .iter()
        .map(|p| frame.latlon_to_local(p[0], p[1]))
        .collect();
    network::AreaShape::new(ways, a.name, c, a.radius, a.grow, &outline)
}
