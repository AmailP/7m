//! What each car draws, held as digests: the proof that a change of the code leaves the picture
//! of a car as it was, which pictures cannot give to the last pixel.

use super::*;
use crate::cars::{options, CarKind};
use crate::near::{differs, Kept, Near, EXACT_HERE};
use bevy::ecs::system::RunSystemOnce;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::math::DAffine3;
use bevy::mesh::VertexAttributeValues;

/// A car as it is drawn in one state: the digest of its body (all that comes from its file, its
/// wheels and tied rods with it) and of the physics shown (the suspension links, the de Dion
/// tube, the strain frame, the contact shadow).
type Row = (&'static str, &'static str, [u64; 2]);

/// Recorded from a macOS build on Apple silicon. A row of zeros is one to be recorded.
#[rustfmt::skip]
const RECORDED: [Row; 31] = [
    ("scheggia", "at rest", [0x9ed6fd69b31785e5, 0x37b26dce60859ddf]),
    ("scheggia", "see-through", [0xc9101c5a82c61079, 0xd67a294a14ac878e]),
    ("scheggia", "moved", [0xedf439c259fa34f3, 0x08c3a05af679e760]),
    ("camoscio", "at rest", [0x1da4423d996b4702, 0xbe77ae74b544b64f]),
    ("camoscio", "see-through", [0x1cc6c6a8e9346f5a, 0x939ebff6c8b7383d]),
    ("camoscio", "moved", [0x0734250b057c6afb, 0x10afe7bc96a2d541]),
    ("piera", "at rest", [0xb82fc283975f64a5, 0xcc811d4577e0ed39]),
    ("piera", "see-through", [0xb6a75a88b27596d6, 0xb92191d8e017749b]),
    ("piera", "moved", [0xec5d8841d55e4bf1, 0x5c7f82185cfa4263]),
    ("piera, roof open", "at rest", [0xb5f9f34008dda437, 0xcc811d4577e0ed39]),
    ("piera, roof open", "see-through", [0x23ced9331b9fb3e9, 0xb92191d8e017749b]),
    ("piera, roof open", "moved", [0x82d36281d94f5054, 0x5c7f82185cfa4263]),
    ("peperina", "at rest", [0x861ba544acbac6b7, 0xfbbdeebed936cb6f]),
    ("peperina", "see-through", [0x19f65842f7cc22c1, 0x6104792e61ad4adf]),
    ("peperina", "moved", [0xbca2789fefce00df, 0x64d875b30dc92f07]),
    ("peperina, road tyres", "at rest", [0xe68e7a2670dffe07, 0x88baf16f18987a61]),
    ("peperina, road tyres", "see-through", [0xc227be5da7f938a0, 0xb1fa435d4b0bfad0]),
    ("peperina, road tyres", "moved", [0xc158af2bb57f65d8, 0x1af60ae03663c10e]),
    ("paciosa", "at rest", [0xff07c6e4abde61f9, 0xb042a6439638231b]),
    ("paciosa", "see-through", [0xa5d68fccdf99a26b, 0x6613db886a673ec6]),
    ("paciosa", "moved", [0x11ba48b8bfcf6181, 0xb1c0fbf210f9a7be]),
    ("berta", "at rest", [0xad79534729eb08f6, 0x9c3605f47cea2cf3]),
    ("berta", "see-through", [0x2e8ccdf487a49474, 0x94592253ba5a734e]),
    ("berta", "moved", [0x7fa642965fd86a22, 0x2247499d4f44c6d7]),
    ("gipippa", "at rest", [0x1b34dd3dc2fc8eda, 0x444662df0f5df2b9]),
    ("gipippa", "see-through", [0x6d63f51abbf92d30, 0x1c4482ae119319cb]),
    ("gipippa", "moved", [0x9f6e693ae6209ab1, 0x1ee6ccfaf16a59f3]),
    ("camoscio", "frame only", [0x68699ada2c1227bc, 0x939ebff6c8b7383d]),
    ("piera, roof half-way", "at rest", [0xe739af6889129031, 0xcc811d4577e0ed39]),
    ("peperina, engine 1.6f", "moved, 6500 rpm", [0x4a586dc10debc435, 0xe94a9610b0173e91]),
    ("paciosa, dark_green", "at rest", [0xd62f6827c346cb40, 0xb042a6439638231b]),
];

/// The steps the figures are rounded to before they are folded: places [m] and unit vectors,
/// and colours (linear). (A figure within a rounding error of the middle between two steps can
/// fall on either side: a digest that differs is looked at in the parts printed with it.)
const PLACE: f64 = 1e-5;
const COLOUR: f64 = 1e-4;

/// The same rows as values, one line each: for the body and for the physics shown, the sum over
/// its entities of what is no number, and of the averages of each one's place, mesh and material
/// (`near.rs`). Compared on every system; read when the test runs, so that recording needs no
/// second build.
const VALUES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/car_view/drawn_values.txt");

/// The body of the same rows as a set of triangles (`Triangles`), one line each: how many, and
/// `WAVES` sums over them. Unlike the digests and `VALUES`, it does not ask which node a
/// triangle is in: a part that becomes a node of its own changes those and leaves this.
/// Recorded from main b4247e2d, whose mirrors, plates and wings were in the body's mesh; but
/// for la Peperina on her road tyres, whose body stood 0.056 mm lower there: it was put where
/// the wheels stood, and is now where her file says.
/// `M7_RECORD_DRAWN_TRIANGLES=1` writes it.
const TRIANGLES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/car_view/drawn_triangles.txt"
);

/// How many waves a triangle is put through: that two sets agree in all of them by chance is
/// out of the question at 8. (Our own choice.)
const WAVES: usize = 8;

/// How far a sum of `TRIANGLES` may be: each triangle adds a number between -1 and 1, so one
/// that is missing, added or of another colour shows in several of the waves, and one moved by
/// a centimetre in most. (Our own choice; the test prints the largest difference.)
/// What it does not see: one triangle moved by less than about 0.2 mm; and the wheels, and what
/// else stands on its own beside the car's root, moved against the body, for
/// the body is taken in the root's frame and they in the world's (the digests have the world's
/// place of both). A triangle that names its corners from another one on counts as another.
/// Not measured on other systems yet: one last digit of an f32 in one coordinate of a wheel's
/// place moves a sum by about 0.002 (an estimate).
const TRIANGLES_NEAR: f64 = 0.01;

/// A set of triangles, whatever their order and whichever meshes they are in: each one's
/// corners, normals, colours and material together are the phase of `WAVES` cosines, and the
/// cosines are summed.
#[derive(Clone, Copy, Default)]
struct Triangles {
    n: u64,
    sums: [f64; WAVES],
}

impl Triangles {
    /// `v`: the triangle's figures, each with how fast it turns the phase [rad per unit].
    fn add(&mut self, v: &[(f64, f64)]) {
        self.n += 1;
        for (wave, sum) in self.sums.iter_mut().enumerate() {
            // (Weights between 1/2 and 1, no two alike, the same on every system.)
            let weight = |k: usize| {
                let of = (wave * 64 + k + 1) as u32;
                0.5 + f64::from(of.wrapping_mul(0x9E37_79B9)) / 8_589_934_592.0
            };
            let phase: f64 = (v.iter().enumerate())
                .map(|(k, (x, turn))| x * turn * weight(k))
                .sum();
            *sum += phase.cos();
        }
    }

    fn join(mut self, other: &Triangles) -> Triangles {
        self.n += other.n;
        for (a, b) in self.sums.iter_mut().zip(other.sums) {
            *a += b;
        }
        self
    }
}

/// How far a row's sums may be. The figures are f32, whose last digit is 7.6e-6 past 64 m, where
/// the cars stand: one of a place's 12 numbers falling the other way moves a sum by 6.3e-7, and
/// 16 of them, all to one side, by this. (An estimate from the
/// format. Measured on Linux on ARM, 25 December 2026: at most 5.9e-8, and every digest above the
/// recorded one; the test prints the largest difference.)
const NEAR: f64 = 1e-5;

/// FNV-1a, 64 bits, and the numbers unrounded.
struct Fold(u64, Near);

impl Fold {
    fn new() -> Fold {
        Fold(0xcbf2_9ce4_8422_2325, Near::default())
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.digest(bytes);
        for b in bytes {
            self.1.word(u64::from(*b));
        }
    }

    /// Into the digest alone: the rounded numbers, which the values have unrounded.
    fn digest(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn numbers(&mut self, numbers: impl IntoIterator<Item = f64>, step: f64) {
        for x in numbers {
            self.1.f(x);
            // (No number at all is a figure of its own.)
            let n = if x.is_finite() {
                (x / step).round() as i64
            } else {
                i64::MIN
            };
            self.digest(&n.to_le_bytes());
        }
    }
}

/// One drawn entity: whether it is the physics shown, its digest, and what to print of it.
struct One {
    physics: bool,
    digest: u64,
    near: [Kept; 2],
    triangles: Triangles,
    says: String,
}

/// Every entity of `app` with a mesh, in the order of their digests.
fn drawn(app: &mut App) -> Vec<One> {
    let w = app.world_mut();
    let mut q = w.query_filtered::<Entity, With<Mesh3d>>();
    let all: Vec<Entity> = q.iter(w).collect();
    let mut out: Vec<One> = all.into_iter().map(|e| one(w, e)).collect();
    out.sort_by_key(|o| o.digest);
    out
}

fn one(w: &World, entity: Entity) -> One {
    let e = w.entity(entity);
    let mut fold = Fold::new();

    // Where it is in the world, and whether it or what it hangs on is hidden.
    // (`on_car`: on the car's root, near which an f32 is fine enough to tell the parts of one
    // mesh from the same parts in several.)
    let (mut at, mut shown, mut up) = (DAffine3::IDENTITY, true, Some(entity));
    let mut on_car = None;
    while let Some(x) = up {
        let x = w.entity(x);
        if x.contains::<CarRoot>() {
            on_car = Some(at);
        }
        let t = x.get::<Transform>().copied().unwrap_or_default();
        let own = DAffine3::from_scale_rotation_translation(
            t.scale.as_dvec3(),
            t.rotation.as_dquat(),
            t.translation.as_dvec3(),
        );
        at = own * at;
        shown &= x.get::<Visibility>() != Some(&Visibility::Hidden);
        up = x.get::<ChildOf>().map(|p| p.parent());
    }
    fold.numbers(at.to_cols_array(), PLACE);
    let place = std::mem::take(&mut fold.1).kept();

    let mesh = w
        .resource::<Assets<Mesh>>()
        .get(&e.get::<Mesh3d>().unwrap().0)
        .unwrap();
    fold.bytes(format!("{:?}", mesh.primitive_topology()).as_bytes());
    for a in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL] {
        if let Some(VertexAttributeValues::Float32x3(v)) = mesh.attribute(a) {
            fold.bytes(&(v.len() as u64).to_le_bytes());
            fold.numbers(v.iter().flatten().map(|x| f64::from(*x)), PLACE);
        }
    }
    if let Some(VertexAttributeValues::Float32x4(v)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
        fold.bytes(&(v.len() as u64).to_le_bytes());
        fold.numbers(v.iter().flatten().map(|x| f64::from(*x)), COLOUR);
    }
    for i in mesh.indices().into_iter().flat_map(|i| i.iter()) {
        fold.bytes(&(i as u64).to_le_bytes());
    }

    let m = &e.get::<MeshMaterial3d<StandardMaterial>>().unwrap().0;
    let m = w.resource::<Assets<StandardMaterial>>().get(m).unwrap();
    let base = m.base_color.to_linear().to_f32_array();
    fold.numbers(base.map(f64::from), COLOUR);
    fold.numbers(
        [m.perceptual_roughness, m.reflectance].map(f64::from),
        PLACE,
    );
    let says = format!(
        "{:?} unlit {} two-sided {} cull {:?}, {}, {}, layers {:?}",
        m.alpha_mode,
        m.unlit,
        m.double_sided,
        m.cull_mode,
        if shown { "shown" } else { "hidden" },
        if e.contains::<NotShadowReceiver>() {
            "no shadow on it"
        } else {
            "shadowed"
        },
        e.get::<RenderLayers>(),
    );
    fold.bytes(says.as_bytes());
    // What else its material and its shadow are.
    fold.numbers([m.metallic, m.depth_bias].map(f64::from), PLACE);
    fold.numbers(m.emissive.to_f32_array().map(f64::from), COLOUR);
    let casts = if e.contains::<NotShadowCaster>() {
        "casts no shadow"
    } else {
        "casts a shadow"
    };
    fold.bytes(casts.as_bytes());

    let mut triangles = Triangles::default();
    let on_car = on_car.unwrap_or(at);
    let floats = |a| match mesh.attribute(a) {
        Some(VertexAttributeValues::Float32x3(v)) => v.as_slice(),
        _ => &[],
    };
    let places = floats(Mesh::ATTRIBUTE_POSITION);
    let normals = floats(Mesh::ATTRIBUTE_NORMAL);
    let colours = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(v)) => v.as_slice(),
        _ => &[],
    };
    let corners: Vec<usize> = match mesh.indices() {
        Some(i) => i.iter().collect(),
        None => (0..places.len()).collect(),
    };
    // (What it is said to be, as one number.)
    let mut words = Fold::new();
    words.digest(says.as_bytes());
    words.digest(casts.as_bytes());
    let words = (words.0 % 1_000_003) as f64;
    // (A place turns the phase by 20 rad in a metre, the rest by 3 from none to all of it.)
    for t in corners.chunks_exact(3) {
        let mut v = vec![(words, 1.0)];
        for &i in t {
            let p = on_car.transform_point3(Vec3::from(places[i]).as_dvec3());
            v.extend(p.to_array().map(|x| (x, 20.0)));
            if let Some(n) = normals.get(i) {
                let n = on_car.transform_vector3(Vec3::from(*n).as_dvec3());
                v.extend(n.normalize_or_zero().to_array().map(|x| (x, 3.0)));
            }
            // (The colour that is seen: the corner's over the material's.)
            let c = colours.get(i).copied().unwrap_or([1.0; 4]);
            v.extend((0..4).map(|k| (f64::from(c[k]) * f64::from(base[k]), 3.0)));
        }
        let of = [
            m.perceptual_roughness,
            m.reflectance,
            m.metallic,
            m.depth_bias,
        ];
        v.extend(of.map(|x| (f64::from(x), 3.0)));
        v.extend(m.emissive.to_f32_array().map(|x| (f64::from(x), 3.0)));
        triangles.add(&v);
    }

    let physics = [
        (e.contains::<LinkRod>(), "link"),
        (e.contains::<WheelTube>(), "de Dion tube"),
        (e.contains::<FrameVis>(), "strain frame"),
        (e.contains::<ContactBlob>(), "contact shadow"),
    ];
    let body = [
        (e.contains::<WheelVis>(), "wheel"),
        (e.contains::<CycleWing>(), "wing"),
        (e.contains::<AxleVis>(), "axle"),
        (e.contains::<TiedRod>(), "tied rod"),
        (e.contains::<SteeringWheelVis>(), "steering wheel"),
        (e.contains::<DialNeedle>(), "needle"),
        (e.contains::<GearLeverVis>(), "lever"),
        (e.contains::<ShiftLamp>(), "shift lamp"),
        (e.contains::<When>(), "roof part"),
        (e.contains::<ArmVis>(), "arm"),
        (e.contains::<DriversHead>(), "driver's head"),
    ];
    // (What it is called is only printed: the digest is of what is seen.)
    let is = physics
        .iter()
        .chain(&body)
        .find(|(is, _)| *is)
        .map_or("part", |(_, name)| *name);
    let p = at.translation;
    One {
        physics: physics.iter().any(|(is, _)| *is),
        digest: fold.0,
        near: [place, fold.1.kept()],
        triangles,
        says: format!(
            "{is}, {} corners at ({:.5}, {:.5}, {:.5}), colour {base:.4?} rough {} reflect {} {says}, \
             {casts}, metallic {} emissive {:.4?} depth bias {}",
            mesh.count_vertices(),
            p.x,
            p.y,
            p.z,
            m.perceptual_roughness,
            m.reflectance,
            m.metallic,
            m.emissive.to_f32_array(),
            m.depth_bias,
        ),
    }
}

/// The digests of the body and of the physics shown.
fn digests(all: &[One]) -> [u64; 2] {
    [false, true].map(|physics| {
        let mut fold = Fold::new();
        for o in all.iter().filter(|o| o.physics == physics) {
            fold.bytes(&o.digest.to_le_bytes());
        }
        fold.0
    })
}

/// The sums of a line of `VALUES`: they do not ask the entities' order.
fn values(all: &[One]) -> [Kept; 2] {
    [false, true].map(|physics| {
        let of = all.iter().filter(|o| o.physics == physics);
        of.flat_map(|o| o.near)
            .fold((0u64, [0.0; 2]), |(w, [a, b]), (v, [x, y])| {
                (w.wrapping_add(v), [a + x, b + y])
            })
    })
}

/// The triangles of the body, however it is split.
fn body_triangles(all: &[One]) -> Triangles {
    let of = all.iter().filter(|o| !o.physics);
    of.fold(Triangles::default(), |sum, o| sum.join(&o.triangles))
}

/// The car of `v` put somewhere else by hand: turned and leaning, its wheels up and down on
/// their springs, steered and rolled on, its links carried along, in third with the engine
/// `rpm` fast.
fn moved(v: &View, rpm: f32) -> View {
    let turn = Quat::from_euler(EulerRot::YXZ, 0.7, 0.04, -0.06);
    let from = v.chassis.p;
    let to = from + Vec3::new(3.0, 0.5, -2.0);
    let carried = |p: Vec3| to + turn * (p - from);
    let up = turn * v.chassis.q * Vec3::Y;
    let mut out = v.clone();
    out.chassis = Pose {
        p: to,
        q: (turn * v.chassis.q).normalize(),
    };
    out.wheels = std::array::from_fn(|i| {
        let w = &v.wheels[i];
        let steered = Quat::from_axis_angle(up, if i < 2 { -0.3 } else { 0.0 });
        let rolled = Quat::from_rotation_z(-1.1 - 0.3 * i as f32);
        Pose {
            p: carried(w.p) + up * [0.02, -0.01, 0.015, -0.02][i],
            q: (steered * turn * w.q * rolled).normalize(),
        }
    });
    out.links = v.links.map(|(a, b)| (carried(a), carried(b)));
    out.ch[ch::STEER] = 0.4;
    out.ch[ch::SPEED] = 88.0;
    out.ch[ch::GEAR] = 3.0;
    out.ch[ch::RPM] = rpm;
    out
}

/// What `app` draws now, the contact shadow put under the car (`spawn_blob` has run).
fn with_shadow(app: &mut App) -> Vec<One> {
    app.world_mut().run_system_once(place_blob).unwrap();
    drawn(app)
}

/// The car in `app` in this body mode. (Two frames: the shift lamps are put out in the second,
/// `windowless_as`.)
fn seen(app: &mut App, mode: BodyMode) {
    app.world_mut().resource_mut::<ViewSettings>().body_mode = mode;
    app.update();
    app.update();
}

/// The car in `app` moved by hand (`moved`), without the simulation, its engine `rpm` fast (None:
/// 900 under its limiter, between the shift lamps' speeds, `ShiftLamp`, so that some are lit).
fn moved_by_hand(app: &mut App, rpm: Option<f32>) -> Vec<One> {
    // As a ghost is: not the simulation's car, so what is put in `Shown` stays there.
    let w = app.world_mut();
    let limiter = w.resource::<SimRes>().0.cars[0]
        .car
        .params()
        .engine
        .limiter_rpm as f32;
    let mut q = w.query_filtered::<(Entity, &mut Shown), With<CarRoot>>();
    let (root, mut shown) = q.single_mut(w).unwrap();
    shown.view = moved(&shown.view, rpm.unwrap_or(limiter - 900.0));
    shown.live = false;
    w.entity_mut(root).remove::<SimCarOf>();
    app.update();
    app.world_mut().entity_mut(root).insert(SimCarOf(0));
    with_shadow(app)
}

/// The car in `app` in its three states: just put down; seen through, with the strain frame;
/// and moved by hand.
fn states(app: &mut App) -> [(&'static str, Vec<One>); 3] {
    app.world_mut().run_system_once(spawn_blob).unwrap();
    let rest = with_shadow(app);
    seen(app, BodyMode::Translucent);
    let through = with_shadow(app);
    seen(app, BodyMode::Solid);
    [
        ("at rest", rest),
        ("see-through", through),
        ("moved", moved_by_hand(app, None)),
    ]
}

/// Every car as a game run draws it, from the game's own files, in its default paint and
/// options: with the city car's roof open too, and the cup hatchback on its other tyres, which
/// its wheels are drawn as. And one row each of what those do not show: a car with the body
/// hidden, the cloth roof on its way, the cup hatchback with its other engine, whose shift lamps
/// light at other speeds, and a car in a second paint. What is folded of each entity: its place
/// in the world, its mesh's places, normals, colours and indices, its material, whether it is
/// shown, whether it casts a shadow and shadows fall on it, and its render layers. The order of
/// the entities does not count.
///
/// A row changes with a deliberate change to what it is drawn from: that car's file; its physics
/// at rest, which say where the wheels, the links and the body on them stand; the lot's start
/// point, where it is put down; and, in its second digest, how the physics is shown. It never
/// changes because code is moved or taken away.
///
/// To record: put zeros in the row, run it, and copy the table it prints. It prints the parts
/// of every row that is not as recorded, one to a line: those of two builds, side by side, show
/// which part is another. The digests are compared where they were recorded, on a macOS build on
/// Apple silicon: another platform's mathematics may differ in the last bits of the car at rest.
/// The values (`VALUES`) are compared on every system; `M7_RECORD_DRAWN_VALUES=1` writes them,
/// when the digests hold. The body's triangles (`TRIANGLES`) are compared on every system too:
/// when they hold and the digests do not, the same triangles are drawn from other pieces. When
/// the picture itself is meant to change, `M7_RECORD_DRAWN_TRIANGLES=1` writes them.
#[test]
fn what_each_car_draws() {
    // (It opens the roof and fits tyres.)
    let _lock = crate::cars::SUNROOF_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let files = crate::models::built_in().unwrap_or_else(|e| panic!("{e}"));
    let files: &'static crate::models::Registry = Box::leak(Box::new(files));
    let painted = |kind, paint| {
        windowless_as(
            kind,
            DrawnAs {
                files: Some(files),
                paint,
            },
        )
    };
    let put_down = |kind| painted(kind, None);

    let mut got: Vec<(String, &'static str, Vec<One>)> = Vec::new();
    let mut look = |car: String, mut app: App| {
        got.extend(states(&mut app).map(|(state, all)| (car.clone(), state, all)));
    };
    for kind in CarKind::ALL {
        let n = kind.key();
        look(n.into(), put_down(kind));
        if options::roof_open(kind).is_some() {
            // (Put down closed, as a tool run has it, and folded back.)
            let mut app = put_down(kind);
            options::toggle_roof(kind);
            for _ in 0..60 {
                app.update();
            }
            look(format!("{n}, roof open"), app);
            options::toggle_roof(kind);
        }
        let tyres = options::find(kind, options::Role::Tyres);
        if let (Some(i), Some(_)) = (tyres, kind.tyre_drawn(&kind.params())) {
            let mut app = put_down(kind);
            let sim = &mut app.world_mut().resource_mut::<SimRes>().0;
            let car = &mut sim.cars[0];
            let other = 1 - options::current(car, i).unwrap();
            options::choose(car, i, other).unwrap();
            app.update();
            app.update();
            look(
                format!("{n}, {} tyres", crate::tuning::tyre_choices(kind)[other].key()),
                app,
            );
        }
    }

    let mut row =
        |car: String, state: &'static str, app: &mut App, see: fn(&mut App) -> Vec<One>| {
            app.world_mut().run_system_once(spawn_blob).unwrap();
            got.push((car, state, see(app)));
        };
    let mut app = put_down(CarKind::Camoscio);
    row("camoscio".into(), "frame only", &mut app, |app| {
        seen(app, BodyMode::FrameOnly);
        with_shadow(app)
    });

    // (Half open, and one frame of `windowless_as` further: 0.528 of the way.)
    let mut app = put_down(CarKind::Piera);
    options::toggle_roof(CarKind::Piera);
    let w = app.world_mut();
    let mut q = w.query::<&mut Sunroof>();
    q.single_mut(w).unwrap().open = 0.5;
    app.update();
    options::toggle_roof(CarKind::Piera);
    row(
        "piera, roof half-way".into(),
        "at rest",
        &mut app,
        with_shadow,
    );

    // (Another engine alone does not draw the car again, and the lamps' speeds are taken when it is
    // drawn: it is asked for here. At 6500 rpm two are lit, three with the default engine.)
    let kind = CarKind::Peperina;
    let mut app = put_down(kind);
    let sim = &mut app.world_mut().resource_mut::<SimRes>().0;
    let car = &mut sim.cars[0];
    let i = options::find(kind, options::Role::Engine).unwrap();
    let other = 1 - options::current(car, i).unwrap();
    options::choose(car, i, other).unwrap();
    car.car_gen = car.car_gen.wrapping_add(1);
    app.update();
    app.update();
    let w = app.world_mut();
    let mut q = w.query::<&ShiftLamp>();
    let lit = q.iter(w).filter(|l| l.rpm <= 6500.0).count();
    assert_eq!(lit, 2, "the lamps are the other engine's");
    let engine = kind.engines()[other].0;
    row(
        format!("{}, engine {engine}", kind.key()),
        "moved, 6500 rpm",
        &mut app,
        |app| moved_by_hand(app, Some(6500.0)),
    );

    let (kind, name) = (CarKind::Paciosa, "dark_green");
    let paint = crate::vehicles::palette_index(name).unwrap();
    assert_ne!(kind.paint(), paint, "a second paint");
    let mut app = painted(kind, Some(paint));
    row(
        format!("{}, {name}", kind.key()),
        "at rest",
        &mut app,
        with_shadow,
    );

    let recorded = |car: &str, state: &str| {
        let row = RECORDED.iter().find(|r| r.0 == car && r.1 == state);
        row.map_or([0; 2], |r| r.2)
    };
    println!("const RECORDED: [Row; {}] = [", got.len());
    for (car, state, all) in &got {
        let [body, physics] = digests(all);
        println!("    ({car:?}, {state:?}, [{body:#018x}, {physics:#018x}]),");
    }
    println!("];");
    let line = |(car, state, all): &(String, &str, Vec<One>)| {
        let v = values(all).map(|(w, [a, b])| format!("{w:016x} {a:?} {b:?}"));
        format!("{car}, {state} | {}", v.join(" "))
    };
    let lines: Vec<String> = got.iter().map(line).collect();
    let write = std::env::var("M7_RECORD_DRAWN_VALUES").is_ok_and(|v| v == "1");
    let was = std::fs::read_to_string(VALUES).unwrap_or_default();
    let mut beyond = Vec::new();
    if !write {
        if was.lines().count() != lines.len() {
            let n = was.lines().count();
            beyond.push(format!("{} rows, recorded {n}", lines.len()));
        }
        let kept = |l: &str| -> [Kept; 2] {
            let v: Vec<&str> = l.split_once(" | ").unwrap().1.split(' ').collect();
            let n = |k: usize| v[k].parse::<f64>().unwrap();
            let w = |k: usize| u64::from_str_radix(v[k], 16).unwrap();
            [(w(0), [n(1), n(2)]), (w(3), [n(4), n(5)])]
        };
        let mut most = 0.0f64;
        for ((car, state, all), l) in got.iter().zip(was.lines()) {
            let row = format!("{car}, {state}");
            if !l.starts_with(&format!("{row} | ")) {
                beyond.push(format!("{row}: recorded in its place: {l}"));
                continue;
            }
            let both = values(all).into_iter().zip(kept(l));
            for ((now, was), what) in both.zip(["body", "physics shown"]) {
                for (x, y) in now.1.iter().zip(&was.1) {
                    most = most.max((x - y).abs());
                }
                let e = differs(now, was, NEAR);
                beyond.extend(e.map(|e| format!("{row}, {what}: {e}")));
            }
        }
        println!("the values: at most {most:.1e} apart, {NEAR:.0e} allowed");
    }
    // The triangles, before the digests: when those differ and these do not, the same car is
    // drawn from other pieces.
    let line = |(car, state, all): &(String, &str, Vec<One>)| {
        let t = body_triangles(all);
        let sums = t.sums.map(|x| format!("{x:.6}")).join(" ");
        format!("{car}, {state} | {} {sums}", t.n)
    };
    let sets: Vec<String> = got.iter().map(line).collect();
    if std::env::var("M7_RECORD_DRAWN_TRIANGLES").is_ok_and(|v| v == "1") {
        assert!(
            EXACT_HERE,
            "the triangles are written where the digests are of"
        );
        std::fs::write(TRIANGLES, sets.join("\n") + "\n").unwrap();
    }
    let was = std::fs::read_to_string(TRIANGLES).unwrap_or_default();
    assert_eq!(was.lines().count(), sets.len(), "the rows of the triangles");
    let (mut other, mut most) = (Vec::new(), 0.0f64);
    for (now, was) in sets.iter().zip(was.lines()) {
        let cut = |l: &str| -> (String, Vec<f64>) {
            let (row, v) = l.split_once(" | ").unwrap();
            (
                row.into(),
                v.split(' ').map(|x| x.parse().unwrap()).collect(),
            )
        };
        let ((row, a), (of, b)) = (cut(now), cut(was));
        assert_eq!((&row, a.len()), (&of, b.len()), "the rows of the triangles");
        let off = (a.iter().zip(&b).skip(1)).fold(0.0f64, |m, (x, y)| m.max((x - y).abs()));
        most = most.max(off);
        if a[0] != b[0] || off > TRIANGLES_NEAR {
            other.push(format!(
                "{row}: {} triangles, recorded {}; a sum {off:.3} apart",
                a[0], b[0]
            ));
        }
    }
    println!("the triangles: the sums at most {most:.1e} apart, {TRIANGLES_NEAR} allowed");
    // (Asserted last: the parts are printed first, and the values written.)
    for l in &other {
        println!("other triangles: {l}");
    }
    let same_triangles = || assert!(other.is_empty(), "other triangles are drawn: {other:#?}");
    let (mut missing, mut wrong) = (Vec::new(), Vec::new());
    for (car, state, all) in &got {
        let (now, was) = (digests(all), recorded(car, state));
        for (k, what) in ["body", "physics shown"].into_iter().enumerate() {
            if now[k] == was[k] {
                continue;
            }
            let of = || all.iter().filter(|o| o.physics == (k == 1));
            println!("{car}, {state}, {what}: {} entities", of().count());
            for o in of() {
                println!("  {:016x} {}", o.digest, o.says);
            }
            let line = format!(
                "{car}, {state}, {what}: {:#018x}, recorded {:#018x}",
                now[k], was[k]
            );
            let list = if was[k] == 0 {
                &mut missing
            } else {
                &mut wrong
            };
            list.push(line);
        }
    }
    let gone = |r: &&Row| {
        !got.iter()
            .any(|(car, state, _)| r.0 == car && r.1 == *state)
    };
    let gone: Vec<&Row> = RECORDED.iter().filter(gone).collect();
    assert!(gone.is_empty(), "rows of no car: {gone:?}");
    assert!(beyond.is_empty(), "beyond the tolerance: {beyond:#?}");
    if !EXACT_HERE {
        assert!(!write, "the values are written where the digests are of");
        same_triangles();
        return;
    }
    assert!(
        wrong.is_empty(),
        "drawn otherwise than recorded: {wrong:#?}"
    );
    assert!(
        missing.is_empty(),
        "to be recorded (the table is printed above): {missing:#?}"
    );
    if write {
        std::fs::write(VALUES, lines.join("\n") + "\n").unwrap();
    }
    same_triangles();
}
