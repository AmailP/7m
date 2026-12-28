//! `7m --bench`: a fixed, repeatable frame-rate measurement.
//!
//! Vsync off, the car on autodrive, and once the streamed scene around it has settled (and
//! a short warm-up) the frame times are recorded for a fixed number of seconds. Then one
//! report is printed (and appended to `--bench-out FILE` as one tab-separated line) and the
//! game exits:
//!
//! - mean fps, 1 % low (the mean frame time of the slowest 1 % of frames, as fps), the
//!   worst frame, and the 50th / 95th / 99th percentile frame times;
//! - main-thread CPU per frame: physics, streaming, HUD (Bevy UI and the egui pass) and
//!   everything else between the start and the end of the main schedule;
//! - what was drawn: triangles and mesh entities in the main pass and in the shadow
//!   cascades (from the camera's and the sun's visible-entity lists), shaded pixels;
//! - the budget table for the chosen quality (`--quality low` fails the run, exit code 2,
//!   when a budget is exceeded).
//!
//! Options: `--bench [SECONDS]` (default 30), `--bench-speed KMH` (autodrive target on a
//! road scene, default 50), `--bench-road NAME` (autodrive follows that road instead of
//! the main road), `--bench-off msaa,shadows,hud` (switch features off to
//! rank their cost), `--bench-stress` (the low-end proxy: every frame burns twice the main
//! thread's measured CPU time again, as on a CPU three times slower), `--bench-load MS`
//! (MS of busy main thread every frame: an artificial load for the quality governor),
//! `--bench-load-for S` (that load only for the first S seconds), `--bench-gov-up S` (the
//! governor steps up after S good seconds instead of 120), `--bench-switch S:PRESET,...`
//! (choose a preset, or `auto`, at S seconds as the drawer's quality row does),
//! `--bench-vsync`, `--bench-winit-default` (Bevy's own unfocused-window throttling),
//! `--bench-label TEXT`, `--bench-out FILE`.

use bevy::camera::visibility::{CascadesVisibleEntities, VisibleEntities};
use bevy::prelude::*;
use std::any::TypeId;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use bevy::platform::time::Instant;

/// Main-thread CPU accounts, nanoseconds this frame.
#[derive(Clone, Copy)]
pub enum Slot {
    Physics = 0,
    Stream = 1,
    Hud = 2,
}

static CPU_NS: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];

/// Adds the time until it is dropped to `slot` (cheap: two clock reads).
pub struct CpuTimer(Slot, Instant);

impl Drop for CpuTimer {
    fn drop(&mut self) {
        CPU_NS[self.0 as usize].fetch_add(self.1.elapsed().as_nanos() as u64, Ordering::Relaxed);
    }
}

pub fn timer(slot: Slot) -> CpuTimer {
    CpuTimer(slot, Instant::now())
}

/// The features `--bench-off` can switch off (`apply_off`).
pub const OFF: [&str; 3] = ["msaa", "shadows", "hud"];

/// What `--bench` was asked for.
#[derive(Clone, Debug, Default)]
pub struct BenchCfg {
    pub secs: f64,
    pub label: String,
    pub off: Vec<String>,
    pub stress: bool,
    /// `--bench-load MS`: an artificial load, MS of busy main thread every frame (the
    /// governor check).
    pub load_ms: f64,
    /// Only for the first this many seconds of the run (`--bench-load-for S`).
    pub load_for: f64,
    /// `--bench-switch S:PRESET,...`: at S seconds into the run, choose that preset (or
    /// `auto`) as the drawer's quality row does.
    pub switch: Vec<(f64, Option<crate::quality::Preset>)>,
    /// `--bench-trace FILE`: every frame's row (`Row`) as tab-separated text.
    pub trace: Option<String>,
    pub out: Option<String>,
    pub scene: String,
}

impl BenchCfg {
    pub fn from_args(args: &[String]) -> Option<BenchCfg> {
        let i = args.iter().position(|a| a == "--bench")?;
        let secs = args
            .get(i + 1)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|s| *s > 0.0)
            .unwrap_or(30.0);
        let val = |n: &str| {
            args.iter()
                .position(|a| a == n)
                .and_then(|i| args.get(i + 1).cloned())
        };
        crate::quality::BENCH_FOCUS.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(up) = val("--bench-gov-up").and_then(|v| v.parse::<f64>().ok()) {
            crate::quality::UP_AFTER
                .store(up.max(1.0).to_bits(), std::sync::atomic::Ordering::Relaxed);
        }
        Some(BenchCfg {
            secs,
            label: val("--bench-label").unwrap_or_default(),
            off: val("--bench-off")
                .map(|v| {
                    v.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default(),
            stress: args.iter().any(|a| a == "--bench-stress"),
            load_ms: val("--bench-load")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0),
            load_for: val("--bench-load-for")
                .and_then(|v| v.parse().ok())
                .unwrap_or(f64::INFINITY),
            switch: val("--bench-switch")
                .and_then(|v| crate::cli::bench_switch_from(&v))
                .unwrap_or_default(),
            out: val("--bench-out"),
            trace: val("--bench-trace"),
            scene: val("--scene").unwrap_or_else(|| "lot".into()),
        })
    }

    pub fn off(&self, what: &str) -> bool {
        self.off.iter().any(|o| o == what)
    }
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum Phase {
    Settling,
    Warm,
    Measure,
    Done,
}

#[derive(Resource)]
pub struct Bench {
    pub cfg: BenchCfg,
    phase: Phase,
    phase_t: Option<Instant>,
    last_frame: Option<Instant>,
    main_t0: Option<Instant>,
    frame_ms: Vec<f32>,
    /// physics, stream, hud, main total [ms].
    cpu: Vec<[f32; 4]>,
    /// main tris, shadow tris, main draws, shadow draws.
    drawn: Vec<[u64; 4]>,
    /// Main-pass triangles by chunk draw group (index 31: everything else, far field included),
    /// at the frame with the most main-pass triangles.
    by_group: [u64; 32],
    by_group_max: u64,
    speed: Vec<f32>,
    sim_t0: f64,
    stress_ms: f64,
    frame_no: u64,
    tris: HashMap<AssetId<Mesh>, u32>,
    applied: bool,
    /// Every frame of the run (settling included): see `Row`.
    trace: Vec<Row>,
    gap_ms: f32,
}

/// One frame of the trace: the interval from the previous frame's start to this one's
/// (what the frame before took, presentation included), this frame's main-thread time,
/// what streaming did in it (chunk meshes spawned, their triangles, far meshes swapped
/// in, chunk entities shown), whether a preset was applied, the phase.
#[derive(Clone, Copy)]
struct Row {
    t: f32,
    gap_ms: f32,
    main_ms: f32,
    ev: [u32; 4],
    /// Physics, streaming, HUD main-thread time [ms]; the render origin moved.
    cpu: [f32; 3],
    rebase: bool,
    preset: bool,
    measure: bool,
    kmh: f32,
}

impl Bench {
    pub fn new(cfg: BenchCfg) -> Bench {
        Bench {
            cfg,
            phase: Phase::Settling,
            phase_t: None,
            last_frame: None,
            main_t0: None,
            frame_ms: Vec::new(),
            cpu: Vec::new(),
            drawn: Vec::new(),
            by_group: [0; 32],
            by_group_max: 0,
            speed: Vec::new(),
            sim_t0: 0.0,
            stress_ms: 0.0,
            frame_no: 0,
            trace: Vec::new(),
            gap_ms: 0.0,
            tris: HashMap::new(),
            applied: false,
        }
    }
}

pub struct BenchPlugin(pub BenchCfg);

impl Plugin for BenchPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Bench::new(self.0.clone()))
            .add_systems(First, frame_start)
            .add_systems(
                Update,
                (apply_off, switch_quality).in_set(crate::Stage::Hud),
            )
            .add_systems(Last, (count_tris, frame_end).chain());
    }
}

/// Frames over 16.7, 25 and 50 ms (the whole run, loading included, and the timed part),
/// each put down to what happened in it or the frame before (rendering of a frame
/// overlaps the next one's main thread): a preset applied, a far mesh swapped in (with
/// the chunks it shows), chunk meshes spawned, a long main thread (over 12 ms), else
/// "render / present".
fn hitches(tr: &[Row]) -> String {
    let mut out = String::new();
    for (name, sel) in [("whole run", false), ("timed", true)] {
        let mut n = [0u32; 3];
        let mut cause: std::collections::BTreeMap<&str, (u32, f32)> = Default::default();
        for i in 31..tr.len() {
            let g = tr[i].gap_ms;
            if (sel && !tr[i].measure) || g <= 16.7 {
                continue;
            }
            n[0] += 1;
            n[1] += (g > 25.0) as u32;
            n[2] += (g > 50.0) as u32;
            let prev = [tr[i - 1], tr[i - 2]];
            let c = if prev.iter().any(|q| q.preset) {
                "preset applied"
            } else if prev.iter().any(|q| q.ev[2] > 0) {
                "far mesh swap"
            } else if prev.iter().any(|q| q.ev[0] > 0) {
                "chunk meshes spawned"
            } else if tr[i - 1].main_ms > 12.0 {
                "main thread"
            } else {
                "render / present"
            };
            let e = cause.entry(c).or_default();
            e.0 += 1;
            e.1 = e.1.max(g);
        }
        let cs: Vec<String> = cause
            .iter()
            .map(|(c, (k, m))| format!("{c} {k} (max {m:.1} ms)"))
            .collect();
        out += &format!(
            "  hitches ({name}): >16.7 ms {}, >25 ms {}, >50 ms {}; causes: {}\n",
            n[0],
            n[1],
            n[2],
            if cs.is_empty() {
                "-".into()
            } else {
                cs.join(", ")
            }
        );
    }
    out.trim_end().to_string()
}

/// `--bench-switch`: the drawer's quality choice at the given times (the same call).
fn switch_quality(
    mut b: ResMut<Bench>,
    gfx: Option<ResMut<crate::quality::Graphics>>,
    mut t0: Local<Option<Instant>>,
) {
    let Some(mut gfx) = gfx else { return };
    let since = t0.get_or_insert_with(Instant::now).elapsed().as_secs_f64();
    while let Some(&(t, p)) = b.cfg.switch.first() {
        if since < t {
            break;
        }
        b.cfg.switch.remove(0);
        info!("bench: quality row -> {}", p.map_or("auto", |p| p.name()));
        gfx.choose(p);
    }
}

/// Start of the egui pass in nanoseconds since `EPOCH` (0: not started).
static EGUI_T0: AtomicU64 = AtomicU64::new(0);
static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn now_ns() -> u64 {
    EPOCH.get_or_init(Instant::now).elapsed().as_nanos() as u64 + 1
}

/// Start of the egui pass (before the first egui system).
pub fn egui_start() {
    EGUI_T0.store(now_ns(), Ordering::Relaxed);
}

/// End of the egui pass.
pub fn egui_end() {
    let t0 = EGUI_T0.swap(0, Ordering::Relaxed);
    if t0 != 0 {
        CPU_NS[Slot::Hud as usize].fetch_add(now_ns().saturating_sub(t0), Ordering::Relaxed);
    }
}

fn frame_start(mut b: ResMut<Bench>) {
    let now = Instant::now();
    if let Some(l) = b.last_frame {
        let ms = (now - l).as_secs_f64() * 1e3;
        b.gap_ms = ms as f32;
        if b.phase == Phase::Measure {
            b.frame_ms.push(ms as f32);
        }
    }
    b.last_frame = Some(now);
    b.main_t0 = Some(now);
}

/// `--bench-off`: switch features off once the cameras and the sun exist.
fn apply_off(
    mut b: ResMut<Bench>,
    mut commands: Commands,
    cams: Query<Entity, With<crate::camera::MainCamera>>,
    mut suns: Query<&mut DirectionalLight>,
    mut nodes: Query<&mut Visibility, (With<Node>, Without<ChildOf>)>,
) {
    if b.applied {
        return;
    }
    if cams.is_empty() {
        return;
    }
    if b.cfg.off("msaa") {
        for cam in &cams {
            commands.entity(cam).insert(Msaa::Off);
        }
    }
    if b.cfg.off("shadows") {
        for mut s in &mut suns {
            s.shadow_maps_enabled = false;
        }
    }
    if b.cfg.off("hud") {
        for mut v in &mut nodes {
            *v = Visibility::Hidden;
        }
    }
    b.applied = true;
}

fn tri_count(m: &Mesh) -> u32 {
    (match m.indices() {
        Some(i) => i.len(),
        None => m.count_vertices(),
    } / 3) as u32
}

/// Remember every mesh's triangle count while it is still in the main world (meshes kept
/// only in the render world leave `Assets<Mesh>` after extraction).
fn count_tris(
    mut b: ResMut<Bench>,
    mut ev: MessageReader<AssetEvent<Mesh>>,
    meshes: Res<Assets<Mesh>>,
) {
    for e in ev.read() {
        match e {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                if let Some(m) = meshes.get(*id) {
                    b.tris.insert(*id, tri_count(m));
                }
            }
            _ => {}
        }
    }
}

fn percentile(sorted: &[f32], p: f64) -> f32 {
    if sorted.is_empty() {
        return f32::NAN;
    }
    let i = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

#[allow(clippy::too_many_arguments)]
fn frame_end(
    mut b: ResMut<Bench>,
    sim: Res<crate::SimRes>,
    bricks: Res<crate::world_view::WorldView>,
    cams: Query<(&VisibleEntities, Option<&Msaa>), With<crate::camera::MainCamera>>,
    suns: Query<&CascadesVisibleEntities, With<DirectionalLight>>,
    mesh_q: Query<&Mesh3d>,
    groups: Query<&crate::stream::ChunkGroup>,
    meshes: Res<Assets<Mesh>>,
    windows: Query<&Window>,
    // (the first view's: `views::ViewId::FIRST`)
    main_cam: Query<
        (
            &crate::views::ViewId,
            &Camera,
            &bevy::camera::RenderTarget,
            &crate::camera::SceneView,
        ),
        With<crate::camera::MainCamera>,
    >,
    images: Res<Assets<Image>>,
    quality: Option<Res<crate::quality::Graphics>>,
    rebase: Res<crate::origin::Rebase>,
    mut exit: MessageWriter<AppExit>,
) {
    let b = &mut *b;
    b.frame_no += 1;
    let main_ms = b.main_t0.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1e3);
    let cpu: [f64; 3] = std::array::from_fn(|i| CPU_NS[i].swap(0, Ordering::Relaxed) as f64 * 1e-6);
    let now = Instant::now();
    {
        static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        static PRESETS: AtomicU64 = AtomicU64::new(0);
        let ev =
            std::array::from_fn(|i| crate::stream::EVENTS[i].swap(0, Ordering::Relaxed) as u32);
        let c = crate::quality::CHANGES.load(Ordering::Relaxed);
        let preset = PRESETS.swap(c, Ordering::Relaxed) != c;
        let t = (now - *T0.get_or_init(|| now)).as_secs_f32();
        let kmh = (sim.0.cars[0].car.telemetry().speed * 3.6) as f32;
        let row = Row {
            t,
            gap_ms: b.gap_ms,
            main_ms: main_ms as f32,
            ev,
            cpu: cpu.map(|x| x as f32),
            rebase: rebase.delta.is_some(),
            preset,
            measure: b.phase == Phase::Measure,
            kmh,
        };
        b.trace.push(row);
    }
    match b.phase {
        Phase::Settling => {
            let t0 = *b.phase_t.get_or_insert(now);
            if (crate::world_view::settled() && b.frame_no > 30) || (now - t0).as_secs_f64() > 30.0 {
                b.phase = Phase::Warm;
                b.phase_t = Some(now);
            }
        }
        Phase::Warm => {
            if (now - b.phase_t.unwrap()).as_secs_f64() > 3.0 {
                b.phase = Phase::Measure;
                b.phase_t = Some(now);
                b.sim_t0 = sim.0.ticks as f64 * crate::sim::DT;
            }
        }
        Phase::Measure => {
            b.cpu
                .push([cpu[0] as f32, cpu[1] as f32, cpu[2] as f32, main_ms as f32]);
            b.speed
                .push((sim.0.cars[0].car.telemetry().speed * 3.6) as f32);
            if b.frame_no % 10 == 0 {
                let tris_of = |e: &Entity| -> u64 {
                    mesh_q.get(*e).ok().map_or(0, |m| {
                        b.tris
                            .get(&m.id())
                            .copied()
                            .unwrap_or_else(|| meshes.get(&m.0).map_or(0, tri_count))
                            as u64
                    })
                };
                let (mut mt, mut md, mut st, mut sd) = (0u64, 0u64, 0u64, 0u64);
                let mut by = [0u64; 32];
                for (ve, _) in &cams {
                    for e in ve.iter(TypeId::of::<Mesh3d>()) {
                        let n = tris_of(e);
                        mt += n;
                        md += 1;
                        by[groups.get(*e).map_or(31, |g| (g.0 as usize).min(30))] += n;
                    }
                }
                if mt > b.by_group_max {
                    b.by_group_max = mt;
                    b.by_group = by;
                }
                for cv in &suns {
                    for list in cv.entities.values() {
                        for c in list {
                            for e in &c.entities {
                                st += tris_of(e);
                                sd += 1;
                            }
                        }
                    }
                }
                b.drawn.push([mt, st, md, sd]);
            }
            let el = (now - b.phase_t.unwrap()).as_secs_f64();
            if el >= b.cfg.secs {
                b.phase = Phase::Done;
                let sim_dt = sim.0.ticks as f64 * crate::sim::DT - b.sim_t0;
                let msaa = cams
                    .iter()
                    .next()
                    .and_then(|(_, m)| m.copied())
                    .unwrap_or_default()
                    .samples();
                let (w, h, sf) = windows.iter().next().map_or((0, 0, 1.0), |w| {
                    (w.physical_width(), w.physical_height(), w.scale_factor())
                });
                // What the first 3D view is drawn at (the render scale).
                // (Drawn straight into the window when not scaled: its viewport.)
                let (shade_w, shade_h) = match main_cam
                    .iter()
                    .find(|c| *c.0 == crate::views::ViewId::FIRST)
                {
                    Some((_, _, bevy::camera::RenderTarget::Image(i), v))
                        if i.handle == v.image =>
                    {
                        images
                            .get(&i.handle)
                            .map_or((w, h), |i| (i.width(), i.height()))
                    }
                    Some((_, c, ..)) => c.physical_viewport_size().map_or((w, h), |s| (s.x, s.y)),
                    None => (w, h),
                };
                let qname = quality.as_ref().map_or("-".to_string(), |q| q.label());
                let r = report(
                    b,
                    el,
                    sim_dt,
                    msaa,
                    (w, h, sf),
                    (shade_w, shade_h),
                    &qname,
                    bricks.shown(),
                );
                println!("{r}");
                println!("{}", hitches(&b.trace));
                if let Some(path) = &b.cfg.trace {
                    let mut out = String::from("t_s\tframe_ms\tmain_ms\tchunk_meshes\tchunk_tris\tfar_swaps\tshown\tpreset\tmeasure\tkmh\tphysics_ms\tstream_ms\thud_ms\trebase\n");
                    for q in &b.trace {
                        out += &format!("{:.4}\t{:.2}\t{:.2}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.1}\t{:.2}\t{:.2}\t{:.2}\t{}\n", q.t, q.gap_ms, q.main_ms, q.ev[0], q.ev[1], q.ev[2], q.ev[3], q.preset as u8, q.measure as u8, q.kmh, q.cpu[0], q.cpu[1], q.cpu[2], q.rebase as u8);
                    }
                    let _ = std::fs::write(path, out);
                }
                exit.write(if r.contains("BUDGET FAIL") {
                    AppExit::from_code(2)
                } else {
                    AppExit::Success
                });
            }
        }
        Phase::Done => {}
    }
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let since = START.get_or_init(Instant::now).elapsed().as_secs_f64();
    if b.cfg.load_ms > 0.0 && since < b.cfg.load_for {
        let t = Instant::now();
        while t.elapsed().as_secs_f64() * 1e3 < b.cfg.load_ms {
            std::hint::spin_loop();
        }
    }
    // Low-end proxy: burn twice this frame's main-thread time again.
    if b.cfg.stress && b.phase != Phase::Settling {
        let burn = 2.0 * main_ms;
        let t = Instant::now();
        while t.elapsed().as_secs_f64() * 1e3 < burn {
            std::hint::spin_loop();
        }
        b.stress_ms = burn;
    }
}

/// Per-frame budgets of `low` quality (the reference low end: a low-end Windows office PC,
/// an Intel processor about ten years old with integrated graphics and two cores, at
/// 1280x720; draws, pixels and CPU estimates for that machine, not measured on
/// one).
/// Triangles (main + shadow, max), the target: 400 k since 2026-12-19 (300 k before, the
/// original `low` budget), for the parked cars' real bodies on `low`. Basis, the
/// low-end reference machine (an office PC of about 2017, Linux, `low` after the painted sky and flat lighting,
/// the lot, 20 s): with the cars as boxes 302,555 triangles, 135.7 fps, p50 7.10 ms; with
/// their bodies 379,574 triangles, 131.7 fps, p50 7.32 ms, 76 draws both: 77 k triangles
/// for about 0.2 ms a frame. A run over the target is reported "over target" and still
/// passes.
pub const BUDGET_TRIS_TARGET: u64 = 400_000;
/// Triangles (main + shadow, max), the limit: 450 k since 2026-12-19 (the target's basis
/// above: at about 0.26 ms per 100 k triangles on that chip, 450 k costs about 0.4 ms more
/// than the boxed lot). Before, 380 k, an assumption,
/// not a measurement on the reference machine (a low-end Windows office PC, an Intel
/// processor about ten years old with integrated graphics, two cores): on 2026-12-19 the
/// same 307 k-triangle `low` view of release 0.3.0 ran at 124 fps on a two-core
/// processor of about 2017 with a discrete card and at 16.9 fps on the same processor's integrated
/// graphics, so on such a chip the frame is bound by per-pixel work, not the triangle
/// count, and a few per cent of triangles decide nothing. The worst view with Cefalù's
/// town (the bake of 2026-12-19) is 373.6 k, in the old town; 380 k leaves about 1.7 %.
/// (360 k before that, the owner's decision of 2026-12-16, over the 345.5 k then at Castel
/// di Tusa.)
pub const BUDGET_TRIS_LIMIT: u64 = 450_000;
pub const BUDGET_DRAWS: u64 = 150;
pub const BUDGET_CPU_MS: f64 = 6.0;
pub const BUDGET_PIXELS: u64 = 1280 * 720;

#[allow(clippy::too_many_arguments)]
fn report(
    b: &Bench,
    secs: f64,
    sim_dt: f64,
    msaa: u32,
    win: (u32, u32, f32),
    shaded: (u32, u32),
    quality: &str,
    chunks: usize,
) -> String {
    use std::fmt::Write as _;
    let mut sorted = b.frame_ms.clone();
    sorted.sort_by(|a, c| a.total_cmp(c));
    let n = sorted.len().max(1);
    let mean_ms = sorted.iter().map(|&x| x as f64).sum::<f64>() / n as f64;
    let worst1: Vec<f32> = sorted
        .iter()
        .rev()
        .take((n / 100).max(1))
        .copied()
        .collect();
    let low1 = 1000.0 / (worst1.iter().map(|&x| x as f64).sum::<f64>() / worst1.len() as f64);
    let worst = sorted.last().copied().unwrap_or(f32::NAN);
    let avg = |i: usize| b.cpu.iter().map(|c| c[i] as f64).sum::<f64>() / b.cpu.len().max(1) as f64;
    let p99_of = |i: usize| {
        let mut v: Vec<f32> = b.cpu.iter().map(|c| c[i]).collect();
        v.sort_by(|a, c| a.total_cmp(c));
        percentile(&v, 0.99)
    };
    let (phys, strm, hud, main) = (avg(0), avg(1), avg(2), avg(3));
    let other = (main - phys - strm - hud).max(0.0);
    let dmax = |i: usize| b.drawn.iter().map(|d| d[i]).max().unwrap_or(0);
    let davg = |i: usize| b.drawn.iter().map(|d| d[i]).sum::<u64>() / b.drawn.len().max(1) as u64;
    let vmean = b.speed.iter().map(|&s| s as f64).sum::<f64>() / b.speed.len().max(1) as f64;
    let vmax = b.speed.iter().copied().fold(0.0f32, f32::max);
    let label = if b.cfg.label.is_empty() {
        b.cfg.scene.clone()
    } else {
        b.cfg.label.clone()
    };
    let mut s = String::new();
    let _ = writeln!(
        s,
        "BENCH {label}: scene {}, quality {quality}, window {}x{} (scale {}), shaded {}x{} x{msaa} MSAA, off [{}]{}, {secs:.1} s, {} frames",
        b.cfg.scene,
        win.0,
        win.1,
        win.2,
        shaded.0,
        shaded.1,
        b.cfg.off.join(","),
        if b.cfg.stress { ", STRESS (CPU x3)" } else { "" },
        sorted.len()
    );
    let _ = writeln!(
        s,
        "  fps mean {:.1} | 1% low {:.1} | worst {:.1} ms | p50 {:.2} p95 {:.2} p99 {:.2} ms",
        1000.0 / mean_ms,
        low1,
        worst,
        percentile(&sorted, 0.50),
        percentile(&sorted, 0.95),
        percentile(&sorted, 0.99)
    );
    let _ = writeln!(s, "  main-thread CPU ms/frame: physics {phys:.2} | streaming {strm:.2} | HUD {hud:.2} | other {other:.2} | total {main:.2} (p99 {:.2})", p99_of(3));
    let _ = writeln!(
        s,
        "  drawn (mean / max): triangles main {}k / {}k, shadow {}k / {}k | mesh draws main {} / {}, shadow {} / {} | chunks loaded {chunks}",
        davg(0) / 1000,
        dmax(0) / 1000,
        davg(1) / 1000,
        dmax(1) / 1000,
        davg(2),
        dmax(2),
        davg(3),
        dmax(3)
    );
    let _ = writeln!(
        s,
        "  main-pass triangles by group at the worst frame (k): {}",
        b.by_group
            .iter()
            .enumerate()
            .filter(|(_, n)| **n > 0)
            .map(|(g, n)| format!(
                "{}{} {}",
                if g == 31 { "other" } else { "g" },
                if g == 31 {
                    String::new()
                } else {
                    g.to_string()
                },
                n / 1000
            ))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(
        s,
        "  car: mean {vmean:.0} km/h, max {vmax:.0} km/h | sim real-time factor {:.3}",
        sim_dt / secs
    );
    // Budgets (the `low` limits; checked when the quality is low).
    let tris = dmax(0) + dmax(1);
    let draws = dmax(2) + dmax(3);
    let px = shaded.0 as u64 * shaded.1 as u64;
    // (name, value, target if it has one, limit)
    let checks = [
        (
            "triangles (main + shadow, max)",
            tris as f64,
            Some(BUDGET_TRIS_TARGET as f64),
            BUDGET_TRIS_LIMIT as f64,
        ),
        (
            "mesh draws (main + shadow, max)",
            draws as f64,
            None,
            BUDGET_DRAWS as f64,
        ),
        (
            "shaded pixels",
            px as f64 * msaa as f64,
            None,
            BUDGET_PIXELS as f64,
        ),
        ("main-thread CPU ms (mean)", main, None, BUDGET_CPU_MS),
    ];
    let check = quality.starts_with("low");
    let mut fail = false;
    let _ = write!(s, "  budgets (low):");
    for (name, v, target, lim) in checks {
        let ok = v <= lim;
        fail |= check && !ok;
        match target {
            Some(t) => {
                let _ = write!(
                    s,
                    " {name} {v:.0}, target {t:.0} {}, limit {lim:.0} {}",
                    if v <= t { "ok" } else { "over target" },
                    if ok { "ok" } else { "OVER" }
                );
            }
            None => {
                let _ = write!(
                    s,
                    " {name} {v:.0}/{lim:.0} {}",
                    if ok { "ok" } else { "OVER" }
                );
            }
        }
        let _ = write!(s, ";");
    }
    let _ = writeln!(s);
    if check {
        let _ = writeln!(s, "  {}", if fail { "BUDGET FAIL" } else { "budgets met" });
    }
    if let Some(path) = &b.cfg.out {
        use std::io::Write as _;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(
                f,
                "{label}\t{}\t{quality}\t{}\t{}x{}x{msaa}\t{:.1}\t{:.1}\t{:.1}\t{:.2}\t{:.2}\t{:.2}\t{phys:.2}\t{strm:.2}\t{hud:.2}\t{other:.2}\t{main:.2}\t{}\t{}\t{}\t{}\t{vmean:.0}\t{:.3}",
                b.cfg.scene,
                b.cfg.off.join(",") + if b.cfg.stress { "+stress" } else { "" },
                shaded.0,
                shaded.1,
                1000.0 / mean_ms,
                low1,
                worst,
                percentile(&sorted, 0.50),
                percentile(&sorted, 0.95),
                percentile(&sorted, 0.99),
                dmax(0),
                dmax(1),
                dmax(2),
                dmax(3),
                sim_dt / secs
            );
        }
    }
    s
}
