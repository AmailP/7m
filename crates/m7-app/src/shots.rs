//! The runs that take pictures and end: `--screenshot` (one, after some frames) and `--shots`
//! (many, one after another, from a list of places and cameras). Both draw to an image of their
//! own and wait until the ground round the car is drawn.

use crate::{camera, car_view, course_map, globe, notes, picture, sim, views, world_view};
use crate::{PhysRate, SimRes};
use bevy::prelude::*;

/// `--screenshot`: one picture, saved at `path`.
pub fn one(app: &mut App, path: String, frames: u32, size: [u32; 2], touch: bool) {
    offscreen(app, size, touch);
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

/// `--shots`: the pictures that `file` lists (`ShotList`).
pub fn many(app: &mut App, file: &str, frames: u32, size: [u32; 2], touch: bool) {
    let shots: Vec<[String; 4]> = std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(shot_line)
        .collect();
    offscreen(app, size, touch);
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
}

/// The image that is drawn to in place of the window. Its scale factor is the iPad's on the touch
/// layer, so the HUD, the overlay and the menus are laid out in its points.
fn offscreen(app: &mut App, [width, height]: [u32; 2], touch: bool) {
    let image = Image::new_target_texture(
        width,
        height,
        bevy::render::render_resource::TextureFormat::Rgba8Unorm,
        Some(bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb),
    );
    let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.insert_resource(camera::OffscreenTarget(handle, camera::shot_scale(touch)));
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
pub fn shot_line(l: &str) -> Option<[String; 4]> {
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
pub fn shot_look(shot: &[String; 4]) -> Option<([f64; 3], [f64; 3])> {
    let look: Vec<f64> = shot[3]
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    (shot[2] == "look" && look.len() == 6)
        .then(|| ([look[0], look[1], look[2]], [look[3], look[4], look[5]]))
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
