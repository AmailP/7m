//! The cars' lamps: dipped and main beam, tail and stop lamps, turn signals.
//!
//! Where they are and how they shine comes from the car's own file (`CarLamps::of`): the pieces
//! of its body in the materials `lamp`, `red` and `amber`, and the lamps' places with their beams
//! (`lamp_file::LIGHTS`). How they are switched is the simulated car's (`SimCar::lamps`). What a
//! lamp looks like lit is its own piece, drawn glowing; what it lights are spot lights, where
//! there is a night to light (`sky::supported`).
//!
//! The lights have the lamps' own strengths, day and night. The lit faces are drawn as at night,
//! and by day and at dusk taken back by the exposure (`set_lamps`).

use crate::car_view::{BodyMode, SimCarOf, ViewSettings};
use crate::cars::CarKind;
use crate::dusk::Dusk;
use crate::lamp_file::{lamps, light, says, Cone, Flash, Head, Says, Table, LIGHTS, WIDEST};
use crate::lamp_supply::{Bulb, Fed, Filament, Supply, Turning};
use crate::models::{Material, ModelFile, Node, Pieces};
use crate::SimRes;
use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::render::settings::Backends;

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

    /// As `--lights` takes them.
    pub fn name(&self) -> &'static str {
        Self::NAMES[if self.on { 1 + self.high as usize } else { 0 }]
    }

    /// The turn signal that is on, as `--signal` takes it.
    pub fn signalling(&self) -> Option<&'static str> {
        self.signal.map(|s| match s.side {
            Side::Left => Side::NAMES[0],
            Side::Right => Side::NAMES[1],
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
        s.set |= into >= lamps().set;
        if s.set && into <= lamps().free {
            self.signal = None;
        }
    }

    /// Whether the turn signal is on to `side`, lit or between two flashes.
    fn to(&self, side: Side) -> bool {
        self.signal.is_some_and(|s| s.side == side)
    }

    /// Whether `side`'s turn signals are lit now in the car's rhythm (each flash begins lit).
    pub fn flash(&self, side: Side, of: Flash) -> bool {
        self.signal
            .is_some_and(|s| s.side == side && (s.on_for * of.hz).fract() < of.lit)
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

/// A lamp that lights something, at the middle of its glass, foremost or rearmost.
#[derive(Clone, Debug)]
struct Lamp {
    at: Vec3,
    /// Where it points.
    to: Vec3,
    says: Says,
}

/// A car's lamps in its model's frame (X forwards, Y up, Z right); on the root of a drawn car,
/// in the chassis'.
#[derive(Component, Clone)]
pub struct CarLamps {
    lamps: Vec<Lamp>,
    /// The turn signals' rhythm.
    pub flash: Flash,
    /// What feeds them; `None`: always the same.
    pub supply: Option<Supply>,
    /// The lit faces: the headlamps with a dipped beam, those with a main beam alone, the red
    /// lamps, the amber ones on the left and on the right, and the red lamps that are turn signals too
    /// (`CarLamps::of`), the same.
    faces: [Glow; 7],
}

/// The place of each kind in `CarLamps::faces`.
const HEAD: usize = 0;
const MAIN: usize = 1;
const RED: usize = 2;
const AMBER: usize = 3;
const RED_TURN: usize = 5;
/// The rear turn signals' place among `LIGHTS`.
const TURN_REAR: usize = 3;

/// How far a lit face stands off the lamp it covers [m].
const OFF_THE_GLASS: f32 = 0.002;
/// The farthest a lamp's place may be from the middle of its glass, seen from ahead [m]. (Less
/// than from a headlamp to a fog lamp under it, 0.23 on il Camoscio.)
const AT_ITS_GLASS: f32 = 0.1;

/// The glass of a lamp: its material, its middle, foremost or rearmost, its size seen from ahead.
struct Pane {
    material: &'static str,
    at: Vec3,
    size: f32,
    glow: Glow,
}

impl CarLamps {
    /// The lamps of a car's file: at its lamps' places, and where it has none of a kind, at the
    /// body's glass, shining as the game has it. `body`: whether a node is of the body.
    pub fn of(f: &ModelFile, body: impl Fn(&Node) -> bool) -> Result<CarLamps, Vec<String>> {
        let mut panes = Vec::new();
        for n in f.nodes.iter().filter(|n| body(n)) {
            pieces(n, &f.materials, &mut panes);
        }
        let mut lamps: Vec<Lamp> = Vec::new();
        let mut flash = None;
        let mut turns_red: Vec<Vec3> = Vec::new();
        let mut bad = Vec::new();
        for (kind, (base, material)) in LIGHTS.into_iter().enumerate() {
            // (Red ahead is no tail lamp; the turn signals' amber is at both ends.)
            let ahead = [true, false, true, false][kind];
            // Without amber glass at the tail the red lamps there are the turn signals too.
            let amber = |p: &Pane| p.material == "amber" && p.at.x < 0.0;
            let shared = kind == TURN_REAR && !panes.iter().any(amber);
            let material = if shared { "red" } else { material };
            let glass = |p: &&Pane| p.material == material && (p.at.x > 0.0) == ahead;
            let mut own = Vec::new();
            for n in f.nodes.iter().filter(|n| light(&n.name) == Some(kind)) {
                let (at, to) = (n.at.translation, n.at.rotation * Vec3::X);
                let near = |p: &Pane| (p.at - at).yz().length() < AT_ITS_GLASS;
                if !panes.iter().filter(glass).any(near) {
                    bad.push(format!(
                        "node \"{}\": no glass of the body in `{material}` within {AT_ITS_GLASS} m \
                         of it",
                        n.name
                    ));
                }
                match says(&n.name, kind, n.extras.as_ref()) {
                    Ok(says) => own.push(Lamp { at, to, says }),
                    Err(e) => bad.push(e),
                }
            }
            // (A place in the middle is one lamp.)
            let beside = |l: &&Lamp| l.at.z.abs() > 0.01;
            let across: Vec<Lamp> = (own.iter().filter(beside).cloned())
                .map(|l| Lamp {
                    at: l.at * Vec3::new(1.0, 1.0, -1.0),
                    to: l.to * Vec3::new(1.0, 1.0, -1.0),
                    ..l
                })
                .collect();
            own.extend(across);
            if own.is_empty() {
                let says = says(base, kind, None).expect("the game's own");
                for side in [-1.0, 1.0] {
                    let at_side = panes.iter().filter(glass).filter(|p| p.at.z * side > 0.0);
                    let largest = at_side.max_by(|a, b| a.size.total_cmp(&b.size));
                    own.extend(largest.map(|p| Lamp {
                        at: p.at,
                        to: if ahead { Vec3::X } else { Vec3::NEG_X },
                        says: says.clone(),
                    }));
                }
            }
            if shared {
                // (The glass makes the light's colour, where the file says none.)
                let tail = lamps.iter().find_map(|l| l.says.tail.as_ref());
                let game = says(base, kind, None).expect("the game's own").turn;
                if let (Some(red), Some(game)) = (tail.map(|b| b.colour), game) {
                    let turns = own.iter_mut().filter_map(|l| l.says.turn.as_mut());
                    for turn in turns.filter(|t| t.colour == game.colour) {
                        turn.colour = red;
                    }
                }
                turns_red = own.iter().map(|l| l.at).collect();
            }
            flash = flash.or(own.iter().find_map(|l| l.says.flash));
            lamps.extend(own);
        }
        if !bad.is_empty() {
            return Err(bad);
        }
        let mut faces: [Glow; 7] = Default::default();
        for p in panes {
            let to = match p.material {
                "lamp" => {
                    let near = |l: &&Lamp| (l.at - p.at).yz().length() < AT_ITS_GLASS;
                    let head = |l: &&Lamp| l.says.low.is_some() || l.says.high.is_some();
                    match lamps.iter().filter(head).find(near) {
                        Some(l) if l.says.low.is_some() => HEAD,
                        Some(_) => MAIN,
                        None => continue,
                    }
                }
                "red"
                    if turns_red
                        .iter()
                        .any(|at| (*at - p.at).yz().length() < AT_ITS_GLASS)
                        && p.at.x < 0.0 =>
                {
                    RED_TURN + (p.at.z > 0.0) as usize
                }
                "red" if p.at.x < 0.0 => RED,
                "amber" => AMBER + (p.at.z > 0.0) as usize,
                _ => continue,
            };
            faces[to].join(p.glow);
        }
        let flash = flash.unwrap_or_else(|| {
            let k = LIGHTS.iter().position(|(n, _)| *n == "light_turn_front");
            let game = says("light_turn_front", k.expect("listed"), None).expect("the game's own");
            game.flash.expect("the front turn signal has it")
        });
        Ok(CarLamps {
            supply: lamps.iter().find_map(|l| l.says.supply),
            lamps,
            flash,
            faces,
        })
    }

    /// Whether a lamp's glass is a turn signal's too.
    fn red_turns(&self, l: &Lamp) -> bool {
        let near = |t: &Lamp| (t.at - l.at).yz().length() < AT_ITS_GLASS;
        let mut turns = (self.lamps.iter()).filter(|t| t.says.turn.is_some() && t.at.x < 0.0);
        self.faces[RED_TURN..].iter().any(|g| !g.pos.is_empty()) && turns.any(near)
    }

    /// The lamps with the model's frame at `offset` in the chassis'.
    pub fn placed(&self, offset: Vec3) -> CarLamps {
        let mut out = self.clone();
        for p in (out.lamps.iter_mut().map(|l| &mut l.at))
            .chain(out.faces.iter_mut().flat_map(|g| &mut g.pos))
        {
            *p += offset;
        }
        out
    }
}

/// The lamps of the car the run draws for `kind`.
pub fn of_kind(kind: crate::cars::CarKind) -> &'static CarLamps {
    let given = crate::models::in_use().and_then(|r| r.car(kind));
    &given
        .unwrap_or_else(|| crate::models::own_car(kind))
        .lamps_lit
}

/// A node's glass in the three materials, piece by piece, in the model's frame.
fn pieces(n: &Node, materials: &[Material], out: &mut Vec<Pane>) {
    for material in ["lamp", "red", "amber"] {
        let Some(m) = materials.iter().position(|m| m.name == material) else {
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
        out.extend(glows.into_values().map(|glow| {
            let (lo, hi) = glow.bounds();
            let mid = (lo + hi) / 2.0;
            Pane {
                material,
                at: mid.with_x(if mid.x > 0.0 { hi.x } else { lo.x }),
                size: (hi - lo).y * (hi - lo).z,
                glow,
            }
        }));
    }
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
    /// The switches the run starts with (`--lights`); `None`: off.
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
            // (Before the engine takes the new shaders over, as `engine_fixes` does.)
            app.add_systems(
                PostUpdate,
                patch_light_shader.before(bevy::asset::AssetEventSystems),
            );
        }
    }
}

/// The lamps as the run starts them.
fn start_lamps(mut start: ResMut<Start>, mut sim: ResMut<SimRes>) {
    let (switches, signal) = (start.0.take(), start.1.take());
    for car in &mut sim.0.cars {
        if let Some(s) = switches {
            (car.lamps.on, car.lamps.high) = (s.on, s.high);
        }
        if let Some(side) = signal {
            car.lamps.push(side);
        }
    }
}

fn work_the_stalk(time: Res<Time>, mut sim: ResMut<SimRes>) {
    if sim.0.still {
        return;
    }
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

/// The function by which the engine's light shader is known (the fog's shader has the next line
/// too, not the function).
const SPOT: &str = "fn spot_light(";
/// Where it takes a spot light's cone, and what stands there with the headlamps' beams in it.
const CONE: &str = "let spot_attenuation = attenuation * attenuation;";
const CONE_AND_BEAM: &str = "var spot_attenuation = attenuation * attenuation;
    if (*light).light_custom_data.z > 9000.0 {
        let widest = degrees(acos(-(*light).light_custom_data.w / (*light).light_custom_data.z));
        spot_attenuation *=
            beam_share(beam_of(widest), spot_dir, -normalize(light_to_frag));
    }";

/// The headlamps' beams of all the cars, each once.
fn tables() -> Vec<&'static Table> {
    let mut out: Vec<&Table> = Vec::new();
    for kind in crate::cars::CarKind::all() {
        let says = of_kind(kind).lamps.iter().map(|l| &l.says);
        for h in says.flat_map(|s| [s.low, s.high]).flatten() {
            if !out.contains(&h.table) {
                out.push(h.table);
            }
        }
    }
    out
}

/// By how much the cone of one beam is wider than that of the one before it in `tables` [deg]:
/// by its cone the shader knows a light's beam. (The beams are dark from `WIDEST` on, so
/// nothing is seen of it.)
const STEP: f32 = 0.25;

/// The half angle of the cone of the light with this beam [rad].
fn widest(table: &Table, all: &[&Table]) -> f32 {
    let i = all.iter().position(|t| *t == table).unwrap_or(0);
    (WIDEST + (i as f32 + 1.0) * STEP).to_radians()
}

/// The beams' tables as the shader reads them (`lamp_beam.wesl`), and which one a cone means.
/// `kept` is how they are declared (`tables_kept`).
fn tables_text(all: &[&Table], kept: &str) -> String {
    let (mut places, mut figures) = (Vec::new(), Vec::new());
    for t in all {
        let (columns, rows) = (t.across.len(), t.up.len());
        places.push(format!("vec3<i32>({}, {columns}, {rows})", figures.len()));
        let own = t.across.iter().chain(&t.up).chain(&t.shares);
        figures.extend(own.map(|x| format!("{x:?}")));
    }
    format!(
        "
{kept} BEAM_PLACES: array<vec3<i32>, {}> = array<vec3<i32>, {0}>({});
{kept} BEAM_FIGURES: array<f32, {}> = array<f32, {2}>({});

fn beam_of(widest: f32) -> i32 {{
    return clamp(i32(round((widest - {WIDEST:?}) / {STEP:?})) - 1, 0, {});
}}
",
        places.len(),
        places.join(", "),
        figures.len(),
        figures.join(", "),
        places.len() - 1,
    )
}

/// How the shader declares the beams' tables. For Vulkan the shader's translator (naga 30.0.2,
/// `spill_to_internal_variable`) copies a whole constant array into a variable at each place that
/// looks a figure up by a number known only as it runs. With the beams' thousands of figures
/// NVIDIA's compiler (580.196.07) was not done with that after 45 s, and as the engine
/// has one thread for this on a processor of four cores, nothing was drawn at all. A private
/// variable is read where it stands. Metal is the other way round: there a private variable is
/// filled anew for each pixel, and a constant is read where it stands. The others (DX12, OpenGL)
/// keep the constants they had: not measured.
fn tables_kept(on: Backends) -> &'static str {
    if on == Backends::VULKAN {
        "var<private>"
    } else {
        "const"
    }
}

/// Adds the headlamps' beams to the engine's spot lights: the engine's own light pictures
/// for this need a feature the Mac's graphics lack. A spot whose inner and outer angles are
/// equal (its scale then is the engine's largest, 10,000) gets the beam; the others stay as
/// they are.
fn patch_light_shader(
    shaders: Option<ResMut<Assets<Shader>>>,
    adapter: Option<Res<RenderAdapterInfo>>,
    mut frames: Local<u32>,
) {
    use bevy::shader::Source;
    // (The engine's shaders are there within the first frames.)
    const LAST: u32 = 600;
    let (Some(mut shaders), true) = (shaders, *frames < LAST) else {
        return;
    };
    *frames += 1;
    let found = shaders.iter().find_map(|(id, s)| match &s.source {
        Source::Wesl(t) | Source::Wgsl(t) if t.contains(SPOT) && t.contains(CONE) => {
            Some((id, t.to_string()))
        }
        _ => None,
    });
    let Some((id, text)) = found else {
        if *frames == LAST {
            error!("the headlamps' beams have no shape: the engine's light shader has changed");
        }
        return;
    };
    *frames = LAST;
    let on = adapter.map_or(Backends::empty(), |a| a.backend.into());
    let text = text.replace(CONE, CONE_AND_BEAM)
        + include_str!("lamp_beam.wesl")
        + &tables_text(&tables(), tables_kept(on));
    if let Some(mut s) = shaders.get_mut(id) {
        s.source = match s.source {
            Source::Wesl(_) => Source::Wesl(text.into()),
            _ => Source::Wgsl(text.into()),
        };
    };
}

/// When a lamp's light is on.
#[derive(Clone, Copy, PartialEq, Debug)]
enum When {
    Low,
    High,
    Tail,
    Stop,
    Turn(Side),
}

/// A light of car `car`, `cd` strong.
#[derive(Component)]
struct LampLight {
    car: usize,
    when: When,
    cd: f32,
    colour: LinearRgba,
    shadows: bool,
    /// The side whose turn signal the same bulb is (`CarLamps::of`): as a stop lamp it waits while it signals, and is the
    /// tail lamp between two flashes.
    signals: Option<Side>,
}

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
    let tables = tables();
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
        let all = lamps.lamps.iter();
        for (l, when, colour, c) in all.flat_map(|l| lights(l, &tables)) {
            // (Its axis dips and turns outwards from where the lamp points.)
            let ((sin, cos), side) = (c.splay.sin_cos(), l.at.z.signum());
            let to = (l.to * cos + Vec3::Z * side * sin) * c.dip.cos() - Vec3::Y * c.dip.sin();
            commands.spawn((
                ChildOf(root),
                LampLight {
                    car,
                    when,
                    cd: c.cd,
                    colour,
                    shadows: c.shadows,
                    signals: (matches!(when, When::Stop | When::Tail) && lamps.red_turns(l))
                        .then_some(side_of(l)),
                },
                SpotLight {
                    color: colour.into(),
                    intensity: c.cd * LUMENS,
                    range: c.reach,
                    // (The glass's size, an estimate: it softens the glints, nothing else.)
                    radius: if l.at.x > 0.0 { 0.08 } else { 0.3 },
                    inner_angle: c.angles[0],
                    outer_angle: c.angles[1],
                    ..default()
                },
                // (just off the glass, so the body does not shade it)
                Transform::from_translation(l.at + l.to * 0.06).looking_to(to, Vec3::Y),
                Visibility::Hidden,
            ));
        }
    }
}

/// The engine's measure of a light [lm] for one candela.
const LUMENS: f32 = 4.0 * std::f32::consts::PI;

/// The side of the car a lamp is on.
fn side_of(l: &Lamp) -> Side {
    if l.at.z < 0.0 {
        Side::Left
    } else {
        Side::Right
    }
}

/// The lights of a lamp: when each is on, its colour and its cone.
fn lights<'a>(l: &'a Lamp, all: &[&Table]) -> Vec<(&'a Lamp, When, LinearRgba, Cone)> {
    let mut out = Vec::new();
    let [low, high] = lamps().reach;
    let mut head = |h: &Head, when, reach| {
        let cone = Cone {
            cd: h.table.peak * h.strength,
            reach,
            angles: [widest(h.table, all); 2],
            dip: 0.0,
            splay: 0.0,
            shadows: true,
        };
        out.push((l, when, h.colour, cone));
    };
    if let Some(h) = &l.says.low {
        head(h, When::Low, low);
    }
    if let Some(h) = &l.says.high {
        head(h, When::High, high);
    }
    let side = side_of(l);
    for (beam, when) in [
        (&l.says.tail, When::Tail),
        (&l.says.stop, When::Stop),
        (&l.says.turn, When::Turn(side)),
    ] {
        let Some(b) = beam else { continue };
        out.extend(b.cones.iter().map(|c| (l, when, b.colour, *c)));
    }
    out
}

fn show(on: bool) -> Visibility {
    if on {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// The clutch slips when the engine is so far from the gearbox [rpm]: it wanders as out of gear.
const SLIPS_RPM: f64 = 30.0;

/// The lamps as switched and as the brake pedal is (in the replay the recorded pedal, the
/// switches as they are), with shadows where the preset has them.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn set_lamps(
    sim: Res<SimRes>,
    dusk: Res<Dusk>,
    rewind: Res<crate::replay::Rewind>,
    view: Res<ViewSettings>,
    mut fed: Local<Vec<Option<(CarKind, Filament)>>>,
    mut last: Local<f64>,
    mut lights: Query<(&LampLight, &mut SpotLight, &mut Visibility)>,
    mut faces: Query<
        (&Face, &MeshMaterial3d<StandardMaterial>, &mut Visibility),
        Without<LampLight>,
    >,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let figures = lamps();
    let night = dusk.night();
    // (On `low` nothing is lit by day, `world::flat_light`.)
    let lit = night > 0.0 || crate::sky::enabled();
    let shadows = crate::quality::current().shadow().is_some();
    let braking = |i: usize| match rewind.shown_of(i) {
        Some(v) => v.ch[crate::rewind::ch::BRK] >= figures.brake,
        None => sim.0.cars[i].controls.brake as f32 >= figures.brake,
    };
    // Each car's lamps as its engine feeds them. (A car that is new here has them as its engine
    // turns now.)
    fed.resize(sim.0.cars.len(), None);
    // They follow the time that is shown: they stand still in a pause and go as fast as a replay.
    let shown = match rewind.shown_of(crate::replay::RECORDED_CAR) {
        Some(_) => rewind.head.t,
        None => sim.0.ticks as f64 * crate::sim::DT,
    };
    let dt = (shown - std::mem::replace(&mut *last, shown)) as f32;
    let mut feed = Vec::new();
    for (i, (car, was)) in sim.0.cars.iter().zip(fed.iter_mut()).enumerate() {
        let Some(supply) = of_kind(car.kind).supply else {
            *was = None;
            feed.push([Fed::STEADY; 3]);
            continue;
        };
        // (The record has no clutch: replayed, only neutral is out of gear.)
        let (rpm, open, free) = match rewind.shown_of(i) {
            Some(v) => {
                use crate::rewind::ch::{GEAR, RPM, THR_ACTUAL};
                (v.ch[RPM], v.ch[THR_ACTUAL], v.ch[GEAR] == 0.0)
            }
            None => {
                let t = car.car.telemetry();
                let free = t.gear == 0 || t.clutch_slip.abs() > SLIPS_RPM;
                (t.rpm as f32, t.throttle_actual as f32, free)
            }
        };
        let engine = Turning::of(&car.car.params().engine, rpm, open, free);
        let now = match *was {
            Some((kind, f)) if kind == car.kind => f.after(&supply, &engine, dt),
            _ => Filament::settled(&supply, &engine, i as u32),
        };
        *was = Some((car.kind, now));
        feed.push([Bulb::Head, Bulb::Flash, Bulb::Tail].map(|b| now.light(&supply, b)));
    }
    for (l, mut light, mut seen) in &mut lights {
        let car = &sim.0.cars[l.car];
        let (s, stop) = (&car.lamps, braking(l.car));
        let signals = l.signals.filter(|side| s.to(*side));
        let on = match l.when {
            When::Low => s.on && !s.high,
            When::High => s.on && s.high,
            When::Tail => match signals {
                Some(side) => s.on && !s.flash(side, of_kind(car.kind).flash),
                None => s.on && !stop,
            },
            When::Stop => stop && signals.is_none(),
            When::Turn(side) => s.flash(side, of_kind(car.kind).flash),
        };
        // (Lit where the car itself is not drawn too: a note's view, `--shots` look.)
        seen.set_if_neq(match on && lit {
            true => Visibility::Visible,
            false => Visibility::Hidden,
        });
        let eye = if l.when == When::High {
            figures.eye
        } else {
            1.0
        };
        let bulb = match l.when {
            When::Low | When::High => Bulb::Head,
            When::Stop | When::Turn(_) => Bulb::Flash,
            When::Tail => Bulb::Tail,
        };
        let feed = &feed[l.car][bulb as usize];
        let strong = l.cd * LUMENS * eye.powf(night) * feed.light;
        let shaded = shadows && l.shadows;
        let colour = feed.tinted(l.colour).into();
        if (light.intensity, light.shadow_maps_enabled, light.color) != (strong, shaded, colour) {
            (light.intensity, light.shadow_maps_enabled, light.color) = (strong, shaded, colour);
        }
    }
    let body = view.body_mode != BodyMode::FrameOnly;
    let share = (-dusk.meter_opens()).exp2();
    for (f, m, mut seen) in &mut faces {
        let s = &sim.0.cars[f.car].lamps;
        let flash = |side| s.flash(side, of_kind(sim.0.cars[f.car].kind).flash);
        // (A red lamp that signals flashes as bright as it stops, and is a tail lamp between.)
        let signals = [Side::Left, Side::Right]
            .into_iter()
            .enumerate()
            .find(|(k, side)| f.kind == RED_TURN + k && s.to(*side));
        let bright = signals.map_or(braking(f.car), |(_, side)| flash(side));
        let glow = match f.kind {
            HEAD => s.on.then_some(figures.glow.head),
            MAIN => (s.on && s.high).then_some(figures.glow.head),
            RED | RED_TURN.. if bright => Some(figures.glow.stop),
            RED | RED_TURN.. => s.on.then_some(figures.glow.tail),
            AMBER => flash(Side::Left).then_some(figures.glow.turn),
            _ => flash(Side::Right).then_some(figures.glow.turn),
        };
        seen.set_if_neq(show(body && glow.is_some()));
        let Some(glow) = glow else { continue };
        let bulb = match f.kind {
            HEAD | MAIN => Bulb::Head,
            RED | RED_TURN.. if !bright => Bulb::Tail,
            _ => Bulb::Flash,
        };
        let feed = &feed[f.car][bulb as usize];
        let c = Color::LinearRgba(LinearRgba {
            alpha: 1.0,
            ..feed.tinted(glow) * share * feed.light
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
    fn the_key_goes_round() {
        let mut s = Switches::default();
        for want in ["low", "high", "off"] {
            s.step();
            assert_eq!(s, Switches::parse(want).unwrap(), "{want}");
            assert_eq!(s.name(), want);
        }
        assert_eq!(Switches::parse("on"), None);
    }

    #[test]
    fn the_stalk_flashes_and_comes_back_after_the_bend() {
        let f = Flash { hz: 1.5, lit: 0.5 };
        let mut s = Switches::default();
        s.push(Side::Left);
        assert!(s.flash(Side::Left, f) && !s.flash(Side::Right, f));
        assert_eq!(s.signalling(), Some("left"));
        // Half a flash later it is dark, a whole one later lit.
        s.tick(0.5 / f.hz + 0.01, 0.0);
        assert!(!s.flash(Side::Left, f));
        s.tick(0.5 / f.hz, 0.0);
        assert!(s.flash(Side::Left, f));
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
        assert!(s.flash(Side::Right, f) && !s.flash(Side::Left, f));
        s.push(Side::Right);
        assert!(s.signal.is_none());
    }

    /// A car's file of the game's, as read.
    fn file(kind: crate::cars::CarKind) -> ModelFile {
        let contract = crate::model_contract::driven(kind);
        crate::models::read("test", crate::model_files::car(kind), &contract).unwrap()
    }

    /// Every car's own file says how its lamps shine, each lamp stands at its glass, and it has
    /// two headlamps, red lamps at the tail, and amber ones front and rear on both sides, or red ones at the rear.
    #[test]
    fn every_car_has_its_lamps() {
        for kind in crate::cars::CarKind::ALL {
            let f = file(kind);
            for (name, _) in LIGHTS {
                let node = f.nodes.iter().find(|n| n.name == name);
                assert!(node.is_some(), "{kind:?} has no {name}");
            }
            let l = of_kind(kind);
            let count = |has: fn(&Says) -> bool| l.lamps.iter().filter(|l| has(&l.says)).count();
            assert_eq!(count(|s| s.low.is_some()), 2, "{kind:?}");
            assert!(count(|s| s.high.is_some()) >= 2, "{kind:?}");
            assert_eq!(count(|s| s.tail.is_some() && s.stop.is_some()), 2);
            assert_eq!(count(|s| s.turn.is_some()), 4, "{kind:?}");
            for h in l.lamps.iter().filter(|l| l.says.low.is_some()) {
                // (Il Soffione's stand lowest, 0.37 m: his lids are drawn shut and he lights the driving lamps in the nose.)
                let at = h.at;
                assert!(
                    at.x > 1.0 && (0.35..1.0).contains(&at.y) && at.z.abs() > 0.3,
                    "{kind:?}: {at}"
                );
            }
            let red = l.faces[RED].pos.is_empty();
            assert!(
                !l.faces[HEAD].pos.is_empty() && red == !l.faces[RED_TURN].pos.is_empty(),
                "{kind:?}"
            );
            assert_eq!(red, kind == CarKind::Gipippa, "{kind:?}");
            for (k, side) in [-1.0, 1.0].into_iter().enumerate() {
                let mut g = l.faces[AMBER + k].clone();
                g.join(l.faces[RED_TURN + k].clone());
                assert!(g.pos.iter().all(|p| p.z * side > 0.0), "{kind:?}");
                let (lo, hi) = g.bounds();
                assert!(lo.x < -1.0 && hi.x > 1.0, "{kind:?}: {lo} {hi}");
            }
        }
    }

    /// A file without places for its lamps has them at its glass, as the game has them; a place
    /// away from any glass, and a wrong figure, are refused with the node's name.
    #[test]
    fn a_car_that_says_nothing_has_the_games_lamps() {
        use serde_json::json;
        let kind = crate::cars::CarKind::Camoscio;
        let body = |n: &Node| n.name == "body";
        let at = |l: &CarLamps| l.lamps.iter().map(|l| l.at).collect::<Vec<_>>();
        let own = of_kind(kind);
        let mut f = file(kind);
        f.nodes.retain(|n| light(&n.name).is_none());
        let bare = CarLamps::of(&f, body).unwrap();
        assert_eq!(bare.lamps.len(), own.lamps.len());
        for (a, b) in at(&bare).iter().zip(at(own)) {
            assert!((*a - b).yz().length() < 0.02, "{a} {b}");
        }
        let game = says("light_head", 0, None).unwrap();
        assert!(bare.lamps[0].says == game && bare.flash == own.flash);
        assert_eq!(bare.faces[HEAD].pos.len(), own.faces[HEAD].pos.len());
        let mut with = |y: f32, extras| {
            f.nodes.push(Node {
                name: "light_head".into(),
                at: Transform::from_translation(own.lamps[0].at.with_y(y)),
                parent: None,
                mesh: Default::default(),
                extras: Some(extras),
            });
            let made = CarLamps::of(&f, body);
            f.nodes.pop();
            made.err().unwrap_or_default().concat()
        };
        let y = own.lamps[0].at.y;
        assert_eq!(with(y, json!({})), "");
        for (y, extras, what) in [
            (y + 0.5, json!({}), "no glass"),
            (y, json!({ "m7_low": { "strength": 0 } }), "m7_low.strength"),
            (y, json!({ "m7_low": { "beam": "x" } }), "\"x\""),
            (y, json!({ "m7_supply": { "starts": 1100 } }), "m7_supply"),
            (
                y,
                json!({ "m7_supply": { "start": 1100 } }),
                "m7_supply.start",
            ),
        ] {
            let e = with(y, extras);
            assert!(e.contains("light_head") && e.contains(what), "{e}");
        }
    }

    /// How much larger the engine's beat is shown: left out, as calculated; a wrong figure is refused
    /// with its name.
    #[test]
    fn a_wrong_look_is_refused() {
        let f = file(crate::cars::CarKind::Piera);
        let head = f.nodes.iter().find(|n| n.name == "light_head").unwrap();
        let mut extras = head.extras.clone().unwrap();
        let mut with = |look: Option<serde_json::Value>| {
            let crank = extras["m7_supply"]["crank"].as_object_mut().unwrap();
            crank.remove("look");
            crank.extend(look.map(|v| ("look".to_string(), v)));
            says("light_head", 0, Some(&extras))
        };
        let look = |s: Says| s.supply.unwrap().crank.unwrap().look;
        assert_eq!(look(with(None).unwrap()), 1.0);
        assert_eq!(look(with(Some(20.into())).unwrap()), 20.0);
        for wrong in [0.5.into(), 21.into(), "ten".into()] {
            let e = with(Some(wrong)).err().expect("refused").to_string();
            assert!(e.contains("m7_supply.crank.look"), "{e}");
        }
    }

    /// What is lit on a car at a height of the sun: when its lit lights are on, each lamp's
    /// once, and its lit faces by kind.
    fn lit(sun_deg: f32, switches: Switches, brake: f64) -> (Vec<When>, Vec<usize>) {
        use bevy::ecs::system::RunSystemOnce;
        let mut sim = crate::sim::Sim::new();
        sim.cars[0].lamps = switches;
        sim.cars[0].controls.brake = brake;
        let on_car = crate::models::own_car(sim.cars[0].kind).lamps_lit.clone();
        let mut w = World::new();
        w.insert_resource(SimRes(sim));
        w.insert_resource(Dusk { sun_deg });
        w.init_resource::<crate::replay::Rewind>();
        w.init_resource::<ViewSettings>();
        w.init_resource::<Assets<Mesh>>();
        w.init_resource::<Assets<StandardMaterial>>();
        w.spawn((SimCarOf(0), on_car));
        w.run_system_once(fit_lamps).unwrap();
        w.run_system_once(set_lamps).unwrap();
        let on = |v: &Visibility| *v != Visibility::Hidden;
        let mut q = w.query::<(&LampLight, &Visibility)>();
        let mut lights: Vec<_> = (q.iter(&w).filter(|(_, v)| on(v)))
            .map(|(l, _)| l.when)
            .collect();
        lights.sort_by_key(|w| format!("{w:?}"));
        let mut q = w.query::<(&Face, &Visibility)>();
        let mut faces: Vec<_> = (q.iter(&w).filter(|(_, v)| on(v)))
            .map(|(f, _)| f.kind)
            .collect();
        faces.sort_unstable();
        (lights, faces)
    }

    /// Each of la Piera's lights burns as its own bulb is fed; la Scheggia, who says nothing of
    /// it, has her lamps as they are.
    #[test]
    fn the_lights_burn_as_they_are_fed() {
        use bevy::ecs::system::RunSystemOnce;
        for kind in [CarKind::Piera, CarKind::Scheggia] {
            let mut sim = crate::sim::Sim::new();
            sim.set_car(0, kind);
            sim.cars[0].lamps = Switches::parse("low").unwrap();
            let car = &sim.cars[0].car;
            let rpm = car.telemetry().rpm as f32;
            let open = car.telemetry().throttle_actual as f32;
            let params = car.params().engine.clone();
            let engine = Turning::of(&params, rpm, open, true);
            let supply = of_kind(kind).supply;
            assert_eq!(supply.is_some(), kind == CarKind::Piera);
            let fed = |b| match supply {
                Some(s) => Filament::settled(&s, &engine, 0).light(&s, b),
                None => Fed::STEADY,
            };
            assert_eq!(fed(Bulb::Head) != fed(Bulb::Tail), supply.is_some());
            let on_car = crate::models::own_car(kind).lamps_lit.clone();
            let mut w = World::new();
            w.insert_resource(SimRes(sim));
            w.insert_resource(Dusk { sun_deg: -60.0 });
            w.init_resource::<crate::replay::Rewind>();
            w.init_resource::<ViewSettings>();
            w.init_resource::<Assets<Mesh>>();
            w.init_resource::<Assets<StandardMaterial>>();
            w.spawn((SimCarOf(0), on_car));
            w.run_system_once(fit_lamps).unwrap();
            w.run_system_once(set_lamps).unwrap();
            let mut seen = 0;
            for (l, light) in w.query::<(&LampLight, &SpotLight)>().iter(&w) {
                let fed = match l.when {
                    When::Low => fed(Bulb::Head),
                    When::Tail => fed(Bulb::Tail),
                    When::Stop | When::Turn(_) => fed(Bulb::Flash),
                    When::High => continue,
                };
                assert_eq!(light.intensity, l.cd * LUMENS * fed.light, "{:?}", l.when);
                assert_eq!(light.color, fed.tinted(l.colour).into(), "{:?}", l.when);
                seen += 1;
            }
            assert!(seen >= 8, "{seen}");
        }
    }

    /// At dusk and at night alike: nothing is lit unless it is switched on, and the stop lamps
    /// follow the pedal alone.
    #[test]
    fn the_lamps_are_lit_as_switched_and_braked() {
        let foot = lamps().brake as f64;
        let at = |name: &str| Switches::parse(name).unwrap();
        let kind = crate::sim::Sim::new().cars[0].kind;
        let own = &of_kind(kind).lamps;
        let high = own.iter().filter(|l| l.says.high.is_some()).count();
        for sun in [-60.0, -8.0] {
            // Dark, also with a foot that only rests on the pedal.
            for foot in [0.0, foot * 0.99] {
                assert_eq!(lit(sun, at("off"), foot), (vec![], vec![]), "{sun} {foot}");
            }
            let braked = lit(sun, at("off"), 0.5);
            assert_eq!(braked, (vec![When::Stop; 2], vec![RED]), "{sun}");
            for (name, beam, n) in [("low", When::Low, 2), ("high", When::High, high)] {
                for (foot, red) in [(0.0, When::Tail), (0.5, When::Stop)] {
                    let (lights, faces) = lit(sun, at(name), foot);
                    assert_eq!(
                        lights,
                        [vec![beam; n], vec![red; 2]].concat(),
                        "{sun} {name}"
                    );
                    assert_eq!(faces, [HEAD, RED], "{sun} {name}");
                }
            }
            for (side, k) in [(Side::Left, AMBER), (Side::Right, AMBER + 1)] {
                let mut s = at("off");
                s.push(side);
                let signal = lit(sun, s, 0.0);
                assert_eq!(
                    signal,
                    (vec![When::Turn(side); 2], vec![k]),
                    "{sun} {side:?}"
                );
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

    /// Each headlamp points ahead and each lamp of the tail back, on both sides alike.
    #[test]
    fn the_lamps_point_where_their_places_do() {
        for kind in crate::cars::CarKind::ALL {
            for l in &of_kind(kind).lamps {
                let ahead = Vec3::X * l.at.x.signum();
                assert!(l.to.distance(ahead) < 1e-3, "{kind:?}: {} {}", l.at, l.to);
            }
        }
    }

    /// The engine's own light shader, of the version the game is built with, has the lines the
    /// beams go into, once each. (Read from cargo's copy of the engine's source.)
    #[test]
    fn the_engine_s_light_shader_takes_the_beams() {
        let text =
            crate::engine_fixes::tests::engine_file("bevy_pbr", "src/render/pbr_lighting.wesl");
        for line in [SPOT, CONE] {
            assert_eq!(text.matches(line).count(), 1, "{line}");
        }
    }

    /// The headlamps' beams go into the engine's light shader once, with their figures.
    #[test]
    fn the_beams_are_put_into_the_light_shader() {
        use bevy::ecs::system::RunSystemOnce;
        let mut shaders = Assets::<Shader>::default();
        let fog = format!("fn fog() {{\n    {CONE}\n}}\n");
        let other = shaders.add(Shader::from_wgsl(fog.clone(), "fog.wgsl"));
        let light = format!("{SPOT}) {{\n    {CONE}\n}}\n");
        let light = shaders.add(Shader::from_wgsl(light, "light.wgsl"));
        let mut w = World::new();
        w.insert_resource(shaders);
        w.run_system_once(patch_light_shader).unwrap();
        let text = |h: &Handle<Shader>| {
            let all = w.resource::<Assets<Shader>>();
            all.get(h).unwrap().source.as_str().to_string()
        };
        assert_eq!(text(&other), fog);
        let light = text(&light);
        assert!(!light.contains(CONE) && light.contains(CONE_AND_BEAM));
        assert!(light.contains("fn beam_share("));
        // Every car's beams are there, and a light's cone says which: no two the same.
        let all = tables();
        assert!(all.len() >= 2 && light.contains(&tables_text(&all, "const")));
        let cones: Vec<_> = all.iter().map(|t| widest(t, &all).to_degrees()).collect();
        for (i, c) in cones.iter().enumerate() {
            let read = ((c - WIDEST) / STEP).round() as usize;
            assert!(read == i + 1 && *c < 80.0, "{c}");
        }
    }

    /// On Vulkan the tables are variables, read where they stand, and constants elsewhere.
    #[test]
    fn vulkan_reads_the_tables_in_place() {
        for (on, kept, other) in [
            (Backends::VULKAN, "var<private>", "const"),
            (Backends::METAL, "const", "var<private>"),
            (Backends::DX12, "const", "var<private>"),
            (Backends::empty(), "const", "var<private>"),
        ] {
            let text = tables_text(&tables(), tables_kept(on));
            for name in ["BEAM_PLACES", "BEAM_FIGURES"] {
                assert_eq!(text.matches(&format!("\n{kept} {name}: ")).count(), 1);
            }
            assert!(!text.contains(other), "{on:?}");
        }
    }

    /// What the graphics card makes of the beams is what their tables say: the shader's own
    /// lines, run there for a lamp that points north and a little down, at each table's own
    /// angles, between them and beyond them. (Needs a graphics card: run by name, `--ignored`.)
    #[test]
    #[ignore = "needs a graphics card"]
    fn a_lamp_gives_what_its_table_says() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::render::render_resource::*;
        let all = tables();
        let axis = Vec3::new(0.0, -0.02, -1.0).normalize();
        let right = axis.cross(Vec3::Y).normalize();
        let up = right.cross(axis);
        let mut asked = Vec::new();
        for (k, t) in all.iter().enumerate() {
            let own = (t.across.iter().step_by(3)).flat_map(|h| t.up.iter().map(|v| (*h, *v)));
            let more = [
                (0.3, -0.7),
                (-3.3, -1.9),
                (7.7, 0.4),
                (-20.0, -12.0),
                (3.0, 11.0),
            ];
            asked.extend(own.chain(more).map(|(h, v)| (k, h, v)));
        }
        let mut data: Vec<f32> = axis.extend(0.0).to_array().to_vec();
        for (k, h, v) in &asked {
            let ((sh, ch), (sv, cv)) = (h.to_radians().sin_cos(), v.to_radians().sin_cos());
            let d = (right * sh + axis * ch) * cv + up * sv;
            data.extend(d.extend(widest(all[*k], &all).to_degrees()).to_array());
        }
        let bytes: Vec<u8> = data.iter().flat_map(|x| x.to_le_bytes()).collect();
        let made = bevy::tasks::block_on(bevy::render::renderer::initialize_renderer(
            bevy::render::settings::Backends::all(),
            None,
            &Default::default(),
        ));
        // (The game's own patch goes by the card it runs on.)
        let kept = tables_kept(made.2.backend.into());
        let mut shaders = Assets::<Shader>::default();
        let light = format!("{SPOT}) {{\n    {CONE}\n}}\n");
        let light = shaders.add(Shader::from_wgsl(light, "light.wgsl"));
        let mut w = World::new();
        w.insert_resource(shaders);
        w.insert_resource(made.2.clone());
        w.run_system_once(patch_light_shader).unwrap();
        let patched = w.resource::<Assets<Shader>>().get(&light).unwrap();
        assert!(patched.source.as_str().contains(&tables_text(&all, kept)));
        let text = format!(
            "@group(0) @binding(0) var<storage, read_write> data: array<vec4<f32>>;
            @compute @workgroup_size(1)
            fn main(@builtin(global_invocation_id) id: vec3<u32>) {{
                let d = data[id.x + 1u];
                data[id.x + 1u].x = beam_share(beam_of(d.w), data[0].xyz, d.xyz);
            }}
            {}{}",
            include_str!("lamp_beam.wesl"),
            tables_text(&all, kept)
        );
        let (device, queue) = (&made.0, &made.1);
        let buffer = |usage, bytes: &[u8]| {
            device.create_buffer_with_data(&BufferInitDescriptor {
                label: None,
                contents: bytes,
                usage,
            })
        };
        let store = buffer(BufferUsages::STORAGE | BufferUsages::COPY_SRC, &bytes);
        let back = buffer(
            BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            &vec![0; bytes.len()],
        );
        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: None,
            source: ShaderSource::Wgsl(text.into()),
        });
        let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let layout: BindGroupLayout = pipeline.get_bind_group_layout(0).into();
        let group = device.create_bind_group(
            None,
            &layout,
            &[BindGroupEntry {
                binding: 0,
                resource: store.as_entire_binding(),
            }],
        );
        let mut orders = device.create_command_encoder(&Default::default());
        {
            let mut pass = orders.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(asked.len() as u32, 1, 1);
        }
        orders.copy_buffer_to_buffer(&store, 0, &back, 0, bytes.len() as u64);
        queue.submit([orders.finish()]);
        back.slice(..).map_async(MapMode::Read, |r| r.unwrap());
        device.poll(PollType::wait_indefinitely()).unwrap();
        let got = back.slice(..).get_mapped_range().unwrap().to_vec();
        for (i, (k, h, v)) in asked.iter().enumerate() {
            let at = (i + 1) * 16;
            let share = f32::from_le_bytes(got[at..at + 4].try_into().unwrap());
            let off = (h.to_radians().cos() * v.to_radians().cos())
                .acos()
                .to_degrees();
            let x = ((off - 40.0) / 10.0).clamp(0.0, 1.0);
            let want = all[*k].cd(*h, *v) * (1.0 - x * x * (3.0 - 2.0 * x));
            let cd = share * all[*k].peak;
            assert!(
                (cd - want).abs() <= 0.01 * want + 0.1,
                "beam {k}, {h} {v}: {cd}, {want}"
            );
        }
    }

    /// Red lamps at the tail alone (la Gipippa's): the brake lights both; with a signal on, its side flashes red instead,
    /// a tail lamp between two flashes, and the other stays as the brake has it.
    #[test]
    fn a_red_lamp_signals_too() {
        use bevy::ecs::system::RunSystemOnce;
        let kind = CarKind::Gipippa;
        let flash = of_kind(kind).flash;
        for (brake, on_for, stops, turns, tails, bright) in [
            (0.0, None, 0, 0, 2, [false, false]),
            (1.0, None, 2, 0, 0, [true, true]),
            (1.0, Some(0.0), 1, 1, 0, [true, true]),
            (1.0, Some(flash.lit + 0.1), 1, 0, 1, [false, true]),
            (0.0, Some(0.0), 0, 1, 1, [true, false]),
        ] {
            let mut sim = crate::sim::Sim::new();
            sim.set_car(0, kind);
            sim.cars[0].controls.brake = brake;
            sim.cars[0].lamps = Switches::parse("low").unwrap();
            if let Some(part) = on_for {
                sim.cars[0].lamps.push(Side::Left);
                sim.cars[0].lamps.tick(part / flash.hz, 0.0);
            }
            let mut w = World::new();
            w.insert_resource(SimRes(sim));
            let dusk = Dusk { sun_deg: -60.0 };
            w.insert_resource(Dusk { sun_deg: -60.0 });
            w.init_resource::<crate::replay::Rewind>();
            w.init_resource::<ViewSettings>();
            w.init_resource::<Assets<Mesh>>();
            w.init_resource::<Assets<StandardMaterial>>();
            w.spawn((SimCarOf(0), crate::models::own_car(kind).lamps_lit.clone()));
            w.run_system_once(fit_lamps).unwrap();
            w.run_system_once(set_lamps).unwrap();
            let lit: Vec<_> = (w
                .query::<(&LampLight, &Visibility, &SpotLight, &Transform)>()
                .iter(&w))
            .filter(|(_, v, ..)| **v != Visibility::Hidden)
            .filter(|(.., at)| at.translation.x < 0.0)
            .map(|(l, _, light, _)| (l.when, light.color.to_linear()))
            .collect();
            let count = |of: fn(&When) -> bool| lit.iter().filter(|(w, _)| of(w)).count();
            assert_eq!(count(|w| *w == When::Tail), tails, "{brake} {on_for:?}");
            assert_eq!(count(|w| *w == When::Stop), stops, "{brake} {on_for:?}");
            assert_eq!(
                count(|w| matches!(w, When::Turn(_))),
                turns,
                "{brake} {on_for:?}"
            );
            assert!(lit.iter().all(|(_, c)| c.green < 0.05), "{lit:?}");
            let (stop, tail) = (lamps().glow.stop.red, lamps().glow.tail.red);
            let mut red = [0.0; 2];
            let mats: Vec<_> = (w
                .query::<(&Face, &MeshMaterial3d<StandardMaterial>)>()
                .iter(&w))
            .filter(|(f, _)| f.kind >= RED_TURN)
            .map(|(f, m)| (f.kind - RED_TURN, m.0.clone()))
            .collect();
            assert_eq!(mats.len(), 2);
            let of = w.resource::<Assets<StandardMaterial>>();
            for (k, m) in mats {
                red[k] = of.get(&m).unwrap().base_color.to_linear().red;
            }
            let want = bright.map(|b| if b { stop } else { tail });
            let share = (-dusk.meter_opens()).exp2();
            for k in 0..2 {
                assert!(
                    (red[k] / share / want[k] - 1.0).abs() < 1e-3,
                    "{brake} {on_for:?}: {red:?} {want:?}"
                );
            }
        }
    }
}
