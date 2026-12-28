//! Line of sight: whether the ground hides a place from a view's eye. With the distance it is
//! what a view's rules for detail and shadows go by.
//!
//! Only the ground hides (a hill, a cutting's side), never a building or a tree. The answer
//! errs towards seen: a place is hidden when the ground stands `CLEAR` or more over every
//! line from the eye to the top of the place. The ground is the scene's height grid, opened
//! where a road runs lower through it (`Openings`: tunnels and cuttings).

use bevy::platform::collections::HashMap;
use m7_scene::format::StructKind;
use m7_scene::SceneTerrain;

/// The ground must stand this far over a line of sight to cut it [m]: more than the drawn
/// ground may lie under the heights read here (1.5 m, `road_view::LOW_BOUND`). A choice.
const CLEAR: f64 = 2.0;
/// The lines of sight end this far apart over a place, and at least 3 by 3 of them [m].
/// A gap between hills narrower than this at the place may be missed. A choice.
const APART: f64 = 32.0;
/// The ground is read this far apart along a line [m]: two cells of a scene's height grid
/// (8 m). A crest between two readings may be missed, which errs towards seen.
const ALONG: f64 = 16.0;

/// The openings are kept on cells of this size, that of a scene's height grid [m].
const CELL: f64 = 8.0;
/// From an eye this near a tunnel's mouth nothing is hidden: the country at the far end shows
/// through the bore, between the lines of sight [m]. An assumed figure: a bore 9 m wide is
/// then 3 degrees of the picture.
const MOUTH: f64 = 150.0;

/// Where a road runs lower than the height grid says the ground is.
#[derive(Default)]
pub struct Openings {
    /// The road's height by cell; minus infinity in a tunnel's bore.
    low: HashMap<(i32, i32), f32>,
    /// The bores: the box [x0, x1, z0, z1] round each, and its boxes a few metres long.
    bores: Vec<([f64; 4], Vec<[f64; 4]>)>,
    mouths: Vec<[f64; 2]>,
}

impl Openings {
    pub fn of(t: &SceneTerrain) -> Openings {
        const STEP: f64 = 4.0;
        let cell = |p: [f64; 2]| ((p[0] / CELL).floor() as i32, (p[1] / CELL).floor() as i32);
        let mut o = Openings::default();
        for road in 0..t.road_count() {
            let (gaps, samples) = (t.gaps(road), t.samples(road));
            let [Some(first), Some(last)] = [samples.first(), samples.last()].map(|s| s.map(|s| s.s)) else { continue };
            // (the road's own height, without a junction's: enough for `CLEAR`)
            let point = |s: f64, d: f64| {
                let (seg, f) = t.seg_at(road, s);
                (t.point(road, seg, f, d), t.centre_y(road, seg, f))
            };
            let none = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
            let mut bores = vec![(none, Vec::new()); gaps.len()];
            for g in gaps.iter().filter(|g| g.kind == StructKind::Tunnel) {
                o.mouths.extend(g.s.map(|s| point(s, 0.0).0));
            }
            for i in 0..=((last - first) / STEP) as usize {
                let s = first + i as f64 * STEP;
                let bore = gaps.iter().position(|g| g.kind == StructKind::Tunnel && s > g.s[0] - STEP && s < g.s[1] + STEP);
                let half = bore.map_or([STEP; 2], |g| gaps[g].half);
                let mut b = none;
                for d in [-half[0], 0.0, half[1]] {
                    let (p, y) = point(s, d);
                    b = [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])];
                    let y = if bore.is_some() { f64::NEG_INFINITY } else { y };
                    // (a road a little under the grid is within `CLEAR`)
                    if y < t.grid().sample(p[0], p[1]) - 0.5 {
                        let low = o.low.entry(cell(p)).or_insert(f32::INFINITY);
                        *low = low.min(y as f32);
                    }
                }
                if let Some(g) = bore {
                    let (all, parts) = &mut bores[g];
                    let b = [b[0] - STEP, b[1] + STEP, b[2] - STEP, b[3] + STEP];
                    *all = [all[0].min(b[0]), all[1].max(b[1]), all[2].min(b[2]), all[3].max(b[3])];
                    parts.push(b);
                }
            }
            o.bores.extend(bores.into_iter().filter(|b| !b.1.is_empty()));
        }
        o
    }

    /// The grid's height `y` at (x, z), or the road's in an opening.
    pub fn ground(&self, x: f64, z: f64, y: f64) -> f64 {
        self.low.get(&((x / CELL).floor() as i32, (z / CELL).floor() as i32)).map_or(y, |l| y.min(*l as f64))
    }

    /// Whether some of the place over `area` is in a bore.
    pub fn bored(&self, area: [f64; 4]) -> bool {
        let meets = |b: &[f64; 4]| b[0] <= area[1] && b[1] >= area[0] && b[2] <= area[3] && b[3] >= area[2];
        self.bores.iter().any(|(all, parts)| meets(all) && parts.iter().any(meets))
    }

    /// Whether an eye at (x, z) is in a tunnel or by its mouth.
    pub fn at(&self, x: f64, z: f64) -> bool {
        self.mouths.iter().any(|m| (m[0] - x).hypot(m[1] - z) < MOUTH) || self.bored([x, x, z, z])
    }
}

/// Whether the ground (`y(x, z)`) hides all of the place over `area` [x0, x1, z0, z1] up to
/// the height `top` from `eye` (x, y, z). An eye under the ground (in a tunnel) is hidden
/// nothing.
pub fn hidden(y: impl Fn(f64, f64) -> f64, eye: [f64; 3], area: [f64; 4], top: f64) -> bool {
    let near = [eye[0].clamp(area[0], area[1]), eye[2].clamp(area[2], area[3])];
    if (near[0] - eye[0]).hypot(near[1] - eye[2]) < 2.0 * ALONG || y(eye[0], eye[2]) > eye[1] {
        return false;
    }
    let steps = |a: f64, b: f64| ((b - a) / APART).ceil().max(2.0) as usize;
    let (nx, nz) = (steps(area[0], area[1]), steps(area[2], area[3]));
    let cut = |to: [f64; 2]| {
        let (dx, dz) = (to[0] - eye[0], to[1] - eye[2]);
        let n = (dx.hypot(dz) / ALONG).ceil().max(1.0) as usize;
        (1..n).any(|i| {
            let f = i as f64 / n as f64;
            y(eye[0] + f * dx, eye[2] + f * dz) > eye[1] + f * (top - eye[1]) + CLEAR
        })
    };
    cut(near)
        && (0..=nx).all(|i| {
            (0..=nz).all(|k| {
                cut([
                    area[0] + (area[1] - area[0]) * i as f64 / nx as f64,
                    area[2] + (area[3] - area[2]) * k as f64 / nz as f64,
                ])
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 30 m ridge along z = 100 hides what lies low behind it, not what stands over it,
    /// not what lies before it, and nothing from an eye high enough or under the ground.
    #[test]
    fn a_ridge_hides_what_lies_behind_it() {
        let ridge = |_: f64, z: f64| (30.0 - (z - 100.0).abs()).max(0.0);
        let behind = [-64.0, 64.0, 200.0, 328.0];
        let eye = [0.0, 2.0, 0.0];
        assert!(hidden(ridge, eye, behind, 10.0));
        assert!(!hidden(ridge, eye, behind, 120.0), "a tower behind the ridge");
        assert!(!hidden(ridge, eye, [-64.0, 64.0, 40.0, 60.0], 1.0), "in front of it");
        assert!(!hidden(ridge, [0.0, 90.0, 0.0], behind, 10.0), "from above");
        assert!(!hidden(|x, z| ridge(x, z) + 5.0, eye, behind, 10.0), "from a tunnel");
        assert!(!hidden(|_, _| 0.0, eye, behind, 1.0), "over flat ground");
    }

    /// A tunnel on the way to its mouth, and the road through a cutting: from the road before
    /// them, no piece of either is hidden, on every road of the made-up places.
    #[test]
    fn a_tunnel_and_a_cutting_are_seen_into_from_before_them() {
        let (mut tunnels, mut pieces) = (0, 0);
        for (place, (_, t)) in [("town", crate::made::town()), ("country", crate::made::country())] {
            let open = Openings::of(t);
            let y = |x: f64, z: f64| open.ground(x, z, t.grid().sample(x, z));
            let mut faults = Vec::new();
            for r in 0..t.road_count() {
                let len = t.road_length(r);
                let brick = |s: f64| {
                    let (p, _, h) = t.road_point(r, s, 0.0);
                    ([p[0] - 32.0, p[0] + 32.0, p[1] - 32.0, p[1] + 32.0], h + 5.0)
                };
                for g in t.gaps(r).iter().filter(|g| g.kind == StructKind::Tunnel) {
                    tunnels += 1;
                    for (mouth, way) in [(g.s[0], 1.0), (g.s[1], -1.0)] {
                        for before in [40.0, 140.0, 250.0] {
                            let e = mouth - way * before;
                            if e < 0.0 || e > len {
                                continue;
                            }
                            let (p, _, h) = t.road_point(r, e, 0.0);
                            for k in 0..((g.s[1] - g.s[0]) / 32.0) as usize {
                                let (area, top) = brick(mouth + way * k as f64 * 32.0);
                                pieces += 1;
                                if !open.at(p[0], p[1]) && !open.bored(area) && hidden(y, [p[0], h + 1.2, p[1]], area, top) {
                                    faults.push(format!("tunnel of road {r} from s {e:.0}, {k}"));
                                }
                            }
                        }
                    }
                }
                // (a straight stretch of 100 m: the road at its end is in plain sight if the
                // road itself does not rise over the line to it)
                for i in 0..(len / 50.0) as usize {
                    let s = i as f64 * 50.0;
                    if s + 100.0 > len || t.gaps(r).iter().any(|g| g.s[0] < s + 100.0 && g.s[1] > s) {
                        continue;
                    }
                    let at = |d: f64| t.road_point(r, s + d, 0.0);
                    let ((a, _, ya), (b, _, yb)) = (at(0.0), at(100.0));
                    let clear = (1..10).all(|k| {
                        let (p, _, y) = at(10.0 * k as f64);
                        let f = k as f64 / 10.0;
                        let q = [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])];
                        (p[0] - q[0]).hypot(p[1] - q[1]) < 2.0 && y < ya + 1.2 + f * (yb - ya)
                    });
                    if clear {
                        pieces += 1;
                        let area = [b[0] - 4.0, b[0] + 4.0, b[1] - 4.0, b[1] + 4.0];
                        if hidden(y, [a[0], ya + 1.2, a[1]], area, yb + 1.0) {
                            faults.push(format!("road {r} at s {:.0} from 100 m before", s + 100.0));
                        }
                    }
                }
            }
            assert!(faults.is_empty(), "{place}: {} hidden: {:?}", faults.len(), &faults[..faults.len().min(12)]);
        }
        assert!(tunnels == 1 && pieces > 50, "{tunnels} tunnels, {pieces} pieces looked at");
    }

    /// A gap in the ridge wider than the lines are apart is seen through.
    #[test]
    fn a_place_seen_through_a_gap_is_not_hidden() {
        let gap = |x: f64, z: f64| if x.abs() < 30.0 { 0.0 } else { (30.0 - (z - 100.0).abs()).max(0.0) };
        assert!(!hidden(gap, [0.0, 2.0, 0.0], [-64.0, 64.0, 200.0, 328.0], 10.0));
    }
}
