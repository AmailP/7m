//! 7m. Bevy front end for `m7-physics`.
//!
//! `7m` opens the game; the command-line options are listed, checked and explained in one
//! list, `cli::all()` (`7m --help` prints it): the game's own options and the cars'.
//!
//! User files (bindings, setups, last drive) live in a per-user folder, see `paths`.

mod about;
mod area_look;
mod arrival;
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
mod car_grip;
mod car_view;
mod cars;
mod challenge_file;
mod challenge_list;
#[cfg(not(target_arch = "wasm32"))]
mod challenge_watch;
mod challenges;
mod changes;
mod choice;
mod circuit;
mod circuit_view;
mod cli;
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
#[cfg(test)]
mod controls_rules;
#[cfg(test)]
mod controls_parity;
#[cfg(test)]
mod crash_tests;
mod devices;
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
mod gamepad;
mod gamepad_page;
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
mod landing;
mod landmark_models;
mod landmarks;
mod landmarks_view;
#[cfg(test)]
mod landmark_drive_tests;
mod lamp_file;
mod lamp_supply;
mod lamp_switches;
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
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (the web build may not use all its names)
mod model_contract;
mod model_extras;
mod model_files;
mod model_names;
mod model_outline;
mod model_read;
mod models;
mod tree_models;
mod name_prompt;
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (no files in the web build)
mod notes;
mod origin;
#[cfg(test)]
mod pad_drive_tests;
mod panel_keys;
#[cfg(test)]
mod par;
mod overrides;
#[cfg(not(target_arch = "wasm32"))]
mod overrides_watch;
mod parking;
mod parking_view;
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
mod recorder;
mod records_pane;
mod redrive;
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
mod rock_faces;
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
mod leaves_view;
mod sim_car;
mod setups;
mod shared;
mod shots;
mod sight;
mod sky;
mod sky_clock;
mod snapshot;
mod start_arrow;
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
mod toasts;
mod touch;
mod touch_menu;
mod touch_view;
mod try_card;
mod tuning;
mod tyre_bend;
mod vehicle_kinds;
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
// (Crates of their own, under the names the game's modules know them by.)
use m7_controls as controls;
use m7_files::{clock, data_file, paths, store};
use sim::Sim;
// (Named everywhere, so they are known at the root as `crate::SimRes`.)
pub use shared::{PhysRate, SimRes, Stage, UiCapture, UiFlags};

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
    // (Before anything else: this process is the wheel's helper, no game.)
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    if args.get(1).is_some_and(|a| a == ffb::HELPER_OPTION) {
        return ffb::wheel_helper();
    }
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
        // (On the game's own figures: the player's files are not read here, and a recording does
        // not say which it was driven on.)
        let sim = Sim::with_settings(controls::settings::Settings::built_in());
        redrive::run(&path, sim, !args.iter().any(|a| a == "--raw"));
        return;
    }
    if args.iter().any(|a| a == "--ffb-test") {
        // Headless force-feedback check: open the wheel, play the left / right pulses.
        let ok = ffb::cli_test(args.iter().any(|a| a == "--invert"));
        std::process::exit(if ok { 0 } else { 1 });
    }
    if args.iter().any(|a| a == "--ffb-helper-test") {
        std::process::exit(if ffb::helper_test() { 0 } else { 1 });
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

    let lamps = arg_value(&args, "--lights").and_then(|v| lamp_switches::Switches::parse(&v));
    let signal = arg_value(&args, "--signal").and_then(|v| lamp_switches::Side::parse(&v));
    // (A test run of the screenshot key, `snapshot`, stays off screen.)
    let hidden = std::env::var_os("M7_SNAPSHOT_AT_FRAME").is_some();
    let devices = devices::Devices::of(hidden, tool_run, args.iter().any(|a| a == "--pad-debug"));
    let mut app = App::new();
    app.add_plugins(devices::engine().set(WindowPlugin {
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
            visible: !hidden,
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
    }));
    devices.add(&mut app, devices::Sources);
    // A wheel keeps driving the car while another window has the focus: keep the full
    // frame rate then too (Bevy's default drops an unfocused window to at most 60 updates
    // a second, with uneven frames).
    app.insert_resource(bevy::winit::WinitSettings {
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
    .init_resource::<recorder::Recorder>()
    .init_resource::<control::ControlUi>()
    .init_resource::<toasts::Toasts>()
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
        (car_view::CarViewPlugin, tyre_bend::TyreBendPlugin),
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
            // (Off in every picture and bench run, also one that reads the controllers for
            // `--pad-debug`.)
            enabled: devices.read()
                && !tool_run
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
        (toasts::drop_ended, control::control_system)
            .chain()
            .in_set(Stage::Physics)
            .before(step_physics),
    )
    .add_systems(
        Update,
        toasts::setup_hint_system
            .in_set(Stage::Physics)
            .after(control::control_system),
    );
    // `--touch-menu`: the touch menu opens as from a tap on its button, 30 frames before
    // the screenshot's frame count ends (as `--rewind`), the car settled by then.
    if touch_on && args.iter().any(|a| a == "--touch-menu") {
        let at = frames.saturating_sub(30).max(1);
        app.add_systems(
            Update,
            (move |mut n: Local<u32>, sim: Res<SimRes>, mut touch: ResMut<touch_view::TouchFrameRes>| {
                if sim.0.world_place.is_some() || sim.0.still {
                    return;
                }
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
    // A browser on a Mac: keys pressed with Cmd are let go with it.
    #[cfg(target_arch = "wasm32")]
    app.add_systems(
        PreUpdate,
        web::release_cmd_chords.after(bevy::input::InputSystems),
    );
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
    if let Some(file) = arg_value(&args, "--shots") {
        shots::many(&mut app, &file, frames, [width, height], touch_on);
    } else if let Some(path) = screenshot {
        shots::one(&mut app, path, frames, [width, height], touch_on);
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
    mut recorder: ResMut<recorder::Recorder>,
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
        recorder::record_row(&mut recorder, &sim.0, &seat.frame().raw, cost);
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
    let dir = crate::paths::setups_dir();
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
        let names = setups::setup_names_for(&dir, sim.cars[0].kind);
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
