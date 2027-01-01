//! What the vehicles' shapes must have, measured on the model files that ship.

use super::*;
use crate::cars::CarKind;
use crate::glb;
use crate::model_contract::{without_count, WHEELS};
use crate::vehicle_kinds::spec;

/// The wheels in a kind's file are as large as its figures say, within 1 cm. Catches: a file whose wheels are
/// scaled, which the reader lets through. (La Peperina's file
/// has her slicks, 8 mm larger than the road tyres of her figures.)
#[test]
fn the_wheels_are_as_large_as_the_figures() {
    for kind in VehicleKind::ALL {
        let file = match kind.car() {
            Some(car) if kind.folder().model.is_none() => crate::model_files::car(car),
            _ => &kind.folder().model.as_ref().expect("a file of its own").1,
        };
        let s = glb::read(file);
        for (wheel, at) in s.nodes.iter().filter_map(|n| Some((WHEELS.iter().find(|w| **w == n.name)?, n))) {
            // (Across its own axle: some wheels stand with their camber and toe.)
            let centre = Vec3::from(glb::axes::vector_back(at.translation));
            let upright = glb::axes::rotation_back(Quat::from_array(at.rotation)).inverse();
            let radius = (glb::faces(&s, &|n| n == *wheel).iter())
                .flat_map(|(_, t)| t)
                .map(|p| (upright * (*p - centre)).truncate().length())
                .fold(0.0, f32::max);
            let want = spec(kind).tyre_diameter;
            assert!((2.0 * radius - want).abs() <= 0.01, "{} {wheel}: {:.3} m, its figure {want:.3}", kind.name(), 2.0 * radius);
        }
    }
}

/// One sees out of every car: ahead from the driver's eye, and to both sides and behind from the
/// middle of the car at the eye's height (the driver's own seat may be in the way), the first thing
/// is glass, or nothing in an open car. (La Visiera has her engine behind the seats, and no window
/// straight behind.) Catches: a painted face in a window, a panel across the tailgate.
#[test]
fn one_sees_out_of_every_car() {
    for car in CarKind::ALL {
        let s = glb::read(crate::model_files::car(car));
        let shell = |n: &str| ["body", "glass"].contains(&without_count(n)) || n.starts_with("cabin");
        let faces = glb::faces(&s, &shell);
        let eye = s.nodes.iter().find(|n| n.name == "camera_forward").expect("the driver's eye");
        let eye = Vec3::from(glb::axes::vector_back(eye.translation));
        let middle = eye.with_z(0.0);
        for (way, from, along) in [
            ("ahead", eye, Vec3::X),
            ("left", middle, Vec3::new(0.3, 0.0, -1.0)),
            ("right", middle, Vec3::new(0.3, 0.0, 1.0)),
            ("behind", middle, Vec3::NEG_X),
        ] {
            let met = |t: &[Vec3; 3]| -> Option<f32> {
                let (a, b) = (t[1] - t[0], t[2] - t[0]);
                let p = along.cross(b);
                let det = a.dot(p);
                let (from, q) = (from - t[0], (from - t[0]).cross(a));
                let (u, v, far) = (from.dot(p) / det, along.dot(q) / det, b.dot(q) / det);
                (det.abs() > 1e-9 && u >= 0.0 && v >= 0.0 && u + v <= 1.0 && far > 1e-4).then_some(far)
            };
            let hits = faces.iter().filter_map(|(m, t)| Some((met(t)?, &s.materials[*m].name)));
            let first = hits.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, m)| m.as_str());
            let open = first.is_none_or(|m| m.starts_with("glass"));
            let engine = car.key() == "visiera" && way == "behind";
            assert_eq!(open, !engine, "{} {way}: {first:?}", car.key());
        }
    }
}

/// `--show-vehicle` finds a kind by its name, and a colour by its number or its name.
#[test]
fn show_spec_parses() {
    assert_eq!(parse_show("bus").unwrap(), (VehicleKind::Bus, 0));
    assert_eq!(parse_show("piera,2").unwrap(), (VehicleKind::Piera, 2));
    assert_eq!(
        parse_show("piera,mint").unwrap(),
        (VehicleKind::Piera, 3)
    );
    assert_eq!(
        parse_show("paciosa,bronze").unwrap(),
        (VehicleKind::Paciosa, 7)
    );
    assert_eq!(
        parse_show("codamozza").unwrap(),
        (VehicleKind::Codamozza, 0)
    );
    assert_eq!(
        // (one of her own colours, by its place among them)
        parse_show("lepre,orange_red").unwrap(),
        (VehicleKind::Lepre, 1)
    );
    assert_eq!(
        parse_show("camoscio,red,body").unwrap(),
        (VehicleKind::Camoscio, 2)
    );
    assert_eq!(
        parse_show("peperina,sea_blue").unwrap(),
        (VehicleKind::Peperina, 5)
    );
    assert!(parse_show("berta").is_err());
    assert!(parse_show("bus,plaid").is_err());
}

/// A parked vehicle is as solid as it is large: the box that a car hits is its length by its width,
/// where it stands and turned as it stands.
#[test]
fn collider_covers_the_footprint() {
    for kind in VehicleKind::ALL {
        let d = kind.dims();
        let crate::layout::Shape::Turned { c, half, turn } = obstacle(kind, [10.0, -5.0], 0.3).shape else {
            panic!("{}: not a turned box", kind.name())
        };
        assert!((2.0 * half[0] - d.x as f64).abs() < 1e-6);
        assert!((2.0 * half[1] - d.z as f64).abs() < 1e-6);
        assert_eq!((c, turn), ([10.0, -5.0], 0.3));
    }
}

/// What stands in the room of la Paciosa's rear axle, with the car at rest: the housing between her
/// wheels moves with them, the body does not. Two known misses, held here so that no other joins
/// them (`models/cars/paciosa/README.md`): the dark plate under the body, and the closed box of the
/// cabin with the rear seat on it. Catches: trim or floor put where the axle moves.
#[test]
fn la_paciosas_axle_has_no_more_in_its_way() {
    let s = glb::read(crate::model_files::car(CarKind::Paciosa));
    let of = |name: &str| glb::faces(&s, &|n| n == name);
    let axle = of("axle_rear");
    let housing = axle.iter().flat_map(|(_, t)| t).filter(|p| p.z.abs() < 0.2);
    let (lo, hi) = housing.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    assert!(hi.y - lo.y > 0.15, "no housing: {lo:?} {hi:?}");
    let within = |t: &[Vec3; 3]| {
        let (a, b) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
        a.cmplt(hi).all() && b.cmpgt(lo).all()
    };
    // (the part, its material, and how many of its triangles reach into the room)
    let mut found = std::collections::BTreeMap::new();
    for n in s.nodes.iter().filter(|n| n.name != "axle_rear") {
        for (m, _) in of(&n.name).iter().filter(|(_, t)| within(t)) {
            *found.entry((n.name.as_str(), s.materials[*m].name.as_str())).or_insert(0) += 1;
        }
    }
    let known = [(("body", "dark"), 2), (("cabin", "c_29292B"), 2), (("cabin", "c_805430"), 4)];
    assert_eq!(found.into_iter().collect::<Vec<_>>(), known);
}
