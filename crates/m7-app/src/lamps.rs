//! The cars' lamps: dipped and main beam, tail and stop lamps, turn signals.
//!
//! Where they are comes from the car's own file (`CarLamps::of`): the pieces of its body in
//! the materials `lamp`, `red` and `amber`. How they are switched is the simulated car's
//! (`SimCar::lamps`). Their beams, colours and rhythm are data (`lamp_file`). What a lamp looks like lit is its own piece, drawn glowing; what it
//! lights are spot lights, where there is a night to light (`sky::supported`).
//!
//! The lights have the lamps' own strengths, day and night. The lit faces are drawn as at night,
//! and by day and at dusk taken back by the exposure (`set_lamps`).

use crate::car_view::{BodyMode, SimCarOf, ViewSettings};
use crate::dusk::Dusk;
use crate::lamp_file::{lamps, Beam};
use crate::models::{Material, Node, Pieces};
use crate::SimRes;
use bevy::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub const NAMES: [&str; 2] = ["left", "right"];

    pub fn parse(s: &str) -> Option<Side> {
        [Side::Left, Side::Right]
            .into_iter()
            .zip(Self::NAMES)
            .find_map(|(side, n)| (n == s).then_some(side))
    }

    /// -1 left, 1 right: the model's Z and the steering's sign.
    fn sign(self) -> f32 {
        match self {
            Side::Left => -1.0,
            Side::Right => 1.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Signal {
    side: Side,
    /// Since it was put on [s].
    on_for: f32,
    /// The steering wheel has set the cam.
    set: bool,
}

/// A car's lamp switches and its turn signal's stalk.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Switches {
    pub on: bool,
    /// Which beam; it stays where it is put while the lamps are off.
    pub high: bool,
    signal: Option<Signal>,
}

fn signal() -> &'static crate::lamp_file::Signal {
    &lamps().signal
}

impl Switches {
    pub const NAMES: [&str; 3] = ["off", "low", "high"];

    pub fn parse(s: &str) -> Option<Switches> {
        let k = Self::NAMES.iter().position(|n| *n == s)?;
        Some(Switches {
            on: k > 0,
            high: k == 2,
            signal: None,
        })
    }

    /// The one key's way round: off, low, high.
    pub fn step(&mut self) {
        (self.on, self.high) = match (self.on, self.high) {
            (false, _) => (true, false),
            (true, false) => (true, true),
            (true, true) => (false, false),
        };
    }

    /// The stalk pushed to `side`: from there, off.
    pub fn push(&mut self, side: Side) {
        self.signal = match self.signal {
            Some(s) if s.side == side => None,
            _ => Some(Signal {
                side,
                on_for: 0.0,
                set: false,
            }),
        };
    }

    /// `dt` later, the steering wheel at `wheel_deg` (right positive).
    fn tick(&mut self, dt: f32, wheel_deg: f32) {
        let Some(s) = &mut self.signal else { return };
        s.on_for += dt;
        let into = wheel_deg * s.side.sign();
        s.set |= into >= signal().set;
        if s.set && into <= signal().free {
            self.signal = None;
        }
    }

    /// Whether `side`'s turn signals are lit now (each flash begins lit).
    pub fn flash(&self, side: Side) -> bool {
        self.signal
            .is_some_and(|s| s.side == side && (s.on_for * signal().hz).fract() < signal().lit)
    }
}

// ---------------------------------------------------------------------------------------
// Where they are

/// The faces of one kind of lamp: corners and normals, three to a triangle.
#[derive(Clone, Default)]
struct Glow {
    pos: Vec<Vec3>,
    nor: Vec<Vec3>,
}

/// A car's lamps in its model's frame (X forwards, Y up, Z right); on the root of a drawn car,
/// in the chassis'.
#[derive(Component, Clone, Default)]
pub struct CarLamps {
    /// The headlamps' foremost points at mid height, left and right.
    heads: [Option<Vec3>; 2],
    /// The middle between the red lamps, at their rearmost.
    rear: Option<Vec3>,
    /// The faces: headlamps, red lamps, the amber ones on the left and on the right.
    faces: [Glow; 4],
}

/// The place of each kind in `CarLamps::faces`.
const HEAD: usize = 0;
const RED: usize = 1;
const AMBER: usize = 2;

/// How far a lit face stands off the lamp it covers [m].
const OFF_THE_GLASS: f32 = 0.002;

impl CarLamps {
    /// The lamps on the nodes of a car's body. On each side the largest piece of `lamp` ahead
    /// of the middle is the headlamp (a smaller one is a fog lamp); all the red behind it is
    /// tail and stop lamp, all the amber turn signal.
    pub fn of<'a>(body: impl Iterator<Item = &'a Node>, materials: &[Material]) -> CarLamps {
        let mut out = CarLamps::default();
        let mut heads: [(f32, Glow); 2] = Default::default();
        for n in body {
            for (material, glow) in pieces(n, materials) {
                let (lo, hi) = glow.bounds();
                let mid = (lo + hi) / 2.0;
                let side = (mid.z > 0.0) as usize;
                match material {
                    "lamp" if mid.x > 0.0 => {
                        let size = (hi - lo).y * (hi - lo).z;
                        if size > heads[side].0 {
                            out.heads[side] = Some(mid.with_x(hi.x));
                            heads[side] = (size, glow);
                        }
                    }
                    "red" if mid.x < 0.0 => {
                        let was = out.rear.unwrap_or(mid.with_x(lo.x));
                        out.rear = Some(Vec3::new(was.x.min(lo.x), (was.y + mid.y) / 2.0, 0.0));
                        out.faces[RED].join(glow);
                    }
                    "amber" => out.faces[AMBER + side].join(glow),
                    _ => {}
                }
            }
        }
        for (_, glow) in heads {
            out.faces[HEAD].join(glow);
        }
        out
    }

    /// The lamps with the model's frame at `offset` in the chassis'.
    pub fn placed(&self, offset: Vec3) -> CarLamps {
        let mut out = self.clone();
        for p in (out.heads.iter_mut().flatten())
            .chain(&mut out.rear)
            .chain(out.faces.iter_mut().flat_map(|g| &mut g.pos))
        {
            *p += offset;
        }
        out
    }
}

/// A node's faces in the three materials, piece by piece, in the model's frame.
fn pieces<'a>(n: &Node, materials: &'a [Material]) -> Vec<(&'a str, Glow)> {
    let mut out = Vec::new();
    for name in ["lamp", "red", "amber"] {
        let Some(m) = materials.iter().position(|m| m.name == name) else {
            continue;
        };
        let mesh = n.mesh.only(|t| n.mesh.material[t] == m);
        let of = Pieces::of(&mesh.pos).numbers();
        let mut glows: std::collections::BTreeMap<usize, Glow> = Default::default();
        for (i, (p, d)) in mesh.pos.iter().zip(&mesh.nor).enumerate() {
            let g = glows.entry(of[i / 3]).or_default();
            g.pos.push(n.at.transform_point((*p).into()));
            g.nor.push(n.at.rotation * Vec3::from(*d));
        }
        let name = materials[m].name.as_str();
        out.extend(glows.into_values().map(|g| (name, g)));
    }
    out
}

impl Glow {
    fn join(&mut self, more: Glow) {
        self.pos.extend(more.pos);
        self.nor.extend(more.nor);
    }

    fn bounds(&self) -> (Vec3, Vec3) {
        let first = self.pos.first().copied().unwrap_or_default();
        let all = self.pos.iter();
        all.fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
    }

    fn mesh(&self) -> Mesh {
        let out = self.pos.iter().zip(&self.nor);
        let pos: Vec<[f32; 3]> = out.map(|(p, n)| (*p + *n * OFF_THE_GLASS).into()).collect();
        let nor: Vec<[f32; 3]> = self.nor.iter().map(|n| (*n).into()).collect();
        Mesh::new(
            bevy::mesh::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
    }
}

// ---------------------------------------------------------------------------------------
// What they light

pub struct LampsPlugin {
    /// The switches the run starts with (`--lights`); `None`: by the light.
    pub start: Option<Switches>,
    /// The turn signal it starts with (`--signal`).
    pub signal: Option<Side>,
}

/// `LampsPlugin`'s start, until the first frame has read it.
#[derive(Resource)]
struct Start(Option<Switches>, Option<Side>);

impl Plugin for LampsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Start(self.start, self.signal))
            .add_systems(First, sort_lights_on_the_processor)
            .add_systems(
                Update,
                (start_lamps, work_the_stalk)
                    .chain()
                    .before(crate::Stage::Hud),
            )
            .add_systems(
                Update,
                (fit_lamps, set_lamps).chain().after(crate::Stage::Hud),
            );
        if crate::sky::supported() {
            app.add_systems(First, patch_light_shader);
        }
    }
}

/// The lamps as the run starts them.
fn start_lamps(mut start: ResMut<Start>, mut sim: ResMut<SimRes>) {
    if let Some(side) = start.1.take() {
        sim.0.cars[0].lamps.push(side);
    }
    if let Some(s) = start.0.take() {
        for car in &mut sim.0.cars {
            (car.lamps.on, car.lamps.high) = (s.on, s.high);
        }
    }
}

fn work_the_stalk(time: Res<Time>, mut sim: ResMut<SimRes>) {
    for car in &mut sim.0.cars {
        let lock = crate::car_view::lock_deg(car);
        let wheel = car.controls.steer as f32 * lock;
        car.lamps.tick(time.delta_secs(), wheel);
    }
}

/// The lights are sorted into each camera's clusters on the processor, as the engine does in
/// the browser. On the graphics card it sizes its lists by a number read back from the card
/// and takes that number without a limit: one wrong one (2^31 entries, 8.6 GB, for a handful
/// of lamps) ended the game.
fn sort_lights_on_the_processor(set: Option<ResMut<bevy::light::cluster::GlobalClusterSettings>>) {
    if let Some(mut set) = set.filter(|s| s.gpu_clustering.is_some()) {
        set.gpu_clustering = None;
    }
}

/// Where the engine's light shader takes a spot light's cone, and what stands there with the
/// dipped beam's shape in it.
const CONE: &str = "let spot_attenuation = attenuation * attenuation;";
const CONE_AND_SHAPE: &str = "var spot_attenuation = attenuation * attenuation;
    if (*light).light_custom_data.z > 9000.0 {
        spot_attenuation *= dipped_beam(spot_dir, -normalize(light_to_frag));
    }";

/// Adds the dipped beam's shape to the engine's spot lights: the engine's own light pictures
/// for this need a feature the Mac's graphics lack. A spot whose inner and outer angles are
/// equal (its scale then is the engine's largest, 10,000) gets the shape; the others stay as
/// they are.
fn patch_light_shader(shaders: Option<ResMut<Assets<Shader>>>, mut frames: Local<u32>) {
    use bevy::shader::Source;
    // (The engine's shaders are there within the first frames.)
    const LAST: u32 = 600;
    let (Some(mut shaders), true) = (shaders, *frames < LAST) else {
        return;
    };
    *frames += 1;
    let found = shaders.iter().find_map(|(id, s)| match &s.source {
        Source::Wesl(t) | Source::Wgsl(t) if t.contains(CONE) => Some((id, t.to_string())),
        _ => None,
    });
    let Some((id, text)) = found else {
        if *frames == LAST {
            error!("the dipped beam has no shape: the engine's light shader has changed");
        }
        return;
    };
    *frames = LAST;
    let text =
        text.replace(CONE, CONE_AND_SHAPE) + &lamps().shape + include_str!("dipped_beam.wesl");
    if let Some(mut s) = shaders.get_mut(id) {
        s.source = match s.source {
            Source::Wesl(_) => Source::Wesl(text.into()),
            _ => Source::Wgsl(text.into()),
        };
    };
}

/// A headlamp's light of car `car`: which cone, and the lamp's side (-1 left, 1 right).
#[derive(Component)]
struct HeadLight {
    car: usize,
    cone: usize,
    side: f32,
}
/// The red lamps' light of a car.
#[derive(Component)]
struct RearLight(usize);
/// The lit faces of a car, one kind (`CarLamps::faces`).
#[derive(Component)]
struct Face {
    car: usize,
    kind: usize,
}

/// The lamps on a newly drawn car, children of its body.
fn fit_lamps(
    mut commands: Commands,
    cars: Query<(Entity, &SimCarOf, &CarLamps), Added<SimCarOf>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let figures = lamps();
    let cones = |b: &Beam| b.cones.len();
    let cones = cones(&figures.low).max(cones(&figures.high));
    for (root, of, lamps) in &cars {
        let car = of.0;
        for (kind, glow) in lamps.faces.iter().enumerate() {
            if glow.pos.is_empty() {
                continue;
            }
            commands.spawn((
                ChildOf(root),
                Face { car, kind },
                Mesh3d(meshes.add(glow.mesh())),
                MeshMaterial3d(materials.add(StandardMaterial {
                    unlit: true,
                    fog_enabled: false,
                    ..default()
                })),
                Transform::default(),
                Visibility::Hidden,
                bevy::light::NotShadowCaster,
            ));
        }
        if !crate::sky::supported() {
            continue;
        }
        for (side, at) in [-1.0, 1.0].into_iter().zip(lamps.heads) {
            let Some(at) = at else { continue };
            for cone in 0..cones {
                commands.spawn((
                    ChildOf(root),
                    HeadLight { car, cone, side },
                    SpotLight {
                        color: figures.head_colour.into(),
                        radius: 0.08,
                        ..default()
                    },
                    // (just ahead of the glass, so the body does not shade it)
                    Transform::from_translation(at + Vec3::X * 0.06),
                    Visibility::Hidden,
                ));
            }
        }
        if let Some(at) = lamps.rear {
            commands.spawn((
                ChildOf(root),
                RearLight(car),
                SpotLight {
                    color: figures.rear_colour.into(),
                    range: figures.rear.reach,
                    radius: 0.3,
                    inner_angle: figures.rear.angles[0],
                    outer_angle: figures.rear.angles[1],
                    ..default()
                },
                Transform::from_translation(at - Vec3::X * 0.05)
                    .looking_to(Vec3::new(-1.0, -figures.rear.dip.tan(), 0.0), Vec3::Y),
                Visibility::Hidden,
            ));
        }
    }
}

fn show(on: bool) -> Visibility {
    if on {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// The lamps as switched and as the brake pedal is (in the replay the recorded pedal, the
/// switches as they are), with shadows where the preset has them.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn set_lamps(
    sim: Res<SimRes>,
    dusk: Res<Dusk>,
    rewind: Res<crate::telemetry::Rewind>,
    view: Res<ViewSettings>,
    mut heads: Query<
        (&HeadLight, &mut SpotLight, &mut Transform, &mut Visibility),
        Without<RearLight>,
    >,
    mut rears: Query<(&RearLight, &mut SpotLight, &mut Visibility), Without<HeadLight>>,
    mut faces: Query<
        (&Face, &MeshMaterial3d<StandardMaterial>, &mut Visibility),
        (Without<HeadLight>, Without<RearLight>),
    >,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let figures = lamps();
    let night = dusk.night();
    // (On `low` nothing is lit by day, `world::flat_light`.)
    let lit = night > 0.0 || crate::sky::enabled();
    let shadows = crate::quality::current().shadow().is_some();
    let braking = |i: usize| match rewind.shown_of(i) {
        Some(v) => v.ch[crate::rewind::ch::BRK] > figures.rear.brake,
        None => sim.0.cars[i].controls.brake as f32 > figures.rear.brake,
    };
    let lumens = |cd: f32| cd * 4.0 * std::f32::consts::PI;
    for (h, mut light, mut at, mut seen) in &mut heads {
        let s = sim.0.cars[h.car].lamps;
        let bulb = figures.bulb(sim.0.cars[h.car].kind);
        let (beam, peak) = if s.high {
            (&figures.high, bulb.high)
        } else {
            (&figures.low, bulb.low)
        };
        let cone = beam.cones.get(h.cone).filter(|_| s.on && lit);
        seen.set_if_neq(show(cone.is_some()));
        let Some(c) = cone else { continue };
        light.intensity = lumens(peak * c.share * beam.eye.powf(night));
        light.range = c.reach;
        [light.inner_angle, light.outer_angle] = c.angles;
        light.shadow_maps_enabled = shadows && c.shadows;
        let (sin, cos) = c.dip.sin_cos();
        let (out, ahead) = (h.side * c.splay).sin_cos();
        at.rotation = Transform::default()
            .looking_to(Vec3::new(cos * ahead, -sin, cos * out), Vec3::Y)
            .rotation;
    }
    for (of, mut light, mut seen) in &mut rears {
        let stop = braking(of.0);
        light.intensity = lumens(if stop {
            figures.rear.stop
        } else {
            figures.rear.tail
        });
        seen.set_if_neq(show(lit && (stop || sim.0.cars[of.0].lamps.on)));
    }
    let body = view.body_mode != BodyMode::FrameOnly;
    let share = (-dusk.meter_opens()).exp2();
    for (f, m, mut seen) in &mut faces {
        let s = &sim.0.cars[f.car].lamps;
        let glow = match f.kind {
            HEAD => s.on.then_some(figures.glow.head),
            RED if braking(f.car) => Some(figures.glow.stop),
            RED => s.on.then_some(figures.glow.tail),
            AMBER => s.flash(Side::Left).then_some(figures.glow.turn),
            _ => s.flash(Side::Right).then_some(figures.glow.turn),
        };
        seen.set_if_neq(show(body && glow.is_some()));
        let Some(glow) = glow else { continue };
        let c = Color::LinearRgba(LinearRgba {
            alpha: 1.0,
            ..glow * share
        });
        if materials.get(&m.0).is_some_and(|m| m.base_color != c) {
            if let Some(mut m) = materials.get_mut(&m.0) {
                m.base_color = c;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_goes_round_and_the_beam_stays() {
        let mut s = Switches::default();
        for want in ["low", "high", "off"] {
            s.step();
            assert_eq!(s, Switches::parse(want).unwrap(), "{want}");
        }
        s.high = true;
        s.on = true;
        s.on = false;
        assert!(s.high);
        assert_eq!(Switches::parse("on"), None);
    }

    #[test]
    fn the_stalk_flashes_and_comes_back_after_the_bend() {
        let mut s = Switches::default();
        s.push(Side::Left);
        assert!(s.flash(Side::Left) && !s.flash(Side::Right));
        // Half a flash later it is dark, a whole one later lit.
        s.tick(0.5 / signal().hz + 0.01, 0.0);
        assert!(!s.flash(Side::Left));
        s.tick(0.5 / signal().hz, 0.0);
        assert!(s.flash(Side::Left));
        // A lane's worth of steering, or the wrong way: it stays.
        for wheel in [-30.0, 0.0, 200.0, 0.0] {
            s.tick(0.0, wheel);
            assert!(s.signal.is_some(), "{wheel}");
        }
        // Into the bend and straight again: it goes.
        s.tick(0.0, -90.0);
        s.tick(0.0, -20.0);
        assert!(s.signal.is_some());
        s.tick(0.0, -10.0);
        assert!(s.signal.is_none());
        // Pushed twice: off; pushed the other way: across.
        s.push(Side::Left);
        s.push(Side::Right);
        assert!(s.flash(Side::Right) && !s.flash(Side::Left));
        s.push(Side::Right);
        assert!(s.signal.is_none());
    }

    /// Every car's own file has two headlamps, red lamps at the tail, and amber ones front and
    /// rear on both sides, mirrored.
    #[test]
    fn every_car_has_its_lamps() {
        for kind in crate::cars::CarKind::ALL {
            let l = &crate::models::own_car(kind).lamps_lit;
            let [Some(a), Some(b)] = l.heads else {
                panic!("{kind:?}: {:?}", l.heads)
            };
            assert!(
                (a - b * Vec3::new(1.0, 1.0, -1.0)).length() < 0.01,
                "{kind:?}"
            );
            assert!(
                a.x > 1.0 && (0.4..1.0).contains(&a.y) && a.z < -0.3,
                "{kind:?}: {a}"
            );
            let rear = l.rear.unwrap_or_else(|| panic!("{kind:?}: no red lamps"));
            assert!(rear.x < -1.0, "{kind:?}: {rear}");
            for (side, g) in [-1.0, 1.0].into_iter().zip(&l.faces[AMBER..]) {
                assert!(g.pos.iter().all(|p| p.z * side > 0.0), "{kind:?}");
                let (lo, hi) = g.bounds();
                assert!(lo.x < -1.0 && hi.x > 1.0, "{kind:?}: {lo} {hi}");
            }
        }
    }

    /// What is lit on a car at a height of the sun: its headlamps' lights, its rear light's
    /// strength [cd], its lit faces by kind.
    fn lit(sun_deg: f32, switches: Switches, brake: f64) -> (usize, Option<f32>, Vec<usize>) {
        use bevy::ecs::system::RunSystemOnce;
        let mut sim = crate::sim::Sim::new();
        sim.cars[0].lamps = switches;
        sim.cars[0].controls.brake = brake;
        let on_car = crate::models::own_car(sim.cars[0].kind).lamps_lit.clone();
        let mut w = World::new();
        w.insert_resource(SimRes(sim));
        w.insert_resource(Dusk { sun_deg });
        w.init_resource::<crate::telemetry::Rewind>();
        w.init_resource::<ViewSettings>();
        w.init_resource::<Assets<Mesh>>();
        w.init_resource::<Assets<StandardMaterial>>();
        w.spawn((SimCarOf(0), on_car));
        w.run_system_once(fit_lamps).unwrap();
        w.run_system_once(set_lamps).unwrap();
        let on = |v: &Visibility| *v != Visibility::Hidden;
        let mut q = w.query_filtered::<&Visibility, With<HeadLight>>();
        let heads = q.iter(&w).filter(|v| on(v)).count();
        let mut q = w.query_filtered::<(&SpotLight, &Visibility), With<RearLight>>();
        let rear = q.iter(&w).find(|(_, v)| on(v));
        let rear = rear.map(|(l, _)| l.intensity / (4.0 * std::f32::consts::PI));
        let mut q = w.query::<(&Face, &Visibility)>();
        let mut faces: Vec<_> = (q.iter(&w).filter(|(_, v)| on(v)))
            .map(|(f, _)| f.kind)
            .collect();
        faces.sort_unstable();
        (heads, rear, faces)
    }

    /// At dusk and at night alike: nothing is lit unless it is switched on, the stop lamps
    /// follow the pedal alone, and the beams are the ones of the file on both sides.
    #[test]
    fn the_lamps_are_lit_as_switched_and_braked() {
        let f = lamps();
        let near = |got: Option<f32>, want: f32| got.is_some_and(|g| (g / want - 1.0).abs() < 1e-3);
        let at = |name: &str| Switches::parse(name).unwrap();
        for sun in [-60.0, -8.0] {
            // Dark, also with a foot that only rests on the pedal.
            for foot in [0.0, f.rear.brake as f64 * 0.99] {
                assert_eq!(lit(sun, at("off"), foot), (0, None, vec![]), "{sun} {foot}");
            }
            let (heads, rear, faces) = lit(sun, at("off"), 0.5);
            assert_eq!((heads, faces), (0, vec![RED]), "{sun}");
            assert!(near(rear, f.rear.stop), "{sun}: {rear:?}");
            for (name, beam) in [("low", &f.low), ("high", &f.high)] {
                for (foot, want) in [(0.0, f.rear.tail), (0.5, f.rear.stop)] {
                    let (heads, rear, faces) = lit(sun, at(name), foot);
                    assert_eq!(heads, 2 * beam.cones.len(), "{sun} {name}");
                    assert_eq!(faces, [HEAD, RED], "{sun} {name}");
                    assert!(near(rear, want), "{sun} {name} {foot}: {rear:?}");
                }
            }
            for (side, k) in [(Side::Left, AMBER), (Side::Right, AMBER + 1)] {
                let mut s = at("off");
                s.push(side);
                assert_eq!(lit(sun, s, 0.0), (0, None, vec![k]), "{sun} {side:?}");
            }
        }
    }

    /// The lights are sorted on the processor, whatever the engine chose.
    #[test]
    fn the_lights_are_not_sorted_on_the_graphics_card() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::light::cluster::{GlobalClusterGpuSettings, GlobalClusterSettings};
        let mut w = World::new();
        // (No renderer: nothing to set.)
        w.run_system_once(sort_lights_on_the_processor).unwrap();
        w.insert_resource(GlobalClusterSettings {
            supports_storage_buffers: true,
            clustered_decals_are_usable: true,
            gpu_clustering: Some(GlobalClusterGpuSettings {
                initial_z_slice_list_capacity: 1024,
                initial_index_list_capacity: 65_536,
            }),
            max_uniform_buffer_clusterable_objects: 204,
            view_cluster_bindings_max_indices: 16_384,
        });
        w.run_system_once(sort_lights_on_the_processor).unwrap();
        let set = w.resource::<GlobalClusterSettings>();
        assert!(set.gpu_clustering.is_none() && set.supports_storage_buffers);
    }

    /// The dipped beam's shape goes into the engine's light shader once, with its figures.
    #[test]
    fn the_dipped_beam_is_put_into_the_light_shader() {
        use bevy::ecs::system::RunSystemOnce;
        let mut shaders = Assets::<Shader>::default();
        let other = shaders.add(Shader::from_wgsl("fn other() {}", "other.wgsl"));
        let light = format!("fn spot_light() {{\n    {CONE}\n}}\n");
        let light = shaders.add(Shader::from_wgsl(light, "light.wgsl"));
        let mut w = World::new();
        w.insert_resource(shaders);
        w.run_system_once(patch_light_shader).unwrap();
        let text = |h: &Handle<Shader>| {
            let all = w.resource::<Assets<Shader>>();
            all.get(h).unwrap().source.as_str().to_string()
        };
        assert_eq!(text(&other), "fn other() {}");
        let light = text(&light);
        assert!(!light.contains(CONE) && light.contains(CONE_AND_SHAPE));
        assert!(light.contains(&lamps().shape) && light.contains("fn dipped_beam("));
    }
}
