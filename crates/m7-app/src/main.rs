//! 7m. Bevy front end for `m7-physics`.
//!
//! `7m` opens the game; the command-line options are listed, checked and explained in one
//! list, `cli::all()` (`7m --help` prints it): the game's own options and the cars'.
//!
//! User files (bindings, setups, last drive) live in a per-user folder, see `paths`.

mod about;
mod area_look;
mod aside;
mod audio;
mod autodrive;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
mod awake;
mod bench;
mod blend;
mod brick_pictures;
#[cfg(test)]
mod browser_tests;
mod camera;
mod car_files;
mod car_view;
mod cars;
mod challenge_file;
mod challenge_list;
#[cfg(not(target_arch = "wasm32"))]
mod challenge_watch;
mod data_file;
mod challenges;
mod changes;
mod choice;
mod circuit;
mod circuit_view;
mod cli;
mod clock;
mod cones;
mod contact;
mod course_map;
mod course_run;
mod course_view;
#[cfg(test)]
mod course_tests;
#[cfg(test)]
mod deck_tests;
#[cfg(test)]
mod loop_tests;
#[cfg(test)]
mod lot_guard_tests;
#[cfg(test)]
#[path = "../../m7-physics/tests/common/folders.rs"]
mod folders;
#[cfg(test)]
#[path = "../../m7-physics/tests/common/near.rs"]
mod near;
#[cfg(test)]
#[path = "../tests/common/recorded.rs"]
mod recorded;
mod courses;
mod control;
mod control_web;
mod controls;
#[cfg(test)]
mod controls_parity;
#[cfg(test)]
mod crash_tests;
mod drawer;
#[cfg(test)]
mod driver_view_tests;
#[cfg(test)]
mod drift_eval;
mod drivelog;
mod dusk;
#[cfg(not(target_arch = "wasm32"))]
mod egui_copy;
mod effects;
mod engine_fixes;
mod feel;
mod field;
mod figure;
mod figure_contract;
mod glb;

/// Tests: the heap allocations made on the current thread (a counting allocator over the
/// system's; `audio`'s `no_allocation_in_the_audio_callback`).
#[cfg(test)]
mod alloc_count {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    thread_local! {
        static COUNT: Cell<u64> = const { Cell::new(0) };
    }

    fn count() {
        let _ = COUNT.try_with(|c| c.set(c.get() + 1));
    }

    struct Counting;

    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            count();
            unsafe { System.alloc(l) }
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            count();
            unsafe { System.alloc_zeroed(l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
            count();
            unsafe { System.realloc(p, l, new) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            unsafe { System.dealloc(p, l) }
        }
    }

    #[global_allocator]
    static ALLOC: Counting = Counting;

    /// Allocations so far on this thread.
    pub fn here() -> u64 {
        COUNT.with(|c| c.get())
    }
}
// (No HID on the web or iOS.)
#[cfg_attr(any(target_arch = "wasm32", target_os = "ios"), allow(dead_code))]
mod ffb;
mod ghost;
mod globe;
mod globe_ahead;
mod globe_jump;
mod globe_shot;
mod globe_world;
mod ground_look;
mod headless;
mod help;
mod hud;
mod dash;
mod driver_name;
mod instruments;
#[cfg(test)]
mod impact_tests;
mod incidents;
mod input;
// Controllers through GameController: the poller on iOS, its pure part tested everywhere.
#[cfg(any(test, target_os = "ios"))]
mod ios_pad;
mod junction_view;
mod keymap;
mod landing;
mod landmark_models;
mod landmarks;
mod landmarks_view;
#[cfg(test)]
mod landmark_drive_tests;
mod lamp_file;
mod lamp_supply;
mod lamps;
mod laps;
mod layout;
mod last_drive;
mod levels;
mod lot_brick;
mod lot_record;
mod meshes;
mod minimap;
mod model_car;
#[cfg(test)]
mod model_cards_tests;
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (the names the export writes)
mod model_contract;
#[cfg(test)]
mod model_export;
mod model_extras;
mod model_files;
mod model_outline;
mod models;
mod tree_models;
mod name_prompt;
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (no files in the web build)
mod notes;
mod origin;
#[cfg(test)]
mod par;
mod overrides;
#[cfg(not(target_arch = "wasm32"))]
mod overrides_watch;
mod parking;
mod paths;
mod picture;
mod placed;
mod pushed;
mod pushed_view;
mod qr;
mod quality;
mod results;
mod results_demo;
#[cfg(test)]
mod rail_tests;
mod rails_view;
mod esc;
mod ground_mark;
mod records_pane;
mod region_ground;
mod region_trees;
mod replay;
mod rewind;
mod place;
/// Made-up places, joined from a made-up map and ground: what the tests drive, look at and hit.
#[cfg(test)]
#[path = "../../m7-scene/tests/made/mod.rs"]
mod made;
#[cfg(test)]
mod made_run;
mod numbers;
mod opening_roof;
mod road_board;
mod race_draft;
mod race_file;
mod race_route;
mod races;
mod road_course;
#[cfg(test)]
mod place_names_tests;
#[cfg(test)]
mod placed_models_tests;
#[cfg(test)]
mod qa_tests;
#[cfg(test)]
mod road_bricks_tests;
#[cfg(test)]
mod road_course_tests;
#[cfg(test)]
mod road_eval;
mod road_records;
mod road_view;
mod run_hud;
mod scene;
mod scenery_view;
mod screen;
mod selftest;
mod solar;
mod sim;
#[cfg(test)]
mod setts_drive_tests;
#[cfg(test)]
mod setts_world_tests;
#[cfg(test)]
mod yard_tests;
mod setts_view;
mod sim_car;
mod sight;
mod sky;
mod sky_clock;
mod snapshot;
mod start_arrow;
mod store;
mod stream;
mod structures_view;
mod telemetry;
#[cfg(test)]
mod test_ground;
mod test_yard;
mod test_yard_view;
mod training;
mod training_view;
mod transfer_lever;
mod touch;
mod touch_menu;
mod touch_view;
mod try_card;
mod tuning;
mod vehicles;
mod view_place;
mod views;
#[cfg(test)]
mod village;
#[cfg(target_arch = "wasm32")]
mod web;
mod wheel;
mod world;
mod world_bake;
mod world_bricks;
mod world_fetch;
mod world_folders;
mod world_store;
mod world_view;

use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, WindowMode, WindowResolution};
use controls::shaping::RawInput;
use sim::Sim;

/// The simulation, shared by all systems.
#[derive(Resource)]
pub struct SimRes(pub Sim);

/// Whether the setup drawer (egui) is using the pointer / keyboard this frame, or the HUD's
/// clock the pointer (`instruments`); the camera and the driving keys ignore that input.
#[derive(Resource, Default)]
pub struct UiCapture {
    pub pointer: bool,
    pub keyboard: bool,
}

#[derive(Resource)]
pub struct UiFlags {
    pub help: bool,
    pub paused: bool,
    pub autodrive: bool,
    /// Note mode (`notes`): everything holds still (physics, recorders, input, effects,
    /// sound, force feedback) until the notes are done.
    pub frozen: bool,
    /// The pause is the live car's wait for its ground after a replay (`telemetry`), not
    /// the player's: the game runs once the ground is there unless a card holds it.
    pub waiting: bool,
}

/// One rule for the pause: it is held by the player (P, a replay), by the live car's wait
/// for its ground (`waiting`) or by a card ("Who's driving?", the records pane, the quit
/// card), and it ends only when no holder is left.
impl UiFlags {
    /// A card opens: the pause is the card's own when the game ran, or only waited for its
    /// ground (it would run on under the card); the player's pause stays the player's.
    pub fn card_takes(&mut self) -> bool {
        let own = !self.paused || self.waiting;
        self.paused = true;
        own
    }

    /// A card closes with its pause (`own`): the game runs, unless the wait still holds
    /// it (then it runs once the ground is there).
    pub fn card_lets_go(&mut self, own: bool) {
        if own && !self.waiting {
            self.paused = false;
        }
    }
}

/// Measured frame rate and physics tick rate (smoothed).
#[derive(Resource, Default)]
pub struct PhysRate {
    pub fps: f64,
    pub hz: f64,
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum Stage {
    Input,
    Physics,
    View,
    Camera,
    Hud,
}

#[derive(Resource)]
struct ScreenshotPlan {
    path: String,
    frames: u32,
    frame: u32,
    /// Frames waited for the streamed scene to settle.
    wait: u32,
    taken: bool,
    done_at: Option<u32>,
}

#[derive(Resource, Default)]
struct ScreenshotDone(std::sync::Arc<std::sync::atomic::AtomicBool>);

/// A `--shots` line's place (`Sim::place`); a wrong one is reported and the shot taken
/// where the car is.
fn place_car(sim: &mut sim::Sim, at: &str) {
    match sim.place(0, at) {
        Ok(what) => info!("shot at {what}"),
        Err(e) => {
            warn!("shot at {at}: {e}");
            eprintln!("7m --shots: {e}");
        }
    }
}

/// `--shots FILE`: many screenshots in one run (the hole detector's survey). One shot per
/// line, `OUT AT CAMERA [YAW,PITCH,DIST]`: AT as `--at`; CAMERA chase, top, high, orbit
/// (world yaw) or left / right (an orbit from the car's left / right, the yaw relative to
/// its heading), or `look` with `EX,EY,EZ,TX,TY,TZ`: a fixed camera at the world eye looking
/// at the world target, the car (placed at AT for the streaming) hidden. Each shot waits
/// for the streamed scene to settle, then `--frames` frames.
#[derive(Resource)]
struct ShotList {
    shots: Vec<[String; 4]>,
    i: usize,
    frames: u32,
    frame: u32,
    wait: u32,
    phase: u8,
    flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// A picture was not captured: the run ends with an error.
    failed: bool,
}

#[allow(clippy::too_many_arguments)]
fn shot_list_driver(
    mut commands: Commands,
    mut list: ResMut<ShotList>,
    mut sim: ResMut<SimRes>,
    mut cams: Query<(&views::ViewId, &mut camera::CamState)>,
    mut car: Query<&mut Visibility, With<car_view::CarVisual>>,
    mut exit: MessageWriter<AppExit>,
) {
    use std::sync::atomic::Ordering;
    if list.i >= list.shots.len() {
        // (not before a set of notes is written)
        if !notes::busy() {
            exit.write(match list.failed {
                true => AppExit::error(),
                false => AppExit::Success,
            });
        }
        return;
    }
    // (One view: `cli::check` refuses --shots with more, whose pictures only the HUD
    // cameras, off here, would show.)
    let Some((_, mut cam)) = cams.iter_mut().find(|c| *c.0 == views::ViewId::FIRST) else {
        return;
    };
    let shot = list.shots[list.i].clone();
    let orbit: Vec<f32> = shot[3]
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    match list.phase {
        0 => {
            place_car(&mut sim.0, &shot[1]);
            cam.mode = match shot[2].as_str() {
                "top" => camera::CamMode::TopDown,
                "high" => camera::CamMode::TopDown,
                "orbit" | "left" | "right" => camera::CamMode::Orbit,
                _ => camera::CamMode::Chase,
            };
            cam.top_height = if shot[2] == "high" { 260.0 } else { 45.0 };
            cam.snap();
            cam.fixed = shot_look(&shot);
            if shot[2] == "look" && cam.fixed.is_none() {
                warn!("shot {}: look needs EX,EY,EZ,TX,TY,TZ", shot[0]);
            }
            for mut v in &mut car {
                *v = if cam.fixed.is_some() {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                };
            }
            (list.frame, list.wait, list.phase) = (0, 0, 1);
        }
        1 => {
            if orbit.len() == 3 {
                let yaw = match shot[2].as_str() {
                    "left" | "right" => {
                        let r = sim.0.cars[0].car.chassis_pose().rotation;
                        let f = r * m7_physics::nalgebra::Vector3::x();
                        let h = (-f.z).atan2(f.x) as f32;
                        h + orbit[0].to_radians()
                            + if shot[2] == "left" {
                                std::f32::consts::FRAC_PI_2
                            } else {
                                -std::f32::consts::FRAC_PI_2
                            }
                    }
                    _ => orbit[0].to_radians(),
                };
                cam.set_orbit(yaw, orbit[1].to_radians(), orbit[2]);
            }
            if !world_view::settled() && list.wait < 1500 {
                list.wait += 1;
                return;
            }
            list.frame += 1;
            if list.frame >= list.frames {
                list.flag.store(false, Ordering::SeqCst);
                let flag = list.flag.clone();
                picture::save(&mut commands, &shot[0], move || flag.store(true, Ordering::SeqCst));
                (list.phase, list.frame) = (2, 0);
            }
        }
        _ => {
            list.frame += 1;
            if list.flag.load(Ordering::SeqCst) || list.frame > 600 {
                if list.frame > 600 {
                    error!("shot {} was not captured", shot[0]);
                    list.failed = true;
                }
                info!("shot {}/{}: {}", list.i + 1, list.shots.len(), shot[0]);
                list.i += 1;
                list.phase = 0;
            }
        }
    }
}

/// One `--shots` line: `[OUT, AT, CAMERA, extra or "-"]` (`None`: a comment or too short).
fn shot_line(l: &str) -> Option<[String; 4]> {
    let w: Vec<&str> = l.split_whitespace().collect();
    (w.len() >= 3 && !l.starts_with('#')).then(|| {
        [
            w[0].to_string(),
            w[1].to_string(),
            w[2].to_string(),
            w.get(3).unwrap_or(&"-").to_string(),
        ]
    })
}

/// A `look` shot's (world eye, world target).
fn shot_look(shot: &[String; 4]) -> Option<([f64; 3], [f64; 3])> {
    let look: Vec<f64> = shot[3]
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    (shot[2] == "look" && look.len() == 6)
        .then(|| ([look[0], look[1], look[2]], [look[3], look[4], look[5]]))
}

fn arg_value(args: &[String], name: &str) -> Option<String> {
    cli::value(args, name)
}

fn main() {
    // In a browser the page's address gives the options, and a road scene is downloaded
    // before the game starts (`web`).
    #[cfg(target_arch = "wasm32")]
    {
        web::start();
        return;
    }
    #[allow(unreachable_code)]
    run(std::env::args().collect());
}

/// The game with these command-line arguments (the first is the program name).
fn run(args: Vec<String>) {
    // (macOS may hand a bundled app a `-psn_...` process serial number on a Finder launch:
    // not an option of ours, and not a reason to refuse to start)
    let args: Vec<String> = args
        .into_iter()
        .enumerate()
        .filter(|(i, a)| *i == 0 || !a.starts_with("-psn_"))
        .map(|(_, a)| a)
        .collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("7m {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--selftest") && std::env::var_os(paths::HOME_ENV).is_none() {
        // Never touch the player's folders from the self-test.
        std::env::set_var(paths::HOME_ENV, selftest::scratch_home());
    }
    // The cars, before anything asks for one, the options' help and check among them (`car_files`;
    // a browser's start has read them).
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(e) = car_files::install() {
        eprintln!("7m: {e}");
        std::process::exit(1);
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", cli::help_text());
        return;
    }
    // An unknown option, a missing value or a wrong value: say so and stop (exit 2).
    if let Err(cli::Wrong(m)) = cli::check(&args) {
        cli::fail(&m);
    }
    if let Some(i) = args.iter().position(|a| a == "--zip-bricks") {
        // A folder of scene bricks as one file (`m7_scene::brick_zip`); no window.
        let out = args.iter().position(|a| a == "--zip-out").map(|k| std::path::Path::new(&args[k + 1]));
        match out.ok_or("--zip-bricks needs --zip-out FILE".to_string()).and_then(|out| m7_scene::brick_zip::pack(std::path::Path::new(&args[i + 1]), out)) {
            Ok(said) => println!("{said}"),
            Err(e) => {
                eprintln!("7m: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--check-bricks") {
        // A folder of scene bricks checked whole (`world_bricks`); no window.
        match world_bricks::check_whole(&args[i + 1]) {
            Ok(said) => println!("{said}"),
            Err(e) => {
                eprintln!("7m: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--where") {
        let path = args
            .get(i + 1)
            .filter(|a| !a.starts_with("--"))
            .cloned()
            .unwrap_or_else(|| paths::telemetry_file().display().to_string());
        std::process::exit(if incidents::run(&path) { 0 } else { 1 });
    }
    if let Some(i) = args.iter().position(|a| a == "--replay") {
        // Headless replay of a recorded drive's raw inputs (open loop); `--raw` turns the
        // input aids off. Prints how far the tail got out.
        let path = args
            .get(i + 1)
            .filter(|a| !a.starts_with("--"))
            .cloned()
            .unwrap_or_else(|| paths::telemetry_file().display().to_string());
        // (The models: a car's contact outline is measured from its own.)
        if let Err(e) = models::install(models::source(&args).as_deref()) {
            eprintln!("7m: {e}");
            std::process::exit(1);
        }
        replay(&path, !args.iter().any(|a| a == "--raw"));
        return;
    }
    if args.iter().any(|a| a == "--ffb-test") {
        // Headless force-feedback check: open the wheel, play the left / right pulses.
        let ok = ffb::cli_test(args.iter().any(|a| a == "--invert"));
        std::process::exit(if ok { 0 } else { 1 });
    }
    if let Some(path) = arg_value(&args, "--ffb-trace") {
        // Headless replay of a recorded torque trace through the force-feedback path.
        let ok = ffb::trace_cli(
            &path,
            arg_value(&args, "--ffb-strength").and_then(|v| v.parse().ok()),
            args.iter().any(|a| a == "--ffb-real"),
        );
        std::process::exit(if ok { 0 } else { 1 });
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(done) = model_files::from_args(&args) {
        // Car models written as GLB files; no window.
        if let Err(e) = done {
            eprintln!("7m: {e}");
            std::process::exit(1);
        }
        return;
    }
    if args.iter().any(|a| a == "--selftest") {
        if let Err(e) = models::check_own() {
            eprintln!("7m: {e}");
            std::process::exit(1);
        }
        let ok = selftest::run();
        std::process::exit(if ok { 0 } else { 1 });
    }

    // The car models, before anything draws one (`models`): the game's files, and a folder's
    // over them. A wrong file of that folder or of a figure stops the run; a car or a parked
    // kind whose own file is wrong is left out.
    if let Err(e) = models::install(models::source(&args).as_deref()) {
        #[cfg(target_arch = "wasm32")]
        return web::failed(&e);
        #[cfg(not(target_arch = "wasm32"))]
        {
            eprintln!("7m: {e}");
            std::process::exit(1);
        }
    }

    // What is put over the bricks: a folder in the place of every set's own (`overrides`).
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(e) = overrides::install(overrides::given(&args)) {
        eprintln!("7m: {e}");
        std::process::exit(1);
    }

    // (`--shots`, many screenshots in one run, counts as a screenshot run: no help overlay,
    // no force feedback, a fixed quality)
    let screenshot = arg_value(&args, "--screenshot").or_else(|| arg_value(&args, "--shots"));
    let bench = bench::BenchCfg::from_args(&args);
    if let Some(spec) = arg_value(&args, "--keys") {
        if let Err(e) = input::set_keys(&spec) {
            eprintln!("7m: --keys {e}");
            std::process::exit(2);
        }
    }
    let frames: u32 = arg_value(&args, "--frames")
        .and_then(|v| v.parse().ok())
        .unwrap_or(240);
    let reverse_drive = args.iter().any(|a| a == "--autodrive-reverse");
    let mut driver = autodrive::Autodrive::new(
        arg_value(&args, "--bench-road"),
        arg_value(&args, "--bench-speed").and_then(|v| v.parse().ok()),
        reverse_drive,
    );
    let autodrive = args.iter().any(|a| a == "--autodrive") || reverse_drive || bench.is_some();
    let (width, height) = arg_value(&args, "--size")
        .and_then(|v| cli::size_from(&v))
        .unwrap_or((1600, 900));
    let rewind_s: Option<f64> = arg_value(&args, "--rewind").and_then(|v| v.parse().ok());
    let tele_window = arg_value(&args, "--telemetry-window")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|w| telemetry::WINDOWS.contains(w))
        .unwrap_or(30.0);

    // The car: `--car` for this run, else the saved choice (tool runs: the roadster unless
    // `--car`); a choice made in a tool run is not saved.
    let headless = args
        .iter()
        .any(|a| a == "--headless")
        .then(|| arg_value(&args, "--headless").and_then(|v| v.parse().ok()).unwrap_or(headless::SECONDS));
    let tool_run = screenshot.is_some() || bench.is_some() || headless.is_some();
    let car_kind = cars::from_args(&args, tool_run);
    // A flag two cars share goes to the run's car: its value must be one of that car's.
    // (Checked here, with only the saved choice read: a refused run touches no folder.)
    if let Err(e) = cars::options::check_args(&args, car_kind) {
        cli::fail(&e);
    }

    paths::prepare();
    // The player's own device files, before any car is built (tool runs: the game's; the
    // self-test, on the frozen ones, has ended the run above).
    if !tool_run {
        controls::settings::load_player();
    }
    // The sky's time: `--time` for this run, else the clock plus the saved time shift (tool
    // runs: the clock, nothing saved).
    let sky_fixed = arg_value(&args, "--time").map(|v| {
        sky_clock::parse_time(&v, solar::local_hm(sky_clock::now_unix()).0)
            .unwrap_or_else(|e| cli::fail(&format!("--time: {e}")))
    });
    let sky_clock = if tool_run {
        sky_clock::SkyClock::tool_run(sky_fixed)
    } else {
        sky_clock::SkyClock {
            fixed: sky_fixed,
            fixed_start: sky_fixed,
            ..sky_clock::SkyClock::load()
        }
    };
    let graphics = quality::from_args(
        &args,
        tool_run,
        screenshot.is_some(),
    );
    let screen = screen::Screen::from_args(&args, tool_run, screenshot.is_some());
    // Every car's options (`cars::options`): saved with the car chosen, or for this run by
    // their flags. Those of the run's store (paint, roof) now; the sim's below.
    let car_options = cars::options::all_from_args(&args, tool_run, car_kind);
    for (kind, values) in cars::CarKind::all().zip(&car_options) {
        cars::options::put_stored(kind, values);
    }

    // `--road-roughness K`: road surface roughness scale (0 = glass, 1 = as baked), set
    // before any brick is read.
    if let Some(v) = arg_value(&args, "--road-roughness") {
        match v.parse::<f64>() {
            // (`cli::check` took only numbers of 0 or more)
            Ok(k) if k.is_finite() && k >= 0.0 => {
                let _ = world_store::ROUGHNESS.set(k);
            }
            _ => {}
        }
    }

    // `--headless [S]`: the drive alone, without the engine (`headless`).
    if let Some(seconds) = headless {
        let mut sim = Sim::with_settings(controls::settings::settings());
        cars::options::start(&mut sim, car_kind, &car_options);
        open_scene(&mut sim, &args);
        if let Some(what) = start_at(&mut sim, &args) {
            println!("--at: {what}");
        }
        if let Some((what, why)) = start_setup(&mut sim, &args) {
            println!("--setup: {what}{}", why.map_or(String::new(), |w| format!("; {w}")));
        }
        let ok = headless::run(&mut sim, &mut driver, seconds, arg_value(&args, "--log").as_deref());
        std::process::exit(if ok { 0 } else { 1 });
    }

    // The help: on the PC at every start (tool runs: with `--help-overlay`); on the touch
    // layer at the first start only (`touch.json`), tool runs as on the PC.
    let touch_on = cfg!(target_os = "ios") || args.iter().any(|a| a == "--touch");
    let help_overlay = args.iter().any(|a| a == "--help-overlay");
    let normal_run = screenshot.is_none() && bench.is_none();
    let first_touch_help =
        touch_on && normal_run && !touch_menu::load_help_seen(&touch_menu::touch_file());

    // The "Try this" card (`try_card`): at a normal start, in a tool run with
    // `--try-card-shot`.
    let try_card = {
        let file = arg_value(&args, "--try-card").map(|f| {
            std::fs::read_to_string(&f).unwrap_or_else(|e| {
                eprintln!("7m: --try-card: cannot read {f}: {e}");
                std::process::exit(2)
            })
        });
        let show = normal_run || args.iter().any(|a| a == "--try-card-shot");
        try_card::TryCard::build(file.as_deref(), arg_value(&args, "--try").as_deref(), show)
    };

    let lamps = arg_value(&args, "--lights").and_then(|v| lamps::Switches::parse(&v));
    let signal = arg_value(&args, "--signal").and_then(|v| lamps::Side::parse(&v));
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "7m".into(),
            // The Wayland app id and X11 class: the desktop finds the running game's
            // launcher, and its icon, by it (`7m.desktop`, `StartupWMClass=7m`).
            name: Some("7m".into()),
            resolution: WindowResolution::new(width, height),
            // iOS: the whole screen. In windowed mode Bevy hands winit the resolution as the
            // window's inner size, and winit 0.30.13 on iOS then makes the UIWindow that size
            // instead of the screen's (`platform_impl/ios/window.rs` 505-520); borderless
            // fullscreen passes no size, and winit takes the screen's bounds. (Elsewhere a
            // window of `--size`, 1600x900 by default, which `screen` puts over the whole screen.)
            mode: if cfg!(target_os = "ios") {
                WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
            } else {
                WindowMode::Windowed
            },
            // The web build draws into the page's canvas and follows its size.
            canvas: cfg!(target_arch = "wasm32").then(|| "#m7-canvas".to_string()),
            fit_canvas_to_parent: cfg!(target_arch = "wasm32"),
            // (A test run of the screenshot key, `snapshot`, stays off screen.)
            visible: std::env::var_os("M7_SNAPSHOT_AT_FRAME").is_none(),
            present_mode: if bench.is_some() && !args.iter().any(|a| a == "--bench-vsync") {
                PresentMode::AutoNoVsync
            } else {
                PresentMode::AutoVsync
            },
            // iOS: the steering area reaches down into the home indicator's strip and the
            // PAUSE button sits near the Control Center corner, so a swipe there should go
            // to the game first (iOS then wants a second swipe for its own gesture), and the
            // indicator fades while the game runs. Elsewhere Bevy's defaults (no edge,
            // indicator shown), which only iOS reads.
            preferred_screen_edges_deferring_system_gestures: if cfg!(target_os = "ios") {
                bevy::window::ScreenEdge::All
            } else {
                bevy::window::ScreenEdge::None
            },
            prefers_home_indicator_hidden: cfg!(target_os = "ios"),
            ..default()
        }),
        ..default()
    }))
    // A wheel keeps driving the car while another window has the focus: keep the full
    // frame rate then too (Bevy's default drops an unfocused window to at most 60 updates
    // a second, with uneven frames).
    .insert_resource(bevy::winit::WinitSettings {
        focused_mode: bevy::winit::UpdateMode::Continuous,
        unfocused_mode: bevy::winit::UpdateMode::Continuous,
    })
    .add_plugins(quality::QualityPlugin(std::sync::Mutex::new(Some(
        graphics,
    ))))
    .add_plugins(screen::ScreenPlugin(screen))
    .configure_sets(
        Update,
        (
            Stage::Input,
            Stage::Physics,
            Stage::View,
            Stage::Camera,
            Stage::Hud,
        )
            .chain(),
    )
    .insert_resource(SimRes(Sim::with_settings(controls::settings::settings())))
    .insert_resource(sky_clock)
    .insert_resource(cars::CarChoice {
        persist: !tool_run,
    })
    // The timed runs (circuit, yard, the races): best times and records loaded and saved
    // in game runs, only read in picture runs (`--screenshot`, `--shots`).
    .add_plugins(course_run::CourseRunPlugin {
        persist: !tool_run,
        read: screenshot.is_some(),
        driver: arg_value(&args, "--driver"),
    })
    // The best run of each place and car recorded: kept in game runs only.
    .add_plugins(ghost::GhostPlugin {
        persist: !tool_run,
    })
    // "Who's driving?" before a timed run: the last name saved in game runs only.
    .add_plugins(name_prompt::NamePromptPlugin {
        persist: !tool_run,
    })
    // The records pane: the challenges and their halls of fame, over the game.
    .add_plugins(records_pane::RecordsPanePlugin)
    // Esc: what is open on top closes; with nothing open, the quit card.
    .add_plugins(esc::EscPlugin)
    // The course map (Cmd-F, the drawer): the scene and the course from a camera that flies free, and notes.
    .add_plugins(course_map::CourseMapPlugin {
        open: args
            .iter()
            .any(|a| a == "--course-map")
            .then(|| arg_value(&args, "--course-map").and_then(|v| course_map::parse_option(&v).ok()).unwrap_or_default()),
    })
    // The run's readout, pop-ups and cards.
    .add_plugins(run_hud::RunHudPlugin)
    // The arrows at the screen's edge to the challenges' starts.
    .add_plugins(start_arrow::StartArrowPlugin)
    .init_resource::<PhysRate>()
    .init_resource::<Recorder>()
    .init_resource::<control::ControlUi>()
    .insert_resource(try_card)
    .init_resource::<UiCapture>()
    .insert_resource(touch_menu::TouchHelp::first_start(first_touch_help))
    .insert_resource(UiFlags {
        help: if touch_on {
            first_touch_help || help_overlay
        } else {
            normal_run || help_overlay
        },
        paused: false,
        autodrive,
        frozen: false,
        waiting: false,
    })
    .add_plugins((
        world::WorldPlugin,
        (
            sky::SkyPlugin,
            engine_fixes::EngineFixesPlugin,
            dusk::DuskPlugin,
            lamps::LampsPlugin {
                start: lamps,
                signal,
            },
        ),
        car_view::CarViewPlugin,
        camera::CameraPlugin,
        effects::EffectsPlugin,
        hud::HudPlugin,
        (instruments::InstrumentsPlugin, dash::DashPlugin),
        (views::ViewsPlugin, minimap::MinimapPlugin),
        input::InputPlugin,
        audio::EngineAudioPlugin,
        drawer::DrawerPlugin,
        help::HelpPlugin,
        snapshot::SnapshotPlugin,
        ffb::FfbPlugin {
            enabled: screenshot.is_none()
                && bench.is_none()
                && !cfg!(any(target_arch = "wasm32", target_os = "ios"))
                && !args.iter().any(|a| a == "--no-ffb"),
            demo: args.iter().any(|a| a == "--demo-wheel"),
            record: arg_value(&args, "--ffb-record").map(std::path::PathBuf::from),
        },
        wheel::WheelPlugin {
            debug: args.iter().any(|a| a == "--pad-debug"),
            demo: args.iter().any(|a| a == "--demo-wheel"),
        },
    ))
    .add_plugins(touch_view::TouchPlugin {
        forced: args.iter().any(|a| a == "--touch"),
    })
    .add_plugins(touch_menu::TouchMenuPlugin)
    .add_plugins(telemetry::TelemetryPlugin {
        open: args.iter().any(|a| a == "--telemetry") || rewind_s.is_some(),
        window_s: tele_window,
        // Pause 30 frames before the screenshot so the camera and panel have settled.
        rewind_at: rewind_s.map(|s| (frames.saturating_sub(30).max(1), s)),
    })
    .add_systems(Startup, || {
        info!("user files: {}", paths::describe().replace('\n', "; "))
    })
    .add_systems(Update, set_window_icon)
    .insert_non_send(HeldWindow::default())
    .add_systems(Update, hold_window)
    .add_systems(Update, step_physics.in_set(Stage::Physics))
    .init_resource::<origin::Rebase>()
    .init_resource::<view_place::ViewPlace>()
    .add_plugins(stream::StreamPlugin)
    .add_plugins(choice::ChoicePlugin)
    .add_plugins(world_view::WorldViewPlugin)
    .add_plugins(landmarks_view::LandmarksPlugin)
    .add_plugins(pushed_view::PushedViewPlugin)
    .add_systems(
        Update,
        // (After the replay: the origin is kept near the car it shows, or the held place.)
        (view_place::follow, origin::rebase)
            .chain()
            .in_set(Stage::Physics)
            .after(step_physics)
            .after(telemetry::record_and_replay),
    )
    .add_systems(
        Update,
        control::control_system
            .in_set(Stage::Physics)
            .before(step_physics),
    )
    .add_systems(
        Update,
        control::setup_hint_system
            .in_set(Stage::Physics)
            .after(control::control_system),
    );
    // `--touch-menu`: the touch menu opens as from a tap on its button, 30 frames before
    // the screenshot's frame count ends (as `--rewind`), the car settled by then.
    if touch_on && args.iter().any(|a| a == "--touch-menu") {
        let at = frames.saturating_sub(30).max(1);
        app.add_systems(
            Update,
            (move |mut n: Local<u32>, mut touch: ResMut<touch_view::TouchFrameRes>| {
                *n += 1;
                if *n == at {
                    touch.0.menu = true;
                }
            })
            .in_set(Stage::Input)
            .after(touch_view::track_touches),
        );
    }
    // `--results-demo`: the run's results staged for a picture.
    if let Some(demo) = arg_value(&args, "--results-demo").and_then(|v| results_demo::parse(&v)) {
        results_demo::install(&mut app, demo);
    }
    // A browser on a Mac: keys pressed with Cmd are let go with it (`keymap`).
    #[cfg(target_arch = "wasm32")]
    app.add_systems(
        PreUpdate,
        keymap::release_cmd_chords.after(bevy::input::InputSystems),
    );
    // iOS controllers, read through GameController (gilrs has no iOS backend) into Bevy's
    // gamepad messages.
    #[cfg(target_os = "ios")]
    app.add_plugins(ios_pad::IosPadPlugin);

    // The screen stays on while the game is played (`awake`; not in tool runs).
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    if !tool_run {
        app.add_plugins(awake::AwakePlugin);
    }

    if autodrive {
        app.insert_resource(input::AtTheWheel(driver));
    }

    // Live-tuning control channel and the tuning page: closed unless `--control`,
    // `--control-port N`, `--control-lan` or `--control-key K` is given (127.0.0.1 only,
    // but for the page with `--control-lan`). `--no-control` is accepted and does nothing.
    let port_arg = arg_value(&args, "--control-port");
    let lan = args.iter().any(|a| a == "--control-lan");
    let key = arg_value(&args, "--control-key");
    if args.iter().any(|a| a == "--control") || port_arg.is_some() || lan || key.is_some() {
        // (`cli::check` took only port numbers and well-formed keys)
        let port = port_arg.and_then(|v| v.parse::<u16>().ok());
        let open = control::Opening {
            port: port.unwrap_or(control::DEFAULT_PORT),
            lan,
            key,
            // The QR card: at a normal start; in a screenshot or bench run with `--qr-card`.
            card: normal_run || args.iter().any(|a| a == "--qr-card"),
        };
        control::install(&mut app, &open);
    }

    {
        // (The options the sim holds: who changes gear, the parts a car keeps.)
        let sim = &mut app.world_mut().resource_mut::<SimRes>().0;
        cars::options::start(sim, car_kind, &car_options);
    }

    open_scene(&mut app.world_mut().resource_mut::<SimRes>().0, &args);

    // `--watch-challenges`: read the list of challenges and the challenges' files again when
    // the user's copies change.
    #[cfg(not(target_arch = "wasm32"))]
    if args.iter().any(|a| a == "--watch-challenges") {
        challenge_watch::install(&mut app);
    }

    // The files put over the bricks: read again when they change.
    #[cfg(not(target_arch = "wasm32"))]
    overrides_watch::install(&mut app);

    if let Some(what) = start_at(&mut app.world_mut().resource_mut::<SimRes>().0, &args) {
        info!("--at: {what}");
    }

    if let Some((what, why)) = start_setup(&mut app.world_mut().resource_mut::<SimRes>().0, &args) {
        info!("--setup: {what}");
        if let Some(why) = why {
            warn!("--setup: {why}");
        }
    }
    // (Options the command line set, `--setup` among them, are for this run: not saved.)
    cars::options::clear_changed(&mut app.world_mut().resource_mut::<SimRes>().0.cars[0]);

    // `--drawer <tab>`: open the setup drawer on a tab (tyres_front, tyres_rear, ..., setups,
    // controller, keyboard), or on a group of figures in one (controller_feel, aids).
    if let Some(key) = arg_value(&args, "--drawer") {
        let mut m = app.world_mut().resource_mut::<drawer::DrawerModel>();
        m.open = true;
        // (a known tab: `cli::check`; records: the records pane)
        if let Some(tab) = drawer::Tab::from_key(&key) {
            if tab == drawer::Tab::Records {
                m.open = false;
                app.world_mut()
                    .resource_mut::<records_pane::RecordsPane>()
                    .asked = true;
            } else {
                m.tab = tab;
            }
        } else {
            // (a group of figures in a tab: controller_feel, aids)
            m.show_group(&key);
        }
    }

    // Initial view options (handy for screenshots).
    let mut view = car_view::ViewSettings::default();
    if let Some(b) = arg_value(&args, "--body").and_then(|b| cli::body_from_name(&b)) {
        view.body_mode = b;
    }
    app.insert_resource(view);
    let mut cam = camera::CamState::default();
    if let Some((mode, high)) =
        arg_value(&args, "--camera").and_then(|c| cli::camera_from_name(&c))
    {
        cam.mode = mode;
        if high {
            cam.top_height = 260.0;
        }
    }
    // `--orbit yaw_deg,pitch_deg,dist`: orbit camera angles and distance (screenshots).
    if let Some(o) = arg_value(&args, "--orbit") {
        let v: Vec<f32> = o.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if v.len() == 3 {
            cam.mode = camera::CamMode::Orbit;
            cam.set_orbit(v[0].to_radians(), v[1].to_radians(), v[2]);
        } else {
            warn!("--orbit needs yaw_deg,pitch_deg,dist");
        }
    }
    // `--eye ex,ey,ez,tx,ty,tz[,fov_deg]`: a camera fixed in the car (chassis frame: X
    // forwards, Y up, Z right, from mid-wheelbase on the ground line) looking from the eye
    // to the target (screenshots of a cabin from a chosen place).
    if let Some(e) = arg_value(&args, "--eye") {
        let v: Vec<f32> = e.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if v.len() == 6 || v.len() == 7 {
            cam.car_eye = Some((
                Vec3::new(v[0], v[1], v[2]),
                Vec3::new(v[3], v[4], v[5]),
                v.get(6).copied().unwrap_or(75.0).clamp(10.0, 120.0),
            ));
        } else {
            warn!("--eye needs ex,ey,ez,tx,ty,tz[,fov_deg]");
        }
    }
    if let Some(h) = arg_value(&args, "--top-height").and_then(|v| v.parse::<f32>().ok()) {
        cam.top_height = h.clamp(5.0, 3000.0);
    }
    app.insert_resource(camera::ReverseSetting::from_args(&args, tool_run));
    // `--views N`: that many views of the car (`views`).
    let n = arg_value(&args, "--views")
        .and_then(|v| cli::views_from_text(&v))
        .unwrap_or(1);
    app.insert_resource(views::StartViews::of_one_car(n, cam));
    // `--show-vehicle piera|bus|paciosa|codamozza|lepre|camoscio|peperina`
    // `[,COLOUR[,body]]`: a parked vehicle beside the car (screenshots); `body`: without
    // its wheels.
    if let Some(v) = arg_value(&args, "--show-vehicle") {
        vehicles::install_show(&mut app, &v);
    }
    // The world scene's globe, which its key opens; `--globe [LAT,LON,KM[,jump]]`: open over
    // the game from the start. Nothing of it is made before it opens.
    let (view, jump) = arg_value(&args, "--globe")
        .and_then(|v| globe::View::parse_option(&v).ok())
        .unwrap_or((globe::View::START, false));
    app.add_plugins(globe::GlobePlugin {
        open: args.iter().any(|a| a == "--globe").then_some(view),
        jump,
    });

    app.add_systems(
        bevy_egui::EguiPrimaryContextPass,
        try_card::card_ui.after(drawer::drawer_ui),
    );
    if let Some(cfg) = bench {
        if args.iter().any(|a| a == "--bench-winit-default") {
            app.insert_resource(bevy::winit::WinitSettings::default());
        }
        app.add_plugins(bench::BenchPlugin(cfg))
            .add_systems(
                bevy_egui::EguiPrimaryContextPass,
                bench::egui_start.before(telemetry::telemetry_ui),
            )
            .add_systems(
                bevy_egui::EguiPrimaryContextPass,
                bench::egui_end.after(drawer::drawer_ui),
            );
    }
    // The screenshot image's scale factor: the iPad's on the touch layer, so the HUD, the
    // overlay and the menus are laid out in its points.
    let shot_scale = camera::shot_scale(touch_on);
    if let Some(file) = arg_value(&args, "--shots") {
        let shots: Vec<[String; 4]> = std::fs::read_to_string(&file)
            .unwrap_or_default()
            .lines()
            .filter_map(shot_line)
            .collect();
        let image = Image::new_target_texture(
            width,
            height,
            bevy::render::render_resource::TextureFormat::Rgba8Unorm,
            Some(bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb),
        );
        let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.insert_resource(camera::OffscreenTarget(handle, shot_scale));
        app.insert_resource(ShotList {
            shots,
            i: 0,
            frames,
            frame: 0,
            wait: 0,
            phase: 0,
            flag: Default::default(),
            failed: false,
        })
        .add_systems(Last, (camera::leave_the_hud_out, shot_list_driver).before(picture::take));
    } else if let Some(path) = screenshot {
        let image = Image::new_target_texture(
            width,
            height,
            bevy::render::render_resource::TextureFormat::Rgba8Unorm,
            Some(bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb),
        );
        let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.insert_resource(camera::OffscreenTarget(handle, shot_scale));
        app.insert_resource(ScreenshotPlan {
            path,
            frames,
            frame: 0,
            wait: 0,
            taken: false,
            done_at: None,
        })
        .init_resource::<ScreenshotDone>()
        .add_systems(Last, screenshot_driver.before(picture::take));
    }
    #[cfg(target_arch = "wasm32")]
    web::install(&mut app);
    // (What the run ends with is the program's exit code: a picture not captured, a bench over
    // its budget.)
    if let AppExit::Error(code) = app.run() {
        std::process::exit(code.get().into());
    }
}

/// The game's one window, held to the very end on the main thread.
///
/// Whoever lets go of a window last closes it, and on macOS only the main thread can: any
/// other thread waits for it. On quitting, the drawing thread may be the last, while the
/// main thread waits for the drawing thread: without this, 7 of 750 hidden picture runs
/// hung. Data kept apart from the other threads is dropped on the main thread after
/// everything else (`World::clear_all`: entities and resources, where it waits for the
/// drawing, then this).
#[derive(Default)]
struct HeldWindow(Option<bevy::window::RawHandleWrapper>);

fn hold_window(
    mut held: NonSendMut<HeldWindow>,
    made: Query<&bevy::window::RawHandleWrapper, Added<bevy::window::RawHandleWrapper>>,
) {
    for window in &made {
        held.0 = Some(window.clone());
    }
}

/// The window icon (X11, and the title bar and taskbar on Windows; macOS and Wayland take
/// it from the app bundle or the `.desktop` file). Set once, as soon as the window exists.
fn set_window_icon(mut done: Local<bool>, _main_thread: bevy::ecs::system::NonSendMarker) {
    if *done || cfg!(target_arch = "wasm32") {
        return;
    }
    bevy::winit::WINIT_WINDOWS.with_borrow(|ww| {
        if ww.windows.is_empty() {
            return;
        }
        *done = true;
        let mut dec = png::Decoder::new(std::io::Cursor::new(
            &include_bytes!("../../../assets/icon-256.png")[..],
        ));
        dec.set_transformations(png::Transformations::EXPAND);
        let Ok(mut reader) = dec.read_info() else {
            return;
        };
        let Some(size) = reader.output_buffer_size() else {
            return;
        };
        let mut buf = vec![0; size];
        let Ok(info) = reader.next_frame(&mut buf) else {
            return;
        };
        if info.color_type != png::ColorType::Rgba {
            return;
        }
        buf.truncate(info.buffer_size());
        if let Ok(icon) = winit::window::Icon::from_rgba(buf, info.width, info.height) {
            for w in ww.windows.values() {
                w.set_window_icon(Some(icon.clone()));
                // Windows: the window icon above is the small one (title bar); the
                // taskbar and Alt+Tab take the big one.
                #[cfg(target_os = "windows")]
                winit::platform::windows::WindowExtWindows::set_taskbar_icon(
                    &**w,
                    Some(icon.clone()),
                );
            }
        }
    });
}

fn step_physics(
    time: Res<Time>,
    mut sim: ResMut<SimRes>,
    seat: Res<controls::Seat>,
    flags: Res<UiFlags>,
    rewind: Res<replay::Rewind>,
    mut rate: ResMut<PhysRate>,
    mut log_timer: Local<f64>,
    mut recorder: ResMut<Recorder>,
) {
    let _t = bench::timer(bench::Slot::Physics);
    // Note mode: nothing runs, nothing is recorded, the accumulator keeps its time.
    if flags.frozen {
        return;
    }
    let dt = time.delta_secs_f64();
    // The drive recorder only logs live driving (not while paused / replaying).
    if !flags.paused {
        let cost = [dt * 1e3, recorder.phys_ms, recorder.phys_ticks as f64];
        record_row(&mut recorder, &sim.0, &seat.frame().raw, cost);
    }
    *log_timer += dt;
    if *log_timer >= 5.0 {
        *log_timer = 0.0;
        let t = sim.0.cars[0].car.telemetry();
        info!(
            "status: {:.0} fps, physics {:.0} Hz, sim time {:.1} s, speed {:.1} km/h, gear {}",
            rate.fps,
            rate.hz,
            sim.0.ticks as f64 * sim::DT,
            t.speed * 3.6,
            t.gear
        );
    }
    let t0 = bevy::platform::time::Instant::now();
    // (P while the live car waits for its ground after a replay: the replay is back)
    let ticks = if flags.paused || rewind.leaving() {
        0
    } else {
        sim.0.advance(dt, &seat.frame().raw)
    };
    recorder.phys_ms = t0.elapsed().as_secs_f64() * 1e3;
    recorder.phys_ticks = ticks as u32;
    if dt > 0.0 {
        let k = (dt / 0.5).min(1.0);
        rate.fps += (1.0 / dt - rate.fps) * k;
        rate.hz += (ticks as f64 / dt - rate.hz) * k;
    }
}

fn screenshot_driver(
    mut commands: Commands,
    mut plan: ResMut<ScreenshotPlan>,
    done: Res<ScreenshotDone>,
    rate: Res<PhysRate>,
    sim: Res<SimRes>,
    mut exit: MessageWriter<AppExit>,
) {
    // The streamed scene around the car first (at most ~30 s of frames).
    // (With `--course-map`, the ground under the map's view.)
    if !plan.taken && (!world_view::settled() || course_map::coming() || globe::coming()) && plan.wait < 2000 {
        plan.wait += 1;
        return;
    }
    plan.frame += 1;
    if !plan.taken && plan.frame >= plan.frames {
        plan.taken = true;
        let flag = done.0.clone();
        info!(
            "taking screenshot at frame {} -> {} (fps {:.0}, physics {:.0} Hz, sim time {:.2} s)",
            plan.frame,
            plan.path,
            rate.fps,
            rate.hz,
            sim.0.ticks as f64 * sim::DT
        );
        picture::save(&mut commands, &plan.path, move || flag.store(true, std::sync::atomic::Ordering::SeqCst));
    }
    if plan.taken && plan.done_at.is_none() && done.0.load(std::sync::atomic::Ordering::SeqCst) {
        plan.done_at = Some(plan.frame);
        info!("screenshot saved: {}", plan.path);
    }
    // (Not before a set of notes is written: note mode has its own time limits.)
    if notes::busy() {
        return;
    }
    match plan.done_at {
        Some(f) if plan.frame > f + 2 => {
            // (A run whose scripted notes had problems says so by its exit code too.)
            exit.write(match course_map::failed() {
                true => AppExit::error(),
                false => AppExit::Success,
            });
        }
        // Safety net: never hang if capture fails.
        None if plan.frame > plan.frames + 600 => {
            error!("screenshot was not captured; exiting");
            exit.write(AppExit::error());
        }
        _ => {}
    }
}

/// Drive recorder state: `telemetry.csv` in the per-user data folder, overwritten on
/// every launch; the position columns (`incidents::HEADER`) are appended at the end so
/// readers of the older columns keep working. One row per rendered frame while anything is happening; while the car stands
/// still with no pedal or steering input only a heartbeat row every
/// [`IDLE_HEARTBEAT_S`] is kept (and the last idle row before activity resumes, so a
/// replay holds the idle input until then).
#[derive(Resource, Default)]
pub struct Recorder {
    out: Option<std::io::BufWriter<std::fs::File>>,
    /// Sim time and raw steering of the last row written.
    last_t: Option<f64>,
    last_steer: f64,
    /// Wall time and tick count of the last physics advance (the frame the next row
    /// describes).
    phys_ms: f64,
    phys_ticks: u32,
    /// Most recent idle row not written.
    pending: Option<(f64, String)>,
    /// The rows of the last minute, for a note.
    kept: last_drive::Kept,
}

impl Recorder {
    /// The last minute driven as a recording, and how long it is [s] (`None`: nothing driven).
    pub fn last_minute(&self) -> Option<(String, f64)> {
        Some((self.kept.text(&csv_header())?, self.kept.seconds()))
    }
}

/// Sim seconds between rows while idle.
const IDLE_HEARTBEAT_S: f64 = 1.0;

/// Idle: the car is at rest and the driver touches nothing (pedals released, steering
/// where it was at the last row written).
fn recorder_idle(
    speed: f64,
    yaw_rate: f64,
    max_wheel_spin: f64,
    raw: &RawInput,
    last_steer: f64,
) -> bool {
    speed < 0.05
        && yaw_rate.abs() < 0.01
        && max_wheel_spin < 0.5
        && raw.throttle < 0.01
        && raw.brake < 0.01
        && raw.handbrake < 0.01
        && raw.clutch < 0.01
        && (raw.steer - last_steer).abs() < 0.01
}

/// Whether to write the row at sim time `t`: always when not idle, else as a heartbeat.
/// Rows whose time has not advanced (paused) are never written twice.
fn recorder_keep(idle: bool, t: f64, last_t: Option<f64>) -> bool {
    match last_t {
        None => true,
        Some(l) if t <= l => false,
        Some(l) => !idle || t - l >= IDLE_HEARTBEAT_S - 1e-9,
    }
}

/// Frame cost columns, appended after the position's: the frame's wall time, and the wall time and tick
/// count of the physics advance in it (empty in rows built without a frame).
const FRAME_COST_HEADER: &str = "frame_ms,phys_ms,phys_ticks";

/// The recorder's header line (the position columns, the frame cost and the pose are appended
/// after the first ones, each after those before it).
fn csv_header() -> String {
    format!(
        "t,raw_steer,raw_thr,raw_brk,raw_hb,analog,steer,thr,brk,hb,gear,rpm,speed_kmh,vx,vz,yaw_rate,\
         long_g,lat_g,thr_actual,eng_torque,clutch_slip,clutch_torque,rack,\
         fz_fl,fz_fr,fz_rl,fz_rr,k_fl,k_fr,k_rl,k_rr,a_fl,a_fr,a_rl,a_rr,s_fl,s_fr,s_rl,s_rr,\
         fx_rl,fx_rr,fy_fl,fy_fr,fy_rl,fy_rr,w_rl,w_rr,{},{FRAME_COST_HEADER},{}",
        incidents::HEADER,
        last_drive::HEADER
    )
}

/// One recorder row for the current state.
fn csv_row(sim: &Sim, raw: &RawInput) -> String {
    use std::fmt::Write as _;
    let t = sim.cars[0].car.telemetry();
    let time = sim.ticks as f64 * sim::DT;
    let wh = &t.wheels;
    let c = &sim.cars[0].controls;
    // Velocity of the sprung CG in chassis axes (x forward, z right).
    let v = sim.cars[0].car.chassis_pose().rotation.inverse() * sim.cars[0].car.velocity();
    let mut row = String::with_capacity(460);
    let _ = write!(
        row,
        "{:.3},{:.3},{:.3},{:.3},{:.3},{},{:.3},{:.3},{:.3},{:.3},{},{:.0},{:.2},{:.3},{:.3},{:.4},{:.3},{:.3},{:.3},{:.1},{:.0},{:.1},{:.4}",
        time, raw.steer, raw.throttle, raw.brake, raw.handbrake,
        if raw.direct_steer || raw.direct_pedals { 2 } else { raw.analog_pedals as u8 }, c.steer, c.throttle, c.brake, c.handbrake, t.gear, t.rpm,
        t.speed * 3.6, v.x, v.z, t.yaw_rate, t.long_g, t.lat_g, t.throttle_actual,
        t.engine_torque, t.clutch_slip, t.clutch_torque, t.rack
    );
    for i in 0..4 {
        let _ = write!(row, ",{:.0}", wh[i].fz);
    }
    for i in 0..4 {
        let _ = write!(row, ",{:.4}", wh[i].kappa);
    }
    for i in 0..4 {
        let _ = write!(row, ",{:.4}", wh[i].alpha);
    }
    for i in 0..4 {
        let _ = write!(row, ",{:.2}", wh[i].sliding);
    }
    let _ = write!(row, ",{:.0},{:.0}", wh[2].fx, wh[3].fx);
    for i in 0..4 {
        let _ = write!(row, ",{:.0}", wh[i].fy);
    }
    let _ = write!(row, ",{:.2},{:.2}", wh[2].spin_speed, wh[3].spin_speed);
    let p = sim.cars[0].car.cg_position();
    let _ = write!(
        row,
        ",{}",
        incidents::fields(
            [p.x, p.y, p.z],
            sim.scene,
            sim.road_position(0),
            sim.cars[0].stats.frame_peak,
            sim.cars[0].kind
        )
    );
    row
}

/// The whole row, the frame's cost and the car's pose with it.
fn recorded(sim: &Sim, raw: &RawInput, cost: [f64; 3]) -> String {
    let (row, pose) = (csv_row(sim, raw), last_drive::fields(sim));
    format!("{row},{:.2},{:.2},{:.0},{pose}", cost[0], cost[1], cost[2])
}

fn record_row(rec: &mut Recorder, sim: &Sim, raw: &RawInput, cost: [f64; 3]) {
    use std::io::Write;
    if rec.out.is_none() {
        let path = paths::telemetry_file();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let Ok(f) = std::fs::File::create(&path) else {
            return;
        };
        let mut w = std::io::BufWriter::new(f);
        let _ = writeln!(w, "{}", csv_header());
        rec.out = Some(w);
    }
    let t = sim.cars[0].car.telemetry();
    let time = sim.ticks as f64 * sim::DT;
    let spin = t
        .wheels
        .iter()
        .map(|w| w.spin_speed.abs())
        .fold(0.0, f64::max);
    let idle = recorder_idle(
        sim.cars[0].car.velocity().norm(),
        t.yaw_rate,
        spin,
        raw,
        rec.last_steer,
    );
    // (Nor while the car waits for the ground of the place it is put in: it has the old place's
    // metres still.)
    if rec.last_t == Some(time) || sim.world_place.is_some() {
        return;
    }
    let row = recorded(sim, raw, cost);
    if !recorder_keep(idle, time, rec.last_t) {
        rec.pending = Some((time, row));
        return;
    }
    let Some(w) = rec.out.as_mut() else { return };
    if !idle {
        if let Some((t, p)) = rec.pending.take() {
            let _ = writeln!(w, "{p}");
            rec.kept.push(t, &p);
        }
    }
    rec.pending = None;
    let _ = writeln!(w, "{row}");
    rec.kept.push(time, &row);
    rec.last_t = Some(time);
    rec.last_steer = raw.steer;
    if sim.ticks % 500 < 10 {
        let _ = w.flush();
    }
}

/// One recorded row's time, raw inputs and gear (the first 11 columns; later columns,
/// text included, are ignored).
fn replay_row(line: &str) -> Option<(f64, RawInput, i32)> {
    let c: Vec<f64> = line
        .split(',')
        .take(11)
        .map(|x| x.trim().parse().unwrap_or(0.0))
        .collect();
    if c.len() < 11 {
        return None;
    }
    let raw = RawInput {
        steer: c[1],
        analog_steer: c[5] > 0.5,
        throttle: c[2],
        brake: c[3],
        handbrake: c[4],
        analog_pedals: c[5] > 0.5,
        direct_steer: c[5] > 1.5,
        direct_pedals: c[5] > 1.5,
        ..Default::default()
    };
    Some((c[0], raw, c[10] as i32))
}

/// `--scene NAME` (a known name: `cli::check`); a road scene that cannot be loaded stops the
/// run rather than starting somewhere else.
fn open_scene(sim: &mut Sim, args: &[String]) {
    let id = arg_value(args, "--scene").and_then(|n| scene::SceneId::parse(&n));
    if let Some(id) = id.filter(|id| *id != scene::SceneId::Lot) {
        if let Err(e) = sim.set_scene_for(id, arg_value(args, "--at").as_deref()) {
            cli::fail(&format!("--scene {}: {e}", id.key()));
        }
    }
}

/// `--at WHERE`: this run's start in this scene (`Sim::set_start`); the restart key brings the
/// car back to it. What it is; a name the scene does not know stops the run.
fn start_at(sim: &mut Sim, args: &[String]) -> Option<String> {
    let at = arg_value(args, "--at")?;
    Some(sim.set_start(0, &at).unwrap_or_else(|e| cli::fail(&format!("--at {at}: {e}"))))
}

/// `--setup NAME`: start on a saved or built-in setup (`road`, `drift`). What was loaded, and
/// what of it could not be; a name that is not there stops the run.
fn start_setup(sim: &mut Sim, args: &[String]) -> Option<(String, Option<String>)> {
    let name = arg_value(args, "--setup")?;
    let dir = control::default_setups_dir();
    let mut toasts = Vec::new();
    let mut ctx = control::Ctx {
        sim: &mut *sim,
        setups_dir: &dir,
        toasts: &mut toasts,
    };
    let r = control::handle(
        &mut ctx,
        &serde_json::json!({"cmd": "load_setup", "name": name}),
    );
    if r["ok"] != true {
        let e = r["error"].as_str().unwrap_or("error");
        let names = control::setup_names_for(&dir, sim.cars[0].kind);
        cli::fail(&format!(
            "--setup {name}: {e}; {}'s setups: {}",
            sim.cars[0].kind.label(),
            if names.is_empty() {
                "none saved".to_string()
            } else {
                names.join(", ")
            }
        ));
    }
    let what = format!("loaded {name} ({})", r["source"].as_str().unwrap_or(""));
    Some((what, r["transfer_not_moved"].as_str().map(str::to_string)))
}

fn replay(path: &str, aids: bool) {
    let text = std::fs::read_to_string(path).expect("cannot read recording");
    let r = replayed(&text, aids).unwrap_or_else(|e| {
        eprintln!("7m: {path}: {e}");
        std::process::exit(1);
    });
    println!(
        "replay {path}: aids {}, {:.1} s, max speed {:.0} km/h, max sideslip {:.0} deg, spins {}",
        if aids { "on" } else { "off" },
        r.seconds,
        r.max_speed * 3.6,
        r.max_beta,
        r.spins
    );
    if let Some(m) = r.apart {
        println!("  ended {m:.1} m from where the recording ends");
    }
}

/// What came of a replay.
struct Replayed {
    seconds: f64,
    max_speed: f64,
    max_beta: f64,
    spins: u32,
    /// The car at the end from where the recording has it [m] (recordings with the pose).
    apart: Option<f64>,
}

/// A recording's inputs driven again (open loop). One with the car's pose starts at its first
/// row's, wherever in a drive that is, and again wherever the car was put elsewhere; an older
/// one starts with the first car at the start of the scene.
fn replayed(text: &str, aids: bool) -> Result<Replayed, String> {
    // (On the game's own figures: the player's files are not read here, and a recording does
    // not say which it was driven on.)
    let mut sim = Sim::with_settings(controls::settings::Settings::built_in());
    sim.aids.traction = aids;
    // Same world as the recording (older recordings: the lot).
    let scene = incidents::scene_of(text)?;
    if let Some(id) = scene.filter(|id| *id != scene::SceneId::Lot) {
        sim.set_scene(id)
            .map_err(|e| format!("driven in {}, which cannot be opened here: {e}", id.label()))?;
    }
    let trace = std::env::var_os("M7_TRACE").is_some();
    let mut lines = text.lines();
    let columns = lines.next().and_then(last_drive::Columns::of);
    let mut last: Option<(f64, last_drive::Pose)> = None;
    let (mut started, mut t_sim, mut gear) = (None, 0.0f64, 1i32);
    let mut held = RawInput::default();
    let (mut max_beta, mut spins, mut in_spin, mut max_speed) = (0.0f64, 0, false, 0.0f64);
    for line in lines {
        let Some((t_row, raw, g)) = replay_row(line) else {
            continue;
        };
        // (A row's inputs hold from its time on: it is written before the frame's ticks.)
        while t_sim < t_row && (columns.is_none() || started.is_some()) {
            if columns.is_some() && ((t_sim * 1000.0).round() as i64) % 50 == 0 {
                last_drive::ground(&mut sim)?;
            }
            sim.tick(&held);
            t_sim += sim::DT;
            let v = sim.cars[0].car.chassis_pose().rotation.inverse() * sim.cars[0].car.velocity();
            let speed = (v.x * v.x + v.z * v.z).sqrt();
            max_speed = max_speed.max(speed);
            if trace && ((t_sim * 1000.0).round() as i64) % 100 == 0 {
                let t = sim.cars[0].car.telemetry();
                let deg = |a: f64, b: f64| (0.5 * (a + b)).to_degrees();
                println!("{:6.1} stick {:+.2} steer {:+.2} thr {:.2} {:3.0} km/h beta {:+5.0} aF {:+4.0} aR {:+4.0} kR {:+.2}",
                    t_sim, held.steer, sim.cars[0].controller.hands().steer(), sim.cars[0].controller.hands().throttle(), speed * 3.6,
                    v.z.atan2(v.x).to_degrees(), deg(t.wheels[0].alpha, t.wheels[1].alpha),
                    deg(t.wheels[2].alpha, t.wheels[3].alpha), t.wheels[2].kappa.max(t.wheels[3].kappa));
                println!("        steer torque {:+.1} Nm", sim.cars[0].steer_torque);
            }
            if speed > 3.0 {
                let beta = v.z.atan2(v.x.abs()).to_degrees().abs();
                let beta = if v.x < 0.0 { 180.0 - beta } else { beta };
                max_beta = max_beta.max(beta);
                if beta > 45.0 && !in_spin {
                    spins += 1;
                    in_spin = true;
                }
                if beta < 10.0 {
                    in_spin = false;
                }
            }
        }
        held = raw;
        if let Some(at) = columns.as_ref().and_then(|c| c.pose(line)) {
            if last.as_ref().is_none_or(|(_, before)| at.is_put(before)) {
                gear = last_drive::put(&mut sim, &at, g, &raw)?;
                (t_sim, started) = (t_row, started.or(Some(t_row)));
            }
            sim.cars[0].car.set_transfer_place(at.lever);
            last = Some((t_row, at));
        }
        while gear < g {
            sim.cars[0].queue_shift(true);
            gear += 1;
        }
        while gear > g {
            sim.cars[0].queue_shift(false);
            gear -= 1;
        }
    }
    if columns.is_some() && started.is_none() {
        return Err("no row says where a car this game has was".into());
    }
    let end = sim.cars[0].car.cg_position().coords;
    Ok(Replayed {
        seconds: t_sim - started.unwrap_or(0.0),
        max_speed,
        max_beta,
        spins,
        apart: last.map(|(_, at)| (at.cg - end).norm()),
    })
}

#[cfg(test)]
mod recorder_tests {
    use super::*;

    #[test]
    fn parked_idle_costs_one_row_per_second() {
        let raw = RawInput {
            steer: 0.09,
            ..Default::default()
        };
        // 10 minutes parked at 60 frames/s, sim at 1 kHz.
        let mut last = None;
        let mut rows = 0;
        for f in 0..36_000 {
            let t = f as f64 / 60.0;
            let idle = recorder_idle(0.0, 0.0, 0.0, &raw, 0.09);
            assert!(idle);
            if recorder_keep(idle, t, last) {
                rows += 1;
                last = Some(t);
            }
        }
        assert!((595..=605).contains(&rows), "{rows} rows");
    }

    #[test]
    fn any_input_or_motion_is_recorded_every_frame() {
        let base = RawInput {
            steer: 0.09,
            ..Default::default()
        };
        assert!(!recorder_idle(
            0.0,
            0.0,
            0.0,
            &RawInput {
                throttle: 0.2,
                ..base
            },
            0.09
        ));
        assert!(!recorder_idle(
            0.0,
            0.0,
            0.0,
            &RawInput { brake: 0.2, ..base },
            0.09
        ));
        assert!(!recorder_idle(
            0.0,
            0.0,
            0.0,
            &RawInput { steer: 0.2, ..base },
            0.09
        ));
        assert!(!recorder_idle(0.3, 0.0, 0.0, &base, 0.09));
        assert!(!recorder_idle(0.0, 0.0, 5.0, &base, 0.09));
        assert!(recorder_keep(false, 1.017, Some(1.0)));
        // Paused: time does not advance, no duplicate rows.
        assert!(!recorder_keep(false, 1.0, Some(1.0)));
    }

    #[test]
    fn replay_reads_old_and_new_rows() {
        let old = "1.500,0.250,0.800,0.000,0.000,1,0.2,0.8,0,0,3,4000,60";
        let new = format!(
            "{old},1.0,0.5,{}",
            incidents::fields(
                [1.0, 2.0, 3.0],
                scene::SceneId::World,
                None,
                0.0,
                cars::CarKind::Scheggia
            )
        );
        for line in [old, new.as_str()] {
            let (t, raw, gear) = replay_row(line).unwrap();
            assert_eq!((t, raw.steer, raw.throttle, gear), (1.5, 0.25, 0.8, 3));
            assert!(raw.analog_pedals && !raw.direct_pedals);
        }
        assert!(replay_row("t,raw_steer").is_none());
    }

    /// The last seconds of a drive that began long before, driven again from their first row:
    /// the car is where it was, not at the scene's start, and keeps to the recorded way. (From a
    /// moment with the clutch closed: `last_drive::put` has the engine at its wheels' speed. La
    /// Piera's clutch slips until 7.7 s here.)
    #[test]
    fn a_drive_is_replayed_from_its_middle() {
        for kind in [cars::CarKind::Scheggia, cars::CarKind::Piera] {
            let mut sim = Sim::new();
            sim.aids.traction = false;
            sim.set_car(0, kind);
            let mut kept = last_drive::Kept::default();
            let (mut driven, mut hit) = (0.0f64, 0.0f64);
            for f in 0..60 * 17 {
                let t = f as f64 / 60.0;
                if f == 60 {
                    sim.cars[0].queue_shift(true);
                }
                let raw = RawInput {
                    throttle: if t < 15.0 { 0.25 } else { 0.0 },
                    brake: if t < 15.0 { 0.0 } else { 0.3 },
                    steer: 0.5,
                    direct_steer: true,
                    direct_pedals: true,
                    ..Default::default()
                };
                // (as the game: the row, then the frame's ticks)
                if t >= 9.0 {
                    driven += sim.cars[0].car.velocity().norm() / 60.0;
                    kept.push(t, &recorded(&sim, &raw, [16.7, 1.0, 17.0]));
                }
                sim.advance(1.0 / 60.0, &raw);
                hit = hit.max(sim.cars[0].stats.force);
            }
            assert_eq!(hit, 0.0, "{kind:?} hit something at {:?}", sim.cars[0].car.cg_position());
            let text = kept.text(&csv_header()).unwrap();
            let r = replayed(&text, false).unwrap();
            let apart = r.apart.unwrap();
            println!("{kind:?}: {driven:.1} m driven in {:.1} s, {} bytes, ends {apart:.2} m apart", r.seconds, text.len());
            assert!((r.seconds - 8.0).abs() < 0.1 && driven > 20.0, "{driven} {}", r.seconds);
            assert!(apart < 1.0, "{kind:?}: {apart:.2} m apart after {driven:.0} m");
        }
    }

    /// The 4x4 lever is where it was, moved in the drive too: in the low range the same inputs
    /// go less than half as far.
    #[test]
    fn the_transfer_lever_is_replayed() {
        use m7_physics::TransferPlace::{High4, Low4};
        let mut sim = transfer_lever::tests::low_range_sim();
        let mut text = csv_header() + "\n";
        sim.cars[0].car.set_transfer_place(Low4);
        let mut in_low = 0.0;
        for f in 0..360 {
            if f == 180 {
                in_low = sim.cars[0].car.velocity().norm();
                sim.cars[0].car.set_transfer_place(High4);
            }
            let raw = RawInput { throttle: 0.4, direct_pedals: true, ..Default::default() };
            text += &(recorded(&sim, &raw, [16.7, 1.0, 17.0]) + "\n");
            sim.advance(1.0 / 60.0, &raw);
        }
        assert!(in_low > 1.0, "{in_low} m/s in the low range");
        let apart = replayed(&text, false).unwrap().apart.unwrap();
        // (Without the lever's column, as a recording of before it.)
        let cut = |l: &str| l.rsplit_once(',').unwrap().0.to_string();
        let without: String = text.lines().map(|l| cut(l) + "\n").collect();
        let out = replayed(&without, false).unwrap().apart.unwrap();
        println!("{apart:.2} m apart, {out:.2} m with the lever out");
        assert!(apart < 1.0 && out > 3.0 * apart.max(0.5), "{apart} m apart, {out} m with the lever out");
    }

    /// The car reset where it stands, or put elsewhere, in the recorded minute is put there in
    /// the replay too: it stops where the drive's did.
    #[test]
    fn a_reset_in_the_drive_is_one_in_the_replay() {
        let mut sim = Sim::new();
        let mut text = csv_header() + "\n";
        for f in 0..360 {
            if f == 180 {
                assert!(sim.cars[0].car.velocity().norm() > 4.0);
                sim.reset_in_place(0);
            }
            if f == 300 {
                sim.teleport(0, [30.0, -20.0], 1.0);
            }
            if f == 290 {
                let apart = replayed(&text, false).unwrap().apart.unwrap();
                assert!(apart < 0.3, "{apart} after the reset in place");
            }
            let raw = RawInput {
                throttle: if f < 180 { 0.5 } else { 0.0 },
                direct_pedals: true,
                ..Default::default()
            };
            text += &(recorded(&sim, &raw, [16.7, 1.0, 17.0]) + "\n");
            sim.advance(1.0 / 60.0, &raw);
        }
        let apart = replayed(&text, false).unwrap().apart.unwrap();
        assert!(apart < 0.2, "{apart}");
    }

    /// The whole path on a road of a world: drive off it into whatever is there, write the
    /// recorder's CSV, find the excursion with `--where`'s code.
    #[test]
    fn road_off_road_found_in_the_recording() {
        let mut sim = road_bricks_tests::in_world(world_folders::country(), None);
        // (where the ground beside the road is level, on the right of the way east)
        let m = made::middle(made::cell());
        sim.teleport(0, [m[0] - 450.0, m[1] + 1.75], 0.0);
        lot_brick::settle(&mut sim);
        let mut text = csv_header() + "\n";
        for f in 0..60 * 12 {
            let t = f as f64 / 60.0;
            let steer = if t > 3.0 { -0.08 } else { 0.0 };
            let raw = RawInput {
                throttle: 0.5,
                steer,
                direct_steer: true,
                direct_pedals: true,
                ..Default::default()
            };
            sim.advance(1.0 / 60.0, &raw);
            text += &csv_row(&sim, &raw);
            text += "\n";
        }
        let path = std::env::temp_dir().join(format!("m7-where-{}.csv", std::process::id()));
        std::fs::write(&path, &text).unwrap();
        assert!(incidents::run(&path.display().to_string()));
        let rec = incidents::parse(&text).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(rec.scene, Ok(Some(scene::SceneId::World)));
        assert!(rec.rows.iter().all(|r| r.road.is_some() && r.s.is_finite()));
        // From the right-hand lane over the edge.
        let roads = sim.roads().unwrap();
        let off = incidents::excursions(&rec.rows, |r| incidents::off_road(roads, r, incidents::half_track(rec.car)));
        assert!(!off.is_empty() && off[0].t > 3.0, "{off:?}");
        assert!(incidents::impacts(&rec).iter().all(|e| e.force > 100.0));
    }
}
