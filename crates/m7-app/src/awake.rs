//! The screen stays awake while the game is in front and played. A wheel, a gamepad or a
//! replay is no sign of life to the system's own idle clock, which counts keys and the mouse.
//!
//! The asking is the `keepawake` library's: a power assertion on macOS, the thread's execution
//! state on Windows, the desktop's screen saver over D-Bus on Linux. A browser and iOS are not
//! asked.

use crate::controls::shaping::RawInput;
use bevy::input::gamepad::{GamepadAxisChangedEvent, GamepadButtonStateChangedEvent};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use std::sync::mpsc::{Receiver, Sender};

/// How long the car may stand untouched before the screen may sleep again [s]. A choice: a
/// rest at the roadside keeps the view, a car left on its own for the evening does not.
const LEFT_ALONE_S: f64 = 300.0;

/// What of a frame says whether the game is being played.
#[derive(Clone, Copy, Debug)]
struct Now {
    /// The window has the keys.
    in_front: bool,
    /// The pause holds the game. (Not the course map, the globe or note mode, also when opened
    /// from the pause: a gamepad flies the first two.)
    held: bool,
    /// A replay is running.
    replaying: bool,
    /// The car moves, or the driver moved a control.
    driven: bool,
}

/// Whether the screen is to stay on. `alone`: how long nobody has driven [s], kept here from
/// frame to frame.
fn wanted(now: Now, alone: &mut f64, dt: f64) -> bool {
    *alone = if now.driven { 0.0 } else { *alone + dt };
    now.in_front && (now.replaying || (!now.held && *alone < LEFT_ALONE_S))
}

/// Whether the driver has moved a control since `last`.
fn touched(raw: &RawInput, last: &RawInput) -> bool {
    let of = |r: &RawInput| [r.steer, r.throttle, r.brake, r.handbrake, r.clutch];
    of(raw).iter().zip(of(last)).any(|(a, b)| (a - b).abs() > 0.01)
}

pub struct AwakePlugin;

impl Plugin for AwakePlugin {
    fn build(&self, app: &mut App) {
        let (tx, rx) = std::sync::mpsc::channel();
        // A thread of its own: Windows ties the wish to the thread that made it, and on Linux
        // the calls wait for the desktop's answer.
        let thread = std::thread::Builder::new().name("awake".into());
        match thread.spawn(move || keep(rx)) {
            Ok(_) => {
                app.insert_resource(Awake { on: false, tx: std::sync::Mutex::new(tx) })
                    .add_systems(Update, update);
            }
            Err(e) => warn!("the screen may go to sleep while you play: {e}"),
        }
    }
}

#[derive(Resource)]
struct Awake {
    /// What was last asked for.
    on: bool,
    tx: std::sync::Mutex<Sender<bool>>,
}

fn update(
    time: Res<Time<Real>>,
    window: Query<&Window, With<PrimaryWindow>>,
    flags: Res<crate::UiFlags>,
    rewind: Res<crate::telemetry::Rewind>,
    seat: Res<crate::controls::Seat>,
    sim: Res<crate::SimRes>,
    // (The seat's controls are not read while the map or the globe is flown.)
    (mut axes, mut buttons): (
        MessageReader<GamepadAxisChangedEvent>,
        MessageReader<GamepadButtonStateChangedEvent>,
    ),
    mut awake: ResMut<Awake>,
    mut last: Local<RawInput>,
    mut alone: Local<f64>,
) {
    let raw = seat.frame().raw;
    let pad = axes.read().count() + buttons.read().count() > 0;
    let now = Now {
        in_front: window.iter().any(|w| w.focused),
        held: flags.paused && !flags.frozen,
        replaying: rewind.active && rewind.head.playing && !flags.frozen,
        driven: pad
            || touched(&raw, &last)
            || (!flags.frozen && sim.0.cars[0].car.velocity().norm() > 0.1),
    };
    *last = raw;
    let on = wanted(now, &mut alone, time.delta_secs_f64());
    if on != awake.on {
        awake.on = on;
        // (The thread is gone only if the library failed in it: the screen sleeps as ever.)
        let _ = awake.tx.lock().map(|tx| tx.send(on));
    }
}

/// The thread: holds the wish while it is on, and lets it go with the game.
fn keep(rx: Receiver<bool>) {
    let mut held = None;
    let mut told = false;
    for on in rx {
        if !on {
            held = None;
        } else if held.is_none() {
            let wish = keepawake::Builder::default()
                .display(true)
                // (on macOS and Linux a screen kept on keeps the computer on; Windows counts
                // the two apart)
                .idle(cfg!(windows))
                .reason("a drive")
                .app_name("7m")
                .app_reverse_domain("io.github.baol.m7")
                .create();
            match wish {
                Ok(k) => held = Some(k),
                Err(e) if !told => {
                    told = true;
                    warn!("the screen may go to sleep while you play: {e}");
                }
                Err(_) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRIVING: Now = Now { in_front: true, held: false, replaying: false, driven: true };

    /// Over the course map or the globe (a frozen game) a gamepad is a sign of life, the speed
    /// the car was frozen at is none.
    #[test]
    fn a_gamepad_keeps_it_awake_in_a_frozen_game() {
        let mut app = App::new();
        app.insert_resource(Time::<Real>::default())
            .insert_resource(crate::UiFlags {
                paused: true,
                autodrive: false,
                waiting: false,
                frozen: true,
                help: false,
            })
            .init_resource::<crate::telemetry::Rewind>()
            .init_resource::<crate::controls::Seat>()
            .insert_resource(crate::SimRes(crate::sim::Sim::new()))
            .add_message::<GamepadAxisChangedEvent>()
            .add_message::<GamepadButtonStateChangedEvent>()
            .add_systems(Update, update);
        let (tx, _rx) = std::sync::mpsc::channel();
        app.insert_resource(Awake { on: false, tx: std::sync::Mutex::new(tx) });
        app.world_mut().spawn((Window { focused: true, ..default() }, PrimaryWindow));
        let after = |app: &mut App, s: f64, moved: bool| {
            if moved {
                let pad = Entity::PLACEHOLDER;
                let e = GamepadAxisChangedEvent::new(pad, GamepadAxis::LeftStickX, 0.5);
                app.world_mut().write_message(e);
            }
            let d = std::time::Duration::from_secs_f64(s);
            app.world_mut().resource_mut::<Time<Real>>().advance_by(d);
            app.update();
            app.world().resource::<Awake>().on
        };
        let v = m7_physics::nalgebra::Vector3::new(20.0, 0.0, 0.0);
        let sim = &mut app.world_mut().resource_mut::<crate::SimRes>().0;
        sim.cars[0].car.set_motion(v, 0.0 * v);
        assert!(after(&mut app, 1.0, false));
        assert!(after(&mut app, LEFT_ALONE_S, true));
        assert!(!after(&mut app, LEFT_ALONE_S, false));
        assert!(after(&mut app, 1.0, true));
    }

    #[test]
    fn awake_while_played_and_in_front() {
        let mut alone = 0.0;
        assert!(wanted(DRIVING, &mut alone, 0.1));
        assert!(!wanted(Now { in_front: false, ..DRIVING }, &mut alone, 0.1));
        assert!(!wanted(Now { held: true, ..DRIVING }, &mut alone, 0.1));
        // A replay runs in the pause, with nobody at the wheel.
        let replay = Now { held: true, replaying: true, driven: false, ..DRIVING };
        alone = 2.0 * LEFT_ALONE_S;
        assert!(wanted(replay, &mut alone, 0.1));
    }

    #[test]
    fn a_car_left_alone_lets_the_screen_sleep_until_it_is_touched() {
        let mut alone = 0.0;
        let still = Now { driven: false, ..DRIVING };
        assert!(wanted(still, &mut alone, LEFT_ALONE_S - 1.0));
        assert!(!wanted(still, &mut alone, 2.0));
        assert!(wanted(DRIVING, &mut alone, 0.1));
        assert!(wanted(still, &mut alone, 1.0));
    }

    #[test]
    fn a_control_moved_is_a_touch() {
        let rest = RawInput::default();
        // (a wheel's own noise is not)
        assert!(!touched(&RawInput { steer: 0.004, ..rest }, &rest));
        assert!(touched(&RawInput { steer: 0.05, ..rest }, &rest));
        assert!(touched(&RawInput { clutch: 1.0, ..rest }, &rest));
    }
}
