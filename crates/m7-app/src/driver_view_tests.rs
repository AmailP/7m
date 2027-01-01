//! What the driver of a car sees from the seat, measured on the car's file: the road over the
//! dashboard, the dial through the steering wheel and over the HUD, a cabin with no hole in it,
//! no two faces fighting for the same pixels. La Berta, la Paciosa, la Peperina and la Piera; the
//! other cars' cabins are looked at in `car_view::tests`.
//!
//! All in the model's frame and the game's axes (X ahead, Y up, Z right).

use crate::cars::CarKind;
use crate::glb::{self, axes};
use crate::model_contract::without_count;
use bevy::prelude::*;

/// A triangle and its material's place in the file.
type Face = (usize, [Vec3; 3]);

/// A car's file as its driver has it.
struct Seat {
    file: glb::Scene,
    eye: Vec3,
}

/// Where a part stands and turns: its node's origin, the node's Z (towards the driver, for a
/// needle and a steering wheel) and its Y.
struct Pivot {
    at: Vec3,
    axis: Vec3,
    up: Vec3,
}

impl Pivot {
    /// How far a point is along the axis, and how far off it.
    fn along_and_off(&self, p: Vec3) -> (f32, f32) {
        let r = p - self.at;
        let h = r.dot(self.axis);
        (h, (r - self.axis * h).length())
    }
}

impl Seat {
    fn of(kind: CarKind) -> Seat {
        let mut seat = Seat {
            file: glb::read(crate::model_files::car(kind)),
            eye: Vec3::ZERO,
        };
        seat.eye = seat.pivot("camera_forward").at;
        seat
    }

    fn node(&self, name: &str) -> &glb::Node {
        let found = self.file.nodes.iter().find(|n| n.name == name);
        found.unwrap_or_else(|| panic!("no node {name}"))
    }

    fn pivot(&self, name: &str) -> Pivot {
        let n = self.node(name);
        assert_eq!(n.parent, Some(0), "{name}");
        let turn = Quat::from_array(n.rotation);
        let back = |v: Vec3| Vec3::from(axes::vector_back(v.into()));
        Pivot {
            at: back(n.translation.into()),
            axis: back(turn * Vec3::Z),
            up: back(turn * Vec3::Y),
        }
    }

    /// How far a part reaches from its axis: a steering wheel's radius.
    fn radius(&self, name: &str) -> f32 {
        let turns = self.pivot(name);
        let corners = self.faces(&[name]).into_iter().flat_map(|(_, t)| t);
        corners.fold(0.0, |r, p| r.max(turns.along_and_off(p).1))
    }

    /// The knob of the gear lever: its highest point.
    fn knob(&self) -> Vec3 {
        let corners = self.faces(&["gear_lever"]).into_iter().flat_map(|(_, t)| t);
        corners.fold(Vec3::ZERO, |a, p| if p.y > a.y { p } else { a })
    }

    /// The lever's lean in reverse and in each of the car's `N` - 1 gears, as the file has it:
    /// (forwards, to the right) [degrees].
    fn gate<const N: usize>(&self) -> [(f64, f64); N] {
        let says = self.node("gear_lever").extras.as_ref().unwrap();
        let gate = says[crate::model_extras::GATE].as_array().unwrap();
        assert_eq!(gate.len(), 2 * N);
        let at = |i: usize| gate[i].as_f64().unwrap();
        std::array::from_fn(|g| (at(2 * g), at(2 * g + 1)))
    }

    fn faces(&self, names: &[&str]) -> Vec<Face> {
        for name in names {
            self.node(name);
        }
        // (A body in pieces is the whole of it: `body_2`.)
        glb::faces(&self.file, &|n| names.contains(&n) || names.contains(&without_count(n)))
    }

    fn material(&self, name: &str) -> usize {
        let found = self.file.materials.iter().position(|m| m.name == name);
        found.unwrap_or_else(|| panic!("no material {name}"))
    }

    /// The cockpit camera's picture of a point in a 1600 x 900 window [px]: `camera.rs` puts the
    /// camera at the eyes, looking along the car pitched 0.08 rad down, 75 degrees high.
    fn px(&self, p: Vec3) -> Vec2 {
        let d = Quat::from_rotation_z(0.08) * (p - self.eye);
        let f = 450.0 / 37.5f32.to_radians().tan();
        Vec2::new(800.0 + f * d.z / d.x, 450.0 - f * d.y / d.x)
    }

    /// Whether something of `parts` is drawn between the eyes and `p`.
    fn hidden(&self, parts: &[Face], p: Vec3) -> bool {
        let d = p - self.eye;
        nearest(self.eye, d.normalize(), parts, true) < d.length() - 0.004
    }

    /// Where the road shows first over what stands before the driver: the steepest line down
    /// from the eyes in the upright plane through them along the car that clears every part of
    /// `parts` ahead of and below them; the distance ahead of the eyes at which it meets level
    /// ground (the model's y = 0) [m], and the point that limits it.
    fn road_first_seen(&self, parts: &[Face]) -> (f32, Vec3) {
        let eye = self.eye;
        let mut best = (f32::NEG_INFINITY, Vec3::ZERO);
        for (_, v) in parts {
            for k in 0..3 {
                let (a, b) = (v[k], v[(k + 1) % 3]);
                if (a.z - eye.z) * (b.z - eye.z) > 0.0 || a.z == b.z {
                    continue;
                }
                let p = a + (b - a) * ((eye.z - a.z) / (b.z - a.z));
                let slope = (p.y - eye.y) / (p.x - eye.x);
                if p.x > eye.x + 0.15 && p.y < eye.y && slope > best.0 {
                    best = (slope, p);
                }
            }
        }
        (eye.y / -best.0, best.1)
    }
}

/// Where the ray from `o` along `d` meets a triangle: the distance along it, and whether the
/// triangle faces the ray's origin (its front is seen).
fn ray_hit(o: Vec3, d: Vec3, t: &[Vec3; 3]) -> Option<(f32, bool)> {
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let s = o - t[0];
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = d.dot(q) / det;
    if u < 0.0 || v < 0.0 || u + v > 1.0 {
        return None;
    }
    let dist = e2.dot(q) / det;
    (dist > 1e-4).then_some((dist, e1.cross(e2).dot(d) < 0.0))
}

/// How far the first face is that a ray from `o` along `d` meets, of those seen from their
/// front only (`fronts`) or of all (`f32::MAX`: none).
fn nearest(o: Vec3, d: Vec3, faces: &[Face], fronts: bool) -> f32 {
    faces
        .iter()
        .filter_map(|(_, t)| ray_hit(o, d, t))
        .filter(|h| h.1 || !fronts)
        .map(|h| h.0)
        .fold(f32::MAX, f32::min)
}

/// The pairs of triangles of `m` of different materials that face the same way within 2.5
/// degrees, lie less than `gap` apart and overlap by more than 2 mm seen square on: (a corner
/// of each, how far apart).
fn fighting(m: &[Face], gap: f32) -> Vec<(Vec3, Vec3, f32)> {
    let info: Vec<(Vec3, Vec3, f32)> = m
        .iter()
        .map(|(_, t)| {
            let n = (t[1] - t[0]).cross(t[2] - t[0]);
            let c = (t[0] + t[1] + t[2]) / 3.0;
            let r = t.iter().map(|p| (*p - c).length()).fold(0.0, f32::max);
            let r = if n.length() < 1e-9 { -1.0 } else { r };
            (n.normalize_or_zero(), c, r)
        })
        .collect();
    let mut found = Vec::new();
    for i in 0..m.len() {
        let ((n, c, r), (mat, t)) = (info[i], m[i]);
        if r < 0.0 {
            continue;
        }
        // (An axis pair in the triangle's plane.)
        let u = (t[1] - t[0]).normalize();
        let v = n.cross(u);
        let flat = |p: Vec3| Vec2::new((p - c).dot(u), (p - c).dot(v));
        for j in i + 1..m.len() {
            let ((n2, c2, r2), (mat2, t2)) = (info[j], m[j]);
            if r2 < 0.0 || mat == mat2 || n.dot(n2) < 0.999 || (c - c2).length() > r + r2 {
                continue;
            }
            let far = t2.iter().fold(0.0f32, |a, p| a.max((*p - c).dot(n).abs()));
            if far < gap && overlap(&t.map(flat), &t2.map(flat)) > 0.002 {
                found.push((t[0], t2[0], far));
            }
        }
    }
    found
}

/// How deep two triangles in a plane overlap [m]: the least, over the directions square to
/// their edges, of how far their shadows on that direction overlap (negative or zero: apart or
/// only touching).
fn overlap(a: &[Vec2; 3], b: &[Vec2; 3]) -> f32 {
    let mut least = f32::MAX;
    for t in [a, b] {
        for k in 0..3 {
            let e = t[(k + 1) % 3] - t[k];
            let axis = Vec2::new(-e.y, e.x).normalize_or_zero();
            if axis == Vec2::ZERO {
                continue;
            }
            let span = |t: &[Vec2; 3]| {
                t.iter().fold((f32::MAX, f32::MIN), |s, p| {
                    (s.0.min(p.dot(axis)), s.1.max(p.dot(axis)))
                })
            };
            let (sa, sb) = (span(a), span(b));
            least = least.min(sa.1.min(sb.1) - sa.0.max(sb.0));
        }
    }
    least
}

/// The HUD's panels along the bottom of a 1600 x 900 window (left, top, right) [px]: the two
/// dials, the pedals and the steering bar, the clock and the inclinometer. Measured on a picture
/// of the game at that size; they reach the window's foot.
const HUD: [(f32, f32, f32); 3] = [
    (16.0, 684.0, 406.0),
    (680.0, 736.0, 920.0),
    (1194.0, 684.0, 1584.0),
];

/// The radius of the minibus's speedometer, its bright ring included [m] (measured on the file).
const BERTA_DIAL_R: f32 = 0.057;

/// The minibus's road is in view from the seat: from the driver's eyes, straight ahead, a level road
/// shows from 4.8 m ahead of the eyes on (3.7 m ahead of the front bumper), over the wiper, which
/// lies on the foot of the screen's frame; the speedometer and the steering wheel stay under that
/// line. The test prints the figures.
#[test]
fn the_bertas_road_shows_over_the_dashboard() {
    let seat = Seat::of(CarKind::Berta);
    let body = seat.faces(&["body"]);
    let all = [
        "body",
        "cabin",
        "cabin_trim",
        "steering_wheel",
        "needle_speed",
    ];
    let (d, p) = seat.road_first_seen(&seat.faces(&all));
    let nose = (body.iter().flat_map(|(_, t)| t)).fold(f32::MIN, |a, q| a.max(q.x));
    println!(
        "berta: road first seen {d:.2} m ahead of the eyes ({:.2} m ahead of the front bumper), over {p:?}",
        d - (nose - seat.eye.x)
    );
    assert!((4.6..4.95).contains(&d), "{d}");
    assert!(p.x > 1.75 && (p.y - 1.356).abs() < 0.01, "{p:?}");
    // The dial and the wheel alone would let the road show nearer.
    let dial = seat.pivot("needle_speed");
    let mut parts = seat.faces(&["cabin"]);
    parts.retain(|(_, t)| {
        t.iter().all(|p| {
            let (along, off) = dial.along_and_off(*p);
            off < BERTA_DIAL_R + 0.002 && along > -0.1
        })
    });
    assert!(parts.len() > 80, "{} faces of the dial", parts.len());
    parts.extend(seat.faces(&["steering_wheel"]));
    let (d_parts, q) = seat.road_first_seen(&parts);
    println!("berta: the dial and the wheel alone {d_parts:.2} m, over {q:?}");
    assert!(d_parts < d - 0.10, "{d_parts} against {d}, at {q:?}");
}

/// The minibus's driver sits where the physics has him: the eyes over the left of the bench, within
/// 0.10 m of over the seat node's place along the car, behind the front axle, under the roof with
/// a head's height to spare; the wheel within reach, large and near flat, its rim's top under the
/// eyes and its near edge a thigh's thickness over the cushion; the lever's knob within reach,
/// right of the wheel.
#[test]
fn the_bertas_driver_fits() {
    let seat = Seat::of(CarKind::Berta);
    let eye = seat.eye;
    let axle = crate::vehicle_kinds::spec(crate::vehicle_kinds::VehicleKind::Bus).axle_x()[0];
    assert!(eye.x < axle && eye.x > axle - 0.25, "over the front wheels");
    // (The physics' driver: 0.40 m left of the middle, the seat node 1.000 m ahead of
    // mid-wheelbase.)
    assert!((eye.z + 0.40).abs() < 1e-6, "{eye}");
    let node = 1.000 - crate::models::own_car(CarKind::Berta).own_frame.x;
    assert!((eye.x - node).abs() < 0.10, "{eye} against {node}");
    let roof = nearest(eye, Vec3::Y, &seat.faces(&["body"]), false);
    assert!((0.20..0.36).contains(&roof), "{roof}");

    let wheel = seat.pivot("steering_wheel");
    let radius = seat.radius("steering_wheel");
    assert!((wheel.at.z - eye.z).abs() < 1e-6 && wheel.axis.x < 0.0);
    // (Near flat: the column within 25 degrees of upright.)
    assert!(wheel.axis.y > 25f32.to_radians().cos(), "{}", wheel.axis);
    let reach = wheel.at.distance(eye);
    assert!((0.55..0.80).contains(&reach), "{reach}");
    assert!(wheel.at.y + radius < eye.y - 0.08);
    let cushion = eye.y
        - nearest(
            eye,
            Vec3::NEG_Y,
            &seat.faces(&["cabin", "cabin_trim"]),
            true,
        );
    let near = wheel.at.y - radius * (1.0 - wheel.axis.y * wheel.axis.y).sqrt();
    println!("berta: roof {roof:.3} m over the eyes, rim {near:.3} m, cushion {cushion:.3} m up");
    assert!(near - cushion > 0.12, "{near} over {cushion}");

    let knob = seat.knob();
    assert!(
        knob.z > wheel.at.z + radius && knob.distance(eye) < 0.95,
        "{knob}"
    );
}

/// The minibus's speedometer is read from the seat with the HUD on. Seen from the eyes through the
/// cockpit camera at 1600 x 900, every mark of its scale stands in the picture clear of the HUD's
/// panels; with the wheel straight nothing is between the eyes and any mark, and the wheel's rim
/// passes over the dial; turned, the rim stays off the marks at every angle. The dial faces the
/// driver.
///
/// The wheel's hub, whose corners turn with it, stays off the marks at every angle too; a spoke
/// passes over one from 68 degrees of wheel on, as in any car with the dial behind the wheel.
///
/// A known miss, held here so that it does not grow: the foot of the dial's housing, under the
/// scale's open part, is 12 px behind the HUD's pedal panel (and behind the wheel's hub).
#[test]
fn the_bertas_dial_shows() {
    use std::f32::consts::TAU;
    let seat = Seat::of(CarKind::Berta);
    let dial = seat.pivot("needle_speed");
    assert!(dial.axis.dot((seat.eye - dial.at).normalize()) > 0.98);
    let marks: Vec<Vec3> = (seat.faces(&["cabin"]).into_iter())
        .filter(|(m, _)| *m == seat.material("c_EBEBE0"))
        .flat_map(|(_, t)| t)
        .filter(|p| p.distance(dial.at) < BERTA_DIAL_R)
        .collect();
    assert_eq!(marks.len(), 13 * 6, "13 marks of two faces");
    let left = dial.axis.cross(dial.up);
    let ring: Vec<Vec3> = (0..24)
        .map(|k| (k as f32 / 24.0 * TAU).sin_cos())
        .map(|(s, c)| dial.at + (left * s + dial.up * c) * BERTA_DIAL_R - dial.axis * 0.002)
        .collect();
    let bounds = |all: &[Vec3]| {
        let px = all.iter().map(|p| seat.px(*p));
        px.fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)))
    };
    let ((lo, hi), (top, foot)) = (bounds(&marks), bounds(&ring));
    println!("berta dial in the picture: marks {lo:.0} to {hi:.0}, housing {top:.0} to {foot:.0} px");
    assert!(top.x > 0.0 && foot.x < 1600.0 && top.y > 0.0 && foot.y < 900.0);
    for (x0, y0, x1) in HUD {
        // (How far off the panel, beside it or over it.)
        let gap = |lo: Vec2, hi: Vec2| (x0 - hi.x).max(lo.x - x1).max(y0 - hi.y);
        let (scale, housing) = (gap(lo, hi), gap(top, foot));
        println!("  off the HUD panel at x {x0:.0}: marks {scale:.0} px, housing {housing:.0} px");
        assert!(scale >= 4.0, "{scale}");
        assert!(housing >= -13.0, "{housing}");
    }

    let wheel = seat.pivot("steering_wheel");
    let still = seat.faces(&["steering_wheel"]);
    let mut before = seat.faces(&["cabin", "cabin_trim", "gear_lever"]);
    before.extend(&still);
    for p in &marks {
        assert!(!seat.hidden(&before, *p), "{p} {}", seat.px(*p));
    }
    let off = |p: &Vec3| wheel.along_and_off(*p).1;
    let radius = (still.iter().flat_map(|(_, t)| t)).fold(0.0f32, |r, p| r.max(off(p)));
    // The rim, 20 mm thick: its inner edge over the dial, in the picture.
    let inner = wheel.at + wheel.up * (radius - 0.020);
    let over = top.y - seat.px(inner).y;
    println!("  the rim's inner edge {over:.0} px over the dial's top");
    assert!(over >= 8.0, "{over}");
    let turned = |parts: &[Face], deg: i32| -> Vec<Face> {
        let q = Quat::from_axis_angle(wheel.axis, (deg as f32).to_radians());
        let turn = |p: Vec3| wheel.at + q * (p - wheel.at);
        parts.iter().map(|(m, t)| (*m, t.map(turn))).collect()
    };
    let mut rim = still.clone();
    rim.retain(|(_, t)| t.iter().all(|p| off(p) > radius - 0.025));
    let mut first = i32::MAX;
    for deg in (-180..180).step_by(3) {
        let covers = |parts: &[Face]| {
            let now = turned(parts, deg);
            marks.iter().any(|p| seat.hidden(&now, *p))
        };
        assert!(!covers(&rim), "the rim at {deg} degrees");
        if covers(&still) {
            first = first.min(deg.abs());
        }
    }
    println!("  a spoke crosses a mark from {first} degrees of wheel on");
    assert!(first >= 66, "{first}");
}

/// The minibus's cabin is closed. The body is drawn from outside only, so from inside the cabin's
/// faces stand between the driver and the outside. From the eyes in every direction (2 degree
/// steps), the first thing drawn is a face of the cabin seen from its front, or a pane, or what of
/// the body frames one (within 2 cm before it); never another face of the body, never nothing.
/// Then the same with the head moved 0.10 m towards the middle and 0.05 m forward, for what only
/// shows off the line, with the driver turned to look back (where `camera::cockpit_seat` takes the
/// eyes), and from a passenger's eyes on the middle bench.
#[test]
fn the_bertas_cabin_is_closed() {
    let seat = Seat::of(CarKind::Berta);
    let cabin = seat.faces(&["cabin", "cabin_trim"]);
    let (body, glass) = (seat.faces(&["body"]), seat.faces(&["glass"]));
    let eyes = [
        seat.eye,
        seat.eye + Vec3::new(0.05, 0.0, 0.10),
        seat.eye + Vec3::new(-0.09, 0.0, 0.19),
        Vec3::new(-0.25, 1.50, 0.0),
    ];
    let mut open = Vec::new();
    for eye in eyes {
        for pitch in (-88..=88).step_by(2) {
            for yaw in (-180..180).step_by(2) {
                // (A little off the car's middle plane, where faces meet edge to edge.)
                let (y, p) = (
                    (yaw as f32 + 0.37).to_radians(),
                    (pitch as f32).to_radians(),
                );
                let d = Vec3::new(p.cos() * y.cos(), p.sin(), p.cos() * y.sin());
                // (The cabin and the body are drawn from their fronts; a pane is a way out from
                // either side.)
                let inside = nearest(eye, d, &cabin, true).min(nearest(eye, d, &glass, false));
                let skin = nearest(eye, d, &body, true);
                if inside == f32::MAX || inside > skin + 0.02 {
                    open.push((eye, pitch, yaw, skin));
                }
            }
        }
    }
    for (eye, pitch, yaw, skin) in open.iter().take(100) {
        println!("berta: open from {eye}, pitch {pitch} yaw {yaw}: the body {skin:.2} m off");
    }
    assert_eq!(open.len(), 0);
}

/// Nothing flickers in the minibus: two faces of different materials that look the same way, lie over
/// each other and are less than 1.5 mm apart fight for the same pixels. There is no such pair among
/// the cabin's parts as they stand, and none among the body's own faces and the glass. Any pair is
/// printed.
#[test]
fn nothing_flickers_in_the_berta() {
    let seat = Seat::of(CarKind::Berta);
    let inside = [
        "cabin",
        "cabin_trim",
        "needle_speed",
        "steering_wheel",
        "gear_lever",
    ];
    for names in [&inside[..], &["body", "glass"][..]] {
        let found = fighting(&seat.faces(names), 0.0015);
        println!("berta {names:?}: {} pairs of faces fighting", found.len());
        for (a, b, gap) in found.iter().take(40) {
            println!("  {gap:.5} m apart: {a:?} and {b:?}");
        }
        assert!(found.is_empty(), "{names:?}: {}", found.len());
    }
}

/// The minibus's lever leans the right way in each of the four gears and in reverse: first and second
/// on the driver's side, third and fourth beside them, the odd gears forwards; reverse out beyond
/// second, back.
#[test]
fn the_bertas_lever_leans_into_its_gears() {
    let [reverse, first, second, third, fourth] = Seat::of(CarKind::Berta).gate();
    assert!(first.0 > 0.0 && second.0 < 0.0 && third.0 > 0.0 && fourth.0 < 0.0);
    assert!(first.1 < 0.0 && second.1 < 0.0 && third.1 > 0.0 && fourth.1 > 0.0);
    assert!(reverse.0 < 0.0 && reverse.1 < second.1);
}

/// La Paciosa's road is well in view over the dashboard and the bonnet: from the driver's eyes,
/// straight ahead, a level road shows from 8.3 m ahead of the eyes on (6.1 m ahead of the front
/// bumper), and what hides the nearer road is the bonnet's front edge. The dashboard, the dials
/// and the steering wheel stay under that line with room: alone they would show the road from
/// 5.9 m, over the wheel's rim. The test prints the figures.
#[test]
fn la_paciosas_road_shows_over_the_dashboard() {
    let seat = Seat::of(CarKind::Paciosa);
    let body = seat.faces(&["body"]);
    let inside = [
        "cabin",
        "cabin_trim",
        "steering_wheel",
        "needle_speed",
        "needle_revs",
    ];
    let cabin = seat.faces(&inside);
    let (d, p) = seat.road_first_seen(&[&body[..], &cabin[..]].concat());
    let nose = (body.iter().flat_map(|(_, t)| t)).fold(f32::MIN, |a, q| a.max(q.x));
    println!(
        "la Paciosa: road first seen {d:.2} m ahead of the eyes ({:.2} m ahead of the front bumper), over {p:?}",
        d - (nose - seat.eye.x)
    );
    assert!((7.0..9.0).contains(&d), "{d}");
    assert!(p.x > 1.9, "{p:?}");
    let (d_cabin, q) = seat.road_first_seen(&cabin);
    println!("la Paciosa: the cabin alone {d_cabin:.2} m, over {q:?}");
    assert!(d_cabin < d - 1.5, "{d_cabin} against {d}, at {q:?}");
}

/// La Paciosa's driver has room: the eyes on the left, under the roof with a head's height to
/// spare; the wheel within reach in front of the chest, its rim's top under the eyes; the lever's
/// knob within reach, right of the wheel; both dials facing the eyes.
#[test]
fn la_paciosas_driver_fits() {
    let seat = Seat::of(CarKind::Paciosa);
    let eye = seat.eye;
    assert!(eye.z < 0.0, "left-hand drive");
    for part in ["body", "cabin"] {
        let roof = nearest(eye, Vec3::Y, &seat.faces(&[part]), false);
        println!("la Paciosa: {part} {roof:.3} m over the eyes");
        assert!((0.17..0.30).contains(&roof), "{part}: {roof}");
    }
    let wheel = seat.pivot("steering_wheel");
    let radius = seat.radius("steering_wheel");
    assert!((wheel.at.z - eye.z).abs() < 1e-6 && wheel.axis.x < 0.0 && wheel.axis.y > 0.0);
    let reach = wheel.at.distance(eye);
    assert!((0.45..0.65).contains(&reach), "{reach}");
    assert!(wheel.at.y + radius < eye.y - 0.08);
    let knob = seat.knob();
    assert!(
        knob.z > wheel.at.z + radius && knob.distance(eye) < 0.80,
        "{knob}"
    );
    for needle in ["needle_speed", "needle_revs"] {
        let dial = seat.pivot(needle);
        let faces = dial.axis.dot((eye - dial.at).normalize());
        assert!(faces > 0.98, "{needle}: {faces}");
    }
}

/// La Paciosa's lever leans the right way in each of the four gears and in reverse: first and
/// second on the driver's side, third and fourth beside them, the odd gears forwards; reverse out
/// beyond fourth.
#[test]
fn la_paciosas_lever_leans_into_its_gears() {
    let [reverse, first, second, third, fourth] = Seat::of(CarKind::Paciosa).gate();
    assert!(first.0 > 0.0 && second.0 < 0.0 && third.0 > 0.0 && fourth.0 < 0.0);
    assert!(first.1 < 0.0 && second.1 < 0.0 && third.1 > 0.0 && fourth.1 > 0.0);
    assert!(reverse.1 > fourth.1);
}

/// La Peperina's road is in view over the dashboard, the wheel and the short nose: from the
/// driver's eyes, straight ahead, a level road shows from 6.8 m ahead of the eyes on (4.7 m
/// ahead of the front bumper), over the bonnet; the dashboard and the dials alone would show it
/// from 5.8 m, the low steering wheel from 4.9 m. The test prints the figures.
#[test]
fn la_peperinas_road_shows_over_the_dashboard() {
    let seat = Seat::of(CarKind::Peperina);
    let body = seat.faces(&["body"]);
    let cabin = seat.faces(&[
        "cabin",
        "cabin_trim",
        "steering_wheel",
        "needle_speed",
        "needle_revs",
    ]);
    let (d, p) = seat.road_first_seen(&[&body[..], &cabin[..]].concat());
    let nose = (body.iter().flat_map(|(_, t)| t)).fold(f32::MIN, |a, q| a.max(q.x));
    println!(
        "la Peperina: road first seen {d:.2} m ahead of the eyes ({:.2} m ahead of the front bumper), over {p:?}",
        d - (nose - seat.eye.x)
    );
    assert!((6.0..7.5).contains(&d), "{d}");
    assert!(p.x > 1.2, "{p:?}");
    let (d_cabin, q) = seat.road_first_seen(&cabin);
    let (d_wheel, r) = seat.road_first_seen(&seat.faces(&["steering_wheel"]));
    println!("la Peperina: the cabin alone {d_cabin:.2} m, over {q:?}; its wheel {d_wheel:.2} m, over {r:?}");
    assert!(d_cabin < d - 0.5, "{d_cabin} against {d}, at {q:?}");
    assert!(d_wheel < d_cabin - 0.5, "{d_wheel} against {d_cabin}");
}

/// La Peperina's driver has room: the eyes on the left, under the roof with a helmet's height to
/// spare (some 0.14 m over the eyes); the wheel within reach, its rim's top under the eyes; the
/// tall lever's knob within reach, right of the wheel and close under its rim's top; both dials
/// facing the eyes.
#[test]
fn la_peperinas_driver_fits() {
    let seat = Seat::of(CarKind::Peperina);
    let eye = seat.eye;
    assert!(eye.z < 0.0, "left-hand drive");
    for part in ["body", "cabin"] {
        let roof = nearest(eye, Vec3::Y, &seat.faces(&[part]), false);
        println!("la Peperina: {part} {roof:.3} m over the eyes");
        assert!((0.17..0.30).contains(&roof), "{part}: {roof}");
    }
    let wheel = seat.pivot("steering_wheel");
    let radius = seat.radius("steering_wheel");
    assert!((wheel.at.z - eye.z).abs() < 1e-6 && wheel.axis.x < 0.0 && wheel.axis.y > 0.0);
    let reach = wheel.at.distance(eye);
    assert!((0.45..0.65).contains(&reach), "{reach}");
    let top = wheel.at.y + radius * wheel.up.y;
    assert!(top < eye.y - 0.08, "{top}");
    let knob = seat.knob();
    assert!(
        knob.z > wheel.at.z + radius && knob.y < top && knob.distance(eye) < 0.70,
        "{knob}"
    );
    for needle in ["needle_speed", "needle_revs"] {
        let dial = seat.pivot(needle);
        let faces = dial.axis.dot((eye - dial.at).normalize());
        assert!(faces > 0.98, "{needle}: {faces}");
    }
}

/// La Peperina's lever leans the right way in each of the five gears and in reverse: first and
/// second on the driver's side, third and fourth in the middle, fifth on the right, the odd gears
/// forwards; reverse behind fifth.
#[test]
fn la_peperinas_lever_leans_into_its_gears() {
    let [reverse, first, second, third, fourth, fifth] = Seat::of(CarKind::Peperina).gate();
    assert!(first.0 > 0.0 && second.0 < 0.0 && third.0 > 0.0 && fourth.0 < 0.0 && fifth.0 > 0.0);
    assert!(first.1 < 0.0 && second.1 < 0.0 && fifth.1 > 0.0);
    assert!(third.1 == 0.0 && fourth.1 == 0.0);
    assert!(reverse.0 < 0.0 && reverse.1 == fifth.1);
}

/// La Piera's road is in view over the dashboard and the short nose: from the driver's eyes,
/// straight ahead, a level road shows from 5.8 m ahead of the eyes on (4.1 m ahead of the front
/// bumper), over the dashboard's top; the body alone would show it from 5.7 m, the steering wheel
/// from 5.4 m. The test prints the figures.
#[test]
fn la_pieras_road_shows_over_the_dashboard() {
    let seat = Seat::of(CarKind::Piera);
    let body = seat.faces(&["body"]);
    let cabin = seat.faces(&[
        "cabin",
        "cabin_trim",
        "steering_wheel",
        "needle_speed",
    ]);
    let (d, p) = seat.road_first_seen(&[&body[..], &cabin[..]].concat());
    let nose = (body.iter().flat_map(|(_, t)| t)).fold(f32::MIN, |a, q| a.max(q.x));
    println!(
        "la Piera: road first seen {d:.2} m ahead of the eyes ({:.2} m ahead of the front bumper), over {p:?}",
        d - (nose - seat.eye.x)
    );
    assert!((5.5..6.1).contains(&d), "{d}");
    assert!((0.70..0.77).contains(&p.x), "{p:?}");
    let (d_body, q) = seat.road_first_seen(&body);
    let (d_wheel, r) = seat.road_first_seen(&seat.faces(&["steering_wheel"]));
    println!(
        "la Piera: the body alone {d_body:.2} m, over {q:?}; the wheel {d_wheel:.2} m, over {r:?}"
    );
    assert!(d_body < d - 0.05, "{d_body} against {d}, at {q:?}");
    assert!(d_wheel < d - 0.2, "{d_wheel} against {d}");
}

/// La Piera's driver has room: the eyes on the left, under the closed roof with a head's height to
/// spare, and nothing over them under the open one; the wheel, 400 mm across, within reach on a
/// column that rises to the driver, its rim's top under the eyes; the lever's knob within reach,
/// right of the wheel; the dial facing the eyes, over the wheel's hub and read under the top of
/// its rim. And the cabin stays inside the body.
#[test]
fn la_pieras_driver_fits() {
    let seat = Seat::of(CarKind::Piera);
    let eye = seat.eye;
    assert!(eye.z < 0.0, "left-hand drive");
    let roof = nearest(eye, Vec3::Y, &seat.faces(&["roof_fabric"]), false);
    println!("la Piera: the closed cloth {roof:.3} m over the eyes");
    assert!((0.17..0.30).contains(&roof), "{roof}");
    let open = seat.faces(&["cabin", "cabin_trim", "roof_open_rim"]);
    let over = nearest(eye, Vec3::Y, &open, false);
    assert_eq!(over, f32::MAX, "over the eyes under the open roof");
    for p in open.iter().flat_map(|(_, t)| t) {
        let along = (-1.07..0.94).contains(&p.x);
        let up = (0.18..1.33).contains(&p.y);
        assert!(along && up && p.z.abs() < 0.66, "{p:?}");
    }
    let wheel = seat.pivot("steering_wheel");
    let radius = seat.radius("steering_wheel");
    assert!((radius - 0.200).abs() < 1e-3, "{radius}");
    assert!((wheel.at.z - eye.z).abs() < 1e-6 && wheel.axis.x < 0.0 && wheel.axis.y > 0.0);
    let reach = wheel.at.distance(eye);
    assert!((0.45..0.65).contains(&reach), "{reach}");
    let top = wheel.at + radius * wheel.up;
    assert!(top.y < eye.y - 0.08, "{top}");
    let knob = seat.knob();
    assert!(
        knob.z > wheel.at.z + radius && knob.distance(eye) < 0.80,
        "{knob}"
    );
    let dial = seat.pivot("needle_speed");
    let faces = dial.axis.dot((eye - dial.at).normalize());
    assert!(faces > 0.98, "{faces}");
    // How steeply down from the eyes a point is seen: the needle's highest reach is under the
    // rim's top, and the dial's middle over the hub.
    let slope = |p: Vec3| (p.y - eye.y) / (p.x - eye.x);
    let tip = dial.at + seat.radius("needle_speed") * dial.up;
    assert!(
        slope(tip) < slope(top),
        "the dial is read through the wheel"
    );
    assert!(slope(dial.at) > slope(wheel.at) && dial.at.x > wheel.at.x);
}

/// La Piera's lever leans the right way in each of the four gears and in reverse: first and second
/// on the driver's side, third and fourth beside them, the odd gears forwards; reverse outside
/// first, back.
#[test]
fn la_pieras_lever_leans_into_its_gears() {
    let [reverse, first, second, third, fourth] = Seat::of(CarKind::Piera).gate();
    assert!(first.0 > 0.0 && second.0 < 0.0 && third.0 > 0.0 && fourth.0 < 0.0);
    assert!(first.1 < 0.0 && second.1 < 0.0 && third.1 > 0.0 && fourth.1 > 0.0);
    assert!(reverse.0 < 0.0 && reverse.1 < first.1);
}
