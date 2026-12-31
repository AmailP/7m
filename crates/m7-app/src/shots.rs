//! The runs that take pictures and end: `--screenshot` (one, after some frames) and `--shots`
//! (many, one after another, from a list of places and cameras). Both draw to an image of their
//! own and wait until the ground round the car is drawn.

use crate::{camera, car_view, course_map, globe, notes, picture, sim, views, world_view};
use crate::{PhysRate, SimRes};
use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use std::time::Duration;

/// How long a picture waits for its ground, by the clock (a choice: on a machine kept busy by others it took
/// four and a half minutes).
const GROUND_WAIT: Duration = Duration::from_secs(600);

/// The wait for the ground of a picture.
#[derive(Default)]
struct Ground {
    since: Option<Instant>,
    /// It did not come in time, or a part of it could not be read: the picture is taken as it is, and the run
    /// ends with an error.
    lacks: bool,
}

impl Ground {
    /// Whether the picture `out` waits on, its ground being all `there` or not. When the limit runs out a car
    /// still waiting for its place goes to the nearest road read, if there is any.
    fn waits(&mut self, there: bool, out: &str, limit: Duration, sim: &mut sim::Sim) -> bool {
        if there {
            self.since = None;
            return false;
        }
        let on = self.since.get_or_insert_with(Instant::now).elapsed() < limit;
        if !on && !self.lacks {
            self.lacks = true;
            sim.world_give_up = crate::landing::GIVE_UP;
            error!(
                "{out}: its ground was not all drawn after {} s; it is taken as it is{}",
                limit.as_secs(),
                if sim.world_place.is_some() { ", perhaps not at the place asked for" } else { "" }
            );
        }
        on
    }

    /// The picture `out` is taken now.
    fn taken(&mut self, out: &str) {
        if world_view::lacking() {
            self.lacks = true;
            error!("{out}: a part of its ground could not be read");
        }
    }
}

/// A car waits for the ground of the place asked for as long as its picture does (`Ground::waits`): on the
/// nearest road read so far it would show another place.
fn wait_for_the_place(mut sim: ResMut<SimRes>) {
    sim.0.world_give_up = f64::INFINITY;
}

/// The ground is read, and a waiting car put down on it, also while the course map, a replay, the globe or a
/// menu stops the game: the picture waits for that.
fn read_on(flags: Res<crate::UiFlags>, mut sim: ResMut<SimRes>) {
    if (flags.frozen || flags.paused) && (sim.0.world_hold || sim.0.world_place.is_some()) {
        let still = std::mem::replace(&mut sim.0.still, true);
        sim.0.advance(0.0, &default());
        sim.0.still = still;
    }
}

/// `--screenshot`: one picture, saved at `path`.
pub fn one(app: &mut App, path: String, frames: u32, size: [u32; 2], touch: bool) {
    offscreen(app, size, touch);
    app.insert_resource(ScreenshotPlan {
        path,
        frames,
        frame: 0,
        ground: Ground::default(),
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
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    app.insert_resource(ShotList {
        shots,
        i: 0,
        frames,
        frame: 0,
        ground: Ground::default(),
        metered: 0,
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
    app.add_systems(Startup, wait_for_the_place).add_systems(Update, read_on);
}

#[derive(Resource)]
struct ScreenshotPlan {
    path: String,
    frames: u32,
    frame: u32,
    ground: Ground,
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

/// How long a counted frame of `--shots` lasts in the game.
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// How long a frame lasts while the light meter comes to rest: the engine's longest step (`Time<Virtual>`'s `max_delta`).
const METER_FRAME: Duration = Duration::from_millis(250);
/// So many of them, 15 s, let the sky's light meter come to rest on a view (`course_map`'s `METER_S`).
const METER_FRAMES: u32 = 60;

/// `--shots FILE`: many screenshots in one run (the hole detector's survey). One shot per
/// line, `OUT AT CAMERA [YAW,PITCH,DIST]`: AT as `--at`; CAMERA chase, top, high, orbit
/// (world yaw) or left / right (an orbit from the car's left / right, the yaw relative to
/// its heading), or `look` with `EX,EY,EZ,TX,TY,TZ`: a fixed camera at the world eye looking
/// at the world target, the car (placed at AT for the streaming) hidden. Each shot waits
/// for the streamed scene to settle, then `--frames` frames.
///
/// Everything stands still until the scene is there, when a car on its way comes near ground that is not drawn
/// yet, and while a picture is captured. The light meter is brought to rest with the car still standing, and
/// from one frame counted to the next `FRAME` goes by. So a car that rolls or drives, its turn signal and the
/// flags are the same in every run of the list, however long the machine took. (Tiles still to be read farther
/// off than the ground the car waits for are not waited for: `world_view::settled`.)
#[derive(Resource)]
struct ShotList {
    shots: Vec<[String; 4]>,
    i: usize,
    frames: u32,
    frame: u32,
    ground: Ground,
    /// Frames the light meter has had since the scene settled.
    metered: u32,
    phase: u8,
    flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// A picture was not captured or lacked ground: the run ends with an error.
    failed: bool,
}

#[allow(clippy::too_many_arguments)]
fn shot_list_driver(
    mut commands: Commands,
    mut list: ResMut<ShotList>,
    mut sim: ResMut<SimRes>,
    mut cams: Query<(&views::ViewId, &mut camera::CamState)>,
    mut car: Query<&mut Visibility, With<car_view::CarVisual>>,
    mut time: ResMut<TimeUpdateStrategy>,
    mut exit: MessageWriter<AppExit>,
) {
    use std::sync::atomic::Ordering;
    let mut next = |sim: &mut sim::Sim, lasts: Duration| {
        sim.still = lasts != FRAME;
        *time = TimeUpdateStrategy::ManualDuration(lasts);
    };
    next(&mut sim.0, Duration::ZERO);
    if list.i >= list.shots.len() {
        // (what still has to be written may wait for the game to go on)
        next(&mut sim.0, FRAME);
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
            (list.frame, list.metered, list.phase) = (0, 0, 1);
            list.ground = Ground::default();
            sim.0.world_give_up = f64::INFINITY;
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
            if list.ground.waits(world_view::settled(), &shot[0], GROUND_WAIT, &mut sim.0) {
                return;
            }
            if list.metered < METER_FRAMES {
                list.metered += 1;
                next(&mut sim.0, METER_FRAME);
                return;
            }
            list.frame += 1;
            if list.frame >= list.frames {
                list.ground.taken(&shot[0]);
                list.failed |= list.ground.lacks;
                list.flag.store(false, Ordering::SeqCst);
                let flag = list.flag.clone();
                picture::save(&mut commands, &shot[0], move || flag.store(true, Ordering::SeqCst));
                (list.phase, list.frame) = (2, 0);
                next(&mut sim.0, Duration::ZERO);
            } else {
                next(&mut sim.0, FRAME);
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
    mut sim: ResMut<SimRes>,
    mut exit: MessageWriter<AppExit>,
) {
    // The streamed scene around the car first.
    // (With `--course-map`, the ground under the map's view.)
    let plan = &mut *plan;
    let there = world_view::settled() && !course_map::coming() && !globe::coming();
    let waits = !plan.taken && plan.ground.waits(there, &plan.path, GROUND_WAIT, &mut sim.0);
    // (Its car stands until then: it would roll away by the clock. The map opens once the car has run a moment.)
    sim.0.still = waits && !world_view::settled();
    if waits {
        return;
    }
    plan.frame += 1;
    if !plan.taken && plan.frame >= plan.frames {
        plan.taken = true;
        plan.ground.taken(&plan.path);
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
            exit.write(match course_map::failed() || plan.ground.lacks {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Each wait has the whole limit; one that ran out is not forgotten when the ground comes after all.
    #[test]
    fn a_picture_waits_for_its_ground_and_remembers_that_it_came_late() {
        let (long, none) = (GROUND_WAIT, Duration::ZERO);
        let (mut g, mut sim) = (Ground::default(), sim::Sim::new());
        sim.world_give_up = f64::INFINITY;
        assert!(!g.waits(true, "a.png", long, &mut sim));
        assert!(g.waits(false, "a.png", long, &mut sim) && g.since.is_some());
        assert!(!g.waits(true, "a.png", long, &mut sim) && g.since.is_none(), "the next wait begins anew");
        assert!(!g.lacks && sim.world_give_up.is_infinite());
        assert!(!g.waits(false, "a.png", none, &mut sim) && g.lacks);
        assert_eq!(sim.world_give_up, crate::landing::GIVE_UP, "a car still waiting waits no longer");
        assert!(!g.waits(true, "a.png", long, &mut sim) && g.lacks);
    }
}
