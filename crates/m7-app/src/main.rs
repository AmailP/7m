//! 7m. Bevy front end for `m7-physics`.
//!
//! `7m`                                windowed game
//! `7m --help` / `7m --version`        usage / version
//! `7m --selftest`                     headless scripted run with checks (no window)
//! `7m --screenshot <path.png> [--frames N] [--autodrive] [--camera chase|cockpit|orbit|top]
//!            [--body solid|translucent|frame] [--flex 1|20|100] [--at x,z,yaw_deg]
//!            [--orbit yaw_deg,pitch_deg,dist]`
//!                                     render N frames (default 240), save a screenshot, exit
//!            [--drawer tyres_front|tyres_rear|springs_dampers|roll_alignment|differential|
//!                      brakes|aero_steering|driveline|frame|setups|controller|keyboard]
//! `7m --car roadster|hatchback-4x4|city-car|cup-hatchback`  drive this car this run (default: the one
//!                                     last chosen in the game, `car.json`; see `cars`);
//!                                     the city car's options for this run: `--paint NAME`
//!                                     (pastel-blue, ivory, red, ...), `--no-shift-assist`,
//!                                     `--sunroof open|closed`
//!                                     the cup hatchback's for this run: `--livery N|NAME`
//!                                     (a palette colour, two-tone with white),
//!                                     `--tyres slick|road`, `--engine 1.6c|1.6f`
//! `7m --eye ex,ey,ez,tx,ty,tz[,fov]`  screenshots: a camera fixed in the car (chassis
//!                                     frame), looking from the eye to the target
//! `7m --scene lot|tusa-cefalu`        start in the parking lot (default) or on a real road
//!                                     (needs the baked `assets/scenes/<name>.m7scene`)
//! `7m --road-roughness K`             road surface roughness scale on the real roads (default 1)
//! `7m --setup NAME`                   start on a saved or built-in setup (`road`, `drift`)
//! `7m --at STATION|TOWN`              on a road scene: start at that station of the route [m]
//!                                     or at a town on it, right-hand lane, facing west
//! `7m --at offroad|KEY`               in the lot: start in the training area outside the west
//!                                     gate, or before one of its pieces (`ramp-20`, `dry-sand`, ...)
//! `7m --at circuit[-STATION]`         in the lot: start on the circuit outside the east gate,
//!                                     before its line or a station (`circuit-hill`, ...)
//! `7m --at yard[-CHALLENGE]`          in the lot: start in the yard outside the south gate, in
//!                                     its start box or before a challenge (`yard-park`, ...)
//! `7m --control` / `7m --control-port N`
//!                                     open the live-tuning control channel on 127.0.0.1
//!                                     (default port 47777; closed unless asked for)
//! `7m --ffb-test [--invert]`          open the wheel, play a 20 % left then right pulse, exit
//! `7m --no-ffb`                       no force feedback (no HID access)
//! `7m --pad-debug`                    log controller connections, raw axis changes and buttons
//!                                     (bindings: `controls.json`, Controller tab / F2)
//! `7m [--telemetry] [--telemetry-window 10|30|60] [--rewind S] [--size WxH]`
//!                                     open the telemetry panel (F3); with `--screenshot`,
//!                                     `--rewind S` pauses 30 frames before the capture and
//!                                     puts the replay cursor S seconds back; `--size` sets
//!                                     the window / screenshot size (default 1600x900)
//! `7m --quality low|medium|high|auto` graphics quality for this run (see `quality`)
//! `7m --bench [S] [--bench-speed KMH] [--bench-off LIST] [--bench-stress] ...`
//!                                     frame-rate measurement on autodrive, vsync off (see `bench`)
//! `7m --replay [file.csv] [--raw]`    headless open-loop replay of a recorded drive
//! `7m --where [file.csv]`             where the drive's off-road excursions and impacts were
//!
//! User files (bindings, setups, last drive) live in a per-user folder, see `paths`.

mod audio;
mod bench;
mod camera;
mod car_view;
mod cars;
mod circuit;
mod circuit_view;
mod city_cabin;
mod cup_cabin;
mod cones;
mod contact;
mod course_run;
#[cfg(test)]
mod course_tests;
mod courses;
mod control;
#[cfg(test)]
mod crash_tests;
mod drawer;
#[cfg(test)]
mod drift_eval;
mod drivelog;
mod effects;
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (no HID in the web build)
mod ffb;
mod help;
mod hud;
#[cfg(test)]
mod impact_tests;
mod incidents;
mod input;
mod junction_view;
mod keymap;
mod layout;
mod meshes;
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (no files in the web build)
mod notes;
mod origin;
mod parking;
mod paths;
mod quality;
#[cfg(test)]
mod rail_tests;
mod response;
mod rewind;
#[cfg(test)]
mod road_eval;
mod road_view;
mod scene;
mod scenery_view;
mod selftest;
mod shaping;
mod sim;
mod snapshot;
mod store;
mod stream;
mod structures_view;
mod telemetry;
mod test_yard;
mod test_yard_view;
mod training;
mod training_view;
mod tuning;
mod vehicles;
#[cfg(test)]
mod village;
#[cfg(target_arch = "wasm32")]
mod web;
mod wheel;
mod world;

use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot, ScreenshotCaptured};
use bevy::window::{PresentMode, WindowResolution};
use shaping::RawInput;
use sim::Sim;

/// The simulation, shared by all systems.
#[derive(Resource)]
pub struct SimRes(pub Sim);

/// Driver intent gathered this frame.
#[derive(Resource, Default)]
pub struct RawInputRes(pub RawInput);

/// Whether the setup drawer (egui) is using the pointer / keyboard this frame; the camera
/// and the driving keys ignore that input.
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

/// `--at`: a station of the route [m] or a town on it, a start point of the lot's training
/// area (`offroad`, a piece's key), or `x,z[,yaw_deg][,free]` (on a road scene snapped to
/// the nearest right-hand lane facing the way of travel closest to `yaw_deg`, unless
/// `,free`).
fn place_car(sim: &mut sim::Sim, at: &str) {
    let v: Vec<f64> = at
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    let on_road = !at.contains(',') && sim.road.is_some();
    if on_road {
        match sim.place_at(at) {
            Ok(what) => info!("--at: {what}"),
            Err(e) => {
                warn!("--at: {e}");
                eprintln!("7m --at: {e}");
            }
        }
    } else if !at.contains(',') && sim.road.is_none() {
        // The lot: a start point of the training area (`--at offroad`, `--at ramp-20`),
        // the circuit (`--at circuit`, `--at circuit-hill`) or the yard (`--at yard`,
        // `--at yard-park`).
        let area = training::Area::shared();
        let (c, y) = (circuit::Circuit::shared(), test_yard::TestYard::shared());
        match area.start(at).or_else(|| c.start(at)).or_else(|| y.start(at)) {
            Some((p, yaw)) => sim.teleport(p, yaw),
            None => {
                let mut names: Vec<String> =
                    area.start_names().iter().map(|s| s.to_string()).collect();
                names.extend(c.start_names());
                names.extend(y.start_names());
                let e = format!(
                    "no start point '{at}' in the lot (known: {})",
                    names.join(", ")
                );
                warn!("--at: {e}");
                eprintln!("7m --at: {e}");
            }
        }
    } else if v.len() >= 2 {
        let yaw = v.get(2).copied().unwrap_or(0.0).to_radians();
        let free = at.ends_with(",free");
        match (free, sim.road_reset_point([v[0], v[1]], yaw)) {
            (false, Some((p, y, level))) => sim.teleport_level(p, y, level),
            _ => sim.teleport([v[0], v[1]], yaw),
        }
    } else {
        warn!("--at needs x,z[,yaw_deg]");
    }
}

/// `--shots FILE`: many screenshots in one run (the hole detector's survey). One shot per
/// line, `OUT AT CAMERA [YAW,PITCH,DIST]`: AT as `--at`; CAMERA chase, top, high, orbit
/// (world yaw) or left / right (an orbit from the car's left / right, the yaw relative to
/// its heading), or `look` with `EX,EY,EZ,TX,TY,TZ`: a fixed camera at the world eye looking
/// at the world target, the car (placed at AT for the streaming) hidden; the hole survey
/// (`hole_shots`) uses only these, so every run takes the same pictures. Each shot waits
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
}

#[allow(clippy::too_many_arguments)]
fn shot_list_driver(
    mut commands: Commands,
    mut list: ResMut<ShotList>,
    mut sim: ResMut<SimRes>,
    mut cam: ResMut<camera::CamState>,
    offscreen: Res<camera::OffscreenTarget>,
    mut hud: Query<&mut Camera, With<camera::HudCamera>>,
    streamer: Res<stream::Streamer>,
    mut car: Query<&mut Visibility, With<car_view::CarVisual>>,
    mut exit: MessageWriter<AppExit>,
) {
    use std::sync::atomic::Ordering;
    // (the 3D view alone: no HUD over it)
    for mut c in &mut hud {
        if c.is_active {
            c.is_active = false;
        }
    }
    if list.i >= list.shots.len() {
        // (not before a set of notes is written)
        if !notes::busy() {
            exit.write(AppExit::Success);
        }
        return;
    }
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
                        let r = sim.0.car.chassis_pose().rotation;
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
            if !streamer.settled() && list.wait < 1500 {
                list.wait += 1;
                return;
            }
            list.frame += 1;
            if list.frame >= list.frames {
                list.flag.store(false, Ordering::SeqCst);
                let flag = list.flag.clone();
                commands
                    .spawn(Screenshot::image(offscreen.0.clone()))
                    .observe(save_to_disk(shot[0].clone()))
                    .observe(move |_: On<ScreenshotCaptured>| {
                        flag.store(true, Ordering::SeqCst);
                    });
                (list.phase, list.frame) = (2, 0);
            }
        }
        _ => {
            list.frame += 1;
            if list.flag.load(Ordering::SeqCst) || list.frame > 600 {
                if list.frame > 600 {
                    error!("shot {} was not captured", shot[0]);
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
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

const USAGE: &str = "\
7m {VERSION}

usage: 7m [options]

  --control             open the live-tuning control channel on 127.0.0.1:47777
                        (for the m7-mcp server); closed unless asked for
  --control-port N      the same on port N
  --car NAME            drive this car this run: roadster, hatchback-4x4, city-car or
                        cup-hatchback
                        (the default: the car last chosen in the game; saved from
                        the drawer or the car key)
  --paint NAME          the city car's paint this run: pastel-blue, ivory, red, ...
                        (the default: the one last chosen in the drawer)
  --no-shift-assist     the city car's gearbox by hand this run: the lever does only
                        what you do, you match the revs (see the manual)
  --sunroof open|closed the city car's fabric roof this run (the default: as it
                        was last left)
  --livery NAME         the cup hatchback's livery this run: a palette colour by
                        name or number (sea-blue, red, ...), two-tone with white
                        (the default: the one last chosen in the drawer)
  --tyres slick|road    the cup hatchback's tyres this run (the default: as last
                        fitted)
  --engine 1.6c|1.6f    the cup hatchback's engine this run: the cup engine or the
                        free intake (the default: as last fitted)
  --scene NAME          start in the parking lot (lot, default) or on a real road in
                        Sicily: tusa-cefalu (the SS113 from Castel di Tusa to Cefalù,
                        29 km); needs the baked scene, see docs/real-roads.md
  --at X,Z[,YAW] | --at STATION | --at TOWN | --at offroad | --at PIECE
  --at circuit[-STATION] | --at yard[-CHALLENGE]
                        start there: a position, or on a road scene a station of the
                        route in metres or a town's name (facing west), or in the
                        lot's off-road training area (offroad: outside the gate;
                        or before a piece: dry-sand, ramp-20, twister, ...), on the
                        circuit outside the east gate (circuit: before its line;
                        circuit-hill, circuit-moguls, ...) or in the test yard
                        outside the south gate (yard: its start box; yard-wet-pad,
                        yard-park, ...)
  --road-roughness K    road surface roughness on the real road: 0 = glass smooth,
                        1 = as baked (default), 2 = twice as rough
  --setup NAME          start on a saved setup or a built-in one (road: for the real
                        roads, rough asphalt and keyboard driving; drift: more steering
                        lock and caster for holding a slide)
  --no-ffb              no force feedback (no access to the wheel's HID device)
  --telemetry           open the telemetry panel at start (F3)
  --telemetry-window S  telemetry window: 10, 30 or 60 s
  --size WxH            window size (default 1600x900)
  --quality Q           graphics quality for this run: low, medium, high or auto (the
                        default: picked from the graphics adapter, lowered by itself
                        when the frame rate stays under 55 fps); saved from the drawer
  --bench [S]           measure the frame rate for S seconds (default 30) on autodrive,
                        vsync off, print the report and exit (docs/manual.md)
  --pad-debug           log controller connections, raw axes and buttons
  --ffb-test [--invert] play a short left / right force pulse on the wheel and exit
  --selftest            headless physics and input checks, no window
  --replay [FILE] [--raw]
                        headless open-loop replay of a recorded drive
                        (default: the last drive's telemetry.csv)
  --where [FILE]        list where the recorded drive left the asphalt or hit
                        something: road station, side, offset, speed, duration
                        (default: the last drive's telemetry.csv)
  --screenshot FILE     render, save a PNG and exit (options: docs/developing.md)
  --shots FILE          many screenshots in one run: lines `OUT AT CAMERA [YAW,PITCH,DIST]`
                        or `OUT AT look EX,EY,EZ,TX,TY,TZ` (a fixed world camera)
  --version, --help

files: {FILES}
(set M7_HOME to keep everything in one folder of your choice)
";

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
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("7m {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!(
            "{}",
            USAGE
                .replace("{VERSION}", env!("CARGO_PKG_VERSION"))
                .replace("{FILES}", &paths::describe())
        );
        return;
    }
    if args.iter().any(|a| a == "--selftest") && std::env::var_os(paths::HOME_ENV).is_none() {
        // Never touch the player's folders from the self-test.
        std::env::set_var(
            paths::HOME_ENV,
            std::env::temp_dir().join(format!("m7-selftest-{}", std::process::id())),
        );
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
        replay(&path, !args.iter().any(|a| a == "--raw"));
        return;
    }
    if args.iter().any(|a| a == "--ffb-test") {
        // Headless force-feedback check: open the wheel, play the left / right pulses.
        let ok = ffb::cli_test(args.iter().any(|a| a == "--invert"));
        std::process::exit(if ok { 0 } else { 1 });
    }
    if args.iter().any(|a| a == "--selftest") {
        let ok = selftest::run();
        std::process::exit(if ok { 0 } else { 1 });
    }

    // (`--shots`, many screenshots in one run, counts as a screenshot run: no help overlay,
    // no force feedback, a fixed quality)
    let screenshot = arg_value(&args, "--screenshot").or_else(|| arg_value(&args, "--shots"));
    let bench = bench::BenchCfg::from_args(&args);
    if let Some(kmh) = arg_value(&args, "--bench-speed").and_then(|v| v.parse::<f64>().ok()) {
        input::set_autodrive_kmh(kmh);
    }
    let frames: u32 = arg_value(&args, "--frames")
        .and_then(|v| v.parse().ok())
        .unwrap_or(240);
    let autodrive = args.iter().any(|a| a == "--autodrive") || bench.is_some();
    let (width, height) = arg_value(&args, "--size")
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((
                w.trim().parse::<u32>().ok()?.max(320),
                h.trim().parse::<u32>().ok()?.max(240),
            ))
        })
        .unwrap_or((1600, 900));
    let rewind_s: Option<f64> = arg_value(&args, "--rewind").and_then(|v| v.parse().ok());
    let tele_window = arg_value(&args, "--telemetry-window")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|w| telemetry::WINDOWS.contains(w))
        .unwrap_or(30.0);

    paths::prepare();
    let graphics = quality::from_args(
        &args,
        screenshot.is_some() || bench.is_some(),
        screenshot.is_some(),
    );
    // The car: `--car` for this run, else the saved choice (tool runs: the roadster unless
    // `--car`); a choice made in a tool run is not saved.
    let tool_run = screenshot.is_some() || bench.is_some();
    let car_kind = cars::from_args(&args, tool_run);
    // The city car's options: saved with the car chosen, or for this run (`--paint NAME`,
    // `--no-shift-assist`, `--sunroof open|closed`).
    let city_options = cars::options_from_args(&args, tool_run);
    cars::set_city_paint(city_options.paint);
    cars::set_city_sunroof(city_options.sunroof_open);
    // The cup hatchback's options: saved with the car chosen, or for this run (`--livery`,
    // `--tyres`, `--engine`).
    let cup_options = cars::cup_options_from_args(&args, tool_run, car_kind);
    cars::set_cup_livery(cup_options.livery);

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "7m".into(),
            resolution: WindowResolution::new(width, height),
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
    .insert_resource(SimRes(Sim::new()))
    .insert_resource(cars::CarChoice {
        persist: !tool_run,
    })
    // The timed runs (circuit, yard): best times saved in game runs only.
    .add_plugins(course_run::CourseRunPlugin {
        persist: !tool_run,
    })
    .init_resource::<RawInputRes>()
    .init_resource::<PhysRate>()
    .init_resource::<control::ControlUi>()
    .init_resource::<UiCapture>()
    .insert_resource(UiFlags {
        help: (screenshot.is_none() && bench.is_none())
            || args.iter().any(|a| a == "--help-overlay"),
        paused: false,
        autodrive,
        frozen: false,
    })
    .add_plugins((
        world::WorldPlugin,
        car_view::CarViewPlugin,
        camera::CameraPlugin,
        effects::EffectsPlugin,
        hud::HudPlugin,
        input::InputPlugin,
        audio::EngineAudioPlugin,
        drawer::DrawerPlugin,
        help::HelpPlugin,
        snapshot::SnapshotPlugin,
        ffb::FfbPlugin {
            enabled: screenshot.is_none()
                && bench.is_none()
                && !cfg!(target_arch = "wasm32")
                && !args.iter().any(|a| a == "--no-ffb"),
            demo: args.iter().any(|a| a == "--demo-wheel"),
        },
        wheel::WheelPlugin {
            debug: args.iter().any(|a| a == "--pad-debug"),
            demo: args.iter().any(|a| a == "--demo-wheel"),
        },
    ))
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
    .add_systems(Update, step_physics.in_set(Stage::Physics))
    .init_resource::<origin::Rebase>()
    .add_plugins(stream::StreamPlugin)
    .add_systems(
        Update,
        origin::rebase.in_set(Stage::Physics).after(step_physics),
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

    // Live-tuning control channel (127.0.0.1 only): closed unless `--control` or
    // `--control-port N` is given. `--no-control` is accepted and does nothing.
    let port_arg = arg_value(&args, "--control-port");
    if args.iter().any(|a| a == "--control") || port_arg.is_some() {
        match port_arg.map(|v| v.parse::<u16>()) {
            None => control::install(&mut app, control::DEFAULT_PORT),
            Some(Ok(port)) => control::install(&mut app, port),
            Some(Err(_)) => {
                warn!("--control-port needs a port number; control channel stays closed")
            }
        }
    }

    // `--road-roughness K`: road surface roughness scale (0 = glass, 1 = as baked), set
    // before anything samples the road scene's terrain (every baked road scene).
    if let Some(v) = arg_value(&args, "--road-roughness") {
        match v.parse::<f64>() {
            Ok(k) if k.is_finite() && k >= 0.0 => {
                let want = arg_value(&args, "--scene").and_then(|n| scene::SceneId::parse(&n));
                for id in scene::SceneId::ALL.into_iter().filter(|id| {
                    id.file().is_some()
                        && id.available()
                        && want.is_none_or(|w| w == *id || w == scene::SceneId::Lot)
                }) {
                    match scene::road(id) {
                        Ok(road) => road.terrain.set_roughness(k),
                        Err(e) => warn!("--road-roughness: {e}"),
                    }
                }
            }
            _ => warn!("--road-roughness needs a number >= 0"),
        }
    }

    app.world_mut()
        .resource_mut::<SimRes>()
        .0
        .set_shift_assist(city_options.shift_assist);
    {
        let sim = &mut app.world_mut().resource_mut::<SimRes>().0;
        sim.cup_tyres = cup_options.tyres;
        sim.cup_engine = cup_options.engine;
    }
    if car_kind != cars::CarKind::Roadster {
        app.world_mut().resource_mut::<SimRes>().0.set_car(car_kind);
    }

    // `--scene lot|tusa-cefalu`.
    if let Some(name) = arg_value(&args, "--scene") {
        match scene::SceneId::parse(&name) {
            Some(id) if id != scene::SceneId::Lot => {
                if let Err(e) = app.world_mut().resource_mut::<SimRes>().0.set_scene(id) {
                    error!("{e}");
                    eprintln!("7m: {e}; staying in the parking lot");
                }
            }
            Some(_) => {}
            None => warn!("--scene must be lot or tusa-cefalu"),
        }
    }

    // `--at x,z,yaw_deg`: start the car there (e.g. next to an island for a screenshot).
    if let Some(at) = arg_value(&args, "--at") {
        place_car(&mut app.world_mut().resource_mut::<SimRes>().0, &at);
    }

    // `--setup NAME`: start on a saved or built-in setup (`road`, `drift`).
    if let Some(name) = arg_value(&args, "--setup") {
        let dir = control::default_setups_dir();
        let mut toasts = Vec::new();
        let world = app.world_mut();
        let mut sim = world.resource_mut::<SimRes>();
        let mut ctx = control::Ctx {
            sim: &mut sim.0,
            setups_dir: &dir,
            toasts: &mut toasts,
        };
        let r = control::handle(
            &mut ctx,
            &serde_json::json!({"cmd": "load_setup", "name": name}),
        );
        if r["ok"] == true {
            info!(
                "--setup: loaded {name} ({})",
                r["source"].as_str().unwrap_or("")
            );
        } else {
            let e = r["error"].as_str().unwrap_or("error").to_string();
            error!("--setup: {e}");
            eprintln!("7m --setup: {e}; default setup");
        }
    }
    // (Options the command line set, `--setup` among them, are for this run: not saved.)
    app.world_mut().resource_mut::<SimRes>().0.cup_options_changed = false;

    // `--drawer <tab>`: open the setup drawer on a tab (tyres_front, tyres_rear, ..., setups,
    // controller, keyboard).
    if let Some(key) = arg_value(&args, "--drawer") {
        let mut m = app.world_mut().resource_mut::<drawer::DrawerModel>();
        m.open = true;
        match drawer::Tab::from_key(&key) {
            Some(tab) => m.tab = tab,
            None => warn!("unknown drawer tab '{key}'"),
        }
    }

    // Initial view options (handy for screenshots).
    let mut view = car_view::ViewSettings::default();
    if let Some(b) = arg_value(&args, "--body") {
        view.body_mode = match b.as_str() {
            "translucent" => car_view::BodyMode::Translucent,
            "frame" => car_view::BodyMode::FrameOnly,
            _ => car_view::BodyMode::Solid,
        };
    }
    if let Some(f) = arg_value(&args, "--flex") {
        view.flex_idx = car_view::FLEX_STEPS
            .iter()
            .position(|v| v.to_string() == f)
            .unwrap_or(0);
    }
    app.insert_resource(view);
    let mut cam = camera::CamState::default();
    if let Some(c) = arg_value(&args, "--camera") {
        cam.mode = match c.as_str() {
            "high" => {
                cam.top_height = 260.0;
                camera::CamMode::TopDown
            }
            "cockpit" => camera::CamMode::Cockpit,
            "orbit" => camera::CamMode::Orbit,
            "top" => camera::CamMode::TopDown,
            _ => camera::CamMode::Chase,
        };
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
    app.insert_resource(cam);
    // `--show-vehicle city_car|van|saloon|hatchback|sport_saloon|hatchback_4x4|cup_hatchback`
    // `[,COLOUR[,body]]`: a parked vehicle beside the car (screenshots); `body`: without
    // its wheels.
    if let Some(v) = arg_value(&args, "--show-vehicle") {
        vehicles::install_show(&mut app, &v);
    }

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
        app.insert_resource(camera::OffscreenTarget(handle));
        app.insert_resource(ShotList {
            shots,
            i: 0,
            frames,
            frame: 0,
            wait: 0,
            phase: 0,
            flag: Default::default(),
        })
        .add_systems(Last, shot_list_driver);
    } else if let Some(path) = screenshot {
        let image = Image::new_target_texture(
            width,
            height,
            bevy::render::render_resource::TextureFormat::Rgba8Unorm,
            Some(bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb),
        );
        let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.insert_resource(camera::OffscreenTarget(handle));
        app.insert_resource(ScreenshotPlan {
            path,
            frames,
            frame: 0,
            wait: 0,
            taken: false,
            done_at: None,
        })
        .init_resource::<ScreenshotDone>()
        .add_systems(Last, screenshot_driver);
    }
    #[cfg(target_arch = "wasm32")]
    web::install(&mut app);
    app.run();
}

/// The window icon (X11 / Windows; macOS and Wayland take it from the app bundle or the
/// `.desktop` file). Set once, as soon as the window exists.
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
            }
        }
    });
}

fn step_physics(
    time: Res<Time>,
    mut sim: ResMut<SimRes>,
    raw: Res<RawInputRes>,
    flags: Res<UiFlags>,
    mut rate: ResMut<PhysRate>,
    mut log_timer: Local<f64>,
    mut recorder: Local<Recorder>,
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
        record_row(&mut recorder, &sim.0, &raw.0, cost);
    }
    *log_timer += dt;
    if *log_timer >= 5.0 {
        *log_timer = 0.0;
        let t = sim.0.car.telemetry();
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
    let ticks = if flags.paused {
        0
    } else {
        sim.0.advance(dt, &raw.0)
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
    offscreen: Res<camera::OffscreenTarget>,
    streamer: Res<stream::Streamer>,
    mut exit: MessageWriter<AppExit>,
) {
    // The streamed scene around the car first (at most ~30 s of frames).
    if !plan.taken && !streamer.settled() && plan.wait < 2000 {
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
        commands
            .spawn(Screenshot::image(offscreen.0.clone()))
            .observe(save_to_disk(plan.path.clone()))
            .observe(move |_: On<ScreenshotCaptured>| {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
            });
    }
    if plan.taken && plan.done_at.is_none() && done.0.load(std::sync::atomic::Ordering::SeqCst) {
        plan.done_at = Some(plan.frame);
        info!("screenshot saved: {}", plan.path);
    }
    // (Not before a set of notes is written: note mode has its own time limits.)
    if notes::busy() {
        return;
    }
    if let Some(f) = plan.done_at {
        if plan.frame > f + 2 {
            exit.write(AppExit::Success);
        }
    }
    // Safety net: never hang if capture fails.
    if plan.frame > plan.frames + 600 {
        error!("screenshot was not captured; exiting");
        exit.write(AppExit::error());
    }
}

/// Drive recorder state: `telemetry.csv` in the per-user data folder, overwritten on
/// every launch; the position columns (`incidents::HEADER`) are appended at the end so
/// readers of the older columns keep working. One row per rendered frame while anything is happening; while the car stands
/// still with no pedal or steering input only a heartbeat row every
/// [`IDLE_HEARTBEAT_S`] is kept (and the last idle row before activity resumes, so a
/// replay holds the idle input until then).
#[derive(Default)]
struct Recorder {
    out: Option<std::io::BufWriter<std::fs::File>>,
    /// Sim time and raw steering of the last row written.
    last_t: Option<f64>,
    last_steer: f64,
    /// Wall time and tick count of the last physics advance (the frame the next row
    /// describes).
    phys_ms: f64,
    phys_ticks: u32,
    /// Most recent idle row not written.
    pending: Option<String>,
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

/// Frame cost columns, appended last: the frame's wall time, and the wall time and tick
/// count of the physics advance in it (empty in rows built without a frame).
const FRAME_COST_HEADER: &str = "frame_ms,phys_ms,phys_ticks";

/// The recorder's header line (the position columns, then the frame cost, appended last).
fn csv_header() -> String {
    format!(
        "t,raw_steer,raw_thr,raw_brk,raw_hb,analog,steer,thr,brk,hb,gear,rpm,speed_kmh,vx,vz,yaw_rate,\
         long_g,lat_g,thr_actual,eng_torque,clutch_slip,clutch_torque,rack,\
         fz_fl,fz_fr,fz_rl,fz_rr,k_fl,k_fr,k_rl,k_rr,a_fl,a_fr,a_rl,a_rr,s_fl,s_fr,s_rl,s_rr,\
         fx_rl,fx_rr,fy_fl,fy_fr,fy_rl,fy_rr,w_rl,w_rr,{},{FRAME_COST_HEADER}",
        incidents::HEADER
    )
}

/// One recorder row for the current state.
fn csv_row(sim: &Sim, raw: &RawInput) -> String {
    use std::fmt::Write as _;
    let t = sim.car.telemetry();
    let time = sim.ticks as f64 * sim::DT;
    let wh = &t.wheels;
    let c = &sim.controls;
    // Velocity of the sprung CG in chassis axes (x forward, z right).
    let v = sim.car.chassis_pose().rotation.inverse() * sim.car.velocity();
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
    let p = sim.car.cg_position();
    let _ = write!(
        row,
        ",{}",
        incidents::fields(
            [p.x, p.y, p.z],
            sim.scene,
            sim.road_position(),
            sim.stats.frame_peak,
            sim.kind
        )
    );
    row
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
    let t = sim.car.telemetry();
    let time = sim.ticks as f64 * sim::DT;
    let spin = t
        .wheels
        .iter()
        .map(|w| w.spin_speed.abs())
        .fold(0.0, f64::max);
    let idle = recorder_idle(
        sim.car.velocity().norm(),
        t.yaw_rate,
        spin,
        raw,
        rec.last_steer,
    );
    if rec.last_t == Some(time) {
        return;
    }
    let row = format!(
        "{},{:.2},{:.2},{:.0}",
        csv_row(sim, raw),
        cost[0],
        cost[1],
        cost[2]
    );
    if !recorder_keep(idle, time, rec.last_t) {
        rec.pending = Some(row);
        return;
    }
    let Some(w) = rec.out.as_mut() else { return };
    if !idle {
        if let Some(p) = rec.pending.take() {
            let _ = writeln!(w, "{p}");
        }
    }
    rec.pending = None;
    let _ = writeln!(w, "{row}");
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

fn replay(path: &str, aids: bool) {
    let text = std::fs::read_to_string(path).expect("cannot read recording");
    let mut sim = Sim::new();
    sim.shaper.traction_aid = aids;
    // Same world as the recording (older recordings: the lot).
    if let Some(id) = incidents::scene_of(&text).filter(|id| *id != scene::SceneId::Lot) {
        if let Err(e) = sim.set_scene(id) {
            eprintln!("7m: {e}; replaying in the parking lot");
        }
    }
    let trace = std::env::var_os("M7_TRACE").is_some();
    let (mut t_sim, mut gear) = (0.0f64, 1i32);
    let (mut max_beta, mut spins, mut in_spin, mut max_speed) = (0.0f64, 0, false, 0.0f64);
    for line in text.lines().skip(1) {
        let Some((t_row, raw, g)) = replay_row(line) else {
            continue;
        };
        while gear < g {
            sim.queue_shift(true);
            gear += 1;
        }
        while gear > g {
            sim.queue_shift(false);
            gear -= 1;
        }
        while t_sim < t_row {
            sim.tick(&raw);
            t_sim += sim::DT;
            let v = sim.car.chassis_pose().rotation.inverse() * sim.car.velocity();
            let speed = (v.x * v.x + v.z * v.z).sqrt();
            max_speed = max_speed.max(speed);
            if trace && ((t_sim * 1000.0).round() as i64) % 100 == 0 {
                let t = sim.car.telemetry();
                let deg = |a: f64, b: f64| (0.5 * (a + b)).to_degrees();
                println!("{:6.1} stick {:+.2} steer {:+.2} thr {:.2} {:3.0} km/h beta {:+5.0} aF {:+4.0} aR {:+4.0} kR {:+.2}",
                    t_sim, raw.steer, sim.shaper.steer, sim.shaper.throttle, speed * 3.6,
                    v.z.atan2(v.x).to_degrees(), deg(t.wheels[0].alpha, t.wheels[1].alpha),
                    deg(t.wheels[2].alpha, t.wheels[3].alpha), t.wheels[2].kappa.max(t.wheels[3].kappa));
                println!("        steer torque {:+.1} Nm", sim.steer_torque);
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
    }
    println!(
        "replay {path}: aids {}, {:.1} s, max speed {:.0} km/h, max sideslip {:.0} deg, spins {}",
        if aids { "on" } else { "off" },
        t_sim,
        max_speed * 3.6,
        max_beta,
        spins
    );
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
                scene::SceneId::TusaCefalu,
                None,
                0.0,
                cars::CarKind::Roadster
            )
        );
        for line in [old, new.as_str()] {
            let (t, raw, gear) = replay_row(line).unwrap();
            assert_eq!((t, raw.steer, raw.throttle, gear), (1.5, 0.25, 0.8, 3));
            assert!(raw.analog_pedals && !raw.direct_pedals);
        }
        assert!(replay_row("t,raw_steer").is_none());
    }

    /// The whole path on the real road: drive off it into whatever is there, write the
    /// recorder's CSV, find the excursion with `--where`'s code. Skipped without the scene.
    #[test]
    fn road_off_road_found_in_the_recording() {
        let mut sim = Sim::new();
        if let Err(e) = sim.set_scene(scene::SceneId::TusaCefalu) {
            eprintln!("tusa-cefalu scene not baked, skipped: {e}");
            return;
        }
        // On the open road east of Cefalù (the junction at s 23209), facing along the route.
        let t = sim.road.as_ref().unwrap().terrain.clone();
        let (p, yaw, _) = t.road_point(0, 23209.0, 0.0);
        let (p, yaw, lvl) = sim.road_reset_point(p, yaw).unwrap();
        sim.teleport_level(p, yaw, lvl);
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
        assert_eq!(rec.scene, Some(scene::SceneId::TusaCefalu));
        assert!(rec.rows.iter().all(|r| r.road.is_some() && r.s.is_finite()));
        // From the right-hand lane (about 4 m from the centre) over the edge.
        let off = incidents::excursions(&rec.rows, |r| (r.d.abs() > 7.0).then_some(true));
        assert!(!off.is_empty() && off[0].t > 3.0, "{off:?}");
        assert!(incidents::impacts(&rec).iter().all(|e| e.force > 100.0));
    }
}
