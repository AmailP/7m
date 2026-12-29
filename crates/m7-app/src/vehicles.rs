//! Period parked vehicles as static props, low-poly and flat-shaded like the roadster
//! (`car_view`): a small rear-engined city car and a forward-control van of the 1950s/60s,
//! a 1970s mid-size three-box saloon, a mid-1980s small three-door hatchback, a
//! small boxy two-door sports saloon, the hatchback's 4x4 sister of the later series, and
//! a five-door supermini of about 2000 in club racing trim (the cup hatchback).
//!
//! Built in code from cross-sections lofted along the length (the same `MeshBuilder` the
//! rest of the game uses, colours per vertex). Local frame as the car's chassis: X forward,
//! Y up, Z right, ground at Y = 0, origin in the middle of the footprint; metres.
//!
//! Each vehicle is two meshes: the painted body (wheels, lamps, bumpers included) and the
//! dark glass (glossier material), so a parked vehicle costs two draw calls. The wheels are
//! parts of their own (`wheel_part`) merged in at the spec's wheel centres; `build_body`
//! leaves them out.

use crate::layout::{Obstacle, ObstacleGrid, ObstacleKind, Shape};
#[cfg(test)]
use crate::meshes::cylinder;
use crate::meshes::MeshBuilder;
use bevy::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VehicleKind {
    /// Small rear-engined city car.
    Piera,
    /// Forward-control van.
    Berta,
    /// 1970s mid-size three-box four-door saloon, front engine, rear drive.
    Paciosa,
    /// Mid-1980s small three-door city hatchback with a cut-off tail.
    Codamozza,
    /// Small boxy two-door sports saloon.
    Lepre,
    /// The hatchback's four-wheel-drive sister, later series: raised, rigid rear axle.
    Camoscio,
    /// Five-door front-drive supermini of about 2000 prepared for one-make club circuit
    /// racing: lowered on slicks, a bare cabin with a roll cage.
    Peperina,
}

impl VehicleKind {
    pub const ALL: [VehicleKind; 7] = [
        VehicleKind::Piera,
        VehicleKind::Berta,
        VehicleKind::Paciosa,
        VehicleKind::Codamozza,
        VehicleKind::Lepre,
        VehicleKind::Camoscio,
        VehicleKind::Peperina,
    ];

    pub fn name(self) -> &'static str {
        match self {
            VehicleKind::Piera => "piera",
            VehicleKind::Berta => "berta",
            VehicleKind::Paciosa => "paciosa",
            VehicleKind::Codamozza => "codamozza",
            VehicleKind::Lepre => "lepre",
            VehicleKind::Camoscio => "camoscio",
            VehicleKind::Peperina => "peperina",
        }
    }

    /// The car that this kind is when parked: with `--models`, one file serves both
    /// (`models`). A new car's kind gets its row here. (The van is the bus parked.)
    pub fn car(self) -> Option<crate::cars::CarKind> {
        use crate::cars::CarKind;
        match self {
            VehicleKind::Piera => Some(CarKind::Piera),
            VehicleKind::Berta => Some(CarKind::Bus),
            VehicleKind::Paciosa => Some(CarKind::Paciosa),
            VehicleKind::Camoscio => Some(CarKind::Camoscio),
            VehicleKind::Peperina => Some(CarKind::Peperina),
            VehicleKind::Codamozza | VehicleKind::Lepre => None,
        }
    }

    pub fn parse(s: &str) -> Option<VehicleKind> {
        VehicleKind::ALL.into_iter().find(|k| k.name() == s.trim())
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

/// The period figures of each kind.
pub fn spec(kind: VehicleKind) -> VehicleSpec {
    let v = |length,
             width,
             height,
             wheelbase,
             track,
             tyre_diameter,
             tyre_section,
             front: f32,
             ground_clearance| VehicleSpec {
        length,
        width,
        height,
        wheelbase,
        track,
        tyre_diameter,
        tyre_section,
        overhang: [front, length - wheelbase - front],
        ground_clearance,
    };
    match kind {
        VehicleKind::Piera => v(
            2.97,
            1.32,
            1.32,
            1.84,
            [1.12, 1.13],
            0.50,
            0.125,
            0.50,
            0.13,
        ),
        VehicleKind::Berta => v(4.28, 1.72, 1.94, 2.40, [1.37, 1.36], 0.67, 0.15, 1.00, 0.24),
        VehicleKind::Paciosa => v(
            4.27,
            1.70,
            1.36,
            2.58,
            [1.42, 1.42],
            0.59,
            0.165,
            0.76,
            0.14,
        ),
        VehicleKind::Codamozza => v(
            3.39,
            1.51,
            1.43,
            2.16,
            [1.28, 1.28],
            0.55,
            0.135,
            0.66,
            0.14,
        ),
        VehicleKind::Lepre => v(
            3.86,
            1.59,
            1.42,
            2.45,
            [1.31, 1.31],
            0.56,
            0.145,
            0.62,
            0.14,
        ),
        // Wheelbase and tracks from the dimensioned sheet; the ends, the height and the
        // tyres as the later series' four-view drawing gives them at that wheelbase.
        VehicleKind::Camoscio => v(
            3.43,
            1.50,
            1.47,
            2.17,
            [1.254, 1.258],
            0.56,
            0.145,
            0.64,
            0.18,
        ),
        // Published width and wheelbase (1.634, 2.446 m, the road car's database figures);
        // the length, height and tracks are the body's own as drawn, fitted by measurement
        // (the database's are 3.823 m, 1.397 m and 1.434 / 1.378 m: the height is the
        // lowered race stance, 40 mm of lowering and about 30 mm of smaller wheel). 13-inch
        // racing slicks, close under the arches.
        VehicleKind::Peperina => v(
            3.828,
            1.634,
            1.320,
            2.446,
            [1.429, 1.384],
            0.50,
            0.185,
            0.77,
            0.17,
        ),
    }
}

/// Period body colours (sRGB), selectable by index (wraps) or name. The van wears the
/// colour below its white upper half. The first `CLASSIC_COLOURS` are the 1950s/60s
/// pastels the city car and the van are painted in; the later cars take any.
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

/// How many of `PALETTE`'s first colours suit the 1950s/60s city car and van.
pub const CLASSIC_COLOURS: usize = 6;

/// A palette index from a number or a colour name.
pub fn palette_index(s: &str) -> Option<usize> {
    let s = s.trim();
    s.parse::<usize>()
        .ok()
        .map(|i| i % PALETTE.len())
        .or_else(|| PALETTE.iter().position(|(n, _)| *n == s))
}

/// Whether a vehicle of `kind` in palette colour `colour` has a black textured roof
/// covering (about half the saloons: the odd colour indices).
pub fn vinyl_roof(kind: VehicleKind, colour: usize) -> bool {
    kind == VehicleKind::Paciosa && (colour % PALETTE.len()) % 2 == 1
}

/// The city car's variants by palette colour index: (a dark fabric sunroof, a tubular
/// guard looping up in front of the nose instead of the bright trim bar across it, a band
/// of cooling slots on the ledge under the rear window). Each about half of the parked
/// city cars, independently.
pub fn piera_variant(colour: usize) -> (bool, bool, bool) {
    let c = colour % PALETTE.len();
    (c % 2 == 0, matches!(c % 6, 0 | 1 | 5), c % 4 >= 2)
}

/// The two meshes of a vehicle, before upload.
pub struct VehicleMesh {
    pub body: MeshBuilder,
    pub glass: MeshBuilder,
    /// Whether the four wheels are merged into `body` (`build`) or left out (`build_body`).
    pub wheels: bool,
    /// A rigid rear axle (beam and differential) as a part of its own, in a frame centred
    /// between the rear wheel centres (`build_driven`); None: merged into `body`.
    pub axle: Option<MeshBuilder>,
    /// Parts tied between the body and that axle (leaf springs, propeller shaft), drawn
    /// as rods by the driven car: (end on the body in the model frame, end in the axle's
    /// frame, radius). Empty unless `axle` is a part of its own.
    pub tied: Vec<(Vec3, Vec3, f32)>,
    /// How the glass material is tinted over the glass' own vertex colours when the
    /// model is driven. For the tests alone (as `hidden_links`): the game's driven cars have
    /// theirs from their files. It goes with the driven cars' builders (stage 4 of the cars
    /// from files).
    #[cfg(test)]
    pub tint: GlassTint,
    /// Suspension links of the physics (`m7_physics::Car::links`, by index) that the
    /// driven car does not draw as rods: ones that stand for no part of the car as drawn.
    #[cfg(test)]
    pub hidden_links: &'static [usize],
}

/// The colour of a driven model's glass material, which multiplies the glass' vertex
/// colours: in the solid body mode, and in the see-through ones (translucent, frame
/// only), where the glass is fainter to show the frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassTint {
    pub solid: Color,
    pub see_through: Color,
}

impl GlassTint {
    /// Dark glass: the colour is the model's own (its vertex colours), about two thirds
    /// opaque. (For the tests alone, with `VehicleMesh::tint`.)
    #[cfg(test)]
    pub const DARK: GlassTint = GlassTint {
        solid: Color::srgba(1.0, 1.0, 1.0, 0.62),
        see_through: Color::srgba(1.0, 1.0, 1.0, 0.15),
    };

    /// The material's colour in body `mode`.
    pub fn colour(self, mode: crate::car_view::BodyMode) -> Color {
        if mode == crate::car_view::BodyMode::Solid {
            self.solid
        } else {
            self.see_through
        }
    }
}

impl VehicleMesh {
    pub fn triangles(&self) -> usize {
        (self.body.pos.len() + self.glass.pos.len()) / 3
    }
}

/// Build a vehicle in its local frame, wheels included.
pub fn build(kind: VehicleKind, colour: usize) -> VehicleMesh {
    assemble(kind, colour, true)
}

/// Build a vehicle's body alone in its local frame: everything but the four wheels (the
/// dark wells behind them stay). A driven vehicle spawns the wheels as parts of their own
/// (`wheel_part`) at `VehicleSpec::wheel_centres` and moves them.
pub fn build_body(kind: VehicleKind, colour: usize) -> VehicleMesh {
    assemble(kind, colour, false)
}

/// Build a driven vehicle's body: as `build_body`, and a rigid rear axle (the hatchback
/// 4x4's) left out as a part of its own in `VehicleMesh::axle`, to move with the wheels. For the
/// tests alone: the game draws the driven cars from their files, and this goes with the builders
/// that start from it (stage 4 of the cars from files).
#[cfg(test)]
pub fn build_driven(kind: VehicleKind, colour: usize) -> VehicleMesh {
    let mut vm = new_mesh(false);
    vm.axle = Some(MeshBuilder::new());
    if kind == VehicleKind::Piera {
        // The driven city car has the fabric sunroof in every paint; the nose guard and
        // the slot band still follow the paint, as on the parked ones.
        let (_, guard, slots) = piera_variant(colour);
        vm.glass.colour = GLASS;
        piera(&mut vm, PALETTE[colour % PALETTE.len()].1, true, guard, slots);
    } else {
        fill(&mut vm, kind, colour);
    }
    // (A vehicle without a rigid axle has no such part.)
    if vm.axle.as_ref().is_some_and(|a| a.pos.is_empty()) {
        vm.axle = None;
    }
    vm
}

/// Where the cup hatchback prop's fixed steering wheel sits (its hub, model frame) and the
/// radius it fills: `build_driven_peperina` takes it out. A copy of the prop's figures.
#[cfg(test)]
pub const PEPERINA_WHEEL_HUB: (Vec3, f32) = (Vec3::new(0.34, 0.88, -0.36), 0.18);

/// The cup hatchback's tailgate along the car (model frame x) [m]: the roof's end at its
/// hinges and the foot of its window.
const PEPERINA_TAILGATE: (f32, f32) = (-1.63, -1.85);

/// A rear wheel's house as the cabin sees it: the inner wall, the top and the two ends of
/// a box about `centre` (`half` its half sizes, on the side `centre.z` is), facing the
/// cabin. It has no outer face and no underside: the cabin's parts are drawn from every
/// camera, and those would stand in front of the wheel seen from outside.
#[cfg(test)]
pub(crate) fn wheel_house(b: &mut MeshBuilder, centre: Vec3, half: Vec3) {
    let s = centre.z.signum();
    // (x: -1 rear, 1 front; y: -1 foot, 1 top; z: 1 the inner wall, -1 the outer edge)
    let p = |x: f32, y: f32, z: f32| centre + Vec3::new(x * half.x, y * half.y, -s * z * half.z);
    for q in [
        [p(-1.0, -1.0, 1.0), p(1.0, -1.0, 1.0), p(1.0, 1.0, 1.0), p(-1.0, 1.0, 1.0)],
        [p(-1.0, 1.0, 1.0), p(1.0, 1.0, 1.0), p(1.0, 1.0, -1.0), p(-1.0, 1.0, -1.0)],
        [p(1.0, -1.0, 1.0), p(1.0, -1.0, -1.0), p(1.0, 1.0, -1.0), p(1.0, 1.0, 1.0)],
        [p(-1.0, -1.0, 1.0), p(-1.0, -1.0, -1.0), p(-1.0, 1.0, -1.0), p(-1.0, 1.0, 1.0)],
    ] {
        b.quad(q[0], q[1], q[2], q[3], Some(centre));
    }
}

/// The driven cup hatchback as built in code, for the tests alone: the game draws her
/// (`cars::peperina`) from her model file, and the physics' skin points were measured on this
/// body. It goes with the other builders and their hashes (stage 4 of the cars from files), and
/// with it `wheel_house`, `PEPERINA_WHEEL_HUB` and `PEPERINA_LINING`, which only this asks for.
///
/// `build_driven`'s body less its fixed steering wheel, and its
/// bare cabin (the floor, the inner panels, the headlining, the cage) as a part of its own
/// (so it can be drawn without the roof's shadow), the bare metal painted in the livery's
/// main colour. The prop's cabin closes the tailgate with one panel under its window (all
/// that is seen through the side windows from outside); the driver looking back needs the
/// window, so here that panel is left out and the tailgate's frame is lined instead, each
/// side from the window sill up to the glass's edge; a strip joins the tail's panel to
/// the glass's foot, and the pillar's leaning front edge is set in with the panel behind
/// it. The parked ones are untouched.
#[cfg(test)]
pub fn build_driven_peperina(colour: usize) -> (VehicleMesh, MeshBuilder) {
    let mut vm = build_driven(VehicleKind::Peperina, colour);
    let (_, main, _) = peperina_livery(colour);
    let floor = shade(PEPERINA_CABIN, 0.7);
    let (hub, r) = PEPERINA_WHEEL_HUB;
    let (mut body, mut cabin) = (MeshBuilder::new(), MeshBuilder::new());
    let b = &vm.body;
    // The tailgate's inside: the cabin's one panel wholly between the roof's end and the
    // window's foot (the sides' panels there reach down to the floor, the tail's stands at
    // the foot).
    let (x_end, x_base) = PEPERINA_TAILGATE;
    let tailgate = |t: usize| {
        let p = &b.pos[t..t + 3];
        b.col[t] == PEPERINA_CABIN
            && p.iter().all(|p| p[0] < x_end + 1e-4 && p[0] > x_base - 1e-4 && p[1] > 0.5)
            && p.iter().any(|q| (q[0] - p[0][0]).abs() > 0.1)
    };
    // Its corners (the roof edge's foot each side at both ends) and the glass's (the
    // widest points of the window at the same ends).
    let widest = |pos: &[[f32; 3]], x: f32| {
        let at = pos.iter().filter(|p| (p[0] - x).abs() < 1e-4);
        at.max_by(|a, b| a[2].total_cmp(&b[2])).map(|p| Vec3::from(*p))
    };
    let panel: Vec<[f32; 3]> = (0..b.pos.len())
        .step_by(3)
        .filter(|&t| tailgate(t))
        .flat_map(|t| b.pos[t..t + 3].to_vec())
        .collect();
    let frame = [x_end, x_base].map(|x| (widest(&panel, x), widest(&vm.glass.pos, x)));
    // The window sill each end (the top of the sides' panels there), and the rear door
    // window's end, where the pillar's leaning front edge stands on the skin itself.
    let xe = spec(VehicleKind::Peperina).axle_x()[1];
    let sills = [x_end, x_base].map(|x| {
        let at = b.pos.iter().zip(&b.col).filter(|(p, c)| {
            **c == PEPERINA_CABIN && (p[0] - x).abs() < 1e-4 && p[2] > 0.5 && p[1] < 0.95
        });
        at.max_by(|a, b| a.0[1].total_cmp(&b.0[1])).map(|(p, _)| Vec3::from(*p))
    });
    let leaning = |t: usize| {
        b.col[t] == PEPERINA_CABIN && b.pos[t..t + 3].iter().any(|p| (p[0] - xe - 0.22).abs() < 1e-4)
    };
    for t in (0..b.pos.len()).step_by(3) {
        if tailgate(t) {
            continue;
        }
        let c = b.col[t];
        let near = b.pos[t..t + 3].iter().all(|p| Vec3::from(*p).distance(hub) < r);
        if near && c == SATIN_BLACK {
            continue;
        }
        let same = b.col[t..t + 3].iter().all(|x| *x == c);
        // (The headlining, over the windows' tops, in a pale grey primer: the cockpit
        // view's top band behind the HUD's status line stays light.)
        let high = b.pos[t..t + 3].iter().all(|p| p[1] > 1.12);
        let repaint = match c {
            _ if !same => None,
            x if x == PEPERINA_CABIN && high => Some(PEPERINA_LINING),
            x if x == PEPERINA_CABIN => Some(shade(main, 0.92)),
            x if x == floor => Some(shade(main, 0.7)),
            x if x == PEPERINA_CAGE => Some(x),
            _ => None,
        };
        let to = if repaint.is_some() { &mut cabin } else { &mut body };
        let mut tri = [b.pos[t], b.pos[t + 1], b.pos[t + 2]];
        if repaint.is_some() && leaning(t) {
            // In with the panel behind it (4 mm under the skin), so they meet.
            for p in &mut tri {
                p[2] -= p[2].signum() * 0.004;
            }
        }
        to.pos.extend_from_slice(&tri);
        to.nor.extend_from_slice(&b.nor[t..t + 3]);
        match repaint {
            Some(col) => to.col.extend(std::iter::repeat_n(col, 3)),
            None => to.col.extend_from_slice(&b.col[t..t + 3]),
        }
    }
    // The frame's lining each side, 4 mm under the skin, facing in: the side from the
    // window sill up to the roof edge's foot (where the panel's edge was), then the
    // corner from there to the glass's edge.
    if let ([(Some(e0), Some(g0)), (Some(e1), Some(g1))], [Some(s0), Some(s1)]) = (frame, sills) {
        cabin.colour = shade(main, 0.92);
        // The tail's panel ends at the sill's height; from there to the glass's foot,
        // narrowing from the sills' ends to the glass's corners as the skin does.
        let (lo, hi) = (s1.y - 0.004, g1.y + 0.002);
        cabin.quad(
            Vec3::new(x_base, lo, -s1.z + 0.004),
            Vec3::new(x_base, lo, s1.z - 0.004),
            Vec3::new(x_base, hi, g1.z),
            Vec3::new(x_base, hi, -g1.z),
            Some(Vec3::new(x_base - 1.0, lo, 0.0)),
        );
        let centre = 0.25 * (e0 + g0 + e1 + g1);
        let inside = Vec3::new(centre.x + 0.3, centre.y - 0.3, 0.0);
        for s in [-1.0f32, 1.0] {
            for q in [[s0, e0, e1, s1], [e0, g0, g1, e1]] {
                let q = q.map(|v| {
                    let v = Vec3::new(v.x, v.y, v.z * s);
                    v + (inside - v).normalize() * 0.004
                });
                let c = 0.25 * (q[0] + q[1] + q[2] + q[3]);
                cabin.quad(q[0], q[1], q[2], q[3], Some(c + (c - inside)));
            }
        }
    }
    // The rear wheels' arches: a box over each tyre (0.50 m across, its inner wall about
    // 0.59 m off the centre line, inside the sides' panels), with room for the axle's
    // travel; a drawn estimate. Without them the tyre and the road show beside the
    // driver looking back.
    cabin.colour = shade(main, 0.92);
    for s in [-1.0f32, 1.0] {
        wheel_house(&mut cabin, Vec3::new(xe, 0.41, s * 0.675), Vec3::new(0.30, 0.20, 0.095));
    }
    vm.body = body;
    (vm, cabin)
}

pub(crate) fn new_mesh(wheels: bool) -> VehicleMesh {
    VehicleMesh {
        body: MeshBuilder::new(),
        glass: MeshBuilder::new(),
        wheels,
        axle: None,
        tied: Vec::new(),
        #[cfg(test)]
        tint: GlassTint::DARK,
        #[cfg(test)]
        hidden_links: &[],
    }
}

fn assemble(kind: VehicleKind, colour: usize, wheels: bool) -> VehicleMesh {
    assemble_with(crate::models::in_use(), kind, colour, wheels)
}

/// The kind from its file when `files` has one (`--models`), else built in code.
pub(crate) fn assemble_with(
    files: Option<&crate::models::Registry>,
    kind: VehicleKind,
    colour: usize,
    wheels: bool,
) -> VehicleMesh {
    files
        .and_then(|f| f.vehicle(kind, colour, wheels))
        .unwrap_or_else(|| assemble_in_code(kind, colour, wheels))
}

fn assemble_in_code(kind: VehicleKind, colour: usize, wheels: bool) -> VehicleMesh {
    let mut vm = new_mesh(wheels);
    fill(&mut vm, kind, colour);
    vm
}

fn fill(vm: &mut VehicleMesh, kind: VehicleKind, colour: usize) {
    let paint = PALETTE[colour % PALETTE.len()].1;
    vm.glass.colour = GLASS;
    match kind {
        VehicleKind::Piera => {
            let (fabric, guard, slots) = piera_variant(colour);
            piera(vm, paint, fabric, guard, slots)
        }
        VehicleKind::Berta => berta(vm, paint),
        VehicleKind::Paciosa => paciosa(vm, paint, vinyl_roof(kind, colour)),
        VehicleKind::Codamozza => codamozza(vm, paint, colour),
        VehicleKind::Lepre => lepre(vm, paint),
        VehicleKind::Camoscio => camoscio(vm, paint, colour),
        VehicleKind::Peperina => peperina(vm, colour),
    }
}

/// The most triangles a parked vehicle of the kind may have (the project's own limits, held
/// by `vehicles_within_budget_and_size`).
pub(crate) fn budget(kind: VehicleKind) -> usize {
    match kind {
        VehicleKind::Piera => 3000,
        // (1500 for the body and its bare cabin, and the spoked wheels)
        VehicleKind::Peperina => {
            1500 + 4 * wheel_part(kind, PALETTE[0].1, 1.0).pos.len() / 3
        }
        _ => 1500,
    }
}

/// Where a parked vehicle, wheels included, misses the kind's figures: its size (2 cm), the
/// ground under it (1 cm) and its middle (2.5 cm along, 5 mm across). The limits are
/// regression bands, set round the models built in code (`vehicles_within_budget_and_size`):
/// what those keep to, not a tolerance taken from anywhere. `mirrors_in_body`: the door
/// mirrors are part of `vm`'s body, as in the models built in code, and are left out of the
/// width by a height for each kind. (A file's own mirror nodes are not in `vm`, and all of the
/// body is its width; a car's full file without them, whose mirrors may be anywhere in its
/// body, has them left out by their size: `models::without_mirrors`.)
pub(crate) fn size_faults(
    kind: VehicleKind,
    vm: &VehicleMesh,
    mirrors_in_body: bool,
) -> Vec<String> {
    let points = || vm.body.pos.iter().chain(&vm.glass.pos).map(|p| Vec3::from(*p));
    let lo = points().fold(Vec3::INFINITY, Vec3::min);
    let hi = points().fold(Vec3::NEG_INFINITY, Vec3::max);
    let mut size = hi - lo;
    let mirrors = match kind {
        VehicleKind::Camoscio => Some(0.9),
        VehicleKind::Peperina => Some(0.84),
        _ => None,
    };
    if let Some(below) = mirrors.filter(|_| mirrors_in_body) {
        // (its door mirrors stand out beyond the body: the width without them)
        let sides = vm.body.pos.iter().filter(|p| p[1] < below);
        size.z = 2.0 * sides.map(|p| p[2].abs()).fold(0.0f32, f32::max);
    }
    let want = kind.dims();
    let mut faults = Vec::new();
    for (got, want, axis) in [
        (size.x, want.x, "length"),
        (size.y, want.y, "height"),
        (size.z, want.z, "width"),
    ] {
        // (Written so that a figure that is no number fails too.)
        if !((got - want).abs() <= 0.02) {
            faults.push(format!("{axis} {got:.3}, the kind's is {want:.3}"));
        }
    }
    faults.extend(place_faults(lo, hi));
    faults
}

/// Where a parked vehicle with these bounds misses the ground (1 cm) and the middle of its
/// footprint (`size_faults`).
pub(crate) fn place_faults(lo: Vec3, hi: Vec3) -> Vec<String> {
    let mut faults = Vec::new();
    if !(lo.y.abs() < 0.01) {
        faults.push(format!("stands {:.3} m from the ground", lo.y));
    }
    let middle = 0.5 * (lo + hi);
    if !(middle.x.abs() < 0.025 && middle.z.abs() < 0.005) {
        faults.push(format!(
            "its middle is {:.3} m along and {:.3} m across from the origin",
            middle.x, middle.z
        ));
    }
    faults
}

/// The parked vehicles' glass on `low`, drawn opaque in the body's mesh (`parking::append_low`):
/// the dark of a window seen from outside in daylight (estimate, as `GLASS`).
pub const LOW_GLASS: [f32; 4] = [0.16, 0.18, 0.21, 1.0];

/// A static, non-driven prop: the vehicle at `transform` (render space; the root follows
/// the floating origin). Returns the root entity. Collision is separate: see [`obstacle`].
pub fn spawn_vehicle(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    kind: VehicleKind,
    colour: usize,
    transform: Transform,
) -> Entity {
    spawn_mesh(commands, meshes, materials, kind, build(kind, colour), transform)
}

/// [`spawn_vehicle`] for a mesh already built (`build`, or `build_body` for the body alone).
fn spawn_mesh(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    kind: VehicleKind,
    vm: VehicleMesh,
    transform: Transform,
) -> Entity {
    info!(
        "vehicle {}: {} triangles, 2 draw calls",
        kind.name(),
        vm.triangles()
    );
    let paint = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.5,
        ..default()
    });
    let glass = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.12,
        reflectance: 0.7,
        ..default()
    });
    let (body, glass_mesh) = (meshes.add(vm.body.build()), meshes.add(vm.glass.build()));
    commands
        .spawn((
            Name::new(kind.name()),
            transform,
            Visibility::default(),
            crate::origin::Rebased,
        ))
        .with_children(|p| {
            p.spawn((Mesh3d(body), MeshMaterial3d(paint)));
            p.spawn((Mesh3d(glass_mesh), MeshMaterial3d(glass)));
        })
        .id()
}

/// The collider of a vehicle parked at world `c` = [x, z] with its nose at `yaw` (radians
/// about Y, 0 = +X), in the layout's terms: a parked-car obstacle shaped as a capsule
/// along the length (round ends of the vehicle's half width), right for any heading
/// (`Shape::Aabb` only fits a heading along an axis).
pub fn obstacle(kind: VehicleKind, c: [f64; 2], yaw: f64) -> Obstacle {
    let d = kind.dims();
    let r = 0.5 * d.z as f64;
    let half = (0.5 * d.x as f64 - r).max(0.0);
    let (fx, fz) = (yaw.cos(), -yaw.sin());
    Obstacle {
        shape: Shape::Segment {
            a: [c[0] - fx * half, c[1] - fz * half],
            b: [c[0] + fx * half, c[1] + fz * half],
            r,
            y: crate::layout::UNBOUNDED,
        },
        kind: ObstacleKind::ParkedCar,
    }
}

// ---- `--show-vehicle KIND[,COLOUR]` ----------------------------------------------------

#[derive(Resource, Clone, Copy)]
struct ShowSpec {
    kind: VehicleKind,
    colour: usize,
    /// The body alone, its wheels left out (`build_body`).
    bare: bool,
}

/// `KIND[,COLOUR]` with KIND `piera`, `berta`, `paciosa`, `codamozza`, `lepre`,
/// `camoscio` or `peperina` and COLOUR a palette index or name (a third field,
/// `body`, is `install_show`'s).
pub fn parse_show(spec: &str) -> Result<(VehicleKind, usize), String> {
    let mut it = spec.split(',');
    let name = it.next().unwrap_or("");
    let kind = VehicleKind::parse(name).ok_or_else(|| {
        format!(
            "unknown vehicle '{name}' (piera, berta, paciosa, codamozza, lepre, \
             camoscio or peperina)"
        )
    })?;
    let colour = match it.next() {
        Some(c) => palette_index(c).ok_or_else(|| format!("unknown colour '{c}'"))?,
        None => 0,
    };
    Ok((kind, colour))
}

/// Place the vehicle 4 m to the right of the car's start, facing the same way, and in the
/// orbit camera turn round it instead of the car (close-up screenshots: `--orbit` then sets
/// the angles and distance about the shown vehicle, with the car alongside for scale).
/// `KIND,COLOUR,body` shows the body alone, without its wheels.
pub fn install_show(app: &mut App, spec: &str) {
    match parse_show(spec) {
        Ok((kind, colour)) => {
            let bare = spec.split(',').nth(2).map(str::trim) == Some("body");
            app.insert_resource(ShowSpec { kind, colour, bare })
                .add_systems(Startup, show_vehicle)
                .add_systems(Update, focus_on_shown.after(crate::Stage::Camera));
        }
        Err(e) => warn!("--show-vehicle: {e}"),
    }
}

/// The shown vehicle's root entity.
#[derive(Resource)]
struct ShownVehicle(Entity);

fn show_vehicle(
    spec: Res<ShowSpec>,
    mut sim: ResMut<crate::SimRes>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let pose = sim.0.cars[0].car.chassis_pose();
    let p = pose.translation.vector;
    let f = pose.rotation * m7_physics::nalgebra::Vector3::x();
    let yaw = (-f.z).atan2(f.x);
    let (x, z) = (p.x + 4.0 * yaw.sin(), p.z + 4.0 * yaw.cos());
    let h = sim.0.terrain.height(x, z);
    let t = Transform::from_translation(crate::origin::to_render(x, h, z))
        .with_rotation(Quat::from_rotation_y(yaw as f32));
    let (c, m, mt) = (&mut commands, &mut *meshes, &mut *materials);
    let e = if spec.bare {
        spawn_mesh(c, m, mt, spec.kind, build_body(spec.kind, spec.colour), t)
    } else {
        spawn_vehicle(c, m, mt, spec.kind, spec.colour, t)
    };
    commands.insert_resource(ShownVehicle(e));
    let layout = &mut sim.0.layout;
    layout.obstacles.push(obstacle(spec.kind, [x, z], yaw));
    if layout.grid.is_some() {
        layout.grid = Some(ObstacleGrid::build(&layout.obstacles));
    }
}

/// Orbit cameras: keep the view the camera system chose round the car, moved so it looks at
/// the middle of the shown vehicle.
fn focus_on_shown(
    shown: Option<Res<ShownVehicle>>,
    sim: Res<crate::SimRes>,
    roots: Query<&Transform, Without<crate::camera::MainCamera>>,
    mut cams: Query<(&crate::camera::CamState, &mut Transform), With<crate::camera::MainCamera>>,
) {
    let Some(shown) = shown else { return };
    let Ok(v) = roots.get(shown.0) else { return };
    let car = crate::car_view::iso_to_transform(&sim.0.cars[0].car.chassis_pose()).translation
        + Vec3::Y * 0.5;
    let target = v.translation + Vec3::Y * 0.6;
    for (st, mut cam) in &mut cams {
        if st.mode == crate::camera::CamMode::Orbit {
            cam.translation += target - car;
        }
    }
}

// ---- Shared colours ------------------------------------------------------------------
/// Every parked vehicle's glass, drawn solid, from code or from a file (`models`).
pub(crate) const GLASS: [f32; 4] = [0.10, 0.13, 0.17, 1.0];
const TYRE: [f32; 4] = [0.07, 0.07, 0.08, 1.0];
const DARK: [f32; 4] = [0.10, 0.10, 0.11, 1.0];
pub(crate) const CHROME: [f32; 4] = [0.88, 0.89, 0.92, 1.0];
const LAMP: [f32; 4] = [1.0, 0.98, 0.85, 1.0];
const AMBER: [f32; 4] = [1.0, 0.62, 0.12, 1.0];
const RED: [f32; 4] = [0.80, 0.08, 0.06, 1.0];
const PLATE: [f32; 4] = [0.90, 0.90, 0.86, 1.0];
const WHITE: [f32; 4] = [0.94, 0.93, 0.89, 1.0];

/// The shared colours by role, as `model_export` names their materials.
pub(crate) const ROLE_COLOURS: [(&str, [f32; 4]); 8] = [
    ("tyre", TYRE),
    ("dark", DARK),
    ("chrome", CHROME),
    ("lamp", LAMP),
    ("amber", AMBER),
    ("red", RED),
    ("plate", PLATE),
    ("white", WHITE),
];

fn shade(c: [f32; 4], k: f32) -> [f32; 4] {
    [c[0] * k, c[1] * k, c[2] * k, c[3]]
}

// ---- Cross-section loft ----------------------------------------------------------------

/// One cross-section of a body at `x`: heights of the underside, the widest point (also
/// the two-tone split), the window sill and the top, with half widths there, the corner
/// radii at the bottom and the roof edge, a crown on the centre line, and `soft`: how far
/// (0..1) the extra shoulder point just above the widest one eases the waist crease in
/// (0 = a hard crease; that strip is then left out).
#[derive(Clone, Copy, Debug)]
struct Sec {
    x: f32,
    yb: f32,
    ysplit: f32,
    ybelt: f32,
    ytop: f32,
    hwb: f32,
    hw: f32,
    hwbelt: f32,
    hwt: f32,
    cb: f32,
    ct: f32,
    crown: f32,
    soft: f32,
}

impl Sec {
    fn lerp(a: &Sec, b: &Sec, t: f32) -> Sec {
        let l = |p: f32, q: f32| p + (q - p) * t;
        Sec {
            x: l(a.x, b.x),
            yb: l(a.yb, b.yb),
            ysplit: l(a.ysplit, b.ysplit),
            ybelt: l(a.ybelt, b.ybelt),
            ytop: l(a.ytop, b.ytop),
            hwb: l(a.hwb, b.hwb),
            hw: l(a.hw, b.hw),
            hwbelt: l(a.hwbelt, b.hwbelt),
            hwt: l(a.hwt, b.hwt),
            cb: l(a.cb, b.cb),
            ct: l(a.ct, b.ct),
            crown: l(a.crown, b.crown),
            soft: l(a.soft, b.soft),
        }
    }
}

/// What a strip of the section ring is (right side bottom → top, then the left side).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Band {
    /// Bottom corner.
    Under,
    /// Underside to the widest point.
    Lower,
    /// Widest point to the window sill.
    Upper,
    /// Window sill to the roof edge (side windows).
    Green,
    /// Roof edge rounding, outer half (pillars, rails).
    Edge,
    /// Roof edge rounding, inner half (wraps the screens round).
    Rim,
    /// Across the top (roof, bonnet, screens, lids).
    Top,
    /// Flat underside (not drawn).
    Bottom,
}

const RING: usize = 17;
/// Index of the crown point (top centre) in a ring.
const CROWN: usize = RING / 2;
/// Index of the window-sill point (right side) in a ring.
const BELT: usize = 4;
const BANDS: [Band; RING] = [
    Band::Under,
    Band::Lower,
    Band::Upper,
    Band::Upper,
    Band::Green,
    Band::Edge,
    Band::Rim,
    Band::Top,
    Band::Top,
    Band::Rim,
    Band::Edge,
    Band::Green,
    Band::Upper,
    Band::Upper,
    Band::Lower,
    Band::Under,
    Band::Bottom,
];

/// The ring of a section: R1..R8 up the right side (+Z), the crown point, L8..L1 down the
/// left. Heights are clamped so the points stay in order on low sections (nose, tail).
fn ring(s: &Sec) -> [Vec3; RING] {
    let ct = s.ct.min((s.ytop - s.yb) * 0.3).min(s.hwt * 0.5);
    let ybelt = s.ybelt.min(s.ytop - ct - 0.004);
    let ysplit = s.ysplit.min(ybelt - 0.004);
    let cb = s.cb.min((ysplit - s.yb) * 0.6).max(0.003);
    // Shoulder: a third of the way up to the sill, a little in from the widest point.
    let ysh = ysplit + s.soft * 0.4 * (ybelt - ysplit);
    let hwsh = s.hw - s.soft * (0.12 * (s.hw - s.hwbelt) + 0.004);
    let r = [
        (s.yb, s.hwb - cb),
        (s.yb + cb, s.hwb),
        (ysplit, s.hw),
        (ysh, hwsh),
        (ybelt, s.hwbelt),
        (s.ytop - ct, s.hwt),
        (s.ytop - 0.293 * ct, s.hwt - 0.293 * ct),
        (s.ytop, s.hwt - ct),
    ];
    let mut out = [Vec3::ZERO; RING];
    for (i, (y, z)) in r.iter().enumerate() {
        out[i] = Vec3::new(s.x, *y, *z);
        out[RING - 1 - i] = Vec3::new(s.x, *y, -*z);
    }
    out[CROWN] = Vec3::new(s.x, s.ytop + s.crown, 0.0);
    out
}

#[derive(Clone, Copy)]
enum Fill {
    Paint([f32; 4]),
    Glass,
    Skip,
}

fn put(vm: &mut VehicleMesh, f: Fill) -> Option<&mut MeshBuilder> {
    match f {
        Fill::Paint(c) => {
            vm.body.colour = c;
            Some(&mut vm.body)
        }
        Fill::Glass => Some(&mut vm.glass),
        Fill::Skip => None,
    }
}

/// A body: key sections (front to back, x decreasing) interpolated linearly, with wheel
/// arches cut into the underside: (axle x, arch radius, wheel centre height).
struct Body {
    keys: Vec<Sec>,
    arches: Vec<(f32, f32, f32)>,
}

impl Body {
    fn at(&self, x: f32) -> Sec {
        let k = &self.keys;
        let mut s = if x >= k[0].x {
            k[0]
        } else if x <= k[k.len() - 1].x {
            k[k.len() - 1]
        } else {
            let i = k
                .windows(2)
                .position(|w| x <= w[0].x && x >= w[1].x)
                .unwrap_or(0);
            let t = (k[i].x - x) / (k[i].x - k[i + 1].x).max(1e-6);
            Sec::lerp(&k[i], &k[i + 1], t)
        };
        s.x = x;
        for &(xc, ra, rw) in &self.arches {
            let dx = x - xc;
            if dx.abs() <= ra {
                s.yb = s.yb.max(rw + (ra * ra - dx * dx).max(0.0).sqrt());
            }
        }
        s
    }

    /// Sections at the keys, the arch samples and the `extra` stations (window edges).
    fn sections(&self, extra: &[f32]) -> Vec<Sec> {
        let mut xs: Vec<f32> = self
            .keys
            .iter()
            .map(|k| k.x)
            .chain(extra.iter().copied())
            .collect();
        for &(xc, ra, _) in &self.arches {
            for f in [-1.0, -0.62, 0.0, 0.62, 1.0] {
                xs.push(xc + f * ra);
            }
        }
        xs.sort_by(|a, b| b.total_cmp(a));
        xs.dedup_by(|a, b| (*a - *b).abs() < 0.012);
        xs.into_iter().map(|x| self.at(x)).collect()
    }

    /// Loft the sections; `fill(band, x, y)` picks paint or glass per strip; the end caps
    /// take `front` / `rear`.
    fn loft(
        &self,
        vm: &mut VehicleMesh,
        extra: &[f32],
        fill: &dyn Fn(Band, f32, f32) -> Fill,
        front: Fill,
        rear: Fill,
    ) {
        let secs = self.sections(extra);
        let rings: Vec<[Vec3; RING]> = secs.iter().map(ring).collect();
        for w in rings.windows(2) {
            let (r0, r1) = (&w[0], &w[1]);
            let xm = 0.5 * (r0[0].x + r1[0].x);
            for i in 0..RING {
                let j = (i + 1) % RING;
                if r0[i] == r0[j] && r1[i] == r1[j] {
                    continue; // collapsed strip (no shoulder)
                }
                let ym = 0.25 * (r0[i].y + r0[j].y + r1[i].y + r1[j].y);
                if let Some(b) = put(vm, fill(BANDS[i], xm, ym)) {
                    b.quad(r0[i], r0[j], r1[j], r1[i], None);
                }
            }
        }
        for (r, f, is_front) in [
            (&rings[0], front, true),
            (&rings[rings.len() - 1], rear, false),
        ] {
            let c = r.iter().copied().sum::<Vec3>() / RING as f32;
            if let Some(b) = put(vm, f) {
                for i in 0..RING {
                    let j = (i + 1) % RING;
                    if is_front {
                        b.tri(c, r[j], r[i], None);
                    } else {
                        b.tri(c, r[i], r[j], None);
                    }
                }
            }
        }
    }

    /// A point on the top strip at (x, z).
    fn top_pt(&self, x: f32, z: f32) -> Vec3 {
        let r = ring(&self.at(x));
        let (e, t) = (r[CROWN - 1], r[CROWN]);
        let u = (z.abs() / e.z.max(1e-3)).min(1.0);
        Vec3::new(x, t.y + (e.y - t.y) * u, z)
    }

    /// A point on the body side at (x, y), side +1 right / -1 left.
    fn side_pt(&self, x: f32, y: f32, side: f32) -> Vec3 {
        let r = ring(&self.at(x));
        for i in 0..CROWN - 1 {
            let (a, b) = (r[i], r[i + 1]);
            if y >= a.y && y <= b.y {
                let t = (y - a.y) / (b.y - a.y).max(1e-5);
                return Vec3::new(x, y, (a.z + (b.z - a.z) * t) * side);
            }
        }
        let z = if y < r[0].y { r[0].z } else { r[CROWN - 1].z };
        Vec3::new(x, y, z * side)
    }

    /// The first point on the body, coming from the front (or the back, `dir` -1), at
    /// height y and lateral z (for lamps on a rounded nose or tail).
    fn end_pt(&self, y: f32, z: f32, dir: f32) -> Vec3 {
        let (x0, x1) = (self.keys[0].x, self.keys[self.keys.len() - 1].x);
        let (start, end) = if dir > 0.0 { (x0, x1) } else { (x1, x0) };
        let n = ((start - end).abs() / 0.004) as usize;
        for k in 0..=n {
            let x = start + (end - start) * k as f32 / n as f32;
            let s = self.at(x);
            if y >= s.yb && y <= s.ytop + s.crown && self.side_pt(x, y, 1.0).z >= z.abs() {
                return Vec3::new(x, y, z);
            }
        }
        Vec3::new(start, y, z)
    }
}

/// Thin painted line along surface points `pts`, lifted a little along `out`.
fn line(b: &mut MeshBuilder, pts: &[Vec3], out: Vec3, w: f32) {
    line_lifted(b, pts, out, w, 0.004);
}

/// [`line`] lifted by `lift` (over coarse curved surfaces, where the chords dip in).
fn line_lifted(b: &mut MeshBuilder, pts: &[Vec3], out: Vec3, w: f32, lift: f32) {
    let out = out.normalize();
    for p in pts.windows(2) {
        let d = (p[1] - p[0]).normalize_or_zero();
        let s = d.cross(out).normalize_or_zero() * (0.5 * w);
        let o = out * lift;
        b.quad(
            p[0] + o - s,
            p[1] + o - s,
            p[1] + o + s,
            p[0] + o + s,
            Some(p[0] - out),
        );
    }
}

/// Flat polygon (convex) lifted along `out`, fanned from its centroid.
fn patch(b: &mut MeshBuilder, pts: &[Vec3], out: Vec3, lift: f32) {
    let o = out.normalize() * lift;
    let c = pts.iter().copied().sum::<Vec3>() / pts.len() as f32 + o;
    for i in 0..pts.len() {
        let j = (i + 1) % pts.len();
        b.tri(c, pts[i] + o, pts[j] + o, Some(c - out));
    }
}

/// Fan of surface points `pts` round the point `c` (already on or above the surface), each
/// point lifted by `lift` along `out` (curved glass that follows a curved body).
fn surface_fan(b: &mut MeshBuilder, pts: &[Vec3], c: Vec3, out: Vec3, lift: f32) {
    let o = out.normalize() * lift;
    for i in 0..pts.len() {
        let j = (i + 1) % pts.len();
        b.tri(c, pts[i] + o, pts[j] + o, Some(c - out));
    }
}

/// Round lamp of `segs` sides: chrome rim (open at the back) and a lens disc, facing `dir`.
fn lamp(b: &mut MeshBuilder, c: Vec3, dir: Vec3, r: f32, lens: [f32; 4], rim: bool, segs: usize) {
    lamp_rimmed(b, c, dir, r, lens, if rim { 1.18 } else { 0.0 }, segs);
}

/// [`lamp`] with the bright rim's outer radius `rim_k` times the lens radius (0: no rim).
fn lamp_rimmed(
    b: &mut MeshBuilder,
    c: Vec3,
    dir: Vec3,
    r: f32,
    lens: [f32; 4],
    rim_k: f32,
    segs: usize,
) {
    let rim = rim_k > 0.0;
    let dir = dir.normalize();
    let helper = if dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = dir.cross(helper).normalize();
    let v = dir.cross(u).normalize();
    let pt = |k: usize, rr: f32, d: f32| {
        let t = (k as f32 + 0.5) / segs as f32 * std::f32::consts::TAU;
        c + (u * t.cos() + v * t.sin()) * rr + dir * d
    };
    let rr = if rim { r * rim_k } else { r };
    if rim {
        b.colour = CHROME;
        for k in 0..segs {
            let j = (k + 1) % segs;
            b.quad(
                pt(k, rr, -0.05),
                pt(j, rr, -0.05),
                pt(j, rr, 0.03),
                pt(k, rr, 0.03),
                Some(c - dir * 0.01),
            );
            b.quad(
                pt(k, rr, 0.03),
                pt(j, rr, 0.03),
                pt(j, r, 0.035),
                pt(k, r, 0.035),
                Some(c - dir * 0.2),
            );
        }
    }
    b.colour = lens;
    let tip = c + dir * if rim { 0.045 } else { 0.012 };
    let d = if rim { 0.035 } else { 0.0 };
    for k in 0..segs {
        let j = (k + 1) % segs;
        b.tri(tip, pt(k, r, d), pt(j, r, d), Some(c - dir));
    }
}

/// Wheel at `c` (axle along Z), outer face towards `side` (+1 right): tyre tread, outer
/// sidewall, painted disc, hub cap (radius `hub_k` of the disc's, `hub_h` proud); the inner
/// face is one dark disc; `segs` sides.
fn wheel(
    b: &mut MeshBuilder,
    c: Vec3,
    side: f32,
    r: f32,
    width: f32,
    r_rim: f32,
    rim: [f32; 4],
    (hub_k, hub_h): (f32, f32),
    segs: usize,
) {
    let hw = width * 0.5;
    let ring = |rr: f32, z: f32| -> Vec<Vec3> {
        (0..segs)
            .map(|k| {
                let a = (k as f32 + 0.5) / segs as f32 * std::f32::consts::TAU;
                c + Vec3::new(rr * a.cos(), rr * a.sin(), z)
            })
            .collect()
    };
    let (o_out, o_in) = (ring(r, side * hw), ring(r, -side * hw));
    let rim_r = ring(r_rim, side * (hw - 0.012));
    let axis_out = c + Vec3::Z * side * 2.0;
    let axis_in = c - Vec3::Z * side * 2.0;
    b.colour = TYRE;
    for k in 0..segs {
        let j = (k + 1) % segs;
        b.quad(o_out[k], o_out[j], o_in[j], o_in[k], Some(c));
        b.quad(o_out[k], o_out[j], rim_r[j], rim_r[k], Some(axis_in));
        b.tri(c - Vec3::Z * side * hw, o_in[k], o_in[j], Some(axis_out));
    }
    // Painted disc and a hub cap.
    let face = c + Vec3::Z * side * (hw - 0.012);
    b.colour = rim;
    for k in 0..segs {
        let j = (k + 1) % segs;
        b.tri(face, rim_r[k], rim_r[j], Some(axis_in));
    }
    b.colour = CHROME;
    let hub = ring(r_rim * hub_k, side * (hw - 0.008));
    let apex = c + Vec3::Z * side * (hw + hub_h);
    for k in 0..segs {
        let j = (k + 1) % segs;
        b.tri(apex, hub[k], hub[j], Some(axis_in));
    }
}

/// Lugs round an off-road (mud and snow) tyre: flat-topped blocks with V notches between
/// them, so the tyre reads chunky and its turning shows.
const LUGS: usize = 7;

/// An off-road tyre on a plain steel wheel at the origin (axle along Z, outer face
/// towards `side`): square shoulders, `LUGS` flat-topped blocks with their corners on `r`
/// (one straight up) and V notches between them cut to `r - 0.026`, a tall flat sidewall
/// down to the recessed disc of radius `r_rim`. The inner face is left open to the dark well.
/// About 11 triangles a lug.
fn block_tyre(
    b: &mut MeshBuilder,
    side: f32,
    r: f32,
    width: f32,
    r_rim: f32,
    rim: [f32; 4],
) {
    use std::f32::consts::TAU;
    let hw = width * 0.5;
    let pitch = TAU / LUGS as f32;
    // Per lug: the block's leading and trailing top corners, then the notch's root.
    let outline: Vec<(f32, f32)> = (0..LUGS)
        .flat_map(|k| {
            let a = std::f32::consts::FRAC_PI_2 + k as f32 * pitch;
            [
                (a, r),
                (a + 0.70 * pitch, r),
                (a + 0.85 * pitch, r - 0.026),
            ]
        })
        .collect();
    let at = |(a, rr): (f32, f32), z: f32| Vec3::new(rr * a.cos(), rr * a.sin(), z);
    let o_out: Vec<Vec3> = outline.iter().map(|&p| at(p, side * hw)).collect();
    let o_in: Vec<Vec3> = outline.iter().map(|&p| at(p, -side * hw)).collect();
    // The disc's corners under the middle of each block.
    let disc: Vec<Vec3> = (0..LUGS)
        .map(|k| {
            let a = std::f32::consts::FRAC_PI_2 + (k as f32 + 0.35) * pitch;
            at((a, r_rim), side * (hw - 0.014))
        })
        .collect();
    let (c, m) = (Vec3::ZERO, outline.len());
    let axis_in = c - Vec3::Z * side * 2.0;
    b.colour = TYRE;
    for i in 0..m {
        let j = (i + 1) % m;
        b.quad(o_out[i], o_out[j], o_in[j], o_in[i], Some(c));
    }
    // The outer sidewall: from each disc corner, a fan over its lug's outline, then a
    // triangle to the next disc corner.
    for k in 0..LUGS {
        let (d0, d1) = (disc[k], disc[(k + 1) % LUGS]);
        let o = |n: usize| o_out[(3 * k + n) % m];
        b.tri(d0, o(0), o(1), Some(axis_in));
        b.tri(d0, o(1), o(2), Some(axis_in));
        b.tri(d0, o(2), d1, Some(axis_in));
        b.tri(d1, o(2), o(3), Some(axis_in));
    }
    // The steel disc in its recess, dished out a little to its centre.
    b.colour = rim;
    let face = c + Vec3::Z * side * (hw - 0.007);
    for k in 0..LUGS {
        b.tri(face, disc[k], disc[(k + 1) % LUGS], Some(axis_in));
    }
}

/// Bumper bar: a square-section polyline.
fn bumper(b: &mut MeshBuilder, pts: &[Vec3], h: f32, colour: [f32; 4]) {
    b.colour = colour;
    for p in pts.windows(2) {
        b.prism(p[0], p[1], h);
    }
}

/// Dark box filling a wheel arch so the body never shows its inside.
fn wheel_well(b: &mut MeshBuilder, x: f32, ra: f32, y0: f32, y1: f32, hz: f32) {
    b.colour = DARK;
    b.cuboid(
        Vec3::new(x, 0.5 * (y0 + y1), 0.0),
        Vec3::new(ra * 0.95, 0.5 * (y1 - y0), hz),
        Quat::IDENTITY,
    );
}

fn in_any(x: f32, zones: &[(f32, f32)]) -> bool {
    zones.iter().any(|&(a, b)| x <= a.max(b) && x >= a.min(b))
}

/// Smooth (area-weighted, welded by position) normals over the triangles in `range` of `b`:
/// each corner takes the mean of the faces round it that are within `crease_deg` of its
/// own face, so real creases stay sharp and the rest shades as one soft surface.
pub(crate) fn smooth_normals(b: &mut MeshBuilder, range: std::ops::Range<usize>, crease_deg: f32) {
    smooth_normals_grouped(b, range, crease_deg, &|_| Some(0));
}

/// A lofted shell's panels (`Body::loft`, the builder's corners `range`) shaded as smooth
/// surfaces, creases over `crease_deg` kept, clean round the wheel arches (at the axles
/// `xs`, radius `ra`). Over each arch the flank below the widest point is short and leans
/// in to the lip, more steeply the nearer the arch's top: sharing normals with it would
/// carry that lean up the panel above as a dark smudge. So the faces over the arches lend
/// their normals to none; the flank there takes the panel's own normal from its top edge
/// down, so that the panel runs on unbroken to the lip, and the lip under it keeps its
/// flat faces.
fn smooth_panels(
    b: &mut MeshBuilder,
    body: &Body,
    range: std::ops::Range<usize>,
    crease_deg: f32,
    xs: [f32; 2],
    ra: f32,
) {
    let (n0, n1) = (range.start, range.end);
    let split = |q: Vec3| {
        let mut p = ring(&body.at(q.x))[2];
        p.z = p.z.copysign(q.z);
        p
    };
    let over_arch = |p: [Vec3; 3]| {
        p.iter().all(|q| {
            xs.iter().any(|&xa| (q.x - xa).abs() <= ra + 1e-3) && q.y <= split(*q).y + 1e-3
        })
    };
    smooth_normals_grouped(b, n0..n1, crease_deg, &|p| {
        (!over_arch(p)).then_some(0)
    });
    let tri = |b: &MeshBuilder, t: usize| [b.pos[t], b.pos[t + 1], b.pos[t + 2]].map(Vec3::from);
    let panel: Vec<(Vec3, Vec3)> = (n0..n1)
        .step_by(3)
        .filter(|&t| !over_arch(tri(b, t)))
        .flat_map(|t| (t..t + 3).map(|i| (Vec3::from(b.pos[i]), Vec3::from(b.nor[i]))))
        .collect();
    for t in (n0..n1).step_by(3) {
        let p = tri(b, t);
        // (No corner on the widest line: a face of the lip itself.)
        if !over_arch(p) || !p.iter().any(|q| q.distance(split(*q)) < 1e-3) {
            continue;
        }
        for (k, q) in p.iter().enumerate() {
            let top = split(*q);
            let n: Vec3 = panel
                .iter()
                .filter(|(at, _)| at.distance(top) < 1e-3)
                .map(|(_, n)| *n)
                .sum();
            if let Some(n) = n.try_normalize() {
                b.nor[t + k] = n.into();
            }
        }
    }
}

/// [`smooth_normals`] with the triangles sorted into groups by their corners: a corner
/// takes only faces of its own group, and a triangle with no group (`None`) keeps its
/// flat normal and lends it to none (a lip under a panel that must shade clean to its
/// edge).
fn smooth_normals_grouped(
    b: &mut MeshBuilder,
    range: std::ops::Range<usize>,
    crease_deg: f32,
    group: &dyn Fn([Vec3; 3]) -> Option<u8>,
) {
    use std::collections::HashMap;
    let key = |p: [f32; 3]| {
        (
            (p[0] * 2e3).round() as i32,
            (p[1] * 2e3).round() as i32,
            (p[2] * 2e3).round() as i32,
        )
    };
    let tris: Vec<usize> = range.step_by(3).collect();
    let face: Vec<Vec3> = tris
        .iter()
        .map(|&t| {
            let [a, bb, c] = [b.pos[t], b.pos[t + 1], b.pos[t + 2]].map(Vec3::from);
            let n = (bb - a).cross(c - a);
            // Area-weighted, oriented as stored.
            if n.dot(Vec3::from(b.nor[t])) < 0.0 {
                -n
            } else {
                n
            }
        })
        .collect();
    let groups: Vec<Option<u8>> = tris
        .iter()
        .map(|&t| group([b.pos[t], b.pos[t + 1], b.pos[t + 2]].map(Vec3::from)))
        .collect();
    let mut at: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
    for (f, &t) in tris.iter().enumerate() {
        if groups[f].is_none() {
            continue;
        }
        for k in 0..3 {
            at.entry(key(b.pos[t + k])).or_default().push(f);
        }
    }
    let cos_max = crease_deg.to_radians().cos();
    for (f, &t) in tris.iter().enumerate() {
        if groups[f].is_none() {
            continue;
        }
        let own = face[f].normalize_or_zero();
        for k in 0..3 {
            let mut n = Vec3::ZERO;
            for &g in &at[&key(b.pos[t + k])] {
                if groups[g] == groups[f] && face[g].normalize_or_zero().dot(own) >= cos_max {
                    n += face[g];
                }
            }
            if let Some(n) = n.try_normalize() {
                b.nor[t + k] = n.into();
            }
        }
    }
}

/// A short rounded chrome overrider standing up from `base`, `h` tall: a smooth-shaded
/// six-sided post.
fn overrider(b: &mut MeshBuilder, base: Vec3, h: f32) {
    b.colour = CHROME;
    let n0 = b.pos.len();
    let r = 0.016;
    let ring = |y: f32, k: usize| {
        let t = k as f32 / 6.0 * std::f32::consts::TAU;
        base + Vec3::new(r * t.cos(), y, r * t.sin())
    };
    let top = base + Vec3::Y * (h + 0.4 * r);
    for k in 0..6 {
        let j = (k + 1) % 6;
        b.quad(ring(0.0, k), ring(0.0, j), ring(h, j), ring(h, k), Some(base + Vec3::Y * 0.5 * h));
        b.tri(top, ring(h, k), ring(h, j), Some(base));
    }
    let n1 = b.pos.len();
    smooth_normals(b, n0..n1, 70.0);
}

// ---- Small rear-engined city car ---------------------------------------------------------
//
// The city car is fitted to a set of orthographic drawings (side, plan, front and rear at
// one scale), digitised to metres in the local frame with the wheel centres as datum. The
// tables below are the curves read off them: each a list of (x, value) knots from the tail
// to the nose, joined by monotone cubics (`piera_curve`).

/// Top profile on the centre line: nose face, front lid, screen, roof, rear window, engine
/// lid, tail (heights above the ground).
const PIERA_YT: &[(f32, f32)] = &[
    (-1.425, 0.45), (-1.4, 0.502), (-1.375, 0.553), (-1.345, 0.615), (-1.31, 0.644),
    (-1.27, 0.688), (-1.2, 0.766), (-1.12, 0.854), (-1.05, 0.932), (-0.95, 1.051),
    (-0.85, 1.16), (-0.8, 1.215), (-0.7, 1.255), (-0.6, 1.282), (-0.45, 1.303),
    (-0.3, 1.311), (-0.15, 1.318), (0.0, 1.318), (0.15, 1.31), (0.25, 1.301), (0.35, 1.285),
    (0.4, 1.258), (0.46, 1.215), (0.55, 1.12), (0.65, 1.015), (0.745, 0.915), (0.76, 0.905),
    (0.85, 0.884), (0.95, 0.869), (1.05, 0.853), (1.15, 0.826), (1.2, 0.807), (1.25, 0.782),
    (1.3, 0.74), (1.32, 0.722), (1.34, 0.7), (1.36, 0.66), (1.38, 0.58), (1.395, 0.5),
    (1.405, 0.44), (1.412, 0.39),
];
/// Plan: half width at the widest height.
const PIERA_HW: &[(f32, f32)] = &[
    (-1.425, 0.27), (-1.415, 0.335), (-1.4, 0.385), (-1.375, 0.435), (-1.34, 0.485),
    (-1.3, 0.525), (-1.25, 0.56), (-1.2, 0.59), (-1.15, 0.615), (-1.1, 0.635),
    (-1.05, 0.649), (-0.9, 0.654), (-0.6, 0.657), (-0.3, 0.662), (0.0, 0.662), (0.3, 0.658),
    (0.6, 0.652), (0.9, 0.653), (1.1, 0.645), (1.2, 0.635), (1.25, 0.6), (1.31, 0.54),
    (1.35, 0.51), (1.385, 0.47), (1.4, 0.4), (1.412, 0.3),
];
/// Lower edge of the body side (sills, the valances under the nose and the tail).
const PIERA_YF: &[(f32, f32)] = &[
    (-1.425, 0.3), (-1.4, 0.28), (-1.35, 0.246), (-1.25, 0.206), (-1.1, 0.194),
    (-0.55, 0.187), (0.7, 0.187), (0.75, 0.2), (1.24, 0.235), (1.33, 0.25), (1.38, 0.262),
    (1.412, 0.3),
];
/// Height of the widest point.
const PIERA_YW: &[(f32, f32)] = &[
    (-1.425, 0.38), (-1.38, 0.42), (-1.3, 0.5), (-1.15, 0.6), (0.0, 0.6), (0.3, 0.56),
    (1.15, 0.5), (1.3, 0.46), (1.38, 0.4), (1.412, 0.34),
];
/// Height of the window sill (cabin) or of the wing crest (nose, tail).
const PIERA_YB: &[(f32, f32)] = &[
    (-1.425, 0.42), (-1.4, 0.46), (-1.345, 0.56), (-1.31, 0.6), (-1.25, 0.66),
    (-1.2, 0.715), (-1.15, 0.765), (-1.1, 0.8), (-1.05, 0.83), (-0.95, 0.85), (0.6, 0.85),
    (0.75, 0.845), (1.0, 0.8), (1.2, 0.75), (1.3, 0.7), (1.34, 0.655), (1.36, 0.61),
    (1.38, 0.53), (1.395, 0.46), (1.405, 0.41), (1.412, 0.36),
];
/// Half width at the window sill / wing crest.
const PIERA_HB: &[(f32, f32)] = &[
    (-1.425, 0.24), (-1.415, 0.305), (-1.4, 0.35), (-1.375, 0.395), (-1.34, 0.44),
    (-1.3, 0.475), (-1.25, 0.51), (-1.2, 0.54), (-1.1, 0.565), (-0.95, 0.574), (0.0, 0.578),
    (0.75, 0.574), (1.0, 0.56), (1.2, 0.53), (1.25, 0.51), (1.31, 0.48), (1.35, 0.46),
    (1.385, 0.42), (1.4, 0.35), (1.412, 0.25),
];
/// Height of the side glass above the sill (0 ahead of the screen and behind the cabin).
const PIERA_G: &[(f32, f32)] = &[
    (-1.425, 0.0), (-1.06, 0.0), (-1.02, 0.045), (-0.95, 0.12), (-0.85, 0.21), (-0.8, 0.25),
    (-0.75, 0.275), (-0.65, 0.31), (-0.5, 0.335), (-0.3, 0.345), (0.36, 0.345),
    (0.46, 0.325), (0.55, 0.235), (0.65, 0.125), (0.745, 0.015), (0.76, 0.0), (1.412, 0.0),
];
/// Half width at the roof edge (top of the side glass).
const PIERA_HE: &[(f32, f32)] = &[
    (-1.425, 0.57), (-1.06, 0.57), (-1.02, 0.555), (-0.95, 0.54), (-0.8, 0.513),
    (-0.65, 0.509), (-0.3, 0.511), (0.36, 0.511), (0.46, 0.52), (0.55, 0.535),
    (0.65, 0.555), (0.745, 0.575), (1.412, 0.575),
];
/// Exponent of the superellipse rounding the top (roof, lids) into the sides.
const PIERA_N: &[(f32, f32)] = &[
    (-1.425, 3.5), (-1.25, 3.5), (-1.0, 3.2), (-0.75, 3.0), (0.45, 3.0), (0.75, 2.5),
    (1.0, 2.3), (1.3, 2.6), (1.412, 3.0),
];
/// The underside between the wheels on the centre line (the lowest point of the car).
const PIERA_BELLY: &[(f32, f32)] = &[
    (-0.3, 0.187),
    (-0.2, 0.15),
    (-0.1, 0.15),
    (0.1, 0.165),
    (0.34, 0.187),
];
/// The loft's stations, nose to tail: close together where the shape turns (the ends, the
/// wheel arches), the screen and roof-panel edges among them.
const PIERA_STATIONS: [f32; 37] = [
    1.412, 1.38, 1.355, 1.32, 1.275, 1.254, 1.1714, 1.0502, 0.9198, 0.7986, 0.745, 0.695,
    0.48, 0.41, 0.34, 0.2, 0.03, -0.14, -0.3, -0.42, -0.575, -0.596, -0.675, -0.745, -0.805,
    -0.9, -0.985, -1.05, -1.115, -1.135, -1.19, -1.25, -1.31, -1.345, -1.385, -1.41, -1.425,
];

/// Monotone cubic (Fritsch-Carlson) through `knots` (x ascending), held at the ends.
fn piera_curve(knots: &[(f32, f32)], x: f32) -> f32 {
    let n = knots.len();
    let x = x.clamp(knots[0].0, knots[n - 1].0);
    let i = knots.partition_point(|k| k.0 < x).clamp(1, n - 1) - 1;
    let h = |j: usize| knots[j + 1].0 - knots[j].0;
    let d = |j: usize| (knots[j + 1].1 - knots[j].1) / h(j);
    let m = |j: usize| {
        if j == 0 {
            d(0)
        } else if j == n - 1 {
            d(n - 2)
        } else {
            let (d0, d1) = (d(j - 1), d(j));
            if d0 * d1 <= 0.0 {
                0.0
            } else {
                let (w1, w2) = (2.0 * h(j) + h(j - 1), h(j) + 2.0 * h(j - 1));
                (w1 + w2) / (w1 / d0 + w2 / d1)
            }
        }
    };
    let t = (x - knots[i].0) / h(i);
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * knots[i].1
        + (t3 - 2.0 * t2 + t) * h(i) * m(i)
        + (-2.0 * t3 + 3.0 * t2) * knots[i + 1].1
        + (t3 - t2) * h(i) * m(i + 1)
}

/// One section of the city car at `x` (see the tables): floor edge height `yf`; the widest
/// point `hw` at `yw`; the window sill or wing crest `hb` at `yb`; the roof edge `he` at
/// `ye` (the same point as the sill where there is no cabin); the top on the centre line
/// `yt`; the top's rounding exponent `n`.
#[derive(Clone, Copy, Debug)]
struct PieraSec {
    yf: f32,
    hw: f32,
    yw: f32,
    yb: f32,
    hb: f32,
    ye: f32,
    he: f32,
    yt: f32,
    n: f32,
}

/// Points per side of a section, bottom to top: the floor edge, one round the sill, the
/// widest point, two up the shoulder, the window sill, the roof edge, three round the roof
/// corner. A ring is the floor centre, the right side up, the crown, the left side down.
const PIERA_SIDE: usize = 10;
const PIERA_RING: usize = 2 * PIERA_SIDE + 2;
const PIERA_CROWN: usize = PIERA_SIDE + 1;
/// Ring indices (right side) of the floor edge, the widest point, the roof edge.
const PIERA_F: usize = 1;
const PIERA_W: usize = 3;
const PIERA_E: usize = 7;

/// Band of a ring segment (from point i to i + 1), the same on both sides: 0 the floor,
/// 1 and 2 the lower body, 3..=5 the shoulder, 6 the side glass / pillars, 7 the roof rail
/// (screen pillar), 8 the roof's corner, 9 and 10 the top.
fn piera_band(i: usize) -> usize {
    if i <= PIERA_SIDE {
        i
    } else {
        2 * PIERA_SIDE + 1 - i
    }
}

/// The city car's body: the tables as a surface, and the two wheel arches (axle x, radius,
/// centre height).
struct PieraBody {
    arches: [(f32, f32, f32); 2],
}

impl PieraBody {
    fn nose(&self) -> f32 {
        PIERA_YT[PIERA_YT.len() - 1].0
    }

    fn tail(&self) -> f32 {
        PIERA_YT[0].0
    }

    fn at(&self, x: f32) -> PieraSec {
        let c = |k: &[(f32, f32)]| piera_curve(k, x);
        let (yb, hb) = (c(PIERA_YB), c(PIERA_HB));
        let g = c(PIERA_G).max(0.0);
        // The roof edge leaves the sill line smoothly where the glass starts.
        let k = (g / 0.05).min(1.0);
        let k = k * k * (3.0 - 2.0 * k);
        PieraSec {
            yf: c(PIERA_YF),
            hw: c(PIERA_HW),
            yw: c(PIERA_YW),
            yb,
            hb,
            ye: yb + g,
            he: hb + (c(PIERA_HE) - hb) * k,
            yt: c(PIERA_YT),
            n: c(PIERA_N),
        }
    }

    /// Height of the arch opening at `x` (0 outside the arches).
    fn arch_y(&self, x: f32) -> f32 {
        let mut y: f32 = 0.0;
        for &(xc, ra, rw) in &self.arches {
            let dx = x - xc;
            if dx.abs() < ra - 1e-4 {
                y = y.max(rw + (ra * ra - dx * dx).sqrt());
            }
        }
        y
    }

    /// The ring at `x`, the lower points lifted to the arch line over the wheels.
    fn ring(&self, x: f32) -> [Vec3; PIERA_RING] {
        self.ring_at(x, true)
    }

    /// Outward normals of the surface at the ring's points at `x`, from the tables rather
    /// than from the facets (so the metal shades as one taut skin whatever the mesh): the
    /// section's tangent crossed with the lengthwise one, the arch cuts ignored. The flank
    /// between the sill and the widest point is flat and gets its own normal at both ends.
    fn normals(&self, x: f32) -> [Vec3; PIERA_RING] {
        let e = 0.01;
        let r = self.ring_at(x, false);
        let ra = self.ring_at((x + e).min(self.nose()), false);
        let rb = self.ring_at((x - e).max(self.tail()), false);
        let mut n = [Vec3::Y; PIERA_RING];
        for i in 0..PIERA_RING {
            let mut t = r[(i + 1) % PIERA_RING] - r[(i + PIERA_RING - 1) % PIERA_RING];
            let flank = if i == PIERA_W - 1 || i == PIERA_W {
                r[PIERA_W] - r[PIERA_W - 1]
            } else if i == PIERA_RING - PIERA_W || i == PIERA_RING - PIERA_W + 1 {
                r[PIERA_RING - PIERA_W + 1] - r[PIERA_RING - PIERA_W]
            } else {
                Vec3::ZERO
            };
            if flank.length() > 1e-4 {
                t = flank;
            }
            if let Some(v) = (ra[i] - rb[i]).cross(t).try_normalize() {
                n[i] = v;
            }
        }
        n
    }

    /// The ring at `x`; `lift` raises the lower points to the arch line over the wheels.
    fn ring_at(&self, x: f32, lift: bool) -> [Vec3; PIERA_RING] {
        let s = self.at(x);
        let mut side = [(0.0f32, 0.0f32); PIERA_SIDE];
        // The sill turned under below bumper height, then dead upright to the widest
        // point: a flat flank.
        side[0] = (s.hw - 0.05, s.yf);
        side[1] = (s.hw, (s.yf + 0.03).max(0.30).min(s.yw - 0.02));
        side[2] = (s.hw, s.yw);
        // The shoulder: a tight turn at the widest point, then leaning in nearly straight
        // to the sill.
        let yc = s.yw + 0.2 * (s.yb - s.yw);
        for (k, t) in [0.45f32, 0.75].into_iter().enumerate() {
            side[3 + k] = (
                s.hw - (s.hw - s.hb) * t * t,
                s.yw * (1.0 - t) * (1.0 - t) + 2.0 * t * (1.0 - t) * yc + t * t * s.yb,
            );
        }
        side[5] = (s.hb, s.yb);
        side[6] = (s.he, s.ye);
        for (k, f) in [0.93f32, 0.80, 0.45].into_iter().enumerate() {
            side[7 + k] = (
                s.he * f,
                s.ye + (s.yt - s.ye) * (1.0 - f.powf(s.n)).powf(1.0 / s.n),
            );
        }
        let ya = if lift { self.arch_y(x) } else { 0.0 };
        let mut r = [Vec3::ZERO; PIERA_RING];
        for (k, &(z, y)) in side.iter().enumerate() {
            let y = if k < PIERA_W { y.max(ya) } else { y };
            r[1 + k] = Vec3::new(x, y, z);
            r[PIERA_RING - 1 - k] = Vec3::new(x, y, -z);
        }
        let belly = (PIERA_BELLY[0].0..PIERA_BELLY[PIERA_BELLY.len() - 1].0).contains(&x);
        let floor = if belly {
            piera_curve(PIERA_BELLY, x)
        } else {
            r[PIERA_F].y
        };
        r[0] = Vec3::new(x, floor.min(r[PIERA_F].y), 0.0);
        r[PIERA_CROWN] = Vec3::new(x, s.yt, 0.0);
        r
    }

    /// A point on the right (+1) or left (-1) side at height `y` (sill to roof corner).
    fn side_pt(&self, x: f32, y: f32, side: f32) -> Vec3 {
        let r = self.ring(x);
        for i in PIERA_F..PIERA_SIDE {
            let (a, b) = (r[i], r[i + 1]);
            if y >= a.y && y <= b.y && b.y - a.y > 1e-5 {
                let t = (y - a.y) / (b.y - a.y);
                return Vec3::new(x, y, (a.z + (b.z - a.z) * t) * side);
            }
        }
        let z = if y < r[PIERA_F].y {
            r[PIERA_F].z
        } else {
            r[PIERA_SIDE].z
        };
        Vec3::new(x, y, z * side)
    }

    /// A point on the top at lateral `z` (between the roof edges).
    fn top_pt(&self, x: f32, z: f32) -> Vec3 {
        let r = self.ring(x);
        let az = z.abs();
        for i in (PIERA_E..PIERA_CROWN).rev() {
            let (a, b) = (r[i + 1], r[i]);
            if az >= a.z && az <= b.z && b.z - a.z > 1e-5 {
                let t = (az - a.z) / (b.z - a.z);
                return Vec3::new(x, a.y + (b.y - a.y) * t, z);
            }
        }
        Vec3::new(x, r[PIERA_E].y, z)
    }

    /// Whether (y, |z|) lies inside the section at `x`.
    fn inside(&self, x: f32, y: f32, z: f32) -> bool {
        let r = self.ring(x);
        let p = Vec2::new(z.abs(), y);
        let mut inside = false;
        for i in 0..=PIERA_CROWN {
            let (a, b) = (r[i], r[(i + 1) % (PIERA_CROWN + 1)]);
            let (a, b) = (Vec2::new(a.z, a.y), Vec2::new(b.z, b.y));
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
                inside = !inside;
            }
        }
        inside
    }

    /// The first point on the body at (y, z) coming from the front (`dir` 1) or the back.
    fn end_pt(&self, y: f32, z: f32, dir: f32) -> Vec3 {
        let x0 = if dir > 0.0 { self.nose() } else { self.tail() };
        let mut x = x0;
        while x.abs() > 0.3 {
            if self.inside(x, y, z) {
                return Vec3::new(x, y, z);
            }
            x -= dir * 0.002;
        }
        Vec3::new(x0, y, z)
    }

    /// Outward normal of the surface near a point at the front or back (finite differences
    /// on `end_pt`).
    fn end_normal(&self, y: f32, z: f32, dir: f32) -> Vec3 {
        let e = 0.03;
        let py = self.end_pt(y + e, z, dir) - self.end_pt(y - e, z, dir);
        let pz = self.end_pt(y, z + e, dir) - self.end_pt(y, z - e, dir);
        let n = py.cross(pz).normalize_or_zero();
        if n.x * dir < 0.0 {
            -n
        } else {
            n
        }
    }
}

/// The city car's shell as a surface for her cloth roof (`cloth_roof`): points on the outside
/// of the roof in the model's frame. Nothing here draws.
pub struct PieraShell(PieraBody);

impl PieraShell {
    pub fn new() -> PieraShell {
        PieraShell(piera_body())
    }

    /// A point on the top at lateral `z`.
    pub fn top(&self, x: f32, z: f32) -> Vec3 {
        self.0.top_pt(x, z)
    }

    /// The roof's points at `x` from the right roof edge over the crown to the left one.
    pub fn roof(&self, x: f32) -> Vec<Vec3> {
        let r = self.0.ring(x);
        r[PIERA_E..=PIERA_RING - PIERA_E].to_vec()
    }
}

// ---- The driven city car's fabric roof, a part of its own: it opens ---------------------

/// The roof opening under the fabric: its front and rear edges (stations along X). Across,
/// it runs between the roof's corners (`piera`'s top bands).
pub const PIERA_ROOF_OPENING: (f32, f32) = (0.34, -0.42);

/// Ring indices of the opening's right and left edges.
const PIERA_ROOF_EDGES: (usize, usize) = (PIERA_CROWN - 2, PIERA_CROWN + 2);

/// The driven city car as built in code, for the tests alone: the game draws her
/// (`cars::piera`) from her model file, with the cloth of `piera_fabric_closed` and
/// `piera_fabric`. It goes with the other builders and their hashes (stage 4 of the cars from
/// files), and with it `cut_piera_windows` and what only that asks for.
///
/// Her fabric roof is taken out of the body as a part of its own:
/// (the car without it, the closed fabric: the panel over the opening and the low roll at
/// its rear edge). The two together are `build_driven`'s body, triangle for triangle.
#[cfg(test)]
pub fn build_driven_piera(colour: usize) -> (VehicleMesh, MeshBuilder) {
    let mut vm = build_driven(VehicleKind::Piera, colour);
    let (mut shell, mut fabric) = (MeshBuilder::new(), MeshBuilder::new());
    let roll = shade(FABRIC, 0.8);
    let (front, rear) = PIERA_ROOF_OPENING;
    let b = &vm.body;
    for t in (0..b.pos.len()).step_by(3) {
        let cloth = (t..t + 3).all(|v| {
            let p = b.pos[v];
            (b.col[v] == FABRIC || b.col[v] == roll)
                && p[1] > 1.15
                && p[0] < front + 0.01
                && p[0] > rear - 0.05
                && p[2].abs() < 0.43
        });
        let to = if cloth { &mut fabric } else { &mut shell };
        to.pos.extend_from_slice(&b.pos[t..t + 3]);
        to.nor.extend_from_slice(&b.nor[t..t + 3]);
        to.col.extend_from_slice(&b.col[t..t + 3]);
    }
    shell.colour = b.colour;
    // The windows open into the cabin: no paint behind the side and rear glass, and the
    // glass clear (the screen's too).
    cut_piera_windows(&mut shell, PALETTE[colour % PALETTE.len()].1);
    vm.body = shell;
    for c in &mut vm.glass.col {
        *c = PIERA_CLEAR_GLASS;
    }
    vm.tint = PIERA_GLASS_TINT;
    (vm, fabric)
}

/// Where the fabric's front edge is (a station along X) with the roof `open` (0 closed,
/// 1 folded right back).
pub fn piera_fabric_front(open: f32) -> f32 {
    let (front, rear) = PIERA_ROOF_OPENING;
    front + (rear - front) * open.clamp(0.0, 1.0)
}

/// The stations of a strip of the roof from `front` back to the opening's rear edge: the
/// body's own between the two.
pub fn piera_roof_stations(front: f32) -> Vec<f32> {
    let rear = PIERA_ROOF_OPENING.1;
    let mut xs = vec![front.max(rear)];
    xs.extend(PIERA_STATIONS.iter().copied().filter(|&x| x < front - 1e-3 && x > rear + 1e-3));
    if front > rear + 1e-3 {
        xs.push(rear);
    }
    xs
}

/// The closed fabric roof: the panel over the opening, on the roof's surface with its normals,
/// and the low roll at its rear edge. (To the bit what `piera` draws there with a fabric roof:
/// each strip from the edges in to the crown, right and left in turn, and each quad split along
/// its shorter diagonal, as it does. The test
/// `piera_roof_open_and_closed_differ_only_at_the_roof` holds the two together.)
pub fn piera_fabric_closed() -> MeshBuilder {
    let body = piera_body();
    let mut b = MeshBuilder::new();
    let (front, rear) = PIERA_ROOF_OPENING;
    let (lo, hi) = PIERA_ROOF_EDGES;
    b.colour = FABRIC;
    for w in piera_roof_stations(front).windows(2) {
        let (r0, r1) = (body.ring(w[0]), body.ring(w[1]));
        let (g0, g1) = (body.normals(w[0]), body.normals(w[1]));
        for i in (lo..PIERA_CROWN).flat_map(|i| [i, lo + hi - 1 - i]) {
            let j = i + 1;
            let mid = 0.25 * (r0[i] + r0[j] + r1[i] + r1[j]);
            let inside = Some(mid - Vec3::Y * 0.1);
            if r0[i].distance(r1[j]) <= r0[j].distance(r1[i]) {
                b.quad(r0[i], r0[j], r1[j], r1[i], inside);
            } else {
                b.quad(r0[j], r1[j], r1[i], r0[i], inside);
            }
            let corners = [(r0[i], g0[i]), (r0[j], g0[j]), (r1[i], g1[i]), (r1[j], g1[j])];
            for v in b.pos.len() - 6..b.pos.len() {
                let p = Vec3::from(b.pos[v]);
                if let Some(c) = corners.iter().find(|c| c.0 == p) {
                    b.nor[v] = c.1.into();
                }
            }
        }
    }
    let roll: Vec<Vec3> = [-0.41f32, -0.2, 0.0, 0.2, 0.41]
        .iter()
        .map(|&z| body.top_pt(rear - 0.02, z))
        .collect();
    bumper(&mut b, &roll, 0.014, shade(FABRIC, 0.8));
    b
}

/// The fabric roof `open` (above 0, to 1): what is left of the panel lying on the roof's
/// surface from its front edge (a stiff bar across) back to the opening's rear edge, and
/// the cloth already folded, a stack of three folds across the rear edge that grows as the
/// panel shortens. Fully open only the stack is left: thick, dark, as wide as the opening.
pub fn piera_fabric(open: f32) -> MeshBuilder {
    let open = open.clamp(0.0, 1.0);
    let body = piera_body();
    let mut b = MeshBuilder::new();
    let (lo, hi) = PIERA_ROOF_EDGES;
    // The panel: the shell's own surface and normals (as `piera` draws it closed).
    let xs = piera_roof_stations(piera_fabric_front(open));
    b.colour = FABRIC;
    for w in xs.windows(2) {
        let (r0, r1) = (body.ring(w[0]), body.ring(w[1]));
        let (g0, g1) = (body.normals(w[0]), body.normals(w[1]));
        for i in lo..hi {
            let j = i + 1;
            let mid = 0.25 * (r0[i] + r0[j] + r1[j] + r1[i]);
            b.quad(r0[i], r0[j], r1[j], r1[i], Some(mid - Vec3::Y * 0.1));
            let corners = [(r0[i], g0[i]), (r0[j], g0[j]), (r1[i], g1[i]), (r1[j], g1[j])];
            for v in b.pos.len() - 6..b.pos.len() {
                let p = Vec3::from(b.pos[v]);
                if let Some(c) = corners.iter().find(|c| c.0 == p) {
                    b.nor[v] = c.1.into();
                }
            }
        }
    }
    // The bar along its front edge (it grows out of the cloth as the roof is unclipped).
    if xs.len() > 1 {
        let h = 0.011 * (open * 5.0).min(1.0);
        let r = body.ring(xs[0]);
        let pts: Vec<Vec3> = (lo..=hi).map(|i| r[i] + Vec3::Y * 0.4 * h).collect();
        bumper(&mut b, &pts, h, shade(FABRIC, 0.8));
    }
    // The folds: from the closed roof's low roll behind the opening to a stack resting on
    // the rear edge and standing over the opening's last tenth.
    let lerp = |a: f32, c: f32| a + (c - a) * open;
    let (len, height, xc) = (lerp(0.03, 0.135), lerp(0.016, 0.069), lerp(-0.44, -0.398));
    let zs = [-0.409f32, -0.30, -0.15, 0.0, 0.15, 0.30, 0.409];
    let base: Vec<f32> = zs.iter().map(|&z| body.top_pt(PIERA_ROOF_OPENING.1 - 0.02, z).y + 0.001).collect();
    for k in 0..3 {
        let (y0, y1) = (height * k as f32 / 3.0, height * (k + 1) as f32 / 3.0);
        let hl = 0.5 * len * (1.0 - 0.08 * k as f32);
        let x = xc - 0.004 * k as f32;
        // (Each fold a soft pillow: its edges rounded off, a groove between it and the next.)
        let c = 0.36 * (y1 - y0);
        let section = [
            (-hl + c, y0),
            (hl - c, y0),
            (hl, y0 + c),
            (hl, y1 - c),
            (hl - c, y1),
            (-hl + c, y1),
            (-hl, y1 - c),
            (-hl, y0 + c),
        ];
        let at = |n: usize, s: usize| Vec3::new(x + section[s].0, base[n] + section[s].1, zs[n]);
        let core = |n: usize| Vec3::new(x, base[n] + 0.5 * (y0 + y1), zs[n]);
        b.colour = shade(FABRIC, [0.8, 1.0, 0.88][k]);
        for n in 0..zs.len() - 1 {
            let inside = 0.5 * (core(n) + core(n + 1));
            for s in 0..section.len() {
                let t = (s + 1) % section.len();
                b.quad(at(n, s), at(n, t), at(n + 1, t), at(n + 1, s), Some(inside));
            }
        }
        for n in [0, zs.len() - 1] {
            for s in 1..section.len() - 1 {
                b.tri(at(n, 0), at(n, s), at(n, s + 1), Some(core(zs.len() / 2)));
            }
        }
    }
    b
}

#[cfg(test)]
mod sunroof_tests {
    use super::*;

    type Tri = [([u32; 3], [u32; 3], [u32; 4]); 3];

    fn tris(m: &MeshBuilder) -> Vec<Tri> {
        (0..m.pos.len())
            .step_by(3)
            .map(|t| std::array::from_fn(|k| (m.pos[t + k].map(f32::to_bits), m.nor[t + k].map(f32::to_bits), m.col[t + k].map(f32::to_bits))))
            .collect()
    }

    /// The windows of the driven city car are open: the painted shell facing out where a
    /// window is loses just the area under its glass (flattened onto the window's plane),
    /// no painted triangle is left inside a window, and the rest of the body, glass and
    /// trim is as `build_driven` draws it.
    #[test]
    fn piera_windows_are_cut_out_of_the_shell() {
        let area = |t: &[Vec2; 3]| 0.5 * (t[1] - t[0]).perp_dot(t[2] - t[0]).abs();
        let inside = |p: Vec2, t: &[Vec2; 3]| {
            let s = (t[1] - t[0]).perp_dot(t[2] - t[0]).signum();
            (0..3).all(|k| s * (t[(k + 1) % 3] - t[k]).perp_dot(p - t[k]) > 1e-6)
        };
        let holes = piera_window_openings();
        for colour in 0..PALETTE.len() {
            let paint = PALETTE[colour].1;
            let mut whole = build_driven(VehicleKind::Piera, colour);
            let before = whole.body.pos.len();
            let flat_area =
                |b: &MeshBuilder, (ax, out, _): &([usize; 2], Vec3, Vec<[Vec2; 3]>)| -> f32 {
                    (0..b.pos.len())
                        .step_by(3)
                        .filter(|&t| b.col[t..t + 3].iter().all(|c| *c == paint))
                        .map(|t| {
                            let p: [Vec3; 3] = std::array::from_fn(|k| Vec3::from(b.pos[t + k]));
                            let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
                            if n.dot(*out) < 0.5 {
                                return 0.0;
                            }
                            area(&p.map(|q| Vec2::new(q[ax[0]], q[ax[1]])))
                        })
                        .sum()
                };
            let was: Vec<f32> = holes.iter().map(|h| flat_area(&whole.body, h)).collect();
            cut_piera_windows(&mut whole.body, paint);
            for (h, w) in holes.iter().zip(&was) {
                // (Both windows on a side face the same way: the cut there is theirs.)
                let glass: f32 = holes
                    .iter()
                    .filter(|g| g.1 == h.1)
                    .flat_map(|g| g.2.iter())
                    .map(area)
                    .sum();
                let gone = w - flat_area(&whole.body, h);
                assert!(
                    (gone - glass).abs() < 1e-5,
                    "colour {colour}: cut {gone} m², glass {glass} m²"
                );
                for t in (0..whole.body.pos.len()).step_by(3) {
                    let p: [Vec3; 3] = std::array::from_fn(|k| Vec3::from(whole.body.pos[t + k]));
                    let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
                    if whole.body.col[t] != paint || n.dot(h.1) < 0.5 {
                        continue;
                    }
                    let m = (p[0] + p[1] + p[2]) / 3.0;
                    let m = Vec2::new(m[h.0[0]], m[h.0[1]]);
                    assert!(
                        !h.2.iter().any(|f| inside(m, f)),
                        "colour {colour}: paint left in a window at {m:?}"
                    );
                }
            }
            // (The cut adds triangles round the windows, and only there.)
            assert!(
                whole.body.pos.len() > before && whole.body.pos.len() < before + 3 * 400,
                "colour {colour}"
            );
        }
    }

    /// Whether a point is at the roof opening: over it or on the folds at its rear edge.
    fn at_roof(p: &[f32; 3]) -> bool {
        let (front, rear) = PIERA_ROOF_OPENING;
        p[0] <= front + 1e-4 && p[0] >= rear - 0.06 && p[1] > 1.2 && p[1] < 1.42 && p[2].abs() <= 0.43
    }

    /// The driven city car in two parts is the driven city car: the body without its
    /// fabric and the closed fabric are `build_driven`'s body, its windows cut open,
    /// triangle for triangle, in every paint; the glass the same but clear, the rest
    /// untouched. Open and closed differ only at the roof: the same body, and every point
    /// of the fabric (closed, opening, open) at the opening.
    #[test]
    fn piera_roof_open_and_closed_differ_only_at_the_roof() {
        for colour in 0..PALETTE.len() {
            let mut whole = build_driven(VehicleKind::Piera, colour);
            let (vm, closed) = build_driven_piera(colour);
            assert_eq!(
                (&vm.glass.pos, &vm.glass.nor),
                (&whole.glass.pos, &whole.glass.nor)
            );
            assert!(vm.glass.col.iter().all(|c| *c == PIERA_CLEAR_GLASS));
            assert!(vm.axle.is_none() && vm.tied.is_empty() && !vm.wheels);
            // Split in order: merging the two back gives the body as it was, its windows
            // cut (the cut leaves the fabric alone: it is not paint).
            cut_piera_windows(&mut whole.body, PALETTE[colour].1);
            let (all, shell, cloth) = (tris(&whole.body), tris(&vm.body), tris(&closed));
            assert_eq!(shell.len() + cloth.len(), all.len(), "colour {colour}");
            let (mut s, mut c) = (0, 0);
            for t in &all {
                if s < shell.len() && shell[s] == *t {
                    s += 1;
                } else {
                    assert!(c < cloth.len() && cloth[c] == *t, "colour {colour}: a triangle of neither part");
                    c += 1;
                }
            }
            // The closed fabric: the panel's 20 quads and the roll's 4 prisms, all at the
            // roof; nothing dark is left over the opening, and no paint is the cloth's.
            assert_eq!(cloth.len(), 20 * 2 + 4 * 4 * 2, "colour {colour}");
            assert!(closed.pos.iter().all(at_roof), "colour {colour}");
            // The game's closed cloth, built alone, is this one.
            assert!(tris(&piera_fabric_closed()) == cloth, "colour {colour}");
            assert!(closed.col.iter().all(|c| *c == FABRIC || *c == shade(FABRIC, 0.8)));
            assert!(PALETTE[colour].1 != FABRIC && PALETTE[colour].1 != shade(FABRIC, 0.8));
            // The body without it has a hole there: no triangle left inside the opening.
            let (front, rear) = PIERA_ROOF_OPENING;
            for t in (0..vm.body.pos.len()).step_by(3) {
                let m = (0..3).map(|k| Vec3::from(vm.body.pos[t + k])).sum::<Vec3>() / 3.0;
                assert!(
                    !(m.x < front - 0.01 && m.x > rear + 0.01 && m.y > 1.2 && m.z.abs() < 0.40),
                    "colour {colour}: a triangle of the body at {m:?}, in the opening"
                );
            }
        }
        // The parked ones are not built from any of this (`piera_prop_is_unchanged`).
        let (front, rear) = PIERA_ROOF_OPENING;
        let mut last = 0.0f32;
        for k in 1..=20 {
            let open = k as f32 / 20.0;
            let m = piera_fabric(open);
            assert!(m.pos.iter().all(at_roof), "open {open}");
            assert!(m.pos.iter().flatten().chain(m.nor.iter().flatten()).all(|v| v.is_finite()));
            // The cloth reaches forward to its front edge (the bar along it) or, at the
            // end, to the folds' face; the folds grow all the way.
            let edge = piera_fabric_front(open);
            let ahead = m.pos.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
            assert!(ahead >= edge - 1e-4 && ahead <= (edge + 0.012).max(rear + 0.1), "open {open}: cloth to {ahead}, edge {edge}");
            let top = m.pos.iter().map(|p| p[1]).fold(0.0f32, f32::max);
            assert!(top >= last, "open {open}");
            last = top;
        }
        // Folded right back: the opening is clear but for its last tenth, under a stack
        // some 7 cm thick and as wide as the opening.
        let m = piera_fabric(1.0);
        let ahead = m.pos.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        assert!(ahead < rear + 0.12 * (front - rear), "the folds reach {ahead}");
        let body = piera_body();
        let thick = m.pos.iter().map(|p| p[1] - body.top_pt(rear - 0.02, p[2]).y).fold(0.0f32, f32::max);
        assert!((0.06..0.08).contains(&thick), "folds {thick} m thick");
        let wide = m.pos.iter().map(|p| p[2].abs()).fold(0.0f32, f32::max);
        assert!((wide - body.ring(rear)[PIERA_ROOF_EDGES.0].z).abs() < 0.002, "folds {wide} m to a side");
        assert_eq!(piera_fabric_front(0.0), front);
        assert_eq!(piera_fabric_front(1.0), rear);
        assert_eq!(piera_roof_stations(front), [0.34, 0.2, 0.03, -0.14, -0.3, -0.42]);
        assert_eq!(piera_roof_stations(rear), [rear]);
    }

    /// The parked city cars know nothing of the roof that opens (their meshes are held to
    /// their hashes by `piera_prop_is_unchanged`): each has its whole roof, the cloth
    /// panel or the painted one, over the opening.
    #[test]
    fn parked_pieras_keep_their_roofs() {
        for colour in 0..PALETTE.len() {
            let vm = build(VehicleKind::Piera, colour);
            // A parked car with the fabric roof has all of its panel; one without has paint there.
            let (front, rear) = PIERA_ROOF_OPENING;
            let over = (0..vm.body.pos.len()).step_by(3).filter(|&t| {
                let m = (0..3).map(|k| Vec3::from(vm.body.pos[t + k])).sum::<Vec3>() / 3.0;
                let cloth = vm.body.col[t] == FABRIC;
                cloth == piera_variant(colour).0 && m.x < front && m.x > rear && m.y > 1.2 && m.z.abs() < 0.40
            });
            assert_eq!(over.count(), 40, "colour {colour}");
        }
    }
}

/// The city car's side windows (see `piera`) and where its wipers' spindles sit.
const PIERA_DOOR_GLASS: [(f32, f32); 8] = [
    (0.535, 0.864),
    (0.46, 1.015),
    (0.385, 1.165),
    (0.33, 1.19),
    (0.08, 1.195),
    (-0.16, 1.19),
    (-0.205, 1.15),
    (-0.205, 0.864),
];
const PIERA_REAR_GLASS: [(f32, f32); 9] = [
    (-0.27, 0.866),
    (-0.27, 1.15),
    (-0.31, 1.19),
    (-0.45, 1.18),
    (-0.60, 1.13),
    (-0.72, 1.04),
    (-0.80, 0.94),
    (-0.82, 0.89),
    (-0.79, 0.866),
];
const PIERA_WIPERS: [f32; 2] = [-0.30, 0.08];

/// A point of a side window's outline on side `s`: on the shell, kept off the sill and the
/// roof edge.
fn piera_on_side(body: &PieraBody, x: f32, y: f32, s: f32) -> Vec3 {
    let sec = body.at(x);
    body.side_pt(x, y.clamp(sec.yb + 0.012, sec.ye - 0.014), s)
}

/// A side window (`PIERA_DOOR_GLASS` or `PIERA_REAR_GLASS`) on side `s` as its glass is drawn:
/// (outline on the shell, the centre the glass is fanned from, its outward direction).
fn piera_side_window(body: &PieraBody, outline: &[(f32, f32)], s: f32) -> (Vec<Vec3>, Vec3, Vec3) {
    let out = Vec3::new(0.0, 0.2, s);
    let q: Vec<Vec3> = outline
        .iter()
        .map(|&(x, y)| piera_on_side(body, x, y, s))
        .collect();
    let c = q.iter().copied().sum::<Vec3>() / q.len() as f32 + out.normalize() * 0.004;
    (q, c, out)
}

/// The rear window as its glass is drawn: (outline on the shell, a rounded rectangle; the
/// centre the glass is fanned from; its outward direction).
fn piera_rear_window(body: &PieraBody) -> (Vec<Vec3>, Vec3, Vec3) {
    let (x0, x1, r) = (-0.815f32, -0.975f32, 0.05f32);
    let hz = 0.335f32;
    let mut q = Vec::new();
    for (cx, cz, a0) in [
        (x0 - r, hz - r, 0.0f32),
        (x1 + r, hz - r, 90.0),
        (x1 + r, -hz + r, 180.0),
        (x0 - r, -hz + r, 270.0),
    ] {
        for k in 0..3 {
            let a = (a0 + 45.0 * k as f32).to_radians();
            q.push(body.top_pt(cx + r * a.cos(), cz + r * a.sin()));
        }
    }
    let out = Vec3::new(-0.9, 1.0, 0.0);
    let c = body.top_pt(0.5 * (x0 + x1), 0.0) + out.normalize() * 0.012;
    (q, c, out)
}

/// The city car's window openings in the painted shell, each as the triangles its glass is
/// fanned from, flattened onto the plane the shell is followed in there: (the axes of that
/// plane, which way the shell faces there, the triangles). The side windows lie on the
/// shell's side (x, y); the rear window on its top (x, z).
#[cfg(test)]
fn piera_window_openings() -> Vec<([usize; 2], Vec3, Vec<[Vec2; 3]>)> {
    let body = piera_body();
    let fan = |q: &[Vec3], c: Vec3, ax: [usize; 2]| -> Vec<[Vec2; 3]> {
        let f = |p: Vec3| Vec2::new(p[ax[0]], p[ax[1]]);
        (0..q.len())
            .map(|i| [f(c), f(q[i]), f(q[(i + 1) % q.len()])])
            .collect()
    };
    let mut holes = Vec::new();
    for s in [-1.0f32, 1.0] {
        for outline in [&PIERA_DOOR_GLASS[..], &PIERA_REAR_GLASS[..]] {
            let (q, c, out) = piera_side_window(&body, outline, s);
            holes.push(([0, 1], out.normalize(), fan(&q, c, [0, 1])));
        }
    }
    let (q, c, out) = piera_rear_window(&body);
    holes.push(([0, 2], out.normalize(), fan(&q, c, [0, 2])));
    holes
}

/// The parts of convex polygon `poly` (2D) outside convex polygon `hole`: convex pieces,
/// in `poly`'s winding. None when the two do not overlap (more than a speck).
#[cfg(test)]
fn convex_minus(poly: &[Vec2], hole: &[Vec2]) -> Option<Vec<Vec<Vec2>>> {
    let area = |p: &[Vec2]| -> f32 {
        (0..p.len())
            .map(|i| p[i].perp_dot(p[(i + 1) % p.len()]))
            .sum::<f32>()
            * 0.5
    };
    // Keep the side of line a-b where `side` * cross >= 0.
    let clip = |p: &[Vec2], a: Vec2, b: Vec2, side: f32| -> Vec<Vec2> {
        let d = |q: Vec2| side * (b - a).perp_dot(q - a);
        let mut out = Vec::new();
        for i in 0..p.len() {
            let (u, v) = (p[i], p[(i + 1) % p.len()]);
            let (du, dv) = (d(u), d(v));
            if du >= 0.0 {
                out.push(u);
            }
            // (Strictly across: a corner on the line is kept once, not again as a crossing.)
            if (du > 0.0 && dv < 0.0) || (du < 0.0 && dv > 0.0) {
                out.push(u + (v - u) * (du / (du - dv)));
            }
        }
        out
    };
    const SPECK: f32 = 1e-9; // [m²]
    let turn = area(hole).signum();
    let mut rest = poly.to_vec();
    let mut pieces = Vec::new();
    for i in 0..hole.len() {
        let (a, b) = (hole[i], hole[(i + 1) % hole.len()]);
        let outside = clip(&rest, a, b, -turn);
        if outside.len() >= 3 && area(&outside).abs() > SPECK {
            pieces.push(outside);
        }
        rest = clip(&rest, a, b, turn);
        if rest.len() < 3 || area(&rest).abs() <= SPECK {
            return None;
        }
    }
    Some(pieces)
}

/// Cut the city car's window openings out of the painted shell in `b` (paint `paint`):
/// every painted triangle facing out where a window is loses the part under the glass, so
/// the cabin shows through it. The cut follows the glass' own outline; its bright frame
/// covers the seam.
#[cfg(test)]
fn cut_piera_windows(b: &mut MeshBuilder, paint: [f32; 4]) {
    let holes = piera_window_openings();
    let mut cut = MeshBuilder::new();
    cut.colour = b.colour;
    for t in (0..b.pos.len()).step_by(3) {
        let p: [Vec3; 3] = std::array::from_fn(|k| Vec3::from(b.pos[t + k]));
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        let mut tri_pieces: Option<(usize, Vec<Vec<Vec2>>)> = None;
        if b.col[t..t + 3].iter().all(|c| *c == paint) {
            for (h, (ax, out, fan)) in holes.iter().enumerate() {
                // (A triangle is cut in one plane: no triangle faces both a side window
                // and the rear one.)
                let other_plane = tri_pieces.as_ref().is_some_and(|(k, _)| holes[*k].0 != *ax);
                if n.dot(*out) < 0.5 || other_plane {
                    continue;
                }
                let flat = |q: Vec3| Vec2::new(q[ax[0]], q[ax[1]]);
                let mut pieces = match &tri_pieces {
                    Some((_, pc)) => pc.clone(),
                    None => vec![p.map(flat).to_vec()],
                };
                let mut touched = false;
                for f in fan {
                    let mut next = Vec::new();
                    for pc in &pieces {
                        match convex_minus(pc, f) {
                            Some(parts) => {
                                touched = true;
                                next.extend(parts);
                            }
                            None => next.push(pc.clone()),
                        }
                    }
                    pieces = next;
                }
                if touched {
                    tri_pieces = Some((h, pieces));
                }
            }
        }
        let Some((h, pieces)) = tri_pieces else {
            cut.pos.extend_from_slice(&b.pos[t..t + 3]);
            cut.nor.extend_from_slice(&b.nor[t..t + 3]);
            cut.col.extend_from_slice(&b.col[t..t + 3]);
            continue;
        };
        // Back onto the triangle: barycentric in its flattened frame.
        let ax = holes[h].0;
        let flat = |q: Vec3| Vec2::new(q[ax[0]], q[ax[1]]);
        let (a, e1, e2) = (flat(p[0]), flat(p[1]) - flat(p[0]), flat(p[2]) - flat(p[0]));
        let det = e1.perp_dot(e2);
        let nor: [Vec3; 3] = std::array::from_fn(|k| Vec3::from(b.nor[t + k]));
        let lift = |q: Vec2| -> (Vec3, Vec3) {
            let d = q - a;
            let (v, w) = (d.perp_dot(e2) / det, e1.perp_dot(d) / det);
            let u = 1.0 - v - w;
            (
                p[0] * u + p[1] * v + p[2] * w,
                (nor[0] * u + nor[1] * v + nor[2] * w).normalize_or_zero(),
            )
        };
        for pc in pieces {
            for i in 1..pc.len() - 1 {
                for q in [pc[0], pc[i], pc[i + 1]] {
                    let (pos, nor) = lift(q);
                    cut.pos.push(pos.into());
                    cut.nor.push(nor.into());
                    cut.col.push(paint);
                }
            }
        }
    }
    *b = cut;
}

/// The driven city car's glass vertex colour (and the driven saloon's): plain white, so
/// the material alone sets its tint and how much shows (`PIERA_GLASS_TINT`,
/// `PACIOSA_GLASS_TINT`). For the tests alone, with the builders that ask for it.
#[cfg(test)]
pub const PIERA_CLEAR_GLASS: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

/// The driven city car's glass: clear in the model, a faint cool tint in the material,
/// about a quarter opaque (an estimate by eye: the cabin shows through, the glass still
/// reads as glass), fainter in the see-through modes to show the frame.
#[cfg(test)]
pub const PIERA_GLASS_TINT: GlassTint = GlassTint {
    solid: Color::srgba(0.75, 0.82, 0.88, 0.25),
    see_through: Color::srgba(0.75, 0.82, 0.88, 0.12),
};

/// The city car's arch radii, front (the wheels steer) and rear.
const PIERA_ARCH: [f32; 2] = [0.29, 0.28];

fn piera_body() -> PieraBody {
    let sp = spec(VehicleKind::Piera);
    let ([xf, xr], rw) = (sp.axle_x(), sp.axle_height());
    PieraBody {
        arches: [(xf, PIERA_ARCH[0], rw), (xr, PIERA_ARCH[1], rw)],
    }
}

/// A tapered pod standing on the body at `p`: the outline `prof` (in the plane of `w` and
/// `u`) swept along `a` from depth and scale `from` to `to`, closed at the outer face; the
/// edge `open` (from that point to the next) left out where another pod adjoins.
#[allow(clippy::too_many_arguments)]
fn piera_pod(
    b: &mut MeshBuilder,
    p: Vec3,
    [a, w, u]: [Vec3; 3],
    prof: &[(f32, f32)],
    from: (f32, f32),
    to: (f32, f32),
    open: Option<usize>,
) {
    let ring = |(d, k): (f32, f32)| -> Vec<Vec3> {
        prof.iter().map(|&(x, y)| p + a * d + (w * x + u * y) * k).collect()
    };
    let (r0, r1) = (ring(from), ring(to));
    let c = r0.iter().chain(&r1).copied().sum::<Vec3>() / (2 * prof.len()) as f32;
    for i in 0..prof.len() {
        let j = (i + 1) % prof.len();
        if open != Some(i) {
            b.quad(r0[i], r0[j], r1[j], r1[i], Some(c));
        }
    }
    for k in 1..prof.len() - 1 {
        b.tri(r1[0], r1[k], r1[k + 1], Some(c));
    }
}

/// A slim bright bumper blade swept along the plan line `pts` (its middle), `h` its half
/// height and `t` its half thickness: flat face outwards, the top and bottom edges rounded
/// off, open at the back, the ends closed; smooth round the bends.
fn piera_bumper(b: &mut MeshBuilder, pts: &[Vec3], h: f32, t: f32) {
    b.colour = CHROME;
    let n0 = b.pos.len();
    let n = pts.len();
    let section = [
        (-t, -0.6 * h),
        (0.2 * t, -h),
        (t, -0.5 * h),
        (t, 0.5 * h),
        (0.2 * t, h),
        (-t, 0.6 * h),
    ];
    let rings: Vec<[Vec3; 6]> = (0..n)
        .map(|i| {
            let d = pts[(i + 1).min(n - 1)] - pts[i.saturating_sub(1)];
            let mut o = Vec3::new(-d.z, 0.0, d.x).normalize_or_zero();
            if o.dot(Vec3::new(pts[i].x, 0.0, pts[i].z)) < 0.0 {
                o = -o;
            }
            section.map(|(a, y)| pts[i] + o * a + Vec3::Y * y)
        })
        .collect();
    for (w, p) in rings.windows(2).zip(pts.windows(2)) {
        let mid = 0.5 * (p[0] + p[1]);
        for k in 0..5 {
            b.quad(w[0][k], w[0][k + 1], w[1][k + 1], w[1][k], Some(mid));
        }
    }
    for (r, inner) in [(&rings[0], pts[1]), (&rings[n - 1], pts[n - 2])] {
        for k in 1..5 {
            b.tri(r[0], r[k], r[k + 1], Some(inner));
        }
    }
    let n1 = b.pos.len();
    smooth_normals(b, n0..n1, 50.0);
}

/// 2.97 × 1.32 × 1.32 m, wheelbase 1.84 m, 12-inch wheels (125-section tyres, 0.50 m),
/// track 1.12 / 1.13 m, fitted to orthographic drawings (the tables above; the test
/// `piera_matches_the_drawings` holds it to them). A few friendly round volumes: the
/// body a soft tub, nearly straight-sided in plan with both ends blunt and round-cornered,
/// its sides rolling in over a soft shoulder to the window line; on it a tall cabin dome
/// with a raked screen, a long gently arched roof and a back falling in one line over the
/// rear wheels, through the rear window and the short engine lid, to a tail that leans
/// forward; the front lid low and convex between the screen and an upright, slightly
/// leaning nose. The wheels sit right at the corners in round arches. The face: two round
/// lamps in bright rims, small round indicators below, a bright trim bar with a plain
/// badge plate; slim wrapped bumpers front and rear with two short overriders each. One
/// wide door each side with a quarter-light, a rear side window swept down with the roof;
/// a wide rear window, two louvre panels on the engine lid, tall amber-over-red tail lamps
/// at the corners, a blank black plate under a small bright lamp housing. Variants by
/// colour index (`piera_variant`): a dark fabric roof panel or a body-colour roof, the
/// trim bar or a tubular guard looping up in front of the nose, with or without a band of
/// slots under the rear window.
fn piera(
    vm: &mut VehicleMesh,
    paint: [f32; 4],
    fabric_roof: bool,
    guard_loop: bool,
    slot_band: bool,
) {
    let sp = spec(VehicleKind::Piera);
    let with_wheels = vm.wheels;
    let body = piera_body();

    // Openings along the length, each (front, back): stations of the loft.
    let screen = (0.745, 0.48);
    let roof_panel = (0.34, -0.42);
    let belly = (PIERA_BELLY[PIERA_BELLY.len() - 1].0, PIERA_BELLY[0].0);
    let within = |x: f32, (a, b): (f32, f32)| x <= a && x >= b;

    let roof_colour = if fabric_roof { FABRIC } else { paint };
    let rings: Vec<[Vec3; PIERA_RING]> = PIERA_STATIONS.iter().map(|&x| body.ring(x)).collect();
    let norms: Vec<[Vec3; PIERA_RING]> = PIERA_STATIONS.iter().map(|&x| body.normals(x)).collect();
    for (w, g) in rings.windows(2).zip(norms.windows(2)) {
        let (r0, r1) = (&w[0], &w[1]);
        let (g0, g1) = (&g[0], &g[1]);
        let xm = 0.5 * (r0[0].x + r1[0].x);
        let (ya0, ya1) = (body.arch_y(r0[0].x), body.arch_y(r1[0].x));
        let arch = ya0 > 0.0 || ya1 > 0.0;
        // Lower points lifted to the arch line in both rings: one flat strip (the wing's
        // edge turned in over the wheel).
        let lifted =
            |i: usize| ya0 > 0.0 && ya1 > 0.0 && r0[i].y <= ya0 + 1e-5 && r1[i].y <= ya1 + 1e-5;
        // Segments of the ring to draw: (from, to, band, a lifted flat strip).
        let m = (PIERA_F..=PIERA_W)
            .take_while(|&k| lifted(k))
            .last()
            .unwrap_or(PIERA_F);
        let l = |k: usize| PIERA_RING - k;
        let mut segs = vec![(0, PIERA_F, 0, false), (l(PIERA_F), 0, 0, false)];
        if m > PIERA_F {
            segs.extend([(PIERA_F, m, 1, true), (l(m), l(PIERA_F), 1, true)]);
        }
        for i in m..PIERA_CROWN {
            segs.extend([(i, i + 1, piera_band(i), false), (l(i + 1), l(i), piera_band(i), false)]);
        }
        for (i, j, band, soffit) in segs {
            let fill = match band {
                // The floor is unseen but under the ends, and where the underside hangs
                // below the sills.
                0 if arch => Fill::Skip,
                0 if within(xm, belly) => Fill::Paint(shade(DARK, 0.8)),
                0 if within(xm, (1.28, -1.13)) => Fill::Skip,
                0 => Fill::Paint(shade(paint, 0.7)),
                _ if soffit => Fill::Paint(shade(paint, 0.85)),
                8..=10 if within(xm, screen) => Fill::Glass,
                9 | 10 if within(xm, roof_panel) => Fill::Paint(roof_colour),
                _ => Fill::Paint(paint),
            };
            // Inside of the quad: against its outward direction in the section (the ring
            // runs up the right side, over the top, down the left).
            let d = (r0[j] - r0[i]) + (r1[j] - r1[i]);
            let out = Vec3::new(0.0, -d.z, d.y).normalize_or_zero();
            let mid = 0.25 * (r0[i] + r0[j] + r1[i] + r1[j]);
            let inside = if out == Vec3::ZERO {
                Vec3::new(xm, 0.6, 0.0)
            } else {
                mid - out * 0.1
            };
            if let Some(b) = put(vm, fill) {
                // Split along the shorter diagonal (no long slivers across the flow).
                if r0[i].distance(r1[j]) <= r0[j].distance(r1[i]) {
                    b.quad(r0[i], r0[j], r1[j], r1[i], Some(inside));
                } else {
                    b.quad(r0[j], r1[j], r1[i], r0[i], Some(inside));
                }
                // The surface's own normals at the corners; a facet turned well away from
                // them (the strips turned in over the wheels) stays flat.
                let corners = [(r0[i], g0[i]), (r0[j], g0[j]), (r1[i], g1[i]), (r1[j], g1[j])];
                for v in b.pos.len() - 6..b.pos.len() {
                    let (p, n) = (Vec3::from(b.pos[v]), Vec3::from(b.nor[v]));
                    if let Some(c) = corners.iter().find(|c| c.0 == p) {
                        if c.1.dot(n) > 0.64 {
                            b.nor[v] = c.1.into();
                        }
                    }
                }
            }
        }
    }
    // End caps: a shallow dome on the nose, shaded on from the wings; the tail's is the
    // flat upright foot of the tail panel behind the bumper.
    for (r, g, dir) in [
        (&rings[0], &norms[0], 1.0f32),
        (&rings[rings.len() - 1], &norms[norms.len() - 1], -1.0),
    ] {
        let dome = if dir > 0.0 { 0.008 } else { 0.0 };
        let c = r.iter().copied().sum::<Vec3>() / PIERA_RING as f32 + Vec3::X * dir * dome;
        vm.body.colour = paint;
        for i in 0..PIERA_RING {
            let j = (i + 1) % PIERA_RING;
            vm.body.tri(c, r[i], r[j], Some(c - Vec3::X * dir));
            if dir > 0.0 {
                let v = vm.body.pos.len() - 3;
                vm.body.nor[v] = [1.0, 0.0, 0.0];
                vm.body.nor[v + 1] = (g[i] + Vec3::X).normalize().into();
                vm.body.nor[v + 2] = (g[j] + Vec3::X).normalize().into();
            }
        }
    }

    // Wheel housings: over each wheel a dark roof from the wing's edge in to a dark plate
    // behind the tyre, both following the arch.
    let b = &mut vm.body;
    b.colour = shade(DARK, 0.7);
    for (&(xc, ra, _), track) in body.arches.iter().zip(sp.track) {
        let zin = 0.5 * track - 0.5 * sp.tyre_section - 0.012;
        let rim: Vec<Vec3> = rings
            .iter()
            .filter(|r| (r[0].x - xc).abs() <= ra + 1e-4)
            .map(|r| r[PIERA_F])
            .collect();
        let y0 = rim[0].y.min(rim[rim.len() - 1].y);
        for s in [-1.0f32, 1.0] {
            let c = Vec3::new(xc, y0, s * zin);
            for p in rim.windows(2) {
                let (a, d) = (
                    Vec3::new(p[0].x, p[0].y, s * p[0].z),
                    Vec3::new(p[1].x, p[1].y, s * p[1].z),
                );
                let (ai, di) = (Vec3::new(a.x, a.y, s * zin), Vec3::new(d.x, d.y, s * zin));
                b.quad(a, d, di, ai, Some(0.5 * (a + d) + Vec3::Y));
                b.tri(c, ai, di, Some(c - Vec3::Z * s));
            }
        }
    }
    let w0 = b.pos.len();
    if with_wheels {
        for c in sp.wheel_centres() {
            append_at(b, &wheel_part(VehicleKind::Piera, paint, c.z.signum()), c);
        }
    }
    let w1 = b.pos.len();
    // Round tyres and hubs: smooth round the tread, hard at the sidewall edge.
    smooth_normals(b, w0..w1, 50.0);
    // A slim body-colour lip round each arch.
    b.colour = shade(paint, 1.1);
    for &(xc, r, yc) in &body.arches {
        for s in [-1.0f32, 1.0] {
            let pts: Vec<Vec3> = (0..=6)
                .map(|i| {
                    let a = std::f32::consts::PI * i as f32 / 6.0;
                    let (x, y) = (xc + (r + 0.010) * a.cos(), yc + (r + 0.010) * a.sin());
                    body.side_pt(x, y.max(body.at(x).yf + 0.01), s)
                })
                .collect();
            line_lifted(b, &pts, Vec3::Z * s, 0.020, 0.005);
        }
    }

    // The face: round lamps in bright rims in the wing fronts, small round indicators
    // below them, a repeater on each wing's side.
    for s in [-1.0f32, 1.0] {
        let (y, z) = (0.59, s * 0.405);
        let n = body.end_normal(y, z, 1.0);
        let dir = (n + Vec3::X * 1.5).normalize();
        let p = body.end_pt(y, z, 1.0);
        let l0 = b.pos.len();
        lamp_rimmed(b, p - dir * 0.02, dir, 0.070, LAMP, 1.19, 12);
        let l1 = b.pos.len();
        smooth_normals(b, l0..l1, 50.0);
        let (y, z) = (0.445, s * 0.455);
        let n = body.end_normal(y, z, 1.0);
        lamp(
            b,
            body.end_pt(y, z, 1.0),
            (n + Vec3::X).normalize(),
            0.032,
            AMBER,
            false,
            8,
        );
        lamp(
            b,
            body.side_pt(1.20, 0.645, s),
            Vec3::new(0.2, 0.0, s),
            0.017,
            AMBER,
            false,
            6,
        );
    }
    // Front lid outline: its sides from the screen base forward, converging, and its
    // rounded leading edge over the nose.
    b.colour = shade(paint, 0.55);
    let lid_up = Vec3::new(0.3, 1.0, 0.0);
    for s in [-1.0f32, 1.0] {
        let pts: Vec<Vec3> = [(0.75, 0.56), (1.00, 0.52), (1.20, 0.47), (1.265, 0.44)]
            .iter()
            .map(|&(x, z)| body.top_pt(x, s * z))
            .collect();
        line_lifted(b, &pts, lid_up, 0.009, 0.005);
    }
    // The seam under the lid's leading edge runs straight across the nose and on round
    // the wings as far as the doors.
    let seam: Vec<Vec3> = [-0.52f32, -0.40, -0.20, 0.0, 0.20, 0.40, 0.52]
        .iter()
        .map(|&z| body.end_pt(0.704, z, 1.0))
        .collect();
    line_lifted(b, &seam, Vec3::X, 0.009, 0.005);
    for s in [-1.0f32, 1.0] {
        let mut pts = vec![body.end_pt(0.704, s * 0.52, 1.0)];
        pts.extend([1.27f32, 1.18, 1.0, 0.76].map(|x| body.side_pt(x, 0.703, s)));
        b.colour = shade(paint, 0.55);
        line_lifted(b, &pts, Vec3::new(0.4, 0.0, s), 0.009, 0.005);
    }
    b.colour = shade(paint, 0.55);
    for s in [-1.0f32, 1.0] {
        let pts = [body.top_pt(1.265, s * 0.44), body.end_pt(0.704, s * 0.47, 1.0)];
        line_lifted(b, &pts, lid_up, 0.009, 0.005);
    }
    // Nose: the bright trim bar across it with a small plain badge plate, or the guard loop.
    b.colour = CHROME;
    let p = body.end_pt(0.555, 0.0, 1.0);
    b.cuboid(
        p + Vec3::X * 0.004,
        Vec3::new(0.008, 0.032, 0.036),
        Quat::IDENTITY,
    );
    if guard_loop {
        let x = 0.5 * sp.length - 0.016;
        let pts = [
            Vec3::new(x, 0.385, -0.25),
            Vec3::new(x + 0.004, 0.48, -0.25),
            Vec3::new(x + 0.004, 0.56, -0.17),
            Vec3::new(x + 0.004, 0.56, 0.17),
            Vec3::new(x + 0.004, 0.48, 0.25),
            Vec3::new(x, 0.385, 0.25),
        ];
        bumper(b, &pts, 0.009, CHROME);
    } else {
        for s in [-1.0f32, 1.0] {
            let pts: Vec<Vec3> = [0.03f32, 0.14, 0.25]
                .iter()
                .map(|&z| body.end_pt(0.555, s * z, 1.0))
                .collect();
            line_lifted(b, &pts, Vec3::X, 0.014, 0.007);
        }
    }
    // Bright screen surround at its base, two wipers.
    let pts: Vec<Vec3> = [-0.50f32, -0.20, 0.20, 0.50]
        .iter()
        .map(|&z| body.top_pt(screen.0, z))
        .collect();
    line_lifted(b, &pts, Vec3::new(0.7, 1.0, 0.0), 0.012, 0.006);
    b.colour = DARK;
    for z in PIERA_WIPERS {
        let pts = [body.top_pt(0.725, z), body.top_pt(0.66, z + 0.22)];
        line_lifted(b, &pts, Vec3::new(0.7, 1.0, 0.0), 0.010, 0.012);
    }

    // Engine lid: (on some cars) a band of short upright slots on the ledge under the rear
    // window; two dark louvre panels of horizontal slats at the top of the lid, a small
    // handle between them; the lid outline, its sides parallel.
    let lid = Vec3::new(-0.75, 1.0, 0.0);
    if slot_band {
        b.colour = DARK;
        for i in 0..12 {
            let z = -0.33 + 0.66 / 11.0 * i as f32;
            line_lifted(
                b,
                &[body.top_pt(-1.045, z), body.top_pt(-1.085, z)],
                lid,
                0.016,
                0.005,
            );
        }
    }
    for s in [-1.0f32, 1.0] {
        let (xa, xb, za, zb) = (-1.125f32, -1.23f32, 0.125f32, 0.335f32);
        b.colour = DARK;
        let q = [
            body.top_pt(xa, s * za),
            body.top_pt(xa, s * zb),
            body.top_pt(xb, s * zb),
            body.top_pt(xb, s * za),
        ];
        patch(b, &q, lid, 0.005);
        b.colour = shade(paint, 0.85);
        for i in 0..3 {
            let x = xa - 0.022 - 0.030 * i as f32;
            line_lifted(
                b,
                &[body.top_pt(x, s * (za + 0.008)), body.top_pt(x, s * (zb - 0.008))],
                lid,
                0.010,
                0.008,
            );
        }
    }
    b.colour = shade(paint, 0.55);
    for s in [-1.0f32, 1.0] {
        let mut pts: Vec<Vec3> = [-1.04f32, -1.29]
            .iter()
            .map(|&x| body.top_pt(x, s * 0.41))
            .collect();
        pts.push(body.end_pt(0.52, s * 0.405, -1.0));
        pts.push(body.end_pt(0.42, s * 0.40, -1.0));
        line_lifted(b, &pts, lid, 0.009, 0.006);
    }
    let pts: Vec<Vec3> = [-0.41f32, 0.0, 0.41]
        .iter()
        .map(|&z| body.top_pt(-1.04, z))
        .collect();
    line_lifted(b, &pts, lid, 0.009, 0.006);
    b.colour = CHROME;
    let p = body.top_pt(-1.18, 0.0);
    b.cuboid(
        p + lid.normalize() * 0.018,
        Vec3::new(0.038, 0.009, 0.014),
        Quat::from_rotation_z(0.84),
    );

    // Wide rear window with well rounded corners, a bright frame.
    {
        let (q, c, out) = piera_rear_window(&body);
        surface_fan(&mut vm.glass, &q, c, out, 0.010);
        let b = &mut vm.body;
        b.colour = CHROME;
        let mut ring_pts = q.clone();
        ring_pts.push(q[0]);
        line_lifted(b, &ring_pts, out, 0.014, 0.012);
    }
    // Side windows, let into the pillars with bright frames: the door glass, its front
    // edge raked with the screen pillar, a quarter-light divider; the rear side window,
    // upright at the front, its top and back swept down with the roof.
    let door_glass = PIERA_DOOR_GLASS;
    let rear_glass = PIERA_REAR_GLASS;
    for s in [-1.0f32, 1.0] {
        let on_side = |&(x, y): &(f32, f32)| piera_on_side(&body, x, y, s);
        for outline in [&door_glass[..], &rear_glass[..]] {
            let (q, c, out) = piera_side_window(&body, outline, s);
            surface_fan(&mut vm.glass, &q, c, out, 0.004);
            let b = &mut vm.body;
            b.colour = CHROME;
            let mut ring_pts = q.clone();
            ring_pts.push(q[0]);
            line_lifted(b, &ring_pts, out, 0.014, 0.007);
        }
        let out = Vec3::new(0.0, 0.2, s);
        let b = &mut vm.body;
        b.colour = CHROME;
        line_lifted(
            b,
            &[on_side(&(0.245, 0.864)), on_side(&(0.245, 1.19))],
            out,
            0.012,
            0.007,
        );
        // A door handle at the door's front edge, a bright sill strip.
        let p = body.side_pt(0.67, 0.765, s);
        b.cuboid(
            p + Vec3::Z * s * 0.008,
            Vec3::new(0.045, 0.011, 0.008),
            Quat::IDENTITY,
        );
        let pts: Vec<Vec3> = [0.64f32, 0.2, -0.2, -0.53]
            .iter()
            .map(|&x| body.side_pt(x, 0.212, s))
            .collect();
        line_lifted(b, &pts, Vec3::new(0.0, -0.3, s), 0.020, 0.005);
        // One wide door: its shut lines, the front one curving back under the door.
        b.colour = shade(paint, 0.5);
        let pts: Vec<Vec3> = [
            (0.745f32, 0.85f32),
            (0.755, 0.62),
            (0.75, 0.42),
            (0.725, 0.29),
            (0.67, 0.225),
        ]
        .iter()
        .map(|&(x, y)| body.side_pt(x, y, s))
        .collect();
        line(b, &pts, Vec3::Z * s, 0.009);
        let pts: Vec<Vec3> = [0.85f32, 0.62, 0.40, 0.235]
            .iter()
            .map(|&y| body.side_pt(-0.262, y, s))
            .collect();
        line(b, &pts, Vec3::Z * s, 0.009);
    }
    let b = &mut vm.body;

    // The folded fabric roof sits as a low dark roll at the rear edge of the panel.
    if fabric_roof {
        let pts: Vec<Vec3> = [-0.41f32, -0.2, 0.0, 0.2, 0.41]
            .iter()
            .map(|&z| body.top_pt(roof_panel.1 - 0.02, z))
            .collect();
        bumper(b, &pts, 0.014, shade(FABRIC, 0.8));
    }
    // A small mirror on the driver's (left) door.
    let m = body.side_pt(0.56, 0.90, -1.0);
    b.colour = DARK;
    b.cuboid(
        m + Vec3::new(0.0, 0.035, -0.022),
        Vec3::new(0.012, 0.028, 0.028),
        Quat::IDENTITY,
    );

    // Tail lamps: pods standing out of the tail's corners, the only bumps on the metal
    // there with the lid handle. A bright foot on the body, on it a tall narrow lens with
    // a rounded top tapering rearwards like a bullet, amber above, red below.
    for s in [-1.0f32, 1.0] {
        let (y, z) = (0.505, s * 0.452);
        let n = body.end_normal(y, z, -1.0);
        let a = (n + Vec3::new(-1.0, 0.0, 0.25 * s)).normalize();
        // Upright seen from behind, lying back with the panel seen from the side.
        let u = Vec3::new(-a.y / a.x, 1.0, 0.0).normalize();
        let w = a.cross(u).normalize();
        let p = body.end_pt(y, z, -1.0) - a * 0.012;
        let (hw, hh) = (0.040f32, 0.098f32);
        let top = [(1.0f32, 0.0f32), (1.0, 0.5), (0.6, 0.9), (0.0, 1.0), (-0.6, 0.9), (-1.0, 0.5), (-1.0, 0.0)];
        let foot = [(1.0f32, -1.0f32), (1.0, 0.5), (0.6, 0.9), (0.0, 1.0), (-0.6, 0.9), (-1.0, 0.5), (-1.0, -1.0)];
        let bottom = [(-1.0f32, 0.0f32), (-1.0, -1.0), (1.0, -1.0), (1.0, 0.0)];
        let sized = |prof: &[(f32, f32)]| -> Vec<(f32, f32)> {
            prof.iter().map(|&(x, y)| (x * hw, y * hh)).collect()
        };
        let frame = [a, w, u];
        b.colour = CHROME;
        piera_pod(b, p, frame, &sized(&foot), (0.0, 1.0), (0.022, 1.0), None);
        let l0 = b.pos.len();
        b.colour = AMBER;
        piera_pod(b, p, frame, &sized(&top), (0.022, 0.84), (0.062, 0.56), Some(6));
        b.colour = RED;
        piera_pod(b, p, frame, &sized(&bottom), (0.022, 0.84), (0.062, 0.56), Some(3));
        let l1 = b.pos.len();
        smooth_normals(b, l0..l1, 50.0);
    }
    // Blank black plate (the old near-square two-row size) low in the middle of the lid,
    // a small bright lamp housing just above it.
    let n = body.end_normal(0.52, 0.0, -1.0);
    let rot = Quat::from_rotation_arc(Vec3::NEG_X, n);
    b.colour = MATT_BLACK;
    b.cuboid(
        body.end_pt(0.52, 0.0, -1.0) + n * 0.006,
        Vec3::new(0.006, 0.095, 0.135),
        rot,
    );
    b.colour = CHROME;
    let n = body.end_normal(0.655, 0.0, -1.0);
    b.cuboid(
        body.end_pt(0.655, 0.0, -1.0) + n * 0.002,
        Vec3::new(0.012, 0.016, 0.085),
        Quat::from_rotation_arc(Vec3::NEG_X, n),
    );

    // Bumpers: slim bright blades standing off the nose and the tail, wrapped round the
    // corners, two short overriders each.
    let (h, t) = (0.035f32, 0.013f32);
    let xe = 0.5 * sp.length - t;
    let wrap = |plan: &[(f32, f32)]| -> Vec<Vec3> {
        let mut pts: Vec<Vec3> = plan.iter().map(|&(x, z)| Vec3::new(x, 0.35, -z)).collect();
        pts.extend(plan.iter().rev().skip(1).map(|&(x, z)| Vec3::new(x, 0.35, z)));
        pts
    };
    let front = [
        (1.30f32, 0.615f32),
        (1.37, 0.570),
        (1.42, 0.50),
        (xe - 0.022, 0.36),
        (xe - 0.005, 0.19),
        (xe, 0.0),
    ];
    piera_bumper(b, &wrap(&front), h, t);
    let rear = [
        (-1.215f32, 0.612f32),
        (-1.28, 0.595),
        (-1.35, 0.545),
        (-1.41, 0.46),
        (-xe + 0.025, 0.33),
        (-xe + 0.006, 0.17),
        (-xe, 0.0),
    ];
    piera_bumper(b, &wrap(&rear), h, t);
    for (x, z) in [(xe - 0.006, 0.21f32), (-xe + 0.007, 0.20)] {
        for s in [-1.0f32, 1.0] {
            overrider(b, Vec3::new(x, 0.35 - 0.045, s * z), 0.085);
        }
    }
}

// ---- Forward-control van ---------------------------------------------------------------

/// 4.28 × 1.72 × 1.94 m, wheelbase 2.40 m, 15-inch wheels (0.67 m), track 1.365 m, the
/// cab over the front axle (overhangs 1.00 / 0.88 m), waist at 1.02 m, sills at 1.15 m. Flat
/// rounded front with the V sweep, split windscreen, round lamps, a row of side windows,
/// white upper / coloured lower, louvred intakes on the rear quarters, engine lid at the
/// back.
fn berta(vm: &mut VehicleMesh, paint: [f32; 4]) {
    let sp = spec(VehicleKind::Berta);
    let ([xf, xr], rw) = (sp.axle_x(), sp.axle_height());
    let ra = 0.39;
    let k = |x: f32, yb: f32, ytop: f32, hw: f32, hwt: f32, ct: f32| Sec {
        x,
        yb,
        ysplit: 1.02,
        ybelt: 1.15,
        ytop,
        hwb: hw - 0.03,
        hw,
        hwbelt: hw - 0.01,
        hwt,
        cb: 0.06,
        ct,
        crown: 0.01,
        soft: 0.0,
    };
    let body = Body {
        keys: vec![
            k(2.090, 0.32, 1.16, 0.74, 0.70, 0.05),
            k(2.060, 0.27, 1.20, 0.82, 0.77, 0.06),
            k(2.000, 0.24, 1.23, 0.848, 0.79, 0.06),
            k(1.870, 0.24, 1.79, 0.848, 0.79, 0.12),
            k(1.760, 0.24, 1.915, 0.848, 0.79, 0.14),
            k(1.600, 0.24, 1.93, 0.848, 0.79, 0.14),
            k(-1.700, 0.24, 1.93, 0.848, 0.79, 0.14),
            k(-1.880, 0.24, 1.88, 0.848, 0.79, 0.14),
            k(-1.990, 0.24, 1.70, 0.848, 0.79, 0.12),
            k(-2.040, 0.27, 1.30, 0.83, 0.78, 0.06),
            k(-2.100, 0.32, 1.18, 0.74, 0.70, 0.05),
        ],
        arches: vec![(xf, ra, rw), (xr, ra, rw)],
    };
    let side_windows = [(1.82, 1.00), (0.80, 0.02), (-0.10, -0.80), (-0.90, -1.32)];
    let screen = [(2.0, 1.87)];
    let rear_window = [(-1.99, -2.04)];
    let lower = paint;
    let under = shade(paint, 0.55);
    let fill = move |band: Band, x: f32, _y: f32| match band {
        Band::Top if in_any(x, &screen) || in_any(x, &rear_window) => Fill::Glass,
        Band::Lower => Fill::Paint(lower),
        Band::Under => Fill::Paint(under),
        Band::Bottom => Fill::Skip,
        _ => Fill::Paint(WHITE),
    };
    body.loft(vm, &[], &fill, Fill::Paint(lower), Fill::Paint(lower));

    // Side windows: glass panes with cut corners on the flat sides.
    for s in [-1.0f32, 1.0] {
        for (x0, x1) in side_windows {
            let (y0, y1, c) = (1.19, 1.70, 0.05);
            let q: Vec<Vec3> = [
                (x1, y0 + c),
                (x1 + c, y0),
                (x0 - c, y0),
                (x0, y0 + c),
                (x0, y1 - c),
                (x0 - c, y1),
                (x1 + c, y1),
                (x1, y1 - c),
            ]
            .iter()
            .map(|&(x, y)| body.side_pt(x, y, s))
            .collect();
            patch(&mut vm.glass, &q, Vec3::Z * s, 0.004);
        }
    }

    let wheels = vm.wheels;
    let b = &mut vm.body;
    wheels_and_wells(b, VehicleKind::Berta, paint, ra, 0.22, wheels);

    // The V: white above a V from the front corners (at the two-tone line) down to the
    // middle of the front panel.
    let front = ring(&body.at(2.09));
    let tip = Vec3::new(2.09, 0.66, 0.0);
    b.colour = WHITE;
    for s in [-1.0f32, 1.0] {
        let mut pts = vec![tip];
        pts.extend((2..CROWN + 1).map(|i| front[if s > 0.0 { i } else { RING - 1 - i }]));
        pts.dedup();
        patch(b, &pts, Vec3::X, 0.004);
    }
    // Split windscreen: the centre bar.
    let (p0, p1) = (ring(&body.at(2.0))[CROWN], ring(&body.at(1.87))[CROWN]);
    let n = (p1 - p0).cross(Vec3::Z).normalize();
    let n = if n.x < 0.0 { -n } else { n };
    b.colour = WHITE;
    b.prism(p0 + n * 0.01, p1 + n * 0.01, 0.022);

    // Peak: the roof front overhangs the split screen a little.
    let peak_base = ring(&body.at(1.80));
    let fwd = Vec3::new(0.13, -0.035, 0.0);
    b.colour = WHITE;
    for i in BELT + 1..RING - BELT - 2 {
        let (a, c) = (peak_base[i], peak_base[i + 1]);
        // Deepest in the middle, running out at the corners.
        let taper = |p: Vec3| fwd * (1.0 - 0.7 * (p.z / 0.8).powi(2)).max(0.2);
        let (a2, c2) = (a + taper(a), c + taper(c));
        let (a3, c3) = (
            a + Vec3::new(0.0, -0.06, 0.0),
            c + Vec3::new(0.0, -0.06, 0.0),
        );
        b.quad(a, c, c2, a2, None);
        b.quad(a2, c2, c3, a3, None);
    }
    // Headlamps low on the front corners, indicators (rimmed, amber) above them.
    for s in [-1.0f32, 1.0] {
        lamp(
            b,
            Vec3::new(2.09, 0.86, s * 0.57),
            Vec3::X,
            0.085,
            LAMP,
            true,
            10,
        );
        let p = body.end_pt(1.10, s * 0.62, 1.0);
        lamp(b, p, Vec3::new(1.0, 0.0, s * 0.25), 0.04, AMBER, true, 8);
    }

    // Doors: cab doors both sides, double cargo doors on the right.
    b.colour = shade(WHITE, 0.55);
    for s in [-1.0f32, 1.0] {
        // (the cab door over the front wheel: its rear edge from the arch up)
        let mut xs = vec![(1.92, 0.27), (0.92, 0.74)];
        if s > 0.0 {
            xs.extend([(0.86, 0.74), (0.40, 0.27), (-0.06, 0.27)]);
        }
        for (x, y0) in xs {
            let pts: Vec<Vec3> = [y0, 0.70f32.max(y0 + 0.02), 1.02, 1.15]
                .iter()
                .map(|&y| body.side_pt(x, y, s))
                .collect();
            line(b, &pts, Vec3::Z * s, 0.010);
        }
    }
    b.colour = CHROME;
    for s in [-1.0f32, 1.0] {
        let p = body.side_pt(1.00, 1.08, s);
        b.cuboid(
            p + Vec3::Z * s * 0.003,
            Vec3::new(0.05, 0.012, 0.010),
            Quat::IDENTITY,
        );
    }

    // Louvred air intakes on the upper rear quarters.
    b.colour = DARK;
    for s in [-1.0f32, 1.0] {
        for i in 0..7 {
            let x = -1.42 - 0.042 * i as f32;
            let (a, c) = (body.side_pt(x, 1.40, s), body.side_pt(x - 0.03, 1.62, s));
            let (a2, c2) = (
                body.side_pt(x - 0.018, 1.40, s),
                body.side_pt(x - 0.048, 1.62, s),
            );
            patch(b, &[a, a2, c2, c], Vec3::Z * s, 0.004);
        }
    }

    // Back: white above the two-tone line, engine lid outline, tail lamps, plate.
    let xb = -2.10;
    let back = ring(&body.at(xb));
    b.colour = WHITE;
    let mut upper: Vec<Vec3> = (2..RING - 2).map(|i| back[i]).collect();
    upper.dedup();
    patch(b, &upper, -Vec3::X, 0.004);
    b.colour = shade(paint, 0.6);
    let corners = [
        Vec3::new(xb, 0.50, -0.46),
        Vec3::new(xb, 0.50, 0.46),
        Vec3::new(xb, 0.98, 0.46),
        Vec3::new(xb, 0.98, -0.46),
        Vec3::new(xb, 0.50, -0.46),
    ];
    line(b, &corners, -Vec3::X, 0.012);
    b.colour = CHROME;
    b.cuboid(
        Vec3::new(xb - 0.012, 0.90, 0.0),
        Vec3::new(0.012, 0.015, 0.06),
        Quat::IDENTITY,
    );
    for s in [-1.0f32, 1.0] {
        lamp(
            b,
            Vec3::new(xb, 1.00, s * 0.62),
            -Vec3::X,
            0.045,
            RED,
            true,
            8,
        );
    }
    b.colour = PLATE;
    b.cuboid(
        Vec3::new(xb - 0.006, 0.62, 0.0),
        Vec3::new(0.006, 0.055, 0.16),
        Quat::IDENTITY,
    );

    // Simple painted bumpers.
    let grey = [0.78, 0.79, 0.80, 1.0];
    for x in [2.14f32, -2.14] {
        let h = 0.04;
        let xe = x - x.signum() * h;
        let xc = x - x.signum() * 0.16;
        bumper(
            b,
            &[
                Vec3::new(xc, 0.44, -0.82),
                Vec3::new(xe, 0.44, -0.70),
                Vec3::new(xe, 0.44, 0.70),
                Vec3::new(xc, 0.44, 0.82),
            ],
            h,
            grey,
        );
    }
}

// ---- The driven bus --------------------------------------------------------------------
//
// The bus a player drives (`cars::bus`) is drawn from its model file; this is the body it has
// in code, for the tests alone: the hash of its mesh is recorded, and the physics' skin points
// and the contact outline were measured on it. It goes with the other builders and their hashes
// (stage 4 of the cars from files). `BUS_SILL` is the contact outline's too, and stays.
//
// It is the parked van's shape and size, built again by a builder of its own for where it is
// seen close: clear glass all round, the panes in rubber surrounds with rounded corners, a
// rounded front panel with the two-tone V pressed into it, the split screen's centre pillar,
// the cab doors' and the side doors' shut lines, mirrors, wipers, and what shows under it: the
// floor, the engine and its silencer behind the rear axle.

/// The driven bus's sills' underside over the model's ground [m]: 0.300 m over the road
/// on the physics' wheels, which stand 14 mm lower than the model's (the tyres'
/// deflection under the car). Basis: the physics' sill contact points
/// (`assets/cars/bus/car.ron`: its sill nodes at 0.300 m, an estimate there); the parked
/// van's sills are drawn at 0.24 m.
pub const BUS_SILL: f32 = 0.314;
/// The bus's wheel arch radius [m] (the parked van's).
#[cfg(test)]
const BUS_ARCH: f32 = 0.39;
/// The side windows along the length (front edge, back edge) [m]: the cab door's, the two
/// side doors' (the right side's; the left side has the same panes in a plain panel), the
/// last one. The parked van's.
#[cfg(test)]
const BUS_WINDOWS: [(f32, f32); 4] = [(1.82, 1.00), (0.80, 0.02), (-0.10, -0.80), (-0.90, -1.32)];
/// The screen's foot and top, the rear window's top and foot, along the length [m].
#[cfg(test)]
const BUS_SCREEN: (f32, f32) = (2.0, 1.87);
#[cfg(test)]
const BUS_REAR_WINDOW: (f32, f32) = (-1.99, -2.04);
/// The side panes' lower and upper edges, and the height of the two-tone line [m].
#[cfg(test)]
const BUS_PANE: (f32, f32) = (1.20, 1.70);
#[cfg(test)]
const BUS_SPLIT: f32 = 1.02;
/// The window sills' height (the shell's belt) [m].
#[cfg(test)]
const BUS_BELT: f32 = 1.15;
/// The front panel: where its outline stands along the length, how far its middle
/// stands out ahead of that (a rounded panel, an estimate by eye: no drawing was
/// measured), and the height of the V's tip [m].
#[cfg(test)]
const BUS_NOSE: f32 = 2.09;
#[cfg(test)]
const BUS_NOSE_BULGE: f32 = 0.045;
#[cfg(test)]
const BUS_V_TIP: f32 = 0.58;
/// The rear window's half width [m] (the shell's top band there is wider).
#[cfg(test)]
const BUS_REAR_PANE: f32 = 0.50;
/// The split screen's centre pillar's half width [m].
#[cfg(test)]
const BUS_SCREEN_PILLAR: f32 = 0.028;
/// The panes' rubber surrounds on the driven bus.
#[cfg(test)]
const BUS_RUBBER: [f32; 4] = [0.035, 0.035, 0.04, 1.0];
/// The bumpers' paint (the parked van's).
#[cfg(test)]
const BUS_BUMPER: [f32; 4] = [0.78, 0.79, 0.80, 1.0];

/// The driven bus's glass: clear in the model (`PIERA_CLEAR_GLASS`) with a faint grey-green
/// tint in the material, about a fifth opaque (an estimate by eye, a little clearer than
/// the saloon's: plain flat panes of the early 1960s), so the cabin, the benches and the
/// far windows show through.
#[cfg(test)]
pub const BUS_GLASS_TINT: GlassTint = GlassTint {
    solid: Color::srgba(0.58, 0.68, 0.66, 0.34 * 0.62),
    see_through: Color::srgba(0.58, 0.68, 0.66, 0.34 * 0.15),
};

/// The driven bus's shell: the parked van's sections with the sills at `BUS_SILL`, the
/// valances under the bumpers at the physics' panel feet (0.40 m), and a front that
/// rounds in more gently to the front panel's outline.
#[cfg(test)]
fn bus_shell() -> Body {
    let sp = spec(VehicleKind::Berta);
    let ([xf, xr], rw) = (sp.axle_x(), sp.axle_height());
    let k = |x: f32, yb: f32, ytop: f32, hw: f32, hwt: f32, ct: f32| Sec {
        x,
        yb,
        ysplit: BUS_SPLIT,
        ybelt: BUS_BELT,
        ytop,
        hwb: hw - 0.03,
        hw,
        hwbelt: hw - 0.01,
        hwt,
        cb: 0.06,
        ct,
        crown: 0.01,
        soft: 0.0,
    };
    Body {
        keys: vec![
            k(BUS_NOSE, 0.40, 1.15, 0.70, 0.66, 0.05),
            k(2.060, 0.37, 1.20, 0.80, 0.75, 0.06),
            k(BUS_SCREEN.0, 0.34, 1.23, 0.84, 0.79, 0.06),
            k(BUS_SCREEN.1, BUS_SILL, 1.79, 0.848, 0.79, 0.11),
            k(1.760, BUS_SILL, 1.915, 0.848, 0.79, 0.14),
            k(1.600, BUS_SILL, 1.93, 0.848, 0.79, 0.14),
            k(-1.700, BUS_SILL, 1.93, 0.848, 0.79, 0.14),
            k(-1.880, BUS_SILL, 1.88, 0.848, 0.79, 0.14),
            k(BUS_REAR_WINDOW.0, 0.34, 1.70, 0.848, 0.79, 0.12),
            k(BUS_REAR_WINDOW.1, 0.37, 1.30, 0.83, 0.78, 0.06),
            k(-2.100, 0.40, 1.18, 0.74, 0.70, 0.05),
        ],
        arches: vec![(xf, BUS_ARCH, rw), (xr, BUS_ARCH, rw)],
    }
}

/// The lowest and highest point of a section's outline at lateral `z` [m].
#[cfg(test)]
fn ring_span(r: &[Vec3; RING], z: f32) -> (f32, f32) {
    let z = z.abs().min(r[2].z);
    let at = |a: Vec3, b: Vec3| {
        if (a.z - b.z).abs() < 1e-6 {
            a.y.max(b.y)
        } else {
            a.y + (b.y - a.y) * (z - a.z) / (b.z - a.z)
        }
    };
    let lo = if z <= r[0].z {
        r[0].y
    } else if z <= r[1].z {
        at(r[0], r[1])
    } else {
        at(r[1], r[2])
    };
    let mut hi = r[CROWN].y;
    for i in 2..CROWN {
        let (a, b) = (r[i], r[i + 1]);
        if z <= a.z && z >= b.z && a.z > b.z {
            hi = at(a, b);
            break;
        }
    }
    (lo, hi.max(lo))
}

/// The bus's front panel: a point of it at height `y` and lateral `z`, on the rounded
/// surface that stands out from the front section's outline (`BUS_NOSE_BULGE` in the
/// middle, nothing at the outline).
#[cfg(test)]
fn bus_nose_pt(front: &[Vec3; RING], y: f32, z: f32) -> Vec3 {
    let (lo, hi) = ring_span(front, z);
    let y = y.clamp(lo, hi);
    let t = if hi - lo > 1e-4 {
        (y - lo) / (hi - lo)
    } else {
        0.0
    };
    let across = 1.0 - (z / front[2].z).powi(2);
    let x = BUS_NOSE + BUS_NOSE_BULGE * across.max(0.0) * (1.0 - (2.0 * t - 1.0).powi(2));
    Vec3::new(x, y, z)
}

/// The V's height on the front panel at lateral `z` [m]: from its tip on the centre line
/// up to the two-tone line at the panel's corners.
#[cfg(test)]
fn bus_v(front: &[Vec3; RING], z: f32) -> f32 {
    let u = (z.abs() / front[2].z).min(1.0);
    BUS_V_TIP + (BUS_SPLIT - BUS_V_TIP) * u.powf(0.85)
}

/// The driven bus's body (`build_driven_bus`).
#[cfg(test)]
fn bus_body(vm: &mut VehicleMesh, paint: [f32; 4]) {
    let sp = spec(VehicleKind::Berta);
    let ([xf, xr], rw) = (sp.axle_x(), sp.axle_height());
    let ra = BUS_ARCH;
    let body = bus_shell();
    let under = shade(paint, 0.55);
    let fill = move |band: Band, x: f32, _y: f32| match band {
        Band::Green if in_any(x, &BUS_WINDOWS) => Fill::Glass,
        Band::Top if in_any(x, &[BUS_SCREEN, BUS_REAR_WINDOW]) => Fill::Glass,
        Band::Lower => Fill::Paint(paint),
        Band::Under => Fill::Paint(under),
        Band::Bottom => Fill::Skip,
        _ => Fill::Paint(WHITE),
    };
    let stations: Vec<f32> = BUS_WINDOWS.iter().flat_map(|w| [w.0, w.1]).collect();
    let n0 = vm.body.pos.len();
    body.loft(vm, &stations, &fill, Fill::Skip, Fill::Paint(paint));
    let n1 = vm.body.pos.len();
    smooth_panels(&mut vm.body, &body, n0..n1, 38.0, [xf, xr], ra);
    bus_underside(vm, &body, xf, xr, rw, ra);
    let b = &mut vm.body;

    // ---- The front panel: rounded, the paint below the V and white above it. ----------
    let front = ring(&body.at(BUS_NOSE));
    // (Columns at the outline's own corners and two between; in each, the outline's
    // foot, the V and the outline's top: the panel stands out most along the V.)
    let mut zs: Vec<f32> = [0.0f32, 0.30]
        .into_iter()
        .chain(front[..CROWN].iter().map(|p| p.z))
        .collect();
    zs.sort_by(|a, b| a.total_cmp(b));
    zs.dedup_by(|a, b| (*a - *b).abs() < 0.02);
    let column = |z: f32| -> [Vec3; 3] {
        let (lo, hi) = ring_span(&front, z);
        let v = bus_v(&front, z).clamp(lo, hi);
        [lo, v, hi].map(|y| bus_nose_pt(&front, y, z))
    };
    let c0 = b.pos.len();
    let inside = Vec3::new(1.0, 0.8, 0.0);
    for s in [-1.0f32, 1.0] {
        for w in zs.windows(2) {
            let (p, q) = (column(s * w[0]), column(s * w[1]));
            for i in 0..2 {
                b.colour = if i == 0 { paint } else { WHITE };
                b.quad(p[i], q[i], q[i + 1], p[i + 1], Some(inside));
            }
        }
    }
    let c1 = b.pos.len();
    smooth_normals_grouped(b, c0..c1, 50.0, &|p| {
        // (The paint and the white apart, so the V stays a crisp line.)
        let v = p.iter().map(|q| q.y - bus_v(&front, q.z)).sum::<f32>();
        Some(u8::from(v > 0.0))
    });
    // The V's pressed edge.
    b.colour = shade(WHITE, 0.72);
    for s in [-1.0f32, 1.0] {
        let pts: Vec<Vec3> = zs
            .iter()
            .map(|&z| bus_nose_pt(&front, bus_v(&front, z), s * z))
            .collect();
        line_lifted(b, &pts, Vec3::X, 0.012, 0.003);
    }
    // Round headlamps in bright rims under the V's arms, amber indicators over them; a
    // blank plate on the bumper.
    for s in [-1.0f32, 1.0] {
        let p = bus_nose_pt(&front, 0.83, s * 0.56);
        // (Set a little into the panel, so that the bumper stays the foremost part.)
        lamp(b, p - Vec3::X * 0.012, Vec3::X, 0.08, LAMP, true, 8);
        let p = bus_nose_pt(&front, 1.085, s * 0.60);
        lamp_rimmed(
            b,
            p - Vec3::X * 0.02,
            Vec3::new(1.0, 0.0, s * 0.2),
            0.036,
            AMBER,
            1.25,
            6,
        );
    }

    // ---- The side windows: each pane in its frame (the sill below, the rail above, the
    // corners filled) and its rubber surround; the cab doors' quarter lights. -----------
    let (py0, py1) = BUS_PANE;
    let c = 0.055;
    for s in [-1.0f32, 1.0] {
        let out = Vec3::Z * s;
        for (i, &(x0, x1)) in BUS_WINDOWS.iter().enumerate() {
            let top = |x: f32| {
                let r = ring(&body.at(x));
                Vec3::new(x, r[BELT + 1].y, r[BELT + 1].z * s)
            };
            // (The frame's faces 8 mm off the skin: the lofted glass under them is not flat
            // near the screen, where the roof's edge climbs.)
            let at = |x: f32, y: f32| body.side_pt(x, y, s) + out * 0.008;
            b.colour = WHITE;
            let o = Some(Vec3::new(0.5 * (x0 + x1), 1.4, 0.0));
            b.quad(
                at(x0, BUS_BELT),
                at(x1, BUS_BELT),
                at(x1, py0),
                at(x0, py0),
                o,
            );
            b.quad(
                at(x0, py1),
                at(x1, py1),
                top(x1) + out * 0.008,
                top(x0) + out * 0.008,
                o,
            );
            // (The rubber: a strip round the pane, filled in at the corners.)
            b.colour = BUS_RUBBER;
            for (x, dx) in [(x0, -c), (x1, c)] {
                for (y, dy) in [(py0, c), (py1, -c)] {
                    b.tri(at(x, y), at(x + dx, y), at(x, y + dy), o);
                }
            }
            let outline = [(x1, py0), (x0, py0), (x0, py1), (x1, py1), (x1, py0)]
                .map(|(x, y)| body.side_pt(x, y, s));
            // (13 mm off the skin: well clear of the frame's faces.)
            line_lifted(b, &outline, out, 0.014, 0.013);
            if i == 0 {
                // The quarter light's upright.
                b.colour = CHROME;
                line_lifted(
                    b,
                    &[body.side_pt(1.58, py0, s), body.side_pt(1.58, py1, s)],
                    out,
                    0.012,
                    0.013,
                );
            }
        }
    }

    // ---- The split screen: the centre pillar, the panes' rubber, the wipers; the roof's
    // front edge standing out over it. ---------------------------------------------------
    let (sx0, sx1) = BUS_SCREEN;
    let (foot, head) = (ring(&body.at(sx0)), ring(&body.at(sx1)));
    let n = (head[CROWN] - foot[CROWN]).cross(Vec3::Z).normalize();
    let n = if n.x < 0.0 { -n } else { n };
    b.colour = WHITE;
    let hp = BUS_SCREEN_PILLAR;
    b.cuboid(
        0.5 * (foot[CROWN] + head[CROWN]) + n * 0.004,
        Vec3::new(0.5 * (head[CROWN] - foot[CROWN]).length() + 0.01, 0.012, hp),
        Quat::from_rotation_arc(Vec3::X, (head[CROWN] - foot[CROWN]).normalize()),
    );
    b.colour = BUS_RUBBER;
    for s in [-1.0f32, 1.0] {
        let (f, h) = (foot[CROWN - 1], head[CROWN - 1]);
        let (f, h) = (Vec3::new(f.x, f.y, f.z * s), Vec3::new(h.x, h.y, h.z * s));
        let (fc, hc) = (
            body.top_pt(sx0, s * (hp + 0.007)),
            body.top_pt(sx1, s * (hp + 0.007)),
        );
        line(b, &[fc, f, h, hc, fc], n, 0.016);
    }
    b.colour = DARK;
    // (Parked: each blade lying along its pane's foot from its spindle near the middle.)
    for s in [-1.0f32, 1.0] {
        let lift = n * 0.012;
        let (p, q) = (
            body.top_pt(sx0 - 0.004, s * 0.10),
            body.top_pt(sx0 - 0.006, s * 0.54),
        );
        b.prism(p + lift, q + lift, 0.006);
    }
    let peak_base = ring(&body.at(1.80));
    let fwd = Vec3::new(0.13, -0.035, 0.0);
    b.colour = WHITE;
    for i in BELT + 1..RING - BELT - 2 {
        let (a, c) = (peak_base[i], peak_base[i + 1]);
        // Deepest in the middle, running out at the corners.
        let taper = |p: Vec3| fwd * (1.0 - 0.7 * (p.z / 0.8).powi(2)).max(0.2);
        let (a2, c2) = (a + taper(a), c + taper(c));
        // (Its underside back to the screen's top edge on the skin: it stays outside.)
        let (a3, c3) = (
            head[i] + Vec3::new(0.0, 0.006, 0.0),
            head[i + 1] + Vec3::new(0.0, 0.006, 0.0),
        );
        b.quad(a, c, c2, a2, None);
        b.quad(a2, c2, c3, a3, None);
    }
    // The rain gutter along the roof's edge.
    b.colour = shade(WHITE, 0.80);
    for s in [-1.0f32, 1.0] {
        let pts: Vec<Vec3> = [1.76f32, 1.60, -1.70, -1.88]
            .iter()
            .map(|&x| {
                let r = ring(&body.at(x));
                Vec3::new(x, r[BELT + 1].y, r[BELT + 1].z * s)
            })
            .collect();
        // (Clear of the window frames' faces under it.)
        line_lifted(b, &pts, Vec3::new(0.0, 0.3, s), 0.016, 0.012);
    }

    // ---- Doors: the cab doors (their rear edge from the arch up, their sill), the two
    // side doors on the right with the handle where they meet; mirrors on their stalks. --
    b.colour = shade(WHITE, 0.50);
    let roof_y = |x: f32| ring(&body.at(x))[BELT + 1].y;
    for s in [-1.0f32, 1.0] {
        let mut cuts = vec![(1.865f32, 0.44f32), (0.92, 0.70)];
        if s > 0.0 {
            cuts.extend([
                (0.86, 0.70),
                (-0.04, BUS_SILL + 0.03),
                (-0.85, BUS_SILL + 0.03),
            ]);
        }
        for (x, y0) in cuts {
            let pts: Vec<Vec3> = [y0, BUS_SPLIT, BUS_BELT, roof_y(x)]
                .iter()
                .map(|&y| body.side_pt(x, y, s))
                .collect();
            line(b, &pts, Vec3::Z * s, 0.010);
        }
        // (The cab door's lower edge ahead of the arch, the side doors' along the sill.)
        let mut sills = vec![(1.865f32, 1.55f32, 0.44f32)];
        if s > 0.0 {
            sills.push((0.72, -0.85, BUS_SILL + 0.04));
        }
        for (x0, x1, y) in sills {
            line(
                b,
                &[body.side_pt(x0, y, s), body.side_pt(x1, y, s)],
                Vec3::Z * s,
                0.010,
            );
        }
    }
    b.colour = CHROME;
    for s in [-1.0f32, 1.0] {
        let mut at = vec![1.00f32];
        if s > 0.0 {
            at.push(0.03);
        }
        for x in at {
            let p = body.side_pt(x, 1.08, s);
            b.cuboid(
                p + Vec3::Z * s * 0.006,
                Vec3::new(0.05, 0.011, 0.009),
                Quat::IDENTITY,
            );
        }
        let root = body.side_pt(1.84, 1.22, s);
        let head = root + Vec3::new(0.05, 0.16, s * 0.15);
        b.prism(root, head, 0.006);
        cylinder(
            b,
            head + Vec3::new(-0.012, 0.0, 0.0),
            Vec3::X,
            0.024,
            0.062,
            6,
        );
    }

    // ---- Louvred air intakes on the upper rear quarters. --------------------------------
    b.colour = DARK;
    for s in [-1.0f32, 1.0] {
        for i in 0..6 {
            let x = -1.42 - 0.048 * i as f32;
            let p = |x: f32, y: f32| body.side_pt(x, y, s) + Vec3::Z * s * 0.004;
            b.quad(
                p(x, 1.40),
                p(x - 0.018, 1.40),
                p(x - 0.048, 1.62),
                p(x - 0.03, 1.62),
                Some(Vec3::new(x, 1.5, 0.0)),
            );
        }
    }

    // ---- The back: white above the two-tone line, the rear window's pane in its rubber,
    // the engine lid with its handle and a blank plate under a lamp, the tail lamps. ------
    let xb = -2.10;
    let back = ring(&body.at(xb));
    b.colour = WHITE;
    let mut upper: Vec<Vec3> = (2..RING - 2).map(|i| back[i]).collect();
    upper.dedup();
    patch(b, &upper, -Vec3::X, 0.003);
    let (rx0, rx1) = BUS_REAR_WINDOW;
    let rn = (body.top_pt(rx0, 0.0) - body.top_pt(rx1, 0.0))
        .cross(Vec3::Z)
        .normalize();
    let rn = if rn.x > 0.0 { -rn } else { rn };
    for s in [-1.0f32, 1.0] {
        let edge = |x: f32| {
            let r = ring(&body.at(x));
            Vec3::new(x, r[CROWN - 1].y, r[CROWN - 1].z * s)
        };
        let pane = |x: f32| body.top_pt(x, s * BUS_REAR_PANE);
        b.colour = WHITE;
        b.quad(
            pane(rx0) + rn * 0.002,
            edge(rx0) + rn * 0.002,
            edge(rx1) + rn * 0.002,
            pane(rx1) + rn * 0.002,
            Some(Vec3::new(-1.0, 1.4, 0.0)),
        );
    }
    b.colour = BUS_RUBBER;
    let pane: Vec<Vec3> = [
        (rx0, 1.0f32),
        (rx1, 1.0),
        (rx1, -1.0),
        (rx0, -1.0),
        (rx0, 1.0),
    ]
    .iter()
    .map(|&(x, s)| body.top_pt(x, s * BUS_REAR_PANE))
    .collect();
    line(b, &pane, rn, 0.016);
    b.colour = shade(paint, 0.6);
    let lid = [
        Vec3::new(xb, 0.50, -0.46),
        Vec3::new(xb, 0.50, 0.46),
        Vec3::new(xb, 0.98, 0.46),
        Vec3::new(xb, 0.98, -0.46),
        Vec3::new(xb, 0.50, -0.46),
    ];
    line(b, &lid, -Vec3::X, 0.012);
    // (The hatch over the lid: its lower edge across the panel.)
    b.colour = shade(WHITE, 0.50);
    // (Clear of the white panel's face, which stands 3 mm off the outline.)
    line_lifted(
        b,
        &[Vec3::new(xb, 1.09, -0.58), Vec3::new(xb, 1.09, 0.58)],
        -Vec3::X,
        0.010,
        0.007,
    );
    b.colour = CHROME;
    b.cuboid(
        Vec3::new(xb - 0.012, 0.90, 0.0),
        Vec3::new(0.012, 0.015, 0.06),
        Quat::IDENTITY,
    );
    for s in [-1.0f32, 1.0] {
        lamp_rimmed(
            b,
            Vec3::new(xb, 0.97, s * 0.62),
            -Vec3::X,
            0.05,
            RED,
            1.18,
            6,
        );
    }
    b.colour = PLATE;
    let pl = |y: f32, z: f32| Vec3::new(xb - 0.006, 0.66 + y, z);
    b.quad(
        pl(-0.055, -0.16),
        pl(-0.055, 0.16),
        pl(0.055, 0.16),
        pl(0.055, -0.16),
        Some(Vec3::ZERO),
    );
    b.colour = shade(paint, 0.8);
    b.cuboid(
        Vec3::new(xb - 0.014, 0.745, 0.0),
        Vec3::new(0.014, 0.018, 0.07),
        Quat::IDENTITY,
    );

    // ---- Painted bumpers, a blank plate on the front one. -----------------------------
    for x in [2.14f32, -2.14] {
        let h = 0.04;
        let xe = x - x.signum() * h;
        let xc = x - x.signum() * 0.16;
        bumper(
            b,
            &[
                Vec3::new(xc, 0.44, -0.82),
                Vec3::new(xe, 0.44, -0.70),
                Vec3::new(xe, 0.44, 0.70),
                Vec3::new(xc, 0.44, 0.82),
            ],
            h,
            BUS_BUMPER,
        );
        // (Their ends closed.)
        for s in [-1.0f32, 1.0] {
            let e = Vec3::new(xc, 0.44, s * 0.82);
            b.quad(
                e + Vec3::new(0.0, -h, -0.03),
                e + Vec3::new(0.0, h, -0.03),
                e + Vec3::new(0.0, h, 0.03),
                e + Vec3::new(0.0, -h, 0.03),
                Some(Vec3::new(x, 0.44, 0.0)),
            );
        }
    }
    b.colour = PLATE;
    let pl = |y: f32, z: f32| Vec3::new(2.144, 0.44 + y, z);
    b.quad(
        pl(-0.038, -0.15),
        pl(-0.038, 0.15),
        pl(0.038, 0.15),
        pl(0.038, -0.15),
        Some(Vec3::ZERO),
    );
}

/// The top of the bus's engine and gearbox as drawn under the tail, over the model's
/// ground [m]: the rear well's dark box and the deck in the cabin begin above it.
#[cfg(test)]
const BUS_ENGINE_TOP: f32 = 0.60;

/// Under the driven bus: the dark wells between the wheels (the rear one above the swing
/// axles' travel; open at the top, under the cabin's floor), the floor from the front
/// panel's foot to the rear axle, and behind the
/// axle what hangs under the tail: the gearbox between the wheels and the flat engine
/// behind it, their undersides where the physics has its contact points for them (0.34
/// and 0.25 m over the road: `assets/cars/bus/car.ron`), the silencer across under the
/// rear panel and its tailpipe on the right.
#[cfg(test)]
fn bus_underside(vm: &mut VehicleMesh, body: &Body, xf: f32, xr: f32, rw: f32, ra: f32) {
    let sp = spec(VehicleKind::Berta);
    let hz = 0.5 * sp.track[0] - 0.5 * sp.tyre_section - 0.02;
    let b = &mut vm.body;
    // (The dark box between each pair of wheels without its top: the cabin's floor is
    // lower than the arches' tops, and the box's top would stand in the cabin.)
    b.colour = DARK;
    for (xa, y0) in [(xf, BUS_SILL + 0.01), (xr, BUS_ENGINE_TOP)] {
        let (x0, x1, y1) = (xa - 0.95 * ra, xa + 0.95 * ra, rw + ra - 0.01);
        let mid = Vec3::new(xa, 0.5 * (y0 + y1), 0.0);
        let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        b.quad(
            p(x0, y0, -hz),
            p(x0, y0, hz),
            p(x1, y0, hz),
            p(x1, y0, -hz),
            Some(mid),
        );
        for s in [-1.0f32, 1.0] {
            b.quad(
                p(x0, y0, s * hz),
                p(x1, y0, s * hz),
                p(x1, y1, s * hz),
                p(x0, y1, s * hz),
                Some(mid),
            );
        }
        for x in [x0, x1] {
            b.quad(
                p(x, y0, -hz),
                p(x, y0, hz),
                p(x, y1, hz),
                p(x, y1, -hz),
                Some(mid),
            );
        }
    }
    let below = Vec3::new(0.0, 5.0, 0.0);
    let y = BUS_SILL + 0.006;
    // The panel under the cab, the floor between the arches, the bay's roof behind.
    b.quad(
        Vec3::new(2.06, 0.385, -0.70),
        Vec3::new(2.06, 0.385, 0.70),
        Vec3::new(xf + 0.95 * ra, y, 0.80),
        Vec3::new(xf + 0.95 * ra, y, -0.80),
        Some(Vec3::new(1.9, 5.0, 0.0)),
    );
    for (x0, x1, y) in [
        (xf - 0.95 * ra, xr + 0.95 * ra, y),
        (xr - 0.95 * ra, -2.05, BUS_ENGINE_TOP),
    ] {
        b.quad(
            Vec3::new(x0, y, -0.80),
            Vec3::new(x0, y, 0.80),
            Vec3::new(x1, y, 0.80),
            Vec3::new(x1, y, -0.80),
            Some(below),
        );
    }
    // Over each tyre, outboard of the well, a dark roof to the arch out to the skin.
    for xa in [xf, xr] {
        let ts = [-0.95f32, 0.0, 0.95];
        let edge = |t: f32| {
            let x = xa + ra * t;
            let r = ring(&body.at(x));
            (x, r[1].z - 0.004)
        };
        for w in ts.windows(2) {
            let ((x0, z0), (x1, z1)) = (edge(w[0]), edge(w[1]));
            for s in [-1.0f32, 1.0] {
                b.quad(
                    Vec3::new(x0, rw + ra - 0.01, s * hz),
                    Vec3::new(x1, rw + ra - 0.01, s * hz),
                    Vec3::new(x1, rw + ra - 0.01, s * z1),
                    Vec3::new(x0, rw + ra - 0.01, s * z0),
                    Some(below),
                );
            }
        }
    }
    // The walls of the bay between the rear wheels and behind them, from the floor's
    // height up to the bay's roof, and the inner wheelhouse beside each rear wheel (the
    // half-axles and the dampers pass through it), so that the arches do not show the
    // road on the far side.
    for s in [-1.0f32, 1.0] {
        b.quad(
            Vec3::new(xr - 0.95 * ra, y, s * hz),
            Vec3::new(xr + 0.95 * ra, y, s * hz),
            Vec3::new(xr + 0.95 * ra, BUS_ENGINE_TOP, s * hz),
            Vec3::new(xr - 0.95 * ra, BUS_ENGINE_TOP, s * hz),
            Some(Vec3::new(xr, 0.45, 0.0)),
        );
        for x in [xr + 0.95 * ra, xr - 0.95 * ra] {
            b.quad(
                Vec3::new(x, y, s * 0.32),
                Vec3::new(x, y, s * hz),
                Vec3::new(x, BUS_ENGINE_TOP, s * hz),
                Vec3::new(x, BUS_ENGINE_TOP, s * 0.32),
                Some(Vec3::new(xr, 0.4, 0.0)),
            );
        }
    }
    // Gearbox and final drive between the wheels, the flat engine behind as one block.
    // (0.250 m over the road on the physics' wheels, which stand 14 mm lower.)
    let lowest = 0.264;
    b.colour = shade(DARK, 1.5);
    b.cuboid(
        Vec3::new(xr + 0.12, 0.46, 0.0),
        Vec3::new(0.30, 0.11, 0.11),
        Quat::IDENTITY,
    );
    b.cuboid(
        Vec3::new(xr - 0.50, 0.5 * (lowest + 0.56), 0.0),
        Vec3::new(0.21, 0.5 * (0.56 - lowest), 0.36),
        Quat::IDENTITY,
    );
    // The silencer across under the rear panel, the tailpipe out on the right.
    b.colour = shade(DARK, 1.9);
    cylinder(b, Vec3::new(-2.00, 0.34, -0.33), Vec3::Z, 0.66, 0.062, 6);
    b.colour = CHROME;
    b.prism(
        Vec3::new(-2.00, 0.31, 0.36),
        Vec3::new(-2.13, 0.30, 0.40),
        0.017,
    );
}

/// The driven bus (`cars::bus`): the parked van's shape as a body of its own on the
/// physics' wheels, with clear glass all round (see the notes above). The parked vans are
/// untouched.
#[cfg(test)]
pub fn build_driven_bus(colour: usize) -> VehicleMesh {
    let mut vm = new_mesh(false);
    vm.glass.colour = PIERA_CLEAR_GLASS;
    vm.tint = BUS_GLASS_TINT;
    bus_body(&mut vm, PALETTE[colour % PALETTE.len()].1);
    vm
}

// ---- Shared pieces of the later cars -----------------------------------------------------

const SATIN_BLACK: [f32; 4] = [0.055, 0.055, 0.06, 1.0];
const MATT_BLACK: [f32; 4] = [0.075, 0.075, 0.08, 1.0];
const FABRIC: [f32; 4] = [0.17, 0.17, 0.18, 1.0];
/// The hatchback's satin-black tail panel (a shade lighter than the glass in it).
const TAILGATE: [f32; 4] = [0.15, 0.15, 0.16, 1.0];

/// Disc radius and colour of a kind's wheels.
fn wheel_style(kind: VehicleKind, paint: [f32; 4]) -> (f32, [f32; 4]) {
    match kind {
        VehicleKind::Piera => (0.15, [0.90, 0.88, 0.80, 1.0]),
        VehicleKind::Berta => (0.19, shade(paint, 0.85)),
        VehicleKind::Paciosa => (0.17, shade(paint, 0.85)),
        VehicleKind::Codamozza => (0.165, [0.80, 0.80, 0.78, 1.0]),
        VehicleKind::Lepre => (0.17, [0.82, 0.82, 0.80, 1.0]),
        // Small plain steel wheels in tall off-road tyres.
        VehicleKind::Camoscio => (0.150, [0.66, 0.67, 0.68, 1.0]),
        // White 13-inch racing wheels (the rim's lip).
        VehicleKind::Peperina => (0.195, PEPERINA_WHITE),
    }
}

/// One wheel of a vehicle as its own part, in its own frame: centred on the axle at the
/// origin, axle along Z, the outer face towards `side` (+1 right, -1 left); `paint` the
/// body colour (the discs of some kinds take it). The props merge the four into the body
/// at `VehicleSpec::wheel_centres` (`build`).
pub fn wheel_part(kind: VehicleKind, paint: [f32; 4], side: f32) -> MeshBuilder {
    let sp = spec(kind);
    let (r_rim, rim) = wheel_style(kind, paint);
    let mut b = MeshBuilder::new();
    if kind == VehicleKind::Camoscio {
        block_tyre(&mut b, side, sp.axle_height(), sp.tyre_section, r_rim, rim);
        return b;
    }
    if kind == VehicleKind::Peperina {
        // (closed on its inner face)
        slick_wheel(&mut b, side, sp.axle_height(), sp.tyre_section, r_rim, rim);
        return b;
    }
    let hub = match kind {
        VehicleKind::Piera => (0.40, 0.014),
        VehicleKind::Camoscio => (0.36, 0.02),
        _ => (0.62, 0.025),
    };
    wheel(
        &mut b,
        Vec3::ZERO,
        side,
        sp.axle_height(),
        sp.tyre_section,
        r_rim,
        rim,
        hub,
        // The city car's tyres are rounder (its shell is smooth shaded).
        if kind == VehicleKind::Piera { 14 } else { 10 },
    );
    if kind == VehicleKind::Lepre {
        // Four-spoke look: a darker cross on the pale disc.
        b.colour = shade(rim, 0.55);
        let c = Vec3::Z * side * (0.5 * sp.tyre_section - 0.006);
        for a in [0.0f32, std::f32::consts::FRAC_PI_2] {
            b.cuboid(
                c,
                Vec3::new(0.9 * r_rim, 0.014, 0.004),
                Quat::from_rotation_z(a + 0.4),
            );
        }
    }
    b
}

/// Copy `src` into `dst` moved by `offset`.
fn append_at(dst: &mut MeshBuilder, src: &MeshBuilder, offset: Vec3) {
    dst.pos
        .extend(src.pos.iter().map(|p| (Vec3::from(*p) + offset).to_array()));
    dst.nor.extend(src.nor.iter().copied());
    dst.col.extend(src.col.iter().copied());
}

/// The four wheels (`wheel_part`) at the spec's wheel centres (left out unless `wheels`),
/// and dark wells (from `y0` up) filling the arches of radius `ra` inside them.
fn wheels_and_wells(
    b: &mut MeshBuilder,
    kind: VehicleKind,
    paint: [f32; 4],
    ra: f32,
    y0: f32,
    wheels: bool,
) {
    let sp = spec(kind);
    let [xf, xr] = sp.axle_x();
    let rw = sp.axle_height();
    for (x, track) in [(xf, sp.track[0]), (xr, sp.track[1])] {
        wheel_well(
            b,
            x,
            ra,
            y0,
            rw + ra - 0.01,
            0.5 * track - 0.5 * sp.tyre_section - 0.01,
        );
    }
    if wheels {
        for c in sp.wheel_centres() {
            append_at(b, &wheel_part(kind, paint, c.z.signum()), c);
        }
    }
}

/// A bumper bar across an end at `x` (±), height `y`, half size `h`: straight across to
/// `zt`, wrapping back round the corners to `zc` at `back` m behind the end.
fn end_bumper(
    b: &mut MeshBuilder,
    x: f32,
    y: f32,
    h: f32,
    zt: f32,
    zc: f32,
    back: f32,
    colour: [f32; 4],
) {
    let sx = x.signum();
    let xe = x - sx * h;
    let (x1, x2) = (xe - sx * 0.35 * back, x - sx * back);
    let z1 = zt + 0.6 * (zc - zt);
    let pts = [
        Vec3::new(x2, y, -zc),
        Vec3::new(x1, y, -z1),
        Vec3::new(xe, y, -zt),
        Vec3::new(xe, y, zt),
        Vec3::new(x1, y, z1),
        Vec3::new(x2, y, zc),
    ];
    bumper(b, &pts, h, colour);
}

/// Door cut lines (side, from the sill to the window line) at the stations `xs`.
fn door_lines(b: &mut MeshBuilder, body: &Body, xs: &[f32], ys: &[f32], colour: [f32; 4]) {
    b.colour = colour;
    for s in [-1.0f32, 1.0] {
        for &x in xs {
            let pts: Vec<Vec3> = ys.iter().map(|&y| body.side_pt(x, y, s)).collect();
            line(b, &pts, Vec3::Z * s, 0.010);
        }
    }
}

/// Small chrome door handles at (x, y) on both sides.
fn handles(b: &mut MeshBuilder, body: &Body, at: &[(f32, f32)]) {
    b.colour = CHROME;
    for s in [-1.0f32, 1.0] {
        for &(x, y) in at {
            let p = body.side_pt(x, y, s);
            b.cuboid(
                p + Vec3::Z * s * 0.008,
                Vec3::new(0.045, 0.009, 0.009),
                Quat::IDENTITY,
            );
        }
    }
}

/// A flat patch on the front (`dir` 1) or back (-1) face following its shape: the quad
/// from (z0, y0) to (z1, y1), corners found on the body coming from that end.
fn end_patch(
    b: &mut MeshBuilder,
    body: &Body,
    z0: f32,
    z1: f32,
    y0: f32,
    y1: f32,
    dir: f32,
    lift: f32,
) {
    let p = |z: f32, y: f32| body.end_pt(y, z, dir);
    patch(
        b,
        &[p(z0, y0), p(z1, y0), p(z1, y1), p(z0, y1)],
        Vec3::X * dir,
        lift,
    );
}

// ---- 1970s mid-size saloon ------------------------------------------------------------

/// Two-door notchback. 4.27 × 1.70 × 1.36 m, wheelbase 2.58 m, 14-inch wheels (165 section, 0.59 m), track 1.42 m,
/// overhangs 0.76 / 0.93 m.
/// Three boxes: a long bonnet whose raised centre widens back to the screen and juts out
/// above a full-width black grille with a big rectangular lamp at each end and amber
/// indicators round the wing corners; slim wrapped chrome bumpers; an upright glasshouse
/// on thin pillars, one long door and a fixed quarter window before a thick
/// forward-leaning rear pillar; a crisp shoulder line, the hip kicking up over the rear
/// wheels; a flat boot deck shorter than the bonnet; wide horizontal tail lamps. About
/// half wear a black textured roof covering (`vinyl_roof`).
fn paciosa(vm: &mut VehicleMesh, paint: [f32; 4], vinyl: bool) {
    paciosa_with(vm, paint, vinyl, false)
}

/// The saloon's wheel arch radius [m].
const PACIOSA_ARCH: f32 = 0.335;

/// The saloon's shell: its key sections and wheel arches (the parked two-door and the
/// driven four-door share it).
fn paciosa_shell() -> Body {
    let sp = spec(VehicleKind::Paciosa);
    let ([xf, xr], rw) = (sp.axle_x(), sp.axle_height());
    let ra = PACIOSA_ARCH;
    // A crisp shoulder (hard crease at the widest point) from the wing to the tail.
    let k = |x: f32, yb: f32, ysplit: f32, ytop: f32, hw: f32, hwt: f32, crown: f32| Sec {
        x,
        yb,
        ysplit,
        ybelt: 0.875,
        ytop,
        hwb: hw - 0.035,
        hw,
        hwbelt: hw - 0.03,
        hwt,
        cb: 0.08,
        ct: 0.07,
        crown,
        soft: 0.0,
    };
    Body {
        keys: vec![
            // Nose: the bonnet's raised middle juts out above the grille.
            k(2.110, 0.42, 0.70, 0.790, 0.30, 0.24, 0.035),
            k(2.060, 0.40, 0.71, 0.790, 0.70, 0.62, 0.045),
            k(2.045, 0.17, 0.72, 0.790, 0.80, 0.70, 0.05),
            k(1.950, 0.14, 0.72, 0.800, 0.835, 0.73, 0.05),
            k(0.800, 0.14, 0.72, 0.860, 0.830, 0.73, 0.045),
            // Upright windscreen on thin pillars.
            k(0.580, 0.14, 0.72, 1.110, 0.830, 0.67, 0.02),
            k(0.330, 0.14, 0.72, 1.335, 0.830, 0.645, 0.015),
            k(-0.760, 0.14, 0.73, 1.335, 0.835, 0.645, 0.015),
            // Rear screen down to a flat boot; the hip kicks up and out over the wheel.
            k(-1.040, 0.14, 0.78, 1.150, 0.850, 0.67, 0.015),
            k(-1.330, 0.14, 0.80, 0.935, 0.850, 0.72, 0.02),
            k(-2.030, 0.17, 0.78, 0.905, 0.840, 0.73, 0.02),
            k(-2.110, 0.26, 0.74, 0.870, 0.780, 0.68, 0.01),
        ],
        arches: vec![(xf, ra, rw), (xr, ra, rw)],
    }
}

/// The driven saloon's sills' underside over the model's ground [m]: 25 mm over the
/// parked shell's 0.14 m. The driven body is put on the physics' loaded wheel centres,
/// 21 mm lower than the model's (`car_view`), so this puts the sills 0.144 m over the
/// road. Basis: assumed level with the lowest point under the front crossmember, 144 mm
/// (no published ground clearance or sill height was found); the physics' sill contact
/// points are at the same height by the same assumption
/// (her file's `contact`; `cars::paciosa`'s test holds the two together).
pub const PACIOSA_SILL: f32 = 0.165;

/// The driven saloon's shell: the parked one's (`paciosa_shell`) with the sills at
/// `PACIOSA_SILL`, the valances under the bumpers turned under (the lower edge rises from
/// the sill ahead of the front arch and behind the rear one to a short lip under each
/// bumper, where the parked shell drops a deep flat panel to the sill's height), and the
/// rear pillar one clean surface from the roof's end to the boot (without the parked
/// shell's section half-way down the rear window, which kinks it).
fn paciosa_shell_driven() -> Body {
    let mut body = paciosa_shell();
    let at = |keys: &[Sec], x: f32| keys.iter().position(|k| (k.x - x).abs() < 1e-4).unwrap();
    let k = &mut body.keys;
    let i = at(k, -1.040);
    k.remove(i);
    // (Two sections between the roof's end and the boot, on the straight line between
    // them: the pillar and the wing under it turn in three short steps, not one long
    // twisted panel.)
    let (r0, r1) = (k[i - 1], k[i]);
    for (n, x) in [-0.95f32, -1.14].into_iter().enumerate() {
        let mut sec = Sec::lerp(&r0, &r1, (r0.x - x) / (r0.x - r1.x));
        sec.x = x;
        k.insert(i + n, sec);
    }
    // The front: a lip under the bumper, the edge back down to the sill by the arch.
    let (a, b) = (at(k, 1.950), at(k, 0.800));
    let mut chin = Sec::lerp(&k[a], &k[b], (1.950 - 1.740) / (1.950 - 0.800));
    chin.x = 1.740;
    let lip = at(k, 2.045);
    k[lip].yb = 0.36;
    k[a].yb = 0.30;
    k.insert(b, chin);
    // The tail the same.
    let (a, b) = (at(k, -1.330), at(k, -2.030));
    let mut tuck = Sec::lerp(&k[a], &k[b], (1.620 - 1.330) / (2.030 - 1.330));
    tuck.x = -1.620;
    k[b].yb = 0.31;
    let last = at(k, -2.110);
    k[last].yb = 0.33;
    k.insert(b, tuck);
    for s in k.iter_mut() {
        s.yb = s.yb.max(PACIOSA_SILL);
        // Slimmer pillars and rails round the cabin: the roof's corner radius, of which
        // the pillar is the outer half, at six tenths of the parked shell's.
        if s.x < 0.80 + 1e-3 && s.x > -1.33 - 1e-3 {
            s.ct *= 0.6;
        }
    }
    body
}

/// The driven saloon's glass: clear in the model (`PIERA_CLEAR_GLASS`, as the driven city
/// car's) with a light green tint in the material, about a quarter opaque (0.42 of the
/// dark glass' 0.62 and 0.15, an estimate by eye), clearer than the parked cars' dark
/// panes, so the cabin and the far windows show through.
#[cfg(test)]
pub const PACIOSA_GLASS_TINT: GlassTint = GlassTint {
    solid: Color::srgba(0.50, 0.64, 0.62, 0.42 * 0.62),
    see_through: Color::srgba(0.50, 0.64, 0.62, 0.42 * 0.15),
};

/// [`paciosa`], or with `driven` the driven car's body (`build_driven_paciosa`): four doors
/// (a slim centre pillar between two door windows, two door cuts and handles a side), the
/// rear well left open under the boot floor for the rigid axle, which is a part of its
/// own with its differential housing (`VehicleMesh::axle`), the propeller shaft tied to
/// it, a floor under the cabin and the exhaust under the tail.
fn paciosa_with(vm: &mut VehicleMesh, paint: [f32; 4], vinyl: bool, driven: bool) {
    let sp = spec(VehicleKind::Paciosa);
    let ([xf, xr], rw) = (sp.axle_x(), sp.axle_height());
    let ra = PACIOSA_ARCH;
    let body = if driven {
        paciosa_shell_driven()
    } else {
        paciosa_shell()
    };
    // Two doors: one long door window, then a fixed quarter window; behind it the thick
    // rear pillar leaning forward along the rear screen. (Driven: four doors, the centre
    // pillar between the two door windows.)
    let screen = [(0.80, 0.33)];
    let rear_window = [(-0.76, -1.33)];
    // (Driven: the rear door's glass ends where the roof does, at the pillar's root.)
    let windows = if driven {
        [(0.80, PACIOSA_B_PILLAR.0), (PACIOSA_B_PILLAR.1, -0.76)]
    } else {
        [(0.80, -0.27), (-0.32, -0.80)]
    };
    let stations: Vec<f32> = if driven {
        vec![PACIOSA_B_PILLAR.0, PACIOSA_B_PILLAR.1]
    } else {
        vec![-0.27, -0.32, -0.80]
    };
    let cabin = [(0.80, -1.33)];
    let roof = [(0.33, -0.76)];
    let top_colour = if vinyl { MATT_BLACK } else { paint };
    let under = shade(paint, 0.55);
    let fill = move |band: Band, x: f32, _y: f32| match band {
        Band::Green if in_any(x, &windows) => Fill::Glass,
        Band::Top | Band::Rim if in_any(x, &screen) || in_any(x, &rear_window) => Fill::Glass,
        Band::Top if in_any(x, &roof) => Fill::Paint(top_colour),
        Band::Green | Band::Edge | Band::Rim if in_any(x, &cabin) => Fill::Paint(top_colour),
        Band::Under => Fill::Paint(under),
        Band::Bottom => Fill::Skip,
        _ => Fill::Paint(paint),
    };
    let n0 = vm.body.pos.len();
    body.loft(
        vm,
        &stations,
        &fill,
        Fill::Paint(paint),
        Fill::Paint(paint),
    );

    let wheels = vm.wheels;
    if driven {
        // (The panels shaded as curved sheet, the shoulder and the edges kept crisp.)
        let n1 = vm.body.pos.len();
        smooth_panels(&mut vm.body, &body, n0..n1, 38.0, [xf, xr], ra);
        paciosa_underside(vm, &body, xf, xr, rw, ra);
        paciosa_trim(&mut vm.body, &body);
    }
    let b = &mut vm.body;
    if !driven {
        wheels_and_wells(b, VehicleKind::Paciosa, paint, ra, 0.12, wheels);
    }

    // Full-width matt black grille of thin bars in a thin bright surround, a big
    // rectangular lamp at each end, tall amber indicators round the wing corners.
    let (g0, g1) = (0.53f32, 0.75f32);
    b.colour = MATT_BLACK;
    let zs = [-0.78f32, -0.60, -0.42, -0.24, 0.0, 0.24, 0.42, 0.60, 0.78];
    for w in zs.windows(2) {
        end_patch(b, &body, w[0], w[1], g0, g1, 1.0, 0.02);
    }
    b.colour = shade(DARK, 2.2);
    for y in [0.585f32, 0.64, 0.695] {
        let bar: Vec<Vec3> = zs.iter().map(|&z| body.end_pt(y, z, 1.0)).collect();
        line_lifted(b, &bar, Vec3::X, 0.008, 0.026);
    }
    b.colour = CHROME;
    for y in [g0, g1] {
        let rim: Vec<Vec3> = zs.iter().map(|&z| body.end_pt(y, z, 1.0)).collect();
        line_lifted(b, &rim, Vec3::X, 0.014, 0.028);
    }
    b.colour = LAMP;
    for s in [-1.0f32, 1.0] {
        end_patch(b, &body, s * 0.53, s * 0.75, 0.575, 0.705, 1.0, 0.03);
    }
    b.colour = AMBER;
    for s in [-1.0f32, 1.0] {
        let p = body.end_pt(0.64, s * 0.80, 1.0);
        b.cuboid(
            p + Vec3::new(-0.025, 0.0, -s * 0.01),
            Vec3::new(0.05, 0.10, 0.025),
            Quat::from_rotation_y(-s * 0.55),
        );
    }
    // Raised centre of the bonnet, widening back from the nose to the screen.
    b.colour = shade(paint, 0.6);
    for s in [-1.0f32, 1.0] {
        let pts: Vec<Vec3> = [(0.84, 0.40), (1.40, 0.32), (1.95, 0.25), (2.05, 0.22)]
            .iter()
            .map(|&(x, z)| body.top_pt(x, s * z))
            .collect();
        line_lifted(b, &pts, Vec3::Y, 0.014, 0.008);
    }
    // One long door; shoulder line picked out; flat sills.
    if driven {
        // (Two doors a side: the rear one's back edge down to the arch.)
        door_lines(
            b,
            &body,
            &[0.78, 0.5 * (PACIOSA_B_PILLAR.0 + PACIOSA_B_PILLAR.1)],
            &[0.22, 0.55, 0.72, 0.875],
            shade(paint, 0.55),
        );
        door_lines(b, &body, &[-0.78], &[0.50, 0.72, 0.875], shade(paint, 0.55));
        handles(b, &body, &[(-0.02, 0.80), (-0.70, 0.80)]);
    } else {
        door_lines(
            b,
            &body,
            &[0.78, -0.30],
            &[0.22, 0.55, 0.72, 0.875],
            shade(paint, 0.55),
        );
        handles(b, &body, &[(-0.16, 0.80)]);
    }
    b.colour = shade(paint, 0.7);
    for s in [-1.0f32, 1.0] {
        let pts: Vec<Vec3> = [1.95, 0.80, -0.76, -1.33, -2.03]
            .iter()
            .map(|&x| {
                let r = ring(&body.at(x));
                Vec3::new(x, r[2].y, r[2].z * s)
            })
            .collect();
        line(b, &pts, Vec3::new(0.0, 0.3, s), 0.012);
    }
    // Chrome window surrounds (sill and the quarter window's divider), a small mirror.
    b.colour = CHROME;
    for s in [-1.0f32, 1.0] {
        let pts: Vec<Vec3> = [0.80, if driven { -0.76 } else { -0.80 }]
            .iter()
            .map(|&x| body.side_pt(x, 0.873, s))
            .collect();
        line(b, &pts, Vec3::new(0.0, 0.5, s), 0.014);
        if !driven {
            let y1 = ring(&body.at(-0.30))[BELT + 1].y;
            let q = [
                body.side_pt(-0.27, 0.875, s),
                body.side_pt(-0.32, 0.875, s),
                body.side_pt(-0.32, y1, s),
                body.side_pt(-0.27, y1, s),
            ];
            patch(b, &q, Vec3::new(0.0, 0.3, s), 0.004);
        }
        let m = body.side_pt(0.70, 0.90, s);
        b.cuboid(
            m + Vec3::new(0.0, 0.02, -s * 0.005),
            Vec3::new(0.035, 0.03, 0.02),
            Quat::IDENTITY,
        );
    }

    // Back: wide horizontal tail lamps (red, amber inboard), plate between them.
    for s in [-1.0f32, 1.0] {
        b.colour = RED;
        let p = body.end_pt(0.72, s * 0.60, -1.0);
        b.cuboid(
            p + Vec3::X * 0.01,
            Vec3::new(0.02, 0.05, 0.17),
            Quat::IDENTITY,
        );
        b.colour = AMBER;
        let p = body.end_pt(0.72, s * 0.37, -1.0);
        b.cuboid(
            p + Vec3::X * 0.01,
            Vec3::new(0.018, 0.05, 0.06),
            Quat::IDENTITY,
        );
    }
    b.colour = PLATE;
    let p = body.end_pt(0.62, 0.0, -1.0);
    b.cuboid(
        p + Vec3::new(0.002, 0.0, 0.0),
        Vec3::new(0.006, 0.055, 0.16),
        Quat::IDENTITY,
    );

    // Slim full-width chrome bumpers wrapped round the corners, body-colour valances below.
    end_bumper(b, 2.135, 0.45, 0.022, 0.70, 0.82, 0.30, CHROME);
    end_bumper(b, -2.135, 0.45, 0.022, 0.72, 0.82, 0.30, CHROME);
}

/// The driven saloon's centre pillar between its door windows (front, back) [m].
const PACIOSA_B_PILLAR: (f32, f32) = (-0.13, -0.20);

/// The driven saloon's rigid axle as drawn [m]: the tube's radius, the differential
/// housing's radius (a crown wheel of about 0.19 m in its casing: estimate) and the
/// height of the boot floor's underside over the model's ground. It clears the housing
/// with the axle 92 mm up from rest: 79 mm to where the bump rubbers are met and 13 mm
/// on, where three times the rear springs' load at rest (2294 N a side) puts it by the
/// physics' own force laws (the springs' 14.7 kN/m at the lower arms' axle ends; the
/// rubbers in the damper units, which shorten 1.016 mm for each millimetre of wheel
/// travel, met after 80 mm of the unit's travel, starting at 100 kN/m and stiffening
/// as they are pressed; `tests::driven_paciosa_body` solves it): 0.295 + 0.092 + 0.105
/// = 0.492, and 38 mm to spare. Three times the load at rest is assumed: a round
/// figure for a hard bump, not one of this car's. The housing would reach the drawn
/// floor 130 mm up, at about sixteen times the springs' load at rest (the same test
/// prints it): the drawing does not limit the axle, the physics does.
const PACIOSA_AXLE_TUBE: f32 = 0.034;
const PACIOSA_DIFF: f32 = 0.105;
const PACIOSA_BOOT_FLOOR: f32 = 0.53;

/// Under the driven saloon: the dark wells (the rear one only above the axle's travel),
/// a floor under the cabin and the boot so that nothing shows through the open shell,
/// the rigid axle with its differential housing and the propeller shaft as parts that
/// move with the wheels, and the exhaust (a silencer across under the boot, a tailpipe
/// out under the bumper on the left).
fn paciosa_underside(vm: &mut VehicleMesh, body: &Body, xf: f32, xr: f32, rw: f32, ra: f32) {
    let sp = spec(VehicleKind::Paciosa);
    let hz = 0.5 * sp.track[0] - 0.5 * sp.tyre_section - 0.01;
    let b = &mut vm.body;
    wheel_well(b, xf, ra, PACIOSA_SILL + 0.01, rw + ra - 0.01, hz);
    wheel_well(b, xr, ra, PACIOSA_BOOT_FLOOR, rw + ra - 0.01, hz);
    // The floor between the arches (facing down), the boot floor behind the axle, the
    // panel under the nose.
    b.colour = DARK;
    let below = Vec3::new(0.0, 5.0, 0.0);
    b.quad(
        Vec3::new(2.045, 0.36, -0.70),
        Vec3::new(2.045, 0.36, 0.70),
        Vec3::new(xf + 0.95 * ra, 0.19, 0.74),
        Vec3::new(xf + 0.95 * ra, 0.19, -0.74),
        Some(Vec3::new(1.9, 5.0, 0.0)),
    );
    for (x0, x1, y) in [
        (xf - 0.95 * ra, xr + 0.95 * ra, 0.19f32),
        (xr - 0.95 * ra, -2.02, 0.30),
    ] {
        b.quad(
            Vec3::new(x0, y, -0.74),
            Vec3::new(x0, y, 0.74),
            Vec3::new(x1, y, 0.74),
            Vec3::new(x1, y, -0.74),
            Some(below),
        );
    }
    // Over each tyre, outboard of the well, a dark roof to the arch out to the skin: the
    // open shell's inside (the sky through its back faces, the cabin's trim) does not
    // show past the tyre from low down.
    for xa in [xf, xr] {
        let ts = [-0.95f32, -0.5, 0.0, 0.5, 0.95];
        // (The skin at the roof's height: on the flank between the lip, at the arch's
        // height there, and the widest line above it.)
        let edge = |t: f32| {
            let x = xa + ra * t;
            let r = ring(&body.at(x));
            let lip = rw + ra * (1.0 - t * t).max(0.0).sqrt();
            let k = ((rw + ra - 0.01 - lip) / (r[2].y - lip).max(1e-3)).clamp(0.0, 1.0);
            (x, r[0].z + (r[2].z - r[0].z) * k - 0.004)
        };
        for w in ts.windows(2) {
            let ((x0, z0), (x1, z1)) = (edge(w[0]), edge(w[1]));
            for s in [-1.0f32, 1.0] {
                b.quad(
                    Vec3::new(x0, rw + ra - 0.01, s * hz),
                    Vec3::new(x1, rw + ra - 0.01, s * hz),
                    Vec3::new(x1, rw + ra - 0.01, s * z1),
                    Vec3::new(x0, rw + ra - 0.01, s * z0),
                    Some(below),
                );
            }
        }
    }
    // The inner arch walls beside the axle, from the floor up to the well.
    for s in [-1.0f32, 1.0] {
        for x in [xr + 0.95 * ra, xr - 0.95 * ra] {
            b.quad(
                Vec3::new(x, 0.19, s * 0.30),
                Vec3::new(x, 0.19, s * hz),
                Vec3::new(x, PACIOSA_BOOT_FLOOR, s * hz),
                Vec3::new(x, PACIOSA_BOOT_FLOOR, s * 0.30),
                Some(Vec3::new(xr, 0.3, 0.0)),
            );
        }
    }
    // Exhaust: the silencer across under the boot, the tailpipe to the left of the plate.
    b.colour = shade(DARK, 1.6);
    b.prism(Vec3::new(xr - 0.50, 0.27, -0.42), Vec3::new(xr - 0.50, 0.27, 0.10), 0.055);
    b.prism(Vec3::new(xr - 0.50, 0.25, -0.38), Vec3::new(-2.05, 0.25, -0.38), 0.022);
    b.colour = CHROME;
    b.prism(Vec3::new(-2.03, 0.25, -0.38), Vec3::new(-2.10, 0.25, -0.38), 0.027);
    if let Some(a) = vm.axle.as_mut() {
        // In the axle's frame (centred between the rear wheel centres, X forward, Z
        // right): the tube, the housing in the middle, its nose towards the gearbox.
        a.colour = DARK;
        let half = 0.5 * sp.track[1] - 0.5 * sp.tyre_section;
        crate::meshes::cylinder(a, Vec3::Z * -half, Vec3::Z, 2.0 * half, PACIOSA_AXLE_TUBE, 8);
        crate::meshes::ball(a, Vec3::ZERO, PACIOSA_DIFF, Vec3::new(1.0, 1.0, 0.9));
        crate::meshes::cylinder(a, Vec3::ZERO, Vec3::X, 0.22, 0.045, 8);
        // The propeller shaft's rear half, from the centre bearing to the pinion's nose.
        vm.tied.push((Vec3::new(xr + 0.85, 0.27, 0.0), Vec3::new(0.22, 0.0, 0.0), 0.028));
    }
}

/// The panes' surrounds and the bumpers' caps on the driven saloon: black rubber.
const PACIOSA_RUBBER: [f32; 4] = [0.035, 0.035, 0.04, 1.0];

/// The driven saloon's trim, over what the parked one wears: a thin dark rubber surround
/// to each pane, rubber caps on the bumpers' ends, the two
/// wipers parked along the screen's foot.
/// The width of the rubber surrounds round the driven saloon's panes [m].
const PACIOSA_RUBBER_WIDTH: f32 = 0.016;

fn paciosa_trim(b: &mut MeshBuilder, body: &Body) {
    let rubber = PACIOSA_RUBBER;
    let edge = |x: f32, i: usize, s: f32| {
        let r = ring(&body.at(x));
        Vec3::new(r[i].x, r[i].y, r[i].z * s)
    };
    let (b0, b1) = PACIOSA_B_PILLAR;
    b.colour = rubber;
    for s in [-1.0f32, 1.0] {
        let out = Vec3::new(0.0, 0.4, s);
        // The side glass: along its top, down the centre pillar's two edges and the
        // rear one.
        let top: Vec<Vec3> = [0.80, 0.58, 0.33, b0, b1, -0.76].iter().map(|&x| edge(x, BELT + 1, s)).collect();
        line(b, &top, out, PACIOSA_RUBBER_WIDTH);
        for x in [b0, b1, -0.76] {
            line(b, &[body.side_pt(x, 0.875, s), edge(x, BELT + 1, s)], out, PACIOSA_RUBBER_WIDTH);
        }
        // The screen's and the rear window's sides.
        let up = Vec3::new(0.0, 1.0, 0.6 * s);
        let side: Vec<Vec3> = [0.80, 0.58, 0.33].iter().map(|&x| edge(x, BELT + 2, s)).collect();
        line(b, &side, up, PACIOSA_RUBBER_WIDTH);
        line(b, &[edge(-0.76, BELT + 2, s), edge(-1.33, BELT + 2, s)], up, PACIOSA_RUBBER_WIDTH);
    }
    // Their top and bottom edges, across the car.
    for (x, out) in [
        (0.80, Vec3::new(0.3, 1.0, 0.0)),
        (0.33, Vec3::new(0.5, 1.0, 0.0)),
        (-0.76, Vec3::new(-0.5, 1.0, 0.0)),
        (-1.33, Vec3::new(-0.3, 1.0, 0.0)),
    ] {
        let e = edge(x, BELT + 2, 1.0).z;
        let pts: Vec<Vec3> = [-1.0f32, -0.5, 0.0, 0.5, 1.0].iter().map(|&t| body.top_pt(x, t * e)).collect();
        line(b, &pts, out, PACIOSA_RUBBER_WIDTH);
    }
    // The wipers, parked along the screen's foot.
    b.colour = DARK;
    for (z0, z1) in [(-0.58f32, -0.10f32), (0.02, 0.50)] {
        let lift = Vec3::new(0.008, 0.009, 0.0);
        b.prism(body.top_pt(0.785, z0) + lift, body.top_pt(0.745, z1) + lift, 0.005);
    }
    // Rubber caps on the bumpers' wrapped ends.
    b.colour = rubber;
    for s in [-1.0f32, 1.0] {
        for x in [2.135 - 0.30, -(2.135 - 0.30)] {
            b.cuboid(Vec3::new(x, 0.45, s * 0.818), Vec3::new(0.012, 0.027, 0.012), Quat::IDENTITY);
        }
    }
}

/// The driven saloon as built in code, for the tests alone: the game draws her
/// (`cars::paciosa`) from her model file, and the physics' skin points were measured on this
/// body. It goes with the other builders and their hashes (stage 4 of the cars from files), and
/// with it the `driven` half of `paciosa_with`, which only this asks for; `PACIOSA_SILL` is the
/// contact outline's too, and stays.
///
/// The parked saloon's shell as a four-door on the physics' wheels, with its rigid rear axle
/// and differential housing as a part of its own (`VehicleMesh::axle`), the propeller shaft
/// tied to it, a floor and the exhaust under it. The roof covering follows the colour as on
/// the parked ones (`vinyl_roof`).
/// The parked saloons are untouched.
#[cfg(test)]
pub fn build_driven_paciosa(colour: usize) -> VehicleMesh {
    let mut vm = new_mesh(false);
    vm.axle = Some(MeshBuilder::new());
    // (The physics' front springs act at the ball joints, as rates at the arms' ends,
    // from pickups 0.9 m up: rods along them would stand through the wings. The real
    // springs sit on the arms inside the towers, out of sight. They are links 14 and 15
    // of the saloon's physics, the first two spring units after the two axles' links.)
    vm.hidden_links = &[14, 15];
    vm.glass.colour = PIERA_CLEAR_GLASS;
    vm.tint = PACIOSA_GLASS_TINT;
    let kind = VehicleKind::Paciosa;
    paciosa_with(&mut vm, PALETTE[colour % PALETTE.len()].1, vinyl_roof(kind, colour), true);
    vm
}

// ---- Mid-1980s small hatchback --------------------------------------------------------

/// The hatchback's variants by palette colour index: (a thin red pinstripe along the front
/// bumper, amber rather than clear corner indicators, fog lamps low in the front valance).
pub(crate) fn hatch_variant(colour: usize) -> (bool, bool, bool) {
    let c = colour % PALETTE.len();
    (c % 3 == 0, c % 2 == 0, matches!(c % 4, 1 | 2))
}

/// Where the glass and the black panels of a hatchback's shell lie along its length, each
/// (front, back).
struct HatchPanels {
    screen: (f32, f32),
    rear_window: (f32, f32),
    /// The satin-black tail band wrapping onto the sides (none: a body-colour tail).
    tail: Option<(f32, f32)>,
    /// Door window and rear side window.
    windows: [(f32, f32); 2],
    b_pillar: (f32, f32),
}

/// Loft a hatchback's shell (both the two-wheel-drive car and the 4x4): side windows from
/// the sill to the roof rail, the screens across the top, a black B pillar, body-colour A
/// and C pillars and roof rails, the underside's corner in `under`.
fn hatch_loft(
    vm: &mut VehicleMesh,
    body: &Body,
    p: &HatchPanels,
    extra: &[f32],
    paint: [f32; 4],
    under: [f32; 4],
) {
    let tail: Vec<(f32, f32)> = p.tail.into_iter().collect();
    let fill = |band: Band, x: f32, _y: f32| match band {
        Band::Green if in_any(x, &p.windows) => Fill::Glass,
        Band::Top | Band::Rim if in_any(x, &[p.screen]) || in_any(x, &[p.rear_window]) => {
            Fill::Glass
        }
        Band::Top | Band::Rim | Band::Edge | Band::Green | Band::Upper if in_any(x, &tail) => {
            Fill::Paint(TAILGATE)
        }
        Band::Green if in_any(x, &[p.b_pillar]) => Fill::Paint(SATIN_BLACK),
        Band::Under => Fill::Paint(under),
        Band::Bottom => Fill::Skip,
        _ => Fill::Paint(paint),
    };
    let rear = if p.tail.is_some() { TAILGATE } else { paint };
    body.loft(vm, extra, &fill, Fill::Paint(paint), Fill::Paint(rear));
}

/// A hatchback's face lamps, both sides, in the band between the heights `y`: a satin-black
/// surround from half width `z[0]` to `z[5]`, the near-square lamp `z[1]`..`z[2]` and the
/// narrow corner indicator `z[3]`..`z[4]` (amber or clear).
fn hatch_face_lamps(b: &mut MeshBuilder, body: &Body, y: (f32, f32), z: [f32; 6], amber: bool) {
    let (y0, y1) = y;
    for s in [-1.0f32, 1.0] {
        b.colour = SATIN_BLACK;
        end_patch(
            b,
            body,
            s * z[0],
            s * z[5],
            y0 - 0.008,
            y1 + 0.008,
            1.0,
            0.004,
        );
        b.colour = LAMP;
        end_patch(
            b,
            body,
            s * z[1],
            s * z[2],
            y0 + 0.006,
            y1 - 0.006,
            1.0,
            0.007,
        );
        b.colour = if amber {
            AMBER
        } else {
            [0.92, 0.92, 0.88, 1.0]
        };
        end_patch(
            b,
            body,
            s * z[3],
            s * z[4],
            y0 + 0.006,
            y1 - 0.006,
            1.0,
            0.007,
        );
    }
}

/// 3.39 × 1.51 × 1.43 m, wheelbase 2.16 m, 13-inch wheels (135 section, 0.55 m), track
/// 1.28 m, overhangs 0.66 / 0.57 m. A wedge: a straight bonnet rising about 15 degrees from
/// its sharp, straight leading edge (0.66 m) to the scuttle (0.88 m), a long windscreen
/// raked about 52 degrees (a small kink at the scuttle, body-colour pillars, the header
/// rounding into the roof), a nearly flat roof, flat slab sides with a crease; a level
/// window line at 0.90 m under a body-colour roof rail, one long door window and a long rear
/// side window of the same height, a black B pillar, body-colour C pillars; the tail one flat, nearly upright satin-black panel cut off sharply from
/// the coloured sides: big rear window with one wiper, wide tail lamps, plate panel. The
/// face: one band across the full width right under the bonnet edge, a bright-edged grille
/// with a mesh of dark rectangles and a small plain plaque, a near-square lamp each side and
/// a narrow indicator at each corner; below it a deep black bumper and valance (intake
/// slots, a blank plate) joined by black sill strips to the rear one; two wipers; black
/// mirrors both sides; pale disc wheels. Variants by colour index (`hatch_variant`).
fn codamozza(vm: &mut VehicleMesh, paint: [f32; 4], colour: usize) {
    let (pinstripe, amber, fogs) = hatch_variant(colour);
    let sp = spec(VehicleKind::Codamozza);
    let ([xf, xr], rw) = (sp.axle_x(), sp.axle_height());
    let ra = 0.31;
    // The window line level, the waist crease just under it.
    let k = |x: f32, yb: f32, ytop: f32, hw: f32, hwt: f32, crown: f32| Sec {
        x,
        yb,
        ysplit: 0.60,
        ybelt: 0.90,
        ytop,
        hwb: hw - 0.025,
        hw,
        hwbelt: hw - 0.02,
        hwt,
        cb: 0.06,
        ct: 0.12,
        crown,
        soft: 0.0,
    };
    let body = Body {
        keys: vec![
            // Near-vertical face under the sharp bonnet edge.
            k(1.672, 0.22, 0.650, 0.725, 0.66, 0.004),
            k(1.660, 0.20, 0.665, 0.750, 0.69, 0.006),
            // Straight bonnet rising about 15 degrees to the scuttle.
            k(0.835, 0.14, 0.880, 0.755, 0.69, 0.014),
            // Long screen raked about 52 degrees, the header rounding into the roof.
            k(0.195, 0.14, 1.370, 0.755, 0.63, 0.01),
            k(0.075, 0.14, 1.420, 0.755, 0.62, 0.01),
            k(-0.055, 0.14, 1.430, 0.755, 0.615, 0.01),
            // Nearly flat roof, falling a touch to the tail.
            k(-1.585, 0.14, 1.390, 0.755, 0.62, 0.008),
            // Upright tail panel, its top leaning forward a little.
            k(-1.660, 0.14, 1.370, 0.755, 0.64, 0.006),
            k(-1.680, 0.15, 0.960, 0.755, 0.67, 0.004),
            k(-1.695, 0.20, 0.900, 0.755, 0.68, 0.0),
        ],
        arches: vec![(xf, ra, rw), (xr, ra, rw)],
    };
    let panels = HatchPanels {
        screen: (0.83, 0.20),
        rear_window: (-1.66, -1.69),
        // The black tail band, wrapping a little onto the sides.
        tail: Some((-1.605, -1.70)),
        windows: [(0.695, -0.325), (-0.385, -1.485)],
        b_pillar: (-0.325, -0.385),
    };
    hatch_loft(
        vm,
        &body,
        &panels,
        &[0.695, 0.20, -0.325, -0.385, -1.485, -1.605],
        paint,
        shade(paint, 0.8),
    );

    let wheels = vm.wheels;
    let b = &mut vm.body;
    wheels_and_wells(b, VehicleKind::Codamozza, paint, ra, 0.12, wheels);

    // The face, one band under the bonnet edge: near-square lamps, corner indicators, the
    // grille (bright surround, a mesh of dark rectangles, a small plain plaque).
    let (y0, y1) = (0.49, 0.645);
    hatch_face_lamps(b, &body, (y0, y1), [0.365, 0.375, 0.595, 0.605, 0.652, 0.66], amber);
    b.colour = CHROME;
    end_patch(b, &body, -0.36, 0.36, y0 - 0.004, y1 + 0.004, 1.0, 0.005);
    b.colour = SATIN_BLACK;
    end_patch(b, &body, -0.345, 0.345, y0 + 0.008, y1 - 0.008, 1.0, 0.007);
    let xg = body.end_pt(0.56, 0.0, 1.0).x + 0.009;
    b.colour = shade(CHROME, 0.7);
    for y in [0.522, 0.56, 0.598] {
        line_lifted(
            b,
            &[Vec3::new(xg, y, -0.345), Vec3::new(xg, y, 0.345)],
            Vec3::X,
            0.006,
            0.0,
        );
    }
    for i in 0..9 {
        let z = -0.345 + 0.69 * (i as f32 + 1.0) / 10.0;
        line_lifted(
            b,
            &[Vec3::new(xg, y0 + 0.008, z), Vec3::new(xg, y1 - 0.008, z)],
            Vec3::X,
            0.006,
            0.0,
        );
    }
    b.colour = WHITE;
    b.cuboid(
        Vec3::new(xg + 0.002, 0.56, 0.0),
        Vec3::new(0.004, 0.03, 0.022),
        Quat::IDENTITY,
    );
    // Bonnet: the sharp leading edge, a faint centre crease; black scuttle panel at the screen
    // base with two wipers parked pointing to the middle.
    b.colour = shade(paint, 0.6);
    let pts: Vec<Vec3> = [-0.70f32, 0.0, 0.70]
        .iter()
        .map(|&z| body.top_pt(1.65, z))
        .collect();
    line_lifted(b, &pts, Vec3::new(0.3, 1.0, 0.0), 0.010, 0.005);
    b.colour = shade(paint, 1.1);
    line_lifted(
        b,
        &[body.top_pt(1.60, 0.0), body.top_pt(0.90, 0.0)],
        Vec3::Y,
        0.02,
        0.004,
    );
    b.colour = SATIN_BLACK;
    let sc: Vec<Vec3> = [-0.66f32, 0.0, 0.66]
        .iter()
        .map(|&z| body.top_pt(0.86, z))
        .collect();
    line_lifted(b, &sc, Vec3::new(0.3, 1.0, 0.0), 0.05, 0.006);
    b.colour = DARK;
    for s in [-1.0f32, 1.0] {
        let pts = [body.top_pt(0.80, s * 0.62), body.top_pt(0.77, s * 0.06)];
        line_lifted(b, &pts, Vec3::new(0.7, 1.0, 0.0), 0.012, 0.012);
    }

    // One long door, a handle, black mirrors at the A-pillar bases; black sill strips
    // joining the bumpers with a thin bright rubbing line above them; side repeaters.
    door_lines(
        b,
        &body,
        &[0.74, -0.355],
        &[0.28, 0.50, 0.70, 0.90],
        shade(paint, 0.55),
    );
    handles(b, &body, &[(-0.24, 0.86)]);
    for s in [-1.0f32, 1.0] {
        b.colour = SATIN_BLACK;
        let m = body.side_pt(0.76, 0.93, s);
        b.cuboid(
            m + Vec3::new(0.0, 0.04, s * 0.01),
            Vec3::new(0.035, 0.04, 0.025),
            Quat::IDENTITY,
        );
        {
            let pts: Vec<Vec3> = [xf - ra - 0.01, xr + ra + 0.01]
                .iter()
                .map(|&x| body.side_pt(x, 0.205, s))
                .collect();
            line(b, &pts, Vec3::Z * s, 0.13);
        }
        b.colour = shade(CHROME, 0.8);
        let pts: Vec<Vec3> = [xf - ra - 0.01, xr + ra + 0.01]
            .iter()
            .map(|&x| body.side_pt(x, 0.60, s))
            .collect();
        line(b, &pts, Vec3::Z * s, 0.008);
        lamp(
            b,
            body.side_pt(1.30, 0.58, s),
            Vec3::Z * s,
            0.018,
            AMBER,
            false,
            6,
        );
    }

    // Tail (on the black panel): one wiper on the glass, wide horizontal lamps (red with a
    // lighter inner segment) from the waist down towards the bumper, the plate between.
    b.colour = shade(DARK, 2.0);
    let w = [
        body.end_pt(1.00, 0.05, -1.0),
        body.end_pt(1.22, -0.33, -1.0),
    ];
    line_lifted(b, &w, -Vec3::X, 0.014, 0.012);
    let xb = -1.695;
    for s in [-1.0f32, 1.0] {
        b.colour = RED;
        b.cuboid(
            Vec3::new(xb + 0.006, 0.69, s * 0.585),
            Vec3::new(0.012, 0.075, 0.13),
            Quat::IDENTITY,
        );
        b.colour = [1.0, 0.55, 0.45, 1.0];
        b.cuboid(
            Vec3::new(xb + 0.006, 0.69, s * 0.405),
            Vec3::new(0.012, 0.075, 0.05),
            Quat::IDENTITY,
        );
    }
    b.colour = PLATE;
    b.cuboid(
        Vec3::new(xb + 0.004, 0.66, 0.0),
        Vec3::new(0.006, 0.055, 0.16),
        Quat::IDENTITY,
    );
    // Small exhaust at the right under the bumper.
    b.colour = DARK;
    b.cuboid(
        Vec3::new(xb + 0.06, 0.22, 0.42),
        Vec3::new(0.06, 0.025, 0.025),
        Quat::IDENTITY,
    );

    // Deep black bumpers wrapped round to the wheel arches: at the front an upper bar over
    // a valance with intake slots, a blank plate, fog lamps on some; the rear as before.
    end_bumper(b, 1.695, 0.425, 0.05, 0.66, 0.70, 0.30, SATIN_BLACK);
    end_bumper(b, 1.688, 0.29, 0.085, 0.60, 0.665, 0.24, MATT_BLACK);
    end_bumper(b, -1.695, 0.425, 0.05, 0.66, 0.70, 0.22, SATIN_BLACK);
    end_bumper(b, -1.688, 0.29, 0.085, 0.60, 0.665, 0.20, MATT_BLACK);
    let xv = 1.689;
    if pinstripe {
        b.colour = RED;
        line_lifted(
            b,
            &[Vec3::new(1.695, 0.41, -0.66), Vec3::new(1.695, 0.41, 0.66)],
            Vec3::X,
            0.007,
            0.002,
        );
    }
    b.colour = DARK;
    for z in [-0.42f32, -0.21, 0.21, 0.42] {
        line_lifted(
            b,
            &[
                Vec3::new(xv, 0.345, z - 0.08),
                Vec3::new(xv, 0.345, z + 0.08),
            ],
            Vec3::X,
            0.022,
            0.002,
        );
    }
    b.colour = PLATE;
    b.cuboid(
        Vec3::new(xv - 0.002, 0.27, 0.0),
        Vec3::new(0.006, 0.05, 0.2),
        Quat::IDENTITY,
    );
    if fogs {
        for s in [-1.0f32, 1.0] {
            b.colour = SATIN_BLACK;
            b.cuboid(
                Vec3::new(xv - 0.002, 0.255, s * 0.53),
                Vec3::new(0.008, 0.035, 0.06),
                Quat::IDENTITY,
            );
            b.colour = LAMP;
            b.cuboid(
                Vec3::new(xv + 0.0, 0.255, s * 0.53),
                Vec3::new(0.008, 0.026, 0.05),
                Quat::IDENTITY,
            );
        }
    }
}

// ---- The hatchback's 4x4 sister, later series -----------------------------------------
//
// Fitted by measurement to a four-view line drawing of the later series (side, front, rear,
// plan), its outlines digitised to millimetres at the wheelbase of 2.17 m with the wheel
// centres and the ground as datum; the numbers below are read off those outlines. The
// drawing's views do not agree with each other everywhere (its front view is 40 mm lower
// and its rear view 35 mm taller than its side view; its plan is 25 mm wider than its end
// views): the model keeps to the side view's heights and a width between the three.

/// Dark moulded plastic of the 4x4's bumpers, side bands, arch lips and mud flaps.
const CLADDING: [f32; 4] = [0.12, 0.12, 0.13, 1.0];

/// A deep moulded bumper as one band swept round an end: `half` its outer outline in plan
/// (x, z ≥ 0) from where it meets the wheel arch to the last point before the centre line
/// (mirrored to the other side), between the heights `y0` and `y1`, `t` thick inwards,
/// its foot tucked in by `tuck` (a face leaning back). The outer face, the top (`top`)
/// and the underside (`under`), and the two ends at the arches; nothing where it lies
/// against the body.
fn bumper_band(
    b: &mut MeshBuilder,
    half: &[(f32, f32)],
    (y0, y1): (f32, f32),
    (t, tuck): (f32, f32),
    (top, under): (bool, bool),
) {
    let pts: Vec<Vec2> = half
        .iter()
        .map(|&(x, z)| Vec2::new(x, z))
        .chain(half.iter().rev().map(|&(x, z)| Vec2::new(x, -z)))
        .collect();
    // Inner outline: each point moved `t` inwards along the mean of its edges' normals.
    let n = pts.len();
    let centre = pts.iter().copied().sum::<Vec2>() / n as f32;
    let normal = |a: Vec2, c: Vec2| {
        let d = (c - a).normalize_or_zero();
        let m = Vec2::new(-d.y, d.x);
        if m.dot(centre - a) < 0.0 {
            -m
        } else {
            m
        }
    };
    let inner: Vec<Vec2> = (0..n)
        .map(|i| {
            let n0 = normal(pts[i.saturating_sub(1)], pts[i.max(1)]);
            let n1 = normal(pts[i.min(n - 2)], pts[(i + 1).min(n - 1)]);
            let m = (n0 + n1).normalize_or_zero();
            pts[i] + m * (t / m.dot(n0).max(0.5))
        })
        .collect();
    let at = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let ym = 0.5 * (y0 + y1);
    for i in 0..n - 1 {
        let (p, q, pi, qi) = (pts[i], pts[i + 1], inner[i], inner[i + 1]);
        let inside = at(0.5 * (pi + qi), ym);
        let (pf, qf) = (p.lerp(pi, tuck / t), q.lerp(qi, tuck / t));
        b.quad(at(pf, y0), at(qf, y0), at(q, y1), at(p, y1), Some(inside));
        if top {
            b.quad(at(p, y1), at(q, y1), at(qi, y1), at(pi, y1), Some(inside));
        }
        if under {
            b.quad(at(pf, y0), at(qf, y0), at(qi, y0), at(pi, y0), Some(inside));
        }
    }
    for i in [0, n - 1] {
        let j = if i == 0 { 1 } else { n - 2 };
        let inside = at(0.5 * (pts[j] + inner[j]), ym);
        b.quad(
            at(pts[i].lerp(inner[i], tuck / t), y0),
            at(inner[i], y0),
            at(inner[i], y1),
            at(pts[i], y1),
            Some(inside),
        );
    }
}

/// A moulding standing `lift` proud of a body side (`s` +1 right, -1 left): the strip
/// between the outlines `inner` and `outer` (each (x, y), point for point) and a wall along
/// the `outer` one back to the body.
fn side_moulding(
    b: &mut MeshBuilder,
    body: &Body,
    s: f32,
    inner: &[(f32, f32)],
    outer: &[(f32, f32)],
    lift: f32,
) {
    let on = |&(x, y): &(f32, f32), l: f32| body.side_pt(x, y, s) + Vec3::Z * s * l;
    for i in 0..inner.len() - 1 {
        let q = [
            on(&inner[i], lift),
            on(&inner[i + 1], lift),
            on(&outer[i + 1], lift),
            on(&outer[i], lift),
        ];
        let c = (q[0] + q[1] + q[2] + q[3]) * 0.25;
        b.quad(q[0], q[1], q[2], q[3], Some(c - Vec3::Z * s));
        let (w0, w1) = (on(&outer[i], 0.0), on(&outer[i + 1], 0.0));
        b.quad(q[3], q[2], w1, w0, Some(0.5 * (c + 0.5 * (w0 + w1))));
    }
}

/// The hatchback 4x4's wheel-arch radius [m].
const CAMOSCIO_ARCH: f32 = 0.36;

/// The hatchback 4x4's key sections, front to back.
fn camoscio_keys() -> Vec<Sec> {
    let [xf, xr] = spec(VehicleKind::Camoscio).axle_x();
    let ra = CAMOSCIO_ARCH;
    // (x, underside, [crease, window sill, top], [half width at the crease, the sill and
    // the roof edge], how much wider the foot of the side is than the crease, roof edge
    // radius, crown)
    let k = |x: f32, yb: f32, y: [f32; 3], w: [f32; 3], foot: f32, ct: f32, crown: f32| Sec {
        x,
        yb,
        ysplit: y[0],
        ybelt: y[1],
        ytop: y[2],
        hwb: w[0] + foot,
        hw: w[0],
        hwbelt: w[1],
        hwt: w[2],
        cb: 0.05,
        ct,
        crown,
        soft: 0.0,
    };
    vec![
        // Upright face under the bonnet's leading edge.
        k(1.640, 0.58, [0.78, 2.0, 0.796], [0.672, 0.668, 0.660], 0.0, 0.03, 0.004),
        k(1.622, 0.34, [0.78, 2.0, 0.812], [0.680, 0.676, 0.668], 0.0, 0.03, 0.006),
        // Bonnet: about 12 degrees at the front, flatter towards the scuttle.
        k(xf + 0.62 * ra, 0.31, [0.80, 2.0, 0.880], [0.700, 0.696, 0.685], 0.008, 0.03, 0.008),
        k(0.760, 0.19, [0.848, 2.0, 0.940], [0.703, 0.697, 0.660], 0.020, 0.03, 0.008),
        // Screen raked about 42 degrees from the scuttle to the header.
        k(xf - ra, 0.19, [0.852, 0.953, 0.943], [0.704, 0.685, 0.655], 0.020, 0.03, 0.008),
        k(0.225, 0.19, [0.878, 0.967, 1.387], [0.705, 0.660, 0.565], 0.022, 0.07, 0.008),
        // Roof rising a little to the back.
        k(0.150, 0.19, [0.882, 0.970, 1.415], [0.705, 0.660, 0.570], 0.022, 0.07, 0.008),
        k(-0.400, 0.195, [0.905, 0.990, 1.452], [0.706, 0.662, 0.578], 0.022, 0.07, 0.008),
        k(xr + ra, 0.27, [0.915, 0.995, 1.462], [0.707, 0.664, 0.578], 0.021, 0.07, 0.008),
        k(-1.150, 0.33, [0.925, 1.003, 1.462], [0.707, 0.666, 0.578], 0.019, 0.07, 0.008),
        // Tailgate raked about 45 degrees down to the upright tail.
        k(-1.235, 0.35, [0.925, 1.004, 1.437], [0.706, 0.668, 0.578], 0.016, 0.07, 0.006),
        k(-1.615, 0.40, [0.925, 1.000, 1.054], [0.697, 0.675, 0.590], 0.010, 0.05, 0.004),
        k(-1.652, 0.42, [0.925, 1.000, 0.985], [0.690, 0.686, 0.640], 0.010, 0.03, 0.0),
    ]
}

/// The hatchback 4x4's extra section stations: the window edges in front of and behind
/// the B pillar's panel (the door glass's front edge, the rear side window's front edge).
const CAMOSCIO_WINDOW_EDGES: [f32; 2] = [0.60, -0.494];

/// The hatchback 4x4's body as lofted: its key sections and the arch cut-outs.
fn camoscio_body() -> Body {
    let sp = spec(VehicleKind::Camoscio);
    let ([xf, xr], rw) = (sp.axle_x(), sp.axle_height());
    Body {
        keys: camoscio_keys(),
        arches: vec![(xf, CAMOSCIO_ARCH, rw), (xr, CAMOSCIO_ARCH, rw)],
    }
}

/// The hatchback 4x4's glass along the car (model frame x, front edge then rear edge): the
/// rear side window and the tailgate's window.
const CAMOSCIO_REAR_GLASS: [(f32, f32); 2] = [(-0.494, -1.235), (-1.235, -1.615)];

/// 3.43 × 1.50 × 1.47 m, wheelbase 2.17 m, track 1.254 / 1.258 m, tall narrow tyres on
/// 13-inch steel wheels (145 section, 0.56 m), overhangs 0.64 / 0.62 m, 0.18 m clear of the
/// ground. The two-wheel-drive hatchback's family shape, later series, standing higher: a
/// short bonnet rising to the scuttle with an air vent offset to the right, a screen raked
/// about 42 degrees, a roof with pressed ribs rising a little to the back, a tailgate raked
/// about 45 degrees down to an upright tail with slim upright lamps at the corners; one-piece
/// door glass, a black B pillar, a rear side window with a raked rear edge; a crease under
/// the level window line, a wide dark protective band low along the sides joining the lips
/// of the wheel arches, deep dark bumpers wrapped round the corners to the arches; the
/// face one band under the bonnet edge (plain black grille between near-square lamps,
/// corner indicators); mud flaps behind every wheel; under the tail the rigid axle with
/// its offset differential, leaf springs, the propeller shaft and a cross silencer.
/// Lamp variants by colour index as the hatchback's (`hatch_variant`).
fn camoscio(vm: &mut VehicleMesh, paint: [f32; 4], colour: usize) {
    let (_, amber, fogs) = hatch_variant(colour);
    let kind = VehicleKind::Camoscio;
    let sp = spec(kind);
    let ([xf, xr], rw) = (sp.axle_x(), sp.axle_height());
    let ra = CAMOSCIO_ARCH;
    let body = camoscio_body();
    // (the same shell without the arch cut-outs: the surface the mouldings lie on)
    let plain = Body {
        keys: body.keys.clone(),
        arches: Vec::new(),
    };
    let panels = HatchPanels {
        screen: (xf - ra, 0.225),
        rear_window: CAMOSCIO_REAR_GLASS[1],
        tail: None,
        windows: [(0.60, -0.40), CAMOSCIO_REAR_GLASS[0]],
        b_pillar: (-0.40, -0.494),
    };
    hatch_loft(vm, &body, &panels, &CAMOSCIO_WINDOW_EDGES, paint, MATT_BLACK);

    let wheels = vm.wheels;
    let b = &mut vm.body;
    wheels_and_wells(b, kind, paint, ra, 0.29, wheels);

    // The rear side window's raked rear edge: the pillar's body colour over the glass's
    // upper rear corner.
    b.colour = paint;
    for s in [-1.0f32, 1.0] {
        let top = |x: f32| ring(&plain.at(x))[BELT + 1].y;
        let q = [
            plain.side_pt(-1.060, top(-1.060), s),
            plain.side_pt(-1.235, top(-1.235), s),
            plain.side_pt(-1.235, 1.004, s),
        ];
        b.tri(
            q[0] + Vec3::Z * s * 0.005,
            q[1] + Vec3::Z * s * 0.005,
            q[2] + Vec3::Z * s * 0.005,
            Some(q[0] - Vec3::Z * s),
        );
    }

    // The face, one band under the bonnet edge: a plain black grille between near-square
    // lamps, corner indicators.
    let (y0, y1) = (0.635, 0.782);
    hatch_face_lamps(b, &body, (y0, y1), [0.372, 0.380, 0.585, 0.593, 0.655, 0.664], amber);
    b.colour = SATIN_BLACK;
    end_patch(b, &body, -0.372, 0.372, y0 - 0.008, y1 + 0.008, 1.0, 0.004);
    let xg = body.end_pt(0.70, 0.0, 1.0).x + 0.006;
    b.colour = shade(DARK, 2.2);
    for y in [0.675, 0.742] {
        line_lifted(
            b,
            &[Vec3::new(xg, y, -0.36), Vec3::new(xg, y, 0.36)],
            Vec3::X,
            0.010,
            0.0,
        );
    }

    // Bonnet: the raised middle's two creases, the air vent offset to the right; the black
    // scuttle with two wipers; the roof's pressed ribs.
    b.colour = shade(paint, 0.7);
    for s in [-1.0f32, 1.0] {
        let pts: Vec<Vec3> = [(1.60, 0.42), (xf + 0.62 * ra, 0.44), (0.78, 0.475)]
            .iter()
            .map(|&(x, z)| body.top_pt(x, s * z))
            .collect();
        line_lifted(b, &pts, Vec3::Y, 0.012, 0.005);
    }
    b.colour = MATT_BLACK;
    let vent: Vec<Vec3> = [(1.045, -0.055), (1.045, 0.21), (0.84, 0.21), (0.84, -0.055)]
        .iter()
        .map(|&(x, z)| body.top_pt(x, z))
        .collect();
    patch(b, &vent, Vec3::Y, 0.006);
    b.colour = SATIN_BLACK;
    let sc: Vec<Vec3> = [-0.63f32, 0.0, 0.63]
        .iter()
        .map(|&z| body.top_pt(0.745, z))
        .collect();
    line_lifted(b, &sc, Vec3::new(0.3, 1.0, 0.0), 0.05, 0.006);
    b.colour = DARK;
    for s in [-1.0f32, 1.0] {
        let pts = [body.top_pt(0.69, s * 0.56), body.top_pt(0.665, s * 0.05)];
        line_lifted(b, &pts, Vec3::new(0.7, 1.0, 0.0), 0.012, 0.012);
    }
    b.colour = shade(paint, 0.8);
    for z in [-0.39f32, -0.13, 0.13, 0.39] {
        let pts: Vec<Vec3> = [0.12, -0.40, xr + ra, -1.12]
            .iter()
            .map(|&x| body.top_pt(x, z))
            .collect();
        line_lifted(b, &pts, Vec3::Y, 0.03, 0.006);
    }

    // One long door: cut lines, a recessed handle; black mirrors on the doors at the
    // window's front corner, their housings standing out from the glass on a flat base,
    // a pale glass on the face towards the driver.
    door_lines(b, &body, &[0.607, -0.453], &[0.30, 0.86, 0.95], shade(paint, 0.55));
    for s in [-1.0f32, 1.0] {
        b.colour = SATIN_BLACK;
        let h: Vec<Vec3> = [(-0.30, 0.815), (-0.41, 0.815), (-0.41, 0.855), (-0.30, 0.855)]
            .iter()
            .map(|&(x, y)| body.side_pt(x, y, s))
            .collect();
        patch(b, &h, Vec3::Z * s, 0.004);
        b.cuboid(
            Vec3::new(0.58, 0.995, s * 0.715),
            Vec3::new(0.03, 0.045, 0.09),
            Quat::IDENTITY,
        );
        b.colour = [0.62, 0.68, 0.74, 1.0];
        b.quad(
            Vec3::new(0.548, 0.96, s * 0.74),
            Vec3::new(0.548, 0.96, s * 0.795),
            Vec3::new(0.548, 1.03, s * 0.795),
            Vec3::new(0.548, 1.03, s * 0.74),
            Some(Vec3::new(1.0, 0.995, s * 0.77)),
        );
    }

    // The wide protective band low along the sides, joining the lips of the wheel arches
    // (flat-topped, following the arch cut), and the black sills under it.
    for s in [-1.0f32, 1.0] {
        b.colour = CLADDING;
        side_moulding(
            b,
            &plain,
            s,
            &[(xf - 0.40, 0.505), (xr + 0.40, 0.505)],
            &[(xf - 0.40, 0.655), (xr + 0.40, 0.655)],
            0.022,
        );
        for xc in [xf, xr] {
            let pt = |&(dx, y): &(f32, f32)| (xc + dx, y);
            let inner: Vec<(f32, f32)> = [
                (ra, rw),
                (0.62 * ra, rw + 0.785 * ra),
                (0.08, rw + 0.925 * ra),
                (-0.08, rw + 0.925 * ra),
                (-0.62 * ra, rw + 0.785 * ra),
                (-ra, rw),
            ]
            .iter()
            .map(pt)
            .collect();
            let outer: Vec<(f32, f32)> = [
                (0.405, rw),
                (0.33, 0.60),
                (0.18, 0.715),
                (-0.18, 0.715),
                (-0.33, 0.60),
                (-0.405, rw),
            ]
            .iter()
            .map(pt)
            .collect();
            side_moulding(b, &plain, s, &inner, &outer, 0.022);
        }
        b.colour = MATT_BLACK;
        let sill: Vec<Vec3> = [xf - ra, xr + ra]
            .iter()
            .map(|&x| plain.side_pt(x, 0.265, s))
            .collect();
        line(b, &sill, Vec3::Z * s, 0.06);
    }

    // Tail: slim upright lamps wrapped round the corners (amber over red over white), one
    // wiper on the glass, a blank plate on the bumper.
    let xb = -1.652;
    for s in [-1.0f32, 1.0] {
        b.colour = RED;
        b.cuboid(
            Vec3::new(xb + 0.040, 0.818, s * 0.632),
            Vec3::new(0.043, 0.118, 0.071),
            Quat::IDENTITY,
        );
        for (lens, ya, yc) in [(AMBER, 0.862, 0.930), (WHITE, 0.706, 0.752)] {
            b.colour = lens;
            let (za, zc) = (s * 0.566, s * 0.698);
            let x = xb - 0.0045;
            b.quad(
                Vec3::new(x, ya, za),
                Vec3::new(x, ya, zc),
                Vec3::new(x, yc, zc),
                Vec3::new(x, yc, za),
                Some(Vec3::new(0.0, ya, za)),
            );
        }
    }
    b.colour = shade(DARK, 2.0);
    let w = [body.top_pt(-1.60, 0.02), body.top_pt(-1.44, 0.30)];
    line_lifted(b, &w, Vec3::new(-1.0, 1.0, 0.0), 0.014, 0.012);

    // Deep dark bumpers wrapped round the corners to the arches: an upper bar over an
    // apron. Front: an intake slot, a blank plate, fog lamps on some.
    b.colour = CLADDING;
    let bar = [(1.33, 0.726), (1.615, 0.702), (1.672, 0.665), (1.694, 0.56), (1.713, 0.27)];
    bumper_band(b, &bar, (0.50, 0.605), (0.06, 0.0), (true, false));
    let apron = [(xf + ra, 0.722), (1.61, 0.697), (1.655, 0.655), (1.676, 0.55), (1.692, 0.27)];
    bumper_band(b, &apron, (0.30, 0.50), (0.05, 0.035), (false, true));
    let bar = [(-1.37, 0.728), (-1.61, 0.712), (-1.672, 0.695), (-1.697, 0.62), (-1.715, 0.27)];
    bumper_band(b, &bar, (0.56, 0.675), (0.06, 0.0), (true, false));
    let apron = [(xr - ra, 0.724), (-1.60, 0.708), (-1.652, 0.688), (-1.675, 0.61), (-1.690, 0.27)];
    bumper_band(b, &apron, (0.415, 0.56), (0.05, 0.02), (false, true));
    let flat = |b: &mut MeshBuilder, x: f32, (ya, yc): (f32, f32), (za, zc): (f32, f32)| {
        b.quad(
            Vec3::new(x, ya, za),
            Vec3::new(x, ya, zc),
            Vec3::new(x, yc, zc),
            Vec3::new(x, yc, za),
            Some(Vec3::new(0.0, ya, za)),
        );
    };
    b.colour = MATT_BLACK;
    flat(b, 1.715, (0.508, 0.545), (-0.26, 0.26));
    b.colour = PLATE;
    flat(b, 1.691, (0.345, 0.455), (-0.26, 0.26));
    flat(b, -1.717, (0.572, 0.662), (-0.26, 0.26));
    if fogs {
        b.colour = LAMP;
        for s in [-1.0f32, 1.0] {
            flat(b, 1.679, (0.44, 0.485), (s * 0.54, s * 0.46));
        }
    }

    // Mud flaps behind every wheel, hanging back a little.
    b.colour = CLADDING;
    for s in [-1.0f32, 1.0] {
        b.cuboid(
            Vec3::new(xf - 0.365, 0.215, s * 0.54),
            Vec3::new(0.012, 0.125, 0.16),
            Quat::from_rotation_z(-0.15),
        );
        b.cuboid(
            Vec3::new(xr - 0.3225, 0.32, s * 0.61),
            Vec3::new(0.006, 0.122, 0.09),
            Quat::from_rotation_z(-0.185),
        );
    }

    // Under the tail: the rigid axle and its differential (offset to the left), the leaf
    // springs, the propeller shaft, the cross silencer and its tailpipe.
    b.colour = DARK;
    match vm.axle.as_mut() {
        // A driven car's axle moves with its wheels: its own part, centred between them.
        Some(a) => {
            a.colour = DARK;
            camoscio_axle(a, 0.0, 0.0);
        }
        None => camoscio_axle(b, xr, rw),
    }
    if vm.axle.is_some() {
        // Driven: each leaf in two halves from its eye and its shackle to its seat on the
        // axle, the shaft from the gearbox to the differential's nose, all following it.
        for s in [-1.0f32, 1.0] {
            let seat = Vec3::new(0.0, 0.045, s * 0.50);
            vm.tied.push((Vec3::new(xr + 0.52, 0.31, s * 0.50), seat, 0.018));
            vm.tied.push((Vec3::new(xr - 0.50, 0.33, s * 0.50), seat, 0.018));
        }
        vm.tied.push((Vec3::new(0.80, 0.30, -0.06), Vec3::new(0.10, 0.0, -0.09), 0.022));
    } else {
        for s in [-1.0f32, 1.0] {
            b.prism(
                Vec3::new(xr + 0.52, 0.31, s * 0.50),
                Vec3::new(xr - 0.50, 0.33, s * 0.50),
                0.018,
            );
        }
        b.prism(
            Vec3::new(xr + 0.10, rw, -0.09),
            Vec3::new(0.80, 0.30, -0.06),
            0.022,
        );
    }
    b.cuboid(
        Vec3::new(xr - 0.20, 0.295, 0.12),
        Vec3::new(0.07, 0.07, 0.34),
        Quat::IDENTITY,
    );
    b.prism(
        Vec3::new(xr - 0.22, 0.345, 0.42),
        Vec3::new(-1.68, 0.365, 0.46),
        0.02,
    );
}

/// The hatchback 4x4's rigid rear axle: the beam between the hubs and the differential
/// (offset to the left), centred at (`x`, `y`) on the centreline.
fn camoscio_axle(b: &mut MeshBuilder, x: f32, y: f32) {
    b.prism(Vec3::new(x, y, -0.54), Vec3::new(x, y, 0.54), 0.032);
    b.cuboid(
        Vec3::new(x + 0.02, y - 0.01, -0.09),
        Vec3::new(0.07, 0.07, 0.075),
        Quat::from_rotation_z(std::f32::consts::FRAC_PI_4),
    );
}

// ---- Small boxy two-door sports saloon -----------------------------------------------

/// 3.86 × 1.59 × 1.42 m, wheelbase 2.45 m, 13-inch wheels (145 section, 0.56 m), track
/// 1.31 m, overhangs 0.62 / 0.79 m. Crisp three boxes of flat panels and sharp edges: flat
/// bonnet, upright screen, a tall square glasshouse on thin pillars with big windows, one
/// long door and a big fixed quarter window, near-vertical rear pillar and screen, short
/// flat boot; a full-width bright mesh grille with a round lamp in a dark surround at
/// each end, two round driving lamps on the split chrome bumper; a straight waist with one
/// crease, a black band low on the flanks; pale cross-pattern wheels.
fn lepre(vm: &mut VehicleMesh, paint: [f32; 4]) {
    let sp = spec(VehicleKind::Lepre);
    let ([xf, xr], rw) = (sp.axle_x(), sp.axle_height());
    let ra = 0.31;
    let k = |x: f32, yb: f32, ytop: f32, hw: f32, hwt: f32, crown: f32| Sec {
        x,
        yb,
        ysplit: 0.66,
        ybelt: 0.86,
        ytop,
        hwb: hw - 0.03,
        hw,
        hwbelt: hw - 0.02,
        hwt,
        cb: 0.05,
        ct: 0.035,
        crown,
        soft: 0.0,
    };
    let body = Body {
        keys: vec![
            // Flat front panel; flat bonnet.
            k(1.900, 0.26, 0.760, 0.765, 0.72, 0.005),
            k(1.880, 0.16, 0.780, 0.795, 0.75, 0.008),
            k(0.880, 0.14, 0.830, 0.795, 0.75, 0.01),
            // Upright screen; tall square glasshouse.
            k(0.500, 0.14, 1.405, 0.795, 0.68, 0.015),
            k(-0.880, 0.14, 1.405, 0.795, 0.68, 0.015),
            // Near-vertical rear screen down to a short flat boot.
            k(-1.100, 0.14, 0.950, 0.795, 0.74, 0.01),
            k(-1.890, 0.16, 0.935, 0.795, 0.75, 0.008),
            k(-1.930, 0.26, 0.900, 0.765, 0.72, 0.005),
        ],
        arches: vec![(xf, ra, rw), (xr, ra, rw)],
    };
    let screen = [(0.88, 0.50)];
    let rear_window = [(-0.88, -1.10)];
    let windows = [(0.88, -0.24), (-0.29, -0.86)];
    let under = shade(paint, 0.55);
    let fill = move |band: Band, x: f32, _y: f32| match band {
        Band::Green if in_any(x, &windows) => Fill::Glass,
        Band::Top | Band::Rim if in_any(x, &screen) || in_any(x, &rear_window) => Fill::Glass,
        Band::Under => Fill::Paint(under),
        Band::Bottom => Fill::Skip,
        _ => Fill::Paint(paint),
    };
    body.loft(
        vm,
        &[-0.24, -0.29, -0.86],
        &fill,
        Fill::Paint(paint),
        Fill::Paint(paint),
    );

    let wheels = vm.wheels;
    let b = &mut vm.body;
    wheels_and_wells(b, VehicleKind::Lepre, paint, ra, 0.12, wheels);

    // Full-width bright mesh grille, a round lamp in a dark surround at each end.
    let xg = 1.900;
    b.colour = [0.66, 0.67, 0.69, 1.0];
    patch(
        b,
        &[
            Vec3::new(xg, 0.54, -0.74),
            Vec3::new(xg, 0.54, 0.74),
            Vec3::new(xg, 0.73, 0.74),
            Vec3::new(xg, 0.73, -0.74),
        ],
        Vec3::X,
        0.004,
    );
    b.colour = shade(DARK, 3.0);
    for y in [0.585f32, 0.635, 0.685] {
        line_lifted(
            b,
            &[Vec3::new(xg, y, -0.74), Vec3::new(xg, y, 0.74)],
            Vec3::X,
            0.006,
            0.006,
        );
    }
    for s in [-1.0f32, 1.0] {
        let c = Vec3::new(xg, 0.635, s * 0.60);
        lamp(b, c + Vec3::X * 0.006, Vec3::X, 0.092, DARK, false, 10);
        lamp(b, c + Vec3::X * 0.012, Vec3::X, 0.068, LAMP, false, 10);
        // Rectangular indicator round the wing corner beside it.
        b.colour = AMBER;
        b.cuboid(
            Vec3::new(xg - 0.02, 0.635, s * 0.77),
            Vec3::new(0.03, 0.045, 0.03),
            Quat::IDENTITY,
        );
        // Round driving lamps on the bumper, inboard.
        b.colour = DARK;
        b.cuboid(
            Vec3::new(xg + 0.005, 0.50, s * 0.30),
            Vec3::new(0.012, 0.04, 0.04),
            Quat::IDENTITY,
        );
        lamp(
            b,
            Vec3::new(xg + 0.017, 0.505, s * 0.30),
            Vec3::X,
            0.04,
            LAMP,
            false,
            8,
        );
    }
    // Split chrome front bumper: a short quarter bumper each side; slim one at the back.
    for s in [-1.0f32, 1.0] {
        let (h, y) = (0.022, 0.45);
        let xe = 1.93 - h;
        let pts = [
            Vec3::new(1.70, y, s * 0.78),
            Vec3::new(1.86, y, s * 0.76),
            Vec3::new(xe, y, s * 0.70),
            Vec3::new(xe, y, s * 0.40),
        ];
        bumper(b, &pts, h, CHROME);
    }
    end_bumper(b, -1.93, 0.45, 0.022, 0.70, 0.775, 0.20, CHROME);

    // Flat bonnet edges; the door, its handle; the black band low on the flanks.
    b.colour = shade(paint, 0.6);
    for s in [-1.0f32, 1.0] {
        let pts: Vec<Vec3> = [0.92, 1.86]
            .iter()
            .map(|&x| body.top_pt(x, s * 0.70))
            .collect();
        line_lifted(b, &pts, Vec3::Y, 0.010, 0.006);
    }
    door_lines(
        b,
        &body,
        &[0.86, -0.27],
        &[0.22, 0.50, 0.66, 0.86],
        shade(paint, 0.55),
    );
    handles(b, &body, &[(-0.14, 0.80)]);
    b.colour = SATIN_BLACK;
    for s in [-1.0f32, 1.0] {
        for (x0, x1) in [
            (1.86, xf + ra + 0.01),
            (xf - ra - 0.01, xr + ra + 0.01),
            (xr - ra - 0.01, -1.87),
        ] {
            let pts: Vec<Vec3> = [x0, x1].iter().map(|&x| body.side_pt(x, 0.30, s)).collect();
            line(b, &pts, Vec3::Z * s, 0.07);
        }
    }
    // Bright frame along the window line, the divider before the quarter window.
    b.colour = CHROME;
    for s in [-1.0f32, 1.0] {
        let pts: Vec<Vec3> = [0.86, -0.86]
            .iter()
            .map(|&x| body.side_pt(x, 0.858, s))
            .collect();
        line(b, &pts, Vec3::new(0.0, 0.5, s), 0.012);
        let y1 = ring(&body.at(-0.27))[BELT + 1].y;
        let q = [
            body.side_pt(-0.24, 0.86, s),
            body.side_pt(-0.29, 0.86, s),
            body.side_pt(-0.29, y1, s),
            body.side_pt(-0.24, y1, s),
        ];
        patch(b, &q, Vec3::Z * s, 0.004);
    }

    // Tail: small horizontal lamps, plate.
    let xb = -1.93;
    for s in [-1.0f32, 1.0] {
        b.colour = RED;
        b.cuboid(
            Vec3::new(xb + 0.008, 0.74, s * 0.58),
            Vec3::new(0.012, 0.04, 0.12),
            Quat::IDENTITY,
        );
    }
    b.colour = PLATE;
    b.cuboid(
        Vec3::new(xb + 0.004, 0.62, 0.0),
        Vec3::new(0.006, 0.05, 0.15),
        Quat::IDENTITY,
    );
}

// ---- Cup hatchback ---------------------------------------------------------------------
//
// A five-door front-drive supermini of about 2000 in one-make club circuit trim. The road
// car's published figures used: 1.634 m wide, wheelbase 2.446 m. The body's own figures as
// drawn: 3.828 m long, 1.320 m high, tracks 1.429 / 1.384 m (the database's road car is
// 3.823 m long and 1.397 m high on tracks of 1.434 / 1.378 m: the drawn length and tracks
// are within 6 mm of those, the height is the race stance, 40 mm lowered on wheels about
// 30 mm smaller). The rest is measured from one three-quarter view of a car in
// this trim, its camera recovered from the two near wheels (the wheelbase gives the
// scale): the overhangs (0.77 / 0.612 m), the tyres (13-inch slicks 0.50 m across and
// 0.185 m wide, their tops level with the arches), the roof (1.32 m: the road car's less
// the race stance, the body sitting lower over the smaller wheels), the window line, the screen
// pillars, the lamps and the bumpers.

/// The cup hatchback's bare cabin (floor, inner panels) and its roll cage.
const PEPERINA_CABIN: [f32; 4] = [0.30, 0.31, 0.33, 1.0];
/// The driven cup hatchback's headlining: the roof's inside left in pale grey primer.
#[cfg(test)]
const PEPERINA_LINING: [f32; 4] = [0.78, 0.78, 0.76, 1.0];
const PEPERINA_CAGE: [f32; 4] = [0.86, 0.87, 0.86, 1.0];
/// The white of its liveries, number panels and wheels.
const PEPERINA_WHITE: [f32; 4] = [0.93, 0.93, 0.91, 1.0];
/// Its clear headlamp lenses' outer, amber-tinted ends.
const PEPERINA_AMBER_LENS: [f32; 4] = [0.90, 0.74, 0.40, 1.0];
/// Its clear headlamp lenses.
const PEPERINA_LENS: [f32; 4] = [0.58, 0.66, 0.75, 1.0];

/// The cup hatchback's two-tone livery by palette colour index: (whether the front of the
/// car wears the first tone and the rear the second, or the other way round; the first
/// tone, which carries the white number panels; the second). White with the palette
/// colour, split on a diagonal across the doors; the pale paints go with anthracite
/// instead, which then carries the panels.
pub fn peperina_livery(colour: usize) -> (bool, [f32; 4], [f32; 4]) {
    let c = colour % PALETTE.len();
    let paint = PALETTE[c].1;
    let pale = paint[0] + paint[1] + paint[2] > 2.2;
    let (first, second) = if pale {
        (PALETTE[13].1, paint)
    } else {
        (paint, PEPERINA_WHITE)
    };
    (c % 2 == 0, first, second)
}

/// A racing slick on a white five-spoke wheel at the origin (axle along Z, outer face
/// towards `side`): a plain smooth tread with square shoulders (a corner straight up and
/// one straight down), a plain sidewall, the rim's lip, a dark dish behind five flat
/// spokes and a hub. 95 triangles.
fn slick_wheel(b: &mut MeshBuilder, side: f32, r: f32, width: f32, r_rim: f32, rim: [f32; 4]) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    const N: usize = 10;
    let hw = 0.5 * width;
    let at = |k: usize, rr: f32, z: f32| {
        let a = FRAC_PI_2 + (k % N) as f32 / N as f32 * TAU;
        Vec3::new(rr * a.cos(), rr * a.sin(), side * z)
    };
    let axis_in = -Vec3::Z * side * 2.0;
    let axis_out = Vec3::Z * side * 2.0;
    let (z_lip, z_well, r_well) = (hw - 0.004, hw - 0.024, 0.87 * r_rim);
    b.colour = TYRE;
    for k in 0..N {
        let j = k + 1;
        b.quad(
            at(k, r, hw),
            at(j, r, hw),
            at(j, r, -hw),
            at(k, r, -hw),
            Some(Vec3::ZERO),
        );
        b.quad(
            at(k, r, hw),
            at(j, r, hw),
            at(j, r_rim, z_lip),
            at(k, r_rim, z_lip),
            Some(axis_in),
        );
        b.tri(
            -Vec3::Z * side * hw,
            at(k, r, -hw),
            at(j, r, -hw),
            Some(axis_out),
        );
    }
    b.colour = rim;
    for k in 0..N {
        let j = k + 1;
        b.quad(
            at(k, r_rim, z_lip),
            at(j, r_rim, z_lip),
            at(j, r_well, z_well),
            at(k, r_well, z_well),
            Some(axis_in),
        );
    }
    b.colour = [0.13, 0.13, 0.14, 1.0];
    let deep = Vec3::Z * side * (hw - 0.07);
    for k in 0..N {
        b.tri(
            deep,
            at(k, r_well, z_well),
            at(k + 1, r_well, z_well),
            Some(axis_in),
        );
    }
    b.colour = rim;
    let (r0, r1) = (0.26 * r_rim, 0.88 * r_rim);
    for m in 0..5 {
        let a = FRAC_PI_2 + m as f32 / 5.0 * TAU;
        let (d, p) = (
            Vec3::new(a.cos(), a.sin(), 0.0),
            Vec3::new(-a.sin(), a.cos(), 0.0),
        );
        let (z0, z1) = (Vec3::Z * side * (hw - 0.034), Vec3::Z * side * (hw - 0.022));
        b.quad(
            d * r0 - p * 0.034 + z0,
            d * r0 + p * 0.034 + z0,
            d * r1 + p * 0.024 + z1,
            d * r1 - p * 0.024 + z1,
            Some(axis_in),
        );
    }
    let cap = Vec3::Z * side * (hw - 0.024);
    let hub = |m: usize| {
        let a = FRAC_PI_2 + (m % 5) as f32 / 5.0 * TAU;
        Vec3::new(
            0.36 * r_rim * a.cos(),
            0.36 * r_rim * a.sin(),
            side * (hw - 0.033),
        )
    };
    for m in 0..5 {
        b.tri(cap, hub(m), hub(m + 1), Some(axis_in));
    }
}

/// A strip `half` high standing `lift` proud of a body, swept through `pts` (each a point
/// on the surface) and facing away from the upright axis through `centre`.
fn rub_strip(b: &mut MeshBuilder, pts: &[Vec3], centre: Vec3, half: f32, lift: f32) {
    let out = |p: Vec3| {
        let d = Vec3::new(p.x - centre.x, 0.0, p.z - centre.z);
        p + d.normalize_or_zero() * lift
    };
    for w in pts.windows(2) {
        let (p, q, h) = (out(w[0]), out(w[1]), Vec3::Y * half);
        let inside = Vec3::new(centre.x, p.y, centre.z);
        b.quad(p - h, q - h, q + h, p + h, Some(inside));
        // (its upper edge back to the body)
        b.quad(p + h, q + h, w[1] + h, w[0] + h, Some(inside - Vec3::Y));
    }
}

/// 3.828 × 1.634 × 1.320 m, wheelbase 2.446 m, tracks 1.429 / 1.384 m, slicks on white
/// 13-inch five-spoke wheels (0.50 m, 0.185 m wide), overhangs 0.77 / 0.612 m, 0.17 m
/// clear of the ground. A nose round in plan: a deep bumper with a rub strip, a plate and
/// a wide lower intake; above it, leaning back, a slim grille slot between clear
/// teardrop lamps that run round into the wings under the bonnet's edge, amber at their
/// outer ends. A short domed bonnet; the screen's base bowed forward of the pillars'
/// feet, the pillars raked about 50 degrees; a tall glasshouse, the roof rising a little
/// to the rear doors and running on flat to a small lip at the tail; an upright
/// tailgate, its window raked about 30 degrees over a near-vertical panel with compact
/// lamps at the waist round the corners and a blank plate between them; a deep rear
/// bumper with a dark upper band. Five doors, a black B pillar, a thick C pillar leaning
/// forward at its front edge; black rub strips on the front bumper and along the doors,
/// black door mirrors, a round filler flap on the left rear quarter. The lofted panels
/// are smooth-shaded.
///
/// In race trim: the windscreen and the door windows are clear (left open), showing a
/// bare cabin with a roll cage (main hoop with a diagonal, roof and screen-pillar bars, a
/// header bar, door bars, rear stays), one bucket seat and a wheel on the left, a plain
/// dashboard, no rear seats; a dark band across the top of the screen. Liveries by colour
/// index (`peperina_livery`): two tones split on a diagonal across the doors with a parallel
/// stripe, plain white number panels on the doors and a plain white roundel on the bonnet
/// or the roof.
fn peperina(vm: &mut VehicleMesh, colour: usize) {
    let (front, first, second) = peperina_livery(colour);
    let kind = VehicleKind::Peperina;
    let sp = spec(kind);
    let ([xf, xr], rw) = (sp.axle_x(), sp.axle_height());
    let ra = 0.265;
    // The shell stops short of the overall length by the bumpers' rub strips.
    let xn = 0.5 * sp.length - 0.010;
    // (x, underside, [widest point, window sill, top], half widths there, roof edge
    // radius, crown)
    let k = |x: f32, yb: f32, y: [f32; 3], w: [f32; 3], ct: f32, crown: f32| Sec {
        x,
        yb,
        ysplit: y[0],
        ybelt: y[1],
        ytop: y[2],
        hwb: w[0] - 0.022,
        hw: w[0],
        hwbelt: w[1],
        hwt: w[2],
        cb: 0.05,
        ct,
        crown,
        soft: 0.0,
    };
    // The bonnet's rear edge, the screen pillars' feet behind it (the screen's base is
    // bowed forward between them), the header, the B pillar's rear edge, the rear door
    // window's rear edge.
    let (x_bonnet, x_foot, x_header, x_peak, x_c) = (0.95, 0.72, 0.20, -0.21, -0.93);
    // The rear door window's end (over the axle), the roof's end at the tailgate's
    // hinges and that window's base.
    let (xe, (x_end, x_base)) = (xr, PEPERINA_TAILGATE);
    // The lamps' clear and amber lengths of the nose.
    let (x_lens, x_amber, x_wing) = (xn - 0.030, xn - 0.150, xn - 0.200);
    let body = Body {
        keys: vec![
            // The bumper's face; above it the grille and the lamps lean back, the nose
            // round in plan.
            k(xn, 0.22, [0.475, 2.0, 0.490], [0.300, 0.280, 0.260], 0.03, 0.0),
            k(x_lens, 0.175, [0.505, 2.0, 0.505], [0.470, 0.390, 0.380], 0.03, -0.010),
            k(xn - 0.090, 0.16, [0.505, 2.0, 0.645], [0.585, 0.555, 0.545], 0.03, -0.070),
            k(x_amber, 0.165, [0.505, 2.0, 0.655], [0.670, 0.615, 0.605], 0.03, -0.030),
            k(x_wing, 0.20, [0.520, 2.0, 0.668], [0.725, 0.665, 0.655], 0.03, 0.0),
            // The short domed bonnet, rising to the screen.
            k(xf + ra, 0.25, [0.60, 2.0, 0.745], [0.800, 0.765, 0.705], 0.04, 0.018),
            k(x_bonnet, 0.17, [0.60, 2.0, 0.850], [0.809, 0.775, 0.740], 0.04, 0.012),
            k(x_foot, 0.17, [0.60, 0.836, 0.866], [0.809, 0.775, 0.755], 0.04, 0.0),
            // The screen pillars, raked about 50 degrees, and the roof, rising a little to
            // its highest point over the rear doors.
            k(x_header, 0.17, [0.60, 0.838, 1.265], [0.809, 0.772, 0.610], 0.05, 0.012),
            k(x_peak, 0.17, [0.60, 0.845, 1.290], [0.809, 0.772, 0.610], 0.05, 0.012),
            k(x_c, 0.17, [0.60, 0.865, 1.308], [0.809, 0.772, 0.600], 0.05, 0.012),
            // The roof runs on flat to the tail; the upright tailgate: its window raked
            // about 30 degrees, the panel under it near vertical, the deep bumper.
            k(x_end, 0.20, [0.60, 0.888, 1.290], [0.795, 0.760, 0.565], 0.08, 0.010),
            k(x_base, 0.25, [0.60, 2.0, 0.905], [0.765, 0.745, 0.700], 0.05, 0.004),
            k(x_base - 0.018, 0.25, [0.56, 2.0, 0.615], [0.755, 0.740, 0.700], 0.03, 0.0),
            k(-xn + 0.012, 0.26, [0.50, 2.0, 0.585], [0.700, 0.690, 0.660], 0.03, 0.0),
            k(-xn, 0.33, [0.47, 2.0, 0.560], [0.560, 0.550, 0.520], 0.03, 0.0),
        ],
        arches: vec![(xf, ra, rw), (xr, ra, rw)],
    };
    // Along the length: the open screen and door windows, the black B pillar, the
    // tailgate's window.
    let screen = (x_foot, x_header);
    let x_door = 0.64;
    let doors = [(x_door, -0.13), (x_peak, xe)];
    let b_pillar = (-0.13, x_peak);
    let rear_window = (x_end, x_base);
    // The livery's split: the lofted panels change tone at a station, the diagonal is
    // laid over the doors below.
    let xs = if front { x_header } else { x_peak };
    let tone = move |x: f32| if (x > xs) == front { first } else { second };
    let fill = |band: Band, x: f32, _y: f32| match band {
        Band::Bottom => Fill::Skip,
        Band::Green if in_any(x, &doors) => Fill::Skip,
        Band::Green if in_any(x, &[b_pillar]) => Fill::Paint(SATIN_BLACK),
        Band::Top if in_any(x, &[(x_bonnet, x_header)]) => Fill::Skip,
        Band::Top if in_any(x, &[rear_window]) => Fill::Glass,
        // (the lamps: the nose's flanks under the bonnet's edge, round into the wings)
        Band::Upper | Band::Green | Band::Edge if in_any(x, &[(x_lens, x_amber)]) => {
            Fill::Paint(PEPERINA_LENS)
        }
        Band::Upper | Band::Green | Band::Edge if in_any(x, &[(x_amber, x_wing)]) => {
            Fill::Paint(PEPERINA_AMBER_LENS)
        }
        // (the screen pillars in the roof's tone)
        Band::Edge | Band::Rim if in_any(x, &[screen]) => Fill::Paint(tone(x_header - 0.01)),
        Band::Under => Fill::Paint(shade(tone(x), 0.7)),
        _ => Fill::Paint(tone(x)),
    };
    // (the arches, rounder than their five stations)
    let mut stations = vec![x_door, -0.13];
    for xa in [xf, xr] {
        stations.extend([-0.87, -0.34, 0.34, 0.87].map(|f| xa + f * ra));
    }
    let n0 = vm.body.pos.len();
    body.loft(
        vm,
        &stations,
        &fill,
        Fill::Paint(tone(xn)),
        Fill::Paint(tone(-xn)),
    );
    // The panels shade as smooth surfaces; the bumpers' ledges and the edges of the open
    // windows stay sharp. So do the arch lips (`smooth_panels`).
    let n1 = vm.body.pos.len();
    smooth_panels(&mut vm.body, &body, n0..n1, 42.0, [xf, xr], ra);

    let wheels = vm.wheels;
    let b = &mut vm.body;
    wheels_and_wells(b, kind, first, ra, 0.18, wheels);

    // A point of a section's ring on the right (`s` 1) or the left (-1).
    let pt = |x: f32, i: usize, s: f32| {
        let p = ring(&body.at(x))[i];
        Vec3::new(p.x, p.y, p.z * s)
    };
    // The same, `d` in from the skin.
    let inner = |x: f32, i: usize, s: f32, d: f32| pt(x, i, s) - Vec3::Z * s * d;
    let floor = 0.21;

    // ---- The bare cabin: the panels' inner faces, seen through the open windows. ----
    b.colour = PEPERINA_CABIN;
    for s in [-1.0f32, 1.0] {
        let far = Vec3::new(0.0, 0.9, s * 5.0);
        // The screen pillar, the corner ahead of the door window and the B pillar.
        for w in [screen.0, x_door, x_header].windows(2) {
            for i in [BELT + 1, BELT + 2] {
                let q = [
                    pt(w[0], i, s),
                    pt(w[0], i + 1, s),
                    pt(w[1], i + 1, s),
                    pt(w[1], i, s),
                ];
                b.quad(q[0], q[1], q[2], q[3], Some(far));
            }
        }
        for (x0, x1) in [(screen.0, x_door), b_pillar] {
            let q = [
                pt(x0, BELT, s),
                pt(x0, BELT + 1, s),
                pt(x1, BELT + 1, s),
                pt(x1, BELT, s),
            ];
            b.quad(q[0], q[1], q[2], q[3], Some(far));
        }
        // The side below the windows, and all of it behind the rear door's.
        for w in [screen.0, x_peak, xe, x_end, x_base].windows(2) {
            let lo = |x: f32| Vec3::new(x, floor, inner(x, BELT, s, 0.004).z);
            b.quad(
                lo(w[0]),
                inner(w[0], BELT, s, 0.004),
                inner(w[1], BELT, s, 0.004),
                lo(w[1]),
                Some(far),
            );
        }
        b.quad(
            inner(xe, BELT, s, 0.004),
            inner(x_end, BELT, s, 0.004),
            inner(x_end, BELT + 1, s, 0.004),
            inner(xe, BELT + 1, s, 0.004),
            Some(far),
        );
        // The C pillar's front edge leans forward to the roof: outside in the paint,
        // inside in the cabin's.
        let g = [pt(xe, BELT, s), pt(xe, BELT + 1, s), pt(xe + 0.22, BELT + 1, s)];
        b.tri(g[0], g[1], g[2], Some(far));
        b.colour = tone(xe);
        b.tri(g[0], g[1], g[2], Some(Vec3::new(g[0].x, g[0].y, 0.0)));
        b.colour = PEPERINA_CABIN;
    }
    // The headlining (under the roof rails), the tailgate's inside, the floor, the
    // bulkhead under the dashboard.
    let up = Vec3::Y * 5.0;
    for w in [x_header, x_peak, xe, x_end].windows(2) {
        b.quad(
            pt(w[0], BELT + 1, -1.0),
            pt(w[0], BELT + 1, 1.0),
            pt(w[1], BELT + 1, 1.0),
            pt(w[1], BELT + 1, -1.0),
            Some(up),
        );
    }
    let back = Vec3::new(-5.0, 1.0, 0.0);
    b.quad(
        pt(x_end, BELT + 1, -1.0),
        pt(x_end, BELT + 1, 1.0),
        pt(x_base, BELT + 1, 1.0),
        pt(x_base, BELT + 1, -1.0),
        Some(back),
    );
    let (zb, yb) = (pt(x_base, BELT, 1.0).z - 0.004, pt(x_base, BELT + 1, 1.0).y);
    b.quad(
        Vec3::new(x_base, yb, -zb),
        Vec3::new(x_base, yb, zb),
        Vec3::new(x_base, floor, zb),
        Vec3::new(x_base, floor, -zb),
        Some(back),
    );
    let x_wall = x_foot;
    let zw = 0.766;
    b.quad(
        Vec3::new(x_wall, floor, -zw),
        Vec3::new(x_wall, floor, zw),
        Vec3::new(x_wall, 0.78, zw),
        Vec3::new(x_wall, 0.78, -zw),
        Some(Vec3::X * 5.0),
    );
    b.colour = shade(PEPERINA_CABIN, 0.7);
    b.quad(
        Vec3::new(x_wall, floor, -zw),
        Vec3::new(x_wall, floor, zw),
        Vec3::new(x_base, floor, zw),
        Vec3::new(x_base, floor, -zw),
        Some(-up),
    );
    // A plain dashboard, its top running forward under the screen to the bonnet's edge;
    // one bucket seat and a wheel on the left.
    b.colour = MATT_BLACK;
    b.cuboid(
        Vec3::new(0.62, 0.762, 0.0),
        Vec3::new(0.12, 0.060, 0.74),
        Quat::IDENTITY,
    );
    b.quad(
        pt(x_bonnet, BELT + 1, -1.0),
        pt(x_bonnet, BELT + 1, 1.0),
        pt(x_foot, BELT + 1, 1.0),
        pt(x_foot, BELT + 1, -1.0),
        Some(-up),
    );
    b.colour = SATIN_BLACK;
    let zd = -0.36;
    b.cuboid(
        Vec3::new(0.02, 0.32, zd),
        Vec3::new(0.24, 0.06, 0.20),
        Quat::IDENTITY,
    );
    b.cuboid(
        Vec3::new(-0.26, 0.69, zd),
        Vec3::new(0.05, 0.33, 0.20),
        Quat::from_rotation_z(0.2),
    );
    let (hub, col) = (Vec3::new(0.34, 0.88, zd), Vec3::new(-1.0, 0.35, 0.0));
    lamp(b, hub, col, 0.165, SATIN_BLACK, false, 8);
    lamp(b, hub, -col, 0.165, SATIN_BLACK, false, 8);

    // The roll cage: the main hoop behind the seat with its diagonal, a bar along each
    // roof rail and down each screen pillar to the floor, a bar across the header, a door
    // bar each side and the stays back to the rear arches.
    b.colour = PEPERINA_CAGE;
    let tube = 0.019;
    let x_hoop = -0.33;
    let foot = |s: f32| Vec3::new(x_hoop, floor, s * 0.70);
    let knee = |s: f32| Vec3::new(x_hoop, 0.83, s * 0.71);
    let top = |s: f32| Vec3::new(x_hoop, 1.195, s * 0.535);
    let head = |s: f32| Vec3::new(0.17, 1.185, s * 0.535);
    let dash = |s: f32| Vec3::new(0.64, 0.845, s * 0.68);
    for s in [-1.0f32, 1.0] {
        b.prism(foot(s), knee(s), tube);
        b.prism(knee(s), top(s), tube);
        b.prism(top(s), head(s), tube);
        b.prism(head(s), dash(s), tube);
        b.prism(dash(s), Vec3::new(0.68, floor, s * 0.70), tube);
        b.prism(
            Vec3::new(x_hoop, 0.40, s * 0.705),
            Vec3::new(0.67, 0.74, s * 0.70),
            tube,
        );
        b.prism(top(s), Vec3::new(xr + 0.12, rw + ra - 0.01, s * 0.50), tube);
    }
    b.prism(top(-1.0), top(1.0), tube);
    b.prism(head(-1.0), head(1.0), tube);
    b.prism(top(-1.0), foot(1.0), tube);

    // ---- The livery over the doors: the diagonal edge of the split and a stripe
    // parallel to it, from the sill to the window line; plain white number panels. ----
    let y_sill = 0.225;
    let y_crease = 0.60;
    let y_sill_line = |x: f32| ring(&body.at(x))[BELT].y - 0.003;
    let dir = if front { -1.0 } else { 1.0 };
    // (the edge's x at height y: at the station on the window line, 0.69 m on at the sill)
    let edge = |y: f32| xs + dir * 0.66 * ((0.82 - y) / (0.82 - y_sill)).max(0.0);
    for s in [-1.0f32, 1.0] {
        let flat = |b: &mut MeshBuilder, q: [(f32, f32); 4], lift: f32| {
            let p = q.map(|(x, y)| body.side_pt(x, y, s) + Vec3::Z * s * lift);
            b.quad(
                p[0],
                p[1],
                p[2],
                p[3],
                Some((p[0] + p[2]) * 0.5 - Vec3::Z * s),
            );
        };
        b.colour = first;
        let (e0, e1) = (edge(y_sill), edge(y_crease));
        // (from just inside the lofted first tone)
        let x0 = xs - dir * 0.02;
        flat(
            b,
            [(x0, y_sill), (e0, y_sill), (e1, y_crease), (x0, y_crease)],
            0.004,
        );
        flat(
            b,
            [
                (x0, y_crease),
                (e1, y_crease),
                (xs, y_sill_line(xs)),
                (x0, y_sill_line(x0)),
            ],
            0.004,
        );
        let (g, w) = (dir * 0.12, dir * 0.15);
        flat(
            b,
            [
                (e0 + g, y_sill),
                (e0 + g + w, y_sill),
                (e1 + g + w, y_crease),
                (e1 + g, y_crease),
            ],
            0.004,
        );
        let (t0, t1) = (xs + g, xs + g + w);
        flat(
            b,
            [
                (e1 + g, y_crease),
                (e1 + g + w, y_crease),
                (t1, y_sill_line(t1)),
                (t0, y_sill_line(t0)),
            ],
            0.004,
        );
        // The number panel, on the door that wears the first tone.
        b.colour = WHITE;
        let (p0, p1) = if front { (0.68, 0.40) } else { (-0.46, -0.74) };
        flat(
            b,
            [
                (p0, 0.615),
                (p1, 0.615),
                (p1, y_sill_line(p1) - 0.012),
                (p0, y_sill_line(p0) - 0.012),
            ],
            0.0055,
        );

        // Door cuts, recessed black handles, the black strip along the side, the mirror.
        b.colour = shade(PEPERINA_CABIN, 0.6);
        for x in [0.74, -0.17] {
            let pts: Vec<Vec3> = [y_sill, y_crease, y_sill_line(x)]
                .iter()
                .map(|&y| body.side_pt(x, y, s))
                .collect();
            line_lifted(b, &pts, Vec3::Z * s, 0.010, 0.007);
        }
        let pts: Vec<Vec3> = [
            (-1.335, y_sill_line(-1.335)),
            (-1.335, 0.62),
            (-1.12, 0.53),
            (-1.03, 0.36),
            (-1.03, y_sill),
        ]
        .iter()
        .map(|&(x, y)| body.side_pt(x, y, s))
        .collect();
        line_lifted(b, &pts, Vec3::Z * s, 0.010, 0.007);
        b.colour = SATIN_BLACK;
        for (x, y) in [(-0.04, 0.715), (-1.20, 0.745)] {
            flat(
                b,
                [(x, y), (x - 0.11, y), (x - 0.11, y + 0.035), (x, y + 0.035)],
                0.007,
            );
        }
        let (p, q) = (
            body.side_pt(0.55, 0.49, s),
            body.side_pt(xr + ra + 0.012, 0.49, s),
        );
        let (o, h) = (Vec3::Z * s * 0.008, Vec3::Y * 0.022);
        b.quad(p + o - h, q + o - h, q + o + h, p + o + h, Some(p - o));
        b.quad(p + o + h, q + o + h, q + h, p + h, Some(p - h));
        lamp(
            b,
            body.side_pt(0.77, 0.49, s),
            Vec3::Z * s,
            0.022,
            AMBER,
            false,
            6,
        );
        b.colour = SATIN_BLACK;
        b.cuboid(
            Vec3::new(0.57, 0.885, s * 0.845),
            Vec3::new(0.035, 0.040, 0.075),
            Quat::IDENTITY,
        );
        b.colour = [0.62, 0.68, 0.74, 1.0];
        b.quad(
            Vec3::new(0.534, 0.855, s * 0.79),
            Vec3::new(0.534, 0.855, s * 0.905),
            Vec3::new(0.534, 0.915, s * 0.905),
            Vec3::new(0.534, 0.915, s * 0.79),
            Some(Vec3::new(1.0, 0.9, s * 0.85)),
        );
    }
    // The plain white roundel: on the bonnet where the front wears the first tone, else
    // on the roof.
    b.colour = WHITE;
    let (xc, r) = if front { (1.32, 0.19) } else { (-0.62, 0.24) };
    let disc: Vec<Vec3> = (0..8)
        .map(|i| {
            let a = i as f32 / 8.0 * std::f32::consts::TAU;
            body.top_pt(xc + r * a.cos(), r * a.sin())
        })
        .collect();
    surface_fan(
        b,
        &disc,
        body.top_pt(xc, 0.0) + Vec3::Y * 0.005,
        Vec3::Y,
        0.005,
    );

    // ---- The face (the lamps are bands of the loft): the slim grille slot between
    // them, the wide lower intake, a blank plate; the bonnet's two soft creases,
    // the black scuttle and one wiper. ----
    for s in [-1.0f32, 1.0] {
        b.colour = shade(tone(xn), 0.8);
        let pts: Vec<Vec3> = [(x_wing, 0.46), (xf + ra, 0.55), (x_bonnet + 0.02, 0.63)]
            .iter()
            .map(|&(x, z)| body.top_pt(x, s * z))
            .collect();
        line_lifted(b, &pts, Vec3::Y, 0.012, 0.005);
        // The grille's half: a slim slot on the leaning face under the bonnet's lip,
        // rounded off towards the lamp.
        b.colour = SATIN_BLACK;
        let slot: Vec<Vec3> = [
            (x_lens - 0.008, 0.0),
            (x_lens - 0.010, 0.25),
            (x_lens - 0.030, 0.31),
            (x_lens - 0.050, 0.27),
            (x_lens - 0.052, 0.0),
        ]
        .iter()
        .map(|&(x, z)| body.top_pt(x, s * z))
        .collect();
        patch(b, &slot, Vec3::new(1.0, 1.0, 0.0), 0.007);
    }
    b.colour = SATIN_BLACK;
    end_patch(b, &body, -0.40, 0.40, 0.225, 0.295, 1.0, 0.006);
    b.colour = PLATE;
    end_patch(b, &body, -0.25, 0.25, 0.335, 0.420, 1.0, 0.004);
    b.colour = SATIN_BLACK;
    let sc: Vec<Vec3> = [-0.70f32, 0.0, 0.70]
        .iter()
        .map(|&z| body.top_pt(x_bonnet + 0.012, z))
        .collect();
    line_lifted(b, &sc, Vec3::new(0.3, 1.0, 0.0), 0.05, 0.006);
    for z in [-0.33f32, 0.33] {
        // (the bonnet's pins)
        lamp(b, body.top_pt(0.99, z), Vec3::Y, 0.016, DARK, false, 6);
    }
    b.colour = DARK;
    let wiper = [body.top_pt(0.92, 0.52), body.top_pt(0.895, -0.05)];
    line_lifted(b, &wiper, Vec3::new(0.6, 1.0, 0.0), 0.012, 0.014);

    // The bumpers' black rub strips, wrapped round the corners to the arches; a blank
    // plate on the tailgate, the tailpipe.
    b.colour = SATIN_BLACK;
    let wrap = |y: f32, side_x: [f32; 2], zs: [f32; 4], dir: f32| -> Vec<Vec3> {
        let half: Vec<Vec3> = side_x
            .iter()
            .map(|&x| body.side_pt(x, y, 1.0))
            .chain(zs.iter().map(|&z| body.end_pt(y, z, dir)))
            .collect();
        let mirror = half.iter().rev().map(|p| Vec3::new(p.x, p.y, -p.z));
        half.iter()
            .copied()
            .chain([body.end_pt(y, 0.0, dir)])
            .chain(mirror)
            .collect()
    };
    let strip = wrap(
        0.475,
        [xf + ra + 0.012, xn - 0.27],
        [0.69, 0.60, 0.47, 0.25],
        1.0,
    );
    rub_strip(b, &strip, Vec3::new(1.25, 0.0, 0.0), 0.028, 0.010);
    // (the rear bumper's dark upper band, in line with the doors' strips)
    let strip = wrap(
        0.515,
        [xr - ra - 0.012, x_base],
        [0.70, 0.64, 0.50, 0.26],
        -1.0,
    );
    rub_strip(b, &strip, Vec3::new(-1.30, 0.0, 0.0), 0.042, 0.010);
    // The tail: compact lamps at the waist, wrapped round the corners, a blank plate
    // between them, the wiper, the roof's lip over the glass, the tailpipe; the filler
    // flap on the left rear quarter.
    let (y0, y1) = (0.70, 0.86);
    for s in [-1.0f32, 1.0] {
        let rear = |z: f32, y: f32| body.end_pt(y, s * z, -1.0) - Vec3::X * 0.006;
        let side = |x: f32, y: f32| body.side_pt(x, y, s) + Vec3::Z * s * 0.006;
        let inside = Vec3::new(-1.5, 0.78, s * 0.4);
        b.colour = AMBER;
        b.quad(rear(0.36, y0), rear(0.47, y0), rear(0.47, y1), rear(0.36, y1), Some(inside));
        b.colour = RED;
        b.quad(rear(0.47, y0), rear(0.69, y0), rear(0.69, y1), rear(0.47, y1), Some(inside));
        // (round the corner)
        let (c0, c1) = (rear(0.69, y0), rear(0.69, y1));
        b.quad(c0, side(x_base + 0.07, y0), side(x_base + 0.07, y1), c1, Some(inside));
    }
    b.colour = PLATE;
    end_patch(b, &body, -0.26, 0.26, 0.71, 0.82, -1.0, 0.006);
    b.colour = DARK;
    let wiper = [body.top_pt(x_base + 0.02, -0.02), body.top_pt(x_base + 0.09, 0.40)];
    line_lifted(b, &wiper, Vec3::new(-1.0, 0.6, 0.0), 0.014, 0.012);
    b.cuboid(
        Vec3::new(-xn + 0.03, 0.275, -0.36),
        Vec3::new(0.05, 0.024, 0.024),
        Quat::IDENTITY,
    );
    b.colour = tone(x_end);
    let z = pt(x_end, CROWN - 1, 1.0).z;
    let lip = [
        body.top_pt(x_end, -z),
        body.top_pt(x_end, z),
        body.top_pt(x_end, z) - Vec3::new(0.035, 0.012, 0.0),
        body.top_pt(x_end, -z) - Vec3::new(0.035, 0.012, 0.0),
    ];
    b.quad(lip[0], lip[1], lip[2], lip[3], Some(Vec3::new(-1.0, 0.0, 0.0)));
    let flap = body.side_pt(-1.50, 0.70, -1.0);
    lamp(b, flap, -Vec3::Z, 0.055, shade(tone(-1.50), 0.86), false, 8);

    // ---- Glass: a dark band across the top of the open screen. ----
    let g = &mut vm.glass;
    for s in [-1.0f32, 1.0] {
        let z = s * (pt(x_header, CROWN - 1, 1.0).z + 0.02);
        let q = [
            body.top_pt(x_header, 0.0),
            body.top_pt(x_header, z),
            body.top_pt(x_header + 0.13, z),
            body.top_pt(x_header + 0.13, 0.0),
        ];
        g.quad(q[0], q[1], q[2], q[3], Some(Vec3::new(0.3, 0.0, 0.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vehicles_within_budget_and_size() {
        for kind in VehicleKind::ALL {
            for colour in 0..PALETTE.len() {
                let vm = build(kind, colour);
                let (n, tris, most) = (kind.name(), vm.triangles(), budget(kind));
                assert!(tris <= most, "{n}: {tris} triangles");
                let faults = size_faults(kind, &vm, true);
                assert!(faults.is_empty(), "{n}: {}", faults.join("; "));
            }
        }
    }

    /// The body alone is the vehicle less its four wheels, and each wheel part is centred
    /// on its axle: the spec's wheel centres are all a driven model needs to place them.
    #[test]
    fn body_builds_without_its_wheels() {
        for kind in VehicleKind::ALL {
            let (full, bare) = (build(kind, 0), build_body(kind, 0));
            let wheel = wheel_part(kind, PALETTE[0].1, 1.0);
            assert_eq!(
                full.triangles(),
                bare.triangles() + 4 * wheel.pos.len() / 3,
                "{}",
                kind.name()
            );
            let sp = super::spec(kind);
            let r = wheel
                .pos
                .iter()
                .map(|p| p[0].hypot(p[1]))
                .fold(0.0f32, f32::max);
            assert!((r - sp.axle_height()).abs() < 1e-4, "{}: {r}", kind.name());
            // No tyre left on the bare body: nothing reaches the ground.
            let low = bare.body.pos.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
            assert!(low > 0.08, "{}: {low}", kind.name());
            let c = sp.wheel_centres();
            assert!((c[0].x - c[2].x - sp.wheelbase).abs() < 1e-5);
            assert!((c[1].z - c[0].z - sp.track[0]).abs() < 1e-5);
            assert!((c[3].z - c[2].z - sp.track[1]).abs() < 1e-5);
        }
    }

    #[test]
    fn show_spec_parses() {
        assert_eq!(parse_show("berta").unwrap(), (VehicleKind::Berta, 0));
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
            parse_show("lepre,orange_red").unwrap(),
            (VehicleKind::Lepre, 12)
        );
        assert_eq!(
            parse_show("camoscio,red,body").unwrap(),
            (VehicleKind::Camoscio, 2)
        );
        assert_eq!(
            parse_show("peperina,sea_blue").unwrap(),
            (VehicleKind::Peperina, 5)
        );
        assert!(parse_show("bus").is_err());
        assert!(parse_show("berta,plaid").is_err());
    }

    /// Every kind's four tyres touch the ground under the contacts `axles` gives, and the
    /// later cars keep to their wheelbases.
    #[test]
    fn wheels_on_the_ground_at_the_axles() {
        for kind in VehicleKind::ALL {
            let vm = build(kind, 0);
            let (xf, xr, track) = kind.axles();
            for (x, z) in [
                (xf, -0.5 * track),
                (xf, 0.5 * track),
                (xr, -0.5 * track),
                (xr, 0.5 * track),
            ] {
                let low = vm
                    .body
                    .pos
                    .iter()
                    .map(|p| Vec3::from(*p))
                    .filter(|p| (p.x - x).abs() < 0.08 && (p.z - z).abs() < 0.1)
                    .map(|p| p.y)
                    .fold(f32::INFINITY, f32::min);
                assert!(
                    low.abs() < 0.03,
                    "{}: tyre at {x:.2},{z:.2} {low:.3} m off the ground",
                    kind.name()
                );
            }
            let want = match kind {
                VehicleKind::Piera => 1.84,
                VehicleKind::Berta => 2.40,
                VehicleKind::Paciosa => 2.58,
                VehicleKind::Codamozza => 2.16,
                VehicleKind::Lepre => 2.45,
                VehicleKind::Camoscio => 2.17,
                VehicleKind::Peperina => 2.446,
            };
            assert!(
                (xf - xr - want).abs() < 1e-4,
                "{}: wheelbase {:.3}",
                kind.name(),
                xf - xr
            );
            assert!(
                0.5 * track < 0.5 * kind.dims().z,
                "{}: track inside the body",
                kind.name()
            );
        }
    }

    /// Period figures per kind: wheelbase, track front / rear, tyre outer diameter and
    /// section, overhangs front / rear, ground clearance [m]. The cup hatchback's tracks
    /// here are the body's own as drawn (1.429 / 1.384 m), not the database's (1.434 /
    /// 1.378 m, which the physics uses): both are within the 2 cm this test allows.
    fn spec(kind: VehicleKind) -> (f32, [f32; 2], f32, f32, [f32; 2], f32) {
        match kind {
            VehicleKind::Piera => (1.84, [1.12, 1.13], 0.50, 0.125, [0.50, 0.63], 0.13),
            VehicleKind::Berta => (2.40, [1.37, 1.36], 0.67, 0.15, [1.00, 0.88], 0.24),
            VehicleKind::Paciosa => (2.58, [1.42, 1.42], 0.59, 0.165, [0.76, 0.93], 0.14),
            VehicleKind::Codamozza => (2.16, [1.28, 1.28], 0.55, 0.135, [0.66, 0.57], 0.14),
            VehicleKind::Lepre => (2.45, [1.31, 1.31], 0.56, 0.145, [0.62, 0.79], 0.14),
            VehicleKind::Camoscio => {
                (2.17, [1.254, 1.258], 0.56, 0.145, [0.64, 0.62], 0.18)
            }
            VehicleKind::Peperina => {
                (2.446, [1.429, 1.384], 0.50, 0.185, [0.77, 0.612], 0.17)
            }
        }
    }

    /// The modelled vehicles against the period figures: wheelbase and track within 2 cm,
    /// tyres (measured on the mesh: the tread's top at the axle, its two edges) within
    /// 1 cm, overhangs and the ground clearance (the body's lowest point between the
    /// wheels) within 3 cm.
    #[test]
    fn vehicles_match_period_figures() {
        for kind in VehicleKind::ALL {
            let (wb, tracks, dia, section, overhang, clearance) = spec(kind);
            let n = kind.name();
            let (xf, xr, track) = kind.axles();
            assert!(
                (xf - xr - wb).abs() <= 0.02,
                "{n}: wheelbase {:.3}",
                xf - xr
            );
            // `axles` gives one track, the mean of front and rear, so it cannot be within
            // 2 cm of both when they differ by more: `apart` (half their difference, 22.5
            // mm for the cup hatchback, whose rear is 45 mm narrower) widens the band for
            // the mean only; each axle's own track is still held to 2 cm.
            let apart = 0.5 * (tracks[0] - tracks[1]).abs();
            for (t, got) in tracks.iter().zip(super::spec(kind).track) {
                assert!(
                    (got - t).abs() <= 0.02 && (track - t).abs() <= 0.02 + apart,
                    "{n}: track {got:.3} (mean {track:.3}), want {t:.3}"
                );
            }
            let half = 0.5 * kind.dims().x;
            assert!(
                (half - xf - overhang[0]).abs() <= 0.03,
                "{n}: front overhang {:.3}",
                half - xf
            );
            assert!(
                (half + xr - overhang[1]).abs() <= 0.03,
                "{n}: rear overhang {:.3}",
                half + xr
            );
            let vm = build(kind, 0);
            let pts: Vec<Vec3> = vm.body.pos.iter().map(|p| Vec3::from(*p)).collect();
            let near = |a: f32, b: f32| (a - b).abs() < 2e-3;
            let tf = super::spec(kind).track[0];
            let tread: Vec<Vec3> = pts
                .iter()
                .copied()
                .filter(|p| {
                    near(p.x, xf)
                        && p.z > 0.0
                        && p.y > 0.5 * dia
                        && p.y < dia + 0.05
                        && (near(p.z, 0.5 * (tf + section)) || near(p.z, 0.5 * (tf - section)))
                })
                .collect();
            let top = tread.iter().map(|p| p.y).fold(0.0f32, f32::max);
            assert!(
                (top - dia).abs() <= 0.01,
                "{n}: tyre diameter {top:.3}, want {dia:.3}"
            );
            let (zlo, zhi) = tread
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
                    (lo.min(p.z), hi.max(p.z))
                });
            assert!(
                (zhi - zlo - section).abs() <= 0.01,
                "{n}: tyre section {:.3}, want {section:.3}",
                zhi - zlo
            );
            // (the 4x4's mud flaps hang behind its wheels: not the body's clearance)
            let flaps = if kind == VehicleKind::Camoscio { 0.06 } else { 0.0 };
            let r = 0.5 * dia + 0.07 + flaps;
            let low = pts
                .iter()
                .filter(|p| (p.x - xf).abs() > r && (p.x - xr).abs() > r)
                .map(|p| p.y)
                .fold(f32::INFINITY, f32::min);
            assert!(
                (low - clearance).abs() <= 0.03,
                "{n}: ground clearance {low:.3}, want {clearance:.3}"
            );
            println!("{n}: wheelbase {:.3} track {track:.3} tyre {top:.3} x {:.3} overhangs {:.3} / {:.3} clearance {low:.3}", xf - xr, zhi - zlo, half - xf, half + xr);
        }
    }

    /// Triangle counts per kind (`-- --nocapture`), and the two draw calls: body and glass
    /// both present.
    #[test]
    fn vehicle_triangle_counts() {
        for kind in VehicleKind::ALL {
            let vm = build(kind, 0);
            println!(
                "{}: {} triangles ({} body, {} glass)",
                kind.name(),
                vm.triangles(),
                vm.body.pos.len() / 3,
                vm.glass.pos.len() / 3
            );
            assert!(!vm.body.pos.is_empty() && !vm.glass.pos.is_empty());
        }
        // The city car's variants (fabric roof, guard loop, slot band) by colour index.
        for c in [0usize, 1, 2, 3] {
            println!(
                "piera colour {c} {:?}: {} triangles",
                piera_variant(c),
                build(VehicleKind::Piera, c).triangles()
            );
        }
    }

    /// The city car against the orthographic drawings it is fitted to (values digitised
    /// from them, metres in the local frame, the wheel centres as datum): the top profile
    /// along the length, the plan half width along the length, the cabin's section, and
    /// where the body ends. A long tail, pointed ends, a long nose or a low or narrow cabin
    /// fail here.
    #[test]
    fn piera_matches_the_drawings() {
        let body = piera_body();
        let top = |x: f32| body.ring(x).iter().map(|p| p.y).fold(0.0f32, f32::max);
        let half = |x: f32| body.ring(x).iter().map(|p| p.z).fold(0.0f32, f32::max);
        // (x, height of the top outline), within 15 mm.
        let profile = [
            (1.30, 0.740),
            (1.20, 0.807),
            (1.05, 0.853),
            (0.85, 0.884),
            (0.65, 1.015),
            (0.55, 1.120),
            (0.35, 1.290),
            (0.00, 1.318),
            (-0.45, 1.303),
            (-0.70, 1.255),
            (-0.85, 1.160),
            (-0.95, 1.051),
            (-1.05, 0.932),
            // (the drawing's outline at -1.15 is 15 mm higher: its louvre cowl)
            (-1.15, 0.821),
            (-1.25, 0.707),
            (-1.385, 0.545),
        ];
        println!("piera profile: x | drawing | model [m]");
        for (x, want) in profile {
            let got = top(x);
            println!("  {x:>6.2} | {want:.3} | {got:.3}");
            assert!(
                (got - want).abs() <= 0.015,
                "la Piera top profile at x {x}: {got:.3}, drawing {want:.3}"
            );
        }
        // (x, half width in plan), within 12 mm.
        let plan = [
            (1.385, 0.470),
            (1.31, 0.540),
            (1.25, 0.600),
            (1.10, 0.645),
            (0.60, 0.652),
            (0.00, 0.662),
            (-0.90, 0.654),
            (-1.15, 0.615),
            (-1.25, 0.560),
            (-1.35, 0.475),
            (-1.375, 0.430),
        ];
        println!("piera plan: x | drawing | model [m]");
        for (x, want) in plan {
            let got = half(x);
            println!("  {x:>6.2} | {want:.3} | {got:.3}");
            assert!(
                (got - want).abs() <= 0.012,
                "la Piera half width at x {x}: {got:.3}, drawing {want:.3}"
            );
        }
        // The section seen from the ends (height, half width): the widest of the cabin's
        // middle and the two axles at each height, within 12 mm.
        let section = [
            (0.25, 0.642),
            (0.45, 0.657),
            (0.65, 0.646),
            (0.80, 0.603),
            (0.90, 0.568),
            (1.00, 0.548),
            (1.10, 0.527),
            (1.18, 0.515),
        ];
        let [xf, xr] = super::spec(VehicleKind::Piera).axle_x();
        println!("piera section: y | drawing | model [m]");
        for (y, want) in section {
            let got = [0.0, xf, xr]
                .map(|x| body.side_pt(x, y, 1.0).z)
                .into_iter()
                .fold(0.0f32, f32::max);
            println!("  {y:.2} | {want:.3} | {got:.3}");
            assert!(
                (got - want).abs() <= 0.012,
                "la Piera section at y {y}: {got:.3}, drawing {want:.3}"
            );
        }
        // The body without its bumpers: 2.84 m of the 2.97 m, the nose 0.43 m ahead of the
        // front axle and the tail 0.57 m behind the rear one.
        println!("piera body: nose {:.3}, tail {:.3}", body.nose(), body.tail());
        assert!((body.nose() - xf - 0.427).abs() <= 0.015, "nose {}", body.nose());
        assert!((xr - body.tail() - 0.570).abs() <= 0.015, "tail {}", body.tail());
        // Straight lines at the back. Seen from behind, the flank is upright from the sill
        // to the shoulder: the widest outline over the cabin and the rear wings holds one
        // width from 0.30 m to 0.60 m up, within 3 mm.
        let flank: Vec<f32> = (0..=6)
            .map(|k| {
                let y = 0.30 + 0.05 * k as f32;
                (0..=36)
                    .map(|i| body.side_pt(-1.2 + 0.05 * i as f32, y, 1.0).z)
                    .fold(0.0f32, f32::max)
            })
            .collect();
        let (lo, hi) = flank.iter().fold((f32::MAX, 0.0f32), |(lo, hi), &z| (lo.min(z), hi.max(z)));
        println!("piera rear-view flank, 0.30..0.60 m up: {lo:.4}..{hi:.4}");
        assert!(hi - lo <= 0.003, "flank not upright: {flank:?}");
        // Seen from the side, the engine lid is one straight slope and the tail panel
        // under it one straight steep line, a tight radius between: each within 3 mm of
        // the chord between its ends.
        for (name, x0, x1) in [("lid", -1.06f32, -1.30f32), ("tail panel", -1.35, -1.42)] {
            let (a, b) = (Vec2::new(x0, top(x0)), Vec2::new(x1, top(x1)));
            let d = (b - a).normalize();
            let sag = (1..10)
                .map(|k| {
                    let x = x0 + (x1 - x0) * k as f32 / 10.0;
                    (Vec2::new(x, top(x)) - a).perp_dot(d).abs()
                })
                .fold(0.0f32, f32::max);
            println!("piera {name}: {:.1} mm off straight, slope {:.2}", sag * 1e3, d.y / d.x);
            assert!(sag <= 0.003, "{name} not straight: {sag}");
        }
        // The wheels fill round arches: front 0.29 m, rear 0.28 m radius on the axles.
        for (x, r) in [(xf, 0.29f32), (xr, 0.28)] {
            let got = body.arch_y(x) - super::spec(VehicleKind::Piera).axle_height();
            assert!((got - r).abs() <= 0.01, "arch radius at {x}: {got:.3}");
        }
    }

    /// Measuring tool for the city car (no window): with `PIERA_DUMP=<dir>` set, writes true
    /// orthographic silhouettes of the mesh as PGM images at 2 mm per pixel (`side`, `top`,
    /// `front`; the shell with its wheels only as `*_shell.pgm`, bright trim and dark
    /// fittings left out, and everything as `*_all.pgm`) and the triangles as raw
    /// little-endian f32 (`tris.bin`: 9 position and 4 colour values each, body then glass).
    /// `PIERA_DUMP=/tmp/x cargo test --release -p m7-app piera_silhouettes -- --ignored`
    #[test]
    #[ignore]
    fn piera_silhouettes() {
        let Ok(dir) = std::env::var("PIERA_DUMP") else {
            return;
        };
        let colour = std::env::var("PIERA_COLOUR")
            .ok()
            .and_then(|c| c.parse().ok())
            .unwrap_or(3usize);
        let vm = build(VehicleKind::Piera, colour);
        let mut tris: Vec<([Vec3; 3], [f32; 4])> = Vec::new();
        for m in [&vm.body, &vm.glass] {
            for t in (0..m.pos.len()).step_by(3) {
                tris.push((
                    [m.pos[t], m.pos[t + 1], m.pos[t + 2]].map(Vec3::from),
                    m.col[t],
                ));
            }
        }
        let mut raw = Vec::new();
        for (p, c) in &tris {
            for v in p {
                for f in v.to_array() {
                    raw.extend(f.to_le_bytes());
                }
            }
            for f in c {
                raw.extend(f.to_le_bytes());
            }
        }
        std::fs::write(format!("{dir}/tris.bin"), raw).unwrap();
        const PX: f32 = 500.0;
        // (name, width m, height m, projection to (u right, v down) in metres).
        let views: [(&str, f32, f32, fn(Vec3) -> (f32, f32)); 3] = [
            ("side", 3.2, 1.4, |p| (1.6 - p.x, 1.4 - p.y)),
            ("top", 3.2, 1.6, |p| (1.6 - p.x, 0.8 - p.z)),
            ("front", 1.6, 1.4, |p| (0.8 + p.z, 1.4 - p.y)),
        ];
        for (name, w, h, proj) in views {
            for shell in [true, false] {
                let (w, h) = ((w * PX) as usize, (h * PX) as usize);
                let mut img = vec![0u8; w * h];
                for (p, c) in &tris {
                    if shell && (*c == CHROME || *c == DARK || *c == MATT_BLACK) {
                        continue;
                    }
                    let q = p.map(|v| {
                        let (u, v) = proj(v);
                        Vec2::new(u * PX, v * PX)
                    });
                    let lo = q[0].min(q[1]).min(q[2]).floor().max(Vec2::ZERO);
                    let hi = q[0].max(q[1]).max(q[2]).ceil();
                    let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
                    if area.abs() < 1e-9 {
                        continue;
                    }
                    for y in lo.y as usize..(hi.y as usize + 1).min(h) {
                        for x in lo.x as usize..(hi.x as usize + 1).min(w) {
                            let s = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                            let e = [
                                (q[1] - q[0]).perp_dot(s - q[0]) / area,
                                (q[2] - q[1]).perp_dot(s - q[1]) / area,
                                (q[0] - q[2]).perp_dot(s - q[2]) / area,
                            ];
                            if e.iter().all(|&v| v >= 0.0) {
                                img[y * w + x] = 255;
                            }
                        }
                    }
                }
                let mut out = format!("P5\n{w} {h}\n255\n").into_bytes();
                out.extend(img);
                let kind = if shell { "shell" } else { "all" };
                std::fs::write(format!("{dir}/{name}_{kind}.pgm"), out).unwrap();
            }
        }
        println!("la Piera: {} triangles written to {dir}", tris.len());
    }

    /// Measuring tool for any kind (no window): with `VEHICLE_DUMP=<dir>` set, writes the
    /// triangles of `VEHICLE_KIND` (default `camoscio`) in palette colour
    /// `VEHICLE_COLOUR` (default 2) as raw little-endian f32 (`tris.bin`: 9 position and 4
    /// colour values each, body then glass), the front axle's x (`front_axle_x.txt`) and a
    /// hash of every kind's mesh in every colour (`hashes.txt`: an edit that should leave
    /// a kind alone leaves its lines alone).
    /// `VEHICLE_DUMP=/tmp/x cargo test --release -p m7-app vehicle_dump -- --ignored`
    #[test]
    #[ignore]
    fn vehicle_dump() {
        let Ok(dir) = std::env::var("VEHICLE_DUMP") else {
            return;
        };
        let raw = |vm: &VehicleMesh| {
            let mut raw = Vec::new();
            for m in [&vm.body, &vm.glass] {
                for t in 0..m.pos.len() {
                    if t % 3 == 0 {
                        for v in &m.pos[t..t + 3] {
                            for f in v {
                                raw.extend(f.to_le_bytes());
                            }
                        }
                        for f in m.col[t] {
                            raw.extend(f.to_le_bytes());
                        }
                    }
                }
            }
            raw
        };
        let mut hashes = String::new();
        for kind in VehicleKind::ALL {
            for colour in 0..PALETTE.len() {
                let vm = build(kind, colour);
                let mut h = 0xcbf29ce484222325u64;
                for m in [&vm.body, &vm.glass] {
                    for (p, (n, c)) in m.pos.iter().zip(m.nor.iter().zip(m.col.iter())) {
                        for f in p.iter().chain(n.iter()).chain(c.iter()) {
                            for b in f.to_le_bytes() {
                                h = (h ^ b as u64).wrapping_mul(0x100000001b3);
                            }
                        }
                    }
                }
                hashes += &format!("{} {colour} {} {h:016x}\n", kind.name(), vm.triangles());
            }
        }
        std::fs::write(format!("{dir}/hashes.txt"), hashes).unwrap();
        let kind = std::env::var("VEHICLE_KIND")
            .ok()
            .and_then(|k| VehicleKind::parse(&k))
            .unwrap_or(*VehicleKind::ALL.last().unwrap());
        let colour = std::env::var("VEHICLE_COLOUR")
            .ok()
            .and_then(|c| palette_index(&c))
            .unwrap_or(2);
        let vm = build(kind, colour);
        std::fs::write(format!("{dir}/tris.bin"), raw(&vm)).unwrap();
        std::fs::write(
            format!("{dir}/front_axle_x.txt"),
            format!("{}", super::spec(kind).axle_x()[0]),
        )
        .unwrap();
        println!("{}: {} triangles written to {dir}", kind.name(), vm.triangles());
    }

    /// The hatchback 4x4 is the shape it was before its sections were functions of their own:
    /// every paint's parked mesh and driven body (positions, normals,
    /// colours, body then glass) and the driven car's rear axle hash as they did then, bit
    /// for bit (FNV-1a, as `vehicle_dump` writes them). Recorded from the code at commit
    /// 8f450b7, before the body's sections moved into `camoscio_keys`.
    #[test]
    fn camoscio_is_unchanged() {
        fn fnv(ms: &[&MeshBuilder]) -> u64 {
            let mut h = 0xcbf29ce484222325u64;
            for m in ms {
                for (p, (n, c)) in m.pos.iter().zip(m.nor.iter().zip(m.col.iter())) {
                    for f in p.iter().chain(n.iter()).chain(c.iter()) {
                        for b in f.to_le_bytes() {
                            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
                        }
                    }
                }
            }
            h
        }
        let was: [((usize, u64), (usize, u64)); 16] = [
            ((1484, 0x8bdf58917731b180), (1132, 0x622af39181fb3db1)),
            ((1488, 0x88b7fff9fbf1cd48), (1136, 0xba1375923641afc9)),
            ((1488, 0xb6a9adf71be5d9a8), (1136, 0x9a88aba50e80f8b9)),
            ((1484, 0xa0194270df0066cc), (1132, 0x41e3d7cacd3bee25)),
            ((1484, 0xdc06401db70880e4), (1132, 0x9b6f7577d8c15a4d)),
            ((1488, 0x9ee1170d5a4a092c), (1136, 0xdd18a02542ff3c35)),
            ((1488, 0x277bf2544931798c), (1136, 0x42f90da12d6c0565)),
            ((1484, 0xdad2dbec7b00d0e4), (1132, 0x3cdde7463204b67d)),
            ((1484, 0xeeaa6c67d029b008), (1132, 0x08d98af302be15b9)),
            ((1488, 0x50e9ee875b986848), (1136, 0xfa566b51ff302699)),
            ((1488, 0xc85ad426afd3d594), (1136, 0x82afb8f3de128cfd)),
            ((1484, 0xe6b42a18cc73b2d4), (1132, 0x7301ebb04e33894d)),
            ((1484, 0x260bf77fa9232178), (1132, 0x7b91e6c7a8f5d269)),
            ((1488, 0x411e2d6793a1cf6c), (1136, 0x5c0153bb0922fed5)),
            ((1488, 0x09452165b852e604), (1136, 0xf7c3a3081f69efdd)),
            ((1484, 0x3a22e613d99d35ac), (1132, 0x1e3bf0491986b305)),
        ];
        for (colour, (parked, driven)) in was.into_iter().enumerate() {
            let vm = build(VehicleKind::Camoscio, colour);
            assert_eq!(
                (vm.triangles(), fnv(&[&vm.body, &vm.glass])),
                parked,
                "colour {colour}"
            );
            let d = build_driven(VehicleKind::Camoscio, colour);
            assert_eq!(
                (d.triangles(), fnv(&[&d.body, &d.glass])),
                driven,
                "colour {colour}"
            );
            let axle = d.axle.as_ref().expect("the 4x4's rigid axle");
            assert_eq!(fnv(&[axle]), 0xb8184647f31e72f5, "colour {colour}");
        }
    }

    /// Looking back from the cup hatchback's seat: the prop's cabin shuts the tailgate with
    /// one panel; the driven car's leaves its window open (the glass is the first thing
    /// straight behind) and lines the frame beside it, each side, facing in. Nothing else
    /// of the cabin is lost.
    #[test]
    fn the_driven_peperina_sees_out_of_its_tailgate() {
        // Where a ray from `o` along `d` first meets a triangle seen from its front.
        let first = |m: &MeshBuilder, o: Vec3, d: Vec3| -> Option<f32> {
            (0..m.pos.len())
                .step_by(3)
                .filter_map(|t| {
                    let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(m.pos[t + k]));
                    let (e1, e2) = (b - a, c - a);
                    let p = d.cross(e2);
                    let det = e1.dot(p);
                    let (s, q) = (o - a, (o - a).cross(e1));
                    let (u, v) = (s.dot(p) / det, d.dot(q) / det);
                    let dist = e2.dot(q) / det;
                    let front = e1.cross(e2).dot(d) < 0.0;
                    (det.abs() > 1e-12
                        && u >= 0.0
                        && v >= 0.0
                        && u + v <= 1.0
                        && dist > 1e-4
                        && front)
                        .then_some(dist)
                })
                .min_by(f32::total_cmp)
        };
        // (the driver's eyes turned to look back, about; the window's middle; its frame)
        let eye = Vec3::new(-0.30, 1.08, -0.25);
        let (x_end, x_base) = PEPERINA_TAILGATE;
        let window = Vec3::new(0.5 * (x_end + x_base), 1.10, 0.0);
        for colour in 0..PALETTE.len().min(4) {
            let prop = build_driven(VehicleKind::Peperina, colour);
            let (vm, cabin) = build_driven_peperina(colour);
            let d = (window - eye).normalize();
            let shut = first(&prop.body, eye, d).expect("the prop's panel");
            assert!(shut < (window - eye).length(), "colour {colour}: {shut}");
            assert_eq!(first(&cabin, eye, d), None, "colour {colour}: the cabin");
            assert_eq!(first(&vm.body, eye, d), None, "colour {colour}: the body");
            // (The glass is drawn two-sided: met from either face.)
            let pane = MeshBuilder {
                pos: vm.glass.pos.iter().rev().chain(&vm.glass.pos).copied().collect(),
                ..Default::default()
            };
            assert!(first(&pane, eye, d).is_some(), "colour {colour}: no glass");
            // The frame beside the glass, each side (the cabin's last eight triangles):
            // between the roof's end and the window's foot, facing the eye.
            // (before the two wheel houses, 8 triangles each)
            let n = cabin.pos.len() - 48;
            let frame: Vec<Vec3> = cabin.pos[n - 24..n]
                .iter()
                .map(|p| Vec3::from(*p))
                .collect();
            for (k, tri) in frame.chunks(3).enumerate() {
                let c = (tri[0] + tri[1] + tri[2]) / 3.0;
                assert!(c.x < x_end && c.x > x_base, "colour {colour}: {c:?}");
                assert_eq!(c.z > 0.0, k >= 4, "colour {colour}: {c:?}");
                let hit = first(&cabin, eye, (c - eye).normalize());
                assert!(hit.is_some(), "colour {colour}: the frame at {c:?} is not seen");
            }
        }
    }

    /// The cup hatchback as it was fitted: every paint's mesh (positions, normals, colours,
    /// body then glass) hashes as it did then, bit for bit (FNV-1a, as `vehicle_dump`
    /// writes them).
    #[test]
    fn peperina_is_unchanged() {
        let was: [(usize, u64); 16] = [
            (1858, 0x5ebcc04ea44e8efb),
            (1858, 0xd5932a767efb9deb),
            (1858, 0xd010180407129d8b),
            (1858, 0x87768be973be995c),
            (1858, 0x22873c6bd47727c0),
            (1858, 0x69d11d213097c13a),
            (1858, 0x078d98969f73dc50),
            (1858, 0x7e471300afdc2ba5),
            (1858, 0x60f243f963ccaed6),
            (1858, 0xc20ad677415d4f56),
            (1858, 0xf2db8cb50aebd04c),
            (1858, 0x955a7338dbaa8832),
            (1858, 0x9beade571922a8ab),
            (1858, 0xe22c27367018f025),
            (1858, 0x0319a9d193e36a18),
            (1858, 0xe0fc8ccb6f433ea8),
        ];
        for (colour, (triangles, hash)) in was.into_iter().enumerate() {
            let vm = build(VehicleKind::Peperina, colour);
            let mut h = 0xcbf29ce484222325u64;
            for m in [&vm.body, &vm.glass] {
                for (p, (n, c)) in m.pos.iter().zip(m.nor.iter().zip(m.col.iter())) {
                    for f in p.iter().chain(n.iter()).chain(c.iter()) {
                        for b in f.to_le_bytes() {
                            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
                        }
                    }
                }
            }
            assert_eq!((vm.triangles(), h), (triangles, hash), "colour {colour}");
        }
    }

    /// The parked saloon is the shape it was before the saloon could be driven: every
    /// colour's mesh (positions, normals, colours, body then glass) hashes as it did
    /// then, bit for bit (FNV-1a, recorded from the code before the driven body was
    /// added).
    #[test]
    fn paciosa_prop_is_unchanged() {
        let was: [(usize, u64); 16] = [
            (1402, 0xfd207353874769b2),
            (1402, 0xa02e0555d0735176),
            (1402, 0x8ca84fc71d2810aa),
            (1402, 0xc92be5c2c73b6bfe),
            (1402, 0xa5d9c264f4e16812),
            (1402, 0x1ee6183e37fbe0a6),
            (1402, 0x9d8edbbdb7453922),
            (1402, 0xdf64afcb5a7cc4f6),
            (1402, 0x40aef4b41222828e),
            (1402, 0x7a126c7c67affa0e),
            (1402, 0xdb1214e7b776f8b6),
            (1402, 0x7dbac4de02c0ee62),
            (1402, 0x14cdcd738b767b42),
            (1402, 0xac27e80e5e03b96a),
            (1402, 0x60131efcccec48de),
            (1402, 0xc88d6404b72b5a76),
        ];
        for (colour, (triangles, hash)) in was.into_iter().enumerate() {
            let vm = build(VehicleKind::Paciosa, colour);
            let mut h = 0xcbf29ce484222325u64;
            for m in [&vm.body, &vm.glass] {
                for (p, (n, c)) in m.pos.iter().zip(m.nor.iter().zip(m.col.iter())) {
                    for f in p.iter().chain(n.iter()).chain(c.iter()) {
                        for b in f.to_le_bytes() {
                            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
                        }
                    }
                }
            }
            assert_eq!((vm.triangles(), h), (triangles, hash), "colour {colour}");
        }
    }

    /// The parked van is the shape it was before the bus became a car to drive: every
    /// colour's mesh (positions, normals, colours, body then glass) hashes as it did
    /// then, bit for bit (FNV-1a, recorded from the code before the driven body was
    /// added).
    #[test]
    fn berta_prop_is_unchanged() {
        let was: [(usize, u64); 16] = [
            (1477, 0xc86bb91ff86ddb25),
            (1477, 0x80b98bdcbefb8c8d),
            (1477, 0xcf38d5569448f3a9),
            (1477, 0x41bf0e4c9e5b4471),
            (1477, 0x2bf2f74396f322f1),
            (1477, 0xb2933cff2d12fcf9),
            (1477, 0xc4cba0a065752965),
            (1477, 0xf9ea8eb76598de95),
            (1477, 0xe7375f943cb93ce9),
            (1477, 0x423151f464c0ce5d),
            (1477, 0x0e31a499f0a64759),
            (1477, 0x946d67bc1011e7e9),
            (1477, 0xaa2ca9e827e0aea9),
            (1477, 0xcb79b41945fd2159),
            (1477, 0x4e512710052aa42d),
            (1477, 0xd6ad4495a67a66fd),
        ];
        for (colour, (triangles, hash)) in was.into_iter().enumerate() {
            let vm = build(VehicleKind::Berta, colour);
            assert_eq!(
                (vm.triangles(), fnv_of(&[&vm.body, &vm.glass])),
                (triangles, hash),
                "colour {colour}"
            );
        }
    }

    /// FNV-1a over meshes' positions, normals and colours, as `vehicle_dump` writes it.
    fn fnv_of(ms: &[&MeshBuilder]) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        for m in ms {
            for (p, (n, c)) in m.pos.iter().zip(m.nor.iter().zip(m.col.iter())) {
                for f in p.iter().chain(n.iter()).chain(c.iter()) {
                    for b in f.to_le_bytes() {
                        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
                    }
                }
            }
        }
        h
    }

    /// The driven bus: the parked van's size (between the same bumpers, under the same
    /// roof, as wide over the panels), without wheels (they are parts of their own, as on
    /// every driven body) and with no part tied to an axle; clear glass in every pane,
    /// both sides, the screen's two panes and the rear window; within the triangle
    /// budget; its sills at the physics' height; the engine drawn under the tail no lower
    /// than the physics' contact point there; each paint's mesh as recorded (FNV-1a,
    /// body then glass), so a change to it is a change made on purpose.
    #[test]
    fn driven_bus_body() {
        let was: [(usize, u64); CLASSIC_COLOURS] = [
            (1666, 0x9cf3ff35b7e8d330),
            (1666, 0x1c06439e09263e0f),
            (1666, 0x818641d31efcb528),
            (1666, 0x1c673f3f3f9dabf6),
            (1666, 0xbdc73914e28a8c2b),
            (1666, 0x46418e2b58d96e8c),
        ];
        let ext = |m: &MeshBuilder, k: usize, keep: &dyn Fn(&[f32; 3]) -> bool| {
            m.pos
                .iter()
                .filter(|p| keep(p))
                .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[k]), a.1.max(p[k])))
        };
        let mut mismatch = false;
        for (colour, recorded) in was.into_iter().enumerate() {
            let vm = build_driven_bus(colour);
            let prop = build(VehicleKind::Berta, colour);
            assert!(
                !vm.wheels && vm.axle.is_none() && vm.tied.is_empty() && vm.hidden_links.is_empty()
            );
            assert!(vm.tint == BUS_GLASS_TINT && vm.glass.colour == PIERA_CLEAR_GLASS);
            let now = (vm.triangles(), fnv_of(&[&vm.body, &vm.glass]));
            println!("driven bus colour {colour}: ({}, {:#018x}) (parked, with its wheels: {} triangles)", now.0, now.1, prop.triangles());
            assert!(now.0 <= 1700, "{}", now.0);
            mismatch |= now != recorded;
            let all = |_: &[f32; 3]| true;
            // (The blank plate stands 4 mm off the front bumper.)
            let (x, xp) = (ext(&vm.body, 0, &all), ext(&prop.body, 0, &all));
            assert!(
                (x.0 - xp.0).abs() < 1e-3 && (x.1 - xp.1).abs() < 5e-3,
                "{x:?} {xp:?}"
            );
            let (y, yp) = (ext(&vm.body, 1, &all), ext(&prop.body, 1, &all));
            assert!((y.1 - yp.1).abs() < 1e-3, "{y:?} {yp:?}");
            // (The width without the mirrors, which the parked van does not have.)
            let panels = |p: &[f32; 3]| !(p[1] > 1.15 && p[0] > 1.75);
            let (z, zp) = (ext(&vm.body, 2, &panels), ext(&prop.body, 2, &all));
            assert!(
                (z.1 - zp.1).abs() < 0.012 && (z.0 - zp.0).abs() < 0.012,
                "{z:?} {zp:?}"
            );
            // The sills, and the lowest point: the engine under the tail.
            let sill = ext(&vm.body, 1, &|p| p[0].abs() < 0.6 && p[2].abs() > 0.5).0;
            assert!((sill - BUS_SILL).abs() < 1e-4, "{sill}");
            let low = vm.body.pos.iter().filter(|p| p[1] < BUS_SILL - 0.02).fold(
                (f32::MAX, 0.0f32),
                |a, p| if p[1] < a.0 { (p[1], p[0]) } else { a },
            );
            assert!(
                low.1 < super::spec(VehicleKind::Berta).axle_x()[1] && (low.0 - 0.264).abs() < 1e-3,
                "{low:?}"
            );
            // Glass in every pane.
            let glazed = |x: f32, side: f32| {
                vm.glass.pos.chunks(3).any(|t| {
                    let (lo, hi) = t
                        .iter()
                        .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
                    t.iter()
                        .all(|p| p[2] * side > 0.6 && p[1] > BUS_BELT - 0.01)
                        && lo <= x
                        && x <= hi
                })
            };
            for side in [-1.0, 1.0] {
                for (a, b) in BUS_WINDOWS {
                    assert!(glazed(0.5 * (a + b), side), "{a} {b} {side}");
                }
                for w in BUS_WINDOWS.windows(2) {
                    assert!(!glazed(0.5 * (w[0].1 + w[1].0), side));
                }
            }
            let top_glass = |x0: f32, x1: f32| {
                vm.glass
                    .pos
                    .iter()
                    .filter(|p| {
                        p[2].abs() < 0.3 && p[0] <= x0.max(x1) + 1e-4 && p[0] >= x0.min(x1) - 1e-4
                    })
                    .count()
            };
            assert!(
                top_glass(BUS_SCREEN.0, BUS_SCREEN.1) > 0
                    && top_glass(BUS_REAR_WINDOW.0, BUS_REAR_WINDOW.1) > 0
            );
            // Two-tone: the paint below, white above.
            let paint = PALETTE[colour].1;
            // (Ahead of the rear panel, whose painted end is covered in white above the line.)
            let has = |c: [f32; 4], lo: f32, hi: f32| {
                vm.body
                    .pos
                    .iter()
                    .zip(&vm.body.col)
                    .any(|(p, k)| *k == c && p[0] > -2.05 && p[1] > lo && p[1] < hi)
            };
            assert!(
                has(paint, 0.4, BUS_SPLIT + 0.01)
                    && has(WHITE, BUS_SPLIT, 2.0)
                    && !has(paint, BUS_SPLIT + 0.02, 2.0)
            );
        }
        assert!(
            !mismatch,
            "the driven bus is not the mesh recorded: see the lines printed"
        );
    }

    /// The driven saloon: the parked one's shell as a four-door (a centre pillar between
    /// two door windows, where the parked two-door has its long door's glass), without
    /// wheels (they are parts of their own), with the rigid axle as a part of its own and
    /// the propeller shaft tied to it; within the triangle budget; the boot floor clears
    /// the differential housing with the axle where three times the rear springs' load
    /// at rest puts it (past the physics' 80 mm to the bump rubbers, by its own force
    /// law) and the housing clears the road at rest; the roof covering follows the colour
    /// as on the parked ones.
    #[test]
    fn driven_paciosa_body() {
        let sp = super::spec(VehicleKind::Paciosa);
        for colour in [0usize, 7] {
            let vm = build_driven_paciosa(colour);
            let prop = build(VehicleKind::Paciosa, colour);
            assert!(!vm.wheels);
            let tris = vm.triangles();
            println!("la Paciosa, driven, colour {colour}: {tris} triangles (parked, with its wheels: {})", prop.triangles());
            assert!(tris <= 1500, "{tris}");
            let axle = vm.axle.as_ref().expect("the axle is a part of its own");
            assert!(!axle.pos.is_empty() && vm.tied.len() == 1);
            // The parked one's length (the driven shell is its own, with raised sills
            // and turned-under valances, between the same bumpers).
            let ext = |m: &MeshBuilder, k: usize| m.pos.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[k]), a.1.max(p[k])));
            let (x, xp) = (ext(&vm.body, 0), ext(&prop.body, 0));
            assert!((x.0 - xp.0).abs() < 1e-4 && (x.1 - xp.1).abs() < 1e-4, "{x:?} {xp:?}");
            // The painted roof as high as the parked one's. The panes' rubber surrounds
            // stand over it by no more than their own size: the strips across the top
            // of the screen and the rear window are lifted 4 mm off the shell (`line`)
            // along a direction leaning (0.5, 1) from upright, half their width across
            // it.
            let top = |m: &MeshBuilder, rubber: bool| {
                m.pos
                    .iter()
                    .zip(&m.col)
                    .filter(|(_, c)| (**c == PACIOSA_RUBBER) == rubber)
                    .fold(f32::MIN, |a, (p, _)| a.max(p[1]))
            };
            let (roof_y, rubber_y) = (top(&vm.body, false), top(&vm.body, true));
            assert!((roof_y - ext(&prop.body, 1).1).abs() < 1e-4, "{roof_y}");
            let lean = Vec2::new(0.5, 1.0).normalize();
            let proud = 0.004 * lean.y + 0.5 * PACIOSA_RUBBER_WIDTH * lean.x;
            assert!(rubber_y < roof_y + proud + 1e-4, "{rubber_y} {roof_y} {proud}");
            // Glass: a pillar's width of the side glass is body now.
            let glazed = |m: &MeshBuilder, x: f32| {
                m.pos.chunks(3).any(|t| {
                    let (lo, hi) = t.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
                    t.iter().all(|p| p[2] > 0.5 && p[1] > 0.85) && lo < x && x < hi
                })
            };
            let mid = 0.5 * (PACIOSA_B_PILLAR.0 + PACIOSA_B_PILLAR.1);
            assert!(glazed(&prop.glass, mid) && !glazed(&vm.glass, mid));
            assert!(glazed(&vm.glass, 0.3) && glazed(&vm.glass, -0.5));
            // The vinyl roof with the odd colours, as parked.
            assert_eq!(vinyl_roof(VehicleKind::Paciosa, colour), colour % 2 == 1);
            // (The roof's colours are the parked one's, and the panes' rubber.)
            let roof = |m: &MeshBuilder| {
                let mut v: Vec<[u32; 4]> = m.pos.iter().zip(&m.col).filter(|(p, _)| p[1] > 1.30).map(|(_, c)| c.map(f32::to_bits)).collect();
                v.sort();
                v.dedup();
                v
            };
            let (mine, parked) = (roof(&vm.body), roof(&prop.body));
            assert!(parked.iter().all(|c| mine.contains(c)));
            assert!(mine.iter().all(|c| parked.contains(c) || *c == PACIOSA_RUBBER.map(f32::to_bits)), "{mine:?}");
            // The axle's housing: in the axle's frame at the wheel centres' height.
            let low = ext(axle, 1).0;
            assert!((low + PACIOSA_DIFF).abs() < 0.01, "{low}");
            let rw = sp.axle_height();
            assert!(rw + low > 0.15, "the housing {:.3} m off the road", rw + low);
            // Nothing of the body within the housing's reach at full bump, between the
            // wheels: the well's dark box and the boot floor are above it.
            // (The axle's rise, both wheels together, at three times the rear springs'
            // load at rest, by the physics' own force laws: the spring is a unit at the
            // lower arm's axle end (`CoilOver::force`'s spring, at the unit's motion
            // ratio from the car's own figures), the progressive bump rubber is in the
            // damper unit (`CoilOver::damper_force`), which shortens 1.016 mm for each
            // millimetre the wheel rises (the physics' suspension test prints this ratio
            // from the axle's kinematics; taken as constant over the travel here).
            // Three times is assumed: a round figure for a hard bump. The spring's load
            // at rest is the wheel's less half the axle's weight.)
            const DAMPER_RATIO: f64 = 1.016;
            let p = crate::cars::CarKind::Paciosa.params();
            let car = m7_physics::Car::new(p.clone());
            let rest =
                car.info().design_loads[2] - 0.5 * p.rear.unsprung_mass() * 9.81;
            let c = &p.rear_coilover;
            let ms = car.info().motion_ratio[2];
            let free = 1.0 + rest / (ms * c.rate);
            // (At the wheel: each unit's force times its own ratio.)
            let carried = |rise: f64| {
                let spring = (c.rate * (free - (1.0 - ms * rise))).max(0.0);
                ms * spring + DAMPER_RATIO * c.damper_force(1.0, 1.0 - DAMPER_RATIO * rise, 0.0)
            };
            assert!((carried(0.0) / rest - 1.0).abs() < 1e-9);
            let (mut lo, mut hi) = (0.0f64, 0.3f64);
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                if carried(mid) < 3.0 * rest {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            println!("rear spring unit's motion ratio {ms:.3}; the rubbers are met {:.1} mm up", 1e3 * c.bump_gap / DAMPER_RATIO);
            let bump = hi as f32;
            let reach = (PACIOSA_BOOT_FLOOR - rw - PACIOSA_DIFF) as f64;
            println!(
                "the housing reaches the drawn floor {:.0} mm up, at {:.1} times the springs' load at rest",
                reach * 1e3,
                carried(reach) / rest
            );
            println!("rear spring at rest {rest:.0} N; the axle {:.0} mm up at three times that; the floor {:.0} mm over the housing there", bump * 1e3, (PACIOSA_BOOT_FLOOR - rw - bump - PACIOSA_DIFF) * 1e3);
            assert!(bump > (c.bump_gap / DAMPER_RATIO) as f32 && bump < 0.11, "{bump}");
            assert!(PACIOSA_BOOT_FLOOR >= rw + bump + PACIOSA_DIFF + 0.01);
            let xr = sp.axle_x()[1];
            for t in vm.body.pos.chunks(3) {
                let c = t.iter().fold(Vec3::ZERO, |a, p| a + Vec3::from(*p)) / 3.0;
                let inboard = t.iter().all(|p| p[2].abs() < 0.45);
                if inboard && (c.x - xr).abs() < PACIOSA_DIFF {
                    assert!(c.y > rw + bump + PACIOSA_DIFF || c.y < 0.2, "body at {c:?} in the axle's travel");
                }
            }
        }
    }

    /// The parked city car is the shape it was before it could be driven: every colour's
    /// mesh (positions, normals, colours, body then glass) hashes as it did then, bit for
    /// bit (FNV-1a, as `vehicle_dump` writes them). The driven car wears the same shell:
    /// its glass is the prop's, and its body is the prop's without the four wheels.
    #[test]
    fn piera_prop_is_unchanged() {
        let was: [(usize, u64); 16] = [
            (2968, 0x21c305a8e58c6227),
            (2936, 0xd7daa5aab16dc787),
            (2960, 0x1ed78dddd18cd0b3),
            (2928, 0xe92184f6651708e7),
            (2936, 0xb268ce2a2914bf27),
            (2936, 0x88620164786f45e7),
            (2992, 0x949a9e4008ecc64f),
            (2960, 0x19119a00f04be903),
            (2936, 0x7732d879aa0e9f4b),
            (2904, 0xe07a9fb0f29e1d3f),
            (2960, 0x4217d53e14607af7),
            (2960, 0xdbde9a9c2ba163af),
            (2968, 0x44f15273508b8237),
            (2936, 0xb2ac8064ab5d72fb),
            (2960, 0x8fb91cd4bb4566af),
            (2928, 0x6ba42161712971cb),
        ];
        for (colour, (triangles, hash)) in was.into_iter().enumerate() {
            let vm = build(VehicleKind::Piera, colour);
            let mut h = 0xcbf29ce484222325u64;
            for m in [&vm.body, &vm.glass] {
                for (p, (n, c)) in m.pos.iter().zip(m.nor.iter().zip(m.col.iter())) {
                    for f in p.iter().chain(n.iter()).chain(c.iter()) {
                        for b in f.to_le_bytes() {
                            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
                        }
                    }
                }
            }
            assert_eq!((vm.triangles(), h), (triangles, hash), "colour {colour}");
            let driven = build_driven(VehicleKind::Piera, colour);
            assert!(driven.axle.is_none(), "no rigid axle on la Piera");
            // The driven car always has the fabric sunroof, so it is the prop's shell
            // only in the paints whose parked car has one too.
            if !piera_variant(colour).0 {
                continue;
            }
            assert_eq!((&driven.glass.pos, &driven.glass.nor, &driven.glass.col), (&vm.glass.pos, &vm.glass.nor, &vm.glass.col));
            // The shell's vertices in order, the wheels' left out.
            let key = |m: &MeshBuilder, i: usize| (m.pos[i].map(f32::to_bits), m.nor[i].map(f32::to_bits), m.col[i].map(f32::to_bits));
            let mut at = 0;
            for i in 0..driven.body.pos.len() {
                let k = key(&driven.body, i);
                while at < vm.body.pos.len() && key(&vm.body, at) != k {
                    at += 1;
                }
                assert!(at < vm.body.pos.len(), "colour {colour}: driven body vertex {i} is not the prop's");
                at += 1;
            }
            let wheels = 4 * wheel_part(VehicleKind::Piera, PALETTE[colour].1, 1.0).pos.len();
            assert_eq!(driven.body.pos.len() + wheels, vm.body.pos.len());
        }
    }

    #[test]
    fn collider_covers_the_footprint() {
        for kind in VehicleKind::ALL {
            let d = kind.dims();
            let Shape::Segment { a, b, r, .. } = obstacle(kind, [10.0, -5.0], 0.0).shape else {
                panic!()
            };
            assert!(((b[0] - a[0]) + 2.0 * r - d.x as f64).abs() < 1e-6);
            assert!((2.0 * r - d.z as f64).abs() < 1e-6);
        }
    }
}
