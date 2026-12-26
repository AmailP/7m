//! Skid marks and tyre tracks (quad strips on the ground under each tyre, capped
//! history), and tyre smoke driven by a tread-temperature model (pooled puffs that rise,
//! grow and fade).
//!
//! What a tyre leaves depends on the ground under it (`feel`): on asphalt and concrete the
//! black rubber of a sliding tyre, as before; on loose and soft ground a print whenever
//! the tyre rolls there loaded, sliding or not, its darkness and width following the
//! tyre's sinkage and width, and spread wider when the tyre slides (thrown material, no
//! rubber); on rock and ballast faint scuffs of a sliding tyre only. Look only: the
//! physics never reads them.

use crate::changes::At;
use crate::meshes::{ball, MeshBuilder};
use crate::SimRes;
use bevy::math::DVec3;
use bevy::prelude::*;

pub struct EffectsPlugin;

impl Plugin for EffectsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_effects)
            .add_systems(Update, (skid_marks, smoke).in_set(crate::Stage::View))
            .add_systems(Update, skid_light.after(crate::Stage::Hud));
    }
}

/// The rubber marks' mesh (the prints' is lit under either sky).
#[derive(Component)]
struct RubberMarks;

/// The rubber marks lit under the real sky and unlit under the painted one (`setup_effects`'
/// material), following a change of sky (`sky::enabled`: `low` draws the painted sky).
fn skid_light(
    mut last: Local<Option<bool>>,
    marks: Query<&MeshMaterial3d<StandardMaterial>, With<RubberMarks>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !crate::sky::supported() {
        return;
    }
    let real = crate::sky::enabled();
    if *last == Some(real) {
        return;
    }
    *last = Some(real);
    for m in &marks {
        if let Some(mut mat) = materials.get_mut(&m.0) {
            if mat.unlit == real {
                mat.unlit = !real;
            }
        }
    }
}

const MAX_SKID_QUADS: usize = 3000;
const SKID_Y: f64 = 0.008;
const SMOKE_POOL: usize = 160;
const SMOKE_BUCKETS: usize = 8;

/// One mark: a strip from `a` to `b` on the ground (world coordinates, f64, so they stay
/// exact wherever the render origin goes), `half` its half width [m], drawn in `colour`
/// (sRGB with opacity) as one band or, for gravel, as `lines` thin lines across it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub a: DVec3,
    pub b: DVec3,
    pub half: f64,
    pub colour: [f32; 4],
    pub lines: u8,
    /// A print on loose ground: drawn lit, as the ground is (a rubber mark is unlit under
    /// the painted sky, lit under the real sky: `setup_effects`).
    pub print: bool,
}

impl Mark {
    /// Quads drawn (the count the caps hold).
    pub fn quads(&self) -> usize {
        self.lines.max(1) as usize
    }

    /// Each quad's corners: a − side, a + side, b + side, b − side, with side across the
    /// strip on the ground (the arithmetic the rubber marks always used).
    pub fn corners(&self, mut f: impl FnMut([DVec3; 4])) {
        let d = self.b - self.a;
        let len = d.length();
        if !(len > 1e-9) {
            return;
        }
        let dir = d / len;
        let across = DVec3::new(-dir.z, 0.0, dir.x);
        if self.lines <= 1 {
            let side = across * self.half;
            f([self.a - side, self.a + side, self.b + side, self.b - side]);
            return;
        }
        // Lines: a fifth of the width each, spread evenly over it.
        let n = self.lines as f64;
        let w = self.half * 0.2;
        for k in 0..self.lines {
            let c = across * (self.half * ((2.0 * k as f64 + 1.0) / n - 1.0));
            let side = across * w;
            f([
                self.a + c - side,
                self.a + c + side,
                self.b + c + side,
                self.b + c - side,
            ]);
        }
    }
}

/// Where a car's wheels last were, to lay their next marks from.
#[derive(Clone, Copy, Default)]
struct Wheels {
    /// Each wheel's last point, and the print it last laid with the direction of that
    /// print's first step (to extend a straight print).
    last: [Option<DVec3>; 4],
    last_mark: [Option<(u64, DVec3)>; 4],
}

/// The marks on screen (the marks themselves are the world's: `changes`).
#[derive(Resource)]
struct Skids {
    /// Per car (`Sim::cars`).
    wheels: Vec<Wheels>,
    /// The rubber marks' mesh and the prints' (lit), and what each was built for: the marks
    /// (`Changes::marks_seq`) and the render origin.
    mesh: [Handle<Mesh>; 2],
    built: [Option<((u64, u64), [f64; 2])>; 2],
}

/// The mesh of the rubber marks (`prints` false) or of the prints for render origin `o`:
/// every corner at (world - origin), the same arithmetic as `origin::to_render` (the live
/// car and the replayed one).
pub(crate) fn skid_builder<'a>(
    marks: impl Iterator<Item = &'a Mark>,
    o: [f64; 2],
    prints: bool,
) -> MeshBuilder {
    let mut b = MeshBuilder::new();
    for m in marks.filter(|m| m.print == prints) {
        b.colour = m.colour;
        m.corners(|q| {
            let q = q.map(|v| crate::rewind::render(v.to_array(), o));
            let below = (q[0] + q[2]) * 0.5 - Vec3::Y;
            b.quad(q[0], q[1], q[2], q[3], Some(below));
        });
    }
    b
}

/// What a tyre leaves on one stretch of ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MarkStyle {
    pub half: f64,
    pub colour: [f32; 4],
    pub lines: u8,
    /// A print laid while rolling: straight stretches are drawn as one long strip.
    pub print: bool,
}

/// One wheel's state for its mark.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WheelMark {
    pub feel: crate::feel::Feel,
    /// 0 gripping .. 1 sliding (`WheelTelemetry::sliding`).
    pub sliding: f64,
    /// Vertical load [N].
    pub fz: f64,
    /// Sinkage into soft ground [m].
    pub sinkage: f64,
    /// The tyre's width [m].
    pub width: f64,
    pub front: bool,
}

/// The rut depth at which a print is at its darkest and widest [m] (a choice: about a
/// third of a car tyre's section height; the training area's tyres sink 2-10 cm in sand
/// and mud, `m7-app/src/training.rs` tests).
const DEEP_RUT: f64 = 0.06;

/// The mark a wheel leaves, if any. Colours are sRGB with opacity, blended over the drawn
/// ground: rubber unlit (as always; lit under the real sky, `setup_effects`), prints lit
/// like the ground; choices made by eye on
/// the training area's strips and a road scene's verges.
pub(crate) fn mark_style(w: &WheelMark) -> Option<MarkStyle> {
    use crate::feel::Feel;
    let finite = w.sliding.is_finite() && w.fz.is_finite() && w.sinkage.is_finite();
    if !finite || w.fz <= 300.0 {
        return None;
    }
    let s = w.sliding.clamp(0.0, 1.0);
    // Rubber marks: the half widths and opacity they always had.
    let rubber_half = if w.front { 0.095 } else { 0.108 };
    match w.feel {
        Feel::Rubber | Feel::Setts => (w.sliding > 0.3).then(|| MarkStyle {
            half: rubber_half,
            colour: [0.02, 0.02, 0.02, (0.25 + 0.55 * w.sliding as f32).min(0.8)],
            lines: 1,
            print: false,
        }),
        // Rock: a faint dark scuff of a sliding tyre; ballast: stone dust.
        Feel::Rock => (s > 0.5).then(|| MarkStyle {
            half: rubber_half,
            colour: [0.05, 0.05, 0.05, 0.10 * s as f32],
            lines: 1,
            print: false,
        }),
        Feel::Ballast => (s > 0.5).then(|| MarkStyle {
            half: rubber_half,
            colour: [0.72, 0.70, 0.66, 0.12 * s as f32],
            lines: 1,
            print: false,
        }),
        f => {
            // A print: the tyre's width, wider as it sinks (soil pushed aside) and as it
            // slides (spread, material thrown); darker as it sinks.
            // (In eighths: a print keeps one look over a stretch, so straight stretches
            // join into one strip.)
            let eighths = |x: f64| (x.clamp(0.0, 1.0) * 8.0).round() / 8.0;
            let deep = eighths(w.sinkage / DEEP_RUT) as f32;
            let spread = eighths((s - 0.35) / 0.65);
            let half =
                0.5 * w.width.clamp(0.1, 0.4) * (1.0 + 0.5 * deep as f64) * (1.0 + 0.8 * spread);
            // (colour, opacity of a shallow print, opacity added by a deep one); lit
            // colours, as the ground's own (`ground_look::surface_colour`).
            let (c, a0, a1): ([f32; 3], f32, f32) = match f {
                // Stones pushed aside: lines of the darker bed under the loose top.
                Feel::Gravel => ([0.30, 0.29, 0.27], 0.55, 0.2),
                // Flattened grass (darker), earth showing as it sinks.
                Feel::Grass => ([0.19, 0.38, 0.12], 0.35, 0.35),
                Feel::Earth => ([0.30, 0.23, 0.15], 0.35, 0.4),
                Feel::Clay => ([0.38, 0.24, 0.15], 0.35, 0.45),
                // Dry sand: a lighter disturbed line (the grains turned over, paler than
                // the sun-baked top).
                Feel::Sand => ([1.0, 0.95, 0.80], 0.45, 0.3),
                // Wet sand and mud: darker wet ground.
                Feel::WetSand => ([0.40, 0.33, 0.21], 0.40, 0.35),
                _ => ([0.16, 0.11, 0.07], 0.45, 0.45),
            };
            // Earth showing through flattened grass in a rut.
            let c = if f == Feel::Grass {
                let m = deep * 0.8;
                [
                    c[0] + (0.34 - c[0]) * m,
                    c[1] + (0.26 - c[1]) * m,
                    c[2] + (0.16 - c[2]) * m,
                ]
            } else {
                c
            };
            // Sliding scuffs the print: a broader, more even mark.
            let a = (a0 + a1 * deep) * (1.0 - 0.25 * spread as f32);
            Some(MarkStyle {
                half,
                colour: [c[0], c[1], c[2], a.min(0.85)],
                lines: if f == Feel::Gravel { 3 } else { 1 },
                print: true,
            })
        }
    }
}

#[derive(Component)]
struct SkidMesh;

#[derive(Component, Default)]
struct Puff {
    age: f32,
    life: f32,
    vel: Vec3,
    size0: f32,
    size1: f32,
    alive: bool,
}

#[derive(Resource)]
struct SmokeAssets {
    mats: Vec<Handle<StandardMaterial>>,
    next: usize,
    emit_acc: [f32; 4],
    /// Tread surface temperature above ambient per tyre [K].
    tread_dt: [f32; 4],
    seed: u32,
}

fn setup_effects(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let skid_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 1.0,
        // Unlit under the painted sky, as always. Under the real sky (`sky.rs`) an unlit
        // colour is not scaled by the light, only by the meter: at dusk, the meter opened
        // up ten stops or more, black rubber came out lighter than the asphalt it lies
        // on. There the marks are drawn lit, as the prints and the ground are: their sRGB
        // colours (`mark_style`, chosen by eye for the unlit look) become the deposit's
        // albedo, rubber about 0.0015 linear, stone dust about 0.48 (assumed to suit lit
        // as well; checked in pictures at noon, 16:00 and dusk on the parking lot).
        unlit: !crate::sky::enabled(),
        // (Lit: the specular of the road surface under it, `road_view`'s 0.3, an estimate;
        // Bevy's default 0.5 would give near-black rubber a sheen against a low sun.)
        reflectance: 0.3,
        depth_bias: 10.0,
        ..default()
    });
    let mesh = meshes.add(MeshBuilder::placeholder());
    commands.spawn((
        SkidMesh,
        RubberMarks,
        Mesh3d(mesh.clone()),
        MeshMaterial3d(skid_mat),
        Transform::default(),
        bevy::light::NotShadowCaster,
    ));
    // Prints are lit as the ground under them is, so their colours read as the ground's
    // palette does (a lighter line in sand stays lighter in the sun).
    let print_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 1.0,
        reflectance: 0.2,
        depth_bias: 10.0,
        ..default()
    });
    let print_mesh = meshes.add(MeshBuilder::placeholder());
    commands.spawn((
        SkidMesh,
        Mesh3d(print_mesh.clone()),
        MeshMaterial3d(print_mat),
        Transform::default(),
        bevy::light::NotShadowCaster,
    ));
    commands.insert_resource(Skids {
        wheels: Vec::new(),
        mesh: [mesh, print_mesh],
        built: [None; 2],
    });

    let mut b = MeshBuilder::new();
    ball(&mut b, Vec3::ZERO, 1.0, Vec3::ONE);
    let puff_mesh = meshes.add(b.build());
    let mats: Vec<_> = (0..SMOKE_BUCKETS)
        .map(|k| {
            let a = 0.20 * (1.0 - k as f32 / SMOKE_BUCKETS as f32).powf(1.5);
            materials.add(StandardMaterial {
                base_color: Color::srgba(0.86, 0.86, 0.88, a),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 1.0,
                ..default()
            })
        })
        .collect();
    for _ in 0..SMOKE_POOL {
        commands.spawn((
            Puff::default(),
            Mesh3d(puff_mesh.clone()),
            MeshMaterial3d(mats[0].clone()),
            Transform::from_scale(Vec3::splat(0.01)),
            Visibility::Hidden,
            bevy::light::NotShadowCaster,
            crate::origin::Rebased,
        ));
    }
    commands.insert_resource(SmokeAssets {
        mats,
        next: 0,
        emit_acc: [0.0; 4],
        tread_dt: [0.0; 4],
        seed: 7,
    });
}

fn skid_marks(
    mut sim: ResMut<SimRes>,
    streamer: Option<Res<crate::stream::Streamer>>,
    flags: Res<crate::UiFlags>,
    rewind: Res<crate::telemetry::Rewind>,
    mut skids: ResMut<Skids>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut scene: Local<u32>,
) {
    if *scene != sim.0.scene_gen {
        // Marks belong to the world they were laid in (`Changes::clear`).
        *scene = sim.0.scene_gen;
        skids.wheels.clear();
    }
    // Paused / replaying: the live car does not move, nothing new to lay down.
    if !flags.paused && !flags.frozen {
        let ground = |x: f64, z: f64, y: f64| match &streamer {
            Some(st) => st.mark_ground(x, z, y),
            None => y,
        };
        let max = crate::quality::current().skid_quads().min(MAX_SKID_QUADS);
        lay_skids(&mut sim.0, &mut skids.wheels, &ground, max);
    }
    // Rebuilt when marks were added, a replay shows others or the render origin moved.
    let (o, at) = (crate::origin::get(), At::shown(&rewind));
    let changes = &sim.0.changes;
    for (k, prints) in [false, true].into_iter().enumerate() {
        let want = Some((changes.marks_seq(prints, at), o));
        if skids.built[k] == want {
            continue;
        }
        skids.built[k] = want;
        if let Some(mut m) = meshes.get_mut(&skids.mesh[k]) {
            *m = skid_builder(changes.marks(at), o, prints).build();
        }
    }
}

/// The longest a straight print is drawn as one strip [m].
const PRINT_RUN: f64 = 3.0;

/// `ground(x, z, y)`: the height a mark on the ground under a tyre (at height `y`) is
/// drawn at (`stream::Streamer::mark_ground`). `max`: the quads kept.
fn lay_skids(
    sim: &mut crate::sim::Sim,
    wheels: &mut Vec<Wheels>,
    ground: &dyn Fn(f64, f64, f64) -> f64,
    max: usize,
) {
    wheels.resize(sim.cars.len(), Wheels::default());
    for (i, w) in wheels.iter_mut().enumerate() {
        lay_car_skids(sim, i, w, ground, max);
    }
}

/// The marks of car `car`.
fn lay_car_skids(
    sim: &mut crate::sim::Sim,
    car: usize,
    skids: &mut Wheels,
    ground: &dyn Fn(f64, f64, f64) -> f64,
    max: usize,
) {
    let t = sim.cars[car].car.telemetry();
    let p = sim.cars[car].car.params();
    for i in 0..4 {
        let w = &t.wheels[i];
        let feel = crate::feel::at(sim, w.contact.x, w.contact.z, w.contact.y);
        let style = mark_style(&WheelMark {
            feel,
            sliding: w.sliding,
            fz: w.fz,
            sinkage: w.sinkage,
            width: if i < 2 {
                p.tyre_front.width
            } else {
                p.tyre_rear.width
            },
            front: i < 2,
        });
        // Follow the ground height under the tyre (kerbs, islands, bumps): rubber at the
        // height under the wheel's centre (as always), a print at the ground's own height
        // at the contact point (on a slope the contact is centimetres up or down it from
        // under the centre; in a rut the contact is below the ground's surface).
        // World coordinates; drawn relative to the render origin.
        let pt = if style.is_some() && w.contact.x.is_finite() && w.contact.z.is_finite() {
            let under = match style {
                Some(s) if s.print => {
                    sim.terrain
                        .height_near(w.contact.x, w.contact.z, w.contact.y)
                }
                _ => w.terrain_height,
            };
            let y = ground(w.contact.x, w.contact.z, under);
            DVec3::new(w.contact.x, y + SKID_Y, w.contact.z)
        } else {
            DVec3::new(w.contact.x, w.terrain_height + SKID_Y, w.contact.z)
        };
        let Some(style) = style.filter(|_| pt.is_finite()) else {
            skids.last[i] = None;
            skids.last_mark[i] = None;
            continue;
        };
        let Some(l) = skids.last[i] else {
            skids.last[i] = Some(pt);
            continue;
        };
        let d = pt - l;
        let len = d.length();
        if len > 3.0 {
            // Teleported.
            skids.last[i] = Some(pt);
            skids.last_mark[i] = None;
            continue;
        }
        if len <= 0.2 {
            continue;
        }
        // A print going on straight over even ground: the wheel's last strip grows.
        if style.print {
            let run = skids.last_mark[i];
            let ground_ok = |a: DVec3| {
                // The ground at a quarter, half and three quarters of the grown strip
                // within 4 mm of it.
                [0.25, 0.5, 0.75].iter().all(|&f| {
                    let m = a + (pt - a) * f;
                    let h = sim.terrain.height_near(m.x, m.z, m.y);
                    (ground(m.x, m.z, h) + SKID_Y - m.y).abs() < 0.004
                })
            };
            if let Some(m) = run.and_then(|(id, _)| sim.changes.mark(id)) {
                // Straight: the strip from its start to the new point within 1.8 degrees
                // of the run's first step (against the first step, not the last chord, so
                // a bend cannot be swallowed a little at a time; on a 10 m radius the
                // strip then stays within about 1 cm of the wheel's path).
                let first = run.map(|(_, d)| d).unwrap_or(DVec3::ZERO);
                let new = pt - m.a;
                let same =
                    m.colour == style.colour && m.half == style.half && m.lines == style.lines;
                let straight =
                    new.length() <= PRINT_RUN && first.dot(new.normalize()) > 0.9995 && m.b == l;
                if same && straight {
                    if ground_ok(m.a) {
                        sim.changes.grow(run.unwrap().0, pt);
                        skids.last[i] = Some(pt);
                        continue;
                    }
                }
            }
        }
        let id = sim.changes.lay(
            Mark {
                a: l,
                b: pt,
                half: style.half,
                colour: style.colour,
                lines: style.lines,
                print: style.print,
            },
            max,
        );
        let dir = d / len;
        skids.last_mark[i] = style.print.then_some((id, dir));
        skids.last[i] = Some(pt);
    }
}

fn smoke(
    time: Res<Time>,
    sim: Res<SimRes>,
    flags: Res<crate::UiFlags>,
    mut st: ResMut<SmokeAssets>,
    mut q: Query<(
        &mut Puff,
        &mut Transform,
        &mut Visibility,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    // Paused / replaying: no new puffs (the frozen telemetry would keep emitting) and the
    // existing ones hold still until the physics runs again.
    if flags.paused || flags.frozen {
        return;
    }
    let dt = time.delta_secs().min(0.1);
    let t = sim.0.cars[0].car.telemetry();
    let car_v = sim.0.cars[0].car.velocity();
    let car_v = Vec3::new(car_v.x as f32, 0.0, car_v.z as f32);

    // Smoke comes from a hot tread, not from slip as such. Each tyre's sliding contact
    // dissipates P = F_slide · v_slide; that heats a thin tread layer (thermal mass C) which
    // cools with time constant TAU. Rubber only smokes once the layer is well above
    // ambient, so a quick slide or a hard corner makes none, a sustained burnout, drift or
    // lock-up builds up to it, and it lingers briefly after the slide ends.
    const C_TREAD: f32 = 150.0; // J/K
    const TAU: f32 = 1.5; // s
    const SMOKE_DT: f32 = 150.0; // K above ambient where smoke starts
    let mut emit: Vec<(Vec3, f32, Vec3)> = Vec::new();
    for i in 0..4 {
        let w = &t.wheels[i];
        let v = t.speed.abs() as f32;
        let slide_x = (w.spin_speed as f32 * 0.27 - t.speed as f32).abs();
        let slide_y = (w.alpha.abs() as f32).min(1.4).tan().min(3.0) * v;
        let v_slide = (slide_x * slide_x + slide_y * slide_y).sqrt();
        let force = ((w.fx * w.fx + w.fy * w.fy).sqrt() * w.sliding) as f32;
        let power = if w.fz > 100.0 { force * v_slide } else { 0.0 };
        let temp = &mut st.tread_dt[i];
        *temp += (power / C_TREAD - *temp / TAU) * dt;
        *temp = temp.clamp(0.0, 600.0);
        let hot = ((*temp - SMOKE_DT) / 150.0).clamp(0.0, 1.0);
        let intensity = hot * (power / 20_000.0).clamp(0.15, 1.0);
        st.emit_acc[i] += intensity * 12.0 * dt;
        if st.emit_acc[i] >= 1.0 {
            st.emit_acc[i] -= 1.0;
            // The tread surface drags the smoke with it: backwards for wheelspin,
            // forwards (relative to the car) for a locked wheel.
            let fwd = sim.0.cars[0].car.wheel_pose(i).rotation * m7_physics::nalgebra::Vector3::x();
            let fwd = Vec3::new(fwd.x as f32, 0.0, fwd.z as f32);
            let tread = (t.speed as f32 - w.spin_speed as f32 * 0.27).clamp(-6.0, 6.0);
            emit.push((
                crate::origin::to_render(w.contact.x, w.terrain_height + 0.08, w.contact.z),
                intensity,
                fwd * tread * 0.25,
            ));
        }
    }

    // Recycle the oldest puffs for new emissions.
    // (The pool holds the most any preset uses; lower presets recycle fewer puffs.)
    let n = q.iter().len().min(crate::quality::current().smoke());
    if n == 0 {
        return;
    }
    let mut idx = 0usize;
    for (mut puff, mut tf, mut vis, mut mat) in &mut q {
        let my = idx;
        idx += 1;
        if let Some(pos) = emit.iter().position(|_| my == st.next % n) {
            let (p, inten, drag) = emit.remove(pos);
            st.next += 1;
            st.seed = st.seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let r1 = (st.seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
            let r2 = ((st.seed >> 3) & 0xffff) as f32 / 65536.0 - 0.5;
            *puff = Puff {
                age: 0.0,
                life: 0.9 + inten * 0.9,
                vel: car_v * 0.15 + drag + Vec3::new(r1 * 0.6, 0.35 + inten * 0.35, r2 * 0.6),
                size0: 0.12,
                size1: 0.45 + inten * 0.45,
                alive: true,
            };
            tf.translation = p;
            *vis = Visibility::Inherited;
        }
        if !puff.alive {
            continue;
        }
        puff.age += dt;
        if puff.age >= puff.life {
            puff.alive = false;
            *vis = Visibility::Hidden;
            continue;
        }
        let f = puff.age / puff.life;
        tf.translation += puff.vel * dt;
        puff.vel *= 1.0 - 1.5 * dt;
        tf.scale = Vec3::splat(puff.size0 + (puff.size1 - puff.size0) * f.sqrt());
        let bucket = ((f * SMOKE_BUCKETS as f32) as usize).min(SMOKE_BUCKETS - 1);
        if mat.0 != st.mats[bucket] {
            mat.0 = st.mats[bucket].clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feel::Feel;

    fn wheel(feel: Feel, sliding: f64, sinkage: f64) -> WheelMark {
        WheelMark {
            feel,
            sliding,
            fz: 3000.0,
            sinkage,
            width: 0.165,
            front: false,
        }
    }

    fn luma(c: [f32; 4]) -> f32 {
        0.3 * c[0] + 0.6 * c[1] + 0.1 * c[2]
    }

    /// The marks one car lays, on five grounds, driving and spinning its wheels in turn: every
    /// mark kept after each of 720 frames, hashed as raw bits. The figures are those of the
    /// build before the marks moved into the shared list, so the move changed none of them.
    /// The hashes are of a macOS arm64 build and compared there, as la Scheggia's trace: another
    /// maths library differs in the last digits. On every system the counts are the same and
    /// the averages of the values (`near.rs`) within `NEAR`: about ten times 2.6e-13 m, the most
    /// a portable maths library was measured to move a mark (assumed margin).
    #[test]
    fn one_cars_marks_are_the_same_to_the_bit() {
        use crate::cars::CarKind::{self, Camoscio, Scheggia};
        use crate::near::{differs, Kept, Near, EXACT_HERE};
        const NEAR: f64 = 3e-12;
        const VALUES: [[Kept; 5]; 2] = [
            [
                (592222504782790157, [-36.02244936323628, -18.01126750125229]),
                (
                    18021805014898579807,
                    [-31.7929028524402, -15.897510212791207],
                ),
                (
                    5258410423797117224,
                    [-20.570592889297124, -10.285444422950993],
                ),
                (
                    6729175213048033197,
                    [-15.712743912220095, -7.855789235425487],
                ),
                (
                    17147379014776264422,
                    [-35.83462204047346, -17.9188075747013],
                ),
            ],
            [
                (
                    18199558674287735941,
                    [-36.10176936696786, -18.050749281630566],
                ),
                (
                    3272807324345110496,
                    [-33.560179048831884, -16.78000470301351],
                ),
                (
                    12379254874323739015,
                    [-20.813849831503315, -10.406881077125318],
                ),
                (
                    8744871003853711541,
                    [-14.955909209842831, -7.478738420555012],
                ),
                (
                    3850708122442899857,
                    [-35.99516978662597, -17.99783222435506],
                ),
            ],
        ];
        const GROUNDS: [&str; 5] = ["asphalt", "gravel", "dry-sand", "mud-pit", "sand-20"];
        // (the hash, the marks hashed over all frames, the most kept at once)
        type Want = [(u64, u64, usize); 5];
        const WANT: [(CarKind, Want); 2] = [
            (
                Camoscio,
                [
                    (0xa5b908b3f299e6c0, 78426, 214),
                    (0xd6cb4163c23ba458, 60633, 137),
                    (0x16816903cbc87371, 32329, 60),
                    (0x109e91a4be6ead32, 32139, 79),
                    (0x8fba279e5e269d4c, 26518, 48),
                ],
            ),
            (
                Scheggia,
                [
                    (0x592d2288d604c1c1, 111939, 261),
                    (0xe47dc13df8a4cea7, 76531, 162),
                    (0xc6419b8f31e61172, 37014, 65),
                    (0xc6585cfb5d81e0f7, 21103, 36),
                    (0x9b016b778ab1b206, 31801, 54),
                ],
            ),
        ];
        let _script = crate::input::the_script();
        let area = crate::training::Area::new();
        let mut wrong = Vec::new();
        for ((kind, wants), values) in WANT.into_iter().zip(VALUES) {
            for ((ground, want), was) in GROUNDS.into_iter().zip(wants).zip(values) {
                let mut sim = crate::sim::Sim::new();
                sim.set_car(0, kind);
                let (p, yaw) = area.start(ground).unwrap();
                sim.teleport(0, p, yaw);
                sim.ticks = 0;
                let mut wheels = Vec::new();
                let mut got = (0xcbf2_9ce4_8422_2325u64, 0, 0);
                let mut near = Near::default();
                for f in 0..720 {
                    for _ in 0..16 {
                        let mut raw = crate::input::autodrive(&mut sim);
                        if f % 240 > 150 {
                            raw = crate::rail_tests::none();
                            (raw.throttle, raw.steer) = (1.0, 0.8);
                        }
                        sim.tick(&raw);
                    }
                    lay_skids(&mut sim, &mut wheels, &|_, _, y| y, 400);
                    let mut kept = 0;
                    for m in sim.changes.marks(At::Now) {
                        kept += 1;
                        let [r, _, _, alpha] = m.colour.map(f64::from);
                        let (half, lines, print) = (m.half, m.lines as f64, m.print as u8 as f64);
                        for v in [
                            m.a.x, m.a.y, m.a.z, m.b.x, m.b.y, m.b.z, half, r, alpha, lines, print,
                        ] {
                            got.0 = (got.0 ^ v.to_bits()).wrapping_mul(0x100_0000_01b3);
                            near.f(v);
                        }
                    }
                    got.1 += kept as u64;
                    got.2 = got.2.max(kept);
                }
                println!("{:?}, // {kind:?} on {ground}", near.kept());
                if (got.1, got.2) != (want.1, want.2) || (EXACT_HERE && got.0 != want.0) {
                    wrong.push(format!("{kind:?} on {ground}: {got:x?}, was {want:x?}"));
                }
                let e = differs(near.kept(), was, NEAR);
                wrong.extend(e.map(|e| format!("{kind:?} on {ground}: {e}")));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// What each ground keeps of a tyre.
    #[test]
    fn marks_per_surface_kind() {
        // Asphalt: rubber marks of a sliding tyre only, as they always were.
        assert_eq!(mark_style(&wheel(Feel::Rubber, 0.2, 0.0)), None);
        let m = mark_style(&wheel(Feel::Rubber, 0.6, 0.0)).unwrap();
        assert_eq!(
            m.colour,
            [0.02, 0.02, 0.02, (0.25 + 0.55 * 0.6f32).min(0.8)]
        );
        assert_eq!((m.half, m.lines, m.print), (0.108, 1, false));
        assert_eq!(
            mark_style(&WheelMark {
                front: true,
                ..wheel(Feel::Rubber, 0.6, 0.0)
            })
            .unwrap()
            .half,
            0.095
        );
        // Rock and ballast: nothing rolling, a faint scuff sliding.
        for f in [Feel::Rock, Feel::Ballast] {
            assert_eq!(mark_style(&wheel(f, 0.0, 0.0)), None);
            let m = mark_style(&wheel(f, 1.0, 0.0)).unwrap();
            assert!(m.colour[3] <= 0.12 && !m.print, "{f:?}");
        }
        // Loose and soft ground: a print rolling, with no sliding at all.
        let soft = [
            Feel::Gravel,
            Feel::Grass,
            Feel::Earth,
            Feel::Clay,
            Feel::Sand,
            Feel::WetSand,
            Feel::Mud,
        ];
        for f in soft {
            let shallow = mark_style(&wheel(f, 0.0, 0.0)).unwrap();
            let deep = mark_style(&wheel(f, 0.0, 0.08)).unwrap();
            let slid = mark_style(&wheel(f, 1.0, 0.0)).unwrap();
            assert!(shallow.print && shallow.colour[3] > 0.2, "{f:?}");
            // Deeper: darker (more opaque) and wider; sliding: wider, scuffed.
            assert!(
                deep.colour[3] > shallow.colour[3] && deep.half > shallow.half,
                "{f:?}"
            );
            assert!(slid.half > 1.5 * shallow.half, "{f:?}");
            assert!(
                shallow.half >= 0.5 * 0.165 - 1e-9,
                "{f:?}: the tyre's width"
            );
            assert_eq!(
                shallow.lines,
                if f == Feel::Gravel { 3 } else { 1 },
                "{f:?}"
            );
            // Off the ground or garbage in: nothing.
            assert_eq!(
                mark_style(&WheelMark {
                    fz: 100.0,
                    ..wheel(f, 1.0, 0.1)
                }),
                None
            );
            assert_eq!(mark_style(&wheel(f, f64::NAN, 0.0)), None);
        }
        // Dry sand turned over is lighter than the wet grounds' dark prints.
        let c = |f: Feel| mark_style(&wheel(f, 0.0, 0.05)).unwrap().colour;
        assert!(luma(c(Feel::Sand)) > 0.8);
        assert!(luma(c(Feel::Mud)) < luma(c(Feel::WetSand)));
        assert!(luma(c(Feel::Mud)) < 0.2);
        // Grass flattened is green; sunk into, earth shows through.
        let (g0, g1) = (
            mark_style(&wheel(Feel::Grass, 0.0, 0.0)).unwrap().colour,
            c(Feel::Grass),
        );
        assert!(g0[1] > g0[0] && g0[1] > g0[2]);
        assert!(g1[0] > g0[0] && g1[1] < g0[1]);
    }

    /// Two cars leave marks, each the ones it leaves alone, to the bit; a replay shows those
    /// laid by its moment.
    #[test]
    fn every_car_leaves_its_own_marks() {
        let area = crate::training::Area::new();
        let starts = ["gravel", "dry-sand"].map(|k| area.start(k).unwrap());
        let drive = |on: &[usize]| {
            let mut sim = crate::sim::Sim::new();
            sim.set_car(0, crate::cars::CarKind::Camoscio);
            while sim.cars.len() < on.len() {
                let car = crate::sim_car::SimCar::new(
                    sim.cars[0].kind,
                    sim.terrain.clone(),
                    crate::controls::settings::Settings::fixture(),
                );
                sim.cars.push(car);
            }
            for (i, &s) in on.iter().enumerate() {
                sim.teleport(i, starts[s].0, starts[s].1);
            }
            let raw = crate::controls::shaping::RawInput {
                throttle: 0.6,
                ..crate::rail_tests::none()
            };
            let mut wheels = Vec::new();
            for _ in 0..300 {
                for _ in 0..16 {
                    sim.tick(&raw);
                }
                lay_skids(&mut sim, &mut wheels, &|_, _, y| y, MAX_SKID_QUADS);
            }
            sim.changes
        };
        let bits = |m: &Mark| [m.a, m.b].map(|p| p.to_array().map(f64::to_bits));
        let both = drive(&[0, 1]);
        let all: Vec<_> = both.marks(At::Now).map(bits).collect();
        let mut n = 0;
        for s in [0, 1] {
            let alone: Vec<_> = drive(&[s]).marks(At::Now).map(bits).collect();
            assert!(alone.len() > 8, "car {s}: {} marks", alone.len());
            assert!(
                all.iter().filter(|m| alone.contains(m)).eq(alone.iter()),
                "car {s}'s marks, in order"
            );
            n += alone.len();
        }
        assert_eq!(all.len(), n, "and no others");
        let early = both.marks(At::Tick(2000)).count();
        assert!(early > 0 && early < n, "{early} of {n} by 2 s");
    }

    /// The hatchback 4x4 driven on to each material (`test_ground::SoftDriver`), and up a
    /// 20 % grade of dry sand: prints on loose ground from the first metre (no sliding
    /// needed), lying on the ground, straight stretches joined into long strips, the caps
    /// held; on asphalt nothing but rubber where the tyres slid. And the training area's
    /// own 20 % ramp of sand on `--autodrive` (no grade given): on its triangles.
    #[test]
    fn prints_on_each_material() {
        // (the last case drives on the shared script)
        let _script = crate::input::the_script();
        for (key, grade, feel) in [
            ("asphalt", Some(0.0), Feel::Rubber),
            ("gravel", Some(0.0), Feel::Gravel),
            ("dry-sand", Some(0.0), Feel::Sand),
            ("mud", Some(0.0), Feel::Mud),
            ("dry-sand", Some(0.2), Feel::Sand),
            ("sand-20", None, Feel::Sand),
        ] {
            let mut sim = crate::sim::Sim::new();
            sim.set_car(0, crate::cars::CarKind::Camoscio);
            let _sounding = grade.map(|g| crate::test_ground::stand(&mut sim, key, 4.0, g));
            if grade.is_none() {
                let (p, yaw) = crate::training::Area::shared().start(key).unwrap();
                sim.teleport(0, p, yaw);
                sim.ticks = 0;
            }
            let mut driver = crate::test_ground::SoftDriver::default();
            let mut wheels = Vec::new();
            let max = 400;
            let mut slid = 0usize;
            for _ in 0..(12 * 60) {
                for _ in 0..((1.0 / 60.0 / crate::sim::DT).round() as usize) {
                    let raw = match grade {
                        Some(_) => driver.input(&mut sim),
                        None => crate::input::autodrive(&mut sim),
                    };
                    sim.tick(&raw);
                }
                slid += sim.cars[0]
                    .car
                    .telemetry()
                    .wheels
                    .iter()
                    .filter(|w| w.sliding > 0.3)
                    .count();
                lay_skids(&mut sim, &mut wheels, &|_, _, y| y, max);
                assert!(sim.changes.quads() <= max);
                assert_eq!(
                    sim.changes.quads(),
                    sim.changes.marks(At::Now).map(|m| m.quads()).sum::<usize>()
                );
            }
            if grade.is_none() {
                // The area's own script: down its lane, then stopped.
                let c = &sim.cars[0].car;
                let lane = crate::training::Area::shared().piece(key).unwrap().centre_z;
                assert!(
                    (c.cg_position().z - lane).abs() < 4.0,
                    "{key}: off its lane"
                );
                assert!(c.telemetry().speed < 0.5, "{key}: not stopped");
            }
            let marks: Vec<&Mark> = sim
                .changes
                .marks(At::Now)
                .filter(|m| {
                    crate::feel::at(&sim, m.a.x, m.a.z, m.a.y) == feel
                        && crate::feel::at(&sim, m.b.x, m.b.z, m.b.y) == feel
                })
                .collect();
            if feel == Feel::Rubber {
                assert!(
                    marks.iter().all(|m| m.colour[..3] == [0.02, 0.02, 0.02]),
                    "{key}"
                );
                assert!(slid > 0 || marks.is_empty(), "{key}");
                continue;
            }
            assert!(
                marks.len() > 8,
                "{key}, grade {grade:?}: {} marks",
                marks.len()
            );
            let len: f64 = marks.iter().map(|m| (m.b - m.a).length()).sum();
            // Joined: far fewer strips than 20 cm steps.
            assert!(
                len / marks.len() as f64 > 0.4,
                "{key}: {len:.0} m in {} strips",
                marks.len()
            );
            // On the ground at both ends and half way: within 5 mm (under the 8 mm the
            // marks are lifted by).
            for m in &marks {
                for q in [m.a, m.b, (m.a + m.b) * 0.5] {
                    let h = sim.terrain.height(q.x, q.z);
                    assert!(
                        (q.y - SKID_Y - h).abs() < 0.005,
                        "{key}: mark at {q:?}, ground {h:.3}"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod costs {
    use super::*;
    use std::time::Instant;

    /// What the marks and the ground voices cost the main thread per frame, measured:
    /// `cargo test --release -p m7-app feel_costs -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn feel_costs() {
        // The worst case for the marks: a full buffer (3000 quads, gravel's three lines
        // among them) rebuilt every frame, as when a print grows each frame.
        let mut c = crate::changes::Changes::default();
        let mut n = 0;
        let mut k = 0;
        while n < MAX_SKID_QUADS {
            let a = DVec3::new(k as f64 * 0.3, 0.0, (k % 7) as f64);
            let m = Mark {
                a,
                b: a + DVec3::new(0.3, 0.0, 0.05),
                half: 0.1,
                colour: [0.3, 0.3, 0.3, 0.5],
                lines: if k % 3 == 0 { 3 } else { 1 },
                print: k % 2 == 0,
            };
            n += m.quads();
            c.from_tick(16 * k as u64);
            let laid = c.lay(m, usize::MAX);
            for i in 1..60 {
                c.from_tick(16 * (k as u64 + i));
                c.grow(laid, m.b + DVec3::X * 0.01 * i as f64);
            }
            k += 1;
        }
        let reps = 200;
        // (live, and as a replay asks for them)
        for at in [At::Now, At::Tick(16 * (k as u64 - 30))] {
            let t0 = Instant::now();
            let mut verts = 0;
            for _ in 0..reps {
                for prints in [false, true] {
                    std::hint::black_box(c.marks_seq(prints, at));
                    let b = skid_builder(c.marks(at), [0.0, 0.0], prints);
                    verts += b.pos.len();
                    std::hint::black_box(b.build());
                }
            }
            let rebuild = t0.elapsed().as_secs_f64() * 1e3 / reps as f64;
            println!(
                "both meshes rebuilt, {at:?}: {rebuild:.3} ms ({} vertices)",
                verts / reps
            );
        }
        println!(
            "marks: {} marks, {} quads, {} bytes kept ({} per mark)",
            k,
            n,
            k * std::mem::size_of::<Mark>(),
            std::mem::size_of::<Mark>(),
        );
        // Laying marks and feeding the voices on gravel (the feel
        // queries, the styles, the joins).
        let mut sim = crate::sim::Sim::new();
        sim.set_car(0, crate::cars::CarKind::Camoscio);
        let _sounding = crate::test_ground::stand(&mut sim, "gravel", 0.0, 0.0);
        let mut driver = crate::test_ground::SoftDriver::default();
        let mut wheels = Vec::new();
        let mut st = crate::audio::GroundState::default();
        let (mut lay, mut feed, mut frames) = (0.0, 0.0, 0);
        for _ in 0..(10 * 60) {
            for _ in 0..((1.0 / 60.0 / crate::sim::DT).round() as usize) {
                let raw = driver.input(&mut sim);
                sim.tick(&raw);
            }
            let t0 = Instant::now();
            lay_skids(&mut sim, &mut wheels, &|_, _, y| y, MAX_SKID_QUADS);
            lay += t0.elapsed().as_secs_f64();
            let t0 = Instant::now();
            std::hint::black_box(crate::audio::live_inputs(&sim, &mut st, 1.0 / 60.0));
            feed += t0.elapsed().as_secs_f64();
            frames += 1;
        }
        println!(
            "per frame on gravel: laying marks {:.1} us, ground voice inputs {:.1} us; {} marks after 10 s",
            lay * 1e6 / frames as f64,
            feed * 1e6 / frames as f64,
            sim.changes.marks(At::Now).count()
        );
    }
}
