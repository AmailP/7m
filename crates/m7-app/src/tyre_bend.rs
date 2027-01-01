//! The tyres of the cars that the simulation moves, bent as the physics has them: flat where they
//! stand on the road, the side walls bulging there, and the tread pushed sideways and turned round
//! the rim by what the contact patch stands off it. The rim stays as it is.
//!
//! The physics' figures as they are: nothing is enlarged. A vertex shader does it, with no corner more than the
//! model has, and a second one moves the shadow the same way; both join `tyre_bend/bend.wesl`. A
//! bulge shows only where the model has a ring of corners in its side wall.
//!
//! Which corners are the tyre's goes by how far they are from the axle: in every model the rim
//! lies inside the tyre's inner ring (`model_car::tyre_rings`, held for every car by a test).

use crate::car_view::{CarVisual, Shown, SimCarOf, WheelVis};
use crate::rewind::{Pose, TyreState};
use bevy::asset::uuid_handle;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

const DRAWN: Handle<Shader> = uuid_handle!("5f0a3a0e-3c0b-4c35-9a53-5c1f0f6e7b11");
const SHADOW: Handle<Shader> = uuid_handle!("b1f2d6c4-8a0e-4f5e-8f0c-2f7f6b1d9a42");

/// The share of the tread's width that a side wall stands out past it where the car's file gives
/// no section (an estimate: the contact is about 0.8 of the section on the cars that give both).
const WALL_OUT: f32 = 0.125;

/// A wheel's tyre as it is drawn, in the wheel's own frame [m].
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct TyreShape {
    /// The rim's edge, where the tyre begins, and the tread.
    pub bead: f32,
    pub tread: f32,
}

/// What of a wheel's tyre comes from the car's tyres as fitted.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rubber {
    /// The radius the physics rolls on [m].
    radius: f32,
    /// How far the side wall stands out past the tread, unloaded [m].
    out: f32,
    /// The length round the tread over which a push sideways dies away [m].
    fade: f32,
}

/// As in `tyre_bend/bend.wesl`.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct TyreBend {
    down: Vec4,
    shift: Vec4,
    tyre: Vec4,
}

impl TyreBend {
    fn of(shape: TyreShape, rubber: Rubber, wheel: &Pose, state: &TyreState) -> TyreBend {
        let back = wheel.q.inverse();
        let n = (back * state.normal).normalize_or(Vec3::Y);
        // (As the physics has them: forward, and along the road to the right.)
        let forward = Vec3::NEG_Z.cross(n).normalize_or_zero();
        let right = forward.cross(n);
        TyreBend {
            down: (-n).extend(state.road),
            shift: (right * state.across).extend(state.along / rubber.radius),
            tyre: Vec4::new(shape.bead, shape.tread, rubber.fade, rubber.out),
        }
    }
}

#[derive(Asset, AsBindGroup, Clone, Debug, TypePath)]
pub struct Bending {
    #[uniform(100)]
    bend: TyreBend,
}

impl MaterialExtension for Bending {
    fn vertex_shader() -> ShaderRef {
        DRAWN.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        SHADOW.into()
    }
}

type Tyre = ExtendedMaterial<StandardMaterial, Bending>;

fn shaders() -> [(Handle<Shader>, Shader); 2] {
    const BEND: &str = include_str!("tyre_bend/bend.wesl");
    let joined = |own: &str, path: &str| Shader::from_wesl(format!("{own}\n{BEND}"), path);
    [
        (
            DRAWN,
            joined(
                include_str!("tyre_bend/drawn.wesl"),
                "embedded://m7/tyre_drawn.wesl",
            ),
        ),
        (
            SHADOW,
            joined(
                include_str!("tyre_bend/shadow.wesl"),
                "embedded://m7/tyre_shadow.wesl",
            ),
        ),
    ]
}

pub struct TyreBendPlugin;

impl Plugin for TyreBendPlugin {
    fn build(&self, app: &mut App) {
        let mut all = app.world_mut().resource_mut::<Assets<Shader>>();
        for (handle, shader) in shaders() {
            // (A fixed name: it cannot be out of date.)
            let _ = all.insert(&handle, shader);
        }
        app.add_plugins(MaterialPlugin::<Tyre>::default())
            .add_systems(
                PostUpdate,
                // (Drawn in the same frame: the flat lies still on the road while the wheel turns,
                // and a frame late it would stand up the tyre's side.)
                (dress, bend).chain().before(bevy::asset::AssetEventSystems),
            );
    }
}

/// A new wheel of a car that the simulation moves: its material, with the bend. (A ghost has no
/// forces recorded, and a parked car stands still: theirs stay round.)
fn dress(
    mut commands: Commands,
    new: Query<
        (Entity, &CarVisual, &MeshMaterial3d<StandardMaterial>),
        (With<WheelVis>, With<TyreShape>),
    >,
    cars: Query<(), With<SimCarOf>>,
    plain: Res<Assets<StandardMaterial>>,
    mut tyres: ResMut<Assets<Tyre>>,
) {
    for (e, of, material) in &new {
        let (true, Some(base)) = (cars.contains(of.0), plain.get(&material.0)) else {
            continue;
        };
        let tyre = tyres.add(Tyre {
            base: base.clone(),
            extension: Bending {
                bend: TyreBend::default(),
            },
        });
        commands
            .entity(e)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(tyre));
    }
}

/// Every frame, by what is shown: in a replay as it was recorded.
fn bend(
    sim: Res<crate::SimRes>,
    cars: Query<(&Shown, &SimCarOf)>,
    wheels: Query<(&CarVisual, &WheelVis, &TyreShape, &MeshMaterial3d<Tyre>)>,
    mut tyres: ResMut<Assets<Tyre>>,
) {
    for (of, wheel, shape, material) in &wheels {
        let Ok((shown, car)) = cars.get(of.0) else {
            continue;
        };
        let car = &sim.0.cars[car.0];
        let p = car.car.params();
        let (tyre, i) = (
            if wheel.0 < 2 {
                &p.tyre_front
            } else {
                &p.tyre_rear
            },
            wheel.0,
        );
        let rubber = rubber(
            tyre,
            car.kind.tyre_drawn(p).map(|(_, section)| section),
            p.tyre_front.width,
        );
        let now = TyreBend::of(*shape, rubber, &shown.view.wheels[i], &shown.view.tyres[i]);
        // (Written only when it is another: a car that stands still costs no upload.)
        if tyres
            .get(&material.0)
            .is_some_and(|t| t.extension.bend != now)
        {
            if let Some(mut t) = tyres.get_mut(&material.0) {
                t.extension.bend = now;
            }
        }
    }
}

/// `section`: the set's, which a car's file gives for its front tyres (`front` wide at the contact).
fn rubber(t: &m7_physics::tyre::TyreParams, section: Option<f64>, front: f64) -> Rubber {
    // The relaxation length the physics works with: cornering stiffness at the tyre's reference
    // load over the carcass's sideways rate. (In most cars' files an estimate, and the push drawn
    // is no surer than it.)
    let stiffness = t.ky1.abs() * t.fz0 * (2.0 * (1.0 / t.ky2).atan()).sin();
    // Assumed: a taut string, whose push dies away over that length less half the contact, and
    // over a quarter of the radius at least, so that no tyre is drawn with a kink.
    let patch = (2.0 * t.radius * t.fz0 / t.k_radial).sqrt();
    let fade = (stiffness / t.carcass_ky - patch).max(0.25 * t.radius);
    // (A rear tyre wider than the front one: its section in the same proportion, an assumption.)
    let out = section.map_or(WALL_OUT as f64 * t.width, |s| {
        (0.5 * (s / front - 1.0) * t.width).max(0.0)
    });
    Rubber {
        radius: t.radius as f32,
        out: out as f32,
        fade: fade as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::CarKind;

    fn piera() -> (TyreShape, Rubber) {
        let p = CarKind::Piera.params();
        let tyre = &p.tyre_front;
        (
            TyreShape {
                bead: 0.155,
                tread: 0.25,
            },
            rubber(tyre, Some(0.125), tyre.width),
        )
    }

    /// `bent` of `tyre_bend/bend.wesl`, line by line (`the_card_bends_alike` holds the two together).
    fn bent(bend: &TyreBend, p: Vec3) -> Vec3 {
        let [bead, tread, fade, b] = bend.tyre.to_array();
        let (down, road) = (bend.down.truncate(), bend.down.w);
        let r = p.truncate().length();
        if r <= bead + 1e-4 {
            return p;
        }
        let h = ((r - bead) / (tread - bead)).min(1.0);
        let out = p.truncate() / r;
        let slope = down.truncate().length();
        let flat = if slope > 1e-4 {
            down.truncate() / slope
        } else {
            Vec2::NEG_Y
        };
        let round = tread * out.dot(flat).clamp(-1.0, 1.0).acos();
        let deep = road / slope.max(1e-4);
        let half_patch = (tread * tread - deep * deep).max(0.0).sqrt();
        let near = h * (-(round - half_patch).max(0.0) / fade).exp();
        let (s, c) = (bend.shift.w * near).sin_cos();
        let mut q = Vec3::new(p.x * c - p.y * s, p.x * s + p.y * c, p.z);
        let chord = tread - bead;
        let on_tread = (q.truncate().normalize() * tread).extend(p.z);
        let pressed = (on_tread.dot(down) - road).clamp(0.0, 0.9 * chord);
        q -= down * pressed * h;
        let wall = chord + 8.0 / 3.0 * b * b / chord;
        let left = (chord - pressed).max(0.5 * wall);
        let bulge = ((0.375 * (wall - left) * left).sqrt() - b).max(0.0);
        q.z += p.z.signum() * bulge * 4.0 * h * (1.0 - h);
        q + bend.shift.truncate() * near
    }

    /// Corners of a wheel: on the rim, at the bead, half way up the wall and on the tread, both sides.
    fn corners(shape: &TyreShape) -> Vec<Vec3> {
        let radii = [
            0.5 * shape.bead,
            shape.bead,
            0.5 * (shape.bead + shape.tread),
            shape.tread,
        ];
        let round = (0..24).flat_map(|k| radii.map(|r| Vec2::from_angle(k as f32 * 0.2618) * r));
        round
            .flat_map(|p| [p.extend(-0.06), p.extend(0.06)])
            .collect()
    }

    /// A wheel `turned` so, `road` over the ground, with nothing pushing it.
    fn placed(turned: Quat, road: f32) -> TyreBend {
        let (shape, rubber) = piera();
        TyreBend::of(
            shape,
            rubber,
            &Pose {
                p: Vec3::ZERO,
                q: turned,
            },
            &TyreState { road, ..default() },
        )
    }

    /// The cases the bend is tried on: what each is, its figures.
    fn cases() -> Vec<(&'static str, TyreBend)> {
        let (shape, rubber) = piera();
        let lean = |deg: f32| Quat::from_rotation_x(deg.to_radians()) * Quat::from_rotation_z(0.4);
        let pushed = TyreState {
            road: 0.2149,
            along: -0.011,
            across: 0.04,
            normal: Vec3::new(0.1, 1.0, 0.0).normalize(),
        };
        vec![
            ("standing", placed(lean(0.0), 0.2349)),
            (
                "pushed on a slope",
                TyreBend::of(
                    shape,
                    rubber,
                    &Pose {
                        p: Vec3::ZERO,
                        q: lean(3.0),
                    },
                    &pushed,
                ),
            ),
            ("leaning on the road", placed(lean(10.0), 0.23)),
            ("bottomed", placed(lean(0.0), 0.05)),
            ("lying flat", placed(lean(90.0), 0.05)),
        ]
    }

    /// The tread ends on the road or over it, the rim stays, and nothing of the tyre comes through its rim's edge.
    #[test]
    fn the_tyre_lies_on_the_road_and_the_rim_is_still() {
        let (shape, _) = piera();
        for (what, bend) in cases() {
            let (down, road) = (bend.down.truncate(), bend.down.w);
            let mut on_it = 0;
            for p in corners(&shape) {
                let q = bent(&bend, p);
                assert!(q.is_finite(), "{what}: {p} to {q}");
                let r = p.truncate().length();
                if r <= shape.bead + 1e-4 {
                    assert_eq!(q, p, "{what}");
                } else if r > shape.tread - 1e-4 && what != "bottomed" {
                    // (A push along the road leaves the height as it is.)
                    let over = road - q.dot(down);
                    assert!(over > -1e-5, "{what}: {p} is {over} m under the road");
                    on_it += usize::from(over < 1e-5);
                }
            }
            assert!(
                what == "bottomed" || on_it > 0,
                "{what}: nothing stands on the road"
            );
        }
        // Bottomed: the tread under the rim stays outside the bead's ring.
        let bend = cases()[3].1;
        for p in corners(&shape)
            .iter()
            .filter(|p| p.truncate().length() > shape.tread - 1e-4)
        {
            assert!(bent(&bend, *p).truncate().length() > shape.bead, "{p}");
        }
    }

    /// In the air a tyre is round however the wheel leans, and it begins to give when its edge
    /// comes to the ground, with no jump.
    #[test]
    fn a_wheel_in_the_air_is_round() {
        let (shape, rubber) = piera();
        for deg in [0.0, 10.0, 30.0, 80.0, 90.0f32] {
            let turned = Quat::from_rotation_x(deg.to_radians());
            let edge = |road| {
                let bend = placed(turned, road);
                corners(&shape)
                    .iter()
                    .map(|p| bent(&bend, *p).distance(*p))
                    .fold(0.0, f32::max)
            };
            let (s, c) = deg.to_radians().sin_cos();
            let touches = shape.tread * c + 0.06 * s;
            assert!(edge(3.2) < 1e-6 && edge(touches + 1e-3) < 1e-6, "{deg}");
            assert!(
                (0.0..3e-3).contains(&edge(touches - 1e-3)),
                "{deg}: {}",
                edge(touches - 1e-3)
            );
        }
        // (The physics' wheel, a little larger than la Piera's drawn one, touches first.)
        assert!(rubber.radius > shape.tread);
    }

    /// The rear tyres of a set go by their own width.
    #[test]
    fn a_wider_rear_tyre_has_a_wider_section() {
        let mut p = CarKind::Piera.params();
        p.tyre_rear.width = 1.2 * p.tyre_front.width;
        let front = rubber(&p.tyre_front, Some(0.125), p.tyre_front.width);
        let rear = rubber(&p.tyre_rear, Some(0.125), p.tyre_front.width);
        assert!(
            (rear.out - 1.2 * front.out).abs() < 1e-6,
            "{rear:?} {front:?}"
        );
    }

    /// Turned by any spin the road stays where it is: the bend is of the world, not of the wheel.
    #[test]
    fn the_road_stays_under_a_turning_wheel() {
        let (shape, rubber) = piera();
        let state = TyreState {
            road: 0.22,
            along: -0.01,
            across: 0.02,
            normal: Vec3::Y,
        };
        for k in 0..8 {
            let q = Quat::from_rotation_y(0.4) * Quat::from_rotation_z(-0.9 * k as f32);
            let b = TyreBend::of(shape, rubber, &Pose { p: Vec3::ZERO, q }, &state);
            assert!((q * b.down.truncate() - Vec3::NEG_Y).length() < 1e-5);
            assert!((b.down.w - 0.22).abs() < 1e-5);
            // To the car's right (Z of a wheel that does not turn).
            let right = Quat::from_rotation_y(0.4) * Vec3::Z;
            assert!((q * b.shift.truncate() - right * 0.02).length() < 1e-5);
            assert!(b.shift.w < 0.0, "braking leaves the tread behind");
        }
    }

    /// The physics' own figure: a car standing on the lot has its tyres pressed in, one lifted
    /// off it has the ground where it is.
    #[test]
    fn the_physics_says_where_the_road_is() {
        let mut sim = crate::sim::Sim::new();
        sim.set_car(0, CarKind::Piera);
        for _ in 0..1500 {
            sim.tick(&Default::default());
        }
        let radius = sim.cars[0].car.params().tyre_front.radius;
        for w in sim.cars[0].car.telemetry().wheels {
            assert!((0.005..0.04).contains(&(radius - w.road)), "{} m", w.road);
        }
        // Thrown up, turning over sideways.
        let (up, over) = (
            m7_physics::nalgebra::Vector3::new(0.0, 4.0, 0.0),
            m7_physics::nalgebra::Vector3::new(1.0, 0.0, 0.0),
        );
        sim.cars[0].car.set_motion(up, over);
        for _ in 0..350 {
            sim.tick(&Default::default());
        }
        for w in sim.cars[0].car.telemetry().wheels {
            assert!(
                w.fz == 0.0 && w.road > radius + 0.2,
                "{} N, {} m",
                w.fz,
                w.road
            );
        }
    }

    /// The fade is the relaxation length of her file, 0.45 m, less half the contact.
    #[test]
    fn the_push_dies_away_by_the_files_length() {
        let (_, rubber) = piera();
        assert!((0.3..0.45).contains(&rubber.fade), "{rubber:?}");
        assert!((rubber.out - 0.0125).abs() < 1e-4, "{rubber:?}");
    }

    /// The bend is written twice, in `tyre_bend/bend.wesl` and in `bent` here, and only a graphics card
    /// can tell whether the two agree: after a change to either this fails until the card has been asked.
    #[test]
    fn the_card_has_been_asked_since_the_last_change() {
        // (Lines end alike in every checkout.)
        let own = include_str!("tyre_bend.rs").replace('\r', "");
        let start = own.find("    fn bent(bend: &TyreBend").unwrap();
        let end = start + own[start..].find("\n    }\n").unwrap();
        let mut h = crate::road_course::Fnv::default();
        h.bytes(
            include_str!("tyre_bend/bend.wesl")
                .replace('\r', "")
                .as_bytes(),
        );
        h.bytes(own[start..end].as_bytes());
        assert_eq!(
            h.hex(),
            "431667c7",
            "the bend's lines have changed: run `cargo test -p m7-app the_card_bends_alike -- --ignored` on a \
             machine with a graphics card, and when it passes put the new fingerprint here"
        );
    }

    /// The graphics card, by the shader's own lines, puts every corner where `bent` here puts it.
    /// (Needs a graphics card: run by name, `--ignored`.)
    #[test]
    #[ignore = "needs a graphics card"]
    fn the_card_bends_alike() {
        use bevy::render::render_resource::*;
        let (shape, _) = piera();
        let asked: Vec<_> = (cases().into_iter())
            .flat_map(|(what, b)| corners(&shape).into_iter().map(move |p| (what, b, p)))
            .collect();
        let data: Vec<f32> = (asked.iter())
            .flat_map(|(_, b, p)| {
                [b.down, b.shift, b.tyre, p.extend(0.0)]
                    .map(|v| v.to_array())
                    .concat()
            })
            .collect();
        let bytes: Vec<u8> = data.iter().flat_map(|x| x.to_le_bytes()).collect();
        let (own, kept) = (
            include_str!("tyre_bend/bend.wesl"),
            "@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform>",
        );
        assert_eq!(own.matches(kept).count(), 1);
        let text = format!(
            "struct Asked {{ bend: TyreBend, p: vec4<f32> }}
            @group(0) @binding(0) var<storage, read_write> data: array<Asked>;
            @compute @workgroup_size(1)
            fn main(@builtin(global_invocation_id) id: vec3<u32>) {{
                bend = data[id.x].bend;
                data[id.x].p = vec4(bent(data[id.x].p.xyz), 0.0);
            }}
            {}",
            own.replace(kept, "var<private>")
        );
        let made = bevy::tasks::block_on(bevy::render::renderer::initialize_renderer(
            bevy::render::settings::Backends::all(),
            None,
            &Default::default(),
        ));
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
        let entries = [BindGroupEntry {
            binding: 0,
            resource: store.as_entire_binding(),
        }];
        let group = device.create_bind_group(None, &layout, &entries);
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
        for (i, (what, b, p)) in asked.iter().enumerate() {
            let f =
                |k: usize| f32::from_le_bytes(got[i * 64 + 48 + 4 * k..][..4].try_into().unwrap());
            let (card, here) = (Vec3::new(f(0), f(1), f(2)), bent(b, *p));
            assert!(card.distance(here) < 2e-5, "{what}, {p}: {card}, {here}");
        }
    }

    /// Both shaders with what they join are whole: the engine's own reader takes them apart and
    /// finds what they ask of it. (What a graphics card makes of the bend `the_card_bends_alike` tries; how
    /// it looks only a picture shows.)
    #[test]
    fn the_shaders_are_read() {
        for (_, shader) in shaders() {
            let text = shader.source.as_str();
            assert!(text.contains("fn bent(") && text.contains("@vertex"));
            assert!(!shader.imports.is_empty(), "not read: {}", shader.path);
        }
    }
}
