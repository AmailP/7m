//! 7m: Parking Lot Drift. Bevy front end for `m7-physics`.
//!
//! `7m`                                windowed game
//! `7m --help` / `7m --version`        usage / version
//! `7m --selftest`                     headless scripted run with checks (no window)
//! `7m --screenshot <path.png> [--frames N] [--autodrive] [--camera chase|cockpit|orbit|top]
//!            [--body solid|translucent|frame] [--flex 1|20|100] [--at x,z,yaw_deg]`
//!                                     render N frames (default 240), save a screenshot, exit
//!            [--drawer tyres_front|tyres_rear|springs_dampers|roll_alignment|differential|
//!                      brakes|aero_steering|driveline|frame|setups|controller]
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
//! `7m --replay [file.csv] [--raw]`    headless open-loop replay of a recorded drive
//!
//! User files (bindings, setups, last drive) live in a per-user folder, see `paths`.

mod audio;
mod camera;
mod car_view;
mod cones;
mod contact;
mod control;
mod drivelog;
mod drawer;
mod effects;
mod ffb;
mod hud;
mod input;
mod layout;
mod meshes;
mod paths;
mod selftest;
mod rewind;
mod shaping;
mod sim;
mod telemetry;
mod tuning;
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
    taken: bool,
    done_at: Option<u32>,
}

#[derive(Resource, Default)]
struct ScreenshotDone(std::sync::Arc<std::sync::atomic::AtomicBool>);

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

const USAGE: &str = "\
7m: Parking Lot Drift {VERSION}

usage: 7m [options]

  --control             open the live-tuning control channel on 127.0.0.1:47777
                        (for the m7-mcp server); closed unless asked for
  --control-port N      the same on port N
  --no-ffb              no force feedback (no access to the wheel's HID device)
  --telemetry           open the telemetry panel at start (F3)
  --telemetry-window S  telemetry window: 10, 30 or 60 s
  --size WxH            window size (default 1600x900)
  --pad-debug           log controller connections, raw axes and buttons
  --ffb-test [--invert] play a short left / right force pulse on the wheel and exit
  --selftest            headless physics and input checks, no window
  --replay [FILE] [--raw]
                        headless open-loop replay of a recorded drive
                        (default: the last drive's telemetry.csv)
  --screenshot FILE     render, save a PNG and exit (see the README for its options)
  --version, --help

files: {FILES}
(set M7_HOME to keep everything in one folder of your choice)
";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("7m {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", USAGE.replace("{VERSION}", env!("CARGO_PKG_VERSION")).replace("{FILES}", &paths::describe()));
        return;
    }
    if args.iter().any(|a| a == "--selftest") && std::env::var_os(paths::HOME_ENV).is_none() {
        // Never touch the player's folders from the self-test.
        std::env::set_var(paths::HOME_ENV, std::env::temp_dir().join(format!("m7-selftest-{}", std::process::id())));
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

    let screenshot = arg_value(&args, "--screenshot");
    let frames: u32 = arg_value(&args, "--frames").and_then(|v| v.parse().ok()).unwrap_or(240);
    let autodrive = args.iter().any(|a| a == "--autodrive");
    let (width, height) = arg_value(&args, "--size")
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.trim().parse::<u32>().ok()?.max(320), h.trim().parse::<u32>().ok()?.max(240)))
        })
        .unwrap_or((1600, 900));
    let rewind_s: Option<f64> = arg_value(&args, "--rewind").and_then(|v| v.parse().ok());
    let tele_window = arg_value(&args, "--telemetry-window")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|w| telemetry::WINDOWS.contains(w))
        .unwrap_or(30.0);

    paths::prepare();

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "7m: Parking Lot Drift".into(),
            resolution: WindowResolution::new(width, height),
            present_mode: PresentMode::AutoVsync,
            ..default()
        }),
        ..default()
    }))
    .configure_sets(Update, (Stage::Input, Stage::Physics, Stage::View, Stage::Camera, Stage::Hud).chain())
    .insert_resource(SimRes(Sim::new()))
    .init_resource::<RawInputRes>()
    .init_resource::<PhysRate>()
    .init_resource::<control::ControlUi>()
    .init_resource::<UiCapture>()
    .insert_resource(UiFlags { help: screenshot.is_none() || args.iter().any(|a| a == "--help-overlay"), paused: false, autodrive })
    .add_plugins((
        world::WorldPlugin,
        car_view::CarViewPlugin,
        camera::CameraPlugin,
        effects::EffectsPlugin,
        hud::HudPlugin,
        input::InputPlugin,
        audio::EngineAudioPlugin,
        drawer::DrawerPlugin,
        ffb::FfbPlugin {
            enabled: screenshot.is_none() && !args.iter().any(|a| a == "--no-ffb"),
            demo: args.iter().any(|a| a == "--demo-wheel"),
        },
        wheel::WheelPlugin { debug: args.iter().any(|a| a == "--pad-debug"), demo: args.iter().any(|a| a == "--demo-wheel") },
    ))
    .add_plugins(telemetry::TelemetryPlugin {
        open: args.iter().any(|a| a == "--telemetry") || rewind_s.is_some(),
        window_s: tele_window,
        // Pause 30 frames before the screenshot so the camera and panel have settled.
        rewind_at: rewind_s.map(|s| (frames.saturating_sub(30).max(1), s)),
    })
    .add_systems(Startup, || info!("user files: {}", paths::describe().replace('\n', "; ")))
    .add_systems(Update, set_window_icon)
    .add_systems(Update, step_physics.in_set(Stage::Physics))
    .add_systems(Update, control::control_system.in_set(Stage::Physics).before(step_physics));

    // Live-tuning control channel (127.0.0.1 only): closed unless `--control` or
    // `--control-port N` is given. `--no-control` is accepted and does nothing.
    let port_arg = arg_value(&args, "--control-port");
    if args.iter().any(|a| a == "--control") || port_arg.is_some() {
        match port_arg.map(|v| v.parse::<u16>()) {
            None => control::install(&mut app, control::DEFAULT_PORT),
            Some(Ok(port)) => control::install(&mut app, port),
            Some(Err(_)) => warn!("--control-port needs a port number; control channel stays closed"),
        }
    }

    // `--at x,z,yaw_deg`: start the car there (e.g. next to an island for a screenshot).
    if let Some(at) = arg_value(&args, "--at") {
        let v: Vec<f64> = at.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if v.len() >= 2 {
            let yaw = v.get(2).copied().unwrap_or(0.0).to_radians();
            app.world_mut().resource_mut::<SimRes>().0.teleport([v[0], v[1]], yaw);
        } else {
            warn!("--at needs x,z[,yaw_deg]");
        }
    }

    // `--drawer <tab>`: open the setup drawer on a tab (tyres_front, tyres_rear, ..., setups).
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
        view.flex_idx = car_view::FLEX_STEPS.iter().position(|v| v.to_string() == f).unwrap_or(0);
    }
    app.insert_resource(view);
    let mut cam = camera::CamState::default();
    if let Some(c) = arg_value(&args, "--camera") {
        cam.mode = match c.as_str() {
            "cockpit" => camera::CamMode::Cockpit,
            "orbit" => camera::CamMode::Orbit,
            "top" => camera::CamMode::TopDown,
            _ => camera::CamMode::Chase,
        };
    }
    app.insert_resource(cam);

    if let Some(path) = screenshot {
        let image = Image::new_target_texture(
            width,
            height,
            bevy::render::render_resource::TextureFormat::Rgba8Unorm,
            Some(bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb),
        );
        let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.insert_resource(camera::OffscreenTarget(handle));
        app.insert_resource(ScreenshotPlan { path, frames, frame: 0, taken: false, done_at: None })
            .init_resource::<ScreenshotDone>()
            .add_systems(Last, screenshot_driver);
    }
    app.run();
}

/// The window icon (X11 / Windows; macOS and Wayland take it from the app bundle or the
/// `.desktop` file). Set once, as soon as the window exists.
fn set_window_icon(mut done: Local<bool>, _main_thread: bevy::ecs::system::NonSendMarker) {
    if *done {
        return;
    }
    bevy::winit::WINIT_WINDOWS.with_borrow(|ww| {
        if ww.windows.is_empty() {
            return;
        }
        *done = true;
        let mut dec = png::Decoder::new(std::io::Cursor::new(&include_bytes!("../../../assets/icon-256.png")[..]));
        dec.set_transformations(png::Transformations::EXPAND);
        let Ok(mut reader) = dec.read_info() else { return };
        let Some(size) = reader.output_buffer_size() else { return };
        let mut buf = vec![0; size];
        let Ok(info) = reader.next_frame(&mut buf) else { return };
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
    let dt = time.delta_secs_f64();
    // The drive recorder only logs live driving (not while paused / replaying).
    if !flags.paused {
        record_row(&mut recorder, &sim.0, &raw.0);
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
    let ticks = if flags.paused { 0 } else { sim.0.advance(dt, &raw.0) };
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
    mut exit: MessageWriter<AppExit>,
) {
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
        commands.spawn(Screenshot::image(offscreen.0.clone())).observe(save_to_disk(plan.path.clone())).observe(
            move |_: On<ScreenshotCaptured>| {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
            },
        );
    }
    if plan.taken && plan.done_at.is_none() && done.0.load(std::sync::atomic::Ordering::SeqCst) {
        plan.done_at = Some(plan.frame);
        info!("screenshot saved: {}", plan.path);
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
/// every launch. One row per rendered frame while anything is happening; while the car stands
/// still with no pedal or steering input only a heartbeat row every
/// [`IDLE_HEARTBEAT_S`] is kept (and the last idle row before activity resumes, so a
/// replay holds the idle input until then).
#[derive(Default)]
struct Recorder {
    out: Option<std::io::BufWriter<std::fs::File>>,
    /// Sim time and raw steering of the last row written.
    last_t: Option<f64>,
    last_steer: f64,
    /// Most recent idle row not written.
    pending: Option<String>,
}

/// Sim seconds between rows while idle.
const IDLE_HEARTBEAT_S: f64 = 1.0;

/// Idle: the car is at rest and the driver touches nothing (pedals released, steering
/// where it was at the last row written).
fn recorder_idle(speed: f64, yaw_rate: f64, max_wheel_spin: f64, raw: &RawInput, last_steer: f64) -> bool {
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

fn record_row(rec: &mut Recorder, sim: &Sim, raw: &RawInput) {
    use std::fmt::Write as _;
    use std::io::Write;
    if rec.out.is_none() {
        let path = paths::telemetry_file();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let Ok(f) = std::fs::File::create(&path) else { return };
        let mut w = std::io::BufWriter::new(f);
        let _ = writeln!(
            w,
            "t,raw_steer,raw_thr,raw_brk,raw_hb,analog,steer,thr,brk,hb,gear,rpm,speed_kmh,vx,vz,yaw_rate,\
             long_g,lat_g,thr_actual,eng_torque,clutch_slip,clutch_torque,rack,\
             fz_fl,fz_fr,fz_rl,fz_rr,k_fl,k_fr,k_rl,k_rr,a_fl,a_fr,a_rl,a_rr,s_fl,s_fr,s_rl,s_rr,\
             fx_rl,fx_rr,fy_fl,fy_fr,fy_rl,fy_rr,w_rl,w_rr"
        );
        rec.out = Some(w);
    }
    let t = sim.car.telemetry();
    let time = sim.ticks as f64 * sim::DT;
    let wh = &t.wheels;
    let spin = wh.iter().map(|w| w.spin_speed.abs()).fold(0.0, f64::max);
    let idle = recorder_idle(sim.car.velocity().norm(), t.yaw_rate, spin, raw, rec.last_steer);
    if rec.last_t == Some(time) {
        return;
    }
    let c = &sim.controls;
    // Velocity of the sprung CG in chassis axes (x forward, z right).
    let v = sim.car.chassis_pose().rotation.inverse() * sim.car.velocity();
    let mut row = String::with_capacity(400);
    let _ = write!(
        row,
        "{:.3},{:.3},{:.3},{:.3},{:.3},{},{:.3},{:.3},{:.3},{:.3},{},{:.0},{:.2},{:.3},{:.3},{:.4},{:.3},{:.3},{:.3},{:.1},{:.0},{:.1},{:.4}",
        time, raw.steer, raw.throttle, raw.brake, raw.handbrake,
        if raw.direct_steer || raw.direct_pedals { 2 } else { raw.analog_pedals as u8 }, c.steer, c.throttle, c.brake, c.handbrake, t.gear, t.rpm,
        t.speed * 3.6, v.x, v.z, t.yaw_rate, t.long_g, t.lat_g, t.throttle_actual,
        t.engine_torque, t.clutch_slip, t.clutch_torque, t.rack
    );
    for i in 0..4 { let _ = write!(row, ",{:.0}", wh[i].fz); }
    for i in 0..4 { let _ = write!(row, ",{:.4}", wh[i].kappa); }
    for i in 0..4 { let _ = write!(row, ",{:.4}", wh[i].alpha); }
    for i in 0..4 { let _ = write!(row, ",{:.2}", wh[i].sliding); }
    let _ = write!(row, ",{:.0},{:.0}", wh[2].fx, wh[3].fx);
    for i in 0..4 { let _ = write!(row, ",{:.0}", wh[i].fy); }
    let _ = write!(row, ",{:.2},{:.2}", wh[2].spin_speed, wh[3].spin_speed);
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
    if sim.ticks % 500 < 10 { let _ = w.flush(); }
}

fn replay(path: &str, aids: bool) {
    let text = std::fs::read_to_string(path).expect("cannot read recording");
    let mut sim = Sim::new();
    sim.shaper.traction_aid = aids;
    let trace = std::env::var_os("M7_TRACE").is_some();
    let (mut t_sim, mut gear) = (0.0f64, 1i32);
    let (mut max_beta, mut spins, mut in_spin, mut max_speed) = (0.0f64, 0, false, 0.0f64);
    for line in text.lines().skip(1) {
        let c: Vec<f64> = line.split(',').map(|x| x.trim().parse().unwrap_or(0.0)).collect();
        if c.len() < 11 { continue; }
        let raw = RawInput { steer: c[1], analog_steer: c[5] > 0.5, throttle: c[2], brake: c[3],
            handbrake: c[4], analog_pedals: c[5] > 0.5, direct_steer: c[5] > 1.5, direct_pedals: c[5] > 1.5,
            ..Default::default() };
        let g = c[10] as i32;
        while gear < g { sim.queue_shift(true); gear += 1; }
        while gear > g { sim.queue_shift(false); gear -= 1; }
        while t_sim < c[0] {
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
                if beta > 45.0 && !in_spin { spins += 1; in_spin = true; }
                if beta < 10.0 { in_spin = false; }
            }
        }
    }
    println!("replay {path}: aids {}, {:.1} s, max speed {:.0} km/h, max sideslip {:.0} deg, spins {}",
        if aids { "on" } else { "off" }, t_sim, max_speed * 3.6, max_beta, spins);
}

#[cfg(test)]
mod recorder_tests {
    use super::*;

    #[test]
    fn parked_idle_costs_one_row_per_second() {
        let raw = RawInput { steer: 0.09, ..Default::default() };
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
        let base = RawInput { steer: 0.09, ..Default::default() };
        assert!(!recorder_idle(0.0, 0.0, 0.0, &RawInput { throttle: 0.2, ..base }, 0.09));
        assert!(!recorder_idle(0.0, 0.0, 0.0, &RawInput { brake: 0.2, ..base }, 0.09));
        assert!(!recorder_idle(0.0, 0.0, 0.0, &RawInput { steer: 0.2, ..base }, 0.09));
        assert!(!recorder_idle(0.3, 0.0, 0.0, &base, 0.09));
        assert!(!recorder_idle(0.0, 0.0, 5.0, &base, 0.09));
        assert!(recorder_keep(false, 1.017, Some(1.0)));
        // Paused: time does not advance, no duplicate rows.
        assert!(!recorder_keep(false, 1.0, Some(1.0)));
    }
}
