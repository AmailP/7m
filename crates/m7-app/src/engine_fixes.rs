//! What Bevy 0.20.1 gets wrong on the graphics unit, mended from outside.
//!
//! Two faults write outside their buffers (`docs/design.md`, "Two faults of the engine").
//! `tests::the_engine_still_has_both_faults` fails when an engine has its own fixes: then theirs go.
//!
//! The third is a surface's transparency carried past its limits at a triangle's edge (`docs/design.md`,
//! "Transparency past its limits"): `keep_transparency`.

use bevy::pbr::{BinUnpackingBindGroups, UniformAllocationBindGroups};
use bevy::prelude::*;
use bevy::render::batching::gpu_preprocessing::SceneUnpackingBuffers;
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::shader::Source;

pub struct EngineFixesPlugin;

impl Plugin for EngineFixesPlugin {
    fn build(&self, app: &mut App) {
        // (The light meter, and a picture that holds what is past its limits, are there with the
        // real sky alone.)
        if crate::sky::supported() {
            // (Before the engine takes the new shaders over, so that no picture is metered without.)
            app.add_systems(
                PostUpdate,
                (guard_the_meter, keep_transparency).before(bevy::asset::AssetEventSystems),
            );
        }
    }

    // (Bevy's own plugins have put their parts into the render app by now.)
    fn finish(&self, app: &mut App) {
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(Render, forget_old_jobs.in_set(RenderSystems::Cleanup));
        }
    }
}

/// Empty every view's list of jobs, and what binds them, once the frame is drawn. The engine
/// fills them anew for the views that draw, but leaves the last ones to a view that no longer
/// does (the shadow of a light gone dark), and works them again: they then point into the new
/// frame's figures at places that are not theirs. (Bevy's own fix, pull request 26095, empties
/// them as the next frame begins.)
fn forget_old_jobs(
    jobs: Option<ResMut<SceneUnpackingBuffers>>,
    bins: Option<ResMut<BinUnpackingBindGroups>>,
    uniforms: Option<ResMut<UniformAllocationBindGroups>>,
) {
    if let Some(mut jobs) = jobs {
        for view in jobs.view_phase_buffers.values_mut() {
            view.indexed_unpacking_jobs.clear();
            view.non_indexed_unpacking_jobs.clear();
        }
    }
    if let Some(mut bins) = bins {
        bins.clear();
    }
    if let Some(mut uniforms) = uniforms {
        uniforms.clear();
    }
}

/// The two lines of the light meter's shader that add a workgroup's counts to the picture's.
const READ: &str = "var histogram_value = atomicLoad(&histogram_shared[local_invocation_index]);";
const ADD: &str = "atomicAdd(&histogram[local_invocation_index], histogram_value);";

/// The light meter counts into 64 places, but 256 invocations add to them, 192 of them past the
/// end: only the first 64 may. (Bevy's own fix, pull request 26484, is the same condition.)
fn guard_the_meter(shaders: Option<ResMut<Assets<Shader>>>, mut frames: Local<u32>) {
    match mend(shaders, &mut frames, guarded) {
        Some(true) => info!("the light meter's writes are kept inside its table"),
        Some(false) => error!("the light meter still writes outside its table: its shader is not found, or has changed"),
        None => {}
    }
}

/// Where the engine's shader for surfaces takes a mesh's own colour, and what stands there.
const COLOUR: &str = "pbr_input.material.base_color = in.color;";
const COLOUR_KEPT: &str = "pbr_input.material.base_color = vec4(in.color.rgb, clamp(in.color.a, 0.0, 1.0));";

/// The transparency in a mesh's own colour stays between 0 and 1. With edges smoothed (MSAA) a triangle that
/// covers only the edge of a pixel is still drawn with its values at the pixel's middle, outside the
/// triangle: on a thin one far away they run past those of its corners. The picture under the real sky
/// takes a see-through mark in shares below 0 or above 1 as they come, which leaves a black or a white
/// dot. (The colour itself runs past its limits too, and leaves none: it stays as it is.)
fn keep_transparency(shaders: Option<ResMut<Assets<Shader>>>, mut frames: Local<u32>) {
    let kept = |t: &str| t.contains(COLOUR).then(|| t.replace(COLOUR, COLOUR_KEPT));
    match mend(shaders, &mut frames, kept) {
        Some(true) => info!("the surfaces' transparency is kept within its limits"),
        Some(false) => error!("far marks on the ground may show dots: the engine's shader for surfaces is not found, or has changed"),
        None => {}
    }
}

/// Put `mended`'s text in place of the one shader it knows. `Some` once, in the frame it is settled:
/// whether it was found.
fn mend(shaders: Option<ResMut<Assets<Shader>>>, frames: &mut u32, mended: impl Fn(&str) -> Option<String>) -> Option<bool> {
    // (The engine's shaders are there within the first frames.)
    const LAST: u32 = 600;
    let (Some(mut shaders), true) = (shaders, *frames < LAST) else {
        return None;
    };
    *frames += 1;
    let found = shaders.iter().find_map(|(id, s)| match &s.source {
        Source::Wesl(t) | Source::Wgsl(t) => mended(t).map(|t| (id, t)),
        _ => None,
    });
    let Some((id, text)) = found else {
        return (*frames == LAST).then_some(false);
    };
    *frames = LAST;
    if let Some(mut s) = shaders.get_mut(id) {
        s.source = match s.source {
            Source::Wesl(_) => Source::Wesl(text.into()),
            _ => Source::Wgsl(text.into()),
        };
    }
    Some(true)
}

/// The meter's shader with the condition round its two lines; `None` if `text` has not both.
fn guarded(text: &str) -> Option<String> {
    (text.contains(READ) && text.contains(ADD)).then(|| {
        text.replace(READ, &format!("if local_invocation_index < 64u {{ {READ}"))
            .replace(ADD, &format!("{ADD} }}"))
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A file of one of the engine's crates, from cargo's copy. (The lamps' test reads one too:
    /// it stays when this module goes.)
    pub(crate) fn engine_file(krate: &str, file: &str) -> String {
        let lock = include_str!("../../../Cargo.lock");
        let after = lock
            .split_once(&format!("name = \"{krate}\"\nversion = \""))
            .unwrap()
            .1;
        let version = after.split_once('"').unwrap().0;
        let home = std::env::var_os("CARGO_HOME").map(std::path::PathBuf::from);
        let home = home.unwrap_or_else(|| {
            let user = std::env::var_os("HOME").or(std::env::var_os("USERPROFILE"));
            std::path::Path::new(&user.unwrap()).join(".cargo")
        });
        let file = format!("{krate}-{version}/{file}");
        std::fs::read_dir(home.join("registry/src"))
            .unwrap()
            .find_map(|d| std::fs::read_to_string(d.unwrap().path().join(&file)).ok())
            .unwrap_or_else(|| panic!("no {file} in {}", home.display()))
    }

    fn meter() -> String {
        engine_file("bevy_post_process", "src/auto_exposure/auto_exposure.wesl")
    }

    /// The meter's shader gets its condition, once; the others stay as they are.
    #[test]
    fn only_the_meter_is_guarded_and_once() {
        let mut shaders = Assets::<Shader>::default();
        let other = format!("fn f() {{\n    {READ}\n}}\n");
        let a = shaders.add(Shader::from_wgsl(other.clone(), "other.wgsl"));
        let b = shaders.add(Shader::from_wesl(meter(), "auto_exposure.wesl"));
        let mut w = World::new();
        w.insert_resource(shaders);
        let system = w.register_system(guard_the_meter);
        for _ in 0..3 {
            w.run_system(system).unwrap();
        }
        let all = w.resource::<Assets<Shader>>();
        let text = |h: &Handle<Shader>| all.get(h).unwrap().source.as_str().to_string();
        assert_eq!(text(&a), other);
        let guarded = text(&b);
        assert_eq!(
            guarded.matches("if local_invocation_index < 64u {").count(),
            1
        );
        // The read comes first, then the adding, and the condition ends after it.
        let inside = guarded
            .split_once("if local_invocation_index < 64u {")
            .unwrap()
            .1;
        let inside = inside.split_once('}').unwrap().0;
        assert!(inside.contains(READ) && inside.contains(ADD), "{inside}");
    }

    /// The engine's shader for surfaces, of the version the game is built with, takes a mesh's own
    /// colour in one place, and keeps its transparency there; the others stay as they are.
    #[test]
    fn a_surface_s_transparency_is_kept_within_its_limits() {
        let surface = engine_file("bevy_pbr", "src/render/pbr_fragment.wesl");
        assert_eq!(surface.matches("in.color").count(), 1);
        let mut shaders = Assets::<Shader>::default();
        let a = shaders.add(Shader::from_wesl(meter(), "auto_exposure.wesl"));
        let b = shaders.add(Shader::from_wesl(surface.clone(), "pbr_fragment.wesl"));
        let mut w = World::new();
        w.insert_resource(shaders);
        let system = w.register_system(keep_transparency);
        for _ in 0..3 {
            w.run_system(system).unwrap();
        }
        let all = w.resource::<Assets<Shader>>();
        let text = |h: &Handle<Shader>| all.get(h).unwrap().source.as_str().to_string();
        assert_eq!(text(&a), meter());
        assert_eq!(text(&b), surface.replace(COLOUR, COLOUR_KEPT));
        assert!(text(&b).contains(COLOUR_KEPT) && !text(&b).contains(COLOUR));
    }

    /// The plugin mends both shaders in the frame they come in, before the engine hears of them.
    #[test]
    fn the_shaders_are_mended_from_the_first_picture() {
        #[derive(Resource, Default)]
        struct Heard(Vec<bool>);
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            EngineFixesPlugin,
        ))
        .init_asset::<Shader>()
        .init_resource::<Heard>()
        // (Where the engine's asset server brings its shaders in.)
        .add_systems(
            PreUpdate,
            |mut all: ResMut<Assets<Shader>>, mut kept: Local<Option<[Handle<Shader>; 2]>>| {
                kept.get_or_insert_with(|| {
                    let surface = engine_file("bevy_pbr", "src/render/pbr_fragment.wesl");
                    [
                        all.add(Shader::from_wesl(meter(), "auto_exposure.wesl")),
                        all.add(Shader::from_wesl(surface, "pbr_fragment.wesl")),
                    ]
                });
            },
        )
        .add_systems(
            Last,
            |mut e: MessageReader<AssetEvent<Shader>>,
             all: Res<Assets<Shader>>,
             mut heard: ResMut<Heard>| {
                for id in e.read().filter_map(|e| match e {
                    AssetEvent::Added { id } | AssetEvent::Modified { id } => Some(*id),
                    _ => None,
                }) {
                    let text = all.get(id).unwrap().source.as_str();
                    heard.0.push(text.contains("< 64u {") || text.contains(COLOUR_KEPT));
                }
            },
        );
        app.update();
        app.update();
        let heard = &app.world().resource::<Heard>().0;
        assert!(heard.len() >= 2 && heard.iter().all(|g| *g), "{heard:?}");
    }

    /// The engine as it is locked still has both faults, in the words that are mended here.
    /// When this fails, look at the engine: with its own fixes in, the two here go.
    #[test]
    fn the_engine_still_has_both_faults() {
        let meter = meter();
        for line in [READ, ADD] {
            assert_eq!(meter.matches(line).count(), 1, "the meter's shader: {line}");
        }
        let jobs = engine_file("bevy_render", "src/batching/gpu_preprocessing.rs");
        let clear = jobs
            .split_once("pub fn clear_scene_unpacking_buffers(")
            .unwrap()
            .1;
        let clear = clear.split_once("\n}").unwrap().0;
        assert!(
            !clear.contains("view_phase_buffers"),
            "the jobs are cleared: {clear}"
        );
    }

    /// Two views' old jobs are gone. (A job holds graphics buffers, so this needs a graphics
    /// unit: every Mac has one, the Linux machine of the checks on GitHub has none.)
    #[cfg(target_os = "macos")]
    #[test]
    fn old_jobs_are_forgotten() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::render::batching::gpu_preprocessing::{
            BinUnpackingMetadataIndex, SceneUnpackingBuffersKey, SceneUnpackingJob,
            UniformAllocationMetadataIndex, ViewPhaseSceneUnpackingBuffers,
        };
        use bevy::render::render_resource::{BufferDescriptor, BufferUsages};
        use bevy::render::settings::{Backends, WgpuSettings};
        use bevy::render::view::RetainedViewEntity;

        let unit = bevy::tasks::block_on(bevy::render::renderer::initialize_renderer(
            Backends::METAL,
            None,
            &WgpuSettings::default(),
        ));
        let buffer = || {
            unit.0.create_buffer(&BufferDescriptor {
                label: None,
                size: 16,
                usage: BufferUsages::STORAGE,
                mapped_at_creation: false,
            })
        };
        let job = || SceneUnpackingJob {
            render_binned_mesh_instance_buffer: buffer(),
            bin_metadata_buffer: buffer(),
            fan_buffer: buffer(),
            bin_index_to_bin_metadata_index_buffer: buffer(),
            bin_unpacking_metadata_index: BinUnpackingMetadataIndex(default()),
            uniform_allocation_metadata_index: UniformAllocationMetadataIndex(default()),
            mesh_instance_count: 1,
            bin_count: 1,
        };
        let mut w = World::new();
        let mut jobs = SceneUnpackingBuffers::default();
        for _ in 0..2 {
            let view = RetainedViewEntity::new(w.spawn_empty().id().into(), None, 0);
            let key = SceneUnpackingBuffersKey {
                phase: std::any::TypeId::of::<()>(),
                view,
            };
            let old = ViewPhaseSceneUnpackingBuffers {
                indexed_unpacking_jobs: vec![job(), job()],
                non_indexed_unpacking_jobs: vec![job()],
            };
            jobs.view_phase_buffers.insert(key, old);
        }
        w.insert_resource(jobs);
        w.run_system_once(forget_old_jobs).unwrap();
        let jobs = w.resource::<SceneUnpackingBuffers>();
        assert_eq!(jobs.view_phase_buffers.len(), 2);
        for v in jobs.view_phase_buffers.values() {
            assert!(v.indexed_unpacking_jobs.is_empty() && v.non_indexed_unpacking_jobs.is_empty());
        }
    }
}
