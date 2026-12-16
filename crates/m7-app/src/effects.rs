//! Skid marks (quad strips on the ground from each sliding tyre, capped history) and
//! tyre smoke driven by a tread-temperature model (pooled puffs that rise, grow and fade).

use crate::meshes::{ball, MeshBuilder};
use crate::SimRes;
use bevy::math::DVec3;
use bevy::prelude::*;
use std::collections::VecDeque;

pub struct EffectsPlugin;

impl Plugin for EffectsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_effects)
            .add_systems(Update, (skid_marks, smoke).in_set(crate::Stage::View));
    }
}

const MAX_SKID_QUADS: usize = 3000;
const SKID_Y: f64 = 0.008;
const SMOKE_POOL: usize = 160;
const SMOKE_BUCKETS: usize = 8;

/// Skid quads in world coordinates (f64, so they stay exact wherever the render origin
/// goes) and their opacity.
pub(crate) type SkidQuads = VecDeque<([DVec3; 4], f32)>;

#[derive(Resource)]
struct Skids {
    quads: SkidQuads,
    last: [Option<DVec3>; 4],
    mesh: Handle<Mesh>,
    dirty: bool,
    /// Render origin the mesh was built for.
    origin: [f64; 2],
}

/// The skid-mark mesh for render origin `o`: every corner at (world - origin), the same
/// arithmetic as `origin::to_render` (the live car and the replayed one).
pub(crate) fn skid_builder(quads: &SkidQuads, o: [f64; 2]) -> MeshBuilder {
    let mut b = MeshBuilder::new();
    for (q, a) in quads {
        let q = q.map(|v| crate::rewind::render(v.to_array(), o));
        b.colour = [0.02, 0.02, 0.02, *a];
        let below = (q[0] + q[2]) * 0.5 - Vec3::Y;
        b.quad(q[0], q[1], q[2], q[3], Some(below));
    }
    b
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
        unlit: true,
        depth_bias: 10.0,
        ..default()
    });
    let mesh = meshes.add(MeshBuilder::placeholder());
    commands.spawn((
        SkidMesh,
        Mesh3d(mesh.clone()),
        MeshMaterial3d(skid_mat),
        Transform::default(),
    ));
    commands.insert_resource(Skids {
        quads: VecDeque::new(),
        last: [None; 4],
        mesh,
        dirty: false,
        origin: [0.0; 2],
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
    sim: Res<SimRes>,
    streamer: Option<Res<crate::stream::Streamer>>,
    flags: Res<crate::UiFlags>,
    mut skids: ResMut<Skids>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut scene: Local<u32>,
) {
    if *scene != sim.0.scene_gen {
        // Marks belong to the world they were laid in.
        *scene = sim.0.scene_gen;
        skids.quads.clear();
        skids.last = [None; 4];
        skids.dirty = true;
    }
    // Paused / replaying: the live car does not move, nothing new to lay down.
    if !flags.paused && !flags.frozen {
        let ground = |x: f64, z: f64, y: f64| match &streamer {
            Some(st) => st.mark_ground(x, z, y),
            None => y,
        };
        lay_skids(&sim.0, &mut skids, &ground);
    }
    // Rebuilt when marks were added or the render origin moved (also while replaying).
    let o = crate::origin::get();
    if skids.dirty || skids.origin != o {
        skids.dirty = false;
        skids.origin = o;
        let b = skid_builder(&skids.quads, o);
        if let Some(mut m) = meshes.get_mut(&skids.mesh) {
            *m = b.build();
        }
    }
}

/// `ground(x, z, y)`: the height a mark on the ground under a tyre (at height `y`) is
/// drawn at (`stream::Streamer::mark_ground`).
fn lay_skids(sim: &crate::sim::Sim, skids: &mut Skids, ground: &dyn Fn(f64, f64, f64) -> f64) {
    let t = sim.car.telemetry();
    let fwd = {
        let r = sim.car.chassis_pose().rotation * m7_physics::nalgebra::Vector3::x();
        DVec3::new(r.x, 0.0, r.z).normalize_or(DVec3::X)
    };
    for i in 0..4 {
        let w = &t.wheels[i];
        // Follow the ground height under the tyre (kerbs, islands, bumps).
        // World coordinates; drawn relative to the render origin.
        let marking = w.sliding > 0.3 && w.fz > 300.0;
        let p = if marking && w.contact.x.is_finite() && w.contact.z.is_finite() {
            let y = ground(w.contact.x, w.contact.z, w.terrain_height);
            DVec3::new(w.contact.x, y + SKID_Y, w.contact.z)
        } else {
            DVec3::new(w.contact.x, w.terrain_height + SKID_Y, w.contact.z)
        };
        let marking = marking && p.is_finite();
        if !marking {
            skids.last[i] = None;
            continue;
        }
        match skids.last[i] {
            None => skids.last[i] = Some(p),
            Some(l) => {
                let d = p - l;
                let len = d.length();
                if len > 3.0 {
                    skids.last[i] = Some(p); // teleported
                } else if len > 0.2 {
                    let dir = if len > 1e-4 { d / len } else { fwd };
                    let side = DVec3::new(-dir.z, 0.0, dir.x) * if i < 2 { 0.095 } else { 0.108 };
                    let alpha = (0.25 + 0.55 * w.sliding as f32).min(0.8);
                    skids
                        .quads
                        .push_back(([l - side, l + side, p + side, p - side], alpha));
                    let max = crate::quality::current().skid_quads().min(MAX_SKID_QUADS);
                    while skids.quads.len() > max {
                        skids.quads.pop_front();
                    }
                    skids.last[i] = Some(p);
                    skids.dirty = true;
                }
            }
        }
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
    let t = sim.0.car.telemetry();
    let car_v = sim.0.car.velocity();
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
            let fwd = sim.0.car.wheel_pose(i).rotation * m7_physics::nalgebra::Vector3::x();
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
