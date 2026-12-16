//! The earth behind walls that hold ground: one definition for the strip the game draws
//! behind such a wall and the ground the physics feels there (`SceneTerrain::level_height`
//! takes the higher of the terrain and this surface). Before, the strip was drawn from the
//! wall's top down to the ground `BACKFILL` m behind while the physics felt the lidar's
//! rounded slope under it: at Cefalù km 26.6 (x 10066, z 1462) the strip stood 0.8-1.9 m
//! over the felt ground and a car came to rest drawn half under it.
//!
//! The surface is the strip's triangles exactly as drawn (`Backfill::surface`), plus the
//! wall's own top between its faces where a strip is drawn behind it (`Backfill::top`), so
//! a wheel crossing the wall's top from the earth does not drop into a slot. The coping
//! the game draws on that top (8 cm higher, 5 cm wider each side, `wall_mesh`) is a cap,
//! not ground: not felt.

use crate::format::{wall, Scene, Wall};
use crate::terrain::SceneTerrain;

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
/// kerbed pavements (`wall::KERB` slabs) and building footprints. Buildings and pavements
/// are indexed on an 8 m grid.
pub struct Paving {
    cells: std::collections::HashMap<(i32, i32), Vec<u32>>,
    /// Building rings, and pavements as (polyline, half width).
    shapes: Vec<(Vec<P2>, f64)>,
}

const PAVING_CELL: f64 = 8.0;

impl Paving {
    /// The paving index over the scene's buildings and pavements within `keep` (a box
    /// [x0, x1, z0, z1]; `None`: all).
    pub fn new(scene: &Scene, keep: &dyn Fn([f64; 4]) -> bool) -> Paving {
        let mut p = Paving {
            cells: Default::default(),
            shapes: Vec::new(),
        };
        let rings = scene
            .buildings
            .iter()
            .filter(|b| b.pts.len() >= 3)
            .map(|b| (b.pts.clone(), -1.0));
        let kerbs = scene
            .walls
            .iter()
            .filter(|w| w.kind == wall::KERB && w.pts.len() >= 2)
            .map(|w| (w.pts.clone(), 0.5 * w.thick));
        for (pts, h) in rings.chain(kerbs) {
            let bb = bbox2(&pts);
            let m = h.max(0.0);
            let bb = [bb[0] - m, bb[1] + m, bb[2] - m, bb[3] + m];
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
            p.shapes.push((pts, h));
        }
        p
    }

    /// Whether (x, z) lies on paving at about level `y` (a deck counts within 3 m of it).
    pub fn at(&self, t: &SceneTerrain, x: f64, z: f64, y: f64) -> bool {
        if t.formation_gap(x, z) < 0.0 || t.level_at(x, z).is_some_and(|l| (l - y).abs() < 3.0) {
            return true;
        }
        let Some(v) = self.cells.get(&(
            (x / PAVING_CELL).floor() as i32,
            (z / PAVING_CELL).floor() as i32,
        )) else {
            return false;
        };
        v.iter().any(|&k| {
            let (pts, h) = &self.shapes[k as usize];
            if *h < 0.0 {
                inside_ring(pts, [x, z])
            } else {
                pts.windows(2).any(|s| seg_dist(s[0], s[1], [x, z]) <= *h)
            }
        })
    }
}

fn seg_dist(a: P2, b: P2, p: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let u = if l2 > 1e-12 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - u * d[0]).hypot(p[1] - a[1] - u * d[1])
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

pub struct Backfill {
    /// Per point: (mitred normal, top).
    pub pts: Vec<(P2, f64)>,
    /// Per segment: (side, holds ground).
    pub segs: Vec<(f64, bool)>,
    /// Per segment: the room behind the back face at its 0.5 m samples (empty: the full
    /// `BACKFILL` all along).
    pub room: Vec<Vec<f64>>,
    /// Per segment: the strip's quads (`build_quads`), made once, drawn and felt.
    strips: Vec<Vec<[(P2, f64); 4]>>,
}

impl Backfill {
    /// Bytes this wall's backfill takes on the heap (its vectors' capacities).
    pub fn bytes(&self) -> usize {
        use std::mem::size_of;
        let room = self.room.iter().map(|r| r.capacity() * size_of::<f64>()).sum::<usize>();
        let strips = self.strips.iter().map(|r| r.capacity() * size_of::<[(P2, f64); 4]>()).sum::<usize>();
        self.pts.capacity() * size_of::<(P2, f64)>() + self.segs.capacity() * size_of::<(f64, bool)>() + self.room.capacity() * size_of::<Vec<f64>>() + room + self.strips.capacity() * size_of::<Vec<[(P2, f64); 4]>>() + strips
    }
}

/// Whether wall `w` holds ground at fraction `f` of segment `i` on side `sd` (the earth 2 m
/// behind 0.5 m or more over the level 0.15 m off its open face).
pub fn holds_at(t: &SceneTerrain, w: &Wall, i: usize, f: f64, sd: f64) -> bool {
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
    let behind = t.ground_at(bx, bz);
    let front = t.level_height_bare(
        p[0] - sd * (h + 0.15) * nrm[0],
        p[1] - sd * (h + 0.15) * nrm[1],
        foot + 0.3,
    );
    behind > front + 0.5
}

pub fn backfill(t: &SceneTerrain, w: &Wall, pav: &Paving) -> Option<Backfill> {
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
                    t.ground_at(p[0] + sd * (h + 2.0) * sn[0], p[1] + sd * (h + 2.0) * sn[1])
                };
                sum += g(1.0) - g(-1.0);
            }
            let sd = if sum >= 0.0 { 1.0 } else { -1.0 };
            let held = (0..=m).any(|j| holds_at(t, w, i, j as f64 / m as f64, sd));
            (sd, held)
        })
        .collect();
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
                        )
                    };
                    let mut d = 0.0;
                    if free(0.0) && free(0.02) {
                        while d < BACKFILL - 1e-9 {
                            let e = (d + 0.1).min(BACKFILL);
                            if !free(e) {
                                break;
                            }
                            d = e;
                        }
                    }
                    if d < BACKFILL - 1e-9 {
                        // (a step back off the paving's edge, never over it)
                        (d - 0.05).max(0.0)
                    } else {
                        BACKFILL
                    }
                })
                .collect();
            if r.iter().all(|&d| d >= BACKFILL) {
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
    let mut bf = Backfill { pts: (0..n).map(|i| (nrm[i], w.top[i])).collect(), segs, room, strips: Vec::new() };
    bf.strips = (0..n - 1).map(|i| bf.build_quads(t, w, i)).collect();
    Some(bf)
}

impl Backfill {
    /// The room behind the back face on segment `i` at fraction `f` (the lowest of the
    /// samples around it).
    pub fn room_at(&self, i: usize, f: f64) -> f64 {
        let r = &self.room[i];
        if r.is_empty() {
            return BACKFILL;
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

    /// The strip's outer edge point and height on segment `i` at fraction `f`, straight
    /// between its nodes (`pieces`); `None` where less than `MIN_ROOM` lies between the
    /// back face and paving (the node sits on the wall's top at the back face).
    fn outer_node(&self, t: &SceneTerrain, w: &Wall, i: usize, f: f64) -> Option<(P2, f64)> {
        let h = 0.5 * w.thick;
        let (na, nb) = (self.pts[i].0, self.pts[i + 1].0);
        let nm = [na[0] + f * (nb[0] - na[0]), na[1] + f * (nb[1] - na[1])];
        let p = lerp2(w.pts[i], w.pts[i + 1], f);
        let sd = self.segs[i].0;
        let room = self.room_at(i, f);
        if room < MIN_ROOM {
            return None;
        }
        let q = [
            p[0] + sd * (h + room) * nm[0],
            p[1] + sd * (h + room) * nm[1],
        ];
        // (the lowest ground within 0.3 m along the wall: under a step in the ground the
        // edge stays on its low side, covered, not over it; the segment's ends: their own
        // point, so neighbouring segments meet)
        let y = if f <= 0.0 || f >= 1.0 {
            t.ground_at(q[0], q[1])
        } else {
            let (a, b) = (w.pts[i], w.pts[i + 1]);
            let l = dist(a, b).max(1e-9);
            let u = [(b[0] - a[0]) / l * 0.3, (b[1] - a[1]) / l * 0.3];
            [-1.0, 0.0, 1.0]
                .iter()
                .map(|&k| t.ground_at(q[0] + k * u[0], q[1] + k * u[1]))
                .fold(f64::INFINITY, f64::min)
        } - 0.05;
        Some((q, y))
    }

    /// The node as drawn: the outer edge, or the wall's top at the back face.
    fn node(&self, t: &SceneTerrain, w: &Wall, i: usize, f: f64) -> (P2, f64) {
        self.outer_node(t, w, i, f).unwrap_or_else(|| {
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
    /// the 0.5 m room samples where paving lies closer than `BACKFILL` behind.
    pub fn pieces(&self, t: &SceneTerrain, w: &Wall, i: usize) -> usize {
        if !self.room[i].is_empty() {
            return self.room[i].len() - 1;
        }
        let y = |f: f64| self.node(t, w, i, f).1;
        let (ya, yb) = (y(0.0), y(1.0));
        let bends = [0.25, 0.5, 0.75]
            .iter()
            .any(|&f| ya + f * (yb - ya) > y(f) + 0.1);
        if !bends {
            return 1;
        }
        // (1.5 m pieces, or 0.5 m where the ground still bends away within one)
        let len = dist(w.pts[i], w.pts[i + 1]);
        let k = (len / 1.5).ceil().max(1.0) as usize;
        let ok = (0..k).all(|j| {
            let (f0, f1) = (j as f64 / k as f64, (j + 1) as f64 / k as f64);
            let (y0, y1) = (y(f0), y(f1));
            [0.25, 0.5, 0.75]
                .iter()
                .all(|&u| y(f0 + u * (f1 - f0)) + 0.1 >= y0 + u * (y1 - y0))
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
    /// room) is left out.
    fn build_quads(&self, t: &SceneTerrain, w: &Wall, i: usize) -> Vec<[(P2, f64); 4]> {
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
        let k = self.pieces(t, w, i);
        let mut out = Vec::with_capacity(k);
        for j in 0..k {
            let (f0, f1) = (j as f64 / k as f64, (j + 1) as f64 / k as f64);
            let (o0, o1) = (self.outer_node(t, w, i, f0), self.outer_node(t, w, i, f1));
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
        out
    }

    /// The strip's outer edge on segment `i` at fraction `f` as drawn (point, height), or
    /// `None` where no strip is drawn (no room behind the wall at either piece end).
    pub fn outer_at(
        &self,
        t: &SceneTerrain,
        w: &Wall,
        i: usize,
        f: f64,
    ) -> Option<(P2, f64)> {
        let k = self.pieces(t, w, i);
        let j = ((f * k as f64).floor() as usize).min(k - 1);
        let (f0, f1) = (j as f64 / k as f64, (j + 1) as f64 / k as f64);
        let (o0, o1) = (self.outer_node(t, w, i, f0), self.outer_node(t, w, i, f1));
        if o0.is_none() && o1.is_none() {
            return None;
        }
        let ((q0, y0), (q1, y1)) = (self.node(t, w, i, f0), self.node(t, w, i, f1));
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

/// One felt triangle of the backfill: corner a and the edge vectors in plan, the inverse
/// of their determinant, and the heights (a, b - a, c - a).
#[derive(Clone, Copy)]
struct FillTri {
    a: [f64; 2],
    e1: [f64; 2],
    e2: [f64; 2],
    inv: f64,
    y: [f64; 3],
}

impl FillTri {
    fn new(t: [[f64; 3]; 3]) -> Option<FillTri> {
        let e1 = [t[1][0] - t[0][0], t[1][2] - t[0][2]];
        let e2 = [t[2][0] - t[0][0], t[2][2] - t[0][2]];
        let det = e1[0] * e2[1] - e2[0] * e1[1];
        // (a triangle standing on edge in plan, e.g. a vertical end face: nothing to feel)
        if det.abs() < 1e-9 {
            return None;
        }
        Some(FillTri { a: [t[0][0], t[0][2]], e1, e2, inv: 1.0 / det, y: [t[0][1], t[1][1] - t[0][1], t[2][1] - t[0][1]] })
    }

    /// Height over (x, z) if inside (edges included, 1e-9 of the barycentric weights).
    #[inline]
    fn at(&self, x: f64, z: f64) -> Option<f64> {
        let (dx, dz) = (x - self.a[0], z - self.a[1]);
        let u = (dx * self.e2[1] - self.e2[0] * dz) * self.inv;
        let v = (self.e1[0] * dz - dx * self.e1[1]) * self.inv;
        if u < -1e-9 || v < -1e-9 || u + v > 1.0 + 1e-9 {
            return None;
        }
        Some(self.y[0] + u * self.y[1] + v * self.y[2])
    }
}

/// The felt backfill: every wall's strips and tops (`Backfill::surface`, `Backfill::top`),
/// on a two-level grid over their extent: `CELL` m blocks (a dense table, most of them
/// empty), each occupied one split into `SUB` x `SUB` cells listing the triangles whose
/// plan box overlaps them (an 8 m cell along a wall listed some 15-25 triangles of its
/// 1.5 m pieces, and a query near a wall cost about 95 ns more than before; at 2 m a few).
pub struct FillIndex {
    /// Per scene wall: its backfill, if it has one (`backfill`).
    pub walls: Vec<Option<Backfill>>,
    tris: Vec<FillTri>,
    x0: f64,
    z0: f64,
    nx: usize,
    nz: usize,
    /// Per block (row-major, z rows): its number among the occupied ones, `u32::MAX` if
    /// empty.
    block: Vec<u32>,
    /// Per cell of the occupied blocks (`SUB * SUB` each, row-major), the start of its run
    /// in `items`; one more at the end.
    start: Vec<u32>,
    items: Vec<u32>,
}

impl FillIndex {
    pub const CELL: f64 = 8.0;
    pub const SUB: usize = 4;

    pub fn empty() -> FillIndex {
        FillIndex { walls: Vec::new(), tris: Vec::new(), x0: 0.0, z0: 0.0, nx: 0, nz: 0, block: Vec::new(), start: vec![0], items: Vec::new() }
    }

    /// The backfill of every wall of `scene` over terrain `t` (whose own backfill must be
    /// empty: the strips are made against the bare ground).
    pub fn build(t: &SceneTerrain, scene: &Scene) -> FillIndex {
        let pav = Paving::new(scene, &|_| true);
        let walls: Vec<Option<Backfill>> = scene.walls.iter().map(|w| backfill(t, w, &pav)).collect();
        let mut tris = Vec::new();
        for (w, bf) in scene.walls.iter().zip(&walls) {
            let Some(bf) = bf else { continue };
            for i in 0..w.pts.len() - 1 {
                tris.extend(bf.surface(i).filter_map(FillTri::new));
                tris.extend(bf.top(w, i).into_iter().flatten().filter_map(FillTri::new));
            }
        }
        let bb = |t: &FillTri| {
            let xs = [t.a[0], t.a[0] + t.e1[0], t.a[0] + t.e2[0]];
            let zs = [t.a[1], t.a[1] + t.e1[1], t.a[1] + t.e2[1]];
            [xs.iter().copied().fold(f64::INFINITY, f64::min), xs.iter().copied().fold(f64::NEG_INFINITY, f64::max), zs.iter().copied().fold(f64::INFINITY, f64::min), zs.iter().copied().fold(f64::NEG_INFINITY, f64::max)]
        };
        if tris.is_empty() {
            return FillIndex { walls, ..FillIndex::empty() };
        }
        let ext = tris.iter().map(bb).fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |e, b| [e[0].min(b[0]), e[1].max(b[1]), e[2].min(b[2]), e[3].max(b[3])]);
        let c = Self::CELL;
        let n = Self::SUB;
        let (x0, z0) = ((ext[0] / c).floor() * c, (ext[2] / c).floor() * c);
        let nx = ((ext[1] - x0) / c).floor() as usize + 1;
        let nz = ((ext[3] - z0) / c).floor() as usize + 1;
        // (the fine cells a plan box overlaps, as (block, cell in it))
        let (fx, fz) = (nx * n, nz * n);
        let f = c / n as f64;
        let cells = |b: [f64; 4]| {
            let (i0, i1) = (((b[0] - x0) / f).floor() as usize, (((b[1] - x0) / f).floor() as usize).min(fx - 1));
            let (k0, k1) = (((b[2] - z0) / f).floor() as usize, (((b[3] - z0) / f).floor() as usize).min(fz - 1));
            (k0..=k1).flat_map(move |k| (i0..=i1).map(move |i| ((k / n) * nx + i / n, (k % n) * n + i % n)))
        };
        let mut block = vec![u32::MAX; nx * nz];
        let mut nb = 0u32;
        for t in &tris {
            for (b, _) in cells(bb(t)) {
                if block[b] == u32::MAX {
                    block[b] = nb;
                    nb += 1;
                }
            }
        }
        let m = nb as usize * n * n;
        let mut count = vec![0u32; m + 1];
        for t in &tris {
            for (b, k) in cells(bb(t)) {
                count[block[b] as usize * n * n + k] += 1;
            }
        }
        let mut start = vec![0u32; m + 1];
        for k in 0..m {
            start[k + 1] = start[k] + count[k];
        }
        let mut fill = start.clone();
        let mut items = vec![0u32; start[m] as usize];
        for (j, t) in tris.iter().enumerate() {
            for (b, k) in cells(bb(t)) {
                let cl = block[b] as usize * n * n + k;
                items[fill[cl] as usize] = j as u32;
                fill[cl] += 1;
            }
        }
        FillIndex { walls, tris, x0, z0, nx, nz, block, start, items }
    }

    /// The highest backfill surface over (x, z), if any.
    #[inline]
    pub fn at(&self, x: f64, z: f64) -> Option<f64> {
        let n = Self::SUB;
        let (fx, fz) = ((x - self.x0) / Self::CELL * n as f64, (z - self.z0) / Self::CELL * n as f64);
        if !(fx >= 0.0 && fz >= 0.0 && fx < (self.nx * n) as f64 && fz < (self.nz * n) as f64) {
            return None;
        }
        let (i, k) = (fx as usize, fz as usize);
        let b = self.block[(k / n) * self.nx + i / n];
        if b == u32::MAX {
            return None;
        }
        let c = b as usize * n * n + (k % n) * n + i % n;
        let (a, e) = (self.start[c] as usize, self.start[c + 1] as usize);
        let mut best: Option<f64> = None;
        for &j in &self.items[a..e] {
            if let Some(y) = self.tris[j as usize].at(x, z) {
                best = Some(best.map_or(y, |b: f64| b.max(y)));
            }
        }
        best
    }

    /// Triangles felt, bytes the index takes (triangles and grid), and bytes the walls'
    /// strips take (`Backfill`, kept for the drawing).
    pub fn stats(&self) -> (usize, usize, usize) {
        let index = self.tris.capacity() * std::mem::size_of::<FillTri>() + 4 * (self.block.capacity() + self.start.capacity() + self.items.capacity());
        let walls = self.walls.capacity() * std::mem::size_of::<Option<Backfill>>() + self.walls.iter().flatten().map(Backfill::bytes).sum::<usize>();
        (self.tris.len(), index, walls)
    }
}
