//! The earth behind walls that hold ground: one definition for the strip the game draws
//! behind such a wall and the ground the physics feels there (`SceneTerrain::level_height`
//! takes the higher of the terrain and this surface). Before, the strip was drawn from the
//! wall's top down to the ground `BACKFILL` m behind while the physics felt the lidar's
//! rounded slope under it: at Castel di Tusa, km 26.6 (x 10066, z 1462), the strip stood 0.8-1.9 m
//! over the felt ground and a car came to rest drawn half under it.
//!
//! The surface is the strip's triangles exactly as drawn (`Backfill::surface`), plus the
//! wall's own top between its faces where a strip is drawn behind it (`Backfill::top`), so
//! a wheel crossing the wall's top from the earth does not drop into a slot. The coping
//! the game draws on that top (8 cm higher, 5 cm wider each side, `wall_mesh`) is a cap,
//! not ground: not felt.
//!
//! These triangles are parts of the ground set (`ground::Part::Fill`, `Part::WallTop`), made
//! once per wall when the terrain is made (`ground::GroundSets::new`) and felt by their own
//! rule there (`SceneTerrain::level_height`). They are made with the road roughness at
//! scale `ROUGHNESS` (1, the default), passed down as an argument: the one kind of the set
//! not made at 0, because its heights were made at the default before it joined the set
//! and are kept bit for bit (flagged: at another roughness setting the earth is not
//! remade, as it was not before).
//!
//! Where the terrain was cut down for a wall of the map (`format::Behind`), the strip follows the
//! measured ground instead of the cut one, in as many rows as it takes to where the two meet.

use crate::format::{wall, Scene, Wall};
use crate::terrain::{SceneTerrain, MESH_CELL};

type P2 = [f64; 2];

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn lerp2(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
}

fn bbox2(pts: &[P2]) -> [f64; 4] {
    pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])])
}

/// Whether `p` lies inside the closed ring `pts` (even-odd).
pub fn inside_ring(pts: &[P2], p: P2) -> bool {
    let n = pts.len();
    let mut c = false;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            c = !c;
        }
    }
    c
}

/// Paving the earth strip behind a wall must not cover or cross: road formations and
/// junction paving (`SceneTerrain::formation_gap`), bridge decks near the wall's top,
/// and building footprints. Buildings are indexed on an 8 m grid.
pub struct Paving {
    cells: std::collections::HashMap<(i32, i32), Vec<u32>>,
    /// Building rings.
    shapes: Vec<Vec<P2>>,
}

const PAVING_CELL: f64 = 8.0;

impl Paving {
    /// The paving index over the scene's buildings within `keep` (a box
    /// [x0, x1, z0, z1]; `None`: all).
    pub fn new(scene: &Scene, keep: &dyn Fn([f64; 4]) -> bool) -> Paving {
        let mut p = Paving {
            cells: Default::default(),
            shapes: Vec::new(),
        };
        for pts in scene.buildings.iter().map(|b| &b.pts).filter(|p| p.len() >= 3) {
            let bb = bbox2(pts);
            if !keep(bb) {
                continue;
            }
            let k = p.shapes.len() as u32;
            for i in (bb[0] / PAVING_CELL).floor() as i32..=(bb[1] / PAVING_CELL).floor() as i32 {
                for j in (bb[2] / PAVING_CELL).floor() as i32..=(bb[3] / PAVING_CELL).floor() as i32
                {
                    p.cells.entry((i, j)).or_default().push(k);
                }
            }
            p.shapes.push(pts.clone());
        }
        p
    }

    /// Whether (x, z) lies on paving at about level `y` (a deck counts within 3 m of it),
    /// the decks' levels with the road roughness at scale `rk`.
    pub fn at(&self, t: &SceneTerrain, x: f64, z: f64, y: f64, rk: f64) -> bool {
        if t.formation_gap(x, z) < 0.0
            || t.level_at_with(x, z, rk)
                .is_some_and(|l| (l - y).abs() < 3.0)
        {
            return true;
        }
        let Some(v) = self.cells.get(&(
            (x / PAVING_CELL).floor() as i32,
            (z / PAVING_CELL).floor() as i32,
        )) else {
            return false;
        };
        v.iter().any(|&k| inside_ring(&self.shapes[k as usize], [x, z]))
    }
}

/// The earth behind a wall that holds ground (`wall::holds_ground`, terrace walls): per
/// point its mitred normal and top, per segment its high side (+1 along the left normal,
/// -1 right: where the ground 2 m behind stands higher, summed along the segment), whether
/// it holds ground anywhere along it (sampled every metre: the ground 2 m behind on the
/// high side 0.5 m or more over the level at the open face; a stretch holding none stands
/// free and gets no strip), and the room the strip has behind the wall, sampled every
/// 0.5 m along the segment: `BACKFILL` m, or less where paving (`Paving`) lies closer
/// behind the back face (the strip ends at the paving's edge; under `MIN_ROOM` it
/// tapers to the wall's top there and the wall's back face stands bare against the
/// paving). The strip's inner edge is the wall's top, its outer edge the drawn ground
/// at that distance, 5 cm under it.
pub const BACKFILL: f64 = 2.4;
/// Less room than this behind a wall: no strip there (the wall's back face down to the
/// paving) [m].
pub const MIN_ROOM: f64 = 0.3;
/// The road roughness scale the earth is made with (the default, as it was made before it
/// joined the ground set; see the module notes).
pub const ROUGHNESS: f64 = 1.0;

pub struct Backfill {
    /// Per point: (mitred normal, top).
    pub pts: Vec<(P2, f64)>,
    /// Per segment: (side, holds ground).
    pub segs: Vec<(f64, bool)>,
    /// Per segment: the room behind the back face at its 0.5 m samples (empty: the full
    /// width, the last of `rows`, all along).
    pub room: Vec<Vec<f64>>,
    /// How far behind the back face each of the strip's rows ends [m] (`rows`), the last the farthest.
    pub rows: Vec<f64>,
    /// Per segment: the strip's quads (`build_quads`), made once, drawn and felt.
    strips: Vec<Vec<[(P2, f64); 4]>>,
}

impl Backfill {
    /// Bytes this wall's backfill takes on the heap (its vectors' capacities).
    pub fn bytes(&self) -> usize {
        use std::mem::size_of;
        let room = self.room.iter().map(|r| r.capacity() * size_of::<f64>()).sum::<usize>();
        let strips = self.strips.iter().map(|r| r.capacity() * size_of::<[(P2, f64); 4]>()).sum::<usize>();
        self.pts.capacity() * size_of::<(P2, f64)>() + self.rows.capacity() * size_of::<f64>() + self.segs.capacity() * size_of::<(f64, bool)>() + self.room.capacity() * size_of::<Vec<f64>>() + room + self.strips.capacity() * size_of::<Vec<[(P2, f64); 4]>>() + strips
    }
}

/// The ground behind wall `w`: the terrain, and over it what was cut there for the wall (with the road
/// roughness at scale `rk`).
fn earth_at(t: &SceneTerrain, w: &Wall, x: f64, z: f64, rk: f64) -> f64 {
    let y = t.ground_at_with(x, z, rk);
    match w.behind.as_ref().map_or(0.0, |b| b.at(x, z)) {
        up if up > 0.0 => (y + up).min(y.max(t.natural(x, z) + up)),
        _ => y,
    }
}

/// How far behind the back face of wall `w` the strip's rows end: `BACKFILL`; where the terrain was cut
/// for it, first where no node before the wall is joined with those beside it any more, a cell's diagonal
/// from the wall's middle, and then on to where the last node cut (as far behind as that) is not joined
/// with any more.
fn rows(w: &Wall) -> Vec<f64> {
    if w.behind.is_none() {
        return vec![BACKFILL];
    }
    let far = std::f64::consts::SQRT_2 * MESH_CELL;
    [1.0, 1.5, 2.0].map(|k| k * far - 0.5 * w.thick).to_vec()
}

/// Whether wall `w` holds ground at fraction `f` of segment `i` on side `sd` (the earth 2 m
/// behind 0.5 m or more over the level 0.15 m off its open face), with the road roughness at
/// scale `rk`.
pub fn holds_at(t: &SceneTerrain, w: &Wall, i: usize, f: f64, sd: f64, rk: f64) -> bool {
    let (a, b) = (w.pts[i], w.pts[i + 1]);
    let l = dist(a, b).max(1e-9);
    let nrm = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
    let h = 0.5 * w.thick;
    let p = lerp2(a, b, f);
    let foot = w.foot[i] + f * (w.foot[i + 1] - w.foot[i]);
    let (bx, bz) = (
        p[0] + sd * (h + 2.0) * nrm[0],
        p[1] + sd * (h + 2.0) * nrm[1],
    );
    let behind = earth_at(t, w, bx, bz, rk);
    let front = t.level_height_bare_with(
        p[0] - sd * (h + 0.15) * nrm[0],
        p[1] - sd * (h + 0.15) * nrm[1],
        foot + 0.3,
        rk,
    );
    behind > front + 0.5
}

/// Wall `w`'s earth (see `Backfill`), made against terrain `t` without its earth or its
/// ground set, with the road roughness at scale `rk` (`ROUGHNESS`).
pub fn backfill(t: &SceneTerrain, w: &Wall, pav: &Paving, rk: f64) -> Option<Backfill> {
    let n = w.pts.len();
    if n < 2 || !(wall::holds_ground(w.kind) || w.kind == wall::TERRACE) {
        return None;
    }
    let h = 0.5 * w.thick;
    let nrm: Vec<P2> = (0..n)
        .map(|i| {
            let (a, b) = (w.pts[i.saturating_sub(1)], w.pts[(i + 1).min(n - 1)]);
            let l = dist(a, b).max(1e-9);
            [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
        })
        .collect();
    let segs: Vec<(f64, bool)> = (0..n - 1)
        .map(|i| {
            let (a, b) = (w.pts[i], w.pts[i + 1]);
            let l = dist(a, b);
            let sn = [-(b[1] - a[1]) / l.max(1e-9), (b[0] - a[0]) / l.max(1e-9)];
            let m = l.ceil().max(1.0) as usize;
            let mut sum = 0.0;
            for j in 0..=m {
                let p = lerp2(a, b, j as f64 / m as f64);
                let g = |sd: f64| {
                    earth_at(
                        t,
                        w,
                        p[0] + sd * (h + 2.0) * sn[0],
                        p[1] + sd * (h + 2.0) * sn[1],
                        rk,
                    )
                };
                sum += g(1.0) - g(-1.0);
            }
            let sd = if sum >= 0.0 { 1.0 } else { -1.0 };
            let held = (0..=m).any(|j| holds_at(t, w, i, j as f64 / m as f64, sd, rk));
            (sd, held)
        })
        .collect();
    let rows = rows(w);
    let full = rows[rows.len() - 1];
    // Behind a wall the terrain was cut for, the earth gives the ground back: it is laid over a road's verge that
    // reaches past the wall, if a free place lies within 0.5 m of the back face, and runs on under a house.
    let (no_houses, starts) = (Paving { cells: Default::default(), shapes: Vec::new() }, if w.behind.is_some() { 5 } else { 0 });
    let pav = if w.behind.is_some() { &no_houses } else { pav };
    // (the room behind the back face at each 0.5 m sample: walked out in 0.1 m steps to
    // the last point off paving)
    let room = (0..n - 1)
        .map(|i| {
            let (sd, held) = segs[i];
            if !held {
                return Vec::new();
            }
            let m = (dist(w.pts[i], w.pts[i + 1]) / 0.5).ceil().max(1.0) as usize;
            let r: Vec<f64> = (0..=m)
                .map(|j| {
                    let f = j as f64 / m as f64;
                    let p = lerp2(w.pts[i], w.pts[i + 1], f);
                    let nm = [
                        nrm[i][0] + f * (nrm[i + 1][0] - nrm[i][0]),
                        nrm[i][1] + f * (nrm[i + 1][1] - nrm[i][1]),
                    ];
                    let top = w.top[i] + f * (w.top[i + 1] - w.top[i]);
                    let free = |e: f64| {
                        !pav.at(
                            t,
                            p[0] + sd * (h + e) * nm[0],
                            p[1] + sd * (h + e) * nm[1],
                            top,
                            rk,
                        )
                    };
                    let start = (0..=starts).map(|k| 0.1 * k as f64).find(|&e| free(e) && free(e + 0.02));
                    let mut d = start.unwrap_or(0.0);
                    if start.is_some() {
                        while d < full - 1e-9 {
                            let e = (d + 0.1).min(full);
                            if !free(e) {
                                break;
                            }
                            d = e;
                        }
                    }
                    if d < full - 1e-9 {
                        // (a step back off the paving's edge, never over it)
                        (d - 0.05).max(0.0)
                    } else {
                        full
                    }
                })
                .collect();
            if r.iter().all(|&d| d >= full) {
                Vec::new()
            } else {
                // (each sample no more than its neighbours': paving whose edge runs across
                // the strip between two samples stays uncovered)
                (0..r.len())
                    .map(|j| {
                        r[j.saturating_sub(1)]
                            .min(r[j])
                            .min(r[(j + 1).min(r.len() - 1)])
                    })
                    .collect()
            }
        })
        .collect();
    let mut bf = Backfill { pts: (0..n).map(|i| (nrm[i], w.top[i])).collect(), segs, room, rows, strips: Vec::new() };
    bf.strips = (0..n - 1).map(|i| bf.build_quads(t, w, i, rk)).collect();
    Some(bf)
}

impl Backfill {
    /// The room behind the back face on segment `i` at fraction `f` (the lowest of the
    /// samples around it).
    pub fn room_at(&self, i: usize, f: f64) -> f64 {
        let r = &self.room[i];
        if r.is_empty() {
            return self.rows[self.rows.len() - 1];
        }
        let m = r.len() - 1;
        let x = f.clamp(0.0, 1.0) * m as f64;
        let (j0, j1) = (x.floor() as usize, (x.ceil() as usize).min(m));
        if (x - j0 as f64).abs() < 1e-6 {
            r[j0]
        } else if (x - j1 as f64).abs() < 1e-6 {
            r[j1]
        } else {
            r[j0].min(r[j1])
        }
    }

    /// The outer edge's point and height of the strip's row `row` on segment `i` at fraction `f`, straight
    /// between its nodes (`pieces`); `None` where less than `MIN_ROOM` lies between the
    /// back face and paving (the node sits on the wall's top at the back face). The ground
    /// with the road roughness at scale `rk`.
    fn outer_node(
        &self,
        t: &SceneTerrain,
        w: &Wall,
        i: usize,
        row: usize,
        f: f64,
        rk: f64,
    ) -> Option<(P2, f64)> {
        let h = 0.5 * w.thick;
        let (na, nb) = (self.pts[i].0, self.pts[i + 1].0);
        let nm = [na[0] + f * (nb[0] - na[0]), na[1] + f * (nb[1] - na[1])];
        let p = lerp2(w.pts[i], w.pts[i + 1], f);
        let sd = self.segs[i].0;
        let room = self.room_at(i, f);
        if room < MIN_ROOM {
            return None;
        }
        let room = room.min(self.rows[row]);
        let q = [
            p[0] + sd * (h + room) * nm[0],
            p[1] + sd * (h + room) * nm[1],
        ];
        // (the lowest ground within 0.3 m along the wall: under a step in the ground the
        // edge stays on its low side, covered, not over it; the segment's ends: their own
        // point, so neighbouring segments meet)
        let y = if f <= 0.0 || f >= 1.0 {
            earth_at(t, w, q[0], q[1], rk)
        } else {
            let (a, b) = (w.pts[i], w.pts[i + 1]);
            let l = dist(a, b).max(1e-9);
            let u = [(b[0] - a[0]) / l * 0.3, (b[1] - a[1]) / l * 0.3];
            [-1.0, 0.0, 1.0]
                .iter()
                .map(|&k| earth_at(t, w, q[0] + k * u[0], q[1] + k * u[1], rk))
                .fold(f64::INFINITY, f64::min)
        } - 0.05;
        Some((q, y))
    }

    /// The node as drawn: the outer edge, or the wall's top at the back face.
    fn node(&self, t: &SceneTerrain, w: &Wall, i: usize, row: usize, f: f64, rk: f64) -> (P2, f64) {
        self.outer_node(t, w, i, row, f, rk).unwrap_or_else(|| {
            let h = 0.5 * w.thick;
            let (na, nb) = (self.pts[i].0, self.pts[i + 1].0);
            let nm = [na[0] + f * (nb[0] - na[0]), na[1] + f * (nb[1] - na[1])];
            let p = lerp2(w.pts[i], w.pts[i + 1], f);
            let sd = self.segs[i].0;
            (
                [p[0] + sd * h * nm[0], p[1] + sd * h * nm[1]],
                w.top[i] + f * (w.top[i + 1] - w.top[i]),
            )
        })
    }

    /// Pieces the strip of segment `i` is drawn in: one, or about every 1.5 m where the
    /// ground behind bends away under the straight outer edge by more than 0.1 m, or at
    /// the 0.5 m room samples where paving lies closer than `BACKFILL` behind (the ground
    /// with the road roughness at scale `rk`: `ROUGHNESS` for the strip as made).
    pub fn pieces(&self, t: &SceneTerrain, w: &Wall, i: usize, rk: f64) -> usize {
        if !self.room[i].is_empty() {
            return self.room[i].len() - 1;
        }
        let y = |row: usize, f: f64| self.node(t, w, i, row, f, rk).1;
        let bends = (0..self.rows.len()).any(|row| {
            let (ya, yb) = (y(row, 0.0), y(row, 1.0));
            [0.25, 0.5, 0.75]
                .iter()
                .any(|&f| ya + f * (yb - ya) > y(row, f) + 0.1)
        });
        if !bends {
            return 1;
        }
        // (1.5 m pieces, or 0.5 m where the ground still bends away within one)
        let len = dist(w.pts[i], w.pts[i + 1]);
        let k = (len / 1.5).ceil().max(1.0) as usize;
        let ok = (0..self.rows.len()).flat_map(|row| (0..k).map(move |j| (row, j))).all(|(row, j)| {
            let (f0, f1) = (j as f64 / k as f64, (j + 1) as f64 / k as f64);
            let (y0, y1) = (y(row, f0), y(row, f1));
            [0.25, 0.5, 0.75]
                .iter()
                .all(|&u| y(row, f0 + u * (f1 - f0)) + 0.1 >= y0 + u * (y1 - y0))
        });
        if ok {
            k
        } else {
            (len / 0.5).ceil().max(1.0) as usize
        }
    }

    /// The strip's quads as drawn on segment `i` (none if it holds no ground): per piece
    /// the inner edge (wall's top at the back face) at its start and end, then the outer
    /// edge at its end and start; a piece with both outer nodes on the wall's top (no
    /// room) is left out. The rows farther out go on from the one before (its outer edge is
    /// their inner one), piece by piece, where there is room and the terrain was cut.
    fn build_quads(&self, t: &SceneTerrain, w: &Wall, i: usize, rk: f64) -> Vec<[(P2, f64); 4]> {
        let (s, held) = self.segs[i];
        if !held {
            return Vec::new();
        }
        let h = 0.5 * w.thick;
        let at = |i: usize, d: f64| {
            [
                w.pts[i][0] + s * d * self.pts[i].0[0],
                w.pts[i][1] + s * d * self.pts[i].0[1],
            ]
        };
        let (a0, b0) = (at(i, h), at(i + 1, h));
        let k = self.pieces(t, w, i, rk);
        let mut out = Vec::with_capacity(k);
        for j in 0..k {
            let (f0, f1) = (j as f64 / k as f64, (j + 1) as f64 / k as f64);
            let (o0, o1) = (
                self.outer_node(t, w, i, 0, f0, rk),
                self.outer_node(t, w, i, 0, f1, rk),
            );
            if o0.is_none() && o1.is_none() {
                continue;
            }
            let (p0, p1) = (lerp2(a0, b0, f0), lerp2(a0, b0, f1));
            let (y0, y1) = (
                w.top[i] + f0 * (w.top[i + 1] - w.top[i]),
                w.top[i] + f1 * (w.top[i + 1] - w.top[i]),
            );
            out.push([
                (p0, y0),
                (p1, y1),
                o1.unwrap_or((p1, y1)),
                o0.unwrap_or((p0, y0)),
            ]);
        }
        let cut = |q: P2| w.behind.as_ref().is_some_and(|b| b.at(q[0], q[1]) > 0.0);
        for (row, j) in (1..self.rows.len()).flat_map(|row| (0..k).map(move |j| (row, j))) {
            let (f0, f1) = (j as f64 / k as f64, (j + 1) as f64 / k as f64);
            let of = |row: usize, f: f64| self.node(t, w, i, row, f, rk);
            let q = [of(row - 1, f0), of(row - 1, f1), of(row, f1), of(row, f0)];
            let grown = dist(q[0].0, q[3].0) > 1e-6 || dist(q[1].0, q[2].0) > 1e-6;
            // (its corners, and halfway along and across it: the pieces are no longer than a cell)
            let on = |u: f64, v: f64| cut(lerp2(lerp2(q[0].0, q[1].0, u), lerp2(q[3].0, q[2].0, u), v));
            if grown && [0.0, 0.5, 1.0].iter().any(|&u| [0.0, 0.5, 1.0].iter().any(|&v| on(u, v))) {
                out.push(q);
            }
        }
        out
    }

    /// The strip's outer edge on segment `i` at fraction `f` as drawn (point, height), or
    /// `None` where no strip is drawn (no room behind the wall at either piece end); the
    /// ground with the road roughness at scale `rk` (`ROUGHNESS`: as made).
    pub fn outer_at(
        &self,
        t: &SceneTerrain,
        w: &Wall,
        i: usize,
        f: f64,
        rk: f64,
    ) -> Option<(P2, f64)> {
        let k = self.pieces(t, w, i, rk);
        let j = ((f * k as f64).floor() as usize).min(k - 1);
        let (f0, f1) = (j as f64 / k as f64, (j + 1) as f64 / k as f64);
        let row = self.rows.len() - 1;
        let (o0, o1) = (
            self.outer_node(t, w, i, row, f0, rk),
            self.outer_node(t, w, i, row, f1, rk),
        );
        if o0.is_none() && o1.is_none() {
            return None;
        }
        let ((q0, y0), (q1, y1)) = (self.node(t, w, i, row, f0, rk), self.node(t, w, i, row, f1, rk));
        let u = (f - f0) / (f1 - f0);
        Some((lerp2(q0, q1, u), y0 + u * (y1 - y0)))
    }

    /// The strip's quads on segment `i` as drawn (see `build_quads`).
    pub fn quads(&self, i: usize) -> &[[(P2, f64); 4]] {
        &self.strips[i]
    }

    /// The strip's triangles on segment `i`, as the game draws them and the physics feels
    /// them: a quad [p0, p1, q1, q0] (inner edge, outer edge) is split along p0-q1; a quad
    /// whose outer node at one end sits on the inner edge (no room there) is the one
    /// triangle left.
    pub fn surface(&self, i: usize) -> impl Iterator<Item = [[f64; 3]; 3]> + '_ {
        self.strips[i].iter().flat_map(|&[(p0, y0), (p1, y1), (q1, z1), (q0, z0)]| {
            let v = |p: P2, y: f64| [p[0], y, p[1]];
            let (a, b, c, d) = (v(p0, y0), v(p1, y1), v(q1, z1), v(q0, z0));
            let two = if dist(q0, p0) < 1e-6 {
                [Some([a, b, c]), None]
            } else if dist(q1, p1) < 1e-6 {
                [Some([a, b, d]), None]
            } else {
                [Some([a, b, c]), Some([a, c, d])]
            };
            two.into_iter().flatten()
        })
    }

    /// The wall's top between its faces on segment `i` where a strip is drawn behind it
    /// (two triangles, or none): flat at the wall's top, the faces at its mitred normals
    /// (as `wall_mesh` draws them).
    pub fn top(&self, w: &Wall, i: usize) -> Option<[[[f64; 3]; 3]; 2]> {
        if self.strips[i].is_empty() {
            return None;
        }
        let h = 0.5 * w.thick;
        let side = |k: usize, s: f64| [w.pts[k][0] + s * h * self.pts[k].0[0], w.top[k], w.pts[k][1] + s * h * self.pts[k].0[1]];
        let (la, lb, rb, ra) = (side(i, -1.0), side(i + 1, -1.0), side(i + 1, 1.0), side(i, 1.0));
        Some([[la, lb, rb], [la, rb, ra]])
    }
}
