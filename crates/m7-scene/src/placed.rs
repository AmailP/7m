//! What stands in one place, as a file of ours says it: landmarks and where their parts stand, trees
//! given one by one, ground whose shape the far view keeps, faces of rock, and how the ground looks in an area
//! (docs/superpowers/specs/2026-12-28-overrides-design.md). A place's file is RON ([`of`]); the
//! heights of the ground kept from far are a JSON file beside it ([`Far`]). Every fault is named, and
//! of a file with one nothing is taken.
//!
//! The game reads them with a set of bricks that has such files: its landmarks, its trees and the colours of its ground.
//! The ground kept from far, the faces and a look's kind of ground nothing uses yet.

use crate::Cover;
use m7_cells::outline;
use serde::Deserialize;
use std::collections::BTreeMap;

/// What a part's zero stands on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub enum Seat {
    /// The game's ground at its place.
    #[default]
    Ground,
    /// This height above the sea [m], one the earth has ([`HEIGHTS`]).
    Height(f64),
}

/// From where a part is seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub enum Shown {
    /// With the brick it stands in.
    #[default]
    Near,
    /// From far too.
    Always,
}

/// A part of a model at its place.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// The model's node.
    pub node: String,
    /// Latitude and longitude [deg].
    pub at: [f64; 2],
    /// The compass bearing of the model's own north, from true north [deg].
    pub heading_deg: f64,
    #[serde(default)]
    pub seat: Seat,
    #[serde(default)]
    pub shown: Shown,
}

/// A landmark: a model and its parts, each at its place.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// For the reader of the file, as every `label`.
    pub label: String,
    /// The model's key.
    pub model: String,
    #[serde(default)]
    pub parts: Vec<Part>,
    /// The ground it keeps clear of trees: corners in turn, latitude and longitude [deg]. None: empty.
    #[serde(default)]
    pub plan: Vec<[f64; 2]>,
}

/// Trees given one by one, in the place of those found inside an outline.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trees {
    pub label: String,
    /// The file of the trees, beside this one.
    pub list: String,
    /// Corners in turn, latitude and longitude [deg].
    pub outline: Vec<[f64; 2]>,
}

/// Ground whose shape is kept from far. Its outline is its sheet's four corners ([`Far::outline`]).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    pub label: String,
    /// The file of its heights, beside this one ([`Far`]).
    pub kept_from_far: String,
}

/// Faces of rock, for the stage that reshapes the ground.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Faces {
    pub label: String,
    /// The file of their stations, beside this one.
    pub list: String,
}

/// What an area gives a colour to: the kinds of ground, and two colours of the shading of slopes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tone {
    Sand,
    Grass,
    Scrub,
    Trees,
    Rock,
    Paved,
    Ballast,
    Orchard,
    Wetland,
    Gravel,
    /// The green of slopes.
    Hill,
    /// The bare earth of steep ground.
    Steep,
}

impl Tone {
    pub const ALL: [Tone; 12] = [Tone::Sand, Tone::Grass, Tone::Scrub, Tone::Trees, Tone::Rock, Tone::Paved, Tone::Ballast, Tone::Orchard, Tone::Wetland, Tone::Gravel, Tone::Hill, Tone::Steep];

    /// As a file has it.
    pub fn name(self) -> &'static str {
        match self {
            Tone::Sand => "sand",
            Tone::Grass => "grass",
            Tone::Scrub => "scrub",
            Tone::Trees => "trees",
            Tone::Rock => "rock",
            Tone::Paved => "paved",
            Tone::Ballast => "ballast",
            Tone::Orchard => "orchard",
            Tone::Wetland => "wetland",
            Tone::Gravel => "gravel",
            Tone::Hill => "hill",
            Tone::Steep => "steep",
        }
    }

    /// That of a kind of ground. The sea's bed has none: it is not the land's to colour.
    pub fn of_cover(c: Cover) -> Option<Tone> {
        Some(match c {
            Cover::Sea => return None,
            Cover::Sand => Tone::Sand,
            Cover::Grass => Tone::Grass,
            Cover::Scrub => Tone::Scrub,
            Cover::Trees => Tone::Trees,
            Cover::Rock => Tone::Rock,
            Cover::Paved => Tone::Paved,
            Cover::Ballast => Tone::Ballast,
            // (vines have an orchard's ground: one word colours both)
            Cover::Orchard | Cover::Vineyard => Tone::Orchard,
            Cover::Wetland => Tone::Wetland,
            Cover::Gravel => Tone::Gravel,
        })
    }
}

/// What a paved area is laid in: the surfaces a road has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Paving {
    Asphalt,
    /// Setts.
    Stone,
    /// Read, and refused for now with a word of its own: a paved square has no gravel to the eye or the tyre yet.
    Gravel,
}

/// The kind of ground an area may be given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Ground {
    Sand,
    Grass,
    Scrub,
    Trees,
    Rock,
    Orchard,
    Vineyard,
    Wetland,
    /// A river's bed.
    Gravel,
    Paved(Paving),
}

/// The beds that steep ground is drawn in (docs/superpowers/specs/2026-12-31-rock-faces-design.md). Every figure of the
/// default is by eye, from the contributor's photographs of December 2026: the cliff over Linfano seen from the road, laid
/// level.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Beds {
    /// The height of a thick bed, now and then among thin ones [m]; 0: none, and ledges that are all alike.
    pub thick_m: f64,
    /// How far the beds lie aslant, and the bearing they fall towards [deg], from the north of the region's metres, which is
    /// within about a degree of true north.
    pub slant_deg: f64,
    pub falls_to_deg: f64,
    /// How far an edge goes up or down in small teeth [m]; in blocks it goes twice as far.
    pub jagged_m: f64,
    /// How far its beds are moved up the face [m], to have a ledge where a photograph shows it.
    pub lift_m: f64,
}

impl Default for Beds {
    fn default() -> Beds {
        Beds { thick_m: 18.0, slant_deg: 0.0, falls_to_deg: 0.0, jagged_m: 1.0, lift_m: 0.0 }
    }
}

/// The mean height of a row of a bedded rock [m]; a bed with its ledge is two. (By eye, as the default above.)
pub const ROW_M: f64 = 3.0;
/// The least and the most rows a thick bed is high. (Our choices. The least is a bed's mean height, a bed and its ledge being two rows. Twelve beds, twenty-four rows, share out a stretch of the rock, and
/// the other eleven keep three quarters of it.)
const THICK_ROWS: [f64; 2] = [2.0, 6.0];

impl Beds {
    /// Every setting that is out of its bounds (our choices: wider than any rock we have drawn).
    fn faults(&self) -> Vec<String> {
        let mut faults = Vec::new();
        for (name, v, from, to) in [
            ("slant_deg", self.slant_deg, 0.0, 60.0),
            ("jagged_m", self.jagged_m, 0.0, 5.0),
            ("lift_m", self.lift_m, -500.0, 500.0),
        ] {
            if !(from..=to).contains(&v) {
                faults.push(format!("rock: {name} of {v}, not between {from} and {to}"));
            }
        }
        let [least, most] = THICK_ROWS.map(|n| n * ROW_M);
        if self.thick_m != 0.0 && !(least..=most).contains(&self.thick_m) {
            faults.push(format!("rock: thick_m of {}, neither 0 nor between {least} and {most}", self.thick_m));
        }
        if !(0.0..360.0).contains(&self.falls_to_deg) {
            faults.push(format!("rock: falls_to_deg of {}, not from 0 up to 360", self.falls_to_deg));
        }
        faults
    }
}

/// What the steep rock of an area is drawn as.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub enum Rock {
    /// In beds, one over the other.
    Layered(Beds),
}

impl Rock {
    fn faults(&self) -> Vec<String> {
        match self {
            Rock::Layered(b) => b.faults(),
        }
    }
}

/// How the ground looks in an area: its colours, its steep rock, the kind of ground that lies there, or more
/// of them than one.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub label: String,
    /// sRGB.
    pub colours: BTreeMap<Tone, [u8; 3]>,
    /// How far inside the outline the colours are whole [m]: none of them at the outline.
    pub fade_m: f64,
    pub rock: Option<Rock>,
    pub ground: Option<Ground>,
    /// Corners in turn, latitude and longitude [deg].
    pub outline: Vec<[f64; 2]>,
}

/// The fade of an area that gives none, and the longest one [m]. (Our choices: no line shows across a hillside; a
/// longer one is a digit too many.)
pub const FADE_M: f64 = 40.0;
pub const FADE_MOST_M: f64 = 2000.0;
/// The most corners of an area's outline, a look's or a rule's for trees. (Our choice: a coast or a ridge followed closely has fewer. What an outline of so many
/// costs is in docs/design.md; the game counts its corners in 16 bits.)
const CORNERS: usize = 4096;
/// The most degrees of latitude or longitude it reaches over: a region has it on a plane that touches the earth in the
/// region's middle, and from there a corner a quarter of the way round has no place on it. (Our choice, wider than
/// any country the game is likely to have; an outline over the 180th meridian is refused with it.)
const REACH_DEG: f64 = 60.0;

/// A place's file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    /// What its places, lines and values were drawn from.
    pub drawn_from: String,
    pub places: Vec<Place>,
    pub trees: Vec<Trees>,
    pub ground: Vec<Kept>,
    pub faces: Vec<Faces>,
    pub look: Vec<Look>,
}

impl File {
    /// What it says beside the colours and the rock, which alone are taken in while the game runs: no look that has no kind
    /// of ground, the others without their colours and rock, and not what it was drawn from.
    pub fn without_colours(&self) -> File {
        let bare = |l: &Look| Look { colours: BTreeMap::new(), fade_m: FADE_M, rock: None, ..l.clone() };
        File { drawn_from: String::new(), look: self.look.iter().filter(|l| l.ground.is_some()).map(bare).collect(), ..self.clone() }
    }
}

/// A place's file as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename = "File")]
struct Written {
    #[serde(default)]
    drawn_from: String,
    #[serde(default)]
    places: Vec<Place>,
    #[serde(default)]
    trees: Vec<Trees>,
    #[serde(default)]
    ground: Vec<Kept>,
    #[serde(default)]
    faces: Vec<Faces>,
    #[serde(default)]
    look: Vec<WrittenLook>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename = "Look")]
struct WrittenLook {
    label: String,
    #[serde(default)]
    colours: Pairs<String>,
    #[serde(default = "fade")]
    fade_m: f64,
    /// (written bare, both: RON asks for `Some(..)` round an `Option`)
    #[serde(default, deserialize_with = "bare")]
    rock: Option<Rock>,
    #[serde(default, deserialize_with = "bare")]
    ground: Option<Ground>,
    outline: Vec<[f64; 2]>,
}

fn fade() -> f64 {
    FADE_M
}

fn bare<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// A map's pairs in the order they are written, a name given twice among them.
pub(crate) struct Pairs<V>(pub Vec<(String, V)>);

impl<V> Default for Pairs<V> {
    fn default() -> Pairs<V> {
        Pairs(Vec::new())
    }
}

impl<'de, V: Deserialize<'de>> Deserialize<'de> for Pairs<V> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Pairs<V>, D::Error> {
        struct Read<V>(std::marker::PhantomData<V>);
        impl<'de, V: Deserialize<'de>> serde::de::Visitor<'de> for Read<V> {
            type Value = Pairs<V>;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a map by names")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut m: A) -> Result<Pairs<V>, A::Error> {
                let mut all = Vec::new();
                while let Some(pair) = m.next_entry()? {
                    all.push(pair);
                }
                Ok(Pairs(all))
            }
        }
        d.deserialize_map(Read(std::marker::PhantomData))
    }
}

/// Six hex digits as a colour.
fn colour(v: &str) -> Option<[u8; 3]> {
    if v.len() != 6 || !v.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(v, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

impl WrittenLook {
    /// What it says, and every fault in it; `name` is the entry's.
    fn checked(self, name: &str) -> (Look, Vec<String>) {
        let (mut colours, mut faults) = (BTreeMap::new(), Vec::new());
        if self.colours.0.is_empty() && self.rock.is_none() && self.ground.is_none() {
            faults.push("neither colours, nor rock, nor a kind of ground".to_string());
        }
        for (kind, value) in &self.colours.0 {
            let tone = Tone::ALL.into_iter().find(|t| t.name() == kind);
            if tone.is_none() {
                faults.push(format!("{kind:?} is no kind of ground"));
            }
            let rgb = colour(value);
            if rgb.is_none() {
                faults.push(format!("{value:?} is no colour of six hex digits"));
            }
            if let (Some(tone), Some(rgb)) = (tone, rgb) {
                if colours.insert(tone, rgb).is_some() {
                    faults.push(format!("{kind:?} twice"));
                }
            }
        }
        if self.ground == Some(Ground::Paved(Paving::Gravel)) {
            faults.push("Paved(Gravel): a gravel yard is not built yet (Paved(Asphalt) and Paved(Stone) are)".to_string());
        }
        faults.extend(self.rock.iter().flat_map(Rock::faults));
        if !(0.0..=FADE_MOST_M).contains(&self.fade_m) {
            faults.push(format!("a fade of {} m, not between 0 and {FADE_MOST_M}", self.fade_m));
        }
        faults.extend(area_fault(&self.outline).map(|f| format!("its outline: {f}")));
        let faults = faults.into_iter().map(|f| format!("{name}: {f}")).collect();
        (Look { label: self.label, colours, fade_m: self.fade_m, rock: self.rock, ground: self.ground, outline: self.outline }, faults)
    }
}

/// The heights above the sea a part may be seated at [m]. (Our choice: the lowest dry land is a lake's shore some 440 m
/// under the sea, which sinks by about a metre a year, the highest top is 8,849 m over it; both rounded outward. A height
/// outside is a digit too many, or feet.)
const HEIGHTS: std::ops::RangeInclusive<f64> = -500.0..=9000.0;

pub(crate) const DRAWN_FROM: &str = "drawn_from: what was it drawn from?";

/// A place in steps of 1e-7 degree, as `m7_cells::outline` has them; none on the earth where it is none.
pub fn steps(p: [f64; 2]) -> outline::Corner {
    p.map(|v| if v.is_finite() { (v * 1e7).round() as i32 } else { i32::MAX })
}

fn outline_fault(ring: &[[f64; 2]]) -> Option<String> {
    outline::fault(&ring.iter().map(|p| steps(*p)).collect::<Vec<_>>())
}

/// What is wrong with the outline of an area, which may be far larger than a place's.
pub(crate) fn area_fault(ring: &[[f64; 2]]) -> Option<String> {
    let n = ring.len();
    let wide = |k: usize| ring.iter().map(|p| p[k]).fold((f64::INFINITY, f64::NEG_INFINITY), |w, v| (w.0.min(v), w.1.max(v)));
    let wide = [wide(0), wide(1)].map(|w| w.1 - w.0).into_iter().fold(0.0, f64::max);
    let wrong = if n > CORNERS { Some(format!("{n} corners, at most {CORNERS}")) } else { outline_fault(ring) };
    wrong.or((wide > REACH_DEG).then(|| format!("it reaches over {wide} degrees, at most {REACH_DEG}")))
}

/// Small letters, digits and `-`, beginning with a letter.
fn is_key(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_lowercase()) && key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// What is wrong with the name of a file beside this one: small letters, digits, `-`, `_` and `.`, beginning
/// with a letter or a digit, so that it leads into no other folder.
fn name_fault(name: &str, ending: &str) -> Option<String> {
    let own = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let is = name.ends_with(ending) && name.bytes().next().is_some_and(own) && name.bytes().all(|b| own(b) || b"-_.".contains(&b));
    (!is).then(|| format!("{name:?} is no file name ending in {ending}"))
}

pub(crate) fn all(faults: Vec<String>) -> Result<(), String> {
    if faults.is_empty() { Ok(()) } else { Err(format!("{} fault(s), nothing taken\n  {}", faults.len(), faults.join("\n  "))) }
}

/// What a place's file says, or every fault in it, each with the entry it is in. (What the parser refuses, a field
/// it does not know among it, is named alone, with its line: it reads no further.)
pub fn of(text: &str) -> Result<File, String> {
    let Written { drawn_from, places, trees, ground, faces, look } = {
        // (`Layered(slant_deg: 3.0)`: a kind's settings without a second pair of brackets)
        let ron = ron::Options::default().with_default_extension(ron::extensions::Extensions::UNWRAP_VARIANT_NEWTYPES);
        ron.from_str(text).map_err(|e| e.to_string())?
    };
    let checked = look.into_iter().enumerate().map(|(n, l)| {
        let name = format!("look {} ({})", n + 1, l.label);
        l.checked(&name)
    });
    let (look, wrong): (Vec<Look>, Vec<Vec<String>>) = checked.unzip();
    let f = File { drawn_from, places, trees, ground, faces, look };
    let mut faults = Vec::new();
    if f.drawn_from.trim().is_empty() {
        faults.push(DRAWN_FROM.to_string());
    }
    if f.places.is_empty() && f.trees.is_empty() && f.ground.is_empty() && f.faces.is_empty() && f.look.is_empty() {
        faults.push("a file that says nothing".to_string());
    }
    for (n, p) in f.places.iter().enumerate() {
        let name = format!("place {} ({})", n + 1, p.label);
        if !is_key(&p.model) {
            faults.push(format!("{name}: {:?} is no model's key", p.model));
        }
        if p.parts.is_empty() {
            faults.push(format!("{name}: no parts"));
        }
        if !p.plan.is_empty() {
            faults.extend(outline_fault(&p.plan).map(|f| format!("{name}: its plan: {f}")));
        }
        for (k, part) in p.parts.iter().enumerate() {
            let name = format!("{name}, part {} ({})", k + 1, part.node);
            if part.node.trim().is_empty() {
                faults.push(format!("{name}: no node's name"));
            }
            if p.parts[..k].iter().any(|q| q.node == part.node) {
                faults.push(format!("{name}: a node that is placed already"));
            }
            if !outline::on_earth(steps(part.at)) {
                faults.push(format!("{name}: no place on the earth: {}, {}", part.at[0], part.at[1]));
            }
            if !(0.0..360.0).contains(&part.heading_deg) {
                faults.push(format!("{name}: a heading of {} degrees", part.heading_deg));
            }
            if let Seat::Height(h) = part.seat {
                if !HEIGHTS.contains(&h) {
                    faults.push(format!("{name}: a height of {h} m, not between {} and {}", HEIGHTS.start(), HEIGHTS.end()));
                }
            }
        }
    }
    for (n, t) in f.trees.iter().enumerate() {
        let name = format!("trees {} ({})", n + 1, t.label);
        faults.extend([name_fault(&t.list, ".tsv"), outline_fault(&t.outline)].into_iter().flatten().map(|f| format!("{name}: {f}")));
    }
    for (n, g) in f.ground.iter().enumerate() {
        faults.extend(name_fault(&g.kept_from_far, ".json").map(|f| format!("ground {} ({}): {f}", n + 1, g.label)));
    }
    for (n, l) in f.faces.iter().enumerate() {
        faults.extend(name_fault(&l.list, ".tsv").map(|f| format!("faces {} ({}): {f}", n + 1, l.label)));
    }
    faults.extend(wrong.concat());
    all(faults).map(|()| f)
}

/// The one way a sheet's cells are cut in two triangles.
const CUT: &str = "each cell from its south-west to its north-east corner";

/// A sheet of heights as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sheet {
    /// For the reader of the file.
    #[serde(default, rename = "about")]
    _about: String,
    drawn_from: String,
    cell_m: f64,
    columns: usize,
    rows: usize,
    corners: Corners,
    cut: String,
    rows_from_the_south: Vec<Vec<f32>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Corners {
    south_west: [f64; 2],
    south_east: [f64; 2],
    north_east: [f64; 2],
    north_west: [f64; 2],
}

/// Ground kept from far: a grid of heights [m above the sea] between four corners. Each of its cells is cut into two
/// triangles from its south-west to its north-east corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Far {
    pub drawn_from: String,
    /// How far its nodes stand apart, about [m]: their places come from the corners.
    pub cell_m: f64,
    pub columns: usize,
    pub rows: usize,
    /// Latitude and longitude [deg]: south-west, south-east, north-east, north-west.
    pub corners: [[f64; 2]; 4],
    /// Row by row from the south, each from the west.
    pub heights: Vec<f32>,
}

impl Far {
    /// The sheet a text holds, or every fault in it.
    pub fn of(text: &[u8]) -> Result<Far, String> {
        let s: Sheet = serde_json::from_slice(text).map_err(|e| e.to_string())?;
        let mut faults = Vec::new();
        if s.drawn_from.trim().is_empty() {
            faults.push(DRAWN_FROM.to_string());
        }
        if !(s.cell_m > 0.0) {
            faults.push(format!("cells of {} m", s.cell_m));
        }
        if s.columns < 2 || s.rows < 2 {
            faults.push(format!("{} by {} nodes", s.columns, s.rows));
        }
        if s.cut != CUT {
            faults.push(format!("its cells are cut in a way that is not known: {:?}", s.cut));
        }
        let corners = [s.corners.south_west, s.corners.south_east, s.corners.north_east, s.corners.north_west];
        faults.extend(outline_fault(&corners).map(|f| format!("its corners: {f}")));
        if s.rows_from_the_south.len() != s.rows {
            faults.push(format!("{} rows of heights, not {}", s.rows_from_the_south.len(), s.rows));
        }
        for (n, row) in s.rows_from_the_south.iter().enumerate() {
            if row.len() != s.columns {
                faults.push(format!("row {} from the south has {} heights, not {}", n + 1, row.len(), s.columns));
            }
            if row.iter().any(|h| !h.is_finite()) {
                faults.push(format!("row {} from the south: a height out of range", n + 1));
            }
        }
        all(faults)?;
        Ok(Far { drawn_from: s.drawn_from, cell_m: s.cell_m, columns: s.columns, rows: s.rows, corners, heights: s.rows_from_the_south.concat() })
    }

    /// Latitude and longitude [deg] of a node: its share of the way between the corners.
    pub fn place(&self, column: usize, row: usize) -> [f64; 2] {
        let (u, v) = (column as f64 / (self.columns - 1) as f64, row as f64 / (self.rows - 1) as f64);
        let shares = [(1.0 - u) * (1.0 - v), u * (1.0 - v), u * v, (1.0 - u) * v];
        std::array::from_fn(|k| (0..4).map(|c| shares[c] * self.corners[c][k]).sum())
    }

    /// The height of a node [m above the sea].
    pub fn height(&self, column: usize, row: usize) -> f32 {
        self.heights[row * self.columns + column]
    }

    /// Its corners in turn: the outline of the ground it keeps.
    pub fn outline(&self) -> [[f64; 2]; 4] {
        self.corners
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of Arco's castle, which no program holds.
    fn arco(name: &str) -> Vec<u8> {
        let path = format!("{}/../../assets/overrides/open/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    fn text(name: &str) -> String {
        String::from_utf8(arco(name)).unwrap()
    }

    #[test]
    fn arcos_draft_reads() {
        let f = of(&text("arco-castle.ron")).unwrap();
        assert_eq!(f.places.len(), 1);
        let p = &f.places[0];
        assert_eq!((p.model.as_str(), p.plan.len()), ("arco-castle", 0));
        let nodes: Vec<&str> = p.parts.iter().map(|p| p.node.as_str()).collect();
        assert_eq!(nodes, ["keep", "summit_tower", "ring_wall", "long_wall", "palace"]);
        let keep = Part { node: "keep".into(), at: [45.921747, 10.887958], heading_deg: 1.36, seat: Seat::Ground, shown: Shown::Always };
        assert_eq!(p.parts[0], keep);
        assert_eq!((f.trees.len(), f.trees[0].list.as_str(), f.trees[0].outline.len()), (1, "arco-castle.trees.tsv", 8));
        assert_eq!(f.ground, [Kept { label: "the castle rock".into(), kept_from_far: "arco-castle.far.json".into() }]);
        assert_eq!((f.faces.len(), f.faces[0].list.as_str()), (1, "arco-castle.cliff.tsv"));
    }

    /// A file of one place with one part, right as it stands.
    const GOOD: &str = r#"(
        drawn_from: "a test",
        places: [(label: "a mill", model: "mill", parts: [(node: "wheel", at: (47.0, 9.0), heading_deg: 30.0)])],
        trees: [(label: "a grove", list: "grove.tsv", outline: [(0.0, 0.0), (0.0, 2.0), (2.0, 2.0)])],
        ground: [(label: "a crag", kept_from_far: "crag.json")],
        faces: [(label: "a cliff", list: "cliff.tsv")],
    )"#;

    #[test]
    fn what_is_left_out_has_its_default() {
        let f = of(GOOD).unwrap();
        let p = &f.places[0];
        assert_eq!((p.parts[0].seat, p.parts[0].shown, p.plan.len()), (Seat::Ground, Shown::Near, 0));
        let one = of(r#"(drawn_from: "a test", faces: [(label: "a cliff", list: "cliff.tsv")])"#).unwrap();
        assert_eq!(one, File { drawn_from: "a test".into(), faces: vec![Faces { label: "a cliff".into(), list: "cliff.tsv".into() }], ..Default::default() });
        // And what may be said is taken.
        let said = GOOD.replace("heading_deg: 30.0", "heading_deg: 0.0, seat: Height(431.5), shown: Always");
        let said = of(&said.replace("model: \"mill\"", "model: \"mill\", plan: [(47.0, 9.0), (47.0, 9.1), (47.1, 9.1)]")).unwrap();
        let p = &said.places[0];
        assert_eq!((p.parts[0].seat, p.parts[0].shown), (Seat::Height(431.5), Shown::Always));
        assert_eq!(p.plan, [[47.0, 9.0], [47.0, 9.1], [47.1, 9.1]]);
        for h in ["-500", "9000"] {
            of(&GOOD.replace("30.0", &format!("30.0, seat: Height({h})"))).unwrap();
        }
    }

    #[test]
    fn every_fault_is_named() {
        let part = r#"(node: "wheel", at: (47.0, 9.0), heading_deg: 30.0)"#;
        let twice = format!("{part}, {part}");
        for (was, is, what) in [
            // (the parser's, with the line)
            ("node:", "legs: 4, node:", "3:"),
            ("node:", "legs: 4, node:", "legs"),
            ("label: \"a crag\"", "label: \"a crag\", outline: []", "outline"),
            ("heading_deg: 30.0", "heading_deg: 30.0, seat: Air", "Air"),
            ("drawn_from: \"a test\",", "", "drawn_from"),
            ("\"a test\"", "\" \"", "drawn_from"),
            (part, "", "place 1 (a mill): no parts"),
            (part, &twice, "place 1 (a mill), part 2 (wheel): a node that is placed already"),
            ("\"mill\"", "\"Mill\"", "place 1 (a mill): \"Mill\" is no model's key"),
            ("\"mill\"", "\"4x\"", "\"4x\" is no model's key"),
            ("\"mill\"", "\"../mill\"", "is no model's key"),
            ("(47.0, 9.0)", "(97.0, 9.0)", "place 1 (a mill), part 1 (wheel): no place on the earth: 97, 9"),
            ("(47.0, 9.0)", "(NaN, 9.0)", "no place on the earth"),
            ("30.0", "360.0", "part 1 (wheel): a heading of 360 degrees"),
            ("30.0", "-1.0", "a heading of -1 degrees"),
            ("30.0", "NaN", "a heading of NaN degrees"),
            ("30.0", "30.0, seat: Height(inf)", "part 1 (wheel): a height of inf m"),
            ("30.0", "30.0, seat: Height(NaN)", "a height of NaN m"),
            ("30.0", "30.0, seat: Height(43150)", "part 1 (wheel): a height of 43150 m, not between -500 and 9000"),
            ("30.0", "30.0, seat: Height(-501)", "a height of -501 m"),
            ("\"wheel\"", "\"\"", "place 1 (a mill), part 1 (): no node's name"),
            ("\"wheel\"", "\" \"", "no node's name"),
            ("model:", "plan: [(47.0, 9.0), (47.0, 9.1)], model:", "place 1 (a mill): its plan: an outline of 2 corners"),
            ("(0.0, 2.0), ", "", "trees 1 (a grove): an outline of 2 corners"),
            ("[(0.0, 0.0), (0.0, 2.0), (2.0, 2.0)]", "[]", "trees 1 (a grove): an outline of 0 corners"),
            ("[(0.0, 0.0), (0.0, 2.0), (2.0, 2.0)]", "[(0.0, 0.0), (2.0, 2.0), (0.0, 2.0), (2.0, 0.0)]", "meets itself"),
            ("[(0.0, 0.0), (0.0, 2.0), (2.0, 2.0)]", "[(0.0, 0.0), (1.0, 1.0), (2.0, 2.0)]", "runs back over itself"),
            ("grove.tsv", "grove.json", "trees 1 (a grove): \"grove.json\" is no file name ending in .tsv"),
            ("grove.tsv", "../grove.tsv", "is no file name"),
            ("grove.tsv", ".tsv", "is no file name"),
            ("cliff.tsv", "a\\\\cliff.tsv", "faces 1 (a cliff)"),
            ("crag.json", "crag.tsv", "ground 1 (a crag): \"crag.tsv\" is no file name ending in .json"),
        ] {
            assert!(GOOD.contains(was), "{was}");
            let e = of(&GOOD.replacen(was, is, 1)).expect_err(what);
            assert!(e.contains(what), "{what}: {e}");
        }
        assert!(of(r#"(drawn_from: "a test")"#).unwrap_err().contains("says nothing"));
        // Two at once, in two entries: both.
        let e = of(&GOOD.replace("30.0", "400.0").replace("grove.tsv", "grove.txt")).unwrap_err();
        assert!(e.starts_with("2 fault(s)") && e.contains("a heading of 400") && e.contains("grove.txt"), "{e}");
    }

    /// Two entries: colours, and a kind of ground.
    const LOOK: &str = r#"(drawn_from: "made up", look: [
        (label: "pale rock", colours: { "rock": "B9B4A8", "steep": "a9a294" }, fade_m: 0.0,
         outline: [(45.86, 10.82), (45.86, 10.95), (45.97, 10.95), (45.97, 10.82)]),
        (label: "a yard", ground: Paved(Asphalt),
         outline: [(45.9170, 10.8850), (45.9170, 10.8853), (45.9172, 10.8853)]),
    ])"#;

    #[test]
    fn a_look_is_read() {
        let f = of(LOOK).unwrap();
        assert_eq!(f.look.len(), 2);
        assert_eq!(f.look[0].colours, [(Tone::Rock, [0xB9, 0xB4, 0xA8]), (Tone::Steep, [0xA9, 0xA2, 0x94])].into());
        assert_eq!((f.look[0].fade_m, f.look[1].fade_m), (0.0, FADE_M));
        assert_eq!((f.look[0].ground, f.look[1].ground), (None, Some(Ground::Paved(Paving::Asphalt))));
        assert_eq!((f.look[0].outline[1], f.look[1].outline.len()), ([45.86, 10.95], 3));
        assert!(f.look[1].colours.is_empty());
        let both = of(&LOOK.replace("ground: Paved(Asphalt)", "ground: Wetland, colours: { \"hill\": \"102030\" }")).unwrap();
        assert_eq!((both.look[1].ground, both.look[1].colours[&Tone::Hill]), (Some(Ground::Wetland), [0x10, 0x20, 0x30]));
    }

    #[test]
    fn every_fault_of_a_look_is_named() {
        let with = |entry: &str| of(&format!(r#"(drawn_from: "x", look: [{entry}])"#)).unwrap_err();
        let ring = "outline: [(45.0, 10.0), (45.0, 10.1), (45.1, 10.1)]";
        let rock = r#"colours: { "rock": "B9B4A8" }"#;
        for (entry, says) in [
            (format!(r#"colours: {{ "sea": "000000" }}, {ring}"#), "\"sea\" is no kind of ground"),
            (format!("ground: Paved(Gravel), {ring}"), "a gravel yard is not built yet"),
            (format!(r#"colours: {{ "rock": "B9B4A" }}, {ring}"#), "\"B9B4A\" is no colour"),
            (format!(r#"colours: {{ "rock": "GGGGGG" }}, {ring}"#), "\"GGGGGG\" is no colour"),
            (format!(r#"colours: {{ "rock": "+9B4A8" }}, {ring}"#), "\"+9B4A8\" is no colour"),
            (ring.to_string(), "neither colours, nor rock, nor a kind of ground"),
            (format!(r#"colours: {{ "rock": "B9B4A8", "rock": "000000" }}, {ring}"#), "\"rock\" twice"),
            (format!("{rock}, fade_m: -1.0, {ring}"), "a fade of -1 m"),
            (format!("{rock}, fade_m: 2000.5, {ring}"), "a fade of 2000.5 m"),
            (format!("{rock}, fade_m: NaN, {ring}"), "a fade of NaN m"),
            (format!("{rock}, outline: [(45.0, 10.0), (45.0, 10.1)]"), "its outline: an outline of 2 corners"),
            (format!("{rock}, outline: [(45.0, 10.0), (45.1, 10.1), (45.1, 10.0), (45.0, 10.1)]"), "its outline: an outline that meets itself"),
            (format!("{rock}, outline: [(-60.0, 10.0), (0.5, 10.0), (0.0, 20.0)]"), "its outline: it reaches over 60.5 degrees, at most 60"),
            (format!("{rock}, outline: [(45.0, -179.0), (45.0, 179.0), (46.0, 179.0)]"), "its outline: it reaches over 358 degrees"),
        ] {
            let e = with(&format!(r#"(label: "a", {entry})"#));
            assert!(e.starts_with("1 fault(s)") && e.contains("look 1 (a): ") && e.contains(says), "{entry}: {e}");
        }
        // (the parser's: a field it does not know, a surface that is none)
        assert!(with(&format!(r#"(label: "a", colour: "B9B4A8", {ring})"#)).contains("colour"));
        assert!(with(&format!(r#"(label: "a", ground: Paved(Mud), {ring})"#)).contains("Mud"));
    }

    /// An entry of beds alone, with these settings.
    fn beds(settings: &str) -> Result<File, String> {
        of(&format!(r#"(drawn_from: "x", look: [(label: "a", rock: Layered({settings}), outline: [(45.0, 10.0), (45.0, 10.1), (45.1, 10.1)])])"#))
    }

    #[test]
    fn beds_are_read() {
        let default = Beds { thick_m: 18.0, slant_deg: 0.0, falls_to_deg: 0.0, jagged_m: 1.0, lift_m: 0.0 };
        assert_eq!(beds("").unwrap().look[0].rock, Some(Rock::Layered(default)));
        let f = beds("thick_m: 0.0, slant_deg: 33.0, falls_to_deg: 261.0, jagged_m: 1.5, lift_m: -77.3").unwrap();
        let want = Beds { thick_m: 0.0, slant_deg: 33.0, falls_to_deg: 261.0, jagged_m: 1.5, lift_m: -77.3 };
        assert_eq!((f.look[0].rock, f.look[0].colours.len(), f.look[0].ground), (Some(Rock::Layered(want)), 0, None));
        assert!(of(LOOK).unwrap().look.iter().all(|l| l.rock.is_none()));
    }

    #[test]
    fn every_fault_of_beds_is_named() {
        for (settings, says) in [
            ("thick_m: NaN", "rock: thick_m of NaN"),
            ("thick_m: 5.5", "rock: thick_m of 5.5, neither 0 nor between 6 and 18"),
            ("thick_m: 18.5", "rock: thick_m of 18.5, neither 0 nor between 6 and 18"),
            ("slant_deg: 61.0", "rock: slant_deg of 61, not between 0 and 60"),
            ("falls_to_deg: 360.0", "rock: falls_to_deg of 360, not from 0 up to 360"),
            ("jagged_m: 5.5", "rock: jagged_m of 5.5, not between 0 and 5"),
            ("jagged_m: inf", "rock: jagged_m of inf, not between 0 and 5"),
            ("lift_m: -501.0", "rock: lift_m of -501, not between -500 and 500"),
        ] {
            let e = beds(settings).unwrap_err();
            assert!(e.starts_with("1 fault(s)") && e.contains("look 1 (a): ") && e.contains(says), "{settings}: {e}");
        }
        assert!(beds("rows: 3.0").unwrap_err().contains("rows"));
        // (a kind there is not: the message names it and those there are)
        let e = of(r#"(drawn_from: "x", look: [(label: "a", rock: Folded(), outline: [])])"#).unwrap_err();
        assert!(e.contains("Folded") && e.contains("Layered"), "{e}");
        // (the words that `rock` and `thick_m` were at first: refused by name)
        let e = of(r#"(drawn_from: "x", look: [(label: "a", beds: (slant_deg: 3.0), outline: [(45.0, 10.0), (45.0, 10.1), (45.1, 10.1)])])"#).unwrap_err();
        assert!(e.contains("`beds`") && e.contains("`rock`"), "{e}");
        let e = beds("massive_m: 18.0").unwrap_err();
        assert!(e.contains("`massive_m`") && e.contains("`thick_m`"), "{e}");
        // (the ends themselves are good)
        for good in ["thick_m: 6.0", "thick_m: 18.0", "thick_m: 0.0", "slant_deg: 60.0, falls_to_deg: 359.9", "jagged_m: 0.0", "jagged_m: 5.0, lift_m: -500.0"] {
            assert!(beds(good).is_ok(), "{good}");
        }
    }

    #[test]
    fn an_outline_of_a_look_has_a_most_of_corners() {
        let ring = |n: usize| {
            let at = |i: usize| (i as f64 / n as f64 * std::f64::consts::TAU).sin_cos();
            let all: Vec<String> = (0..n).map(at).map(|(s, c)| format!("({:.7}, {:.7})", 45.0 + 0.1 * s, 10.0 + 0.1 * c)).collect();
            format!(r#"(drawn_from: "x", look: [(label: "a", colours: {{ "rock": "B9B4A8" }}, outline: [{}])])"#, all.join(", "))
        };
        assert_eq!(of(&ring(CORNERS)).unwrap().look[0].outline.len(), 4096);
        assert!(of(&ring(CORNERS + 1)).unwrap_err().contains("look 1 (a): its outline: 4097 corners, at most 4096"));
    }

    #[test]
    fn a_file_with_a_look_alone_says_something() {
        let ring = "outline: [(45.0, 10.0), (45.0, 10.1), (45.1, 10.1)]";
        assert!(of(&format!(r#"(drawn_from: "x", look: [(label: "a", colours: {{ "rock": "B9B4A8" }}, {ring})])"#)).is_ok());
        assert!(of(r#"(drawn_from: "x", look: [])"#).unwrap_err().contains("says nothing"));
    }

    /// What is left of a file without its colours tells whether anything in it changed that is read at the next start.
    #[test]
    fn without_its_colours_a_file_is_what_else_it_says() {
        let a = of(LOOK).unwrap();
        for (was, is) in [("B9B4A8", "000000"), ("fade_m: 0.0", "fade_m: 7.0"), ("(45.86, 10.82)", "(45.85, 10.82)"), ("pale rock", "dark rock"), ("made up", "looked at"), ("look: [", "look: [(label: \"new\", colours: { \"hill\": \"102030\" }, outline: [(45.0, 10.0), (45.0, 10.1), (45.1, 10.1)]),")] {
            let b = of(&LOOK.replacen(was, is, 1)).unwrap();
            assert_ne!(a, b);
            assert_eq!(a.without_colours(), b.without_colours(), "{was}");
        }
        for (was, is) in [("Asphalt", "Stone"), ("a yard", "a square"), ("(45.9172, 10.8853)", "(45.9173, 10.8853)")] {
            assert_ne!(a.without_colours(), of(&LOOK.replacen(was, is, 1)).unwrap().without_colours(), "{was}");
        }
        // (beds are drawn alone, as colours are)
        assert_eq!(beds("").unwrap().without_colours(), File::default());
        let bedded = of(&LOOK.replace("ground: Paved(Asphalt)", "ground: Paved(Asphalt), rock: Layered(slant_deg: 9.0)")).unwrap();
        assert!(bedded != a && bedded.without_colours() == a.without_colours());
        // (an entry with both keeps its ground, and a file of colours alone is an empty one)
        let both = of(&LOOK.replace("ground: Paved(Asphalt)", "ground: Paved(Asphalt), fade_m: 3.0, colours: { \"hill\": \"102030\" }")).unwrap();
        assert_eq!(both.without_colours(), a.without_colours());
        assert_eq!(File { look: a.look[..1].to_vec(), ..a }.without_colours(), File::default());
    }

    #[test]
    fn every_kind_of_ground_but_the_sea_has_a_name() {
        use crate::Cover;
        for c in Cover::ALL {
            let own = if c == Cover::Vineyard { Cover::Orchard } else { c };
            assert_eq!(Tone::of_cover(c).map(|t| t.name().to_string()), (c != Cover::Sea).then(|| format!("{own:?}").to_lowercase()));
        }
        assert_eq!(Tone::ALL.map(Tone::name)[10..], ["hill", "steep"]);
        assert!(Tone::ALL.windows(2).all(|t| t[0] < t[1]));
    }

    /// The made-up area's landmark: its place, and the house of the map it takes the place of.
    #[test]
    fn the_made_up_tower_reads() {
        let file = |name: &str| {
            let path = format!("{}/../../tools/made-up-area/{name}", env!("CARGO_MANIFEST_DIR"));
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
        };
        let f = of(&file("overrides/open/tower.ron")).unwrap();
        assert_eq!((f.places.len(), f.places[0].model.as_str(), f.places[0].parts.len()), (1, "tower", 1));
        let walls = &f.places[0].parts[0];
        assert_eq!((walls.node.as_str(), walls.heading_deg, walls.seat), ("walls", 30.0, Seat::Ground));
        // Its place and the point of the map's part lie in one house of the map, and in no other.
        let json = |name: &str| -> serde_json::Value { serde_json::from_str(&file(name)).unwrap() };
        let at = |v: &serde_json::Value| steps([v["lat"].as_f64().unwrap(), v["lon"].as_f64().unwrap()]);
        let taken = json("overrides/osm/tower.json");
        let taken = taken["elements"].as_array().unwrap();
        assert_eq!((taken.len(), taken[0]["type"].as_str(), taken[0]["tags"]["7m:replaced"].as_str()), (1, Some("node"), Some("building")));
        let map = json("osm/area/map.json");
        let holds = |p: outline::Corner| -> Vec<i64> {
            let houses = map["elements"].as_array().unwrap().iter().filter(|e| e["tags"]["building"].is_string());
            let ring = |e: &serde_json::Value| e["geometry"].as_array().unwrap().iter().skip(1).map(at).collect::<Vec<_>>();
            houses.filter(|e| outline::holds(&ring(e), p)).map(|e| e["id"].as_i64().unwrap()).collect()
        };
        assert_eq!((holds(steps(walls.at)), holds(at(&taken[0]))), (vec![900109], vec![900109]));
    }

    #[test]
    fn arcos_far_sheet_reads() {
        let f = Far::of(&arco("arco-castle.far.json")).unwrap();
        assert_eq!((f.columns, f.rows, f.cell_m), (32, 58, 5.0));
        let corners = [[45.9213008, 10.8871163], [45.9212678, 10.8891142], [45.9238315, 10.8892012], [45.9238645, 10.8872033]];
        assert_eq!(f.corners, corners);
        assert_eq!(f.outline(), corners);
        assert_eq!([f.place(0, 0), f.place(31, 0), f.place(31, 57), f.place(0, 57)], corners);
        // (row by row from the south, each from the west)
        assert_eq!([f.height(0, 0), f.height(3, 1)], [170.5, 189.2]);
        // The keep's own ground, 231.3 m: its node (east 646390, north 5087085) is some metres off and
        // the sheet lies under the ground.
        let ([lat, lon], h) = (f.place(12, 10), f.height(12, 10));
        assert!((lat - 45.921738).abs() < 1e-6 && (lon - 10.887905).abs() < 1e-6, "{lat}, {lon}");
        assert!((220.0..231.3).contains(&h), "{h}");
    }

    #[test]
    fn a_far_sheet_out_of_shape_is_refused() {
        let good = r#"{"about": "a test", "drawn_from": "a test", "cell_m": 5, "columns": 3, "rows": 2,
            "corners": {"south_west": [47.0, 9.0], "south_east": [47.0, 9.1], "north_east": [47.1, 9.1], "north_west": [47.1, 9.0]},
            "cut": "each cell from its south-west to its north-east corner", "rows_from_the_south": [[1, 2, 3], [4, 5, 6.5]]}"#;
        let f = Far::of(good.as_bytes()).unwrap();
        assert_eq!((f.height(2, 0), f.height(0, 1), f.height(2, 1)), (3.0, 4.0, 6.5));
        for (was, is, what) in [
            ("[1, 2, 3]", "[1, 2]", "row 1 from the south has 2 heights, not 3"),
            ("[1, 2, 3], ", "", "1 rows of heights, not 2"),
            ("\"columns\": 3", "\"columns\": 1", "1 by 2 nodes"),
            ("[4, 5, 6.5]", "[4, 5, 1e300]", "out of range"),
            ("[4, 5, 6.5]", "[4, 5, null]", "null"),
            ("\"cell_m\": 5", "\"cell_m\": 0", "cells of 0 m"),
            ("each cell from its south-west to its north-east corner", "the other way", "the other way"),
            ("[47.0, 9.1]", "[47.0, 190.0]", "no place on the earth"),
            ("\"south_east\": [47.0, 9.1], \"north_east\": [47.1, 9.1]", "\"south_east\": [47.1, 9.1], \"north_east\": [47.0, 9.1]", "meets itself"),
            ("\"drawn_from\": \"a test\"", "\"drawn_from\": \"\"", "drawn_from"),
            ("\"cut\"", "\"turned\": 3, \"cut\"", "turned"),
        ] {
            assert!(good.contains(was), "{was}");
            let e = Far::of(good.replacen(was, is, 1).as_bytes()).expect_err(what);
            assert!(e.contains(what), "{what}: {e}");
        }
        let two = good.replace("[1, 2, 3]", "[1]").replace("\"cell_m\": 5", "\"cell_m\": -5");
        assert!(Far::of(two.as_bytes()).unwrap_err().starts_with("2 fault(s)"));
        assert!(Far::of(b"\xff").is_err());
    }
}
