//! Junctions: wherever ribbons come close, one continuous paved surface baked into a
//! raster patch (see `format::Patch`), with the islands it encloses and its paint.
//!
//! Rules (no per-junction special cases):
//! - every ribbon's asphalt is paved; the union is closed with a `FILLET` m disc (the
//!   corner fillets where ribbons meet);
//! - unpaved areas the paved surface encloses are islands: raised with a kerb where the
//!   orthophoto shows no road colour there, painted (hatched) otherwise;
//! - paved height: the ribbons' own design surfaces, blended with weights that fall off
//!   across each ribbon's asphalt edge (the route weighs four times a link), extended
//!   smoothly (pull-push) over the fillets and islands; around the paved area the ground
//!   follows the usual embankment rule from that extended surface;
//! - paint: each ribbon's lines where they do not lie on another ribbon's asphalt (edge
//!   lines that do become broken lines, as across a junction mouth), the route's hatched
//!   median, stop and give-way lines where OSM tags a stop / give-way node, at the point
//!   where the tagged road's centre line enters the other road's asphalt.

use super::input::{Node, Ortho};
use super::line;
use super::line::P2;
use crate::format::{flags, paint, Island, Paint, Patch, Wall};
use crate::terrain::{shoulder, Hit, SceneTerrain, BLEND0, BLEND1, EMBANK_SLOPE, KERB_UP, LINE_W, VERGE_DROP, VERGE_EDGE, WALL_CUT};

pub const CELL: f64 = 0.5;
/// Corner fillet radius [m].
pub const FILLET: f64 = 2.5;
/// Patch border band where it blends back to the ribbon composition [m].
pub const BLEND: f64 = 6.0;
/// Margin around the overlap of ribbons [m].
pub const MARGIN: f64 = 14.0;
/// A ribbon's weight in the paved height fades to nothing over this distance before its
/// ends [m].
pub const END_FADE: f64 = 12.0;
/// Kerb height of raised islands [m].
pub const KERB: f64 = 0.15;

/// Margin round a square's outline in its patch [m] (the blend band and the verge).
const SQUARE_MARGIN: f64 = BLEND + 3.0;
/// Over this distance from a street's asphalt a square's own level (the lidar plane)
/// takes over from the street's surface [m].
const SQUARE_JOIN: f64 = 5.0;
/// Two joined ribbons (one a street) whose levels differ by more than this plus a
/// quarter of the gap between their asphalt edges are not paved across [m].
const LEVELS_APART: f64 = 0.5;
/// A rise between neighbouring cells of a street junction steeper than this (rise over
/// run) is a jump, levelled out (the steepest street is 34 %).
const JUMP: f64 = 0.5;
/// A square keeps this far from the asphalt of a street at another level [m].
const SQUARE_APART: f64 = 4.0;
/// Paving within this distance of a `LevelWall` keeps its own side's level [m] (fading
/// out over the next `HOLD_FADE` m); unpaved ground within `HOLD_GAP` m of the wall
/// takes its side's level too (the strip between a street's edge and the wall).
const HOLD: f64 = 6.0;
const HOLD_FADE: f64 = 3.0;
const HOLD_GAP: f64 = 3.0;
/// A level wall's hold fades in over this distance from its ends [m].
const HOLD_END: f64 = 10.0;
/// A barrier wall's own smoothing (see `build`) fades in over this distance from its ends
/// [m], and away from the main roads' asphalt over this distance.
const BARRIER_END: f64 = 1.5;
const BARRIER_FREE: f64 = 1.5;
/// It reaches abreast of the wall as far as the wall's hold, and past the wall's ends fades
/// out between these distances [m] (a hairpin a few metres on keeps the plain smoothing).
const BARRIER_REACH: [f64; 2] = [2.5, 5.5];
/// A street's edge over a lower square is held by a wall where it stands at least this
/// far above the square's floor [m] ...
const LOT_STEP: f64 = 1.0;
/// A digitised wall's hold acts from this step up [m]: along a ramp beside it, from the
/// ramp's top, where the two levels part (from `LOT_STEP` the hold came in late, the
/// ramp below it blurred up to the road above, and caught up in a few metres).
const LOT_WALL_STEP: f64 = 0.25;
/// ... and the lidar falls at least this share of that from 2 m inside the edge to 3 m
/// past it (a near-vertical step: the lidar's 1 m raster rounds it off, and the ribbon
/// may lie a metre off the lidar's step) ...
const LOT_STEEP: f64 = 0.5;
/// ... over a run of at least this [m].
const LOT_RUN: f64 = 6.0;

/// A retaining wall between two paved levels (a street above, a lower street or a car
/// park below): in a junction patch the paving on either side keeps its own level right
/// up to the wall (no blend, no slope across it: the step is the wall's face). Per point:
/// the levels above and below and the horizontal unit vector towards the higher side.
#[derive(Clone, Debug)]
pub struct LevelWall {
    pub pts: Vec<P2>,
    pub high: Vec<f64>,
    pub low: Vec<f64>,
    pub up: Vec<P2>,
    pub thick: f64,
    /// The least step between the two levels the hold acts on [m] (below it the paving
    /// either side is one surface).
    pub step: f64,
    /// The hold fades in over this distance from the wall's ends [m] (`HOLD_END`).
    pub end: f64,
    /// The higher side is a street all along (a digitised wall, not a terrace): the step
    /// between the two levels is the wall's, and the junction smoothing keeps it out of
    /// the street's surface (see `build`).
    pub barrier: bool,
}

/// How far from a terrace wall's line (`digitised::LotWall::terrace`) the road above is
/// looked for [m].
const TERRACE_REACH: f64 = 10.0;

/// Thickness of a street's wall over a lower square [m]: its face just past the street's
/// formation, its body wide enough to take the step between the patch's 0.5 m nodes.
pub const LOT_THICK: f64 = 1.0;
/// Parapet of a street's wall over a lower level: its top this far above the higher
/// paving (as `street`'s walls between two streets).
pub const LOT_PARAPET: f64 = 0.75;

/// Walls along the streets' edges over a lower square (a car park a few metres below a
/// street, the lidar a near-vertical step between them): a retaining wall `LOT_THICK`
/// thick just past the street's formation, from the square's floor up to a parapet `LOT_PARAPET` over the
/// street (wall flags on its samples), where the street's edge stands `LOT_STEP` m or more
/// above the floor and the lidar falls `LOT_STEEP` of that across the edge, over
/// `LOT_RUN` m or more; not within 3.5 m of a wall already there (`have`). The floor: the square's
/// level 5 m past the edge. Returns the walls, their levels and the report.
pub fn square_walls(t: &SceneTerrain, roads: &mut [crate::format::Road], squares: &[Square], have: &[Vec<P2>]) -> (Vec<Wall>, Vec<LevelWall>, String) {
    let mut walls = Vec::new();
    let mut levels = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let near_have = |p: P2| have.iter().any(|w| w.windows(2).any(|s| super::features::seg_dist(s[0], s[1], p) < 3.5));
    for (ri, road) in roads.iter_mut().enumerate() {
        if !t.is_street(ri) {
            continue;
        }
        let n = road.samples.len();
        for sd in [-1.0f64, 1.0] {
            let k = (sd > 0.0) as usize;
            // Per sample: (wall point, floor, edge level), or None.
            let want: Vec<Option<(P2, f64, f64, usize)>> = (0..n)
                .map(|i| {
                    let q = &road.samples[i];
                    if q.flags & flags::CLOSED != 0 {
                        return None;
                    }
                    let e = q.hw[k] + q.verge.max(q.kerb[k]);
                    let at = |u: f64| [q.p[0] + sd * u * q.n[0], q.p[1] + sd * u * q.n[1]];
                    // (not in a structure; the square reaching the wall)
                    if t.hits(q.p[0], q.p[1]).iter().flatten().any(|h| h.road == ri && h.gap != u16::MAX) {
                        return None;
                    }
                    // (the square within 6 m: a corner of it may leave a strip of ground)
                    // (the square below there, not another street through it at this one's
                    // level)
                    let ye = t.design_y(ri, q.s, sd * q.hw[k]);
                    let lot = |u: f64| {
                        let p = at(e + u);
                        !t.hits(p[0], p[1]).iter().flatten().any(|h| h.road != ri && h.beyond == 0.0 && h.gap == u16::MAX && h.d.abs() <= h.lat.asphalt(h.d) + 1.0 && t.design_y(h.road, h.s, h.d) > ye - LOT_STEP)
                    };
                    let qi = squares.iter().position(|s| [2.0, 4.0, 6.0].iter().filter(|&&u| s.contains(at(e + u)) && lot(u)).count() >= 2)?;
                    let wp = at(e + 0.5 * LOT_THICK);
                    // (not on another road's formation, nor beside a wall already there)
                    if t.hits(wp[0], wp[1]).iter().flatten().any(|h| h.road != ri && h.beyond == 0.0 && h.gap == u16::MAX && h.d.abs() <= h.lat.formation(h.d)) || near_have(wp) {
                        return None;
                    }
                    let f5 = at(e + 5.0);
                    let floor = squares[qi].level(f5).min(t.natural(f5[0], f5[1]) + 0.5);
                    let step = ye - floor;
                    let (n0, n3) = (at(e - 2.0), at(e + 3.0));
                    let fall = t.natural(n0[0], n0[1]) - t.natural(n3[0], n3[1]);
                    (step >= LOT_STEP && fall >= LOT_STEEP * step).then_some((wp, floor, ye, qi))
                })
                .collect();
            // Runs (gaps of up to 3 samples closed), `LOT_RUN` m or longer.
            let mut i = 0;
            while i < n {
                if want[i].is_none() {
                    i += 1;
                    continue;
                }
                let mut j = i;
                let mut last = i;
                while j < n {
                    if want[j].is_some() {
                        last = j;
                    } else if j - last > 3 {
                        break;
                    }
                    j += 1;
                }
                let run: Vec<usize> = (i..=last).filter(|&m| want[m].is_some()).collect();
                if road.samples[last].s - road.samples[i].s >= LOT_RUN && run.len() >= 3 {
                    let mut w = Wall { pts: Vec::new(), foot: Vec::new(), top: Vec::new(), thick: LOT_THICK, kind: crate::format::wall::RETAINING };
                    let mut lw = LevelWall { pts: Vec::new(), high: Vec::new(), low: Vec::new(), up: Vec::new(), thick: LOT_THICK, step: LOT_STEP, end: HOLD_END, barrier: false };
                    for &m in &run {
                        let (wp, floor, ye, _) = want[m].unwrap();
                        let q = &road.samples[m];
                        w.pts.push(wp);
                        w.foot.push(floor - 0.3);
                        w.top.push(ye + LOT_PARAPET);
                        lw.pts.push(wp);
                        lw.high.push(ye);
                        lw.low.push(floor);
                        lw.up.push([-sd * q.n[0], -sd * q.n[1]]);
                    }
                    for m in i..=last {
                        road.samples[m].flags |= if k == 0 { flags::WALL_LEFT } else { flags::WALL_RIGHT };
                    }
                    let (a, b) = (road.samples[i].s, road.samples[last].s);
                    let qi = want[i].unwrap().3;
                    names.push(format!("{} s {:.0}-{:.0} over {} ({:.1}-{:.1} m high)", road.name, a, b, squares[qi].name, lw.high.iter().zip(&lw.low).map(|(h, l)| h - l).fold(f64::INFINITY, f64::min), lw.high.iter().zip(&lw.low).map(|(h, l)| h - l).fold(0.0, f64::max)));
                    walls.push(w);
                    levels.push(lw);
                }
                i = last + 1;
            }
        }
    }
    let line = format!("streets over lower squares: {} retaining walls{}{}", walls.len(), if names.is_empty() { "" } else { ": " }, names.join("; "));
    (walls, levels, line)
}

/// The digitised walls between a square and the higher ground beside it
/// (`digitised::LotWall`): the higher side and both levels 4 m either side, a street's
/// design where a street's asphalt is there (the road above, a ramp below), else the
/// square's own level (below), else the lidar. A street's edge along the wall gets its
/// wall flag (no embankment out from it). Returns the walls, their levels and the report.
pub fn lot_walls(lot_walls: &[super::digitised::LotWall], frame: &crate::geo::LocalFrame, t: &SceneTerrain, roads: &mut [crate::format::Road], grid: &mut crate::format::Grid, dem: &dyn Fn(P2) -> f64, squares: &[Square]) -> (Vec<Wall>, Vec<LevelWall>, String) {
    let street_y = |p: P2| {
        t.hits(p[0], p[1])
            .iter()
            .flatten()
            .filter(|h| t.is_street(h.road) && h.beyond == 0.0 && h.gap == u16::MAX && h.d.abs() <= h.lat.asphalt(h.d))
            .min_by(|a, b| a.d.abs().total_cmp(&b.d.abs()))
            .map(|h| t.design_y(h.road, h.s, h.d))
    };
    // (below the wall, a street running along it: its asphalt edge on the wall's side, so
    // the floor held flat up to the wall meets that edge - held at the street's crown 4 m
    // out, the floor stood 7-9 cm over the edge, a trough along it seen as a lighter strip
    // 1 m out from the arches car park's wall)
    let road_edge_y = |p: P2, wall: P2, street: bool| {
        t.hits(p[0], p[1])
            .iter()
            .flatten()
            .filter(|h| (!street || t.is_street(h.road)) && h.beyond == 0.0 && h.gap == u16::MAX && h.d.abs() <= h.lat.asphalt(h.d))
            .min_by(|a, b| a.d.abs().total_cmp(&b.d.abs()))
            .map(|h| {
                let (dl, dr) = (-h.lat.asphalt(-1.0), h.lat.asphalt(1.0));
                let (ql, qr) = (t.point(h.road, h.seg, h.t, dl), t.point(h.road, h.seg, h.t, dr));
                let d = if line::dist(ql, wall) < line::dist(qr, wall) { dl } else { dr };
                t.design_y(h.road, h.s, d)
            })
    };
    let street_edge_y = |p: P2, wall: P2| road_edge_y(p, wall, true);
    let mut walls = Vec::new();
    let mut levels = Vec::new();
    let mut names = Vec::new();
    for lw in lot_walls {
        let pts: Vec<P2> = lw.utm.iter().map(|&u| frame.to_local(u)).collect();
        let n = pts.len();
        if n < 2 {
            continue;
        }
        let nrm = |i: usize| {
            let (a, b) = (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)]);
            let l = line::dist(a, b).max(1e-9);
            [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
        };
        let at = |i: usize, u: f64| {
            let m = nrm(i);
            [pts[i][0] + u * m[0], pts[i][1] + u * m[1]]
        };
        let vote: f64 = (0..n).map(|i| dem(at(i, 4.0)) - dem(at(i, -4.0))).sum();
        let sg = if vote >= 0.0 { 1.0 } else { -1.0 };
        let thick = lw.thick.unwrap_or(LOT_THICK);
        let parapet = if lw.terrace { 0.0 } else { lw.parapet.unwrap_or(LOT_PARAPET) };
        let mut w = Wall { pts: pts.clone(), foot: Vec::new(), top: Vec::new(), thick, kind: crate::format::wall::RETAINING };
        let mut l = LevelWall { pts: pts.clone(), high: Vec::new(), low: Vec::new(), up: Vec::new(), thick, step: LOT_WALL_STEP, end: lw.hold_end.unwrap_or(HOLD_END), barrier: !lw.terrace };
        // (a terrace: per point the road's formation edge on the higher side, its distance
        // from the wall's line and the road's surface there, within `TERRACE_REACH`)
        let edge = |i: usize| {
            // (from past the wall's higher face; a formation over 1 m above the lower side)
            let floor = dem(at(i, -sg * 4.0)) + 1.0;
            (3..=(TERRACE_REACH / 0.25) as usize).map(|j| 0.25 * j as f64).find_map(|u| {
                let q = at(i, sg * u);
                let y = t.height_at(q[0], q[1]);
                (t.formation_gap(q[0], q[1]) < 0.0 && y > floor).then_some((u, y))
            })
        };
        let edges: Vec<Option<(f64, f64)>> = (0..n).map(|i| if lw.terrace { edge(i) } else { None }).collect();
        let mut over_main = false;
        for i in 0..n {
            let (ph, pl) = (at(i, sg * 4.0), at(i, -sg * 4.0));
            // (no street 4 m up: a narrow one closer, at its edge on the wall's side)
            let near_street = || (1..=16).map(|j| 0.25 * j as f64).find_map(|u| street_edge_y(at(i, sg * (0.5 * thick + u)), pts[i]));
            let street_high = edges[i].is_none().then(|| street_y(ph).or_else(near_street)).flatten();
            l.barrier &= street_high.is_some();
            let high = edges[i].map(|e| e.1).or(street_high).unwrap_or_else(|| dem(ph));
            // (a road that is not a street below: its edge too, ahead of the lidar)
            let street_low = street_edge_y(pl, pts[i]);
            let square_low = street_low.is_none().then(|| squares.iter().find(|q| q.contains(pl)).map(|q| q.level(pl))).flatten();
            let main_low = (street_low.is_none() && square_low.is_none()).then(|| road_edge_y(pl, pts[i], false)).flatten();
            over_main |= main_low.is_some();
            let low = street_low.or(square_low).or(main_low)
                // (no road or square below: the lidar 4 m out; for a narrow edge, its
                // thickness given, the ground at its foot - 4 m out, down a bank beside
                // Via Tusa, sank the terrain by the foot into a pit, a slot to the sky)
                .unwrap_or_else(|| if lw.thick.is_some() { dem(at(i, -sg * (0.5 * thick + 0.5))) - 0.25 } else { dem(pl) });
            let m = nrm(i);
            w.foot.push(low - 0.3);
            w.top.push(high + parapet);
            l.high.push(high);
            l.low.push(low);
            l.up.push([sg * m[0], sg * m[1]]);
        }
        // The terrace: the grid's nodes between the wall's line and the road's formation
        // edge set to the edge's level (the lidar's ground there dipped up to 0.6 m between
        // them, folds behind the wall's top).
        let mut levelled = (0usize, 0.0f64);
        if lw.terrace {
            let bb = pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
            let g = &mut grid.fine;
            let (cell, gx0, gz0) = (g.cell, g.x0, g.z0);
            let (i0, i1) = (((bb[0] - TERRACE_REACH - gx0) / cell).floor().max(0.0) as usize, (((bb[1] + TERRACE_REACH - gx0) / cell).ceil().max(0.0) as usize).min(g.nx - 1));
            let (k0, k1) = (((bb[2] - TERRACE_REACH - gz0) / cell).floor().max(0.0) as usize, (((bb[3] + TERRACE_REACH - gz0) / cell).ceil().max(0.0) as usize).min(g.nz - 1));
            for k in k0..=k1 {
                for gi in i0..=i1 {
                    let p = g.pos(gi, k);
                    // (abreast of a segment, on the higher side, short of the road's edge)
                    let hit = (0..n - 1).find_map(|i| {
                        let (a, b) = (pts[i], pts[i + 1]);
                        let l = line::dist(a, b).max(1e-9);
                        let u = ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (l * l);
                        let m = [sg * -(b[1] - a[1]) / l, sg * (b[0] - a[0]) / l];
                        let o = (p[0] - a[0]) * m[0] + (p[1] - a[1]) * m[1];
                        let (ea, eb) = (edges[i]?, edges[i + 1]?);
                        let reach = ea.0 + u * (eb.0 - ea.0);
                        ((0.0..=1.0).contains(&u) && o > 0.0 && o < reach).then(|| ea.1 + u * (eb.1 - ea.1))
                    });
                    let Some(y) = hit else { continue };
                    let (px, pz) = (p[0], p[1]);
                    if t.formation_gap(px, pz) < 0.0 {
                        continue;
                    }
                    let old = g.get(gi, k) as f64;
                    if old.is_finite() {
                        levelled = (levelled.0 + 1, levelled.1.max((y - old).abs()));
                        g.set(gi, k, y as f32);
                    }
                }
            }
        }
        l.barrier &= over_main;
        let hmin = l.high.iter().zip(&l.low).map(|(h, lo)| h - lo).fold(f64::INFINITY, f64::min);
        let hmax = l.high.iter().zip(&l.low).map(|(h, lo)| h - lo).fold(0.0, f64::max);
        names.push(format!("{} ({:.0} m, {:.1}-{:.1} m high{})", lw.name, line::length(&pts), hmin, hmax, if lw.terrace { format!("; a level terrace behind it: {} ground nodes set to the road's edge level, by up to {:.2} m", levelled.0, levelled.1) } else { String::new() }));
        for (ri, road) in roads.iter_mut().enumerate() {
            if !t.is_street(ri) {
                continue;
            }
            for q in road.samples.iter_mut() {
                for k in 0..2 {
                    let u = (q.hw[k] + q.verge.max(q.kerb[k]) + 0.5 * thick) * if k == 0 { -1.0 } else { 1.0 };
                    let e = [q.p[0] + u * q.n[0], q.p[1] + u * q.n[1]];
                    if pts.windows(2).any(|sg| super::features::seg_dist(sg[0], sg[1], e) < 0.75) {
                        q.flags |= if k == 0 { flags::WALL_LEFT } else { flags::WALL_RIGHT };
                    }
                }
            }
        }
        walls.push(w);
        levels.push(l);
    }
    (walls, levels, format!("digitised walls under higher ground: {}", names.join("; ")))
}

/// Where a point stands by the level walls: abreast of one, within `HOLD + HOLD_FADE`.
#[derive(Clone, Copy)]
struct Side {
    wall: usize,
    /// Signed distance towards the higher side from the line where the levels part [m]
    /// (≥ 0: the higher side; see `level_side`).
    o: f64,
    high: f64,
    low: f64,
    /// Fade-in from the wall's ends (0-1).
    fade: f64,
    /// The wall's `LevelWall::barrier`.
    barrier: bool,
    /// Distance along the line from its nearer end [m] (negative a little past an end).
    from_end: f64,
}

impl Side {
    fn hi(&self) -> bool {
        self.o >= 0.0
    }
    fn mid(&self) -> f64 {
        0.5 * (self.high + self.low)
    }
    /// A barrier wall's own smoothing and hold, faded in from its ends over `BARRIER_END`
    /// (from a little past them) and with the step between the levels.
    fn barrier_in(&self) -> f64 {
        smoothstep((self.from_end + 0.3) / BARRIER_END) * smoothstep((self.high - self.low - 0.25) / 0.5)
    }
}

fn level_side(walls: &[LevelWall], p: P2) -> Option<Side> {
    let mut best: Option<(f64, Side)> = None;
    for (wi, w) in walls.iter().enumerate() {
        let total: f64 = w.pts.windows(2).map(|s| line::dist(s[0], s[1])).sum();
        // The nearest point of the line (at a bend between two segments, the outside of
        // the bend included); abreast of the line only up to a little past its own ends.
        let mut near: Option<(f64, usize, f64, f64)> = None;
        let mut acc = 0.0;
        for i in 0..w.pts.len() - 1 {
            let (a, b) = (w.pts[i], w.pts[i + 1]);
            let l = line::dist(a, b);
            if l < 1e-6 {
                continue;
            }
            let u = ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / l;
            let uc = u.clamp(0.0, l);
            let dist = (p[0] - a[0] - (b[0] - a[0]) * uc / l).hypot(p[1] - a[1] - (b[1] - a[1]) * uc / l);
            if near.is_none_or(|n| dist < n.0) {
                near = Some((dist, i, u, acc));
            }
            acc += l;
        }
        let Some((dist, i, u, acc)) = near else { continue };
        let (a, b) = (w.pts[i], w.pts[i + 1]);
        let l = line::dist(a, b);
        if (i == 0 && u < -0.3) || (i + 2 == w.pts.len() && u > l + 0.3) || dist > HOLD + HOLD_FADE || best.as_ref().is_some_and(|b| dist >= b.0) {
            continue;
        }
        let e = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let uu = u.clamp(0.0, l) / l;
        let up = [w.up[i][0] + (w.up[i + 1][0] - w.up[i][0]) * uu, w.up[i][1] + (w.up[i + 1][1] - w.up[i][1]) * uu];
        let q = [a[0] + e[0] * u.clamp(0.0, l), a[1] + e[1] * u.clamp(0.0, l)];
        let along = acc + u.clamp(0.0, l);
        // (The step between the 0.5 m raster's nodes either side of the line `o` = 0 falls
        // within the cell across it: that line half a cell behind the wall's lower face, so
        // the step stays out of sight behind it; in a wall a cell thick or more, its middle.)
        let o = (p[0] - q[0]) * up[0] + (p[1] - q[1]) * up[1] - (0.5 * CELL - 0.5 * w.thick).max(0.0);
        let (high, low) = (w.high[i] + (w.high[i + 1] - w.high[i]) * uu, w.low[i] + (w.low[i + 1] - w.low[i]) * uu);
        // (where the two levels come within the wall's `step` of each other the paving
        // either side is one surface again)
        if high - low >= w.step {
            let side = Side { wall: wi, o, high, low, fade: smoothstep(along.min(total - along) / w.end) * smoothstep((high - low - w.step) / 0.5), barrier: w.barrier, from_end: (acc + u).min(total - acc - u) };
            best = Some((dist, side));
        }
    }
    best.map(|b| b.1)
}

/// A paved square or car park (see `digitised`): outline and its level, the lidar ground
/// smoothed (`level`: 1 m raster from `x0`, `z0`, `nx` wide).
pub struct Square {
    pub name: String,
    pub pts: Vec<P2>,
    pub level: Vec<f64>,
    pub x0: f64,
    pub z0: f64,
    pub nx: usize,
    /// Outline points along which a parapet stands.
    pub parapet: Vec<usize>,
    /// Drawn as asphalt (no paving outline).
    pub asphalt: bool,
    /// Drawn in the village pavements' grey (`paint::PAVEMENT`).
    pub pavement: bool,
    /// Paved in stone setts (`paint::SETTS`).
    pub setts: bool,
}

impl Square {
    pub fn bbox(&self) -> [f64; 4] {
        self.pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])])
    }
    /// Signed distance to the outline (negative inside) [m].
    pub fn signed_distance(&self, p: P2) -> f64 {
        let n = self.pts.len();
        let mut d = f64::INFINITY;
        for i in 0..n {
            let (a, b) = (self.pts[i], self.pts[(i + 1) % n]);
            let (ex, ez) = (b[0] - a[0], b[1] - a[1]);
            let l2 = (ex * ex + ez * ez).max(1e-12);
            let u = (((p[0] - a[0]) * ex + (p[1] - a[1]) * ez) / l2).clamp(0.0, 1.0);
            d = d.min((p[0] - a[0] - u * ex).hypot(p[1] - a[1] - u * ez));
        }
        if self.contains(p) { -d } else { d }
    }
    pub fn contains(&self, p: P2) -> bool {
        super::features::inside(&self.pts, p)
    }
    pub fn level(&self, p: P2) -> f64 {
        let nz = self.level.len() / self.nx;
        let fx = (p[0] - self.x0).clamp(0.0, (self.nx - 1) as f64);
        let fz = (p[1] - self.z0).clamp(0.0, (nz - 1) as f64);
        let (i, k) = ((fx as usize).min(self.nx - 2), (fz as usize).min(nz - 2));
        let (u, v) = (fx - i as f64, fz - k as f64);
        let at = |i: usize, k: usize| self.level[k * self.nx + i];
        (at(i, k) * (1.0 - u) + at(i + 1, k) * u) * (1.0 - v) + (at(i, k + 1) * (1.0 - u) + at(i + 1, k + 1) * u) * v
    }
}

pub struct Junctions {
    pub patches: Vec<Patch>,
    pub islands: Vec<Island>,
    pub paint: Vec<Paint>,
    pub report: Vec<String>,
}

fn smoothstep(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Hits that are on a ribbon's own formation range (not beyond its ends, not in a
/// structure).
fn on_ribbon(h: &Hit) -> bool {
    h.beyond == 0.0 && h.gap == u16::MAX && h.lat.flags & flags::CLOSED == 0
}

/// A ribbon's design surface at a hit; on a kerbed side the carriageway's own surface
/// carried across the pavement (the kerb is added separately: `Patch::kerb`).
fn design(t: &SceneTerrain, h: &Hit) -> f64 {
    let d = if h.lat.pavement(h.d) > 0.0 { h.d.clamp(-h.lat.hw[0], h.lat.hw[1]) } else { h.d };
    t.centre_y(h.road, h.seg, h.t) + h.lat.offset(d)
}

/// Two street ribbons, one carrying the other straight on at a node (a street split in two
/// where a side street joins it): their ends there (road, 0 first / 1 last) and the node.
struct Through {
    ends: [(usize, usize); 2],
    at: P2,
}

/// The street ribbons whose ends meet (within 0.5 m) with directions over the last
/// `THROUGH_LOOK` m within 30 degrees of straight on.
fn through_pairs(t: &SceneTerrain) -> Vec<Through> {
    let ends: Vec<Option<[(P2, P2); 2]>> = (0..t.road_count())
        .map(|r| {
            let ss = t.samples(r);
            if !t.is_street(r) || ss.len() < 2 {
                return None;
            }
            let out = |e: usize| {
                let p = ss[e].p;
                let q = if e == 0 { ss.iter().find(|q| line::dist(q.p, p) >= THROUGH_LOOK) } else { ss.iter().rev().find(|q| line::dist(q.p, p) >= THROUGH_LOOK) };
                let q = q.unwrap_or(&ss[if e == 0 { ss.len() - 1 } else { 0 }]).p;
                let l = line::dist(p, q).max(1e-9);
                (p, [(p[0] - q[0]) / l, (p[1] - q[1]) / l])
            };
            Some([out(0), out(ss.len() - 1)])
        })
        .collect();
    let mut v = Vec::new();
    for a in 0..ends.len() {
        for b in a + 1..ends.len() {
            let (Some(ea), Some(eb)) = (ends[a], ends[b]) else { continue };
            for (i, &(p, u)) in ea.iter().enumerate() {
                for (j, &(q, w)) in eb.iter().enumerate() {
                    if line::dist(p, q) < 0.5 && u[0] * w[0] + u[1] * w[1] < -THROUGH_COS {
                        v.push(Through { ends: [(a, i), (b, j)], at: p });
                    }
                }
            }
        }
    }
    v
}

/// A street's end is carried on by another's (`through_pairs`) when their directions over
/// the last `THROUGH_LOOK` m differ by under 30 degrees.
const THROUGH_LOOK: f64 = 4.0;
const THROUGH_COS: f64 = 0.866;
/// A side street's carriageway at a through street is made level across where the levelling
/// tilted it over this farther from the lidar ground's fall across than its design is (the fall over
/// +-`THROUGH_PROBE` m from its centre line, over its first `THROUGH_REACH[0]` m from the
/// node) [1].
const THROUGH_TILT: f64 = 0.05;
const THROUGH_PROBE: f64 = 1.5;
/// The hold (and the through street's carriageway a side street's hold yields to): whole along its first `THROUGH_REACH[0]` m from the node, gone at
/// `THROUGH_REACH[1]`; whole out to `THROUGH_CORE[0]` m from its centre line, gone at
/// `THROUGH_CORE[1]` [m].
const THROUGH_REACH: [f64; 2] = [6.0, 10.0];
const THROUGH_CORE: [f64; 2] = [1.6, 4.0];
/// How far past its end at the node a through street's carriageway reaches there (the wedge
/// beside the node that neither ribbon's own range covers) [m].
const THROUGH_PAST: f64 = 1.0;

/// Chamfer distance [m] from every cell to the nearest `true` cell.
fn distance(mask: &[bool], nx: usize, nz: usize) -> Vec<f32> {
    let big = 1e9f32;
    let mut d: Vec<f32> = mask.iter().map(|&m| if m { 0.0 } else { big }).collect();
    let (a, b) = (CELL as f32, (CELL * std::f64::consts::SQRT_2) as f32);
    for k in 0..nz {
        for i in 0..nx {
            let c = k * nx + i;
            let mut v = d[c];
            if i > 0 {
                v = v.min(d[c - 1] + a);
            }
            if k > 0 {
                v = v.min(d[c - nx] + a);
                if i > 0 {
                    v = v.min(d[c - nx - 1] + b);
                }
                if i + 1 < nx {
                    v = v.min(d[c - nx + 1] + b);
                }
            }
            d[c] = v;
        }
    }
    for k in (0..nz).rev() {
        for i in (0..nx).rev() {
            let c = k * nx + i;
            let mut v = d[c];
            if i + 1 < nx {
                v = v.min(d[c + 1] + a);
            }
            if k + 1 < nz {
                v = v.min(d[c + nx] + a);
                if i + 1 < nx {
                    v = v.min(d[c + nx + 1] + b);
                }
                if i > 0 {
                    v = v.min(d[c + nx - 1] + b);
                }
            }
            d[c] = v;
        }
    }
    d
}

/// Fill the unknown cells (`w == 0`) smoothly from the known ones (pull-push).
fn pull_push(v: &[f64], w: &[f64], nx: usize, nz: usize) -> Vec<f64> {
    if nx <= 1 && nz <= 1 {
        return v.to_vec();
    }
    let (cx, cz) = (nx.div_ceil(2), nz.div_ceil(2));
    let mut cv = vec![0.0; cx * cz];
    let mut cw = vec![0.0; cx * cz];
    for k in 0..nz {
        for i in 0..nx {
            let c = (k / 2) * cx + i / 2;
            cv[c] += v[k * nx + i] * w[k * nx + i];
            cw[c] += w[k * nx + i];
        }
    }
    for c in 0..cv.len() {
        if cw[c] > 0.0 {
            cv[c] /= cw[c];
        }
        cw[c] = cw[c].min(1.0);
    }
    let coarse = pull_push(&cv, &cw, cx, cz);
    let at = |i: f64, k: f64| {
        let fi = (i * 0.5 - 0.25).clamp(0.0, (cx - 1) as f64);
        let fk = (k * 0.5 - 0.25).clamp(0.0, (cz - 1) as f64);
        let (i0, k0) = (fi as usize, fk as usize);
        let (i1, k1) = ((i0 + 1).min(cx - 1), (k0 + 1).min(cz - 1));
        let (u, s) = (fi - i0 as f64, fk - k0 as f64);
        let r0 = coarse[k0 * cx + i0] * (1.0 - u) + coarse[k0 * cx + i1] * u;
        let r1 = coarse[k1 * cx + i0] * (1.0 - u) + coarse[k1 * cx + i1] * u;
        r0 * (1.0 - s) + r1 * s
    };
    let mut out = vec![0.0; nx * nz];
    for k in 0..nz {
        for i in 0..nx {
            let c = k * nx + i;
            let ww = w[c].min(1.0);
            out[c] = ww * v[c] + (1.0 - ww) * at(i as f64, k as f64);
        }
    }
    out
}

/// Steepest gradient the paved surface may take where ribbons of different heights meet.
const MAX_JOIN_GRADE: f64 = 0.08;

/// Past a street's open dead end, the ground keeps the end's own level this far [m] (a
/// landing) before it shapes toward the natural ground.
const LANDING: f64 = 2.0;

/// Where `h` lies past the open dead end of a street (no junction there) that stops
/// short of another ribbon (one within `LANDING` + 1 m of the point `LANDING` m past the end),
/// within `LANDING` of the end and across its formation: the end's own level there.
/// (Else the ground there was filled toward the other ribbon's level: a lip at the end,
/// 0.3 m on the street off Via Medici's bank at Castel di Tusa.)
fn landing(t: &SceneTerrain, h: &Hit) -> Option<f64> {
    if !t.is_street(h.road) || h.beyond <= 0.0 || h.beyond > LANDING || h.gap != u16::MAX || h.lat.flags & flags::CLOSED != 0 || h.d.abs() > h.lat.formation(h.d) {
        return None;
    }
    let ss = t.samples(h.road);
    let (end, next) = if h.s - ss[0].s < ss[ss.len() - 1].s - h.s { (0, 1) } else { (ss.len() - 1, ss.len() - 2) };
    if ss[end].flags & flags::ATTACHED != 0 {
        return None;
    }
    let (p, q) = (ss[end].p, ss[next].p);
    let l = line::dist(p, q).max(1e-6);
    let x = [p[0] + LANDING * (p[0] - q[0]) / l, p[1] + LANDING * (p[1] - q[1]) / l];
    t.hits(x[0], x[1])
        .into_iter()
        .flatten()
        .any(|o| o.road != h.road && o.beyond == 0.0 && o.d.abs() <= o.lat.formation(o.d) + LANDING + 1.0)
        .then(|| design(t, h))
}

/// Separable Gaussian blur of a node field (σ in cells; clamped at the borders).
pub fn blur_field(v: &[f64], nx: usize, nz: usize, sigma: f64) -> Vec<f64> {
    blur(v, nx, nz, sigma)
}

/// Separable Gaussian blur of a node field (σ in cells; clamped at the borders).
fn blur(v: &[f64], nx: usize, nz: usize, sigma: f64) -> Vec<f64> {
    if sigma <= 0.0 {
        return v.to_vec();
    }
    let r = (3.0 * sigma).ceil() as isize;
    let k: Vec<f64> = (-r..=r).map(|j| (-0.5 * (j as f64 / sigma).powi(2)).exp()).collect();
    let ks: f64 = k.iter().sum();
    let mut a = vec![0.0; nx * nz];
    for z in 0..nz {
        for x in 0..nx {
            let mut acc = 0.0;
            for (j, w) in (-r..=r).zip(&k) {
                let xi = (x as isize + j).clamp(0, nx as isize - 1) as usize;
                acc += w * v[z * nx + xi];
            }
            a[z * nx + x] = acc / ks;
        }
    }
    let mut b = vec![0.0; nx * nz];
    for z in 0..nz {
        for x in 0..nx {
            let mut acc = 0.0;
            for (j, w) in (-r..=r).zip(&k) {
                let zi = (z as isize + j).clamp(0, nz as isize - 1) as usize;
                acc += w * a[zi * nx + x];
            }
            b[z * nx + x] = acc / ks;
        }
    }
    b
}

/// Where ribbons of different design heights overlap (`spread` [m] per cell), the paved
/// surface is the blended heights smoothed with a Gaussian wide enough that a step of that
/// size becomes a slope of at most `MAX_JOIN_GRADE` (σ = spread / (grade √(2π))), the
/// width spread out around the overlap and varied smoothly (levels of a blur pyramid
/// interpolated); elsewhere the ribbons' own surfaces are kept exactly.
fn level_out(h: &[f64], spread: &[f64], nx: usize, nz: usize) -> Vec<f64> {
    let k = 1.0 / (MAX_JOIN_GRADE * (2.0 * std::f64::consts::PI).sqrt());
    let mut sig: Vec<f64> = spread.iter().map(|&d| (k * d).min(8.0)).collect();
    if sig.iter().all(|&s| s < 0.05) {
        return h.to_vec();
    }
    // Spread outwards: a cell takes σ from a neighbour less 0.5 per metre (so a σ reaches
    // 2σ away), two chamfer sweeps.
    let dec = 0.5 * CELL;
    let decd = dec * std::f64::consts::SQRT_2;
    for pass in 0..2 {
        let order: Vec<usize> = if pass == 0 { (0..nx * nz).collect() } else { (0..nx * nz).rev().collect() };
        for c in order {
            let (i, kk) = ((c % nx) as isize, (c / nx) as isize);
            let mut v = sig[c];
            for (di, dk, d) in [(-1, 0, dec), (1, 0, dec), (0, -1, dec), (0, 1, dec), (-1, -1, decd), (1, -1, decd), (-1, 1, decd), (1, 1, decd)] {
                let (a, b) = (i + di, kk + dk);
                if a >= 0 && b >= 0 && (a as usize) < nx && (b as usize) < nz {
                    v = v.max(sig[b as usize * nx + a as usize] - d);
                }
            }
            sig[c] = v;
        }
    }
    let sig = blur(&sig, nx, nz, 2.0 / CELL);
    let levels = [0.0, 0.5, 1.0, 2.0, 4.0, 8.0];
    let top = sig.iter().fold(0.0f64, |a, &b| a.max(b));
    let used = levels.iter().position(|&l| l >= top).unwrap_or(levels.len() - 1);
    let pyr: Vec<Vec<f64>> = levels[..=used].iter().map(|&l| blur(h, nx, nz, l / CELL)).collect();
    (0..nx * nz)
        .map(|c| {
            let s = sig[c].clamp(0.0, levels[used]);
            let j = levels[..used].iter().rposition(|&l| l <= s).unwrap_or(0);
            if j >= used {
                return pyr[used][c];
            }
            let u = (s - levels[j]) / (levels[j + 1] - levels[j]);
            pyr[j][c] + (pyr[j + 1][c] - pyr[j][c]) * u
        })
        .collect()
}

/// Boundary of a pixel component (Moore tracing), as cell centres in order.
fn trace(mask: &[bool], nx: usize, nz: usize) -> Vec<(usize, usize)> {
    let at = |i: i64, k: i64| i >= 0 && k >= 0 && (i as usize) < nx && (k as usize) < nz && mask[k as usize * nx + i as usize];
    let Some(s) = mask.iter().position(|&m| m) else { return vec![] };
    let start = ((s % nx) as i64, (s / nx) as i64);
    // Clockwise neighbours starting west.
    const N: [(i64, i64); 8] = [(-1, 0), (-1, -1), (0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1)];
    let mut out = vec![(start.0 as usize, start.1 as usize)];
    let mut cur = start;
    let mut from = 0usize; // direction index we came from (backtrack start)
    for _ in 0..(4 * nx * nz) {
        let mut found = None;
        for j in 0..8 {
            let dir = (from + j) % 8;
            let p = (cur.0 + N[dir].0, cur.1 + N[dir].1);
            if at(p.0, p.1) {
                found = Some((p, dir));
                break;
            }
        }
        let Some((p, dir)) = found else { break };
        if p == start && out.len() > 2 {
            break;
        }
        out.push((p.0 as usize, p.1 as usize));
        cur = p;
        from = (dir + 6) % 8;
    }
    out
}

fn smooth_ring(pts: &[P2], passes: usize) -> Vec<P2> {
    let mut p = pts.to_vec();
    let n = p.len();
    for _ in 0..passes {
        p = (0..n)
            .map(|i| {
                let a = p[(i + n - 1) % n];
                let b = p[i];
                let c = p[(i + 1) % n];
                [0.25 * a[0] + 0.5 * b[0] + 0.25 * c[0], 0.25 * a[1] + 0.5 * b[1] + 0.25 * c[1]]
            })
            .collect();
    }
    // Keep a point every ~0.75 m.
    let mut out: Vec<P2> = Vec::new();
    for q in p {
        if out.last().is_none_or(|l| (l[0] - q[0]).hypot(l[1] - q[1]) >= 0.75) {
            out.push(q);
        }
    }
    out
}

/// Distance from a polyline, and whether its nearest point is one of its ends with the point
/// past it (not abreast of the line).
fn abreast(pts: &[P2], p: P2) -> (f64, bool) {
    let mut best = (f64::INFINITY, false);
    let n = pts.len();
    for i in 0..n.saturating_sub(1) {
        let (a, b) = (pts[i], pts[i + 1]);
        let l = line::dist(a, b).max(1e-9);
        let u = ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / l;
        let uc = u.clamp(0.0, l);
        let d = (p[0] - a[0] - (b[0] - a[0]) * uc / l).hypot(p[1] - a[1] - (b[1] - a[1]) * uc / l);
        if d < best.0 {
            best = (d, (i == 0 && u < 0.0) || (i + 2 == n && u > l));
        }
    }
    best
}

/// Areas where two ribbons' formations (plus 2 m) overlap, clustered: one bbox each.
fn overlaps(t: &SceneTerrain, joined: &dyn Fn(usize, usize) -> bool, squares: &[Square]) -> Vec<[f64; 4]> {
    // Bridges and tunnels stay out of patches (a patch is one surface; a deck or a bore
    // floor is a level of its own): no overlap point whose box could reach one.
    let near_gap = |r: usize, s: f64| t.gaps(r).iter().any(|g| s > g.s[0] - MARGIN - 2.0 && s < g.s[1] + MARGIN + 2.0);
    let mut pts: Vec<P2> = Vec::new();
    for r in 0..t.road_count() {
        for (i, s) in t.samples(r).iter().enumerate() {
            if i % 2 != 0 || s.flags & flags::CLOSED != 0 || near_gap(r, s.s) {
                continue;
            }
            for d in [-(s.hw[0] + s.verge), 0.0, s.hw[1] + s.verge] {
                let p = [s.p[0] + d * s.n[0], s.p[1] + d * s.n[1]];
                let hits = t.hits(p[0], p[1]);
                if hits.iter().flatten().any(|h| h.road != r && h.beyond == 0.0 && near_gap(h.road, h.s)) {
                    continue;
                }
                let others = hits.into_iter().flatten().filter(|h| h.road != r && on_ribbon(h) && h.d.abs() <= h.lat.formation(h.d) + 2.0 && joined(r, h.road)).count();
                if others > 0 {
                    pts.push(p);
                }
            }
        }
    }
    // Cluster (single linkage within 2 * MARGIN).
    let mut boxes: Vec<[f64; 4]> = Vec::new();
    for p in pts {
        let b = [p[0] - MARGIN, p[0] + MARGIN, p[1] - MARGIN, p[1] + MARGIN];
        boxes.push(b);
    }
    // Each square with the paved margin round it and the patch's blend band.
    for sq in squares {
        let bb = sq.bbox();
        boxes.push([bb[0] - SQUARE_MARGIN, bb[1] + SQUARE_MARGIN, bb[2] - SQUARE_MARGIN, bb[3] + SQUARE_MARGIN]);
    }
    let mut merged = true;
    while merged {
        merged = false;
        let mut i = 0;
        while i < boxes.len() {
            let mut j = i + 1;
            while j < boxes.len() {
                let (a, b) = (boxes[i], boxes[j]);
                if a[0] <= b[1] && b[0] <= a[1] && a[2] <= b[3] && b[2] <= a[3] {
                    boxes[i] = [a[0].min(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].max(b[3])];
                    boxes.swap_remove(j);
                    merged = true;
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
    }
    // Clip each box clear of every bridge and tunnel footprint (+8 m: the patch blends
    // back over its outer 6 m), keeping the largest remaining part.
    let mut feet: Vec<[f64; 4]> = Vec::new();
    for r in 0..t.road_count() {
        let ss = t.samples(r);
        for g in t.gaps(r) {
            let (a, b) = ((g.s[0].max(0.0) as usize).min(ss.len() - 1), (g.s[1].max(0.0).ceil() as usize).min(ss.len() - 1));
            let mut f = [f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY];
            for q in &ss[a..=b.max(a)] {
                for d in [-(q.hw[0] + q.verge), q.hw[1] + q.verge] {
                    let p = [q.p[0] + d * q.n[0], q.p[1] + d * q.n[1]];
                    f = [f[0].min(p[0]), f[1].max(p[0]), f[2].min(p[1]), f[3].max(p[1])];
                }
            }
            feet.push([f[0] - 8.0, f[1] + 8.0, f[2] - 8.0, f[3] + 8.0]);
        }
    }
    let mut out = Vec::new();
    'boxes: for mut b in boxes {
        for f in &feet {
            if !(b[0] < f[1] && f[0] < b[1] && b[2] < f[3] && f[2] < b[3]) {
                continue;
            }
            let cands = [[b[0], f[0], b[2], b[3]], [f[1], b[1], b[2], b[3]], [b[0], b[1], b[2], f[2]], [b[0], b[1], f[3], b[3]]];
            let best = cands.iter().filter(|c| c[1] - c[0] > 2.0 * MARGIN && c[3] - c[2] > 2.0 * MARGIN).max_by(|x, y| ((x[1] - x[0]) * (x[3] - x[2])).total_cmp(&((y[1] - y[0]) * (y[3] - y[2]))));
            match best {
                Some(c) => b = *c,
                None => continue 'boxes,
            }
        }
        out.push(b);
    }
    out
}

/// Bake the junction patches over the ribbons of `t` (a terrain without patches).
/// `blocked(p)`: a building stands at p (the corner fillets of streets, and of any road in a
/// drivable area, `in_area`, stop at it).
/// `joined(a, b)`: ribbons a and b meet (share a junction); ribbons that only pass close
/// share no surface: in a cell only the ribbons joined to the nearest one count, and the
/// gap between two that are not joined is never paved.
///
/// `squares`: paved squares and car parks, each paved (where no building stands) at its own
/// level, joined to the ribbons' surfaces over `SQUARE_JOIN` m from their asphalt.
/// `level_walls`: the walls between two paved levels; `cut_walls`: the lines of the
/// retaining walls known so far (see the barrier walls' smoothing). `ground`: the lidar
/// ground (see the through streets' hold).
#[allow(clippy::too_many_arguments)]
pub fn build(t: &SceneTerrain, ortho: &Ortho, nodes: &[Node], oneway: &[bool], blocked: &dyn Fn(P2) -> bool, in_area: &dyn Fn(P2) -> bool, joined: &dyn Fn(usize, usize) -> bool, squares: &[Square], level_walls: &[LevelWall], cut_walls: &[Vec<P2>], ground: &dyn Fn(P2) -> f64) -> Junctions {
    let mut out = Junctions { patches: Vec::new(), islands: Vec::new(), paint: Vec::new(), report: Vec::new() };
    let mut square_done = vec![false; squares.len()];
    let through = through_pairs(t);
    for bb in overlaps(t, joined, squares) {
        let x0 = (bb[0] / CELL).floor() * CELL;
        let z0 = (bb[2] / CELL).floor() * CELL;
        let nx = ((bb[1] - x0) / CELL).ceil() as usize + 1;
        let nz = ((bb[3] - z0) / CELL).ceil() as usize + 1;
        let n = nx * nz;
        let pos = |c: usize| [x0 + (c % nx) as f64 * CELL, z0 + (c / nx) as f64 * CELL];
        let mut asphalt = vec![false; n];
        // Analytic signed distance to the union of the ribbons' asphalt (exact across a
        // straight edge, approximate where edges meet).
        let mut ana = vec![f64::INFINITY; n];
        let mut pv = vec![0.0; n];
        let mut pw = vec![0.0; n];
        // (`pv` as the street's side of a barrier wall has it: see `other_bar`)
        let mut pv_bar = vec![f64::NAN; n];
        // Spread of the contributing ribbons' design heights per cell.
        let mut spread = vec![0.0f64; n];
        let mut spread_bar = vec![0.0f64; n];
        let mut roads_in = std::collections::BTreeSet::new();
        let mut split = vec![false; n];
        let mut square_cell = vec![false; n];
        let mut ribbon_cell = vec![false; n];
        // (Cells on or beside a main road's asphalt: the jump levelling keeps off them.)
        let mut main_cell = vec![false; n];
        // (How far a cell lies past the nearest main road's asphalt.)
        let mut main_gap = vec![f64::INFINITY; n];
        // (Past a street's open dead end: its landing, `LANDING`.)
        let mut landed = vec![false; n];
        // Beside a level wall: which side, and the level that side holds (`own`) with the
        // hold's weight.
        let sides: Vec<Option<Side>> = (0..n).map(|c| level_side(level_walls, pos(c))).collect();
        let mut held: Vec<(f64, f64)> = vec![(0.0, 0.0); n];
        // (the hold as the street's side of a barrier wall has it, see below)
        let mut held_bar = held.clone();
        for c in 0..n {
            let p = pos(c);
            let side = sides[c];
            // (beside a level wall, only the paving on this side of it; the other side's
            // weighed out by the hold's own weight, so the surface stays continuous where
            // the hold fades: at the wall's ends and away from it)
            let keep = |y: f64| side.is_none_or(|sd| sd.hi() == (y > sd.mid()));
            let other = side.map_or(0.0, |sd| sd.fade * (1.0 - smoothstep((sd.o.abs() - HOLD) / HOLD_FADE)));
            // (on the street's side of a barrier wall, for its own smoothing and hold: the
            // other side weighed out from the wall's end on, `Side::barrier_in`)
            let other_bar = side.filter(|sd| sd.barrier && sd.hi()).map_or(other, |sd| other.max(sd.barrier_in() * (1.0 - smoothstep((sd.o.abs() - HOLD) / HOLD_FADE))));
            let mut sw = 0.0;
            let mut sh = 0.0;
            let (mut sw_b, mut sh_b) = (0.0, 0.0);
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            let hits = t.hits(p[0], p[1]);
            for h in hits.iter().flatten().filter(|h| on_ribbon(h) && !t.is_street(h.road)) {
                main_gap[c] = main_gap[c].min(h.d.abs() - h.lat.asphalt(h.d));
            }
            let in_square = squares.iter().any(|q| q.contains(p));
            let land = hits.iter().flatten().find_map(|h| landing(t, h));
            // The ribbon whose asphalt is nearest, and whether one not joined to it is near.
            let lead = hits.iter().flatten().filter(|h| on_ribbon(h)).min_by(|a, b| (a.d.abs() - a.lat.asphalt(a.d)).total_cmp(&(b.d.abs() - b.lat.asphalt(b.d)))).map(|h| h.road);
            if let Some(l) = lead {
                split[c] = hits.iter().flatten().any(|h| on_ribbon(h) && !joined(l, h.road) && h.d.abs() <= h.lat.formation(h.d) + 3.0);
            }
            // Joined ribbons near this cell (design height, distance beyond the asphalt,
            // street): two at levels too far apart for the gap between them are not paved
            // across (a parallel street lower down, below a bank or retaining wall).
            let mut near_levels: Vec<(f64, f64, bool)> = Vec::new();
            for h in hits.into_iter().flatten() {
                // (a ribbon's own asphalt is always its own: the walls stand past it)
                let across = h.d.abs() > h.lat.asphalt(h.d) && !keep(design(t, &h));
                let kf = if across { 1.0 - other } else { 1.0 };
                let kf_bar = if across { 1.0 - other_bar } else { 1.0 };
                // (A street's attached end, on a road it is joined to: its asphalt carried one
                // cell past the end, where the cell's centre can fall behind its first
                // section; a street meeting the
                // patch at its rim otherwise has its mouth paved with the pavement and kerb of
                // the road it joins: Via Bagni Cicerone off Via Vittorio Emanuele, Cefalù.)
                if t.is_street(h.road) && h.beyond > 0.0 && h.beyond <= CELL && h.gap == u16::MAX && h.lat.flags & flags::ATTACHED != 0 && h.lat.flags & flags::CLOSED == 0 && h.d.abs() <= h.lat.asphalt(h.d) && lead.is_some_and(|l| joined(l, h.road)) {
                    asphalt[c] = true;
                    roads_in.insert(h.road);
                }
                if !on_ribbon(&h) || kf <= 1e-3 {
                    continue;
                }
                if lead.is_some_and(|l| !joined(l, h.road)) {
                    ana[c] = ana[c].min(h.d.abs() - h.lat.asphalt(h.d));
                    continue;
                }
                let hw = h.lat.asphalt(h.d);
                if !t.is_street(h.road) && h.d.abs() <= hw + 2.0 {
                    main_cell[c] = true;
                }
                if h.d.abs() <= hw {
                    asphalt[c] = true;
                    roads_in.insert(h.road);
                }
                ana[c] = ana[c].min(h.d.abs() - hw);
                if h.d.abs() - hw < 4.0 {
                    near_levels.push((design(t, &h), (h.d.abs() - hw).max(0.0), t.is_street(h.road)));
                }
                // Falls off across the asphalt edge and over the last `END_FADE` m before
                // the ribbon's ends (where it merges into another ribbon).
                let ss = t.samples(h.road);
                // (A street's dead end, joined to nothing, does not fade.)
                let open_end = |i: usize| t.is_street(h.road) && ss[i].flags & flags::ATTACHED == 0;
                let to_end = (if open_end(0) { f64::INFINITY } else { h.s - ss[0].s }).min(if open_end(ss.len() - 1) { f64::INFINITY } else { ss[ss.len() - 1].s - h.s });
                let w = kf * if h.road == 0 { 4.0 } else { 1.0 } * smoothstep((hw + 1.0 - h.d.abs()) / 2.0) * smoothstep(to_end / END_FADE);
                if w > 0.0 {
                    // (on a square past the asphalt: the asphalt's edge carried on, no verge
                    // drop - a trough 5 cm deep along a street's edge in a car park)
                    let y = if h.d.abs() > hw && in_square { design(t, &Hit { d: h.d.signum() * hw, ..h }) } else { design(t, &h) };
                    sw += w;
                    sh += w * y;
                    let wb = w * kf_bar / kf;
                    sw_b += wb;
                    sh_b += wb * y;
                    if w > 0.05 {
                        lo = lo.min(y);
                        hi = hi.max(y);
                    }
                }
            }
            if !asphalt[c] {
                let apart = near_levels.iter().enumerate().any(|(i, a)| near_levels[i + 1..].iter().any(|b| (a.2 || b.2) && (a.0 - b.0).abs() > LEVELS_APART + 0.25 * (a.1 + b.1)));
                if apart {
                    split[c] = true;
                }
            }
            if sw_b > 0.0 {
                pv_bar[c] = sh_b / sw_b;
            }
            if sw > 0.0 {
                pv[c] = sh / sw;
                pw[c] = 1.0;
                ribbon_cell[c] = true;
            } else if let Some(y) = land {
                // (past a dead end: its landing, not the fill toward whatever lies beyond,
                // a street it does not meet higher up its bank: a lip there before)
                pv[c] = y;
                pw[c] = 1.0;
                landed[c] = true;
            }
            // A square: paved; its own level away from the ribbons' asphalt.
            // (Not beside a street at a different level: there a gap of ground is left, no
            // fill, where the bank or a retaining wall stands; the square is reached where the
            // levels meet.)
            // (Below a level wall the square's floor runs flat up to it: its level there the
            // wall's lower level, not the lidar's rounded-off foot of the step.)
            let lot = side.filter(|sd| !sd.hi()).map(|sd| (sd.low, sd.fade * (1.0 - smoothstep((sd.o.abs() - HOLD) / HOLD_FADE))));
            let sq_level = |q: &Square| lot.map_or(q.level(p), |(l, w)| q.level(p) + (l - q.level(p)) * w);
            let sq = squares.iter().find(|q| q.contains(p)).filter(|_| !blocked(p)).filter(|q| keep(sq_level(q)));
            let apart = lot.is_none() && sq.is_some_and(|q| {
                t.hits(p[0], p[1]).iter().flatten().any(|h| {
                    let u = h.d.abs() - h.lat.asphalt(h.d);
                    on_ribbon(h) && u < SQUARE_APART && (design(t, h) - q.level(p)).abs() > 0.4 + 0.25 * u.max(0.0)
                })
            });
            if apart && !ribbon_cell[c] {
                split[c] = true;
            }
            if let Some(sq) = sq.filter(|_| !apart) {
                asphalt[c] = true;
                square_cell[c] = true;
                if sw <= 0.0 {
                    let u = if ana[c].is_finite() { ana[c] } else { f64::INFINITY };
                    pv[c] = sq_level(sq);
                    pw[c] = if lot.is_some() { 1.0 } else if u.is_finite() { smoothstep((u - 1.0) / (SQUARE_JOIN - 1.0)).max(1e-3) } else { 1.0 };
                }
            }
            // The hold: paving keeps this side's own blend; the unpaved strip next to the
            // wall this side's level.
            // (on the street's side of a barrier wall the hold comes in from the wall's end
            // as its own smoothing does, `BARRIER_END`)
            if let Some(sd) = side {
                let reach = sd.fade * (1.0 - smoothstep((sd.o.abs() - HOLD) / HOLD_FADE));
                if sw > 0.0 || square_cell[c] {
                    held[c] = (pv[c], reach);
                } else if sd.o.abs() < HOLD_GAP {
                    held[c] = (if sd.hi() { sd.high } else { sd.low }, sd.fade);
                }
                held_bar[c] = held[c];
                if sd.barrier && sd.hi() {
                    let fade = sd.fade.max(sd.barrier_in());
                    let reach = fade * (1.0 - smoothstep((sd.o.abs() - HOLD) / HOLD_FADE));
                    if sw > 0.0 || square_cell[c] {
                        held_bar[c] = (if sw_b > 0.0 { pv_bar[c] } else { pv[c] }, reach);
                    } else if sd.o.abs() < HOLD_GAP {
                        held_bar[c] = (sd.high, fade);
                    }
                }
            }
            // (not on a cell between two ribbons that are not joined, or at levels apart:
            // there is a bank or a wall between them, no join to level out, and levelling it
            // out tilted the streets either side of it sideways)
            // (nor where the levels either side of a barrier wall meet in the cell: that step
            // is the wall's, nothing to level out across it)
            let walled = side.is_some_and(|sd| sd.barrier && lo < sd.mid() && hi > sd.mid());
            if hi > lo && !split[c] {
                spread[c] = hi - lo;
                if !walled {
                    spread_bar[c] = hi - lo;
                }
            }
        }
        // In a street junction, a jump of the blended height between two cells (a hairpin
        // whose inside the ribbon's projection reaches from both legs, at different
        // heights) is levelled out like two ribbons' overlap.
        if roads_in.iter().any(|&r| t.is_street(r)) {
            for k in 0..nz {
                for i in 0..nx {
                    let c = k * nx + i;
                    if !ribbon_cell[c] || main_cell[c] || split[c] {
                        continue;
                    }
                    for cc in [(i + 1 < nx).then(|| c + 1), (k + 1 < nz).then(|| c + nx)].into_iter().flatten() {
                        // (not across a level wall: that step is the wall's)
                        if let (Some(a), Some(b)) = (sides[c], sides[cc]) {
                            if a.wall == b.wall && a.hi() != b.hi() {
                                continue;
                            }
                        }
                        let d = (pv[c] - pv[cc]).abs();
                        if ribbon_cell[cc] && !main_cell[cc] && !split[cc] && d > JUMP * CELL {
                            spread[c] = spread[c].max(d);
                            spread[cc] = spread[cc].max(d);
                            spread_bar[c] = spread_bar[c].max(d);
                            spread_bar[cc] = spread_bar[cc].max(d);
                        }
                    }
                }
            }
        }
        // Closing: dilate by FILLET, erode by FILLET.
        let d_in = distance(&asphalt, nx, nz);
        let dil: Vec<bool> = d_in.iter().map(|&d| (d as f64) <= FILLET).collect();
        let not_dil: Vec<bool> = dil.iter().map(|&b| !b).collect();
        let d_out = distance(&not_dil, nx, nz);
        let mut paved: Vec<bool> = (0..n)
            .map(|c| {
                dil[c] && (d_out[c] as f64) > FILLET && (asphalt[c] || ((!blocked(pos(c)) || (!in_area(pos(c)) && !t.hits(pos(c)[0], pos(c)[1]).iter().flatten().any(|h| t.is_street(h.road)))) && !split[c]))
            })
            .collect();
        for c in 0..n {
            paved[c] |= asphalt[c];
            // Near the patch's own border the closing sees no ground beyond the grid and
            // fills the ribbon's edge outwards (a jog of up to 1.5 m where the ribbon
            // leaves the patch): there the paved area is the ribbons' asphalt only.
            let (i, k) = (c % nx, c / nx);
            let edge = i.min(k).min(nx - 1 - i).min(nz - 1 - k) as f64 * CELL;
            if edge < FILLET + 2.0 * CELL {
                paved[c] = asphalt[c];
            }
        }
        // Islands: unpaved components not touching the border.
        let mut comp = vec![usize::MAX; n];
        let mut isl_masks: Vec<(Vec<usize>, bool)> = Vec::new();
        for c0 in 0..n {
            if paved[c0] || comp[c0] != usize::MAX {
                continue;
            }
            let id = isl_masks.len();
            let mut stack = vec![c0];
            comp[c0] = id;
            let mut cells = Vec::new();
            let mut border = false;
            while let Some(c) = stack.pop() {
                cells.push(c);
                let (i, k) = (c % nx, c / nx);
                if i == 0 || k == 0 || i + 1 == nx || k + 1 == nz {
                    border = true;
                }
                let mut push = |cc: usize| {
                    if !paved[cc] && comp[cc] == usize::MAX {
                        comp[cc] = id;
                        stack.push(cc);
                    }
                };
                if i > 0 {
                    push(c - 1);
                }
                if i + 1 < nx {
                    push(c + 1);
                }
                if k > 0 {
                    push(c - nx);
                }
                if k + 1 < nz {
                    push(c + nx);
                }
            }
            isl_masks.push((cells, border));
        }
        let mut n_raised = 0;
        let mut n_painted = 0;
        let mut islands_here: Vec<(Vec<usize>, bool)> = Vec::new();
        for (cells, border) in isl_masks {
            if border {
                continue;
            }
            let area = cells.len() as f64 * CELL * CELL;
            if area < 3.0 {
                for &c in &cells {
                    paved[c] = true;
                }
                continue;
            }
            let probe: Vec<P2> = cells.iter().step_by(3).map(|&c| pos(c)).collect();
            let raised = !ortho.mostly_road(&probe);
            if raised {
                n_raised += 1;
            } else {
                n_painted += 1;
                for &c in &cells {
                    paved[c] = true;
                }
            }
            islands_here.push((cells, raised));
        }
        // Island outlines.
        for (cells, raised) in &islands_here {
            let mut m = vec![false; n];
            for &c in cells {
                m[c] = true;
            }
            let ring: Vec<P2> = trace(&m, nx, nz).into_iter().map(|(i, k)| [x0 + i as f64 * CELL, z0 + k as f64 * CELL]).collect();
            if ring.len() < 4 {
                continue;
            }
            let ring = smooth_ring(&ring, 3);
            if *raised {
                out.islands.push(Island { pts: ring, kerb: KERB });
            } else {
                out.paint.push(Paint { pts: ring, width: 0.0, dash: [0.5, 2.0], kind: paint::HATCH });
            }
        }
        // Heights: paved surface, extended; then the ground around it.
        let ext0 = pull_push(&pv, &pw, nx, nz);
        let levelled = level_out(&ext0, &spread, nx, nz);
        // Over a square (off the ribbons) the extended surface is smoothed (σ 1.5 m), the
        // smoothing faded in over a few metres: the pull-push fill between the square's own
        // level and the streets' is only continuous, not smooth.
        // Beside the level walls each side's own level, whatever the smoothing made of it.
        let finish = |mut ext: Vec<f64>, held: &[(f64, f64)]| {
            if square_cell.iter().any(|&q| q) {
                let m: Vec<f64> = (0..n).map(|c| if square_cell[c] && !ribbon_cell[c] { 1.0 } else { 0.0 }).collect();
                let q = blur(&m, nx, nz, 1.5 / CELL);
                for _ in 0..2 {
                    let sm = blur(&ext, nx, nz, 1.5 / CELL);
                    for c in 0..n {
                        ext[c] += (sm[c] - ext[c]) * q[c];
                    }
                }
            }
            for c in 0..n {
                let (y, a) = held[c];
                if a > 0.0 {
                    ext[c] += (y - ext[c]) * a;
                }
            }
            ext
        };
        let mut ext = finish(levelled.clone(), &held);
        // Beside a barrier wall (a street held above the main road, `LevelWall::barrier`) the
        // step between the two levels is the wall's, and levelling it out tilted the street
        // sideways (Via Tusa 12 % across at its mouth). On the street's side the surface is
        // levelled out from that side's own paving only: a normalised blur with the lower
        // side and the unpaved ground weighed out, no spread from cells where the two levels
        // meet across the wall's line (`spread_bar`), the other side weighed out of the
        // blend (`pv_bar`) and the hold in force (`held_bar`), all from the wall's end on
        // (`Side::barrier_in`). It takes over from the plain smoothing away from the main
        // roads' asphalt (over `BARRIER_FREE`) within reach of the wall (`BARRIER_REACH`);
        // the lower side and every node within two cells of a main road's asphalt
        // keep the plain smoothing exactly (the main road's surface does not move).
        if level_walls.iter().any(|w| w.barrier) && sides.iter().any(|sd| sd.is_some_and(|sd| sd.barrier)) {
            // (a node this near a main road's asphalt shares a raster cell with it)
            const LOCK: f64 = 2.0 * CELL;
            // (by a retaining wall beside a main road, the run-time reading of the patch
            // across it, `SceneTerrain::wall_cut`, weighs the surface `WALL_CUT` either side
            // of the wall by the step between them until that is 0.35 m: there, with a
            // margin, the nodes it reads are kept too)
            const CUT_WHOLE: f64 = 0.45;
            let keep: Vec<f64> = (0..n).map(|c| pw[c] * sides[c].filter(|sd| sd.barrier && !sd.hi()).map_or(1.0, |sd| 1.0 - sd.barrier_in())).collect();
            let pvb: Vec<f64> = (0..n).map(|c| if pv_bar[c].is_nan() { pv[c] } else { pv_bar[c] }).collect();
            let ext_b = pull_push(&pvb, &pw, nx, nz);
            let num: Vec<f64> = (0..n).map(|c| ext_b[c] * keep[c]).collect();
            let a = level_out(&num, &spread_bar, nx, nz);
            let b = level_out(&keep, &spread_bar, nx, nz);
            let mut cut_read = vec![false; n];
            let sample = |v: &[f64], q: P2| {
                let fx = ((q[0] - x0) / CELL).clamp(0.0, (nx - 1) as f64);
                let fz = ((q[1] - z0) / CELL).clamp(0.0, (nz - 1) as f64);
                let (i, k) = ((fx as usize).min(nx - 2), (fz as usize).min(nz - 2));
                let (u, w) = (fx - i as f64, fz - k as f64);
                let at = |i: usize, k: usize| v[k * nx + i];
                (at(i, k) * (1.0 - u) + at(i + 1, k) * u) * (1.0 - w) + (at(i, k + 1) * (1.0 - u) + at(i + 1, k + 1) * u) * w
            };
            let bb = [x0 - WALL_CUT, x0 + CELL * (nx - 1) as f64 + WALL_CUT, z0 - WALL_CUT, z0 + CELL * (nz - 1) as f64 + WALL_CUT];
            for wl in cut_walls.iter().filter(|w| w.iter().any(|q| q[0] >= bb[0] && q[0] <= bb[1] && q[1] >= bb[2] && q[1] <= bb[3])) {
                for sg in wl.windows(2) {
                    let l = line::dist(sg[0], sg[1]);
                    let e = [(sg[1][0] - sg[0][0]) / l, (sg[1][1] - sg[0][1]) / l];
                    let nr = [-e[1], e[0]];
                    for j in 0..=(l / 0.1).ceil() as usize {
                        let u = (0.1 * j as f64).min(l);
                        let c = [sg[0][0] + e[0] * u, sg[0][1] + e[1] * u];
                        // (within reach of a main road's asphalt edge)
                        if !t.hits(c[0], c[1]).iter().flatten().any(|h| on_ribbon(h) && !t.is_street(h.road) && h.d.abs() - h.lat.asphalt(h.d) < WALL_CUT + 0.5) {
                            continue;
                        }
                        let (qa, qb) = ([c[0] + nr[0] * WALL_CUT, c[1] + nr[1] * WALL_CUT], [c[0] - nr[0] * WALL_CUT, c[1] - nr[1] * WALL_CUT]);
                        if (sample(&ext, qa) - sample(&ext, qb)).abs() >= CUT_WHOLE {
                            continue;
                        }
                        for cc in 0..n {
                            let q = pos(cc);
                            if [qa, qb].iter().any(|r| (q[0] - r[0]).abs() < CELL + 0.05 && (q[1] - r[1]).abs() < CELL + 0.05) {
                                cut_read[cc] = true;
                            }
                        }
                    }
                }
            }
            let locked = |c: usize| main_gap[c] <= LOCK || cut_read[c];
            let mut bar = levelled;
            for c in 0..n {
                if locked(c) || b[c] <= 1e-3 {
                    continue;
                }
                // (off the paving, faded out where little paving is near)
                let near = smoothstep(b[c] / 0.25);
                let free = smoothstep((main_gap[c] - LOCK) / BARRIER_FREE);
                let p = pos(c);
                // (abreast of the wall out to its hold's reach; past its ends only a few metres)
                let region = level_walls
                    .iter()
                    .filter(|lw| lw.barrier)
                    .map(|lw| {
                        let (d, past) = abreast(&lw.pts, p);
                        let r = if past { BARRIER_REACH } else { [HOLD, HOLD + HOLD_FADE] };
                        1.0 - smoothstep((d - r[0]) / (r[1] - r[0]))
                    })
                    .fold(0.0, f64::max);
                let w = near
                    * region
                    * match sides[c] {
                        Some(sd) if sd.barrier && !sd.hi() => 0.0,
                        Some(sd) if sd.barrier => free + (1.0 - free) * sd.barrier_in(),
                        _ => free,
                    };
                bar[c] += (a[c] / b[c] - bar[c]) * w;
            }
            let held_b: Vec<(f64, f64)> = (0..n).map(|c| if locked(c) { held[c] } else { held_bar[c] }).collect();
            let bar = finish(bar, &held_b);
            for c in 0..n {
                if !locked(c) {
                    ext[c] = bar[c];
                }
            }
        }
        // A side street ending at a street carried straight on through the junction by another
        // ribbon (one street split in two there, `through_pairs`): where the levelling tilted
        // its own carriageway near the node over `THROUGH_TILT` farther from the lidar
        // ground's fall across than its design is (Via Littorio's last metres before Via
        // Messina; where the ground falls across it may follow it), it is made level across
        // again as its design has it, at the blended height of its centre line (its profile
        // along is kept), over its first `THROUGH_REACH` m from the node, the hold fading out
        // past `THROUGH_CORE` m from its centre line, yielding to the through street's
        // carriageway (left as levelled), and never within two cells of a main road's asphalt
        // (the main road's surface does not move). The through street itself is not held so:
        // where a much steeper side street drew the levelling out across it (Via Castello,
        // tilted 15 % across where Via Turrisi drops off it at a third), levelling it across
        // leaves the side street a crest at its edge that a car's underbody strikes.
        let in_patch = |q: P2| q[0] >= x0 && q[0] <= x0 + CELL * (nx - 1) as f64 && q[1] >= z0 && q[1] <= z0 + CELL * (nz - 1) as f64;
        for th in through.iter().filter(|th| in_patch(th.at)) {
            let sample = |v: &[f64], q: P2| {
                let fx = ((q[0] - x0) / CELL).clamp(0.0, (nx - 1) as f64);
                let fz = ((q[1] - z0) / CELL).clamp(0.0, (nz - 1) as f64);
                let (i, k) = ((fx as usize).min(nx - 2), (fz as usize).min(nz - 2));
                let (u, w) = (fx - i as f64, fz - k as f64);
                let at = |i: usize, k: usize| v[k * nx + i];
                (at(i, k) * (1.0 - u) + at(i + 1, k) * u) * (1.0 - w) + (at(i, k + 1) * (1.0 - u) + at(i + 1, k + 1) * u) * w
            };
            // (the end of ribbon `r` at the node, 0 first / 1 last, if it has one there)
            let end_at = |r: usize| {
                let ss = t.samples(r);
                [0, 1].into_iter().find(|&e| line::dist(ss[if e == 0 { 0 } else { ss.len() - 1 }].p, th.at) < 0.5)
            };
            let from_node = |r: usize, e: usize, s: f64| {
                let ss = t.samples(r);
                if e == 0 { s - ss[0].s } else { ss[ss.len() - 1].s - s }
            };
            // The hold's weight on a hit of a member (its end `e` at the node).
            let weight = |h: &Hit, e: usize| (1.0 - smoothstep((h.d.abs() - THROUGH_CORE[0]) / (THROUGH_CORE[1] - THROUGH_CORE[0]))) * (1.0 - smoothstep((from_node(h.road, e, h.s) - THROUGH_REACH[0]) / (THROUGH_REACH[1] - THROUGH_REACH[0])));
            // (`THROUGH_PAST` past the ends for the through street)
            let usable = |h: &Hit, past: f64| h.beyond <= past && h.gap == u16::MAX && h.lat.flags & flags::CLOSED == 0;
            // The through street's carriageway per cell, as a hold on it would weigh it (a side
            // street's hold yields to it). (the hold reaches `THROUGH_REACH[1]` along and `THROUGH_CORE[1]` across: within
            // this of the node)
            let near = |c: usize| line::dist(pos(c), th.at) < THROUGH_REACH[1] + THROUGH_CORE[1] + THROUGH_PAST + 2.0;
            let wt: Vec<f64> = (0..n)
                .map(|c| {
                    let p = pos(c);
                    if !near(c) {
                        return 0.0;
                    }
                    t.hits(p[0], p[1]).iter().flatten().filter(|h| usable(h, THROUGH_PAST)).filter_map(|h| th.ends.iter().find(|(r, _)| *r == h.road).map(|&(_, e)| weight(h, e))).fold(0.0, f64::max)
                })
                .collect();
            let sides: Vec<(usize, usize)> = (0..t.road_count()).filter(|&r| t.is_street(r) && th.ends.iter().all(|&(m, _)| m != r)).filter_map(|r| end_at(r).map(|e| (r, e))).collect();
            for (r, e) in sides {
                let mut worst = 0.0f64;
                {
                    let ss = t.samples(r);
                    for k in 0..=THROUGH_REACH[0] as usize {
                        let s = if e == 0 { ss[0].s + k as f64 } else { ss[ss.len() - 1].s - k as f64 };
                        let (seg, tt) = t.seg_at(r, s);
                        let (pm, pp) = (t.point(r, seg, tt, -THROUGH_PROBE), t.point(r, seg, tt, THROUGH_PROBE));
                        // (only off the through street's carriageway)
                        let ci = |q: P2| (((q[1] - z0) / CELL).round().clamp(0.0, (nz - 1) as f64) as usize) * nx + (((q[0] - x0) / CELL).round().clamp(0.0, (nx - 1) as f64) as usize);
                        if !in_patch(pm) || !in_patch(pp) || wt[ci(pm)] > 0.0 || wt[ci(pp)] > 0.0 {
                            continue;
                        }
                        // (how much farther from the lidar ground's fall across the levelling
                        // put it than its design is: where the ground itself falls across, the
                        // levelled surface may follow it)
                        let g = ground(pp) - ground(pm);
                        let blended = sample(&ext, pp) - sample(&ext, pm);
                        let designed = t.design_y(r, s, THROUGH_PROBE) - t.design_y(r, s, -THROUGH_PROBE);
                        worst = worst.max(((blended - g).abs() - (designed - g).abs()) / (2.0 * THROUGH_PROBE));
                    }
                }
                if worst <= THROUGH_TILT {
                    continue;
                }
                let mut moved = 0.0f64;
                let before = ext.clone();
                for c in 0..n {
                    if main_gap[c] <= 2.0 * CELL || !near(c) {
                        continue;
                    }
                    let p = pos(c);
                    let mut best = (0.0, 0.0);
                    for h in t.hits(p[0], p[1]).iter().flatten().filter(|h| usable(h, 0.0) && h.road == r) {
                        let w = weight(h, e) * (1.0 - wt[c]);
                        if w > best.0 {
                            // (level across at the blended height of its centre line there)
                            let (seg, tt) = t.seg_at(h.road, h.s);
                            let centre = sample(&before, t.point(h.road, seg, tt, 0.0));
                            best = (w, centre + design(t, h) - t.design_y(h.road, h.s, 0.0));
                        }
                    }
                    if best.0 > 0.0 {
                        let dy = (best.1 - ext[c]) * best.0;
                        moved = moved.max(dy.abs());
                        ext[c] += dy;
                    }
                }
                out.report.push(format!(
                    "side street at ({:.0}, {:.0}), ribbon {r}: levelled to a fall across {:.0} % farther from the lidar ground's than its design, made level across (moved up to {:.2} m)",
                    th.at[0],
                    th.at[1],
                    100.0 * worst,
                    moved
                ));
            }
        }
        let d_paved = distance(&paved, nx, nz);
        let not_paved: Vec<bool> = paved.iter().map(|&b| !b).collect();
        let d_unpaved = distance(&not_paved, nx, nz);
        let in_island: Vec<bool> = {
            let mut v = vec![false; n];
            for (cells, raised) in &islands_here {
                if *raised {
                    for &c in cells {
                        v[c] = true;
                    }
                }
            }
            v
        };
        // Kerbed pavements: unpaved cells in a ribbon's pavement band (not islands); the
        // kerb raster is carried one cell onto the paved side so it is constant across the
        // kerb face (the face itself comes from the paved-edge distance at run time).
        let mut kerb = vec![0f32; n];
        for c in 0..n {
            if paved[c] || in_island[c] {
                continue;
            }
            let p = pos(c);
            if t.hits(p[0], p[1]).into_iter().flatten().any(|h| on_ribbon(&h) && h.lat.pavement(h.d) > 0.0 && h.d.abs() > h.lat.asphalt(h.d) - 0.3 && h.d.abs() <= h.lat.asphalt(h.d) + h.lat.pavement(h.d) + 0.25) {
                kerb[c] = KERB_UP as f32;
            }
        }
        let band = kerb.clone();
        for k in 0..nz {
            for i in 0..nx {
                let c = k * nx + i;
                if !paved[c] {
                    continue;
                }
                let near = (k.saturating_sub(1)..(k + 2).min(nz)).any(|kk| (i.saturating_sub(1)..(i + 2).min(nx)).any(|ii| band[kk * nx + ii] > 0.0));
                if near {
                    kerb[c] = KERB_UP as f32;
                }
            }
        }
        let mut h = vec![0f32; n];
        let mut sdf = vec![0f32; n];
        for c in 0..n {
            let p = pos(c);
            let e = ext[c];
            let u = d_paved[c] as f64;
            h[c] = if paved[c] || in_island[c] || band[c] > 0.0 || (landed[c] && !square_cell[c]) {
                e as f32
            } else {
                let base = e - VERGE_DROP * smoothstep(u / VERGE_EDGE);
                let uu = (u - 1.0).max(0.0);
                let nat = t.natural(p[0], p[1]);
                let m = EMBANK_SLOPE * uu;
                let emb = if m > 1e-9 { base + m * ((nat - base) / m).tanh() } else { base };
                let g = emb + (nat - emb) * smoothstep((uu - BLEND0) / (BLEND1 - BLEND0));
                // (the held strip beside a level wall: flat at its side's level)
                let a = if sides[c].is_some_and(|sd| sd.o.abs() < HOLD_GAP) { held[c].1 } else { 0.0 };
                (g + (e - g) * a) as f32
            };
            sdf[c] = if paved[c] { -(d_unpaved[c] as f32) + 0.5 * CELL as f32 } else { d_paved[c] - 0.5 * CELL as f32 };
        }
        // Sub-cell edges: where the paved area is the ribbons' own asphalt (no fillet, no
        // island next to it) the analytic distance replaces the stepped raster distance;
        // then a light blur.
        for c in 0..n {
            let raster = sdf[c] as f64;
            if ana[c].is_finite() && (ana[c] - raster).abs() < 0.8 && !in_island[c] {
                sdf[c] = ana[c] as f32;
            } else if !in_island[c] && !squares.is_empty() {
                // (Likewise along a square's outline: the signed distance to the polygon.)
                let p = pos(c);
                if let Some(d) = squares.iter().map(|q| q.signed_distance(p)).min_by(|a, b| a.total_cmp(b)) {
                    if (d - raster).abs() < 0.8 {
                        sdf[c] = d as f32;
                    }
                }
            }
        }
        let mut blur = sdf.clone();
        for k in 1..nz - 1 {
            for i in 1..nx - 1 {
                let c = k * nx + i;
                let v = |cc: usize| sdf[cc] as f64;
                let b = (4.0 * v(c) + 2.0 * (v(c - 1) + v(c + 1) + v(c - nx) + v(c + nx)) + v(c - nx - 1) + v(c - nx + 1) + v(c + nx - 1) + v(c + nx + 1)) / 16.0;
                blur[c] = b as f32;
            }
        }
        let sdf = blur;
        let mut patch = Patch { x0, z0, cell: CELL, nx, nz, h, sdf, blend: BLEND, kerb };
        patch.quantise();
        // The squares in this patch: their outlines (drawn as paving).
        let (bx1, bz1) = (x0 + CELL * (nx - 1) as f64, z0 + CELL * (nz - 1) as f64);
        for (qi, sq) in squares.iter().enumerate() {
            let b = sq.bbox();
            if !square_done[qi] && b[0] >= x0 && b[1] <= bx1 && b[2] >= z0 && b[3] <= bz1 {
                square_done[qi] = true;
                let m2 = (0..n).filter(|&c| square_cell[c] && sq.contains(pos(c))).count() as f64 * CELL * CELL;
                if !sq.asphalt {
                    let kind = if sq.setts {
                        paint::SETTS
                    } else if sq.pavement {
                        paint::PAVEMENT
                    } else {
                        paint::SQUARE
                    };
                    out.paint.push(Paint { pts: sq.pts.clone(), width: 0.0, dash: [0.0, 0.0], kind });
                }
                out.report.push(format!("square: {} ({:.0} m2 of the patch's paving at its level, the lidar ground {:.2} m at its centre)", sq.name, m2, sq.level([0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])])));
            }
        }
        out.report.push(format!(
            "junction patch {:.0} x {:.0} m at ({:.0}, {:.0}): {} ribbons, {:.0} m2 paved, {} raised islands, {} painted",
            CELL * (nx - 1) as f64,
            CELL * (nz - 1) as f64,
            x0 + 0.5 * CELL * nx as f64,
            z0 + 0.5 * CELL * nz as f64,
            roads_in.len(),
            paved.iter().filter(|&&b| b).count() as f64 * CELL * CELL,
            n_raised,
            n_painted
        ));
        let pr = out.patches.len();
        out.patches.push(patch);
        paint_lines(t, &out.patches[pr], oneway, &mut out.paint);
    }
    stop_lines(t, nodes, oneway, &mut out);
    out
}

/// Whether (x, z) lies on the asphalt of a ribbon other than `road`.
fn on_other(t: &SceneTerrain, road: usize, x: f64, z: f64, margin: f64) -> bool {
    t.hits(x, z).into_iter().flatten().any(|h| h.road != road && on_ribbon(&h) && h.d.abs() <= h.lat.asphalt(h.d) - margin)
}

/// As `on_other`, for the route's median (hatching and border lines): one-way ribbons
/// running along the median (within 15 degrees of this road's direction) do not count.
/// OSM joins slip roads to the route's centre line, so their ribbons lie in the hatched
/// median for a while before they turn off; where they turn across it they clip it.
fn on_other_median(t: &SceneTerrain, road: usize, oneway: &[bool], x: f64, z: f64, margin: f64) -> bool {
    let own = t.nearest_on(road, x, z).map(|o| o.2);
    t.hits(x, z).into_iter().flatten().any(|h| {
        if h.road == road || !on_ribbon(&h) || h.d.abs() > h.lat.asphalt(h.d) - margin {
            return false;
        }
        if oneway[h.road] {
            if let (Some(a), Some(b)) = (own, t.nearest_on(h.road, x, z).map(|o| o.2)) {
                let d = (a - b).rem_euclid(std::f64::consts::PI);
                if d.min(std::f64::consts::PI - d) < 15f64.to_radians() {
                    return false;
                }
            }
        }
        true
    })
}

/// The ribbons' own lines inside a patch, clipped by the other ribbons.
fn paint_lines(t: &SceneTerrain, p: &Patch, oneway: &[bool], out: &mut Vec<Paint>) {
    let paved = |x: f64, z: f64| p.sample(&p.sdf, x, z) < -0.05;
    for r in 0..t.road_count() {
        let ss = t.samples(r);
        let s_end = ss[ss.len() - 1].s;
        // (lateral offset as a function of the cross-section, style: 0 edge, 1 centre, 2 median border)
        type Off = fn(&crate::terrain::Lateral, f64) -> f64;
        let lines: [(Off, u8); 4] = [
            (|l, _| -(l.hw[0] - shoulder(l.hw[0])), 0),
            (|l, _| l.hw[1] - shoulder(l.hw[1]), 0),
            (|_, _| 0.0, 1),
            (|l, _| l.median, 2),
        ];
        for (k, (off, style)) in lines.iter().enumerate() {
            for side in if *style == 2 { vec![-1.0, 1.0] } else { vec![1.0] } {
                // Runs of (points, dashed) inside the patch.
                let mut run: Vec<P2> = Vec::new();
                let mut run_kind: Option<[f64; 2]> = None;
                let flush = |run: &mut Vec<P2>, kind: Option<[f64; 2]>, out: &mut Vec<Paint>| {
                    if run.len() >= 2 {
                        if let Some(dash) = kind {
                            let width = if dash[0] > 0.0 && dash[1] > DASH_GAP_EDGE { 0.3 } else { LINE_W };
                            out.push(Paint { pts: std::mem::take(run), width, dash, kind: paint::LINE });
                        }
                    }
                    run.clear();
                };
                let mut s = ss[0].s;
                while s <= s_end {
                    let (seg, tt) = t.seg_at(r, s);
                    let lat = t.lateral(r, seg, tt);
                    let mut d = side * off(&lat, s);
                    let mut want: Option<[f64; 2]> = None;
                    let closed = lat.flags & flags::CLOSED != 0;
                    let in_gap = t.gaps(r).iter().any(|g| s > g.s[0] && s < g.s[1]);
                    let ok_style = match style {
                        0 => lat.flags & if k == 0 { flags::NO_EDGE_LEFT } else { flags::NO_EDGE_RIGHT } == 0,
                        1 => lat.median <= 0.05 && lat.flags & flags::NO_CENTRE == 0 && !oneway[r],
                        _ => lat.median > 0.05,
                    };
                    if *style == 2 {
                        d = side * lat.median;
                    }
                    let q = t.point(r, seg, tt, d);
                    if p.contains(q[0], q[1]) && p.inset(q[0], q[1]) >= 0.0 && !closed && !in_gap && ok_style && paved(q[0], q[1]) {
                        let other = if *style == 2 { on_other_median(t, r, oneway, q[0], q[1], 0.3) } else { on_other(t, r, q[0], q[1], 0.3) };
                        want = match (style, other) {
                            (0, true) => Some([1.0, 2.0]),
                            (0, false) => Some([0.0, 0.0]),
                            (1, false) => Some(if lat.flags & flags::SOLID_CENTRE != 0 { [0.0, 0.0] } else { [crate::terrain::DASH, crate::terrain::DASH_PERIOD] }),
                            (2, false) => Some([0.0, 0.0]),
                            _ => None,
                        };
                    }
                    if want != run_kind {
                        flush(&mut run, run_kind, out);
                        run_kind = want;
                    }
                    if want.is_some() {
                        run.push(q);
                    }
                    s += 0.5;
                }
                flush(&mut run, run_kind, out);
            }
        }
        // The hatched median as a band, clipped like the centre line.
        let mut run: Vec<P2> = Vec::new();
        let mut width = 0.0f64;
        let mut s = ss[0].s;
        while s <= s_end + 0.5 {
            let (seg, tt) = t.seg_at(r, s.min(s_end));
            let lat = t.lateral(r, seg, tt);
            let q = t.point(r, seg, tt, 0.0);
            let keep = s <= s_end && lat.median > 0.3 && p.contains(q[0], q[1]) && p.inset(q[0], q[1]) >= 0.0 && !on_other_median(t, r, oneway, q[0], q[1], 0.3);
            if keep {
                run.push(q);
                width = width.max(2.0 * lat.median - 0.2);
            } else if run.len() >= 2 {
                out.push(Paint { pts: std::mem::take(&mut run), width, dash: [0.5, 2.0], kind: paint::HATCH });
                width = 0.0;
            } else {
                run.clear();
            }
            s += 0.5;
        }
    }
}

/// Gap of the broken edge line across a junction mouth (1 m line, 1 m gap... drawn as
/// 1 m every 2 m).
const DASH_GAP_EDGE: f64 = 1.5;

/// Stop and give-way lines at OSM stop / give-way nodes.
fn stop_lines(t: &SceneTerrain, nodes: &[Node], oneway: &[bool], out: &mut Junctions) {
    let mut n_stop = 0;
    let mut n_give = 0;
    for nd in nodes {
        let kind = match nd.tag("highway") {
            Some("stop") => paint::STOP,
            Some("give_way") => paint::GIVE_WAY,
            _ => continue,
        };
        let p = nd.p;
        // The ribbon the node is on (not the route: the route has priority).
        let Some(h) = t.hits(p[0], p[1]).into_iter().flatten().filter(|h| h.road != 0 && on_ribbon(h) && h.d.abs() <= h.lat.asphalt(h.d) + 1.0).min_by(|a, b| a.d.abs().total_cmp(&b.d.abs())) else {
            out.report.push(format!("{} node at ({:.0}, {:.0}): not on a modelled ribbon, no line", if kind == paint::STOP { "stop" } else { "give-way" }, p[0], p[1]));
            continue;
        };
        let r = h.road;
        let ss = t.samples(r);
        let s_end = ss[ss.len() - 1].s;
        // Travel direction: one-way ribbons run in travel direction; on two-way ones the
        // OSM `direction` tag, else towards the nearer end.
        let dir = match nd.tag("direction") {
            Some("backward") => -1.0,
            Some("forward") => 1.0,
            _ => {
                if oneway[r] || h.s > 0.5 * s_end {
                    1.0
                } else {
                    -1.0
                }
            }
        };
        let mut s = h.s;
        let mut found = None;
        while (0.0..=s_end).contains(&s) && (s - h.s).abs() < 80.0 {
            let q = t.road_point(r, s, 0.0).0;
            if on_other(t, r, q[0], q[1], 0.0) {
                found = Some(s - dir * 0.6);
                break;
            }
            s += dir * 0.25;
        }
        let Some(sl) = found else { continue };
        let (seg, tt) = t.seg_at(r, sl);
        let lat = t.lateral(r, seg, tt);
        let (a, b) = if oneway[r] {
            (-lat.hw[0] + 0.3, lat.hw[1] - 0.3)
        } else if dir > 0.0 {
            (0.15, lat.hw[1] - 0.3)
        } else {
            (-lat.hw[0] + 0.3, -0.15)
        };
        // Across the lane; for give-way the triangles point at the driver.
        let (pa, pb) = (t.point(r, seg, tt, a), t.point(r, seg, tt, b));
        let pts = if dir > 0.0 { vec![pb, pa] } else { vec![pa, pb] };
        if kind == paint::STOP {
            out.paint.push(Paint { pts, width: 0.5, dash: [0.0, 0.0], kind });
            n_stop += 1;
        } else {
            out.paint.push(Paint { pts, width: 0.6, dash: [0.5, 0.8], kind });
            n_give += 1;
        }
    }
    out.report.push(format!("stop lines: {n_stop}, give-way lines: {n_give} (at OSM stop / give-way nodes on modelled ribbons)"));
}
