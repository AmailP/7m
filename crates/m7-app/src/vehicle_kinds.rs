//! The kinds of vehicle that stand parked: which there are, their size and colours, how often each is
//! parked and what a car meets in one (`obstacle`). `vehicles` draws them.
//!
//! A kind is a car's folder whose `car.ron` has a `parked:` part (`cars::game::Parked`: its size, how
//! often it is parked and beside which others, its colours). A folder without `physics` is parked and
//! nobody drives it. No kind is known here by its name.
//!
//! Local frame as the car's chassis: X forward, Y up, Z right, ground at Y = 0, origin in the middle
//! of the footprint; metres.

use crate::car_files::ParkedFolder;
use crate::cars::CarKind;
use crate::layout::{Obstacle, ObstacleKind, Shape};
use bevy::prelude::Vec3;

/// One of the kinds read: its place among them (`car_files::parked`), the same for the whole run.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct VehicleKind(u16);

impl std::fmt::Debug for VehicleKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl VehicleKind {
    /// Every kind read at the start, those left out since among them.
    pub fn read() -> impl Iterator<Item = VehicleKind> + Clone {
        (0..crate::car_files::parked().len()).map(|i| VehicleKind(i as u16))
    }

    /// The kinds of this run, in their order (`cars::game::Parked::order`).
    pub fn all() -> impl Iterator<Item = VehicleKind> + Clone {
        VehicleKind::read().filter(|k| !k.folder().is_out())
    }

    /// Its place among the kinds read.
    pub fn index(self) -> usize {
        self.0.into()
    }

    /// The kind as read (`car_files`).
    pub fn folder(self) -> &'static ParkedFolder {
        &crate::car_files::parked()[self.index()]
    }

    /// The name of its folder.
    pub fn name(self) -> &'static str {
        &self.folder().key
    }

    /// The car that this kind is when driven: one model file serves both (`models`), unless the kind
    /// has its own.
    pub fn car(self) -> Option<CarKind> {
        let i = self.folder().car?;
        CarKind::all().find(|k| k.index() == i)
    }

    pub fn parse(s: &str) -> Option<VehicleKind> {
        VehicleKind::all().find(|k| k.name() == s.trim())
    }

    /// The colours it is painted in: its file's own, or the palette.
    pub fn palette(self) -> &'static [Colour] {
        own_or_palette(&self.folder().colours)
    }

    /// The paint (sRGB) of colour `colour`, which wraps.
    pub fn paint(self, colour: usize) -> [f32; 4] {
        let all = self.palette();
        all[colour % all.len()].1
    }

    /// How many numbers a parked one's colour is drawn from: of the palette, its first colours. (A
    /// kind with colours of its own draws from as many as the palette has, and `paint` wraps: which
    /// colours a file names then changes no other vehicle's draw, and its first ones come up a little more often.)
    pub fn colours(self) -> usize {
        self.folder().figures.colours.unwrap_or(PALETTE.len())
    }

    /// The kinds tried in turn where this one was drawn at the roadside: itself, then the shorter
    /// ones its file names. (One that is not in this run is passed over.)
    pub fn or_instead(self) -> Vec<VehicleKind> {
        let instead = self.folder().figures.roadside.iter().flat_map(|r| &r.instead);
        std::iter::once(self).chain(instead.filter_map(|key| VehicleKind::parse(key))).collect()
    }

    /// Overall size in the local frame [m]: length (X), height (Y), width (Z); bumpers and
    /// wheels included.
    pub fn dims(self) -> Vec3 {
        let s = spec(self);
        Vec3::new(s.length, s.height, s.width)
    }

    /// Front and rear axle positions along the length (local X, from the footprint's
    /// centre) and the track (the mean of front and rear) [m]: where the wheels touch the
    /// ground.
    pub fn axles(self) -> (f32, f32, f32) {
        let s = spec(self);
        let [xf, xr] = s.axle_x();
        (xf, xr, 0.5 * (s.track[0] + s.track[1]))
    }
}

/// The kinds of the game's own folders, by their places (`order`).
#[cfg(test)]
#[allow(non_upper_case_globals)]
impl VehicleKind {
    pub const Camoscio: VehicleKind = VehicleKind(0);
    pub const Bus: VehicleKind = VehicleKind(1);
    pub const Paciosa: VehicleKind = VehicleKind(2);
    pub const Lepre: VehicleKind = VehicleKind(3);
    pub const Codamozza: VehicleKind = VehicleKind(4);
    pub const Piera: VehicleKind = VehicleKind(5);
    pub const Peperina: VehicleKind = VehicleKind(6);
    pub const ALL: [VehicleKind; 7] = [
        VehicleKind::Piera,
        VehicleKind::Bus,
        VehicleKind::Paciosa,
        VehicleKind::Codamozza,
        VehicleKind::Lepre,
        VehicleKind::Camoscio,
        VehicleKind::Peperina,
    ];
}

/// The kinds parked at the roadside, in their order, and how often each is tried first.
pub fn at_the_roadside() -> Vec<(VehicleKind, f64)> {
    VehicleKind::all().filter_map(|k| Some((k, k.folder().figures.roadside.as_ref()?.share))).collect()
}

/// The kinds parked in the lot and how often each is, the most frequent first.
pub fn in_the_lot() -> Vec<(VehicleKind, f64)> {
    let mut kinds: Vec<_> = VehicleKind::all().filter_map(|k| Some((k, k.folder().figures.lot?))).collect();
    kinds.sort_by(|a, b| b.1.total_cmp(&a.1));
    kinds
}

/// The kind of `kinds` that `u` (from 0 to 1) draws, each as often as its share says. The shares are
/// of their sum, so a run with a kind more or a kind less still draws one of them every time. None:
/// there is no kind to draw.
pub fn drawn(kinds: &[(VehicleKind, f64)], u: f64) -> Option<VehicleKind> {
    let sum: f64 = kinds.iter().map(|(_, share)| share).sum();
    // (A sum that is one but for its rounding is one.)
    let u = if (sum - 1.0).abs() < 1e-9 { u } else { u * sum };
    let mut up_to = 0.0;
    let hit = kinds.iter().find(|(_, share)| {
        up_to += share;
        u < up_to
    });
    hit.or(kinds.last()).map(|(k, _)| *k)
}

/// A vehicle's period figures [m]: the mesh, the collider, the wheel contacts, the `low`
/// boxes and the kerbside slots all derive from these (and a drivable model can later).
/// Width is the body's without mirrors, height at the roof, unladen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleSpec {
    pub length: f32,
    pub width: f32,
    pub height: f32,
    pub wheelbase: f32,
    /// Front and rear track (tyre centre to tyre centre).
    pub track: [f32; 2],
    pub tyre_diameter: f32,
    pub tyre_section: f32,
    /// Front and rear overhang (bumper to axle).
    pub overhang: [f32; 2],
    pub ground_clearance: f32,
}

impl VehicleSpec {
    /// Height of the wheel centres above the ground (the tyre's rolling radius unladen).
    pub fn axle_height(&self) -> f32 {
        0.5 * self.tyre_diameter
    }

    /// Front and rear axle positions along the length (local X from the footprint's
    /// centre).
    pub fn axle_x(&self) -> [f32; 2] {
        let xf = 0.5 * self.length - self.overhang[0];
        [xf, xf - self.wheelbase]
    }

    /// The wheel centres in the local frame: front left, front right, rear left, rear
    /// right (left is -Z).
    pub fn wheel_centres(&self) -> [Vec3; 4] {
        let [xf, xr] = self.axle_x();
        let (y, [tf, tr]) = (self.axle_height(), self.track);
        [
            Vec3::new(xf, y, -0.5 * tf),
            Vec3::new(xf, y, 0.5 * tf),
            Vec3::new(xr, y, -0.5 * tr),
            Vec3::new(xr, y, 0.5 * tr),
        ]
    }
}

/// The figures of a kind, from its file.
pub fn spec(kind: VehicleKind) -> VehicleSpec {
    kind.folder().figures.spec()
}

/// Period body colours (sRGB), selectable by index (wraps) or name. The first six
/// are the 1950s/60s pastels; a kind's file says how many of the first it is painted in.
pub const PALETTE: [(&str, [f32; 4]); 16] = [
    ("pastel_blue", [0.55, 0.70, 0.82, 1.0]),
    ("ivory", [0.93, 0.89, 0.76, 1.0]),
    ("red", [0.72, 0.13, 0.12, 1.0]),
    ("mint", [0.56, 0.78, 0.64, 1.0]),
    ("yellow", [0.95, 0.80, 0.35, 1.0]),
    ("sea_blue", [0.22, 0.42, 0.58, 1.0]),
    ("mustard", [0.78, 0.60, 0.16, 1.0]),
    ("bronze", [0.45, 0.30, 0.18, 1.0]),
    ("white", [0.90, 0.90, 0.88, 1.0]),
    ("dark_green", [0.13, 0.30, 0.20, 1.0]),
    ("orange", [0.88, 0.42, 0.10, 1.0]),
    ("leaf_green", [0.36, 0.62, 0.14, 1.0]),
    ("orange_red", [0.86, 0.26, 0.10, 1.0]),
    ("anthracite", [0.11, 0.11, 0.12, 1.0]),
    ("beige", [0.70, 0.64, 0.52, 1.0]),
    ("burgundy", [0.46, 0.09, 0.20, 1.0]),
];

/// A body colour: its name (`_` between its words) and its sRGB.
pub type Colour = (String, [f32; 4]);

/// `PALETTE`, as a car's own colours are held.
pub fn palette() -> &'static [Colour] {
    static ALL: std::sync::OnceLock<Vec<Colour>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| PALETTE.map(|(n, c)| (n.to_string(), c)).to_vec())
}

/// The colours a car or a kind is painted in: its file's own (`cars::game::Game::own_colours`), or the palette.
pub fn own_or_palette(own: &'static [Colour]) -> &'static [Colour] {
    if own.is_empty() { palette() } else { own }
}

/// How many of `PALETTE`'s first colours suit the 1950s/60s city car and van.
#[cfg(test)]
pub const CLASSIC_COLOURS: usize = 6;

/// A palette index from a number or a colour name.
#[cfg(test)]
pub fn palette_index(s: &str) -> Option<usize> {
    let s = s.trim();
    s.parse::<usize>()
        .ok()
        .map(|i| i % PALETTE.len())
        .or_else(|| PALETTE.iter().position(|(n, _)| *n == s))
}

/// The collider of a vehicle parked at world `c` = [x, z] with its nose at `yaw` (radians
/// about Y, 0 = +X), in the layout's terms: a parked-car obstacle, the box of its footprint.
pub fn obstacle(kind: VehicleKind, c: [f64; 2], yaw: f64) -> Obstacle {
    let d = kind.dims();
    Obstacle {
        shape: Shape::Turned {
            c,
            half: [0.5 * d.x as f64, 0.5 * d.z as f64],
            turn: yaw,
        },
        kind: ObstacleKind::ParkedCar,
    }
}
