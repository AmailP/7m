//! The railway along the route (the Palermo - Messina coast line): the OSM tracks chained
//! into lines, a smooth design profile for each (a main line's limits: gradient at most
//! 1.2 %, vertical curves of at least 3000 m radius), the ground model shaped to its
//! formation (cut and fill beside the track), and its structures: bridges by type (a
//! plate girder deck for a short span, a masonry arch viaduct for the old line's longer
//! crossings, a concrete viaduct for the long ones) and portals at the tunnels' ends.

use super::index::SegIndex;
use super::input::Way;
use crate::format::{scenery, Grid, Scenery};
use super::line::{self, P2};

/// Track sample spacing [m].
const STEP: f64 = 2.0;
/// Largest gradient (rise over run).
pub const MAX_GRADE: f64 = 0.012;
/// Smallest vertical curve radius [m].
pub const MIN_VRADIUS: f64 = 3000.0;
/// Smallest horizontal radius [m].
pub const MIN_HRADIUS: f64 = 250.0;
/// Half length of the profile's correction through a deck [m].
const HOLD_W: f64 = 350.0;
/// A track within this of an earlier (longer) one takes its level [m].
const FOLLOW: f64 = 12.0;
/// Formation half width (single track: ballast shoulder) [m]; side slopes (run over rise).
const HALF: f64 = 3.0;
const SIDE: f64 = 1.5;
/// The formation is blended out towards a road's formation over 4 m, from this far from
/// its edge [m].
const KEEP_OFF: f64 = 2.0;
/// Cut and fill reach at most this far from the track centre [m].
const REACH: f64 = 25.0;

/// Portal surroundings: the cutting runs this far in front of the headwall's face at full
/// depth [m], the wing walls stand this far either side of the centre [m], and the ground
/// is cut to the formation this far behind the portal's foot (under the headwall's top) [m].
pub const PORTAL_APRON: f64 = 7.0;
pub const PORTAL_WING: f64 = 5.0;
const PORTAL_BACK: f64 = 2.5;
/// The portal headwall the game draws: this far either side of the centre (the bore's
/// half width 3.2 m and 3 m of wall) [m]; kept this far off a road's formation [m]; moved
/// into the tunnel by at most this to get there [m].
const PORTAL_HEAD: f64 = 6.2;
const PORTAL_ROAD_GAP: f64 = 0.5;
const PORTAL_MOVE: f64 = 8.0;
/// Rail top above the formation level (ballast 0.45 m, sleeper and rail 0.16 m) [m].
pub const RAIL_TOP: f64 = 0.60;
/// Half width of a railway bridge's deck [m].
const BRIDGE_HALF: f64 = 3.0;

/// The tunnel portals of the lines: foot (half-way between the last open sample and the
/// first in the tunnel), unit direction into the tunnel, formation level.
pub fn portals(lines: &[Vec<Sample>]) -> Vec<(P2, P2, f64)> {
    let mut out = Vec::new();
    for l in lines {
        for i in 1..l.len() {
            let (a, b) = (l[i - 1], l[i]);
            let (f, n) = match (a.on == On::Tunnel, b.on == On::Tunnel) {
                (false, true) => (a, b),
                (true, false) => (b, a),
                _ => continue,
            };
            let d = line::dist(f.p, n.p).max(1e-9);
            let u = [(n.p[0] - f.p[0]) / d, (n.p[1] - f.p[1]) / d];
            out.push(([f.p[0] + u[0] * 0.5 * d, f.p[1] + u[1] * 0.5 * d], u, f.y));
        }
    }
    out
}

/// Wing walls at each portal: masonry either side of the cutting from the headwall out,
/// holding the hill (none on a side where the ground there is not above the formation, or
/// where a road's formation is). `ground(p)` is the shaped ground model.
pub fn portal_wings(lines: &[Vec<Sample>], ground: &dyn Fn(P2) -> f64, road_gap: &dyn Fn(P2) -> f64) -> Vec<crate::format::Wall> {
    let mut out = Vec::new();
    for (foot, u, y) in portals(lines) {
        let n = [-u[1], u[0]];
        for sd in [-1.0, 1.0] {
            let mut w = crate::format::Wall { pts: vec![], foot: vec![], top: vec![], thick: 0.6, kind: crate::format::wall::RETAINING };
            for a in [-0.5, -2.0, -3.5, -5.0, -6.5] {
                let at = |d: f64| [foot[0] + a * u[0] + sd * d * n[0], foot[1] + a * u[1] + sd * d * n[1]];
                let p = at(PORTAL_WING + 0.3);
                // (the wall's face 0.3 m nearer: kept 0.5 m off the road's formation)
                if road_gap(p) < 1.2 {
                    break;
                }
                let behind = ground(at(PORTAL_WING + 1.5)).max(ground(at(PORTAL_WING + 2.5)));
                if !behind.is_finite() || behind < y + 0.8 {
                    break;
                }
                w.pts.push(p);
                w.foot.push(y - 0.5);
                w.top.push(behind + 0.3);
            }
            if w.pts.len() >= 2 {
                out.push(w);
            }
        }
    }
    out
}

/// What a stretch of track is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum On {
    Ground,
    Bridge,
    Tunnel,
}

/// A track sample: position, formation level (the top of the formation, the ballast's
/// foot), what it is on, the OSM way.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub p: P2,
    pub y: f64,
    pub on: On,
    pub way: u64,
    /// Ground model there before shaping (NaN off the model).
    pub ground: f64,
    /// Formation level held there (on an existing deck).
    pub held: bool,
}

pub struct Railway {
    pub lines: Vec<Vec<Sample>>,
    pub report: Vec<String>,
}

/// Bridge kinds (`format::scenery`).
pub fn bridge_kind(len: f64, high: f64) -> &'static str {
    if len < 15.0 {
        "plate girder"
    } else if len > 150.0 && high > 15.0 {
        "concrete viaduct"
    } else {
        "masonry arch"
    }
}

fn boxf(v: &[f64], half: usize) -> Vec<f64> {
    let n = v.len();
    let mut pre = vec![0.0; n + 1];
    for i in 0..n {
        pre[i + 1] = pre[i] + v[i];
    }
    (0..n)
        .map(|i| {
            let (a, b) = (i.saturating_sub(half), (i + half + 1).min(n));
            (pre[b] - pre[a]) / (b - a) as f64
        })
        .collect()
}

fn fill_nan(v: &mut [f64]) {
    let known: Vec<usize> = (0..v.len()).filter(|&i| v[i].is_finite()).collect();
    if known.is_empty() {
        v.iter_mut().for_each(|x| *x = 0.0);
        return;
    }
    for i in 0..v.len() {
        if v[i].is_finite() {
            continue;
        }
        let r = known.partition_point(|&k| k < i);
        v[i] = match (r.checked_sub(1).map(|j| known[j]), known.get(r).copied()) {
            (Some(a), Some(b)) => v[a] + (v[b] - v[a]) * (i - a) as f64 / (b - a) as f64,
            (Some(a), None) => v[a],
            (None, Some(b)) => v[b],
            _ => 0.0,
        };
    }
}

/// The design profile through `ground` (NaN where the track is off the ground: bridges,
/// tunnels, under a road bridge): gradient-limited and smoothed so its vertical curves
/// stay above `MIN_VRADIUS`, following the ground's long trend (cut and fill take up the
/// rest).
pub fn profile(ground: &[f64]) -> Vec<f64> {
    let n = ground.len();
    if n < 3 {
        let mut g = ground.to_vec();
        fill_nan(&mut g);
        return g;
    }
    let mut g = ground.to_vec();
    fill_nan(&mut g);
    let mut y = boxf(&boxf(&g, 50), 50);
    for _ in 0..4 {
        let slope: Vec<f64> = (0..n - 1).map(|i| ((y[i + 1] - y[i]) / STEP).clamp(-MAX_GRADE * 0.8, MAX_GRADE * 0.8)).collect();
        // (two 100 m box filters: the slope changes by at most 2 x 0.96 % over 100 m, a
        // vertical radius over 5200 m)
        let slope = boxf(&boxf(&slope, 25), 25);
        let mut z = vec![0.0; n];
        for i in 1..n {
            z[i] = z[i - 1] + slope[i - 1] * STEP;
        }
        // (the level that leaves the ground as much above as below)
        let mut d: Vec<f64> = (0..n).filter(|&i| ground[i].is_finite()).map(|i| ground[i] - z[i]).collect();
        d.sort_by(|a, b| a.total_cmp(b));
        let off = d.get(d.len() / 2).copied().unwrap_or(0.0);
        z.iter_mut().for_each(|v| *v += off);
        // (the long-wave misfit put back for the next round)
        let mut e: Vec<f64> = (0..n).map(|i| if ground[i].is_finite() { ground[i] - z[i] } else { f64::NAN }).collect();
        fill_nan(&mut e);
        let e = boxf(&boxf(&e, 100), 100);
        y = (0..n).map(|i| z[i] + e[i]).collect();
        if e.iter().all(|v| v.abs() < 0.05) {
            y = z;
            break;
        }
        y = boxf(&y, 10);
    }
    // (the final pass: the limits exactly, from the last smoothed shape)
    let slope: Vec<f64> = (0..n - 1).map(|i| ((y[i + 1] - y[i]) / STEP).clamp(-MAX_GRADE * 0.8, MAX_GRADE * 0.8)).collect();
    let slope = boxf(&boxf(&slope, 25), 25);
    let mut z = vec![y[0]; n];
    for i in 1..n {
        z[i] = z[i - 1] + slope[i - 1] * STEP;
    }
    let mut d: Vec<f64> = (0..n).filter(|&i| ground[i].is_finite()).map(|i| ground[i] - z[i]).collect();
    d.sort_by(|a, b| a.total_cmp(b));
    let off = d.get(d.len() / 2).copied().unwrap_or(0.0);
    z.iter_mut().for_each(|v| *v += off);
    z
}

fn radius3(a: P2, b: P2, c: P2) -> f64 {
    let cross = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs();
    line::dist(a, b) * line::dist(b, c) * line::dist(c, a) / (2.0 * cross).max(1e-12)
}

/// Smallest horizontal radius along a line (three points `span` m apart) [m].
pub fn min_radius(pts: &[P2], span: usize) -> (f64, usize) {
    let mut best = (f64::INFINITY, 0);
    for i in span..pts.len().saturating_sub(span) {
        let (a, b, c) = (pts[i - span], pts[i], pts[i + span]);
        let (ab, bc, ca) = (line::dist(a, b), line::dist(b, c), line::dist(c, a));
        let cross = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs();
        if cross > 1e-9 {
            let r = ab * bc * ca / (2.0 * cross);
            if r < best.0 {
                best = (r, i);
            }
        }
    }
    best
}

/// Chain the main-line tracks (OSM `railway=rail`, no `service` tag), sample them every
/// 2 m inside `inside`, design their profiles over the ground `grid`, and shape the fine
/// ground to the formation where the track is on the ground, blended out from 6 m to 2 m
/// beyond a road's formation (`road_gap(p)`: the roads keep their own ground). `no_ground(p)`: the track passes under a road deck
/// there; `fixed(p)`: the formation level held there (an existing deck's top);
/// `crossing(p, dir)`: on the ground (heading `dir`), the formation level held at a level crossing (the rails'
/// tops flush with the road's surface there).
///
/// `level`: the track's level where it is known already (a region bake: the full bake's
/// track, `bake::region`); each line's profile is moved onto it there, the corrections
/// interpolated between (None everywhere: the profile as made here).
pub fn build(ways: &[Way], grid: &mut Grid, inside: &dyn Fn(P2) -> bool, road_gap: &dyn Fn(P2) -> f64, no_ground: &dyn Fn(P2) -> bool, fixed: &dyn Fn(P2) -> Option<f64>, crossing: &dyn Fn(P2, P2) -> Option<f64>, level: &dyn Fn(P2) -> Option<f64>) -> Railway {
    let mut report = Vec::new();
    // (the running lines and the stations' second tracks: sidings and yard tracks; not
    // industrial spurs)
    let tracks: Vec<&Way> = ways.iter().filter(|w| w.tag("railway") == Some("rail") && matches!(w.tag("service"), None | Some("siding") | Some("yard")) && w.pts.len() >= 2).collect();
    let on_of = |w: &Way| {
        if w.tag("tunnel").is_some_and(|v| v != "no") {
            On::Tunnel
        } else if w.tag("bridge").is_some_and(|v| v != "no") {
            On::Bridge
        } else {
            On::Ground
        }
    };
    // Chains: ways joined end to end (ends within 0.5 m).
    let mut used = vec![false; tracks.len()];
    let near = |a: P2, b: P2| line::dist(a, b) < 0.5;
    let degree = |p: P2| tracks.iter().filter(|w| near(w.pts[0], p) || near(w.pts[w.pts.len() - 1], p)).count();
    let mut chains: Vec<Vec<(P2, On, u64)>> = Vec::new();
    let order: Vec<usize> = (0..tracks.len()).filter(|&i| degree(tracks[i].pts[0]) == 1 || degree(tracks[i].pts[tracks[i].pts.len() - 1]) == 1).chain(0..tracks.len()).collect();
    for s in order {
        if used[s] {
            continue;
        }
        used[s] = true;
        let w = tracks[s];
        let mut pts: Vec<(P2, On, u64)> = if degree(w.pts[0]) == 1 || degree(w.pts[w.pts.len() - 1]) != 1 {
            w.pts.iter().map(|&p| (p, on_of(w), w.id)).collect()
        } else {
            w.pts.iter().rev().map(|&p| (p, on_of(w), w.id)).collect()
        };
        loop {
            let end = pts[pts.len() - 1].0;
            let Some(k) = (0..tracks.len()).find(|&k| !used[k] && (near(tracks[k].pts[0], end) || near(tracks[k].pts[tracks[k].pts.len() - 1], end))) else { break };
            used[k] = true;
            let v = tracks[k];
            let it: Vec<P2> = if near(v.pts[0], end) { v.pts.clone() } else { v.pts.iter().rev().copied().collect() };
            pts.extend(it.into_iter().skip(1).map(|p| (p, on_of(v), v.id)));
        }
        chains.push(pts);
    }
    // Sampled every STEP m (each sample takes the kind of the segment it falls on), split
    // where the track leaves the area.
    let mut lines: Vec<Vec<Sample>> = Vec::new();
    for ch in &chains {
        let mut run: Vec<Sample> = Vec::new();
        let mut acc = 0.0;
        let mut next = 0.0;
        for w in ch.windows(2) {
            let l = line::dist(w[0].0, w[1].0);
            while l > 1e-9 && next <= acc + l {
                let f = (next - acc) / l;
                let p = [w[0].0[0] + f * (w[1].0[0] - w[0].0[0]), w[0].0[1] + f * (w[1].0[1] - w[0].0[1])];
                if inside(p) {
                    run.push(Sample { p, y: 0.0, on: w[1].1, way: w[1].2, ground: f64::NAN, held: false });
                } else if !run.is_empty() {
                    lines.push(std::mem::take(&mut run));
                }
                next += STEP;
            }
            acc += l;
        }
        if !run.is_empty() {
            lines.push(run);
        }
    }
    lines.retain(|l| l.len() >= 10);
    lines.sort_by_key(|l| std::cmp::Reverse(l.len()));
    // Horizontal: smoothed over 10 m (the OSM line's kinks).
    for l in lines.iter_mut() {
        let pts: Vec<P2> = l.iter().map(|s| s.p).collect();
        let sm = line::smooth_pts(&pts, 5.0, false);
        for (s, p) in l.iter_mut().zip(sm) {
            s.p = p;
        }
    }
    // Curves eased to the main line's smallest radius (the OSM line follows the real
    // track to a metre or two; where its curvature is sharper than MIN_HRADIUS over 40 m
    // chords, local smoothing spreads the turn over a longer arc).
    let mut moved = 0.0f64;
    for l in lines.iter_mut() {
        let orig: Vec<P2> = l.iter().map(|s| s.p).collect();
        let mut pts = orig.clone();
        let n = pts.len();
        for _ in 0..400 {
            let mut mask = vec![false; n];
            let mut any = false;
            for i in 10..n.saturating_sub(10) {
                if radius3(pts[i - 10], pts[i], pts[i + 10]) < MIN_HRADIUS + 15.0 {
                    any = true;
                    for m in mask.iter_mut().take((i + 40).min(n)).skip(i.saturating_sub(40)) {
                        *m = true;
                    }
                }
            }
            if !any {
                break;
            }
            let prev = pts.clone();
            for i in 2..n.saturating_sub(2) {
                if mask[i] {
                    for d in 0..2 {
                        pts[i][d] = (prev[i - 2][d] + 2.0 * prev[i - 1][d] + 2.0 * prev[i][d] + 2.0 * prev[i + 1][d] + prev[i + 2][d]) / 8.0;
                    }
                }
            }
        }
        for (s, (p, o)) in l.iter_mut().zip(pts.iter().zip(&orig)) {
            moved = moved.max(line::dist(*p, *o));
            s.p = *p;
        }
    }
    report.push(format!("railway: curves eased to {MIN_HRADIUS:.0} m radius or more over 40 m chords, the track moved by up to {moved:.1} m from the OSM line"));
    // Profiles.
    let (mut n_ground, mut cut_max, mut fill_max, mut held_off) = (0usize, 0.0f64, 0.0f64, 0.0f64);
    for l in lines.iter_mut() {
        // (a level crossing only away from bridges: a road passing under one is not)
        let near_bridge: Vec<bool> = (0..l.len()).map(|i| l[i.saturating_sub(12)..(i + 13).min(l.len())].iter().any(|q| q.on == On::Bridge)).collect();
        let g: Vec<f64> = l
            .iter()
            .enumerate()
            .map(|(i, s)| {
                if let Some(y) = fixed(s.p) {
                    return -1e6 - y;
                }
                if s.on == On::Ground && !near_bridge[i] {
                    let (a, b) = (l[i.saturating_sub(1)].p, l[(i + 1).min(l.len() - 1)].p);
                    let d = line::dist(a, b).max(1e-9);
                    if let Some(y) = crossing(s.p, [(b[0] - a[0]) / d, (b[1] - a[1]) / d]) {
                        return -1e6 - y;
                    }
                }
                let h = grid.sample(s.p[0], s.p[1]);
                // (no ground for the profile on a bridge, in a tunnel, under a road deck)
                if s.on != On::Ground || !h.is_finite() || no_ground(s.p) { f64::NAN } else { h }
            })
            .collect();
        let held: Vec<bool> = g.iter().map(|v| *v < -1e5).collect();
        let mut g: Vec<f64> = g.iter().map(|v| if *v < -1e5 { -1e6 - v } else { *v }).collect();
        // Held clusters (a deck): level at their mean (the deck is re-levelled to the track).
        let mut clusters: Vec<(usize, usize)> = Vec::new();
        let mut i = 0;
        while i < g.len() {
            if held[i] {
                let mut j = i;
                while j + 1 < g.len() && held[j + 1] {
                    j += 1;
                }
                let m = g[i..=j].iter().sum::<f64>() / (j - i + 1) as f64;
                g[i..=j].iter_mut().for_each(|v| *v = m);
                clusters.push((i, j));
                i = j + 1;
            } else {
                i += 1;
            }
        }
        let mut y = profile(&g);
        // Passed exactly through the decks: a raised-cosine correction HOLD_W either side
        // (0.45 m adds at most 0.2 % of gradient; the profile keeps 0.24 % in hand).
        for &(a, b) in &clusters {
            let c = (a + b) / 2;
            let d = g[c] - y[c];
            let w = (HOLD_W / STEP) as usize;
            for k in c.saturating_sub(w)..(c + w + 1).min(y.len()) {
                let u = (k as f64 - c as f64).abs() / w as f64;
                y[k] += d * 0.5 * (1.0 + (std::f64::consts::PI * u.min(1.0)).cos());
            }
        }
        let known: Vec<Option<f64>> = l.iter().map(|s| level(s.p)).collect();
        if known.iter().any(|k| k.is_some()) {
            let mut c: Vec<f64> = known.iter().zip(&y).map(|(k, y)| k.map_or(f64::NAN, |k| k - y)).collect();
            fill_nan(&mut c);
            for (v, c) in y.iter_mut().zip(&c) {
                *v += c;
            }
        }
        for i in 0..l.len() {
            if held[i] {
                held_off = held_off.max((y[i] - g[i]).abs());
            }
        }
        for (i, s) in l.iter_mut().enumerate() {
            s.held = held[i];
            s.y = y[i];
            s.ground = g[i];
            if g[i].is_finite() {
                n_ground += 1;
                cut_max = cut_max.max(g[i] - y[i]);
                fill_max = fill_max.max(y[i] - g[i]);
            }
        }
    }
    // A second track beside the main one (a station loop) at the main track's level where
    // it runs within FOLLOW of it, its own profile between, ramped to meet those levels.
    for li in 1..lines.len() {
        let (done, rest) = lines.split_at_mut(li);
        let l = &mut rest[0];
        let idx = SegIndex::new(done.iter().map(|d| d.iter().map(|s| s.p).collect()).collect(), 20.0);
        let fy: Vec<Option<f64>> = l
            .iter()
            .map(|s| {
                let n = idx.nearest(s.p, FOLLOW)?;
                let d = &done[n.line];
                let (a, b) = (d[n.seg], d[(n.seg + 1).min(d.len() - 1)]);
                Some(a.y + n.t * (b.y - a.y))
            })
            .collect();
        let n = l.len();
        let mut i = 0;
        while i < n {
            if let Some(y) = fy[i] {
                l[i].y = y;
                i += 1;
                continue;
            }
            let mut j = i;
            while j + 1 < n && fy[j + 1].is_none() {
                j += 1;
            }
            let e0 = if i > 0 { fy[i - 1].map(|y| y - l[i].y) } else { None };
            let e1 = if j + 1 < n { fy[j + 1].map(|y| y - l[j].y) } else { None };
            let (e0, e1) = (e0.or(e1).unwrap_or(0.0), e1.or(e0).unwrap_or(0.0));
            for k in i..=j {
                let u = if j > i { (k - i) as f64 / (j - i) as f64 } else { 0.5 };
                l[k].y += e0 + (e1 - e0) * u;
            }
            i = j + 1;
        }
        // (smoothed over up to 14 m, symmetric windows: the nearest point of the line it
        // follows jumps between the lines meeting at a switch; ramps stay straight)
        let y: Vec<f64> = l.iter().map(|s| s.y).collect();
        for (k, s) in l.iter_mut().enumerate() {
            let h = 3usize.min(k).min(n - 1 - k);
            if !s.held {
                s.y = y[k - h..=k + h].iter().sum::<f64>() / (2 * h + 1) as f64;
            }
        }
    }
    // A tunnel portal whose headwall (`PORTAL_HEAD` either side of the centre, 0.5 m in
    // front of its face to 3 m behind) would stand in a road's clear zone (its formation
    // and `PORTAL_ROAD_GAP` beyond) moves into the tunnel, a sample (2 m) at a time, up to
    // `PORTAL_MOVE` m and while 20 m of the tunnel stay: the track runs on in the open
    // cutting to it.
    let mut moved_portals: Vec<(P2, f64)> = Vec::new();
    let mut stuck_portals: Vec<P2> = Vec::new();
    let clear_of_roads = |l: &[Sample], o: usize, t: usize| {
        let (f, q) = (l[o], l[t]);
        let d = line::dist(f.p, q.p).max(1e-9);
        let u = [(q.p[0] - f.p[0]) / d, (q.p[1] - f.p[1]) / d];
        let nrm = [-u[1], u[0]];
        let foot = [f.p[0] + u[0] * 0.5 * d, f.p[1] + u[1] * 0.5 * d];
        let mut dd = -PORTAL_HEAD;
        while dd <= PORTAL_HEAD + 1e-9 {
            let mut a = -0.5;
            while a <= 3.0 + 1e-9 {
                if road_gap([foot[0] + dd * nrm[0] + a * u[0], foot[1] + dd * nrm[1] + a * u[1]]) < PORTAL_ROAD_GAP {
                    return false;
                }
                a += 0.5;
            }
            dd += 0.5;
        }
        true
    };
    for l in lines.iter_mut() {
        let n = l.len();
        // (open sample, first tunnel sample, direction into the tunnel)
        let ends: Vec<(usize, usize, bool)> = (1..n)
            .filter_map(|i| match (l[i - 1].on == On::Tunnel, l[i].on == On::Tunnel) {
                (false, true) => Some((i - 1, i, true)),
                (true, false) => Some((i, i - 1, false)),
                _ => None,
            })
            .collect();
        for (o0, t0, fwd) in ends {
            if clear_of_roads(l, o0, t0) {
                continue;
            }
            let step = |k: usize, m: usize| if fwd { k.checked_add(m) } else { k.checked_sub(m) };
            let max = (PORTAL_MOVE / STEP) as usize;
            // (the first move that clears the roads, with 20 m of the tunnel left beyond)
            let ok = (1..=max).find(|&m| {
                let (Some(o), Some(t), Some(far)) = (step(o0, m), step(t0, m), step(t0, m + 10)) else { return false };
                far < n && (0..=m + 10).all(|k| step(t0, k).is_some_and(|q| l[q].on == On::Tunnel)) && clear_of_roads(l, o, t)
            });
            // (else out of it, the tunnel run on under the road over its mouth, over open
            // track on the ground with 20 m of it left beyond)
            let back = |k: usize, m: usize| if fwd { k.checked_sub(m) } else { k.checked_add(m) };
            let out = if ok.is_some() {
                None
            } else {
                (1..=max).find(|&m| {
                    let (Some(o), Some(t), Some(far)) = (back(o0, m), back(t0, m), back(o0, m + 10)) else { return false };
                    far < n && (0..=m + 10).all(|k| back(o0, k).is_some_and(|q| l[q].on == On::Ground)) && clear_of_roads(l, o, t)
                })
            };
            match (ok, out) {
                (Some(m), _) => {
                    let on = l[o0].on;
                    for k in 0..m {
                        let q = step(t0, k).unwrap();
                        l[q].on = on;
                    }
                    moved_portals.push((l[o0].p, m as f64 * STEP));
                }
                (None, Some(m)) => {
                    for k in 0..m {
                        let q = back(o0, k).unwrap();
                        l[q].on = On::Tunnel;
                    }
                    moved_portals.push((l[o0].p, -(m as f64) * STEP));
                }
                _ => stuck_portals.push(l[o0].p),
            }
        }
    }
    report.push(format!(
        "railway: tunnel portals moved off the roads' clear zones (into the tunnel; negative: out of it): {} ({}){}",
        moved_portals.len(),
        moved_portals.iter().map(|(p, m)| format!("({:.0}, {:.0}) by {m:.0} m", p[0], p[1])).collect::<Vec<_>>().join(", "),
        if stuck_portals.is_empty() { String::new() } else { format!("; still in a road's clear zone: {}", stuck_portals.iter().map(|p| format!("({:.0}, {:.0})", p[0], p[1])).collect::<Vec<_>>().join(" ")) }
    ));
    // The formation: the ground model's nodes near the track on the ground set to the
    // formation level within HALF of the centre, then the cut or fill slope (1:1.5) out to
    // the natural ground.
    let ground_lines: Vec<Vec<P2>> = lines.iter().map(|l| l.iter().map(|s| s.p).collect()).collect();
    let idx = SegIndex::new(ground_lines, 20.0);
    let f = &grid.fine;
    let (x0, z0, c) = (f.x0, f.z0, f.cell);
    let mut touched = std::collections::BTreeSet::new();
    for l in &lines {
        for s in l.iter().step_by(2) {
            if s.on != On::Ground {
                continue;
            }
            let ia = ((s.p[0] - REACH - x0) / c).floor().max(0.0) as usize;
            let ib = (((s.p[0] + REACH - x0) / c).ceil().max(0.0) as usize).min(f.nx - 1);
            let ka = ((s.p[1] - REACH - z0) / c).floor().max(0.0) as usize;
            let kb = (((s.p[1] + REACH - z0) / c).ceil().max(0.0) as usize).min(f.nz - 1);
            for k in ka..=kb {
                for ii in ia..=ib {
                    if f.present(ii, k) {
                        touched.insert((ii, k));
                    }
                }
            }
        }
    }
    let mut changes: Vec<(usize, usize, f64)> = Vec::new();
    for &(ii, k) in &touched {
        let p = f.pos(ii, k);
        let Some(nr) = idx.nearest(p, REACH) else { continue };
        let l = &lines[nr.line];
        let (a, b) = (l[nr.seg], l[(nr.seg + 1).min(l.len() - 1)]);
        // (the segment into a tunnel: shaped up to a little inside the portal's face, which
        // stands half-way along it)
        let into = match (a.on, b.on) {
            (On::Ground, On::Ground) => true,
            (On::Ground, On::Tunnel) => nr.t < 0.75,
            (On::Tunnel, On::Ground) => nr.t > 0.25,
            _ => false,
        };
        if !into {
            continue;
        }
        // (not near a bridge end: the abutment holds the ground; up to a tunnel's portal the
        // cutting runs on, so no hill stands on the track in front of it)
        let lo = nr.seg.saturating_sub(2);
        let hi = (nr.seg + 3).min(l.len());
        if l[lo..hi].iter().any(|q| q.on == On::Bridge) {
            continue;
        }
        let gap = road_gap(p);
        if gap < KEEP_OFF {
            continue;
        }
        let y = a.y + nr.t * (b.y - a.y);
        let h = f.get(ii, k) as f64;
        if !h.is_finite() {
            continue;
        }
        let d = nr.d;
        let target = if d <= HALF {
            y
        } else if h > y {
            h.min(y + (d - HALF) / SIDE)
        } else {
            h.max(y - (d - HALF) / SIDE)
        };
        // (blended out over the last 3 m of the reach)
        let w = ((REACH - d) / 3.0).clamp(0.0, 1.0).min(((gap - KEEP_OFF) / 4.0).clamp(0.0, 1.0));
        let nv = h + (target - h) * w;
        if (nv - h).abs() > 0.01 {
            changes.push((ii, k, nv));
        }
    }
    let shaped = changes.len();
    for (ii, k, v) in changes {
        grid.fine.set(ii, k, v as f32);
    }
    // The cutting at each tunnel portal reaches the face: within the wing walls (PORTAL_WING
    // either side of the centre, from PORTAL_APRON in front of the headwall to a little
    // behind it, under its top) the ground is at most the formation, so the arch stands
    // open at formation level across its width; the wing walls (`portal_wings`) hold the
    // hill beside it. (Also under a road's formation there: the road keeps its own surface
    // and the wall holding it stands at its edge.)
    let mut portal_nodes = 0usize;
    for (foot, u, y) in portals(&lines) {
        let nrm = [-u[1], u[0]];
        let f = &grid.fine;
        let r = PORTAL_APRON + PORTAL_WING + 2.0;
        let ia = ((foot[0] - r - f.x0) / f.cell).floor().max(0.0) as usize;
        let ib = (((foot[0] + r - f.x0) / f.cell).ceil().max(0.0) as usize).min(f.nx - 1);
        let ka = ((foot[1] - r - f.z0) / f.cell).floor().max(0.0) as usize;
        let kb = (((foot[1] + r - f.z0) / f.cell).ceil().max(0.0) as usize).min(f.nz - 1);
        let mut ch = Vec::new();
        for k in ka..=kb {
            for ii in ia..=ib {
                if !f.present(ii, k) {
                    continue;
                }
                let p = f.pos(ii, k);
                let v = [p[0] - foot[0], p[1] - foot[1]];
                let (a, d) = (v[0] * u[0] + v[1] * u[1], (v[0] * nrm[0] + v[1] * nrm[1]).abs());
                if a < -PORTAL_APRON || a > PORTAL_BACK || d > PORTAL_WING + 0.5 || !inside(p) {
                    continue;
                }
                let h = f.get(ii, k) as f64;
                if h.is_finite() && h > y {
                    ch.push((ii, k, y));
                }
            }
        }
        portal_nodes += ch.len();
        for (ii, k, v) in ch {
            grid.fine.set(ii, k, v as f32);
        }
    }
    report.push(format!("railway: {portal_nodes} ground-model nodes cut to the formation at the tunnel portals' faces, between the wing walls"));
    // Under the bridges: where the lidar ground model runs on under a deck (the deck's
    // smear in the filtered ground), the ground under it is taken down to the ground on
    // either side of the deck (the stream bed or road that passes under), blended out over
    // 3 m beside the deck.
    let mut carved = (0usize, 0.0f64);
    {
        let before = grid.clone();
        let bidx = SegIndex::new(lines.iter().map(|l| l.iter().map(|s| s.p).collect()).collect(), 20.0);
        let f = &grid.fine;
        let mut ch = Vec::new();
        for (li, l) in lines.iter().enumerate() {
            // (only under a bridge the ground model shows a gap under somewhere, as drawn:
            // under a culvert's bank it is the bank)
            let mut big = vec![false; l.len()];
            let mut i = 0;
            while i < l.len() {
                if l[i].on != On::Bridge {
                    i += 1;
                    continue;
                }
                let mut j = i;
                while j + 1 < l.len() && l[j + 1].on == On::Bridge {
                    j += 1;
                }
                let high = l[i..=j].iter().map(|s| s.y - before.sample(s.p[0], s.p[1])).filter(|v| v.is_finite()).fold(0.0, f64::max);
                big[i..=j].iter_mut().for_each(|b| *b = high >= MIN_CLEAR);
                i = j + 1;
            }
            for (si, s) in l.iter().enumerate() {
                if s.on != On::Bridge || s.held || !big[si] {
                    continue;
                }
                let r = BRIDGE_HALF + 4.0;
                let ia = ((s.p[0] - r - f.x0) / f.cell).floor().max(0.0) as usize;
                let ib = (((s.p[0] + r - f.x0) / f.cell).ceil().max(0.0) as usize).min(f.nx - 1);
                let ka = ((s.p[1] - r - f.z0) / f.cell).floor().max(0.0) as usize;
                let kb = (((s.p[1] + r - f.z0) / f.cell).ceil().max(0.0) as usize).min(f.nz - 1);
                for k in ka..=kb {
                    for ii in ia..=ib {
                        if !f.present(ii, k) {
                            continue;
                        }
                        let p = f.pos(ii, k);
                        let Some(nr) = bidx.nearest(p, r) else { continue };
                        if nr.line != li {
                            continue;
                        }
                        let (a, b) = (l[nr.seg], l[(nr.seg + 1).min(l.len() - 1)]);
                        if a.on != On::Bridge || b.on != On::Bridge {
                            continue;
                        }
                        let dl = line::dist(a.p, b.p).max(1e-9);
                        let n = [-(b.p[1] - a.p[1]) / dl, (b.p[0] - a.p[0]) / dl];
                        let c = [a.p[0] + nr.t * (b.p[0] - a.p[0]), a.p[1] + nr.t * (b.p[1] - a.p[1])];
                        let out = BRIDGE_HALF + 5.0;
                        let sides: Vec<f64> = [-1.0, 1.0].iter().map(|sd| before.sample(c[0] + sd * out * n[0], c[1] + sd * out * n[1])).filter(|v| v.is_finite()).collect();
                        if sides.is_empty() {
                            continue;
                        }
                        let target = sides.iter().sum::<f64>() / sides.len() as f64;
                        let h = before.fine.get(ii, k) as f64;
                        if !h.is_finite() || h <= target {
                            continue;
                        }
                        let w = ((BRIDGE_HALF + 4.0 - nr.d) / 3.0).clamp(0.0, 1.0);
                        let nv = h + (target - h) * w;
                        if h - nv > 0.05 {
                            ch.push((ii, k, nv));
                            carved.1 = carved.1.max(h - nv);
                        }
                    }
                }
            }
        }
        ch.sort_by(|x, y| (x.0, x.1).cmp(&(y.0, y.1)).then(x.2.total_cmp(&y.2)));
        ch.dedup_by(|x, y| x.0 == y.0 && x.1 == y.1);
        carved.0 = ch.len();
        for (ii, k, v) in ch {
            grid.fine.set(ii, k, v as f32);
        }
    }
    report.push(format!("railway: {} ground-model nodes under the bridges taken down to the ground beside the decks (up to {:.1} m)", carved.0, carved.1));
    let len: f64 = lines.iter().map(|l| (l.len() - 1) as f64 * STEP).sum();
    let count = |on: On| lines.iter().map(|l| l.iter().filter(|s| s.on == on).count()).sum::<usize>() as f64 * STEP;
    let rmin = lines.iter().map(|l| min_radius(&l.iter().map(|s| s.p).collect::<Vec<_>>(), 10).0).fold(f64::INFINITY, f64::min);
    report.push(format!(
        "railway: {} lines, {len:.0} m ({:.0} m on the ground, {:.0} m on bridges, {:.0} m in tunnels); profile: gradient <= {:.1} %, vertical radius >= {MIN_VRADIUS:.0} m; cut up to {cut_max:.1} m, fill up to {fill_max:.1} m over {} ground samples; {shaped} ground-model nodes shaped to the formation; smallest horizontal radius {rmin:.0} m",
        lines.len(),
        count(On::Ground),
        count(On::Bridge),
        count(On::Tunnel),
        MAX_GRADE * 100.0,
        n_ground
    ));
    report.push(format!("railway: the profile passes the decks over village streets within {held_off:.2} m of their tops"));
    Railway { lines, report }
}

/// The track's stretches of one kind (runs of consecutive samples), as (x, y, z) lines.
pub fn stretches(l: &[Sample], keep: &dyn Fn(On) -> bool) -> Vec<(Vec<[f64; 3]>, u64)> {
    let mut out: Vec<(Vec<[f64; 3]>, u64)> = Vec::new();
    let mut run: Vec<[f64; 3]> = Vec::new();
    let mut way = 0;
    for (i, s) in l.iter().enumerate() {
        if keep(s.on) {
            if run.is_empty() && i > 0 {
                // (from the previous sample: the stretch starts where the last one ended)
                let q = l[i - 1];
                run.push([q.p[0], q.y, q.p[1]]);
            }
            run.push([s.p[0], s.y, s.p[1]]);
            way = s.way;
        } else if !run.is_empty() {
            run.push([s.p[0], s.y, s.p[1]]);
            out.push((std::mem::take(&mut run), way));
        }
    }
    if run.len() >= 2 {
        out.push((run, way));
    }
    out
}

/// Least height of a deck over the ground for a bridge to be drawn [m].
const MIN_CLEAR: f64 = 1.5;

/// The railway's structures: a bridge per stretch on a bridge not already built (a deck
/// over a village street), its kind by length and height (`bridge_kind`), and a portal at
/// each tunnel end inside the area. Returns them and a report line per bridge.
pub fn structures(rw: &Railway, ground: &dyn Fn(P2) -> f64) -> (Vec<Scenery>, Vec<String>) {
    let mut out = Vec::new();
    let mut rep = Vec::new();
    for l in &rw.lines {
        let mut i = 0;
        while i < l.len() {
            let on = l[i].on;
            let mut j = i;
            while j + 1 < l.len() && l[j + 1].on == on {
                j += 1;
            }
            match on {
                On::Bridge if !l[i..=j].iter().any(|s| s.held) => {
                    let (a, b) = (i.saturating_sub(1), (j + 1).min(l.len() - 1));
                    let pts: Vec<[f64; 3]> = l[a..=b].iter().map(|s| [s.p[0], s.y, s.p[1]]).collect();
                    let len = (b - a) as f64 * STEP;
                    let high = l[a..=b].iter().map(|s| s.y - ground(s.p)).filter(|v| v.is_finite()).fold(0.0, f64::max);
                    // (a mapped bridge the ground model does not show a gap under: a culvert,
                    // the track on its bank)
                    if high < MIN_CLEAR {
                        rep.push(format!("bridge {len:.0} m at ({:.0}, {:.0}) only {high:.1} m over the ground (way {}): no bridge drawn", l[i].p[0], l[i].p[1], l[i].way));
                        i = j + 1;
                        continue;
                    }
                    // (a second track beside one already bridged, within its deck's reach:
                    // one wider deck carries both)
                    let beside = out.iter_mut().filter(|sc: &&mut Scenery| sc.kind != scenery::PORTAL).find(|sc| {
                        pts.iter().all(|p| sc.pts.iter().any(|q| (q[0] - p[0]).hypot(q[2] - p[2]) < 7.0))
                    });
                    if let Some(sc) = beside {
                        let off = pts.iter().map(|p| sc.pts.iter().map(|q| (q[0] - p[0]).hypot(q[2] - p[2])).fold(f64::INFINITY, f64::min)).fold(0.0, f64::max).min(4.0);
                        sc.half = sc.half.max(3.0 + off);
                        rep.push(format!("bridge {len:.0} m at ({:.0}, {:.0}) (way {}): beside the bridge of the other track, {off:.1} m off; its deck widened to {:.1} m", l[i].p[0], l[i].p[1], l[i].way, 2.0 * sc.half));
                        i = j + 1;
                        continue;
                    }
                    let kind = bridge_kind(len, high);
                    let (k, depth) = match kind {
                        "plate girder" => (scenery::RAIL_GIRDER, 1.3),
                        "masonry arch" => (scenery::RAIL_ARCH, 1.2),
                        _ => (scenery::VIADUCT, 2.0),
                    };
                    rep.push(format!("{kind} bridge {len:.0} m at ({:.0}, {:.0}), up to {high:.1} m over the ground (way {})", l[i].p[0], l[i].p[1], l[i].way));
                    out.push(Scenery { kind: k, pts, half: 3.0, height: depth, ends: None });
                }
                On::Tunnel => {
                    for (edge, inner) in [(i.checked_sub(1), i), ((j + 1 < l.len()).then_some(j + 1), j)] {
                        let Some(e) = edge else { continue };
                        let (f, n) = (l[e], l[inner]);
                        let d = line::dist(f.p, n.p).max(1e-9);
                        let u = [(n.p[0] - f.p[0]) / d, (n.p[1] - f.p[1]) / d];
                        let foot = [f.p[0] + u[0] * 0.5 * d, f.y, f.p[1] + u[1] * 0.5 * d];
                        out.push(Scenery { kind: scenery::PORTAL, pts: vec![foot, [foot[0] + u[0], f.y, foot[2] + u[1]]], half: 3.2, height: 6.8, ends: None });
                    }
                }
                _ => {}
            }
            i = j + 1;
        }
    }
    let portals: Vec<String> = out.iter().filter(|s| s.kind == scenery::PORTAL).map(|s| format!("({:.0}, {:.0})", s.pts[0][0], s.pts[0][2])).collect();
    rep.push(format!("railway structures: {} bridges, {} tunnel portals at {}", out.len() - portals.len(), portals.len(), portals.join(" ")));
    (out, rep)
}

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
            let l = line::dist(a, b);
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
pub fn wall_solids(w: &crate::format::Wall) -> Vec<Solid> {
    if w.kind == crate::format::wall::KERB || w.kind == crate::format::wall::TERRACE {
        return Vec::new();
    }
    let h = 0.5 * w.thick;
    (0..w.pts.len().saturating_sub(1))
        .filter_map(|i| {
            let (a, b) = (w.pts[i], w.pts[i + 1]);
            let l = line::dist(a, b);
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

/// A railway deck's plan as the game draws it (`structures_view::rail_bridge`, and
/// `bridge_solids` here): its line (`Scenery::pts`), arc length along it, the normals, and
/// its end faces (`Scenery::ends`: square to the line unless given; a skewed deck is a
/// parallelogram in plan, its ends along the abutments).
pub struct DeckFrame<'a> {
    pts: &'a [[f64; 3]],
    nrm: Vec<P2>,
    acc: Vec<f64>,
    pub total: f64,
    /// Per end (start, end): the along-the-line shift of the end face per metre of lateral
    /// offset (positive: further along the line, at the left side).
    shift: [f64; 2],
}

impl<'a> DeckFrame<'a> {
    pub fn new(sc: &'a Scenery) -> Option<DeckFrame<'a>> {
        let pts = &sc.pts[..];
        let n = pts.len();
        if n < 2 {
            return None;
        }
        let nrm: Vec<P2> = (0..n)
            .map(|i| {
                let (a, b) = (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)]);
                let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
                let l = dx.hypot(dz).max(1e-9);
                [-dz / l, dx / l]
            })
            .collect();
        let mut acc = vec![0.0; n];
        for i in 1..n {
            acc[i] = acc[i - 1] + (pts[i][0] - pts[i - 1][0]).hypot(pts[i][2] - pts[i - 1][2]);
        }
        let total = acc[n - 1];
        // (an end face along c: a point s to the left lies s (c.t)/(c.n) along the line;
        // at most 2.5 m per metre, about 68 degrees of skew)
        let shift = match sc.ends {
            Some(e) => [0, 1].map(|k| {
                let i = if k == 0 { 0 } else { n - 1 };
                let (nm, c) = (nrm[i], e[k]);
                let tg = [nm[1], -nm[0]];
                let cn = c[0] * nm[0] + c[1] * nm[1];
                let ct = c[0] * tg[0] + c[1] * tg[1];
                if cn.abs() < 1e-6 { 0.0 } else { (ct / cn).clamp(-2.5, 2.5) }
            }),
            None => [0.0, 0.0],
        };
        Some(DeckFrame { pts, nrm, acc, total, shift })
    }

    /// The point at arc length u (run on straight past the ends): position, formation
    /// level, unit left normal.
    pub fn along(&self, u: f64) -> (P2, f64, P2) {
        let (pts, acc, n) = (self.pts, &self.acc, self.pts.len());
        let k = acc.partition_point(|&a| a < u).clamp(1, n - 1);
        let f = (u - acc[k - 1]) / (acc[k] - acc[k - 1]).max(1e-9);
        let (f, nm) = if u < 0.0 {
            (f, self.nrm[0])
        } else if u > self.total {
            (f, self.nrm[n - 1])
        } else {
            (f.clamp(0.0, 1.0), self.nrm[k])
        };
        let p = [pts[k - 1][0] + f * (pts[k][0] - pts[k - 1][0]), pts[k - 1][2] + f * (pts[k][2] - pts[k - 1][2])];
        let fy = f.clamp(0.0, 1.0);
        (p, pts[k - 1][1] + fy * (pts[k][1] - pts[k - 1][1]), nm)
    }

    /// Arc length of the end faces at lateral offset `s` (left positive): (start, end).
    pub fn ends_at(&self, s: f64) -> (f64, f64) {
        (s * self.shift[0], self.total + s * self.shift[1])
    }

    /// The deck's line at lateral offset `s`, at fraction `lam` of the way from its start
    /// face to its end face: plan position and formation level.
    pub fn edge(&self, s: f64, lam: f64) -> (P2, f64) {
        let (u0, u1) = self.ends_at(s);
        let (p, y, nm) = self.along(u0 + lam * (u1 - u0));
        ([p[0] + s * nm[0], p[1] + s * nm[1]], y)
    }

    /// Fraction of the way along the line at sample i.
    pub fn lam(&self, i: usize) -> f64 {
        self.acc[i] / self.total.max(1e-9)
    }

    /// An abutment block at end `end` (0 start, 1 end) as the game draws it: its plan (a
    /// parallelogram along the end face, `half + 0.6` either side of the line, from 0.2 m
    /// outside the end to 2.2 m in), and the formation level at the end.
    pub fn abutment(&self, end: usize, half: f64) -> ([P2; 4], f64) {
        let w = half + 0.6;
        let dir = if end == 0 { 1.0 } else { -1.0 };
        let corner = |s: f64, back: f64| {
            let (u0, u1) = self.ends_at(s);
            let u = if end == 0 { u0 } else { u1 } + dir * back;
            let (p, _, nm) = self.along(u);
            [p[0] + s * nm[0], p[1] + s * nm[1]]
        };
        let y = self.along(if end == 0 { 0.0 } else { self.total }).1;
        ([corner(-w, -0.2), corner(w, -0.2), corner(w, 2.2), corner(-w, 2.2)], y)
    }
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
pub fn arch_spans(total: f64, ground: &dyn Fn(f64) -> f64) -> Vec<(f64, f64, bool)> {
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

/// A tunnel portal's headwall top line as the game draws it
/// (`structures_view::portal_scenery`): the straight line across that fits the ground
/// (`ground(d, a)` over the foot, d across, a into the hill) 3.5 and 5 m behind the face
/// from wing end to wing end (a sloping top on a sidelong hill, no steps where the hill is
/// rough). [`portal_top_at`] gives its height at an offset.
pub fn portal_top(ground: &dyn Fn(f64, f64) -> f64, half: f64) -> [f64; 2] {
    let (mut n, mut sd, mut sg, mut sdd, mut sdg) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let mut d = -half - 3.0;
    while d <= half + 3.0 + 1e-9 {
        for a in [3.5, 5.0] {
            let g = ground(d, a);
            if g.is_finite() {
                n += 1.0;
                sd += d;
                sg += g;
                sdd += d * d;
                sdg += d * g;
            }
        }
        d += 1.0;
    }
    if n < 2.0 {
        return [0.0, 0.0];
    }
    let den = n * sdd - sd * sd;
    let b = if den.abs() > 1e-9 { (n * sdg - sd * sg) / den } else { 0.0 };
    [(sg - b * sd) / n, b]
}

/// The headwall's top over its foot at offset `d` on the line [`portal_top`] fitted: 0.3 m
/// over it, at least 1 m and at most 5 m over the crown (`h`).
pub fn portal_top_at(fit: [f64; 2], d: f64, h: f64) -> f64 {
    (fit[0] + fit[1] * d).clamp(h + 0.7, h + 4.7) + 0.3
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
