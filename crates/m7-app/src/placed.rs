//! A landmark's part at its place: where it stands in a region's frame, and the obstacles a car hits
//! there
//! (docs/superpowers/specs/2026-12-28-overrides-design.md, "What the game does with it"). What
//! stands where is a place's file (`m7_scene::placed`), the part a model's (`landmark_models`).

use crate::landmark_models::{LandmarkPart, Solid};
use crate::layout::{Obstacle, ObstacleKind, Shape};
use m7_scene::placed::{Part, Seat};
use m7_scene::s2cell::xyz_of_latlon;
use m7_scene::s2frame::S2Frame;

/// Where a part stands in a region's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stand {
    /// Its zero: x and z in the frame, y above the sea [m].
    pub foot: [f64; 3],
    /// The turn about Y, as `Quat::from_rotation_y` has it, that takes the model's north, built
    /// along -Z, to where the part's heading points there [rad].
    pub turn: f64,
}

/// Half the piece of a meridian that shows where true north is [deg]: 11 m.
const STEP: f64 = 1e-4;

/// How far a side reaches to either side of its line [m], as a building's does (`Layout::road`).
const SIDE: f64 = 0.1;

impl Stand {
    /// A direction of the model, (east, up, north), in the frame.
    fn way(&self, [east, up, north]: [f64; 3]) -> [f64; 3] {
        let (sin, cos) = self.turn.sin_cos();
        let (x, z) = (east, -north);
        [x * cos + z * sin, up, -x * sin + z * cos]
    }

    /// The same seen from above: (east, north) of the model, (x, z) of the frame.
    pub(crate) fn seen(&self, p: [f64; 2]) -> [f64; 2] {
        let [x, _, z] = self.put([p[0], 0.0, p[1]]);
        [x, z]
    }

    /// A place about the part's foot, (east, up, north) of the model, in the frame.
    fn put(&self, p: [f64; 3]) -> [f64; 3] {
        let ([x, y, z], [fx, fy, fz]) = (self.way(p), self.foot);
        [fx + x, fy + y, fz + z]
    }
}

/// Where `part` stands. `ground`: the height of the game's ground at a place of the frame [m
/// above the sea].
pub(crate) fn stand(frame: &S2Frame, part: &Part, ground: &dyn Fn([f64; 2]) -> f64) -> Stand {
    let [lat, lon] = part.at;
    let of = |lat: f64| frame.local_of(xyz_of_latlon(lat, lon));
    let at = of(lat);
    // (True north there is no axis of the frame: it is read off the meridian.)
    let (south, north) = (of(lat - STEP), of(lat + STEP));
    let north = (north[0] - south[0]).atan2(south[1] - north[1]);
    let up = match part.seat {
        Seat::Ground => ground(at),
        Seat::Height(h) => h,
    };
    Stand {
        foot: [at[0], up, at[1]],
        turn: -(north + part.heading_deg.to_radians()),
    }
}

/// What is drawn of a part, in the frame, as `landmark_models::Drawn` has it: for the ground seen from far
/// (`world_bake::Carried`), and what the drawing near by (`landmarks_view`, which leaves the turn and the place to
/// the entity) is held to by the tests.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Surface {
    /// Three a triangle: x and z in the frame, y above the sea [m].
    pub corners: Vec<[f64; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colours: Vec<[f32; 4]>,
    pub double_sided: Vec<bool>,
}

/// The part's triangles in the frame. `far`: those of its lighter version, where it has one.
pub(crate) fn triangles(part: &LandmarkPart, at: &Stand, far: bool) -> Surface {
    let drawn = part.drawn(far);
    let corners = drawn.corners.iter().map(|p| at.put(p.map(f64::from)));
    let way = |n: &[f32; 3]| at.way(n.map(f64::from)).map(|v| v as f32);
    Surface {
        corners: corners.collect(),
        normals: drawn.normals.iter().map(way).collect(),
        colours: drawn.colours.clone(),
        double_sided: drawn.double_sided.clone(),
    }
}

/// Two corners less than this apart are one [m]: a model's file has them as `f32`.
const SAME: f64 = 0.001;

/// How far past a side is looked for what stands behind it [m].
const PAST: f64 = 0.01;

/// The heights at which the side `a` to `b` of the shape `i` is the outside of the part [m over its
/// zero]. A side inside another shape is no place a car can be: two stretches of a wall share the
/// one between them. But it is inside only as far up and down as that shape goes; under its foot and
/// over its top the side is still the wall's outside. (A thin shape is one line, and hides nothing.)
fn outside(solids: &[Solid], i: usize, a: [f64; 2], b: [f64; 2]) -> Vec<[f64; 2]> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let k = PAST / d[0].hypot(d[1]);
    let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
    let past = [mid[0] + k * d[1], mid[1] - k * d[0]];
    let behind = |(j, o): &(usize, &Solid)| {
        *j != i && o.holds(a, SAME) && o.holds(b, SAME) && o.holds(past, 0.0) && !thin(o)
    };
    less(&solids[i], solids.iter().enumerate().filter(behind))
}

/// The heights of a shape that none of `others` has.
fn less<'a>(s: &Solid, others: impl Iterator<Item = (usize, &'a Solid)>) -> Vec<[f64; 2]> {
    let mut left = vec![[s.foot, s.top]];
    for (_, o) in others {
        let parts = |[lo, hi]: [f64; 2]| [[lo, hi.min(o.foot)], [lo.max(o.top), hi]];
        left = left.into_iter().flat_map(parts).collect();
        left.retain(|[lo, hi]| hi - lo > SAME);
    }
    left
}

/// The thickness up to which a shape is one line along its middle and not a side a face [m]. (Our choice: under
/// 0.2 m, two lines' reach, four lines round a post would be hit up to three times as wide as it is drawn. At
/// 0.4 m the faces are still where they are drawn, and what is lost is the corners, rounded by 0.08 m at the most;
/// a side a face lies 0.1 m proud. And small things stand in numbers: with four lines a stool, a car among eight
/// tables of four stools cost a step of the physics 372 us for 18, on 29 December 2026.)
const THIN: f64 = 0.4;

fn thin(s: &Solid) -> bool {
    s.middle().0 <= THIN + SAME
}

/// What is hit of a thin shape: a line along its middle, or a point (its two ends one), with how far
/// it reaches and its heights.
type Bar = ([f64; 2], [f64; 2], f64, [f64; 2]);

/// The line along the middle of the thin shape `i`; it reaches half its thickness, as
/// the game takes a wall, and a shelter's post as a point (`Layout::road`). An end is drawn in by as
/// much, so that the shape is no longer than drawn either; but where another shape goes on from it
/// at the same height the line runs to the joint, or a car that scrapes along the wall would catch
/// on the ends.
///
/// There `contact` takes the line's end for none, at any height. Where the shape stands higher or
/// deeper than what goes on from it its end is open, and has a point of its own, which is always hit:
/// else a car over a low stretch would meet nothing at the tall one's end.
fn along(solids: &[Solid], i: usize) -> Vec<Bar> {
    let s = &solids[i];
    let (thick, [a, b]) = s.middle();
    let r = 0.5 * thick;
    let long = (b[0] - a[0]).hypot(b[1] - a[1]);
    let u = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
    let end = |p: [f64; 2], way: f64| -> ([f64; 2], Vec<Bar>) {
        let at = |s: f64| [p[0] + s * way * u[0], p[1] + s * way * u[1]];
        let on = |(j, o): &(usize, &Solid)| {
            *j != i && o.holds(at(PAST), 0.0) && o.foot < s.top - SAME && s.foot < o.top - SAME
        };
        let mut on = solids.iter().enumerate().filter(on).peekable();
        if on.peek().is_none() {
            return (at(-r), Vec::new());
        }
        let open = less(s, on).into_iter();
        (p, open.map(|y| (at(-r), at(-r), r, y)).collect())
    };
    let ((a, first), (b, last)) = (end(a, -1.0), end(b, 1.0));
    let mut line = (a, b, r, [s.foot, s.top]);
    if (b[0] - a[0]).hypot(b[1] - a[1]) < SAME {
        let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
        (line.0, line.1) = (mid, mid);
    }
    [vec![line], first, last].concat()
}

/// What a car hits of it: the sides of its shapes that are the part's outside (`outside`), as a
/// building's sides are taken, so 0.1 m proud of what is drawn; a shape no thicker than 0.4 m as one
/// line of its own thickness (`along`). Heights are from the shape's foot there to its top.
///
/// Those that lie under the ground where the part stands are dropped there (`over_ground`).
pub(crate) fn obstacles(part: &LandmarkPart, at: &Stand) -> Vec<Obstacle> {
    let solids = &part.solids;
    let mut out = Vec::new();
    let mut line = |a: [f64; 2], b: [f64; 2], r: f64, y: [f64; 2]| {
        let y = y.map(|h| at.foot[1] + h);
        let (a, b) = (at.seen(a), at.seen(b));
        let (shape, kind) = (Shape::Segment { a, b, r, y }, ObstacleKind::Wall);
        out.push(Obstacle { shape, kind });
    };
    for (i, s) in solids.iter().enumerate() {
        if thin(s) {
            for (a, b, r, y) in along(solids, i) {
                line(a, b, r, y);
            }
            continue;
        }
        for (k, &a) in s.outline.iter().enumerate() {
            let b = s.outline[(k + 1) % s.outline.len()];
            for y in outside(solids, i, a, b) {
                line(a, b, SIDE, y);
            }
        }
    }
    out
}

/// How far to either side of a piece, and in what steps along it, the ground is looked at [m]. (Our choice:
/// more than a side reaches, less than the ground's own 2 m nodes.)
const BESIDE: f64 = 0.5;

/// The obstacles without the pieces that lie wholly under the ground: a wall's foot reaches 2 m and more
/// under it, and what one stretch stands deeper than the next is a piece of its own there. `ground`: its
/// height at a place of the frame [m above the sea], where that is known. A piece whose ground is not known
/// all along stays: it is better hit than driven through.
pub(crate) fn over_ground(
    hit: Vec<Obstacle>,
    ground: &dyn Fn([f64; 2]) -> Option<f64>,
) -> Vec<Obstacle> {
    let lowest = |a: [f64; 2], b: [f64; 2]| {
        let long = (b[0] - a[0]).hypot(b[1] - a[1]);
        let n = (long / BESIDE).ceil().max(1.0) as usize;
        let along = (0..=n).map(|k| k as f64 / n as f64);
        let along = along.map(|t| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
        let round = |p: [f64; 2]| {
            [
                [0.0, 0.0],
                [BESIDE, 0.0],
                [-BESIDE, 0.0],
                [0.0, BESIDE],
                [0.0, -BESIDE],
            ]
            .map(|d| ground([p[0] + d[0], p[1] + d[1]]).unwrap_or(f64::NEG_INFINITY))
        };
        along.flat_map(round).fold(f64::INFINITY, f64::min)
    };
    let shows = |o: &Obstacle| match o.shape {
        Shape::Segment { a, b, y, .. } => y[1] > lowest(a, b),
        _ => true,
    };
    hit.into_iter().filter(shows).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::landmark_models::{
        tests::{castle, masonry},
        Drawn,
    };
    use m7_scene::placed::Shown;
    use m7_scene::s2cell::Cell;

    /// The long wall's foot, by the file of the castle's place.
    const WALL: [f64; 2] = [45.922108, 10.887968];

    /// The frame of the region that holds Arco. (No brick is read.)
    fn frame() -> S2Frame {
        let brick = Cell::of_latlon(WALL[0], WALL[1], 11);
        assert_eq!(brick.parent(5).token(), "4784");
        m7_open_format::frame_of(brick)
    }

    fn part(at: [f64; 2], heading_deg: f64, seat: Seat) -> Part {
        Part {
            node: "a".into(),
            at,
            heading_deg,
            seat,
            shown: Shown::Near,
        }
    }

    pub(crate) fn of_castle(name: &str) -> LandmarkPart {
        let mut parts = castle().parts.into_iter();
        parts.find(|p| p.name == name).unwrap()
    }

    /// How far `p` is from a segment, both seen from above.
    fn off(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
        let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
        let s = (q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]);
        let s = s.clamp(0.0, 1.0);
        (q[0] - s * d[0]).hypot(q[1] - s * d[1])
    }

    #[test]
    fn grid_north_lies_0_415_degrees_east_of_the_frames_minus_z_at_arco() {
        // (The model is built on the grid of UTM 32N, whose north the heading of 1.36 is.)
        let s = stand(&frame(), &part(WALL, 1.36, Seat::Ground), &|_| 0.0);
        let north = Stand {
            foot: [0.0; 3],
            ..s
        }
        .put([0.0, 0.0, 1.0]);
        let east = north[0].atan2(-north[2]).to_degrees();
        assert!((east - 0.415).abs() <= 0.01, "{east}");
        // As Bevy turns it.
        let q = bevy::math::DQuat::from_rotation_y(s.turn) * bevy::math::DVec3::NEG_Z;
        assert!((q - bevy::math::DVec3::from(north)).length() < 1e-12);
    }

    #[test]
    fn the_long_walls_far_end_lands_where_it_was_surveyed() {
        let f = frame();
        let s = stand(&f, &part(WALL, 1.36, Seat::Ground), &|_| 0.0);
        let Surface { corners, .. } = triangles(&of_castle("long_wall"), &s, false);
        let away = |p: &[f64; 3]| (p[0] - s.foot[0]).hypot(p[2] - s.foot[2]);
        // The wall is straight, 76.4 m from its foot to the middle of its far end.
        let end: Vec<_> = corners.iter().filter(|p| away(p) > 76.39).collect();
        let range = |k: usize| {
            let v = end.iter().map(|p| p[k]);
            let (lo, hi) = (
                v.clone().fold(f64::NAN, f64::min),
                v.fold(f64::NAN, f64::max),
            );
            assert!(hi - lo < 0.81, "{lo} to {hi}: not one end");
            0.5 * (lo + hi)
        };
        let got = [range(0), range(2)];
        // E 646438.869, N 5087188.012 by the lidar, through `survey/lidar.py`.
        let want = f.local_of(xyz_of_latlon(45.9226540, 10.8885663));
        let off = (got[0] - want[0]).hypot(got[1] - want[1]);
        println!("the long wall's far end: {off} m off");
        assert!(off <= 0.02, "{off} m off");
    }

    #[test]
    fn a_part_on_the_ground_takes_its_height_and_one_at_a_height_its_own() {
        let f = frame();
        let at = f.local_of(xyz_of_latlon(WALL[0], WALL[1]));
        // (ground that tells whether it was asked at the part's place)
        let ground = |p: [f64; 2]| 242.0 + (p[0] - at[0]) + (p[1] - at[1]);
        let s = stand(&f, &part(WALL, 90.0, Seat::Ground), &ground);
        assert_eq!(s.foot, [at[0], 242.0, at[1]]);
        let s = stand(&f, &part(WALL, 90.0, Seat::Height(431.5)), &ground);
        assert_eq!(s.foot, [at[0], 431.5, at[1]]);
        let Surface { corners, .. } = triangles(&hut(), &s, false);
        let low = corners.iter().map(|p| p[1]).fold(f64::NAN, f64::min);
        assert_eq!(low, 431.5);
    }

    /// A part of one triangle that looks up, and a shape of 2 m east by 4 m north with its
    /// south-west corner at the foot, from half a metre under it to 3 m over it.
    fn hut() -> LandmarkPart {
        LandmarkPart {
            name: "a".into(),
            near: Drawn {
                corners: vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 0.0, 4.0]],
                colours: vec![[0.5, 0.25, 0.125, 1.0]; 3],
                // (up, east, and half way between south and up)
                normals: vec![[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.6, -0.8]],
                double_sided: vec![true],
            },
            lighter: None,
            solids: vec![Solid {
                outline: vec![[0.0, 0.0], [2.0, 0.0], [2.0, 4.0], [0.0, 4.0]],
                foot: -0.5,
                top: 3.0,
            }],
        }
    }

    #[test]
    fn a_shapes_sides_are_its_obstacles() {
        // Turned by 90 degrees to the east: the model's north lies along +X, its east along +Z.
        let turn = -std::f64::consts::FRAC_PI_2;
        let at = Stand {
            foot: [10.0, 250.0, 20.0],
            turn,
        };
        let want = [[10.0, 20.0], [10.0, 22.0], [14.0, 22.0], [14.0, 20.0]];
        let same = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-9;
        let hit = obstacles(&hut(), &at);
        assert_eq!(hit.len(), 4);
        for (i, o) in hit.iter().enumerate() {
            assert_eq!(o.kind, ObstacleKind::Wall);
            let Shape::Segment { a, b, r, y } = o.shape else {
                panic!("{o:?}")
            };
            assert!(same(a, want[i]) && same(b, want[(i + 1) % 4]), "{o:?}");
            assert_eq!((r, y), (0.1, [249.5, 253.0]));
        }
        // The triangle goes the same way, keeps its colours and still looks up.
        let drawn = triangles(&hut(), &at, false);
        assert_eq!(drawn.colours, hut().near.colours);
        assert_eq!(drawn.double_sided, [true]);
        // Its normals turn with it: up stays up, east is +Z now and south -X.
        let ways = [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [-0.8, 0.6, 0.0]];
        assert_eq!(drawn.normals.len(), 3);
        for (n, w) in drawn.normals.iter().zip(ways) {
            assert!((0..3).all(|k| (n[k] - w[k]).abs() < 1e-6), "{n:?}, {w:?}");
        }
        let p = drawn.corners;
        for (p, q) in p.iter().zip([want[0], want[1], want[2]]) {
            assert!(same([p[0], p[2]], q) && p[1] == 250.0, "{p:?}");
        }
        let [u, v] = [1, 2].map(|i| [p[i][0] - p[0][0], p[i][2] - p[0][2]]);
        assert!(u[1] * v[0] - u[0] * v[1] > 0.0, "it looks down");
    }

    /// A part of shapes alone: each its outline, its foot and its top.
    pub(crate) fn of_shapes(shapes: &[(&[[f64; 2]], f64, f64)]) -> LandmarkPart {
        let solid = |&(outline, foot, top): &(&[[f64; 2]], f64, f64)| Solid {
            outline: outline.to_vec(),
            foot,
            top,
        };
        LandmarkPart {
            solids: shapes.iter().map(solid).collect(),
            ..hut()
        }
    }

    /// A rectangle's outline.
    pub(crate) fn block([e0, e1]: [f64; 2], [n0, n1]: [f64; 2]) -> [[f64; 2]; 4] {
        [[e0, n0], [e1, n0], [e1, n1], [e0, n1]]
    }

    /// Where the frame's x is east and its -z north, and the foot at zero.
    pub(crate) const HERE: Stand = Stand {
        foot: [0.0; 3],
        turn: 0.0,
    };

    /// The part's lines about its foot: their ends (east, north), their reach and their heights.
    type Line = ([f64; 2], [f64; 2], f64, [f64; 2]);
    fn lines(part: &LandmarkPart) -> Vec<Line> {
        let line = |o: Obstacle| match o.shape {
            Shape::Segment { a, b, r, y } => ([a[0], -a[1]], [b[0], -b[1]], r, y),
            _ => panic!("{o:?}"),
        };
        obstacles(part, &HERE).into_iter().map(line).collect()
    }

    /// Whether two places are one, to the tenth of a millimetre.
    fn one(p: [f64; 2], q: [f64; 2]) -> bool {
        (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-4
    }

    /// The heights at which there is a line from `a` to `b`, or from `b` to `a`.
    fn heights(of: &[Line], a: [f64; 2], b: [f64; 2]) -> Vec<[f64; 2]> {
        let is = |l: &&Line| one(l.0, a) && one(l.1, b) || one(l.0, b) && one(l.1, a);
        let mut y: Vec<_> = of.iter().filter(is).map(|l| l.3).collect();
        y.sort_by(|p, q| p[0].total_cmp(&q[0]));
        y
    }

    #[test]
    fn a_side_two_shapes_share_is_no_obstacle() {
        // Two stretches of a wall 1 m thick, end to end.
        let (west, east) = (block([0.0, 3.0], [0.0, 1.0]), block([3.0, 7.0], [0.0, 1.0]));
        let hit = lines(&of_shapes(&[(&west, 0.0, 4.0), (&east, 0.0, 4.0)]));
        let joint = ([3.0, 0.0], [3.0, 1.0]);
        assert_eq!(heights(&hit, joint.0, joint.1), [[0.0; 2]; 0]);
        assert_eq!(hit.len(), 6);
        assert!(hit.iter().all(|l| l.2 == 0.1 && l.3 == [0.0, 4.0]));
    }

    #[test]
    fn where_one_stretch_stands_higher_or_deeper_its_side_stays() {
        let (west, east) = (block([0.0, 3.0], [0.0, 1.0]), block([3.0, 7.0], [0.0, 1.0]));
        let joint = ([3.0, 0.0], [3.0, 1.0]);
        for (w, e, left) in [
            // (each reaches past the other at one end; the one past the other at both; neither)
            ([-1.0, 3.0], [0.0, 5.0], vec![[-1.0, 0.0], [3.0, 5.0]]),
            ([-1.0, 5.0], [0.0, 3.0], vec![[-1.0, 0.0], [3.0, 5.0]]),
            ([0.0, 2.0], [3.0, 5.0], vec![[0.0, 2.0], [3.0, 5.0]]),
        ] {
            let hit = lines(&of_shapes(&[(&west, w[0], w[1]), (&east, e[0], e[1])]));
            assert_eq!(heights(&hit, joint.0, joint.1), left, "{w:?}, {e:?}");
            assert_eq!(hit.len(), 6 + left.len());
        }
    }

    #[test]
    fn a_side_inside_another_shape_is_no_obstacle_and_one_in_its_face_is() {
        // A buttress built 0.5 m into a wall that runs west to east: its north side is in it.
        let wall = block([0.0, 9.0], [0.0, 1.0]);
        let buttress = block([4.0, 5.0], [-2.0, 0.5]);
        let hit = lines(&of_shapes(&[(&wall, 0.0, 4.0), (&buttress, 0.0, 6.0)]));
        assert_eq!(heights(&hit, [4.0, 0.5], [5.0, 0.5]), [[4.0, 6.0]]);
        assert_eq!(hit.len(), 8);
        // A shape laid over the wall's west end: its sides in the wall's own faces are still outside.
        let end = block([0.0, 2.0], [0.0, 1.0]);
        let hit = lines(&of_shapes(&[(&wall, 0.0, 4.0), (&end, 0.0, 4.0)]));
        assert_eq!(heights(&hit, [0.0, 0.0], [2.0, 0.0]), [[0.0, 4.0]]);
        assert_eq!(heights(&hit, [2.0, 0.0], [2.0, 1.0]), [[0.0; 2]; 0]);
        // Two shapes that are one and the same hide nothing of each other.
        let hit = lines(&of_shapes(&[(&wall, 0.0, 4.0), (&wall, 0.0, 4.0)]));
        assert_eq!(hit.len(), 8);
    }

    #[test]
    fn a_thin_shape_is_hit_as_wide_as_it_is_drawn() {
        let post = block([1.0, 1.1], [2.0, 2.1]);
        let [(a, b, r, y)] = lines(&of_shapes(&[(&post, 0.0, 3.0)]))[..] else {
            panic!("not one line")
        };
        // (one place, as the contact takes a post)
        assert!(a == b && one(a, [1.05, 2.05]) && (r - 0.05).abs() < 1e-9);
        assert_eq!(y, [0.0, 3.0]);
        // A plate, whichever way it stands, is no longer than drawn either.
        for (plate, ends) in [
            (block([0.0, 2.0], [0.0, 0.1]), [[0.05, 0.05], [1.95, 0.05]]),
            (block([0.0, 0.2], [0.0, 2.0]), [[0.1, 0.1], [0.1, 1.9]]),
        ] {
            let hit = lines(&of_shapes(&[(&plate, 0.0, 3.0)]));
            assert_eq!(heights(&hit, ends[0], ends[1]), [[0.0, 3.0]], "{hit:?}");
            assert!(hit.len() == 1 && (hit[0].2 - ends[0][0]).abs() < 1e-9);
        }
        // A stool is a post too, as thick as it is; a pier of 45 cm has its four sides.
        let stool = block([0.0, 0.34], [0.0, 0.34]);
        let [(a, b, r, _)] = lines(&of_shapes(&[(&stool, 0.0, 0.45)]))[..] else {
            panic!("not one post")
        };
        assert!(a == b && one(a, [0.17, 0.17]) && (r - 0.17).abs() < 1e-9);
        // The thickest that is one line: its faces are where they are drawn, its corners rounded by 8 cm.
        let bench = block([0.0, 2.0], [0.0, 0.4]);
        let [(a, b, r, _)] = lines(&of_shapes(&[(&bench, 0.0, 0.5)]))[..] else {
            panic!("not one line")
        };
        let out = |p: [f64; 2]| off(p, a, b) - r;
        for p in [[0.3, 0.0], [1.0, 0.0], [1.7, 0.4], [0.0, 0.2], [2.0, 0.2]] {
            assert!(out(p).abs() < 1e-9, "{p:?} is {} m off", out(p));
        }
        for p in [[0.0, 0.0], [2.0, 0.0], [2.0, 0.4], [0.0, 0.4]] {
            assert!((0.0..0.083).contains(&out(p)), "{p:?} is {} m off", out(p));
        }
        let pier = block([0.0, 0.45], [0.0, 0.45]);
        assert_eq!(lines(&of_shapes(&[(&pier, 0.0, 3.0)])).len(), 4);
    }

    /// A thin wall of three stretches, with a bend of 20 degrees: the lines meet, as a car that scrapes
    /// along them must not catch on an end. (`contact` takes ends less than 5 cm apart for one.)
    #[test]
    fn a_thin_walls_stretches_meet() {
        let (sin, cos) = 20f64.to_radians().sin_cos();
        // Half its thickness, and how far the corners of the bend lie along either stretch.
        let (h, t) = (0.05, 0.05 * 10f64.to_radians().tan());
        let (left, right) = ([4.0 - t, h], [4.0 + t, -h]);
        let end = |side: f64| [4.0 + 2.0 * cos - side * h * sin, 2.0 * sin + side * h * cos];
        let first = block([0.0, 2.0], [-h, h]);
        let second = [[2.0, -h], right, left, [2.0, h]];
        let third = [right, end(-1.0), end(1.0), left];
        let part = of_shapes(&[(&first, 0.0, 1.0), (&second, 0.5, 2.0), (&third, 0.0, 1.0)]);
        let mut hit = lines(&part);
        // (what one stands over or under the next is hit at the joint: the test after this one)
        hit.retain(|l| l.0 != l.1);
        assert_eq!(hit.len(), 3);
        let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 0.025;
        // (a line may run either way)
        let ends = |l: &Line, p: [f64; 2]| near(l.0, p) || near(l.1, p);
        for (l, joint) in [
            (0, [2.0, 0.0]),
            (1, [2.0, 0.0]),
            (1, [4.0, 0.0]),
            (2, [4.0, 0.0]),
        ] {
            assert!(ends(&hit[l], joint), "{joint:?}: {:?}", hit[l]);
        }
        let own = |l: &Line, p: [f64; 2]| one(l.0, p) || one(l.1, p);
        assert!(own(&hit[0], [h, 0.0]), "its own end is as drawn");
        // One over the other is no wall that goes on.
        let over = of_shapes(&[(&first, 0.0, 1.0), (&second, 1.0, 2.0)]);
        assert!(own(&lines(&over)[0], [2.0 - h, 0.0]));
    }

    /// Where a thin stretch stands higher or deeper than the one it meets, its end is open there: a car
    /// over the low one would meet nothing, as `contact` takes no end of a line that goes on straight.
    #[test]
    fn a_thin_walls_open_end_is_hit() {
        let h = 0.05;
        let (west, east) = (block([0.0, 3.0], [-h, h]), block([3.0, 7.0], [-h, h]));
        let posts = |w: [f64; 2], e: [f64; 2]| -> Vec<(f64, f64, [f64; 2])> {
            let hit = lines(&of_shapes(&[(&west, w[0], w[1]), (&east, e[0], e[1])]));
            assert_eq!(hit.iter().filter(|l| l.0 != l.1).count(), 2, "{hit:?}");
            let posts = hit.iter().filter(|l| l.0 == l.1);
            posts.map(|l| (l.0[0], l.2, l.3)).collect()
        };
        assert_eq!(posts([0.0, 1.0], [0.0, 1.0]), []);
        let is = |got: Vec<(f64, f64, [f64; 2])>, want: &[(f64, [f64; 2])]| {
            assert_eq!(got.len(), want.len(), "{got:?}");
            for (g, w) in got.iter().zip(want) {
                // (as far from the joint as it reaches, so it is no longer than drawn)
                assert!((g.0 - w.0).abs() < 1e-9 && (g.1 - h).abs() < 1e-9, "{g:?}");
                assert_eq!(g.2, w.1);
            }
        };
        is(posts([0.0, 1.0], [0.0, 3.0]), &[(3.0 + h, [1.0, 3.0])]);
        is(posts([0.0, 3.0], [0.0, 1.0]), &[(3.0 - h, [1.0, 3.0])]);
        is(
            posts([1.0, 2.0], [0.0, 3.0]),
            &[(3.0 + h, [0.0, 1.0]), (3.0 + h, [2.0, 3.0])],
        );
        // (two that go on from it cover together what neither does alone)
        let upper = block([3.0, 7.0], [-h, h]);
        let hit = lines(&of_shapes(&[
            (&west, 0.0, 3.0),
            (&east, 0.0, 1.5),
            (&upper, 1.5, 3.0),
        ]));
        assert!(hit.iter().all(|l| l.0 != l.1), "{hit:?}");
    }

    #[test]
    fn pieces_under_the_ground_are_dropped() {
        // Two stretches of a wall, the west one deeper and the east one higher: their shared side has a piece
        // under the west one's joint and one over it. The ground falls to the east, 1 m in 10.
        let (west, east) = (block([0.0, 3.0], [0.0, 1.0]), block([3.0, 7.0], [0.0, 1.0]));
        let wall = of_shapes(&[(&west, -2.0, 3.0), (&east, -1.0, 5.0)]);
        let hit = obstacles(&wall, &HERE);
        let joint = |hit: &[Obstacle]| {
            let of = |o: &Obstacle| match o.shape {
                Shape::Segment { a, b, y, .. } => (a[0] == 3.0 && b[0] == 3.0).then_some(y),
                _ => None,
            };
            hit.iter().filter_map(of).collect::<Vec<_>>()
        };
        assert_eq!(joint(&hit), [[-2.0, -1.0], [3.0, 5.0]]);
        let left = over_ground(hit.clone(), &|p| Some(-0.1 * p[0]));
        assert_eq!(joint(&left), [[3.0, 5.0]]);
        assert_eq!(left.len(), hit.len() - 1);
        // Where the ground is lower beside it than that piece's top, the piece shows and stays.
        let left = over_ground(hit.clone(), &|p| Some(if p[1] < -0.7 { -1.2 } else { 0.0 }));
        assert_eq!(left.len(), hit.len());
        // So does one whose ground is not known all along: better hit than driven through.
        let left = over_ground(hit.clone(), &|p| (p[0] < 3.2).then_some(9.0));
        assert_eq!(joint(&left), [[-2.0, -1.0], [3.0, 5.0]]);
    }

    /// Just outside each side of each of the castle's shapes, at every height it has, a car is in
    /// the reach of an obstacle, or it would have to be inside another shape already.
    #[test]
    fn the_castles_obstacles_leave_no_way_in() {
        let mut count = Vec::new();
        for name in ["keep", "summit_tower", "ring_wall", "long_wall", "palace"] {
            let part = of_castle(name);
            let hit = lines(&part);
            let sides: usize = part.solids.iter().map(|s| s.outline.len()).sum();
            println!("{name}: {} obstacles, {sides} sides", hit.len());
            assert!(hit.iter().all(|l| l.2 == SIDE), "{name}: a thin shape");
            count.push((name, hit.len()));
            let mut levels: Vec<f64> = part.solids.iter().flat_map(|s| [s.foot, s.top]).collect();
            levels.sort_by(f64::total_cmp);
            let levels = levels.windows(2).filter(|w| w[1] - w[0] > 0.002);
            let levels: Vec<f64> = levels.map(|w| 0.5 * (w[0] + w[1])).collect();
            for s in &part.solids {
                for (i, a) in s.outline.iter().enumerate() {
                    let b = s.outline[(i + 1) % s.outline.len()];
                    let d = [b[0] - a[0], b[1] - a[1]];
                    let long = d[0].hypot(d[1]);
                    let steps = (long / 0.25).ceil();
                    for k in 0..=steps as usize {
                        let k = k as f64 / steps;
                        let out = [d[1] * 0.05 / long, -d[0] * 0.05 / long];
                        let p = [a[0] + k * d[0] + out[0], a[1] + k * d[1] + out[1]];
                        for &h in levels.iter().filter(|h| (s.foot..=s.top).contains(*h)) {
                            let at = |y: [f64; 2]| (y[0]..=y[1]).contains(&h);
                            let inside = |o: &Solid| at([o.foot, o.top]) && o.outside(p) == 0.0;
                            let hit = hit.iter().any(|l| at(l.3) && off(p, l.0, l.1) <= l.2);
                            assert!(
                                hit || part.solids.iter().any(inside),
                                "{name}: a way in at {p:?}, {h} m up"
                            );
                        }
                    }
                }
            }
        }
        // (209 of the shapes' 244 sides: most stretches of a wall differ from the next in foot and in
        // top, and what stands past the other is left, a piece of the one side and one of the other.)
        let want = [
            ("keep", 20),
            ("summit_tower", 29),
            ("ring_wall", 72),
            ("long_wall", 47),
            ("palace", 41),
        ];
        assert_eq!(count, want);
    }

    #[test]
    fn from_far_the_lighter_version_stands_in_the_same_place() {
        let at = Stand {
            foot: [10.0, 250.0, 20.0],
            turn: 0.3,
        };
        // A part without one is drawn as from near.
        let near = triangles(&hut(), &at, false);
        assert_eq!(triangles(&hut(), &at, true), near);
        let mut two = hut();
        two.lighter = Some(Drawn {
            corners: vec![[0.0, 1.0, 0.0]; 3],
            colours: vec![[0.1, 0.2, 0.3, 1.0]; 3],
            normals: vec![[0.0, 1.0, 0.0]; 3],
            double_sided: vec![false],
        });
        let want = Surface {
            corners: vec![[10.0, 251.0, 20.0]; 3],
            normals: vec![[0.0, 1.0, 0.0]; 3],
            colours: vec![[0.1, 0.2, 0.3, 1.0]; 3],
            double_sided: vec![false],
        };
        assert_eq!(triangles(&two, &at, true), want);
        assert_eq!(triangles(&two, &at, false), near);
        assert_eq!(obstacles(&two, &at).len(), 4);
    }

    #[test]
    fn the_castles_obstacles_close_its_walls() {
        let s = stand(&frame(), &part(WALL, 1.36, Seat::Ground), &|_| 283.8);
        for name in ["ring_wall", "keep", "summit_tower", "long_wall", "palace"] {
            let part = of_castle(name);
            let hit = obstacles(&part, &s);
            for p in masonry(name) {
                let [x, y, z] = s.put(p);
                let near = hit.iter().any(|o| match o.shape {
                    Shape::Segment { a, b, y: h, .. } => {
                        off([x, z], a, b) <= 0.4 && (h[0] - 0.001..=h[1] + 0.001).contains(&y)
                    }
                    _ => false,
                });
                let inside = part.solids.iter().any(|s| s.outside([p[0], p[2]]) == 0.0);
                assert!(near || inside, "{name}: a car comes through at {p:?}");
            }
        }
    }
}
