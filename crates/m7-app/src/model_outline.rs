//! A car's contact outline, measured from its model file: the five boxes that the contact
//! model, the cones and the crush memory are built on (`contact::CarShape`: the body, then the
//! wheel corners), where the body's is cut in two, and the body's front lower edge. One rule for
//! every file. It knows node names and marks, never a car.
//!
//! The marks are the custom property `m7_contact` on a node:
//!
//! - `"body"`: its faces are of the contact body, as the node `body`'s are (and `body_2`'s);
//! - `"corner"`: it belongs to the wheel corner nearest to it (a wing that stands off the body);
//! - `"none"`: it does not count (a mirror, a number plate, a trim part).
//!
//! What has no mark and is not the body does not count: a cabin, the glass, an axle, the
//! figure's places. (One that is marked does: the mark decides.) A file without marks has an
//! outline: its body's and its wheels'.
//!
//! The same file gives the same figures on every machine. Its corners are f32 and are widened
//! to f64; from there on there are only sums, products, comparisons and the straight cut of a
//! triangle at a plane; and every figure is rounded to the millimetre before it is used, also
//! inside the rule (`mm`). What is left is the place and turn of a node, which `model_read::read`
//! has put together in f32: a corner of a node that is turned (or moved with its parent) and
//! lies within the last bits of a half millimetre could go either way.

use crate::cones::CONE_BASE;
use crate::contact::{CarShape, Cut, MAX_REACH};
use crate::model_contract::{without_count, WHEELS};
use crate::model_read::{ModelError, ModelFile, Node};
use serde_json::Value;

/// On a node: what it is to the contact outline, one of `MARKS`.
pub const CONTACT: &str = "m7_contact";
const MARKS: [&str; 3] = ["body", "none", "corner"];

/// On the root: the physics' chassis origin in the file's frame and axes [m].
pub const ORIGIN: &str = "m7_chassis_origin";

/// The tyre fitted on an axle, and the axle's track [m]. Its width is the section's, over the
/// sidewalls, not the tread's (`TyreParams::width`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tyre {
    pub radius: f64,
    pub width: f64,
    pub track: f64,
}

/// A figure rounded to the millimetre; a half goes away from zero, so left and right alike.
fn mm(x: f64) -> f64 {
    // (Whole millimetres over 1000: the f64 nearest to the decimal figure. And no -0.)
    (x * 1000.0).round() / 1000.0 + 0.0
}

/// A point in the chassis frame: ahead, up, right.
type P = [f64; 3];
type Tri = [P; 3];

/// A box along the axes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bounds {
    lo: P,
    hi: P,
}

impl Bounds {
    const NONE: Bounds = Bounds {
        lo: [f64::INFINITY; 3],
        hi: [f64::NEG_INFINITY; 3],
    };

    fn of(faces: &[Tri]) -> Bounds {
        let mut b = Bounds::NONE;
        for p in faces.iter().flatten() {
            b = b.and(Bounds { lo: *p, hi: *p });
        }
        b
    }

    fn and(self, o: Bounds) -> Bounds {
        Bounds {
            lo: [0, 1, 2].map(|k| self.lo[k].min(o.lo[k])),
            hi: [0, 1, 2].map(|k| self.hi[k].max(o.hi[k])),
        }
    }

    fn rounded(self) -> Bounds {
        Bounds {
            lo: self.lo.map(mm),
            hi: self.hi.map(mm),
        }
    }

    /// Whether the middle of `o` is inside this box as seen from above.
    fn is_over(&self, o: &Bounds) -> bool {
        [0, 2].iter().all(|&k| {
            let middle = mm(0.5 * (o.lo[k] + o.hi[k]));
            self.lo[k] <= middle && middle <= self.hi[k]
        })
    }

    /// Whether the whole of `o` is inside this box as seen from above.
    fn holds(&self, o: &Bounds) -> bool {
        [0, 2]
            .iter()
            .all(|&k| self.lo[k] <= o.lo[k] && o.hi[k] <= self.hi[k])
    }

    /// Whether it has a length, a height and a width.
    fn is_a_box(&self) -> bool {
        let real = |k: usize| self.lo[k] < self.hi[k] && (self.hi[k] - self.lo[k]).is_finite();
        (0..3).all(real)
    }
}

/// Where the chassis' origin is in the model's frame, in the game's axes [m]. None: the file
/// does not say it in three numbers.
pub fn origin(f: &ModelFile) -> Option<P> {
    let o = f.extras.as_ref()?.get(ORIGIN)?.as_array()?;
    let [left, up, ahead] = o.as_slice() else {
        return None;
    };
    // (Any number that JSON can hold is finite.)
    Some([ahead.as_f64()?, up.as_f64()?, -left.as_f64()?])
}

/// What a file is refused for that does not say where the chassis' origin is.
pub fn no_origin() -> String {
    format!(
        "the root has no `{ORIGIN}` of three numbers, so the car has no place on its chassis (in \
         Blender, export with Custom Properties on)"
    )
}

/// A point of a node's own frame in the chassis' frame. (Written out, not the engine's
/// transform, whose sums may be ordered another way on another machine.)
fn place(n: &Node, p: [f32; 3], origin: P) -> P {
    let p = p.map(f64::from);
    let (t, q) = (n.at.translation.to_array(), n.at.rotation.to_array());
    let [x, y, z, w] = q.map(f64::from);
    let cross = |a: P, b: P| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let once = cross([x, y, z], p);
    let twice = cross([x, y, z], once);
    [0, 1, 2].map(|k| p[k] + 2.0 * (w * once[k] + twice[k]) + f64::from(t[k]) - origin[k])
}

fn faces(n: &Node, origin: P) -> Vec<Tri> {
    let three = n.mesh.pos.chunks_exact(3);
    three
        .map(|t| [t[0], t[1], t[2]].map(|p| place(n, p, origin)))
        .collect()
}

/// What is left of a polygon on the side of a plane where `side` is not negative. (`side` is
/// a coordinate less the plane's, so it is linear along an edge.)
fn cut(poly: &[P], side: impl Fn(&P) -> f64) -> Vec<P> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for (i, a) in poly.iter().enumerate() {
        let b = &poly[(i + 1) % poly.len()];
        let (da, db) = (side(a), side(b));
        if da >= 0.0 {
            out.push(*a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            let s = da / (da - db);
            out.push([0, 1, 2].map(|k| a[k] + s * (b[k] - a[k])));
        }
    }
    out
}

/// The lowest point of `body` ahead of `ahead` and between `left` and `right`, its triangles
/// cut there. None: nothing of it is there (what only touches the plane at `ahead` is not).
fn front_edge(body: &[Tri], ahead: f64, left: f64, right: f64) -> Option<f64> {
    let there = |t: &&Tri| t.iter().any(|p| p[0] > ahead);
    let low = (body.iter().filter(there))
        .flat_map(|t| {
            let t = cut(t, |p| p[0] - ahead);
            let t = cut(&t, |p| p[2] - left);
            cut(&t, |p| right - p[2])
        })
        .fold(f64::INFINITY, |low, p| low.min(p[1]));
    low.is_finite().then_some(low)
}

/// The step in which the height of the cut is looked for [m]. (Our own choice.)
const CUT_STEP: f64 = 0.01;

/// The least part of the body's box that a cut has to save. A body with straight sides from the
/// sills to the roof has no cabin that stands back from it: a cut saves only its rounded edges,
/// and nearly as much at any height, so its place would say nothing about the car. (Our own
/// choice, one for all cars. Of the game's six bodies the one that is a single box saves 5 % at
/// 1.43 m, and within 1 % of the box as much anywhere from 0.46 to 1.62 m; the other five save
/// 14 to 20 %.)
const CUT_SAVES: f64 = 0.1;

/// Where the box `hull` of `body` is cut in two: at the height where the boxes of what is below
/// and of what is above take up the least room together, the lowest of equal ones. None: no cut
/// saves `CUT_SAVES` of it, or one of the parts would have no length or no width (a thin sheet
/// that stands on the body).
fn cut_in_two(body: &[Tri], hull: &Bounds) -> Option<Cut> {
    let plan = |b: &Bounds| (b.lo[0], b.hi[0], b.lo[2], b.hi[2]);
    let floor = |b: &Bounds| (b.hi[0] - b.lo[0]) * (b.hi[2] - b.lo[2]);
    // The bounds of the faces on one side of the height `y` (`up`: 1 above, -1 below).
    let part = |y: f64, up: f64| {
        let mut b = Bounds::NONE;
        // (A face that only touches the height is not of that side.)
        let there = |t: &&Tri| t.iter().any(|p| up * (p[1] - y) > 0.0);
        for t in body.iter().filter(there) {
            for p in cut(t, |p| up * (p[1] - y)) {
                b = b.and(Bounds { lo: p, hi: p });
            }
        }
        b.rounded()
    };
    let (lo, hi) = (hull.lo[1], hull.hi[1]);
    // (A body of any height a file may have: the reach is judged after this.)
    let steps = ((hi - lo).min(2.0 * MAX_REACH) / CUT_STEP) as usize;
    let (room, at) = (1..steps.max(1))
        .filter_map(|k| {
            let y = mm(lo + k as f64 * CUT_STEP);
            let (low, high) = (part(y, -1.0), part(y, 1.0));
            if floor(&low) <= 0.0 || floor(&high) <= 0.0 {
                return None;
            }
            let at = Cut {
                y,
                low: plan(&low),
                high: plan(&high),
            };
            Some((floor(&low) * (y - lo) + floor(&high) * (hi - y), at))
        })
        .reduce(|a, b| if b.0 < a.0 { b } else { a })?;
    (room <= (1.0 - CUT_SAVES) * floor(hull) * (hi - lo)).then_some(at)
}

/// The contact outline of the car in `f`, in the chassis frame.
///
/// - The body's box is the bounding box of the contact body. For the world contacts it is cut in
///   two where a cabin or a roll hoop stands on it (`cut_in_two`).
/// - A wheel's box is its node's, or the box of the tyre in `tyres` (front, rear), for a car
///   that is not always on the tyres its file is drawn with: its radius and width about the
///   node's place, half the track from the middle. The wheels as drawn stand on the frame's
///   ground, at 0 (`contact`): what a tyre drawn round about its loaded centre reaches below it
///   is what the load flattens. Another tyre lifts the car and not the axles in the frame, so
///   it reaches down to the drawn tyre's radius less its own.
/// - A wheel corner's box is the wheel's with that of the nodes marked for it. Where the
///   middle of the wheel is inside the body's box, seen from above, it ends at the body's
///   underside, so that no place is in two boxes. A wheel that stands beside the body, or has a
///   marked node that reaches out of the body's box, keeps its height, as nothing else would
///   meet it; there the two boxes overlap by what is behind the body's flank.
/// - The front lower edge is the lowest point of the contact body at the nose: no further behind
///   its foremost point than a cone's base reaches from the cone's middle (`cones::CONE_BASE`),
///   ahead of both front tyres and between their inner faces, faces cut there. The cones, which
///   alone read it, have the nose's edge at the foremost point. A standing cone's flank leans in
///   by no more than its base's radius from the ground to its tip, so what is further behind than
///   that comes to the cone after the edge, however low it is. A body with nothing there has its
///   underside for it.
///
/// The error says everything that keeps the file from giving one.
pub fn outline(f: &ModelFile, tyres: Option<[Tyre; 2]>) -> Result<CarShape, ModelError> {
    let mut bad = Vec::new();
    let from = origin(f).unwrap_or_else(|| {
        bad.push(no_origin());
        [0.0; 3]
    });

    let mut body: Vec<Tri> = Vec::new();
    let mut corners: Vec<Bounds> = Vec::new();
    for n in &f.nodes {
        let said = n.extras.as_ref().and_then(|e| e.get(CONTACT));
        let mark = said.and_then(Value::as_str).filter(|m| MARKS.contains(m));
        let name = &n.name;
        if let (Some(v), None) = (said, mark) {
            bad.push(format!(
                "node \"{name}\": `{CONTACT}` is to be one of \"{}\"; it is {v}",
                MARKS.join("\", \"")
            ));
            continue;
        }
        if WHEELS.contains(&name.as_str()) {
            if mark.is_some() {
                bad.push(format!(
                    "node \"{name}\" is a wheel, which has its own box: it takes no `{CONTACT}`"
                ));
            }
            continue;
        }
        let is = mark.unwrap_or(match without_count(name) {
            "body" => "body",
            _ => "none",
        });
        if is == "none" {
            continue;
        }
        let its = faces(n, from);
        if mark.is_some() && its.is_empty() {
            bad.push(format!(
                "node \"{name}\" is marked \"{is}\" and has no faces"
            ));
        } else if is == "body" {
            body.extend(its);
        } else {
            let b = Bounds::of(&its);
            if b.lo[2] < 0.0 && b.hi[2] > 0.0 {
                bad.push(format!(
                    "node \"{name}\" is marked \"corner\" and reaches across the middle of the \
                     car: give each side a node of its own"
                ));
            }
            corners.push(b);
        }
    }
    if body.is_empty() {
        bad.push(format!(
            "no contact body: neither a node \"body\" with faces that count nor a node marked \
             `{CONTACT}` = \"body\""
        ));
    }

    // Each wheel's place and box.
    let wheels = WHEELS.map(|name| {
        let n = f.node(name).filter(|n| !n.mesh.pos.is_empty());
        if n.is_none() {
            bad.push(format!("no wheel \"{name}\" with faces"));
        }
        n
    });
    let [Some(fl), Some(fr), Some(rl), Some(rr)] = wheels else {
        return Err(refused(f, bad));
    };
    if !bad.is_empty() {
        return Err(refused(f, bad));
    }
    let wheels = [fl, fr, rl, rr];
    let centres = wheels.map(|n| place(n, [0.0; 3], from));
    let tyre: [Bounds; 4] = std::array::from_fn(|i| {
        match tyres {
            None => {
                let mut b = Bounds::of(&faces(wheels[i], from));
                b.lo[1] = 0.0;
                b
            }
            Some(axles) => {
                let t = axles[i / 2];
                let side = [-0.5, 0.5][i % 2];
                let c = [centres[i][0], centres[i][1], side * t.track];
                let half = [t.radius, t.radius, 0.5 * t.width];
                // (The drawn tyre's radius, in the node's own frame: its camber apart.)
                let up = |p: &[f32; 3]| f64::from(p[1]);
                let its = || wheels[i].mesh.pos.iter().map(up);
                let drawn = 0.5 * (its().fold(f64::MIN, f64::max) - its().fold(f64::MAX, f64::min));
                Bounds {
                    lo: [c[0] - half[0], drawn - t.radius, c[2] - half[2]],
                    hi: [0, 1, 2].map(|k| c[k] + half[k]),
                }
            }
        }
    });

    let hull = Bounds::of(&body).rounded();
    let mut corner = tyre;
    let mut wing_out = [false; 4];
    for b in &corners {
        // (Squares are compared: no root is needed. Of two as near, the first.)
        let far = |c: &P| -> f64 {
            let d = [0, 1, 2].map(|k| 0.5 * (b.lo[k] + b.hi[k]) - c[k]);
            d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
        };
        let near = (1..4).fold(0, |i, j| {
            if far(&centres[j]) < far(&centres[i]) {
                j
            } else {
                i
            }
        });
        corner[near] = corner[near].and(*b);
        wing_out[near] |= !hull.holds(&b.rounded());
    }

    let tyre = tyre.map(Bounds::rounded);
    let named = std::iter::once("the contact body").chain(WHEELS);
    for (what, b) in named.zip(std::iter::once(&hull).chain(&tyre)) {
        if !b.is_a_box() {
            bad.push(format!(
                "{what} has no length, no height or no width: it reaches from {:.3?} to {:.3?} m \
                 (ahead, up, right)",
                b.lo, b.hi
            ));
        }
    }
    if !bad.is_empty() {
        return Err(refused(f, bad));
    }
    let ahead = (tyre[0].hi[0].max(tyre[1].hi[0])).max(mm(hull.hi[0] - CONE_BASE));
    let edge = front_edge(&body, ahead, tyre[0].hi[2], tyre[1].lo[2]).map_or(hull.lo[1], mm);

    let mut pieces = [(hull.lo[0], hull.hi[0], hull.lo[2], hull.hi[2], edge); 5];
    let mut piece_y = [(hull.lo[1], hull.hi[1]); 5];
    for (i, b) in corner.into_iter().enumerate() {
        let b = b.rounded();
        let top = match hull.is_over(&tyre[i]) && !wing_out[i] {
            true => b.hi[1].min(hull.lo[1]),
            false => b.hi[1],
        };
        if top <= b.lo[1] {
            bad.push(format!(
                "the contact body's lowest point is at {:.3} m, no higher than the lowest of \
                 \"{}\", which stands inside it, at {:.3} m (mark what hangs so low \"none\")",
                hull.lo[1], WHEELS[i], b.lo[1]
            ));
        }
        pieces[i + 1] = (b.lo[0], b.hi[0], b.lo[2], b.hi[2], b.lo[1]);
        piece_y[i + 1] = (b.lo[1], top);
    }
    let mut shape = CarShape::new(pieces, piece_y);
    shape.cut = cut_in_two(&body, &hull);
    if shape.reach > MAX_REACH {
        bad.push(format!(
            "a corner of its contact outline is {:.3} m from the chassis' origin: the contact \
             search covers {MAX_REACH} m",
            shape.reach
        ));
    }
    match bad.is_empty() {
        true => Ok(shape),
        false => Err(refused(f, bad)),
    }
}

fn refused(f: &ModelFile, problems: Vec<String>) -> ModelError {
    ModelError {
        file: f.file.clone(),
        problems,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::CarKind;
    use crate::models::tests::a_box;
    use crate::model_read::Triangles;
    use bevy::prelude::{Quat, Transform, Vec3};
    use serde_json::json;

    /// A node with a box's faces, corners in its own frame and the game's axes.
    fn boxed(name: &str, lo: [f32; 3], hi: [f32; 3]) -> Node {
        let (pos, nor) = a_box(lo, hi);
        Node {
            name: name.into(),
            at: Transform::IDENTITY,
            parent: None,
            mesh: Triangles {
                pos,
                nor,
                ..Default::default()
            },
            extras: None,
        }
    }

    fn marked(mark: &str, mut n: Node) -> Node {
        n.extras = Some(json!({ CONTACT: mark }));
        n
    }

    /// Wheels of radius 0.25 and width 0.125 at 1 m ahead and behind, 0.5 m to each side, their
    /// lowest points at 0. (Eighths and the like: exact in f32.)
    fn wheels() -> Vec<Node> {
        let at = [(1.0, -0.5), (1.0, 0.5), (-1.0, -0.5), (-1.0, 0.5)];
        (WHEELS.iter().zip(at))
            .map(|(name, (x, z))| {
                let mut n = boxed(name, [-0.25, -0.25, -0.0625], [0.25, 0.25, 0.0625]);
                n.at = Transform::from_xyz(x, 0.25, z);
                n
            })
            .collect()
    }

    fn a_body() -> Node {
        boxed("body", [-1.5, 0.125, -0.75], [1.5, 1.25, 0.75])
    }

    fn file(more: Vec<Node>) -> ModelFile {
        let mut nodes = wheels();
        nodes.extend(more);
        ModelFile {
            file: "made_up.glb".into(),
            nodes,
            materials: Vec::new(),
            extras: Some(json!({ ORIGIN: [0.0, 0.0, 0.0] })),
        }
    }

    fn of(more: Vec<Node>) -> CarShape {
        outline(&file(more), None).unwrap()
    }

    /// The body is cut where a cabin stands on it, into the two boxes as they are; a body straight
    /// from the sills to the roof is not, nor one whose upper part is hardly smaller.
    #[test]
    fn a_body_is_cut_where_a_cabin_stands_on_it() {
        let cabin = |x: f32, z: f32| {
            let low = boxed("body", [-1.5, 0.125, -0.75], [1.5, 0.625, 0.75]);
            let high = boxed("body_2", [-x, 0.625, -z], [0.5 * x, 1.125, z]);
            of(vec![low, high])
        };
        assert_eq!(of(vec![a_body()]).cut, None);
        // (Three quarters as long and two thirds as wide: together 3/4 of the whole box.)
        let s = cabin(1.5, 0.5);
        assert_eq!((s.pieces[0].1, s.piece_y[0]), (1.5, (0.125, 1.125)));
        let want = Cut {
            y: 0.625,
            low: (-1.5, 1.5, -0.75, 0.75),
            high: (-1.5, 0.75, -0.5, 0.5),
        };
        assert_eq!(s.cut, Some(want));
        // (7/8 as wide: 6 % of the whole.)
        let low = boxed("body", [-1.5, 0.125, -0.75], [1.5, 0.625, 0.75]);
        let high = boxed("body_2", [-1.5, 0.625, -0.6563], [1.5, 1.125, 0.6563]);
        assert_eq!(of(vec![low, high]).cut, None);
        // (A sheet without width, and a cabin on whose roof one stands: never a box of it.)
        let low = || boxed("body", [-1.5, 0.125, -0.75], [1.5, 0.625, 0.75]);
        let sheet = |y: f32| boxed("body_3", [-0.5, y, 0.0], [0.5, y + 0.5, 0.0]);
        assert_eq!(of(vec![low(), sheet(0.625)]).cut, None);
        let high = boxed("body_2", [-1.0, 0.625, -0.5], [0.5, 1.125, 0.5]);
        assert_eq!(
            of(vec![low(), high, sheet(1.125)]).cut.map(|c| c.y),
            Some(0.625)
        );
    }

    /// What the file is refused for.
    fn refusal(f: &ModelFile) -> String {
        let e = outline(f, None).unwrap_err();
        assert_eq!(e.file, "made_up.glb");
        e.to_string()
    }

    /// A body and four wheels, no marks: every figure, by hand.
    #[test]
    fn a_plain_file_gives_its_outline() {
        let want = CarShape::new(
            [
                (-1.5, 1.5, -0.75, 0.75, 0.125),
                (0.75, 1.25, -0.563, -0.438, 0.0),
                (0.75, 1.25, 0.438, 0.563, 0.0),
                (-1.25, -0.75, -0.563, -0.438, 0.0),
                (-1.25, -0.75, 0.438, 0.563, 0.0),
            ],
            [
                (0.125, 1.25),
                (0.0, 0.125),
                (0.0, 0.125),
                (0.0, 0.125),
                (0.0, 0.125),
            ],
        );
        assert_eq!(of(vec![a_body()]), want);
        // (Its farthest corner: the body's, at the roof.)
        assert_eq!(want.reach, (2.25f64 + 1.5625 + 0.5625).sqrt());
        // (Glass, a cabin and the like do not count; a body in two nodes does.)
        let others = vec![
            boxed("glass", [-9.0; 3], [9.0; 3]),
            boxed("cabin", [-9.0; 3], [9.0; 3]),
            boxed("body", [-1.5, 0.125, -0.75], [0.0, 1.25, 0.75]),
            boxed("body_2", [0.0, 0.125, -0.75], [1.5, 1.25, 0.75]),
        ];
        assert_eq!(of(others), want);
    }

    #[test]
    fn a_mirror_marked_none_does_not_widen_the_box() {
        let mirror = || boxed("mirror_l", [0.5, 0.75, -1.0], [0.625, 0.875, -0.75]);
        assert_eq!(
            of(vec![a_body(), marked("none", mirror())]),
            of(vec![a_body()])
        );
        let with = of(vec![a_body(), marked("body", mirror())]);
        assert_eq!((with.pieces[0].2, with.pieces[0].3), (-1.0, 0.75));
    }

    #[test]
    fn a_plate_marked_none_does_not_lower_the_front_edge() {
        // (A nose 0.375 m off the ground ahead of a floor at 0.125.)
        let body = || {
            vec![
                boxed("body", [-1.5, 0.125, -0.75], [1.0, 1.25, 0.75]),
                boxed("body_2", [1.0, 0.375, -0.75], [1.5, 0.75, 0.75]),
            ]
        };
        let plate = || boxed("trim_plate", [1.5, 0.25, -0.25], [1.5, 0.375, 0.25]);
        let front = |more: Option<Node>| of(body().into_iter().chain(more).collect()).pieces[0].4;
        assert_eq!(front(None), 0.375);
        assert_eq!(front(Some(marked("none", plate()))), 0.375);
        assert_eq!(front(Some(marked("body", plate()))), 0.25);
    }

    #[test]
    fn a_wing_marked_corner_joins_its_wheel() {
        // (A narrow body: the wheels and the wings stand out of it and keep their height.)
        let body = || boxed("body", [-1.5, 0.125, -0.375], [1.5, 1.0, 0.375]);
        let wing = |x: f32, z: f32| {
            let mut n = boxed("wing", [-0.375, -0.125, -0.125], [0.3125, 0.375, 0.125]);
            n.at = Transform::from_xyz(x, 0.25, z);
            marked("corner", n)
        };
        let plain = of(vec![body()]);
        assert_eq!(plain.piece_y[3], (0.0, 0.5));
        for (i, (x, z)) in [(1.0, -0.5), (1.0, 0.5), (-1.0, -0.5), (-1.0, 0.5)]
            .into_iter()
            .enumerate()
        {
            let with = of(vec![body(), wing(x, z)]);
            let x = f64::from(x);
            let mut want = plain;
            let z = f64::from(z);
            want.pieces[i + 1] = (mm(x - 0.375), mm(x + 0.3125), z - 0.125, z + 0.125, 0.0);
            want.piece_y[i + 1] = (0.0, 0.625);
            let want = CarShape::new(want.pieces, want.piece_y);
            assert_eq!(with, want, "wheel {i}");
        }
        // A body that is over the wheels' middle and not over the wing leaves it its height.
        let wide = || boxed("body", [-1.5, 0.125, -0.53125], [1.5, 1.0, 0.53125]);
        assert_eq!(of(vec![wide()]).piece_y[1], (0.0, 0.125));
        let with = of(vec![wide(), wing(1.0, -0.5)]);
        assert_eq!(with.piece_y.map(|y| y.1), [1.0, 0.625, 0.125, 0.125, 0.125]);
        // The same wings inside a wide body end at its underside, as the wheels do.
        let with = of(vec![a_body(), wing(1.0, -0.5)]);
        assert_eq!(with.piece_y[1], (0.0, 0.125));
        assert_eq!(with.pieces[1].0, 0.625);
    }

    /// A half millimetre goes away from zero, on either side of it.
    #[test]
    fn a_half_millimetre_goes_away_from_zero() {
        // (0.8125 m and 1.5625 m are 812.5 and 1562.5 mm to the last bit.)
        let s = of(vec![boxed(
            "body",
            [-1.5625, 0.0625, -0.8125],
            [1.5625, 1.0625, 0.8125],
        )]);
        assert_eq!(s.pieces[0], (-1.563, 1.563, -0.813, 0.813, 0.063));
        assert_eq!(s.piece_y[0], (0.063, 1.063));
        // The f32 just under a half goes the other way, and nothing is -0.
        assert_eq!(mm(f64::from(0.8125f32.next_down())), 0.812);
        assert_eq!(mm(f64::from((-0.8125f32).next_up())), -0.812);
        assert!(mm(-0.0002).is_sign_positive());
    }

    /// One triangle from behind the tyres to the nose, falling to the outside: the edge is
    /// where the planes cut it, not at its corners.
    #[test]
    fn the_front_edge_is_cut_at_the_nose_and_the_tyres() {
        let one = |t: [[f32; 3]; 3]| {
            let mut n = boxed("body_2", [0.0; 3], [1.0; 3]);
            n.mesh.pos = t.to_vec();
            of(vec![
                boxed("body", [-1.5, 0.125, -0.75], [1.0, 1.25, 0.75]),
                n,
            ])
            .pieces[0]
                .4
        };
        // Rising 1 in 1 to the front from (1, 0.25) to a nose at 1.5: 0.58 a cone's radius,
        // 0.17, behind it.
        assert_eq!(
            one([[1.0, 0.25, 0.0], [1.5, 0.75, 0.0], [1.5, 0.75, 0.25]]),
            0.58
        );
        // To a nose at 1.375, nearer to the tyres than that: 0.5 at their front, 1.25.
        assert_eq!(
            one([[1.0, 0.25, 0.0], [1.375, 0.625, 0.0], [1.375, 0.625, 0.25]]),
            0.5
        );
        // Falling 1 in 1 to the right from (z 0, 0.75): 0.3125 at the tyre's inner face.
        // (0.4375 is 437.5 mm: the face is taken where the outline has it, at 0.438.)
        assert_eq!(
            one([[1.25, 0.75, 0.0], [1.5, 0.75, 0.0], [1.5, 0.125, 0.625]]),
            0.312
        );
        // The same to the left.
        assert_eq!(
            one([[1.25, 0.75, 0.0], [1.5, 0.75, 0.0], [1.5, 0.125, -0.625]]),
            0.312
        );
        // Nothing there (behind; outside; in the plane itself): the underside.
        assert_eq!(
            one([[1.0, 0.25, 0.0], [1.25, 0.25, 0.0], [1.25, 0.75, 0.25]]),
            0.125
        );
        assert_eq!(
            one([[1.25, 0.25, 0.5], [1.5, 0.25, 0.5], [1.5, 0.75, 0.75]]),
            0.125
        );
    }

    /// A floor lower than the bumper is the front edge where a cone's radius from the nose reaches
    /// it, and not where it stays further behind.
    #[test]
    fn a_floor_behind_the_nose_is_not_its_edge() {
        let front = |floor_to: f32| {
            of(vec![
                boxed("body", [-1.5, 0.375, -0.75], [1.5, 1.25, 0.75]),
                boxed("body_2", [-1.5, 0.125, -0.75], [floor_to, 0.375, 0.75]),
            ])
            .pieces[0]
                .4
        };
        assert_eq!(front(1.3125), 0.375);
        assert_eq!(front(1.34375), 0.125);
    }

    /// The contact search covers so much and no more: a larger car is refused.
    #[test]
    fn an_outline_beyond_the_contact_search_is_refused() {
        let long = |half: f32| {
            file(vec![boxed(
                "body",
                [-1.5, 0.125, -0.75],
                [half, 1.25, 0.75],
            )])
        };
        assert!(outline(&long(2.9375), None).unwrap().reach <= MAX_REACH);
        let e = refusal(&long(3.0));
        assert!(e.contains("the contact search covers 3.3 m"), "{e}");
    }

    /// The chassis' origin is taken off, in the file's axes (left, up, ahead), and a node's
    /// place and turn are applied.
    #[test]
    fn it_is_in_the_chassis_frame() {
        let mut f = file(vec![a_body()]);
        f.extras = Some(json!({ ORIGIN: [0.25, -0.125, 0.5] }));
        let s = outline(&f, None).unwrap();
        assert_eq!(s.pieces[0], (-2.0, 1.0, -0.5, 1.0, 0.25));
        assert_eq!(s.piece_y[0], (0.25, 1.375));
        assert_eq!(s.pieces[1], (0.25, 0.75, -0.313, -0.188, 0.0));

        // A quarter turn to the left about the height: its ahead is the car's left (-z).
        let mut n = boxed("body", [-0.5, 0.0, -1.5], [0.75, 1.0, 1.25]);
        n.at = Transform::from_xyz(0.0, 0.25, 0.0)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        let p = n.at.transform_point(Vec3::new(0.75, 0.0, 0.0));
        assert!((p.z + 0.75).abs() < 1e-6, "{p}");
        let s = of(vec![n]);
        assert_eq!(s.pieces[0], (-1.5, 1.25, -0.75, 0.5, 0.25));
        // A third of a turn about all three axes: ahead goes up, up goes right, right ahead.
        let mut n = boxed("body", [0.0, -0.75, -1.5], [1.0, 0.5, 1.25]);
        n.at =
            Transform::from_xyz(0.0, 0.25, 0.0).with_rotation(Quat::from_xyzw(0.5, 0.5, 0.5, 0.5));
        assert_eq!(of(vec![n]), s);
    }

    /// The wheels stand on the ground however far they are drawn into it, and a larger tyre
    /// reaches below it by what it has more.
    #[test]
    fn the_wheels_stand_on_the_ground() {
        let mut f = file(vec![a_body()]);
        f.extras = Some(json!({ ORIGIN: [0.0, 0.0625, 0.0] }));
        let s = outline(&f, None).unwrap();
        assert_eq!((s.pieces[1].4, s.piece_y[1]), (0.0, (0.0, 0.063)));
        let t = Tyre {
            radius: 0.3,
            width: 0.125,
            track: 1.0,
        };
        let s = outline(&f, Some([t; 2])).unwrap();
        assert_eq!((s.pieces[1].4, s.piece_y[1]), (-0.05, (-0.05, 0.063)));
        // Leaning wheels: the drawn tyre given as the fitted one stands at 0 too.
        for n in &mut f.nodes[..4] {
            n.at.rotation = Quat::from_rotation_x(0.05);
        }
        let own = Tyre { radius: 0.25, ..t };
        for tyres in [None, Some([own; 2])] {
            let s = outline(&f, tyres).unwrap();
            assert_eq!(s.pieces.map(|p| p.4)[1..], [0.0; 4]);
        }
    }

    /// A corner ends at the body's underside where the middle of its wheel is inside the body's
    /// box, and keeps its height where that is beside the body, or ahead of it.
    #[test]
    fn a_wheel_beside_the_body_keeps_its_height() {
        let tops = |nose: f32, half: f32| {
            let s = of(vec![boxed("body", [-1.5, 0.125, -half], [nose, 1.0, half])]);
            s.piece_y.map(|y| y.1)
        };
        // (The wheels reach from 0.4375 to 0.5625 across.)
        assert_eq!(tops(1.5, 0.53125), [1.0, 0.125, 0.125, 0.125, 0.125]);
        assert_eq!(tops(1.5, 0.46875), [1.0, 0.5, 0.5, 0.5, 0.5]);
        assert_eq!(tops(0.875, 0.75), [1.0, 0.5, 0.5, 0.125, 0.125]);
        // It is the wheel's middle that counts, not its corner's with a part further in.
        let stay = marked(
            "corner",
            boxed("stay", [0.875, 0.25, 0.125], [1.0, 0.375, 0.4375]),
        );
        let narrow = boxed("body", [-1.5, 0.125, -0.46875], [1.5, 1.0, 0.46875]);
        assert_eq!(of(vec![narrow, stay]).piece_y[2], (0.0, 0.5));
    }

    /// Given a tyre, the corner is that tyre's: its size about the wheel's place, on its track.
    #[test]
    fn a_fitted_tyre_has_its_own_box() {
        let tyre = |radius, width, track| Tyre {
            radius,
            width,
            track,
        };
        let f = file(vec![a_body()]);
        let s = outline(&f, Some([tyre(0.3, 0.2, 1.1), tyre(0.2, 0.1, 0.9)])).unwrap();
        assert_eq!(s.pieces[1], (0.7, 1.3, -0.65, -0.45, -0.05));
        assert_eq!(s.pieces[2], (0.7, 1.3, 0.45, 0.65, -0.05));
        assert_eq!(s.pieces[3], (-1.2, -0.8, -0.5, -0.4, 0.05));
        assert_eq!(s.pieces[4], (-1.2, -0.8, 0.4, 0.5, 0.05));
        assert_eq!(s.piece_y[1], (-0.05, 0.125));
        assert_eq!(s.pieces[0], outline(&f, None).unwrap().pieces[0]);
        // A wing joins that box.
        let mut wing = boxed("wing", [0.75, 0.375, -0.75], [1.5, 0.625, -0.5]);
        wing.extras = Some(json!({ CONTACT: "corner" }));
        let narrow = boxed("body", [-1.5, 0.125, -0.375], [1.5, 1.0, 0.375]);
        let f = file(vec![narrow, wing]);
        let s = outline(&f, Some([tyre(0.3, 0.2, 1.1), tyre(0.2, 0.1, 0.9)])).unwrap();
        assert_eq!(s.pieces[1], (0.7, 1.5, -0.75, -0.45, -0.05));
        assert_eq!(s.piece_y[1], (-0.05, 0.625));
    }

    #[test]
    fn what_gives_no_outline_is_refused() {
        // No body; one without faces; one that does not count.
        let empty = |name: &str| Node {
            mesh: Triangles::default(),
            ..boxed(name, [0.0; 3], [1.0; 3])
        };
        for more in [vec![], vec![empty("body")], vec![marked("none", a_body())]] {
            let e = refusal(&file(more));
            assert!(e.contains("no contact body"), "{e}");
        }
        // Another node marked is one.
        let shell = marked(
            "body",
            boxed("shell", [-1.5, 0.125, -0.75], [1.5, 1.25, 0.75]),
        );
        assert_eq!(of(vec![shell]), of(vec![a_body()]));

        let mut f = file(vec![
            a_body(),
            marked("wing", boxed("wing_rl", [0.0; 3], [1.0; 3])),
        ]);
        f.nodes.remove(2);
        f.extras = None;
        let e = refusal(&f);
        for says in [ORIGIN, "wing_rl", "it is \"wing\"", "no wheel \"wheel_rl\""] {
            assert!(e.contains(says), "{says}: {e}");
        }
        for o in [json!([0.0, 1.0]), json!("0 0 0"), json!([0.0, "a", 0.0])] {
            let mut f = file(vec![a_body()]);
            f.extras = Some(json!({ ORIGIN: o }));
            assert!(refusal(&f).contains(ORIGIN));
        }
        for (n, says) in [
            (marked("corner", empty("wing_fl")), "has no faces"),
            (marked("body", empty("shell")), "has no faces"),
            (
                marked(
                    "corner",
                    boxed("wings", [-1.25, 0.25, -0.75], [-0.75, 0.75, 0.75]),
                ),
                "across the middle",
            ),
            (
                boxed("body_2", [-0.5, 0.0, -0.5], [0.5, 0.5, 0.5]),
                "wheel_fl",
            ),
        ] {
            let e = refusal(&file(vec![a_body(), n]));
            assert!(e.contains(says), "{says}: {e}");
        }
        let mut f = file(vec![a_body()]);
        f.nodes[1].extras = Some(json!({ CONTACT: "none" }));
        assert!(refusal(&f).contains("takes no"));

        // A body that is a sheet, a wheel that is a disc, a tyre of no size.
        let sheet = boxed("body", [-1.5, 0.125, -0.75], [1.5, 0.125, 0.75]);
        assert!(refusal(&file(vec![sheet])).contains("the contact body has no"));
        let mut f = file(vec![a_body()]);
        f.nodes[3].mesh.pos.iter_mut().for_each(|p| p[2] = 0.0);
        assert!(refusal(&f).contains("wheel_rr has no"));
        for width in [0.0, f64::NAN, f64::INFINITY] {
            let t = Tyre {
                radius: 0.25,
                width,
                track: 1.0,
            };
            assert!(
                outline(&file(vec![a_body()]), Some([t; 2])).is_err(),
                "{width}"
            );
        }
    }

    /// What a car's file says of its outline, read another way (`glb::read`).
    struct Measured {
        /// The corners of the contact body's faces.
        body: Vec<P>,
        /// The box of each wheel with the wing marked for it.
        corners: [Bounds; 4],
        /// The front wheels alone, left and right.
        front: [Bounds; 2],
    }

    impl Measured {
        fn of(bytes: &[u8]) -> Measured {
            let s = crate::glb::read(bytes);
            let from = &s.nodes[0].extras.as_ref().unwrap()[ORIGIN];
            let from = [0, 1, 2].map(|i| from[i].as_f64().unwrap() as f32);
            let from = Vec3::from(crate::glb::axes::vector_back(from));
            let points = |which: &dyn Fn(&str) -> bool| -> Vec<P> {
                let all = crate::glb::faces(&s, which);
                let at = |p: Vec3| (p - from).to_array().map(f64::from);
                all.into_iter().flat_map(|(_, t)| t).map(at).collect()
            };
            let mark = |name: &str| {
                let n = s.nodes.iter().find(|n| n.name == name).unwrap();
                n.extras.as_ref().and_then(|e| e.get(CONTACT)?.as_str())
            };
            let around = |points: Vec<P>| {
                (points.iter()).fold(Bounds::NONE, |b, p| b.and(Bounds { lo: *p, hi: *p }))
            };
            let corner = |i: usize| {
                let wing = WHEELS[i].replace("wheel", "wing");
                let its = |n: &str| n == WHEELS[i] || (n == wing && mark(n) == Some("corner"));
                around(points(&its))
            };
            Measured {
                body: points(&|n| match mark(n) {
                    Some(m) => m == "body",
                    None => n == "body" || n.starts_with("body_"),
                }),
                corners: std::array::from_fn(corner),
                front: [0, 1].map(|i| around(points(&|n| n == WHEELS[i]))),
            }
        }

        /// Whether `s` is it; its wheel corners too if they are `as_drawn`.
        fn is(&self, s: &CarShape, as_drawn: bool, on: &str) {
            // (Half a millimetre of rounding, and what an f32 leaves.)
            let near = |a: f64, b: f64, what: &str| {
                assert!(
                    (a - b).abs() < 0.000_51,
                    "{on}: {what} at {a}, drawn at {b}"
                );
            };
            let (b, y) = (s.pieces[0], s.piece_y[0]);
            let most = |k: usize, sign: f64| {
                let along = self.body.iter().map(|p| sign * p[k]);
                sign * along.fold(f64::MIN, f64::max)
            };
            near(b.0, most(0, -1.0), "the rear");
            near(b.1, most(0, 1.0), "the nose");
            near(b.2, most(2, -1.0), "the left side");
            near(b.3, most(2, 1.0), "the right side");
            near(y.0, most(1, -1.0), "the underside");
            near(y.1, most(1, 1.0), "the top");
            // (No corner of a face at the nose is under its edge. The front tyres: as drawn, or
            // the corners' boxes, which are the tyres' where they are drawn by sets.)
            let (tyres_end, left, right) = match as_drawn {
                true => {
                    let [l, r] = &self.front;
                    (l.hi[0].max(r.hi[0]), l.hi[2], r.lo[2])
                }
                false => {
                    let (l, r) = (s.pieces[1], s.pieces[2]);
                    (l.1.max(r.1), l.3, r.2)
                }
            };
            let ahead = tyres_end.max(b.1 - CONE_BASE) + 0.001;
            let at_nose = |p: &&P| p[0] > ahead && p[2] > left && p[2] < right;
            for p in self.body.iter().filter(at_nose) {
                assert!(p[1] > b.4 - 0.000_51, "{on}: under the front edge at {p:?}");
            }
            if as_drawn {
                for (i, c) in self.corners.iter().enumerate() {
                    let (b, y) = (s.pieces[i + 1], s.piece_y[i + 1]);
                    near(b.0, c.lo[0], WHEELS[i]);
                    near(b.1, c.hi[0], WHEELS[i]);
                    near(b.2, c.lo[2], WHEELS[i]);
                    near(b.3, c.hi[2], WHEELS[i]);
                    // (Or it ends at the body's underside.)
                    if y.1 != s.piece_y[0].0 {
                        near(y.1, c.hi[1], WHEELS[i]);
                    }
                }
            }
        }
    }

    /// The game's own cars, on every tyre set they have: the outline that the game uses is what
    /// the rule gives for the file, and it goes round what counts of what is drawn (la Piera's
    /// cloth roof does not: closed, it stands 27 mm over her box). It is the file's also as
    /// `glb::read` reads it, whose step from glTF's axes is not this module's. Printed
    /// (`--nocapture`), the table of the cars.
    #[test]
    fn the_games_cars_have_their_files_outlines() {
        eprintln!(
            "[mm] car, tyres: piece: rear, nose, left, right, lower, upper; front lower edge \
             (0: the ground under the tyres its file is drawn with; larger ones reach below it)"
        );
        for k in CarKind::ALL {
            let contract = crate::model_contract::driven(k);
            let f = crate::model_read::read(k.key(), crate::model_files::car(k), &contract).unwrap();
            let from = origin(&f).unwrap();
            let again = Measured::of(crate::model_files::car(k));
            for (set, tyres) in k.file().physics.tyres.iter().enumerate() {
                let mut p = k.params();
                k.file().fit_tyres(&mut p, set);
                let s = k.shape_on(&p);
                let on = format!("{} {}", k.key(), tyres.key);
                for (i, (b, y)) in s.pieces.iter().zip(&s.piece_y).enumerate() {
                    let mm = [b.0, b.1, b.2, b.3, y.0, y.1, b.4].map(|x| (x * 1000.0).round());
                    eprintln!("{on:18} {:4} {mm:6?}", ["body", "fl", "fr", "rl", "rr"][i]);
                    assert!(b.0 < b.1 && b.2 < b.3 && y.0 < y.1, "{on} {i}");
                    // (The body's edge ahead lies between its underside and its top.)
                    assert!(b.4 >= y.0 && b.4 < y.1, "{on} {i}: {}", b.4);
                }
                // (The minibus is one box from its sills to its roof; the others have a cabin or a
                // hoop that stands on the body.)
                eprintln!("{on:18} cut  {:?}", s.cut);
                assert_eq!(s.cut.is_some(), k != CarKind::Berta, "{on}");
                if let Some(c) = &s.cut {
                    for p in &again.body {
                        let on_this = |b: (f64, f64, f64, f64)| {
                            b.0 - 0.000_51 <= p[0]
                                && p[0] <= b.1 + 0.000_51
                                && b.2 - 0.000_51 <= p[2]
                                && p[2] <= b.3 + 0.000_51
                        };
                        assert!(
                            on_this(if p[1] < c.y { c.low } else { c.high }),
                            "{on}: {p:?}"
                        );
                    }
                }
                // Half a millimetre of rounding, and what an f32 leaves.
                let off = 0.000_51;
                let within = |i: usize, lo: P, hi: P| {
                    let (b, y) = (&s.pieces[i], &s.piece_y[i]);
                    let long = b.0 <= lo[0] + off && hi[0] <= b.1 + off;
                    let wide = b.2 <= lo[2] + off && hi[2] <= b.3 + off;
                    // (A corner under the body ends at its underside.)
                    let top = if i > 0 { y.1.max(s.piece_y[0].1) } else { y.1 };
                    long && wide && hi[1] <= top + off && (i > 0 || y.0 <= lo[1] + off)
                };
                // The body's box holds every corner that counts as the body's.
                for n in &f.nodes {
                    let said = n.extras.as_ref().and_then(|e| e.get(CONTACT));
                    let of_body = match said.and_then(Value::as_str) {
                        Some(mark) => mark == "body",
                        None => without_count(&n.name) == "body",
                    };
                    for p in faces(n, from).iter().flatten().filter(|_| of_body) {
                        assert!(within(0, *p, *p), "{on}: {} at {p:?}", n.name);
                    }
                }
                // A car whose wings are nodes of their own has every wheel beside its body: each
                // wing says that it is its wheel's, and each corner reaches up to its tyre's top.
                let wings: Vec<&Node> = (f.nodes.iter())
                    .filter(|n| n.name.starts_with("wing_"))
                    .collect();
                for n in &wings {
                    let said = n.extras.as_ref().and_then(|e| e.get(CONTACT));
                    assert_eq!(said, Some(&json!("corner")), "{on}: {}", n.name);
                }
                assert!([0, 4].contains(&wings.len()), "{on}: {}", wings.len());
                // Each corner's box holds its tyre: as fitted where the car is drawn so by sets,
                // else as drawn.
                let sets = k.file().physics.tyres.len();
                let fitted = k.tyre_drawn(&p).filter(|_| sets > 1);
                again.is(s, fitted.is_none(), &on);
                if fitted.is_none() {
                    assert_eq!(*s, outline(&f, None).unwrap(), "{on}");
                }
                for (i, name) in WHEELS.iter().enumerate() {
                    let n = f.node(name).unwrap();
                    let b = match fitted {
                        None => Bounds::of(&faces(n, from)),
                        Some((radius, width)) => {
                            let track = [p.track_front, p.track_rear][i / 2];
                            let mut c = place(n, [0.0; 3], from);
                            c[2] = [-0.5, 0.5][i % 2] * track;
                            let half = [radius, radius, 0.5 * width];
                            Bounds {
                                lo: [0, 1, 2].map(|k| c[k] - half[k]),
                                hi: [0, 1, 2].map(|k| c[k] + half[k]),
                            }
                        }
                    };
                    assert!(within(i + 1, b.lo, b.hi), "{on}: {name} {b:?}");
                    let top = s.piece_y[i + 1].1;
                    assert!(
                        wings.is_empty() || top + off >= b.hi[1],
                        "{on}: {name} to {top}"
                    );
                }
            }
        }
    }
}
