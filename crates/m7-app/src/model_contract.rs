//! The names in a car model's GLB file: one table for the file written (`model_export`) and
//! the file read (`models`). `docs/developing.md` ("Car models as GLB files") lists them for
//! whoever edits the files; a name outside it is refused when a file is read.

use crate::cars::CarKind;
use crate::figure_contract::is_mark;
use crate::model_extras::is_rod;
use crate::vehicle_kinds::VehicleKind;
use crate::vehicles::ROLE_COLOURS;
use m7_physics::params::Suspension;

/// The wheels, in the physics' order.
pub const WHEELS: [&str; 4] = ["wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr"];

/// The materials with a name of their own, beside the shared colours' (`ROLE_COLOURS`).
pub const PAINT: &str = "paint";
pub const GLASS: &str = "glass";
/// The corners carry the colours.
pub const CORNERS: &str = "vertex_colours";
/// The end of a dull surface's material name.
pub const MATT_SUFFIX: &str = "_matt";

/// The nodes of one file.
pub struct Contract {
    /// The one root's name: the kind's or the car's.
    pub root: &'static str,
    /// Its root may have another name: a car's file that lies in a folder of another name.
    pub any_root: bool,
    /// The parts it must have.
    pub parts: Vec<&'static str>,
    /// Those it may have beside them.
    pub may: Vec<&'static str>,
    /// The parts that may come again as `NAME_2`, `NAME_3`, ... (those that do not move).
    pub repeats: Vec<&'static str>,
    /// Other names it may have, told by how they are made.
    pub also: fn(&str) -> bool,
    /// What a material is, by its name; the error says what is wrong with it.
    pub materials: fn(&str) -> Result<MaterialIs, String>,
}

impl Contract {
    /// Whether a node (not the root) may have this name.
    pub fn knows(&self, name: &str) -> bool {
        let has = |n: &str| self.parts.contains(&n) || self.may.contains(&n);
        let repeat = self.repeats.contains(&without_count(name));
        has(name) || repeat || attachment(name) || (self.also)(name)
    }
}

/// What is fixed on the body and bends or breaks off before the body touches anything, and
/// what lies on its surface (a number plate, what a trim adds): a node of its own for each, on
/// every model, driven and parked. Drawn with the body. What gives way is no part of the body's
/// size; what lies on the surface is measured with it (`measured`). A name that ends in `_`
/// takes a word after it that says which (`mirror_l`, `wiper_rear`); any of them may come again
/// (`rack_bar_2`).
pub const ATTACHMENTS: [(&str, &str); 9] = [
    ("mirror_", "a door mirror and its stalk"),
    ("wiper_", "a wiper, its arm and its blade"),
    ("aerial", "the radio's aerial"),
    (
        "tailpipe",
        "the exhaust's end outside the body, or a pipe along its side",
    ),
    ("rack_", "a roof rack and what it stands on"),
    ("hoop", "an open car's roll-over hoop and its stays"),
    (
        "trim_",
        "what a trim adds on the body: added lamps, a stripe, a strip along the side",
    ),
    ("plate_", "a number plate"),
    ("mudflap_", "a mudflap behind a wheel"),
];

/// Whether this is a word that ends a name and says which: small letters, digits and `_`, a
/// letter first.
pub fn word(w: &str) -> bool {
    let plain = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_';
    w.starts_with(|c: char| c.is_ascii_lowercase()) && w.bytes().all(plain)
}

/// Whether a node is an attachment (`ATTACHMENTS`), by its name.
pub fn attachment(name: &str) -> bool {
    (ATTACHMENTS.iter()).any(|(n, _)| match n.ends_with('_') {
        true => name.strip_prefix(n).is_some_and(word),
        false => without_count(name) == *n,
    })
}

/// Whether a node is a place only, with nothing drawn of it, by its name: a figure's marker
/// (`figure_contract::mark`), the end of a rod (`model_extras::rod`) or a lamp's place
/// (`lamp_file::light`).
fn is_place(name: &str) -> bool {
    is_mark(name) || is_rod(name) || crate::lamp_file::light(name).is_some()
}

/// Whether an attachment lies on the body's surface, by its name: it is measured with the body.
pub fn measured(name: &str) -> bool {
    (name.starts_with("trim_") || name.starts_with("plate_")) && attachment(name)
}

/// A name without the `_2`, `_3`, ... of a repeat. (Up to `_99`: longer numbers are shares
/// and colours, `paint_139`, `c_131314`.)
pub fn without_count(name: &str) -> &str {
    match name.rsplit_once('_') {
        Some((base, n)) if matches!(n.parse::<u32>(), Ok(2..=99)) && !n.starts_with('0') => base,
        _ => name,
    }
}

/// What every model has, and all that a parked vehicle's own file has.
///
/// `glass` holds the windows only. Of a closed piece in it a driven car leaves out the faces
/// that look at the driver (`model_car::panes`), which is right for a pane and would open a
/// lamp's lens or a mirror's glass: those belong to `body`, with a material of their own.
fn parked_parts() -> Vec<&'static str> {
    ["body", "glass"].into_iter().chain(WHEELS).collect()
}

/// What a node of a car's full file is of the parked vehicle drawn from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParkedPart {
    Body,
    Glass,
    Wheel(usize),
    /// Beside the body (`ATTACHMENTS`).
    Attachment,
}

/// The parked part that a node of a car's full file is (`body_2` too). The city car is parked
/// with its cloth roof closed: that is of the body. None: a cabin, what moves in it, the
/// roof's underside, an axle, a view are the driven car's.
pub fn parked_part(name: &str) -> Option<ParkedPart> {
    match name {
        "roof_fabric" => Some(ParkedPart::Body),
        _ if attachment(name) => Some(ParkedPart::Attachment),
        _ => match without_count(name) {
            "body" => Some(ParkedPart::Body),
            "glass" => Some(ParkedPart::Glass),
            _ => (WHEELS.iter().position(|w| *w == name)).map(ParkedPart::Wheel),
        },
    }
}

/// Whether a node is a part of a roof that opens: `roof_` and a word. When it is there, the node
/// says itself (`model_extras::SHOWN`).
pub fn roof_part(name: &str) -> bool {
    name.strip_prefix("roof_").is_some_and(|word| !word.is_empty())
}

/// Whether a car's roof opens: it has the option.
fn roof_opens(kind: CarKind) -> bool {
    crate::cars::options::find(kind, crate::cars::options::Role::Roof).is_some()
}

fn is_place_or_roof(name: &str) -> bool {
    is_place(name) || roof_part(name)
}

/// Whether a part may come in pieces (`Contract::repeats`): one that no code moves.
fn stands_still(name: &str) -> bool {
    matches!(name, "body" | "glass") || name.starts_with("cabin")
}

/// A parked vehicle's file. (`any_root`: the caller says, `models::parked_from`.)
pub fn parked(kind: VehicleKind) -> Contract {
    Contract {
        root: kind.name(),
        any_root: false,
        parts: parked_parts(),
        may: Vec::new(),
        repeats: Vec::new(),
        also: |_| false,
        materials: material,
    }
}

/// A car's full file given for a parked kind, whose nodes are `names`: the parts of the car
/// the kind is tied to (`VehicleKind::car`), or of any car for a kind without one, of which
/// it needs only the parked ones. None: a parked vehicle's own file. A full one has a part
/// that only a driven car has, or the car's name on its root where that is not the kind's
/// own word (the minibus, whose parked kind is il Bus).
pub fn full(kind: VehicleKind, names: &[String]) -> Option<Contract> {
    let own = parked(kind);
    let cars: Vec<CarKind> = match kind.car() {
        Some(car) => vec![car],
        None => CarKind::all().collect(),
    };
    let mut all = Contract {
        may: Vec::new(),
        also: if kind.car().is_some_and(roof_opens) { is_place_or_roof } else { is_place },
        ..parked(kind)
    };
    for car in cars {
        let c = driven(car);
        all.may.extend(c.parts.into_iter().chain(c.may));
        all.repeats.extend(c.repeats);
    }
    let has = |name: &str| names.iter().any(|n| n == name);
    let cars_root = kind.car().map(|c| c.key()).filter(|k| *k != own.root);
    let cars_root = cars_root.filter(|k| has(k) && !has(own.root));
    // (An attachment is any model's.)
    let own_part = |n: &str| parked_parts().contains(&without_count(n)) || attachment(n);
    let more = (names.iter()).any(|n| all.knows(n) && !own_part(n));
    all.root = cars_root.unwrap_or(own.root);
    (more || cars_root.is_some()).then_some(all)
}

/// The parts a car's file can ask of its model (`cars::game::Model::needs`), each moved or lit by
/// the code.
pub const PARTS: [&str; 12] = [
    "steering_wheel",
    "needle_speed",
    "needle_revs",
    "gear_lever",
    "transfer_lever",
    "wing_fl",
    "wing_fr",
    "shift_lamp_1",
    "shift_lamp_2",
    "shift_lamp_3",
    "shift_lamp_4",
    "shift_lamp_5",
];

/// A driven car's file: the parts every car has, and each car's own.
///
/// It needs what every car has, what its file asks (`cars::game::Model`) and what its physics and
/// its options have code move or show and hide. A cabin
/// that only stands there (`cabin`, and the dull `cabin_trim` of any cabin) may be there or
/// not, on every car, and so may the markers of the figures in its seats
/// (`figure_contract::mark`), which have no faces: that a car's own file has the driver's seat
/// is asked when it is read (`models::driven_from`), as the same car parked needs none. The
/// driver's eye is needed, `camera_forward`: the cockpit camera stands there.
pub fn driven(kind: CarKind) -> Contract {
    let mut parts = parked_parts();
    parts.push("camera_forward");
    parts.extend(kind.game().model.needs.iter().map(String::as_str));
    // (A rigid axle's housing is seen, and moves with its wheels.)
    if matches!(kind.file().physics.front.suspension, Suspension::SteeredLeafAxle(_)) {
        parts.push("axle_front");
    }
    if matches!(kind.file().physics.rear.suspension, Suspension::LeafAxle(_) | Suspension::FourLink(_) | Suspension::PanhardAxle(_)) {
        parts.push("axle_rear");
    }
    let roof = roof_opens(kind);
    if roof {
        parts.push("roof_fabric");
    }
    // The cabins; moving parts that not every car has (`model_car` turns them by what their
    // nodes say, `model_extras`); and the view looking back, where the game carries the
    // driver's eye itself.
    let mut may = vec![
        "cabin",
        "cabin_trim",
        "steering_wheel",
        "needle_speed",
        "needle_revs",
        "gear_lever",
        "camera_back",
    ];
    // (Its front wings turn with the wheels, its rear ones stand still on the body.)
    if parts.contains(&"wing_fl") {
        may.extend(["wing_rl", "wing_rr"]);
    }
    let all = parts.iter().chain(&may).copied();
    Contract {
        root: kind.key(),
        any_root: true,
        repeats: all.filter(|n| stands_still(n)).collect(),
        parts,
        may,
        also: if roof { is_place_or_roof } else { is_place },
        materials: material,
    }
}

/// What a material's name says it is. A name is one of these, then `_matt` or `_rNN` (a
/// dull surface, or the roughness in hundredths) if need be, then `_2`, `_3`, ... up to
/// `_99` for a repeat:
///
/// - `paint`: the body colour;
/// - `paint_` and three digits or more: a share of the body colour (`share`);
/// - `glass`, `vertex_colours`, the shared colours' (`ROLE_COLOURS`);
/// - `c_` and six hexadecimal digits, or eight with the opacity.
///
/// (Digits right after `paint_` are always a share: the plain paint has no repeat.)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MaterialIs {
    /// The body colour times this share, in sRGB.
    Paint(f32),
    /// The windows': driven, drawn see-through in the tint the file gives it; parked, solid
    /// in the game's one colour (`vehicles::GLASS`).
    Glass,
    /// Any other: drawn in the colour the file gives it.
    Fixed,
}

/// The share its digits say: the point comes after the first one (`070` is 0.70, `110` is
/// 1.10, `0925` is 0.925).
fn share(digits: &str) -> Option<f32> {
    format!("{}.{}", digits.get(..1)?, digits.get(1..)?)
        .parse()
        .ok()
}

/// The name of a share of the paint: the fewest digits (at least three) whose share `fits`.
/// None: none does.
#[cfg(test)]
pub fn paint_name(near: f32, fits: impl Fn(f32) -> bool) -> Option<String> {
    if fits(1.0) {
        return Some(PAINT.into());
    }
    (2..=8)
        .map(|places| format!("{near:.places$}").replacen('.', "", 1))
        .find(|digits| near < 9.0 && share(digits).is_some_and(&fits))
        .map(|digits| format!("{PAINT}_{digits}"))
}

/// A material's name read; the error says what is wrong with it.
pub fn material(name: &str) -> Result<MaterialIs, String> {
    let unknown = || format!("material \"{name}\" is not in the contract");
    let run = |s: &str, is: fn(&u8) -> bool| s.bytes().take_while(is).count();
    if let Some(rest) = name.strip_prefix(PAINT) {
        let digits = rest.strip_prefix('_').unwrap_or_default();
        let (digits, tail) = digits.split_at(run(digits, u8::is_ascii_digit));
        let (is, tail) = match digits.len() {
            0 => (Some(1.0), rest),
            1 | 2 => {
                return Err(format!(
                    "material \"{name}\": a share of the paint has three digits or more, the \
                     first before the point (paint_070 is 0.70, paint_110 is 1.10)"
                ));
            }
            _ => (share(digits), tail),
        };
        return match is {
            Some(k) if ends_well(tail) => Ok(MaterialIs::Paint(k)),
            _ => Err(unknown()),
        };
    }
    if name.strip_prefix(GLASS).is_some_and(ends_well) {
        return Ok(MaterialIs::Glass);
    }
    let fixed = [CORNERS]
        .into_iter()
        .chain(ROLE_COLOURS.iter().map(|(n, _)| *n))
        .any(|base| name.strip_prefix(base).is_some_and(ends_well));
    let colour = name.strip_prefix("c_").is_some_and(|rest| {
        let n = run(rest, u8::is_ascii_hexdigit);
        matches!(n, 6 | 8) && ends_well(&rest[n..])
    });
    if fixed || colour {
        Ok(MaterialIs::Fixed)
    } else {
        Err(unknown())
    }
}

/// Whether what follows a material's own name is a surface, a repeat, both or nothing.
fn ends_well(tail: &str) -> bool {
    let tail = match tail.strip_prefix(MATT_SUFFIX) {
        Some(t) => t,
        None => match tail.strip_prefix("_r") {
            Some(t) if t.len() >= 2 && t.bytes().take(2).all(|b| b.is_ascii_digit()) => &t[2..],
            Some(_) => return false,
            None => tail,
        },
    };
    tail.is_empty() || without_count(tail).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_names() {
        for (name, share) in [
            ("paint", 1.0),
            ("paint_r45", 1.0),
            ("paint_matt", 1.0),
            ("paint_r45_2", 1.0),
            ("paint_070", 0.70),
            ("paint_0925", 0.925),
            ("paint_100", 1.0),
            ("paint_110_matt", 1.10),
            ("paint_070_r45", 0.70),
            ("paint_055_2", 0.55),
            ("paint_0925_r60_12", 0.925),
        ] {
            assert_eq!(material(name), Ok(MaterialIs::Paint(share)), "{name}");
        }
        assert_eq!(material("glass"), Ok(MaterialIs::Glass));
        assert_eq!(material("glass_r10_2"), Ok(MaterialIs::Glass));
        for name in [
            "tyre",
            "dark_r55",
            "dark_matt",
            "dark_matt_3",
            "chrome_2",
            "c_0A0B0C",
            "c_0A0B0C_matt",
            "c_0A0B0C80",
            "c_131314",
            "c_131314_r55_2",
            "vertex_colours_matt",
        ] {
            assert_eq!(material(name), Ok(MaterialIs::Fixed), "{name}");
        }
        for name in ["paint_70", "paint_07", "paint_7", "paint_70_matt"] {
            let e = material(name).unwrap_err();
            assert!(
                e.contains(name) && e.contains("three digits or more"),
                "{e}"
            );
        }
        for name in [
            "Material",
            "paint.001",
            "paint_",
            "paint_red",
            "paint_070_",
            "paint_070_1",
            "paint_070_002",
            "paintwork",
            "tyre_",
            "tyres",
            "c_12",
            "c_0A0B0C8",
            "c_GG0000",
            "glass_r5",
            "glass_r55x",
            "glass_2_matt",
            "",
            "\u{e9}t\u{e9}",
            "paint_\u{e9}",
            "glass_r\u{e9}\u{e9}",
        ] {
            let e = material(name).unwrap_err();
            assert!(e.contains("is not in the contract"), "{name}: {e}");
        }
    }

    /// Every share comes back from its name to the bit, in the fewest digits.
    #[test]
    fn shares_and_their_names() {
        for (k, name) in [
            (1.0, "paint"),
            (0.7, "paint_070"),
            (0.55, "paint_055"),
            (0.925, "paint_0925"),
            (1.1, "paint_110"),
            (0.05, "paint_005"),
            (0.1234567, "paint_01234567"),
        ] {
            let got = paint_name(k, |x| x == k).unwrap();
            assert_eq!(got, name);
            assert_eq!(material(&got), Ok(MaterialIs::Paint(k)));
        }
        assert_eq!(paint_name(0.7, |_| false), None);
    }

    #[test]
    fn node_names() {
        let paciosa = driven(CarKind::Paciosa);
        for name in ["body", "cabin_trim_2", "camera_back", "needle_revs"] {
            assert!(paciosa.knows(name), "{name}");
        }
        for name in [
            "wheel_fl_2",
            "steering_wheel_2",
            "Cube",
            "body.001",
            "shift_lamp_1",
            "part_1",
            "cabin_1",
        ] {
            assert!(!paciosa.knows(name), "{name}");
        }
        let parked = parked(VehicleKind::Paciosa);
        assert!(parked.knows("wheel_rr") && !parked.knows("body_2") && !parked.knows("cabin"));
        // What stands on the body: on every model, needed on none.
        for name in [
            "mirror_l",
            "mirror_r_2",
            "wiper_rear",
            "aerial",
            "aerial_2",
            "tailpipe",
            "tailpipe_2",
            "rack_front_bar",
            "hoop",
            "trim_fogs",
            "trim_pinstripe",
            "trim_side_strip_2",
            "plate_front",
            "mudflap_rl",
        ] {
            assert!(attachment(name), "{name}");
            let lies_on = name.starts_with("trim_") || name.starts_with("plate_");
            assert_eq!(measured(name), lies_on, "{name}");
            assert!(paciosa.knows(name) && parked.knows(name), "{name}");
        }
        for name in [
            "trim",
            "trim_",
            "trim_2",
            "body_fogs",
            "mirror",
            "mirror_",
            "mirror_L",
            "mirror_2",
            "mirrors_l",
            "wiper",
            "rack",
            "aerial_x",
            "tailpipe_1",
            "hoops",
            "wiper_l.001",
            "body",
        ] {
            assert!(!attachment(name), "{name}");
        }
        // The figures' markers: known on every driven car, and on no parked kind.
        for name in ["seat_driver", "hand_l", "foot_r", "foot_l_passenger"] {
            assert!(paciosa.knows(name) && !parked.knows(name), "{name}");
            assert!(!attachment(name) && parked_part(name).is_none(), "{name}");
        }
        // The rods' ends, the same.
        assert!(paciosa.knows("rod_shaft") && !parked.knows("rod_shaft"));
        assert!(!paciosa.knows("rod_") && parked_part("rod_shaft").is_none());
        assert!(!paciosa.knows("seat") && !paciosa.knows("elbow_l") && !paciosa.knows("hand_x"));
        // A cabin that only stands there: on every car, needed on none.
        for kind in CarKind::ALL {
            let c = driven(kind);
            for name in ["cabin", "cabin_trim", "cabin_2", "cabin_trim_3"] {
                assert!(c.knows(name) && !c.parts.contains(&name), "{kind:?} {name}");
            }
            assert!(!c.parts.iter().any(|p| p.ends_with("_trim")), "{kind:?}");
        }
    }

    /// The cars that the parked kinds are when driven: the kind of the same folder, and the van the
    /// minibus, as its file says.
    #[test]
    fn a_kind_is_the_car_drawn_from_it() {
        for kind in VehicleKind::ALL {
            let want = match kind {
                VehicleKind::Bus => Some(CarKind::Berta),
                _ => CarKind::parse(kind.name()),
            };
            assert_eq!(kind.car(), want, "{kind:?}");
        }
    }

    /// Which of a car's parts a parked one takes, and when a parked file is a full one.
    #[test]
    fn a_full_file_for_a_parked_kind() {
        for (name, part) in [
            ("body", ParkedPart::Body),
            ("body_2", ParkedPart::Body),
            ("roof_fabric", ParkedPart::Body),
            ("glass", ParkedPart::Glass),
            ("glass_3", ParkedPart::Glass),
            ("wheel_rl", ParkedPart::Wheel(2)),
            ("mirror_l", ParkedPart::Attachment),
            ("tailpipe", ParkedPart::Attachment),
        ] {
            assert_eq!(parked_part(name), Some(part), "{name}");
        }
        for kind in CarKind::ALL {
            let c = driven(kind);
            for name in c.parts.iter().chain(&c.may) {
                let is = parked_parts().contains(name) || *name == "roof_fabric";
                assert_eq!(parked_part(name).is_some(), is, "{name}");
            }
        }
        for name in ["wheel_rl_2", "cabin_2", "roof_fabric_2", "roof_cloth", "roof_lining"] {
            assert_eq!(parked_part(name), None, "{name}");
        }

        let of = |kind, more: &[&str]| {
            let mut names: Vec<String> = parked_parts().iter().map(|n| n.to_string()).collect();
            names.extend(more.iter().map(|n| n.to_string()));
            full(kind, &names)
        };
        let bus = VehicleKind::Bus;
        assert!(of(bus, &["bus"]).is_none());
        assert!(of(bus, &["bus", "Cube.001"]).is_none(), "read as before");
        assert_eq!(of(bus, &["berta"]).unwrap().root, "berta");
        assert_eq!(of(bus, &["bus", "cabin_2"]).unwrap().root, "bus");
        assert!(
            of(bus, &["bus", "body_2"]).is_none(),
            "nothing of a driven car's"
        );
        assert!(of(bus, &["bus", "mirror_l"]).is_none(), "on any model");
        let piera = of(VehicleKind::Piera, &["piera", "roof_fabric"]);
        let piera = piera.unwrap();
        assert!(piera.knows("roof_fabric") && piera.knows("roof_cloth"), "a driven car's part");
        // (A roof's parts are those of a car whose roof opens: on another kind the name is not known.)
        assert!(of(VehicleKind::Codamozza, &["codamozza", "roof_rack"]).is_none());
        assert!(of(VehicleKind::Camoscio, &["camoscio", "roof_rack"]).is_none());
        let c = of(bus, &["bus", "seat_driver"]).unwrap();
        assert!(
            c.root == "bus" && c.knows("foot_l"),
            "a driven car's marker"
        );
        let c = of(bus, &["berta", "cabin"]).unwrap();
        assert!(c.knows("camera_back") && c.knows("gear_lever") && !c.knows("wing_fl"));
        assert_eq!(c.parts, parked_parts());
        // (A kind without a car: what any car has.)
        let c = of(VehicleKind::Codamozza, &["codamozza", "needle_speed"]).unwrap();
        assert!(c.root == "codamozza" && c.knows("needle_revs") && !c.knows("Cube"));
    }
}
