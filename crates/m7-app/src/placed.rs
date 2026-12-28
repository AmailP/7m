//! A landmark's part at its place: where it stands in a region's frame, the triangles the game
//! draws of it there and the obstacles a car hits
//! (docs/superpowers/specs/2026-12-28-overrides-design.md, "What the game does with it"). What
//! stands where is a place's file (`m7_scene::placed`), the part a model's (`landmark_models`).

use crate::landmark_models::LandmarkPart;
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
    /// A place about the part's foot, (east, up, north) of the model, in the frame.
    fn put(&self, [east, up, north]: [f64; 3]) -> [f64; 3] {
        let (sin, cos) = self.turn.sin_cos();
        let (x, z) = (east, -north);
        let [fx, fy, fz] = self.foot;
        [fx + x * cos + z * sin, fy + up, fz - x * sin + z * cos]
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

/// The part's corners in the frame, three a triangle, with their colours (sRGB). `far`: those of
/// its lighter version, where it has one.
pub(crate) fn triangles(
    part: &LandmarkPart,
    at: &Stand,
    far: bool,
) -> (Vec<[f64; 3]>, Vec<[f32; 4]>) {
    let drawn = part.drawn(far);
    let corners = drawn.corners.iter().map(|p| at.put(p.map(f64::from)));
    (corners.collect(), drawn.colours.clone())
}

/// What a car hits of it: each side of each of its shapes, as a building's sides are taken, from
/// the shape's foot there to its top.
pub(crate) fn obstacles(part: &LandmarkPart, at: &Stand) -> Vec<Obstacle> {
    let mut out = Vec::new();
    for s in &part.solids {
        let seen = |p: &[f64; 2]| {
            let [x, _, z] = at.put([p[0], 0.0, p[1]]);
            [x, z]
        };
        for (i, a) in s.outline.iter().enumerate() {
            out.push(Obstacle {
                shape: Shape::Segment {
                    a: seen(a),
                    b: seen(&s.outline[(i + 1) % s.outline.len()]),
                    r: SIDE,
                    y: [s.foot, s.top].map(|h| at.foot[1] + h),
                },
                kind: ObstacleKind::Wall,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::landmark_models::{
        tests::{castle, masonry},
        Drawn, Solid,
    };
    use m7_scene::placed::Shown;
    use m7_scene::s2cell::Cell;

    /// The long wall's foot, by the draft of the castle's place.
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

    fn of_castle(name: &str) -> LandmarkPart {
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
        let (corners, _) = triangles(&of_castle("long_wall"), &s, false);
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
        assert!(off <= 0.05, "{off} m off");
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
        let (corners, _) = triangles(&hut(), &s, false);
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
        let (p, colours) = triangles(&hut(), &at, false);
        assert_eq!(colours, hut().near.colours);
        for (p, q) in p.iter().zip([want[0], want[1], want[2]]) {
            assert!(same([p[0], p[2]], q) && p[1] == 250.0, "{p:?}");
        }
        let [u, v] = [1, 2].map(|i| [p[i][0] - p[0][0], p[i][2] - p[0][2]]);
        assert!(u[1] * v[0] - u[0] * v[1] > 0.0, "it looks down");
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
        });
        let want = (vec![[10.0, 251.0, 20.0]; 3], vec![[0.1, 0.2, 0.3, 1.0]; 3]);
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
            assert_eq!(hit.len(), 4 * part.solids.len(), "{name}");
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
