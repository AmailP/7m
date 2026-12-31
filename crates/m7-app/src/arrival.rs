//! A controller that is plugged in, or out, while the game runs.
//!
//! A wheel turns its rim by itself to find its ends and its middle when it is plugged in.
//! What it reports meanwhile is not the driver's hand, and what it is sent may disturb it. So a
//! wheel that arrives goes through `Stage`: it gets ready, is ready, and then drives. The
//! controls (`wheel::WheelState::bound`) read it, and the force goes to it, only once it drives; the
//! force's writer sets it up once it is ready (`ffb`). Every connection begins again, so the
//! two that a wheel makes as it changes from the mode it wakes up in to its own are one arrival.

use crate::wheel::{Source, WheelState};
use crate::UiFlags;
use bevy::prelude::*;

/// What a controller that was driving does to the game when it is unplugged. The one place
/// where this is chosen.
pub const UNPLUGGED: Unplugged = Unplugged::Pauses;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)] // (the one not chosen)
pub enum Unplugged {
    /// The game pauses: a car left without hands at speed crashes, and not by its driver's fault.
    Pauses,
    /// The car rolls on with its controls at rest.
    RollsOn,
}

/// The rim counts as still while it stays within this of where it was [of half its range]:
/// 4.5 degrees of 900. Assumed.
const STILL: f32 = 0.01;
/// So long still, after it has reported, and the wheel is ready [s]. Assumed; the one untouched rim
/// on record stopped 0.13 s after its first report and then stood for 16 s.
const STILL_S: f64 = 0.5;
/// A wheel that was there when the game started, and reports nothing for so long, is ready [s]:
/// it found its middle before. Assumed.
const SILENT_S: f64 = 1.0;
/// Ready after so long whatever a wheel does that was there as the game started [s]: a hand that already turns
/// it gives it no moment to stand still, and it has most likely found its middle. Assumed.
const LONGEST_AT_START_S: f64 = 5.0;
/// Ready after so long whatever it reports, or if it never does [s]. Assumed: the two arrivals on
/// record were heard first 2.4 and 4.4 s after they were read.
pub const LONGEST_S: f64 = 10.0;
/// A ready wheel takes over once its rim is turned by so much [of half its range]: 18 degrees of
/// 900, more than a brush of the hand. Assumed.
const TURNED: f32 = 0.04;
/// Or another bound axis (a pedal) moves by so much of its -1..1. Assumed.
const PRESSED: f32 = 0.2;
/// A gamepad was in the player's hands if it was used in the last so many seconds: one that has
/// lain on the table for longer and falls asleep does not stop the game. Assumed.
const IN_HAND_S: f64 = 30.0;

/// The keys drive if one that steers, accelerates or brakes was held in the last so many seconds [s]. The
/// rim itself cannot tell: between two keys the force turns it with nobody's hand on it. Assumed.
pub const KEYS_S: f64 = 5.0;

/// Between being plugged in and driving the car.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// It may be turning by itself.
    GettingReady,
    /// It stands still and may be set up; whoever drove goes on until the player uses it.
    Ready,
    #[default]
    Drives,
}

/// A device's arrival.
#[derive(Clone, Debug, Default)]
pub struct Arrival {
    pub stage: Stage,
    since: f64,
    /// It was plugged in while the game ran.
    mid_game: bool,
    /// Nobody else drives: it drives as soon as it is ready.
    drives_next: bool,
    /// Where the rim was last seen to move to, and when.
    rim: Option<(f32, f64)>,
    /// What it reported as it became ready.
    at_rest: Vec<(Source, f32)>,
    /// The ranges it was given so far (`WheelState::ranges`), and what the rim read when the last one was seen, until it
    /// reads something else (`STILL`). The same place of the rim reads otherwise in another range, so that first
    /// other reading is no turn but the place that turns are measured from.
    ranges: u32,
    old_scale: Option<f32>,
    /// The rim's last reading.
    rim_read: Option<f32>,
    used: bool,
}

impl Arrival {
    pub fn new(now: f64, mid_game: bool, drives_next: bool) -> Arrival {
        Arrival {
            stage: Stage::GettingReady,
            since: now,
            mid_game,
            drives_next,
            ..Default::default()
        }
    }

    pub fn mid_game(&self) -> bool {
        self.mid_game
    }

    /// Somebody else drives by now.
    pub fn waits_to_be_used(&mut self) {
        self.drives_next &= !self.mid_game;
    }

    /// One frame: `ranges` as in `WheelState`, `values` are the last reports, `steer` the source of the
    /// steering, `axes` the bound axes. Returns whether the stage changed.
    pub fn step(&mut self, now: f64, ranges: u32, values: &[(Source, f32)], steer: Source, axes: &[Source]) -> bool {
        match self.stage {
            Stage::Drives => false,
            Stage::GettingReady => {
                let rim = values.iter().find(|(s, _)| *s == steer).map(|(_, v)| *v);
                if let Some(v) = rim {
                    if self.rim.is_none_or(|(at, _)| (v - at).abs() > STILL) {
                        self.rim = Some((v, now));
                    }
                }
                let waited = now - self.since;
                let ready = match self.rim {
                    Some((_, moved)) => now - moved >= STILL_S,
                    None => !self.mid_game && waited >= SILENT_S,
                };
                let longest = if self.mid_game { LONGEST_S } else { LONGEST_AT_START_S };
                if !ready && waited < longest {
                    return false;
                }
                self.at_rest = values.to_vec();
                self.rim_read = rim;
                self.ranges = ranges;
                self.stage = if self.drives_next { Stage::Drives } else { Stage::Ready };
                true
            }
            Stage::Ready => {
                self.note_use(ranges, values, steer, axes);
                if self.used {
                    self.stage = Stage::Drives;
                }
                self.used
            }
        }
    }

    /// Whether the player has turned, pressed or pushed anything on it since it was ready.
    pub fn used(&self) -> bool {
        self.used
    }

    /// Looks for a first use, against what was reported at rest (a slow turn is one too).
    pub fn note_use(&mut self, ranges: u32, values: &[(Source, f32)], steer: Source, axes: &[Source]) {
        let rim = values.iter().find(|(s, _)| *s == steer).map(|(_, v)| *v);
        if std::mem::replace(&mut self.ranges, ranges) != ranges {
            self.old_scale = self.rim_read.or(rim);
        }
        self.rim_read = rim;
        // (By more than a resting hand trembles, for a report in the old scale may still be on its way. What it
        // is less by is no turn either.)
        let anew = self.old_scale.zip(rim).is_some_and(|(was, v)| (v - was).abs() > STILL);
        if anew {
            self.old_scale = None;
        }
        for &(s, v) in values {
            self.used |= match self.at_rest.iter_mut().find(|(x, _)| *x == s) {
                // (Not one that was held as it became ready: a gear lever left in gear.)
                Some((_, was)) if s.is_button() => std::mem::replace(was, v) <= 0.5 && v > 0.5,
                None if s.is_button() => v > 0.5,
                Some((_, was)) if s == steer && anew => {
                    *was = v;
                    false
                }
                Some((_, was)) if s == steer => (v - *was).abs() > TURNED,
                Some((_, was)) => axes.contains(&s) && (v - *was).abs() > PRESSED,
                // (Heard for the first time: that is where it is, not a push.)
                None => {
                    self.at_rest.push((s, v));
                    false
                }
            };
        }
    }
}

/// What the player is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    Found,
    /// Ready; `drives`: at once, for nobody else does.
    Ready { drives: bool },
    /// A controller is gone.
    Gone,
}

/// The controller that drove is unplugged.
#[derive(Clone, Copy, Debug, Default)]
pub struct Awaited {
    /// The game is paused for it. Not yet while something else holds the game (a card, the globe, the
    /// player's own pause): then as soon as that lets go.
    pub paused: bool,
    /// The controller that came since.
    pub back: Option<Entity>,
}

/// Whether a gamepad last used at `last` was in the player's hands at `now`.
pub fn in_hand(last: f64, now: f64) -> bool {
    last >= 0.0 && now - last <= IN_HAND_S
}

const FOUND: &str = "Wheel found: hands off while it finds its middle";

/// Tells the player what came and went, and pauses for a controller that had the car.
pub fn tell(
    mut wheel: ResMut<WheelState>,
    mut flags: ResMut<UiFlags>,
    mut ui: ResMut<crate::control::ControlUi>,
    time: Res<Time>,
) {
    if flags.paused || flags.frozen {
        // (Who drove before the game was held still did as it goes on.)
        wheel.keys_drove += time.delta_secs_f64();
    }
    if wheel.news.is_empty() && wheel.awaited.is_none() {
        return;
    }
    let now = time.elapsed_secs_f64();
    let pause = wheel.keys.first(crate::controls::Function::Pause).unwrap_or_default();
    for news in std::mem::take(&mut wheel.news) {
        let (text, s) = match news {
            News::Found => (FOUND.to_string(), 5.0),
            News::Ready { drives: true } if flags.paused => (format!("Controller ready: {pause} goes on"), 8.0),
            News::Ready { drives: true } => ("Controller ready".to_string(), 4.0),
            News::Ready { drives: false } => ("Wheel ready: turn it or press a pedal to drive with it".to_string(), 6.0),
            News::Gone => {
                if flags.autodrive {
                    wheel.awaited = None;
                }
                ("Controller unplugged".to_string(), 5.0)
            }
        };
        ui.toast(text, now + s);
    }
    let Some(a) = wheel.awaited else { return };
    if !flags.paused && !flags.frozen {
        if a.paused {
            wheel.goes_on_without();
            return;
        }
        if a.back.is_some_and(|e| wheel.drives(e)) {
            wheel.awaited = None;
            return;
        }
        flags.paused = true;
        wheel.awaited = Some(Awaited { paused: true, ..a });
    }
    // (As long as the pause it explains.)
    let Some(a) = wheel.awaited.filter(|a| a.paused) else { return };
    if a.back.is_none() {
        ui.toast(format!("Plug the controller in again, or go on without it ({pause})"), now + 0.3);
    } else if a.back.is_some_and(|e| !wheel.drives(e)) {
        ui.toast(FOUND.to_string(), now + 0.3);
    }
}

#[cfg(test)]
#[path = "arrival_tests.rs"]
mod tests;
