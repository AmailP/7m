//! The words a model's GLB file is read by, whatever it is a model of (a car, a tree, a landmark):
//! what a file must and may have (`Contract`), what a material can be, and the names of parts that
//! every reader knows. Each kind's own contract is with the kind: a car's in `model_contract`. Of a
//! car's own words the parts that its file may ask for are here (`PARTS`), as the simulation reads
//! that file.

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

/// What a material's name says it is. A name is one of these, then `_matt` or `_rNN` (a
/// dull surface, or the roughness in hundredths) if need be, then `_2`, `_3`, ... up to
/// `_99` for a repeat:
///
/// - `paint`: the body colour;
/// - `paint_` and three digits or more: a share of the body colour (`model_contract::share`);
/// - `glass`, `vertex_colours`, the shared colours' (`vehicles::ROLE_COLOURS`);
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

/// What is fixed on the body and bends or breaks off before the body touches anything, and
/// what lies on its surface (a number plate, what a trim adds): a node of its own for each, on
/// every model, driven and parked. Drawn with the body. What gives way is no part of the body's
/// size; what lies on the surface is measured with it (`model_contract::measured`). A name that ends in `_`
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

/// A name without the `_2`, `_3`, ... of a repeat. (Up to `_99`: longer numbers are shares
/// and colours, `paint_139`, `c_131314`.)
pub fn without_count(name: &str) -> &str {
    match name.rsplit_once('_') {
        Some((base, n)) if matches!(n.parse::<u32>(), Ok(2..=99)) && !n.starts_with('0') => base,
        _ => name,
    }
}

/// Whether a node is a part of a roof that opens: `roof_` and a word. When it is there, the node
/// says itself (`model_extras::SHOWN`).
pub fn roof_part(name: &str) -> bool {
    name.strip_prefix("roof_").is_some_and(|word| !word.is_empty())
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
